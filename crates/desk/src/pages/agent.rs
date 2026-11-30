//! An agent's page in the settings (`SetAgent` board): its head (its mark,
//! its name and how it stands, where it comes from, what can be done to
//! it), what wants you, then its accounts (`Main` + secondary instances), its
//! variables (`SecretField` + `Checkbox` + `CarbonInput`), u0's tools, a
//! command of yours (`SRow` with red error border when failing) and models of
//! yours.

use gpui::component::{input::InputEvent, scroll::ScrollableElement as _};
use gpui::{AnyElement, Context, Div, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        alert::{AlertAction, AlertVariant},
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button, ButtonSize, ButtonVariant},
        checkbox::Checkbox,
        form::FieldSize,
        input::{Input as CarbonInput, InputState},
        progress::{Progress, ProgressSize},
    },
    icons::CarbonIcon,
    t3::workspace::settings::SettingsSection,
    theme::LayerLevel,
    tokens::ColorRole,
    u0::primitives::{SecretField, SecretSource},
};

use crate::{
    desk::Desk,
    fonts::Faces,
    hub::{Auth, Host, Slot, Stage},
    proto::Call,
    registry::{Missing, Way},
    session::State,
    theme, ui,
};

/// A Carbon `sm` button of `variant`.
fn button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
) -> Button {
    Button::new(id.into(), label)
        .variant(variant)
        .size(ButtonSize::Sm)
}

/// A row of a section drawn here (`.ag-row`): what it is on the left, its
/// buttons on the right. `SRow` holds one control; these hold several.
fn row(title: Div, about: Option<Div>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(56.))
        .py(px(8.))
        .px(px(20.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(title)
                .children(about),
        )
}

/// A section's foot (`.ag-foot`): a line to add one more.
fn foot() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .py(px(12.))
        .px(px(20.))
}

/// "Managed by" its organisation, at a section's head, where local policy locks `key`.
fn managed(host: Host, faces: &Faces, key: &str) -> Option<Div> {
    (host == Host::HERE)
        .then(|| crate::policy::locked(key))
        .flatten()
        .map(|by| {
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(
                    u0ui::icons::Icon::carbon(CarbonIcon::Locked)
                        .size_length(px(14.))
                        .color(theme::role(ColorRole::IconSecondary)),
                )
                .child(ui::fine(
                    faces,
                    crate::tr_with("Managed by %{by}", &[("by", &by)]),
                ))
        })
}

/// Truncate long paths cleanly in the middle without emitting Markdown backticks.
fn clean_cmd_preview(cmd: &str) -> String {
    let trimmed = cmd.trim();
    if trimmed.chars().count() <= 48 {
        trimmed.to_owned()
    } else {
        let head: String = trimmed.chars().take(20).collect();
        let tail: String = trimmed
            .chars()
            .rev()
            .take(24)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        format!("{head}…{tail}")
    }
}

impl Desk {
    /// Whether what the settings key `key` holds can't be changed here: a
    /// policy locks it, the settings file did not read, or the server they
    /// are of is out of reach.
    fn held(&self, key: &str) -> bool {
        self.edited_locked(&[key])
    }

    /// Whether the agent sub-page for `id` on `host` matches `query`.
    pub(super) fn agent_page_matches(&self, host: Host, id: &str, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let name = self.name_of(id).to_lowercase();
        if name.contains(&q) || id.to_lowercase().contains(&q) {
            return true;
        }
        [
            self.agent_section_matches(host, id, "accounts", &q),
            self.agent_section_matches(host, id, "vars", &q),
            self.agent_section_matches(host, id, "tools", &q),
            self.agent_section_matches(host, id, "command", &q),
            self.agent_section_matches(host, id, "models", &q),
        ]
        .into_iter()
        .any(std::convert::identity)
    }

    fn agent_section_matches(&self, host: Host, id: &str, section: &str, q: &str) -> bool {
        let settings = self.settings_on(host);
        let has_term = |terms: &[&str]| {
            terms
                .iter()
                .any(|t| t.to_lowercase().contains(q) || crate::tr(t).to_lowercase().contains(q))
        };
        match section {
            "accounts" => {
                let base = crate::registry::instance(id).0;
                has_term(&["Accounts", "Main", "Sign in", "Log out", "Add an account"])
                    || settings
                        .enabled
                        .iter()
                        .filter(|e| crate::registry::instance(e).0 == base && *e != base)
                        .any(|acct| self.name_of(acct).to_lowercase().contains(q))
            }
            "vars" => {
                has_term(&[
                    "Variables",
                    "Environment",
                    "Secret",
                    "Keychain",
                    "1Password",
                ]) || settings
                    .env
                    .get(id)
                    .into_iter()
                    .flatten()
                    .any(|(k, _)| k.to_lowercase().contains(q))
            }
            "tools" => has_term(&["u0's tools", "Give its threads u0's tools", "MCP", "tools"]),
            "command" => {
                has_term(&["Use this command", "Command", "Check that it speaks ACP"])
                    || settings
                        .commands
                        .get(id)
                        .is_some_and(|c| c.to_lowercase().contains(q))
            }
            "models" => {
                has_term(&["Your own models", "Add a model", "Models"])
                    || settings
                        .models
                        .get(id)
                        .into_iter()
                        .flatten()
                        .any(|m| m.to_lowercase().contains(q))
            }
            _ => false,
        }
    }

