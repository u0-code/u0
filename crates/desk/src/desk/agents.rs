//! The agents switched on, on each server the window holds: their slots
//! filled and started, the sessions each keeps listed, signing in and out,
//! installing and taking away; what you set for an agent from its page (a
//! command line of yours that starts it, model ids of yours), kept in the
//! settings of its server; and its health checked every few minutes, and
//! the registry read again every few hours.

use std::path::PathBuf;

use gpui::{Context, Window};

use super::Desk;
use crate::{
    hub::{self, Host, Slot, Stage},
    proto::Call,
    registry::Entry,
};

impl Desk {
    /// Start the agent `id` on `host` with the command typed on its page,
    /// or, with none, the registry's way; it starts again with it at once.
    pub fn save_command(&mut self, host: Host, id: &str, cx: &mut Context<Self>) {
        let is_custom = self.settings_on(host).custom_agents.contains_key(id);
        let keys: &[&str] = if is_custom {
            &["commands", "custom_agents"]
        } else {
            &["commands"]
        };
        if self.setting_locked_on(host, keys) {
            return;
        }
        let line = self.pages.command.read(cx).value().trim().to_owned();
        if is_custom {
            if line.is_empty() {
                return;
            }
            let set = self.settings_on_mut(host);
            set.commands.remove(id);
            if let Some(ca) = set.custom_agents.get_mut(id) {
                ca.command.clone_from(&line);
            }
            if let Some(slot) = self.slot_mut(host, id) {
                slot.command = Some(line);
            }
        } else {
            let commands = &mut self.settings_on_mut(host).commands;
            if line.is_empty() {
                commands.remove(id);
            } else {
                commands.insert(id.to_owned(), line.clone());
            }
            if let Some(slot) = self.slot_mut(host, id) {
                slot.command = (!line.is_empty()).then_some(line);
            }
        }
        self.start_again(host, id, cx);
    }