    /// The agent `id` on `host`, as Settings › Agents › its name shows it.
    pub(super) fn agent_tab(
        &self,
        query: &str,
        faces: &Faces,
        host: Host,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let q = query.trim().to_lowercase();
        let all_sections = q.is_empty()
            || self.name_of(id).to_lowercase().contains(&q)
            || id.to_lowercase().contains(&q);
        let column = div()
            .w_full()
            .max_w(px(720.))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(28.));
        let column = if self.entry(id).is_none() {
            column.child(ui::text(
                faces,
                crate::tr("The registry does not list this agent."),
            ))
        } else {
            let show_accts = all_sections || self.agent_section_matches(host, id, "accounts", &q);
            let show_vars = all_sections || self.agent_section_matches(host, id, "vars", &q);
            let show_tools = all_sections || self.agent_section_matches(host, id, "tools", &q);
            let show_cmd = all_sections || self.agent_section_matches(host, id, "command", &q);
            let show_models = all_sections || self.agent_section_matches(host, id, "models", &q);
            column
                .children(self.carbon_settings_banner(super::Tab::Agents, cx))
                .child(self.agent_head(faces, host, id, cx))
                .children(self.agent_alerts(host, id, cx))
                .when(show_accts, |d| {
                    d.child(self.agent_accounts(faces, host, id, cx))
                })
                .when(show_vars, |d| {
                    d.child(self.agent_vars(faces, host, id, window, cx))
                })
                .when(show_tools, |d| d.child(self.agent_tools(host, id, cx)))
                .when(show_cmd, |d| {
                    d.child(self.agent_command(faces, host, id, cx))
                })
                .when(show_models, |d| {
                    d.child(self.agent_models(faces, host, id, cx))
                })
        };
        let scroll_id = SharedString::from(format!(
            "agent-page-{}-{id}-{}",
            host.0, self.pages.scroll_gen
        ));
        div()
            .id(scroll_id)
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scrollbar()
            .pt(px(24.))
            .px(px(32.))
            .pb(px(48.))
            .child(column)
            .into_any_element()
    }

    /// How the agent `id` on `host` stands, its slot's or, switched off,
    /// as it would.
    fn stage_of(&self, host: Host, id: &str) -> Option<Stage> {
        let entry = self.entry(id)?;
        Some(self.slot(host, id).map_or_else(
            || Slot::new(host, entry.clone(), self.here_on(host, id), None).stage,
            |s| s.stage.clone(),
        ))
    }

    /// Its mark, its name and how it stands, where it comes from and the
    /// CLI it drives, and what can be done to it (`.ag-head`).
    fn agent_head(&self, faces: &Faces, host: Host, id: &str, cx: &mut Context<Self>) -> Div {
        let entry = self.entry(id).expect("an agent the registry lists");
        let stage = self.stage_of(host, id).unwrap_or(Stage::Ready);
        let name = self.name_of(id);
        let named = [("name", &name as &dyn std::fmt::Display)];
        let enabled = self.settings_on(host).enabled.iter().any(|e| e == id);
        let auth = self
            .slot(host, id)
            .map_or(Auth::Unknown, |s| s.auth.clone());
        let installed = (self.here_on(host, id)).and_then(|h| h.installed.clone());
        let update = installed.as_ref().filter(|v| **v != entry.version);
        let busy = self.sessions.all.iter().any(|s| {
            s.host == host
                && s.meta.agent == id
                && matches!(s.state, State::Working | State::Opening)
        });

        let (word, tone) = match &stage {
            Stage::Missing(_) => ("Not installed", BadgeVariant::WarmGray),
            Stage::Installing(_) => ("Installing", BadgeVariant::Blue),
            Stage::Failed(_) => ("Stopped", BadgeVariant::Red),
            _ if !enabled => ("Off", BadgeVariant::Gray),
            _ if matches!(auth, Auth::Needed(_)) => ("Needs sign-in", BadgeVariant::WarmGray),
            Stage::Running { .. } => ("Ready", BadgeVariant::Green),
            _ => ("Ready", BadgeVariant::Green),
        };

        let mut sub = if let Some(ca) = self.settings_on(host).custom_agents.get(id) {
            format!("{} · {}", crate::tr("Custom ACP command"), ca.command)
        } else {
            let what = match entry.way() {
                Way::Archive => entry.distribution.binary[&crate::registry::platform()]
                    .cmd
                    .trim_start_matches("./")
                    .to_owned(),
                Way::Runner { package, .. } => package.to_owned(),
                Way::None => entry.id.clone(),
            };
            crate::tr_with(
                "%{what} %{version}, from the ACP registry",
                &[
                    ("what", &what),
                    ("version", installed.as_ref().unwrap_or(&entry.version)),
                ],
            )
            .to_string()
        };
        if let Some(cli) = self.here_on(host, id).and_then(|h| h.cli.clone()) {
            let version = (self.machine(host))
                .and_then(|m| m.cli_versions.get(&cli))
                .and_then(|v| v.split_whitespace().next())
                .unwrap_or_default()
                .to_owned();
            sub = format!(
                "{sub} · {}",
                crate::tr_with(
                    "drives your %{cli} %{version} (%{path})",
                    &[
                        (
                            "cli",
                            &cli.file_name()
                                .map(|n| n.to_string_lossy())
                                .unwrap_or_default(),
                        ),
                        ("version", &version),
                        ("path", &Desk::shown(&cli)),
                    ],
                )
            );
        }

        let mut acts = div().flex().flex_wrap().gap(px(8.)).mt(px(12.));
        let offline = self.edited_offline();
        let own = |s: &str| s.to_owned();
        match &stage {
            Stage::Installing(_) => {
                let a = own(id);
                acts = acts.child(
                    button("cancel-install", crate::tr("Cancel"), ButtonVariant::Ghost)
                        .disabled(offline)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.cancel_install(host, &a, cx)),
                        ),
                );
            }
            Stage::Missing(Missing::Download) => {
                let a = own(id);
                acts = acts.child(
                    button(
                        "install",
                        crate::tr_with("Install %{name}", &named),
                        ButtonVariant::Tertiary,
                    )
                    .icon(CarbonIcon::Download)
                    .disabled(offline)
                    .on_click(cx.listener(move |this, _, _, cx| this.install(host, &a, cx))),
                );
            }
            Stage::Missing(Missing::Runner(runner)) => {
                let url = if *runner == "npx" {
                    "https://nodejs.org/"
                } else {
                    "https://docs.astral.sh/uv/"
                };
                let label = url.trim_start_matches("https://").trim_end_matches('/');
                let a = own(id);
                acts = acts
                    .child(
                        button("recheck", crate::tr("Try again"), ButtonVariant::Tertiary)
                            .disabled(offline)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.recheck(host, &a, cx)),
                            ),
                    )
                    .child(
                        button("get-runner", label, ButtonVariant::Ghost)
                            .on_click(cx.listener(move |this, _, _, cx| this.browse(url, cx))),
                    );
            }
            Stage::Failed(_) => {
                let a = own(id);
                acts = acts.child(
                    button(
                        "recheck",
                        crate::tr("Check that it speaks ACP"),
                        ButtonVariant::Tertiary,
                    )
                    .disabled(offline)
                    .on_click(cx.listener(move |this, _, _, cx| this.recheck(host, &a, cx))),
                );
            }
            _ if enabled => {
                let a = own(id);
                acts = acts.child(
                    button("start", crate::tr("New thread"), ButtonVariant::Tertiary)
                        .icon(CarbonIcon::Add)
                        .disabled(offline)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let place = (this.chosen_project())
                                .filter(|p| p.host == host)
                                .or_else(|| {
                                    (this.projects().into_iter())
                                        .find(|p| p.host == host && !this.is_scratch(p))
                                })
                                .or_else(|| {
                                    (!this.home_on(host).as_os_str().is_empty()).then(|| {
                                        crate::desk::Place::new(host, this.scratch_dir(host))
                                    })
                                });
                            if let Some(place) = place {
                                this.close_settings(window, cx);
                                this.new_session(&a, place, window, cx);
                            } else {
                                this.trouble(
                                    crate::tr("There is no project to begin the thread in"),
                                    None,
                                    None,
                                );
                                cx.notify();
                            }
                        })),
                );
            }
            _ => {}
        }
        if !enabled {
            let a = own(id);
            acts = acts.child(
                button("toggle", crate::tr("Turn on"), ButtonVariant::Tertiary)
                    .disabled(self.held("enabled"))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_agent(host, &a, cx))),
            );
        }
        if update.is_some() && enabled && !busy && !matches!(stage, Stage::Installing(_)) {
            let a = own(id);
            acts = acts.child(
                button(
                    "update",
                    crate::tr_with("Update to %{version}", &[("version", &entry.version)]),
                    ButtonVariant::Tertiary,
                )
                .icon(CarbonIcon::Download)
                .disabled(offline)
                .on_click(cx.listener(move |this, _, _, cx| this.install(host, &a, cx))),
            );
        }
        if matches!(auth, Auth::Needed(_)) {
            let a = own(id);
            acts = acts.child(
                button(
                    "page-sign-in",
                    crate::tr("Sign in"),
                    ButtonVariant::Tertiary,
                )
                .disabled(offline)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pages.agent_signing_in = Some(a.clone());
                    this.sign_in_agent(host, &a, cx);
                })),
            );
        } else if auth == Auth::Ready
            && !busy
            && self
                .slot(host, id)
                .filter(|s| s.running())
                .and_then(Slot::caps)
                .is_some_and(|c| c.auth.logout.is_some())
        {
            let a = own(id);
            acts = acts.child(
                button("log-out", crate::tr("Log out"), ButtonVariant::Ghost)
                    .disabled(offline)
                    .on_click(cx.listener(move |this, _, _, cx| this.log_out(host, &a, cx))),
            );
        }
        if installed.is_some() && !busy && !matches!(stage, Stage::Installing(_)) {
            let a = own(id);
            acts = acts.child(
                button(
                    "uninstall",
                    crate::tr("Uninstall"),
                    ButtonVariant::DangerGhost,
                )
                .disabled(offline)
                .on_click(
                    cx.listener(move |this, _, window, cx| this.uninstall(host, &a, window, cx)),
                ),
            );
        }

        // How far an install is, when its size is known; never a guess.
        let progress = match &stage {
            Stage::Installing(install) => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .mt(px(8.))
                    .children(install.share.map(|share| {
                        Progress::new("install-share")
                            .size(ProgressSize::Small)
                            .value(share * 100.)
                    }))
                    .child(ui::fine(faces, install.what.clone())),
            ),
            _ => None,
        };

        div()
            .flex()
            .items_start()
            .gap(px(16.))
            .child(ui::mark(faces, &self.mark_of(id), 40.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                ui::text(faces, name.clone())
                                    .text_size(px(28.))
                                    .line_height(px(36.))
                                    .text_color(theme::text()),
                            )
                            .child(
                                Badge::new(crate::tr(word))
                                    .variant(tone)
                                    .size(BadgeSize::Sm),
                            ),
                    )
                    .child(
                        ui::text(faces, sub)
                            .mt(px(4.))
                            .text_size(px(crate::style::CAPTION))
                            .line_height(px(16.))
                            .text_color(theme::text2()),
                    )
                    .children(progress)
                    .child(acts),
            )
    }

    /// What wants you before it runs: why it stopped, why it is not here,
    /// its sign-in, and an ACP other than u0's.
    fn agent_alerts(&self, host: Host, id: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let name = self.name_of(id);
        let named = [("name", &name as &dyn std::fmt::Display)];
        let mut alerts = Vec::new();
        let has_custom_cmd = self.settings_on(host).commands.contains_key(id);
        match self.stage_of(host, id) {
            Some(Stage::Failed(why)) if !has_custom_cmd => alerts.push(
                ui::alert("agent-failed", AlertVariant::Error)
                    .title(crate::tr_with("%{name} stopped", &named))
                    .words(why)
                    .into_any_element(),
            ),
            Some(Stage::Missing(m)) if !matches!(m, Missing::Download) => {
                alerts.push(ui::trouble("agent-missing", m.say(&name)).into_any_element());
            }
            _ => {}
        }
        let slot = self.slot(host, id);
        let offline = self.edited_offline();
        if let Some(Auth::Needed(why)) = slot.map(|s| &s.auth) {
            let mut alert = ui::alert("agent-sign-in", AlertVariant::Info)
                .title(crate::tr_with("Sign in to %{name}", &named))
                .words(crate::tr_with(
                    "%{name} says: %{why}",
                    &[("name", &name), ("why", why)],
                ));
            if !offline {
                let desk = cx.entity();
                let a = id.to_owned();
                alert = alert.action(AlertAction::new(crate::tr("I've signed in")).on_click(
                    move |_, cx| {
                        desk.update(cx, |this, cx| {
                            this.pages.agent_signing_in = None;
                            this.recheck_auth(host, &a, cx);
                        });
                    },
                ));
            }
            alerts.push(alert.into_any_element());
        } else if let Some(acct_id) = &self.pages.agent_signing_in
            && (acct_id == id
                || crate::registry::instance(acct_id).0 == crate::registry::instance(id).0)
        {
            let acct_name = self.name_of(acct_id);
            let mut alert = u0ui::components::alert::Alert::new("agent-signing-in")
                .variant(AlertVariant::Info)
                .full_width(true)
                .title(crate::tr_with(
                    "Signing in to %{name}",
                    &[("name", &acct_name)],
                ))
                .words(crate::tr(
                    "Finish signing in using the terminal window, then confirm below.",
                ));
            if !offline {
                let a = acct_id.clone();
                let desk = cx.entity();
                alert = alert.action(AlertAction::new(crate::tr("I've signed in")).on_click(
                    move |_, cx| {
                        let target = a.clone();
                        desk.update(cx, |this, cx| {
                            this.pages.agent_signing_in = None;
                            this.recheck_auth(host, &target, cx);
                        });
                    },
                ));
            }
            alerts.push(alert.into_any_element());
        }
        if let Some(Stage::Running { .. }) = slot.map(|s| &s.stage)
            && let Some(init) = slot.and_then(|s| s.known.as_ref())
            && init.protocol_version != agent_client_protocol::schema::ProtocolVersion::V1
        {
            alerts.push(
                ui::alert("agent-acp", AlertVariant::Warning)
                    .title(crate::tr_with(
                        "It speaks ACP %{version}; u0 speaks 1. Some output may not show.",
                        &[("version", &format!("{:?}", init.protocol_version))],
                    ))
                    .into_any_element(),
            );
        }
        alerts
    }

    /// `Accounts` (`SetAgent.dc.html`): the primary `Main` row plus secondary
    /// accounts (each signed in apart with its CLI's config dir) and a
    /// collapsible `Add an account` control.
    fn agent_accounts(
        &self,
        faces: &Faces,
        host: Host,
        id: &str,
        cx: &mut Context<Self>,
    ) -> SettingsSection {
        let agent = crate::registry::instance(id).0.to_owned();
        let var = crate::registry::known(&agent).and_then(|k| k.4);
        let settings = self.settings_on(host);
        let offline = self.edited_offline();
        let held = self.held("enabled") || self.held("env");
        let mut section = SettingsSection::new(crate::tr("Accounts")).description(crate::tr(
            "Another account is the agent run again with its own sign-in and settings, side by side with this one. A thread begun in it stays with it.",
        ));
        if let Some(by) = managed(host, faces, "enabled").or_else(|| managed(host, faces, "env")) {
            section = section.action(by);
        }

        // Primary account (`Main`).
        let main_slot = self.slot(host, &agent);
        let main_auth = main_slot.map(|s| &s.auth);
        let main_badge = match main_auth {
            Some(Auth::Ready) => Some(("Signed in", BadgeVariant::Green)),
            Some(Auth::Needed(_)) => Some(("Needs sign-in", BadgeVariant::WarmGray)),
            _ => None,
        };
        let main_sub = match crate::registry::known(&agent).and_then(|k| k.5) {
            Some((folder, _)) => {
                crate::tr_with("its sign-in in ~/%{dir}", &[("dir", &folder)]).to_string()
            }
            None => self
                .here_on(host, &agent)
                .and_then(|h| h.cli.as_ref())
                .map_or_else(
                    || crate::tr("Primary account").to_string(),
                    |p| crate::tr_with("CLI at %{path}", &[("path", &Desk::shown(p))]).to_string(),
                ),
        };
        let can_logout_main = main_auth == Some(&Auth::Ready)
            && main_slot
                .filter(|s| s.running())
                .and_then(Slot::caps)
                .is_some_and(|c| c.auth.logout.is_some());
        let a_main = agent.clone();
        let a_main_out = agent.clone();
        section = section.child(
            row(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ui::text(faces, crate::tr("Main")).text_size(px(crate::style::BODY)))
                    .children(main_badge.map(|(word, tone)| {
                        Badge::new(crate::tr(word))
                            .variant(tone)
                            .size(BadgeSize::Sm)
                    })),
                Some(
                    ui::one_line(ui::text(faces, main_sub))
                        .text_size(px(crate::style::CAPTION))
                        .line_height(px(16.))
                        .text_color(theme::text2()),
                ),
            )
            .when(matches!(main_auth, Some(Auth::Needed(_))), |r| {
                r.child(
                    button(
                        "main-sign-in",
                        crate::tr("Sign in"),
                        ButtonVariant::Tertiary,
                    )
                    .disabled(offline)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pages.agent_signing_in = Some(a_main.clone());
                        this.sign_in_agent(host, &a_main, cx);
                    })),
                )
            })
            .when(can_logout_main, |r| {
                r.child(
                    button("main-log-out", crate::tr("Log out"), ButtonVariant::Ghost)
                        .disabled(offline)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.log_out(host, &a_main_out, cx)),
                        ),
                )
            }),
        );

        // Secondary accounts (when the agent CLI supports a separate config dir var).
        if let Some(var) = var {
            for (n, account) in (settings.enabled.iter())
                .filter(|e| crate::registry::instance(e).0 == agent && **e != agent)
                .enumerate()
            {
                let auth = self.slot(host, account).map(|s| &s.auth);
                let state = match auth {
                    Some(Auth::Ready) => Some(("Signed in", BadgeVariant::Green)),
                    Some(Auth::Needed(_)) => Some(("Needs sign-in", BadgeVariant::WarmGray)),
                    _ => None,
                };
                let folder = (settings.env.get(account))
                    .and_then(|env| env.get(var))
                    .cloned()
                    .flatten()
                    .unwrap_or_default();
                let acct_label = crate::registry::instance(account)
                    .1
                    .map_or_else(|| self.name_of(account), str::to_owned);
                let (sign, drop) = (account.clone(), account.clone());
                section = section.child(
                    row(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(ui::mark(faces, &self.mark_of(account), 16.))
                            .child(ui::text(faces, acct_label).text_size(px(crate::style::BODY)))
                            .children(state.map(|(word, tone)| {
                                Badge::new(crate::tr(word))
                                    .variant(tone)
                                    .size(BadgeSize::Sm)
                            })),
                        Some(
                            ui::one_line(ui::mono(
                                faces,
                                format!("{var} = {}", Desk::shown(std::path::Path::new(&folder))),
                            ))
                            .text_size(px(crate::style::CAPTION))
                            .line_height(px(16.))
                            .text_color(theme::text2()),
                        ),
                    )
                    .when(matches!(auth, Some(Auth::Needed(_))), |r| {
                        r.child(
                            button(
                                format!("sign-in-{n}"),
                                crate::tr("Sign in"),
                                ButtonVariant::Tertiary,
                            )
                            .disabled(offline)
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.pages.agent_signing_in = Some(sign.clone());
                                    this.sign_in_agent(host, &sign, cx);
                                },
                            )),
                        )
                    })
                    .child(
                        button(
                            format!("drop-account-{n}"),
                            crate::tr("Take it away"),
                            ButtonVariant::Ghost,
                        )
                        .disabled(held)
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.drop_account(host, &drop, window, cx);
                            },
                        )),
                    ),
                );
            }

            if self.pages.agent_show_add_account {
                section = section.child(
                    foot()
                        .child(
                            div().w(px(300.)).child(
                                CarbonInput::new("agent-account-input", &self.pages.account)
                                    .layer(LayerLevel::Two)
                                    .size(FieldSize::Sm)
                                    .disabled(held),
                            ),
                        )
                        .child(
                            button(
                                "add-account-confirm",
                                crate::tr("Add"),
                                ButtonVariant::Tertiary,
                            )
                            .disabled(held)
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.pages.agent_show_add_account = false;
                                    this.add_account(host, &agent, window, cx);
                                },
                            )),
                        )
                        .child(
                            button(
                                "add-account-cancel",
                                crate::tr("Cancel"),
                                ButtonVariant::Ghost,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pages.agent_show_add_account = false;
                                cx.notify();
                            })),
                        ),
                );
            } else {
                section = section.child(
                    foot().child(
                        button(
                            "add-account-open",
                            crate::tr("Add an account"),
                            ButtonVariant::Ghost,
                        )
                        .icon(CarbonIcon::Add)
                        .disabled(held)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pages.agent_show_add_account = true;
                            cx.notify();
                        })),
                    ),
                );
            }
        }
        section
    }

    /// The variables the agent `id` starts with: existing rows use `SecretField`
    /// when backed by Keychain / 1Password (`op://`) or `CarbonInput` when
    /// plain, paired with an interactive `Secret` `Checkbox`.
    fn agent_vars(
        &self,
        faces: &Faces,
        host: Host,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SettingsSection {
        let grid = || {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .py(px(8.))
                .pl(px(20.))
                .pr(px(12.))
        };
        let held = self.held("env");
        let mut section = SettingsSection::new(crate::tr("Variables")).description(crate::tr(
            "Set in the agent's environment as it starts. A secret one is kept in the macOS Keychain, never in u0's files; a value may be a 1Password reference, read by op as it starts.",
        ));
        if let Some(by) = managed(host, faces, "env") {
            section = section.action(by);
        }
        for (n, (name, value)) in self
            .settings_on(host)
            .env
            .get(id)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let (agent, var) = (id.to_owned(), name.clone());
            let is_secret =
                value.is_none() || value.as_deref().is_some_and(|v| v.starts_with("op://"));
            let value_editor: AnyElement = if is_secret {
                let source = match value.as_deref() {
                    Some(v) if v.starts_with("op://") => SecretSource::OnePassword,
                    _ => SecretSource::Plain,
                };
                let shown_val = value.clone().unwrap_or_default();
                let (desk_c, desk_s) = (cx.entity(), cx.entity());
                let (a_c, v_c) = (agent.clone(), var.clone());
                let (a_s, v_s) = (agent.clone(), var.clone());
                let mut field = SecretField::new(SharedString::from(format!(
                    "var-secret-{}-{id}-{var}-{:?}",
                    host.0, source
                )))
                .level(LayerLevel::Two)
                .source(source)
                .sources([SecretSource::Plain, SecretSource::OnePassword])
                .value(shown_val)
                .placeholder(match source {
                    SecretSource::OnePassword => "op://Vault/Item/field",
                    _ => "••••••••",
                })
                .show_labels(crate::tr("Show value"), crate::tr("Hide value"));
                if !held {
                    field = field
                        .on_change(move |text, _, cx| {
                            let (a, v) = (a_c.clone(), v_c.clone());
                            let txt = text.to_string();
                            desk_c.update(cx, |this, _| match source {
                                SecretSource::OnePassword => {
                                    if !txt.starts_with("op://") {
                                        return;
                                    }
                                    let vars = this
                                        .settings_on_mut(host)
                                        .env
                                        .entry(a.clone())
                                        .or_default();
                                    if vars.get(&v).and_then(Option::as_deref) == Some(txt.as_str())
                                    {
                                        return;
                                    }
                                    vars.insert(v, Some(txt));
                                    this.save_settings_on(host);
                                    this.let_go(host, &a);
                                    this.look_here(host);
                                }
                                SecretSource::Plain | SecretSource::Keychain => {
                                    if txt.starts_with("op://") {
                                        this.call(
                                            host,
                                            Call::Secret {
                                                account: crate::secrets::env_account(&a, &v),
                                                value: None,
                                            },
                                        );
                                        this.settings_on_mut(host)
                                            .env
                                            .entry(a.clone())
                                            .or_default()
                                            .insert(v, Some(txt));
                                        this.save_settings_on(host);
                                        this.let_go(host, &a);
                                        this.look_here(host);
                                    } else if !txt.is_empty() && !txt.chars().all(|c| c == '•') {
                                        this.call(
                                            host,
                                            Call::Secret {
                                                account: crate::secrets::env_account(&a, &v),
                                                value: Some(txt),
                                            },
                                        );
                                        this.let_go(host, &a);
                                        this.look_here(host);
                                    }
                                }
                            });
                        })
                        .on_source_change(move |src, _, cx| {
                            let (a, v) = (a_s.clone(), v_s.clone());
                            desk_s.update(cx, |this, cx| {
                                let drop_keychain = matches!(src, SecretSource::OnePassword);
                                let vars =
                                    this.settings_on_mut(host).env.entry(a.clone()).or_default();
                                match src {
                                    SecretSource::OnePassword => {
                                        vars.insert(v.clone(), Some("op://".into()));
                                    }
                                    SecretSource::Plain | SecretSource::Keychain => {
                                        vars.insert(v.clone(), None);
                                    }
                                }
                                if drop_keychain {
                                    this.call(
                                        host,
                                        Call::Secret {
                                            account: crate::secrets::env_account(&a, &v),
                                            value: None,
                                        },
                                    );
                                }
                                this.save_settings_on(host);
                                this.let_go(host, &a);
                                this.look_here(host);
                                cx.notify();
                            });
                        });
                }
                div()
                    .relative()
                    .flex_1()
                    .min_w(px(0.))
                    .when(held, |d| d.opacity(0.5))
                    .child(field)
                    .when(held, |d| {
                        d.child(div().absolute().inset_0().cursor_not_allowed().occlude())
                    })
                    .into_any_element()
            } else {
                let plain = value.clone().unwrap_or_default();
                let inp = window.use_keyed_state(
                    SharedString::from(format!("var-plain-{}-{id}-{name}", host.0)),
                    cx,
                    |window, cx| InputState::new(window, cx).default_value(plain),
                );
                let (a_b, v_b) = (agent.clone(), var.clone());
                let desk_b = cx.entity();
                window.use_keyed_state(
                    SharedString::from(format!("var-plain-sub-{}-{id}-{name}", host.0)),
                    cx,
                    |window, cx| {
                        let desk_b = desk_b.clone();
                        let (a_b, v_b) = (a_b.clone(), v_b.clone());
                        cx.subscribe_in(&inp, window, move |_, state, ev: &InputEvent, _, cx| {
                            if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                                let val = state.read(cx).value().to_string();
                                let (a, v) = (a_b.clone(), v_b.clone());
                                desk_b.update(cx, |this, cx| {
                                    if this.held("env") {
                                        return;
                                    }
                                    this.settings_on_mut(host)
                                        .env
                                        .entry(a.clone())
                                        .or_default()
                                        .insert(v, Some(val));
                                    this.save_settings_on(host);
                                    this.let_go(host, &a);
                                    this.look_here(host);
                                    cx.notify();
                                });
                            }
                        })
                    },
                );
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        CarbonInput::new(SharedString::from(format!("var-plain-inp-{n}")), &inp)
                            .layer(LayerLevel::Two)
                            .size(FieldSize::Sm)
                            .disabled(held),
                    )
                    .into_any_element()
            };

            let (a_tog, v_tog) = (agent.clone(), var.clone());
            let desk_tog = cx.entity();
            let current_plain_opt = value.clone();
            section = section.child(
                grid()
                    .child(
                        ui::one_line(ui::mono(faces, name.clone()))
                            .w(px(200.))
                            .flex_none()
                            .text_size(px(crate::style::BODY))
                            .line_height(px(20.)),
                    )
                    .child(value_editor)
                    .child(
                        Checkbox::new(SharedString::from(format!("var-sec-{n}")))
                            .label(crate::tr("Secret"))
                            .checked(is_secret)
                            .disabled(held)
                            .on_checked_change(move |make_secret, _, cx| {
                                let (a, v) = (a_tog.clone(), v_tog.clone());
                                let prev = current_plain_opt.clone();
                                desk_tog.update(cx, |this, cx| {
                                    if make_secret {
                                        if let Some(plain_val) = prev.filter(|s| !s.is_empty()) {
                                            this.call(
                                                host,
                                                Call::Secret {
                                                    account: crate::secrets::env_account(&a, &v),
                                                    value: Some(plain_val),
                                                },
                                            );
                                        }
                                        this.settings_on_mut(host)
                                            .env
                                            .entry(a.clone())
                                            .or_default()
                                            .insert(v, None);
                                    } else {
                                        if prev.is_none() {
                                            this.call(
                                                host,
                                                Call::Secret {
                                                    account: crate::secrets::env_account(&a, &v),
                                                    value: None,
                                                },
                                            );
                                        }
                                        this.settings_on_mut(host)
                                            .env
                                            .entry(a.clone())
                                            .or_default()
                                            .insert(v, Some(String::new()));
                                    }
                                    this.save_settings_on(host);
                                    this.let_go(host, &a);
                                    this.look_here(host);
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        button(
                            format!("drop-var-{n}"),
                            crate::tr_with("Take out %{name}", &[("name", &name)]),
                            ButtonVariant::Ghost,
                        )
                        .icon(CarbonIcon::Close)
                        .icon_only(true)
                        .disabled(held)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.drop_var(host, &agent, &var, cx);
                        })),
                    ),
            );
        }

        let (agent, desk) = (id.to_owned(), cx.entity());
        section.child(
            grid()
                .child(
                    div().w(px(200.)).flex_none().child(
                        CarbonInput::new("agent-var-name", &self.pages.var_name)
                            .layer(LayerLevel::Two)
                            .size(FieldSize::Sm)
                            .disabled(held),
                    ),
                )
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        CarbonInput::new("agent-var-value", &self.pages.var_value)
                            .placeholder(crate::tr("value, or op://vault/item/field"))
                            .password(self.pages.var_secret)
                            .layer(LayerLevel::Two)
                            .size(FieldSize::Sm)
                            .disabled(held),
                    ),
                )
                .child(
                    Checkbox::new("var-secret")
                        .label(crate::tr("Secret"))
                        .checked(self.pages.var_secret)
                        .disabled(held)
                        .on_checked_change(move |on, window, cx| {
                            desk.update(cx, |this, cx| {
                                this.pages.var_secret = on;
                                this.pages
                                    .var_value
                                    .update(cx, |i, cx| i.set_masked(on, window, cx));
                                cx.notify();
                            });
                        }),
                )
                .child(
                    button(
                        "add-var",
                        crate::tr("Add the variable"),
                        ButtonVariant::Ghost,
                    )
                    .icon(CarbonIcon::Add)
                    .icon_only(true)
                    .disabled(held)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_var(host, &agent, window, cx);
                    })),
                ),
        )
    }

    /// Whether the agent's new threads are given u0's tools.
    fn agent_tools(&self, host: Host, id: &str, cx: &mut Context<Self>) -> SettingsSection {
        let on = !self.settings_on(host).no_tools.iter().any(|t| t == id);
        let (agent, desk) = (id.to_owned(), cx.entity());
        SettingsSection::new(crate::tr("u0's tools")).child(
            self.srow(
                "no_tools",
                crate::tr("Give its threads u0's tools"),
                crate::tr("An MCP server for threads, diffs, PRs and tasks. Actions ask first."),
            )
            .switch(on, move |on, _, cx| {
                desk.update(cx, |this, cx| {
                    let off = &mut this.settings_on_mut(host).no_tools;
                    off.retain(|t| *t != agent);
                    if !on {
                        off.push(agent.clone());
                    }
                    this.save_settings_on(host);
                    cx.notify();
                });
            }),
        )
    }

    /// A command line of yours that starts the agent, checked as it is
    /// used; renders cleanly without raw backticks and surfaces ACP errors on
    /// the `SRow` itself.
    fn agent_command(
        &self,
        faces: &Faces,
        host: Host,
        id: &str,
        cx: &mut Context<Self>,
    ) -> SettingsSection {
        let registry = match self.entry(id).map(crate::registry::Entry::way) {
            Some(Way::Archive) => self.entry(id).map_or_else(String::new, |e| {
                let b = &e.distribution.binary[&crate::registry::platform()];
                std::iter::once(b.cmd.trim_start_matches("./").to_owned())
                    .chain(b.args.iter().cloned())
                    .collect::<Vec<_>>()
                    .join(" ")
            }),
            Some(Way::Runner { runner, package }) => format!("{runner} -y {package}"),
            _ => String::new(),
        };
        let set = self.settings_on(host);
        let custom_cmd = set.commands.get(id);
        let standalone_custom = set.custom_agents.get(id);
        let about = if let Some(ca) = standalone_custom {
            crate::tr_with(
                "Started with %{command}.",
                &[("command", &clean_cmd_preview(&ca.command))],
            )
        } else {
            match custom_cmd {
                Some(c) => crate::tr_with(
                    "Started with %{command}; clear it to go back to the registry's way.",
                    &[("command", &clean_cmd_preview(c))],
                ),
                None => crate::tr_with(
                    "Empty: the registry's way (%{command}).",
                    &[("command", &registry)],
                ),
            }
        };
        let acp_error = match (
            custom_cmd.is_some() || standalone_custom.is_some(),
            self.stage_of(host, id),
        ) {
            (true, Some(Stage::Failed(why))) => Some(SharedString::from(why)),
            _ => None,
        };
        let a = id.to_owned();
        let mut command = self
            .srow("commands", crate::tr("Command"), about)
            .error(acp_error);
        if standalone_custom.is_some() {
            command = command.also_policy_key("custom_agents");
        }
        let held = command.is_locked();
        SettingsSection::new(crate::tr("Use this command"))
            .description(crate::tr(
                "Your own command to start it; it must speak ACP over stdio.",
            ))
            .child(
                command.control(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div().w(px(240.)).font_family(faces.mono.clone()).child(
                                CarbonInput::new("agent-command-input", &self.pages.command)
                                    .layer(LayerLevel::Two)
                                    .size(FieldSize::Sm)
                                    .disabled(held),
                            ),
                        )
                        .child(
                            button(
                                "save-command",
                                crate::tr("Check that it speaks ACP"),
                                ButtonVariant::Ghost,
                            )
                            .disabled(held)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.save_command(host, &a, cx)),
                            ),
                        ),
                ),
            )
    }

    /// Model ids of yours, offered beside those the agent lists.
    fn agent_models(
        &self,
        faces: &Faces,
        host: Host,
        id: &str,
        cx: &mut Context<Self>,
    ) -> SettingsSection {
        let mut chips = div().flex().flex_wrap().gap(px(8.)).py(px(16.)).px(px(20.));
        let held = self.held("models");
        let models = self.settings_on(host).models.get(id).into_iter().flatten();
        let mut any = false;
        for (n, m) in models.enumerate() {
            any = true;
            let (agent, model, desk) = (id.to_owned(), m.clone(), cx.entity());
            chips = chips.child(
                Badge::new(m.clone())
                    .id(SharedString::from(format!("model-{n}")))
                    .variant(BadgeVariant::Blue)
                    .disabled(held)
                    .dismiss_label(crate::tr("Take it out"))
                    .on_dismiss(move |_, _, cx| {
                        desk.update(cx, |this, cx| this.drop_model(host, &agent, &model, cx));
                    }),
            );
        }
        let a = id.to_owned();
        SettingsSection::new(crate::tr("Your own models"))
            .description(crate::tr(
                "Offered in the composer too; the agent may refuse unknown ids.",
            ))
            .when_some(managed(host, faces, "models"), SettingsSection::action)
            .when(any, |s| s.child(chips))
            .child(
                foot()
                    .when(any, |d| {
                        d.border_t_1()
                            .border_color(theme::role(ColorRole::BorderSubtle01))
                    })
                    .child(
                        div().w(px(300.)).font_family(faces.mono.clone()).child(
                            CarbonInput::new("agent-model-input", &self.pages.model)
                                .layer(LayerLevel::Two)
                                .size(FieldSize::Sm)
                                .disabled(held),
                        ),
                    )
                    .child(
                        button("add-model", crate::tr("Add a model"), ButtonVariant::Ghost)
                            .icon(CarbonIcon::Add)
                            .disabled(held)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.add_model(host, &a, window, cx);
                            })),
                    ),
            )
    }
}