    /// Purge Keychain secrets (`env/<id>/<var>`) and per-agent settings maps
    /// when a secondary account or custom agent `id` on `host` is removed.
    pub(crate) fn purge_agent_state(&mut self, host: Host, id: &str) {
        self.let_go(host, id);
        let secret_vars: Vec<String> = {
            let settings = self.settings_on_mut(host);
            settings.enabled.retain(|e| e != id);
            settings.commands.remove(id);
            settings.models.remove(id);
            settings.hidden_models.remove(id);
            settings.default_modes.remove(id);
            settings.no_tools.retain(|a| a != id);
            settings.favourites.retain(|f| f.agent != id);
            if settings.default_agent.as_deref() == Some(id) {
                settings.default_agent = None;
            }
            settings
                .env
                .remove(id)
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| v.is_none().then_some(k))
                .collect()
        };
        for var in secret_vars {
            self.call(
                host,
                Call::Secret {
                    account: crate::secrets::env_account(id, &var),
                    value: None,
                },
            );
        }
        if self.pages.on == host && self.pages.agent.as_deref() == Some(id) {
            self.pages.agent = None;
        }
    }

    /// Read this Mac's settings again, where they did not read as u0
    /// started: taken, and the agents they switch on started; or why not,
    /// again.
    pub(crate) fn read_settings_again(&mut self, cx: &mut Context<Self>) {
        let (settings, refused) = crate::settings::Settings::load(&self.home);
        if refused.is_none() {
            self.settings = settings;
            self.fill_slots(Host::HERE);
            self.settings_took(cx);
            self.done(crate::tr("Your settings are read"), None);
        } else {
            self.trouble(
                crate::tr("Your settings still do not read"),
                refused.clone(),
                None,
            );
        }
        self.settings_refused = refused;
        self.bad_settings_dismissed = false;
        cx.notify();
    }

    /// What runs of the agent `id` on `host` is let go, and it starts
    /// again as the settings there, saved now, say.
    pub(crate) fn start_again(&mut self, host: Host, id: &str, cx: &mut Context<Self>) {
        self.save_settings_on(host);
        // What runs is let go; it starts again the new way, once the
        // server says it can.
        self.let_go(host, id);
        if let Some(slot) = self.slot_mut(host, id) {
            slot.reset();
            slot.stage = Stage::Ready;
        }
        self.look_here(host);
        cx.notify();
    }

    /// The variable typed on the page of the agent `id` on `host`, kept in
    /// that server's Keychain where it is marked secret; it starts again
    /// with it.
    pub fn add_var(&mut self, host: Host, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.setting_locked_on(host, &["env"]) {
            return;
        }
        let name = self.pages.var_name.read(cx).value().trim().to_owned();
        let value = self.pages.var_value.read(cx).value().to_string();
        if name.is_empty() {
            return;
        }
        let secret = self.pages.var_secret;
        let is_op = secret && value.trim().starts_with("op://");
        if secret && !is_op {
            self.call(
                host,
                Call::Secret {
                    account: crate::secrets::env_account(id, &name),
                    value: Some(value.clone()),
                },
            );
        }
        let stored = if is_op {
            Some(value.trim().to_owned())
        } else if secret {
            None
        } else {
            Some(value)
        };
        let vars = (self.settings_on_mut(host).env)
            .entry(id.to_owned())
            .or_default();
        let was_keychain = matches!(vars.insert(name.clone(), stored), Some(None));
        if was_keychain && (!secret || is_op) {
            self.call(
                host,
                Call::Secret {
                    account: crate::secrets::env_account(id, &name),
                    value: None,
                },
            );
        }
        for input in [&self.pages.var_name, &self.pages.var_value] {
            input.update(cx, |i, cx| i.set_value("", window, cx));
        }
        self.pages
            .var_value
            .update(cx, |i, cx| i.set_masked(secret, window, cx));
        self.start_again(host, id, cx);
    }

    /// Take the variable `name` from the agent `id` on `host`, and out of
    /// that server's Keychain where it was kept there.
    pub fn drop_var(&mut self, host: Host, id: &str, name: &str, cx: &mut Context<Self>) {
        if self.setting_locked_on(host, &["env"]) {
            return;
        }
        let env = &mut self.settings_on_mut(host).env;
        let Some(vars) = env.get_mut(id) else {
            return;
        };
        let secret = matches!(vars.remove(name), Some(None));
        if vars.is_empty() {
            env.remove(id);
        }
        if secret {
            self.call(
                host,
                Call::Secret {
                    account: crate::secrets::env_account(id, name),
                    value: None,
                },
            );
        }
        self.start_again(host, id, cx);
    }

    /// A model id of yours for the agent `id` on `host`, typed on its page.
    pub fn add_model(&mut self, host: Host, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.setting_locked_on(host, &["models"]) {
            return;
        }
        let model = self.pages.model.read(cx).value().trim().to_owned();
        if model.is_empty() {
            return;
        }
        let list = (self.settings_on_mut(host).models)
            .entry(id.to_owned())
            .or_default();
        if !list.contains(&model) {
            list.push(model);
        }
        self.pages
            .model
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.save_settings_on(host);
        cx.notify();
    }

    pub fn drop_model(&mut self, host: Host, id: &str, model: &str, cx: &mut Context<Self>) {
        if self.setting_locked_on(host, &["models"]) {
            return;
        }
        let models = &mut self.settings_on_mut(host).models;
        if let Some(list) = models.get_mut(id) {
            list.retain(|m| m != model);
            if list.is_empty() {
                models.remove(id);
            }
        }
        self.save_settings_on(host);
        cx.notify();
    }

    /// Look at what of each agent the registry lists is on `host`, for the
    /// pages that show it.
    pub(crate) fn look_here(&self, host: Host) {
        let settings = self.settings_on(host);
        let mut agents = self.registry.agents.clone();
        let mut commands = settings.commands.clone();
        for (id, custom) in &settings.custom_agents {
            if !agents.iter().any(|e| &e.id == id) {
                agents.push(crate::registry::custom_entry(id, custom));
            }
            commands
                .entry(id.clone())
                .or_insert_with(|| custom.command.clone());
        }
        self.call(host, Call::Here { agents, commands });
    }

    /// Ask what u0 runs on `host`, and which are the agents, for
    /// Settings › Diagnostics.
    pub(crate) fn weigh_agents(&self, host: Host) {
        self.call(host, Call::Weigh);
    }

    /// Ask what u0 runs on `host` and what its log says went wrong.
    pub(crate) fn diagnose(&self, host: Host) {
        self.weigh_agents(host);
        self.call(host, Call::Troubles);
    }

    /// Ask the process `pid`, one u0 runs on `host`, to stop (TERM),
    /// and look again.
    pub(crate) fn stop_process(&self, host: Host, pid: u32) {
        self.call(
            host,
            Call::Signal {
                pid,
                signal: "TERM".into(),
            },
        );
        self.weigh_agents(host);
    }

    /// Every five minutes, look again at the agents not running: one now
    /// installed (or its command now here) is started; one that stopped is
    /// tried again, updated first if it is behind. Every hour, read the
    /// registry again.
    pub(crate) fn check_agents(&mut self, cx: &mut Context<Self>) {
        self.health_tick += 1;
        let mut released = false;
        let hosts: Vec<Host> = self.machines.iter().map(|m| m.host).collect();
        for host in hosts {
            let mins = self.settings_on(host).health_check_mins.max(1);
            if self.health_tick.is_multiple_of(mins) {
                self.look_here(host);
            }
            if !self.is_read_only_host(host) && self.settings_on(host).compact_idle {
                let idle: Vec<String> = self
                    .slots
                    .iter()
                    .filter(|s| {
                        s.host == host
                            && s.running()
                            && s.used.elapsed() >= std::time::Duration::from_mins(10)
                            && !self.agent_busy(host, &s.entry.id)
                    })
                    .map(|s| s.entry.id.clone())
                    .collect();
                for id in idle {
                    self.let_go(host, &id);
                    tracing::info!("{id} was idle and is let go");
                    released = true;
                }
            }
        }
        if self.settings.check_agents && self.health_tick.is_multiple_of(60) {
            self.call(Host::HERE, Call::Fetch);
        }
        if released {
            cx.notify();
        }
    }

    /// Install the registry's newest of each agent switched on on `host`
    /// that is not there, or that failed as an older version: what is
    /// there runs as it is, and is updated only when it does not work. One
    /// you start with a command of yours is left as it is.
    pub(crate) fn install_due(&mut self, host: Host, cx: &mut Context<Self>) {
        if self.is_read_only_host(host) {
            return;
        }
        let due: Vec<String> = self
            .slots
            .iter()
            .filter(|s| s.host == host && s.command.is_none())
            .filter(|s| {
                let e = &s.entry;
                let installed = self.here_on(host, &e.id).and_then(|h| h.installed.as_ref());
                match (&s.stage, installed) {
                    _ if e.way() == crate::registry::Way::None => false,
                    (Stage::Missing(crate::registry::Missing::Download), None) => true,
                    (Stage::Failed(_), Some(v)) => *v != e.version,
                    _ => false,
                }
            })
            .filter(|slot| !self.agent_busy(host, &slot.entry.id))
            .map(|s| s.entry.id.clone())
            .collect();
        for id in due {
            tracing::info!("{id} is installed at the registry's newest");
            self.install(host, &id, cx);
        }
    }

    /// Whether something goes on in a session of `agent` on `host`: a
    /// turn, a sign-in, a question to you, a subagent at work or a task
    /// left running in the background (a dev server goes with the agent's
    /// process).
    pub(crate) fn agent_busy(&self, host: Host, agent: &str) -> bool {
        use crate::session::State;
        self.sessions.all.iter().any(|s| {
            s.of(host, agent)
                && (matches!(s.state, State::Working | State::Opening | State::SignIn)
                    || s.asks()
                    || (s.state != State::Closed && s.sub.working()))
        })
    }

    /// What the registry says of the agent `id`, or, for one it no longer
    /// lists, what its slot does.
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.registry
            .agents
            .iter()
            .find(|e| e.id == id)
            .or_else(|| {
                self.slots
                    .iter()
                    .find(|s| s.entry.id == id)
                    .map(|s| &s.entry)
            })
    }

    /// The slots of the agents switched on on `host`.
    pub fn slots_on(&self, host: Host) -> impl Iterator<Item = &Slot> {
        self.slots.iter().filter(move |s| s.host == host)
    }

    /// The slot of the agent `id` on `host`.
    pub fn slot(&self, host: Host, id: &str) -> Option<&Slot> {
        self.slots
            .iter()
            .find(|s| s.host == host && s.entry.id == id)
    }

    pub(crate) fn slot_mut(&mut self, host: Host, id: &str) -> Option<&mut Slot> {
        self.slots
            .iter_mut()
            .find(|s| s.host == host && s.entry.id == id)
    }

    /// Make the slots on `host` match the agents switched on there,
    /// keeping those already there as they are.
    pub(crate) fn fill_slots(&mut self, host: Host) {
        let (mut old, others): (Vec<Slot>, Vec<Slot>) = std::mem::take(&mut self.slots)
            .into_iter()
            .partition(|s| s.host == host);
        self.slots = others;
        let settings = self.settings_on(host);
        let mut filled = Vec::new();
        let mut ids: Vec<String> = settings.enabled.clone();
        for cid in settings.custom_agents.keys() {
            if !ids.contains(cid) {
                ids.push(cid.clone());
            }
        }
        for id in &ids {
            if let Some(at) = old.iter().position(|s| &s.entry.id == id) {
                filled.push(old.remove(at));
            } else if let Some(entry) =
                crate::registry::entry_of(&self.registry, id).or_else(|| {
                    settings
                        .custom_agents
                        .get(id)
                        .map(|c| crate::registry::custom_entry(id, c))
                })
            {
                let cmd = settings
                    .commands
                    .get(id)
                    .cloned()
                    .or_else(|| settings.custom_agents.get(id).map(|c| c.command.clone()));
                filled.push(Slot::new(
                    host,
                    entry,
                    // An account beside the first is installed as its agent is.
                    (self.here_on(host, id))
                        .or_else(|| self.here_on(host, crate::registry::instance(id).0)),
                    cmd,
                ));
            }
        }
        // This Mac's agents first, in the order each server lists them.
        self.slots.extend(filled);
        self.slots.sort_by_key(|s| s.host);
        // Those switched off are let go.
        if !self.is_read_only_host(host) {
            for slot in old {
                self.call(
                    host,
                    Call::Stop {
                        agent: slot.entry.id,
                    },
                );
            }
        }
        self.start_ready(host);
    }

    /// Start each agent switched on on `host` that can run and has not run
    /// yet, so that the sessions it keeps are listed. One let go after
    /// running idle starts again when it is wanted, not here.
    pub(crate) fn start_ready(&mut self, host: Host) {
        if self.is_read_only_host(host) {
            return;
        }
        let ready: Vec<String> = (self.slots.iter())
            .filter(|s| s.host == host && matches!(s.stage, Stage::Ready) && s.known.is_none())
            .map(|s| s.entry.id.clone())
            .collect();
        for id in ready {
            let _ = self.start_for(host, &id);
        }
    }

    /// Start `agent` on `host` if it is not running or starting: whether it
    /// is running or on its way (`Event::Started` will follow).
    pub(crate) fn start_for(&mut self, host: Host, agent: &str) -> bool {
        if self.is_read_only_host(host)
            || !self
                .machine(host)
                .is_some_and(|m| m.up == crate::hub::Up::On)
        {
            return false;
        }
        let env = (self.settings_on(host).env.get(agent))
            .cloned()
            .unwrap_or_default();
        let Some(slot) = self.slot_mut(host, agent) else {
            return false;
        };
        match &slot.stage {
            Stage::Running { .. } | Stage::Starting => true,
            Stage::Ready | Stage::Failed(_) => {
                slot.stage = Stage::Starting;
                let call = Call::Start {
                    entry: slot.entry.clone(),
                    command: slot.command.clone(),
                    env,
                };
                self.call(host, call);
                true
            }
            Stage::Missing(_) | Stage::Installing(_) => false,
        }
    }

    /// Ask `agent` on `host`, if it is running and can list them, for the
    /// sessions it keeps in the projects there: whether it was asked.
    pub(crate) fn list_sessions(&self, host: Host, agent: &str) -> bool {
        let Some(slot) = self.slot(host, agent) else {
            return false;
        };
        let Some(caps) = slot.caps().filter(|_| slot.running()) else {
            return false;
        };
        if caps.session_capabilities.list.is_none() {
            return false;
        }
        self.call(
            host,
            Call::List {
                agent: agent.to_owned(),
                places: self.settings_on(host).folders.clone(),
                under: self.worktree_folders(host),
            },
        );
        true
    }

    /// Ask each agent running for its sessions again: one begun since in
    /// a terminal shows, to be taken over, and which run there is known.
    pub(crate) fn relist(&self) {
        for slot in self.slots.iter().filter(|s| s.running()) {
            let _ = self.list_sessions(slot.host, &slot.entry.id);
        }
    }

    /// Read what a session of `agent` on `host` offers before one is
    /// opened, and whether it is signed in, by opening one and deleting it
    /// again.
    pub(crate) fn probe_agent(&self, host: Host, agent: &str) {
        if self.is_read_only_host(host) {
            return;
        }
        if let Some((dir, delete, close)) = self.aside_place(host, agent) {
            self.call(
                host,
                Call::Probe {
                    agent: agent.to_owned(),
                    dir,
                    delete,
                    close,
                },
            );
        }
    }

    /// Where a session of `agent` on `host` that is not yours is opened,
    /// while it runs: u0's home there, out of every project; and
    /// whether it can then be deleted, or else closed.
    pub(crate) fn aside_place(&self, host: Host, agent: &str) -> Option<(PathBuf, bool, bool)> {
        let slot = self.slot(host, agent)?;
        let caps = &slot.caps().filter(|_| slot.running())?.session_capabilities;
        Some((
            self.home_on(host).to_path_buf(),
            caps.delete.is_some(),
            caps.close.is_some(),
        ))
    }

    /// Sign in to `agent` on `host` the way it offers: its own method when
    /// it lists one, else its own program in a terminal, where it signs
    /// in: on this Mac, Terminal's; on another server, one of u0's
    /// there.
    pub fn sign_in_agent(&mut self, host: Host, agent: &str, cx: &mut Context<Self>) {
        let Some(slot) = self.slot(host, agent) else {
            return;
        };
        let method = slot.sign_ins().next().map(|m| m.id().0.to_string());
        if let Some(method) = method {
            self.sign_in(host, agent, &method, cx);
            return;
        }
        if host != Host::HERE {
            return self.sign_in_agent_there(host, agent, cx);
        }
        match slot.entry.own_cli(&self.home) {
            Some(cli) => {
                if let Err(e) = crate::macos::in_terminal(&cli, &[], &[]) {
                    tracing::warn!("a terminal could not be opened: {e}");
                }
            }
            None => {
                if let Some(site) = slot.entry.website.clone() {
                    self.browse(&site, cx);
                }
            }
        }
    }

    /// Sign in to `agent` on the server `host`, elsewhere: its own program
    /// there (the CLI its adapter drives, as the server says), run in one
    /// of u0's terminals there, beside the session on screen.
    pub(crate) fn sign_in_agent_there(&mut self, host: Host, agent: &str, cx: &mut Context<Self>) {
        let cli = self.here_on(host, agent).and_then(|h| h.cli.clone());
        let name = self.name_of(agent);
        match cli {
            Some(cli) => {
                let line = shell_words::quote(&cli.to_string_lossy()).into_owned();
                self.terminal_on(host, &line, cx);
            }
            None => self.trouble(
                crate::tr_with("Sign in to %{name} on its machine", &[("name", &name)]),
                Some(crate::tr("u0 there does not know the program it signs in with.").into()),
                None,
            ),
        }
    }

    /// Read again whether `agent` on `host` is signed in.
    pub fn recheck_auth(&mut self, host: Host, agent: &str, cx: &mut Context<Self>) {
        if let Some(slot) = self.slot_mut(host, agent) {
            slot.auth = hub::Auth::Unknown;
        }
        self.probe_agent(host, agent);
        cx.notify();
    }

    /// Sign `agent` on `host` out, when it can be.
    pub fn log_out(&mut self, host: Host, agent: &str, cx: &mut Context<Self>) {
        if self.slot(host, agent).is_some_and(Slot::running) {
            self.call(
                host,
                Call::SignOut {
                    agent: agent.to_owned(),
                },
            );
        }
        cx.notify();
    }

    /// Whether `agent` on `host` can delete the sessions it keeps, as it
    /// said when it last started.
    pub fn can_delete(&self, host: Host, agent: &str) -> bool {
        self.slot(host, agent)
            .and_then(Slot::caps)
            .is_some_and(|k| k.session_capabilities.delete.is_some())
    }

    /// Install the agent `id` on `host` from its archive, or update it to
    /// the registry's version.
    pub fn install(&mut self, host: Host, id: &str, cx: &mut Context<Self>) {
        // One running is let go first; it starts again once installed.
        if matches!(
            self.slot(host, id).map(|s| &s.stage),
            Some(Stage::Running { .. })
        ) {
            self.let_go(host, id);
        }
        if let Some(slot) = self.slot_mut(host, id) {
            slot.reset();
            slot.stage = Stage::Installing(hub::Install {
                what: crate::tr("Starting").into(),
                share: None,
            });
            let call = Call::Install {
                entry: slot.entry.clone(),
            };
            self.call(host, call);
        }
        cx.notify();
    }

    /// Stop the install of `id` going on on `host`; nothing of it is kept.
    pub fn cancel_install(&mut self, host: Host, id: &str, cx: &mut Context<Self>) {
        if let Some(Stage::Installing(_)) = self.slot(host, id).map(|s| &s.stage) {
            self.call(
                host,
                Call::CancelInstall {
                    agent: id.to_owned(),
                },
            );
            cx.notify();
        }
    }

    /// Take the download of the agent `id` off `host`, once you say so; it
    /// stops first if it is running.
    pub fn uninstall(&mut self, host: Host, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(id).cloned() else {
            return;
        };
        let name = self.name_of(id);
        let (yes, no) = (crate::tr("Uninstall"), crate::tr("Cancel"));
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            &crate::tr_with("Uninstall %{name}?", &[("name", &name)]),
            Some(&crate::tr_with(
                "Removes %{folder}. Threads and sign-in stay with %{name}.",
                &[
                    (
                        "folder",
                        &Desk::shown(&self.home_on(host).join("agents").join(id)),
                    ),
                    ("name", &name),
                ],
            )),
            &[yes.as_ref(), no.as_ref()],
            cx,
        );
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                let _ = this.update(cx, |this, cx| {
                    // One running stops first.
                    this.call(host, Call::Stop { agent: id.clone() });
                    if let Some(slot) = this.slot_mut(host, &id) {
                        slot.reset();
                        slot.stage = Stage::Ready;
                    }
                    this.call(host, Call::Uninstall { entry });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Look again for what an agent on `host` needs (a runner installed
    /// meanwhile).
    pub fn recheck(&mut self, host: Host, id: &str, cx: &mut Context<Self>) {
        self.call(
            host,
            Call::Stop {
                agent: id.to_owned(),
            },
        );
        if let Some(slot) = self.slot_mut(host, id) {
            slot.reset();
            slot.stage = Stage::Ready;
        }
        self.look_here(host);
        cx.notify();
    }

    /// Switch the agent `id` on `host` on or off.
    pub fn toggle_agent(&mut self, host: Host, id: &str, cx: &mut Context<Self>) {
        if self.setting_locked_on(host, &["enabled"]) {
            return;
        }
        self.settings_on_mut(host).toggle(id);
        self.save_settings_on(host);
        self.fill_slots(host);
        cx.notify();
    }

    /// Add another account of `agent` on `host`, named as typed: the agent
    /// switched on once more under an id of its own, its CLI pointed at a
    /// folder of its own in u0's home there (by the variable
    /// `registry::KNOWN` names), so that it signs in apart; it starts with
    /// the variables `agent` has.
    pub fn add_account(
        &mut self,
        host: Host,
        agent: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.setting_locked_on(host, &["enabled", "env", "commands"]) {
            return;
        }
        let typed = self.pages.account.read(cx).value().to_string();
        let Some(id) = crate::registry::account_id(agent, &typed) else {
            return;
        };
        let Some(var) = crate::registry::known(agent).and_then(|k| k.4) else {
            return;
        };
        if self.settings_on(host).enabled.contains(&id) {
            self.trouble(
                crate::tr_with(
                    "There is an instance named “%{name}” already",
                    &[("name", &typed.trim())],
                ),
                None,
                None,
            );
            return;
        }
        let folder = self.home_on(host).join("accounts").join(&id);
        let settings = self.settings_on_mut(host);
        let mut env: std::collections::BTreeMap<String, Option<String>> = settings
            .env
            .get(agent)
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), Some(v.as_ref()?.clone()))))
            .collect();
        env.insert(var.to_owned(), Some(folder.display().to_string()));
        settings.env.insert(id.clone(), env);
        if let Some(command) = settings.commands.get(agent).cloned() {
            settings.commands.insert(id.clone(), command);
        }
        settings.toggle(&id);
        self.save_settings_on(host);
        self.fill_slots(host);
        self.pages
            .account
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.open_agent(host, &id, window, cx);
    }

    /// Take the account `id` on `host` away: switched off, and its
    /// variables and command forgotten. Its folder, with its sign-in,
    /// stays.
    pub fn drop_account(
        &mut self,
        host: Host,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.setting_locked_on(host, &["enabled", "env", "commands"]) {
            return;
        }
        let agent = crate::registry::instance(id).0.to_owned();
        self.purge_agent_state(host, id);
        self.save_settings_on(host);
        self.fill_slots(host);
        self.open_agent(host, &agent, window, cx);
    }

    /// Read the registry again.
    pub fn refresh_registry(&mut self, cx: &mut Context<Self>) {
        self.call(Host::HERE, Call::Fetch);
        self.registry_trouble = None;
        cx.notify();
    }
}
