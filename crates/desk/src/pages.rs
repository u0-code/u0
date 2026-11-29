//! The settings (`settings`), a dialog over the window, and its pages:
//! among them each agent's own (`agent`), where it is installed, signed in
//! to and set up.

mod agent;
mod agents;
mod archive;
mod begin;
mod browser;
mod devices;
mod diagnostics;
mod diffs;
mod flows;
pub(crate) mod forge;
mod hosts;
pub(crate) mod keybindings;
mod labs;
mod looks;
pub(crate) mod pairing;
pub(crate) mod pr;
mod prefs;
mod projects;
mod scope;
mod secrets;
mod settings;
mod simulators;
mod snapshots;
mod srow;
mod tasks;
mod telemetry;
mod theme_drawer;
mod theme_library;
mod threads;
mod updates;
mod usage;
mod voice;
mod workflows_tab;
mod worktrees;
mod writing;

pub use settings::{Tab, height as settings_height};

use std::{cell::Cell, rc::Rc};

use gpui::component::input::InputEvent;
use gpui::{Context, Entity, ScrollHandle, SharedString, Window, prelude::*};
use u0ui::components::{input::InputState, textarea::TextareaState};

use crate::{desk::Desk, settings::Settings};

/// What the pages hold as you use them: whether the settings are open,
/// their tab, what is looked for among the settings and among the
/// registry's agents, what worktree branches begin with as you write it,
/// the action whose keys are being changed, how much each part of u0's
/// home takes and what the last tidying did; on an agent's page, the
/// command of yours that starts it and a model id to add.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each bool tracks an independent UI state: dialog open, secret mask, pairing in flight, expanded theme grid"
)]
pub struct Pages {
    pub open: bool,
    pub tab: Tab,
    /// The settings sidebar's search field: what the page shown finds.
    pub settings_search: Entity<InputState>,
    pub agent_search: Entity<InputState>,
    /// The untracked files copied into a new worktree, as you write them.
    pub copy_untracked: Entity<InputState>,
    /// Your snooze presets as you write them, commas between.
    pub snoozes: Entity<InputState>,
    /// Settings › Keybindings: what is looked for among the actions, which
    /// of them show, the action whose keys are being changed with the keys
    /// recorded for it, and where they are to hold as it is typed.
    pub keys_search: Entity<InputState>,
    pub keys_show: crate::pages::keybindings::Show,
    pub editing_keys: Option<(&'static str, SharedString)>,
    pub keys_when: Entity<InputState>,
    /// The server the pages of a server's own are of: its agents,
    /// projects, tasks, sharing and what it keeps.
    pub on: crate::hub::Host,
    pub sizes: crate::tidy::StorageReport,
    pub tidied: Option<String>,
    /// The agent whose page Settings › Agents shows, if one; none, the list.
    pub agent: Option<String>,
    pub command: Entity<InputState>,
    pub model: Entity<InputState>,
    /// A variable for an agent: its name, its value (hidden as it is
    /// typed), and whether it is kept secret.
    pub var_name: Entity<InputState>,
    pub var_value: Entity<InputState>,
    pub var_secret: bool,
    /// The name of another account of an agent, as it is typed.
    pub account: Entity<InputState>,
    /// The project whose page Settings → Projects shows, if one.
    pub project: Option<crate::desk::Place>,
    /// Your instructions to the writer, by what it writes.
    pub changes: Entity<TextareaState>,
    pub titles: Entity<TextareaState>,
    pub branches: Entity<TextareaState>,
    pub transcripts: Entity<TextareaState>,
    pub guides: Entity<TextareaState>,
    /// Dictation's filler words and correction cue as you write them.
    pub fillers: Entity<InputState>,
    pub cue: Entity<InputState>,
    /// The days the usage page reads over; none, all.
    pub period: Option<u64>,
    /// Project filter on the Usage workspace page (`None` = all projects).
    pub usage_project: Option<std::path::PathBuf>,
    /// Machine filter on the Usage workspace page (`None` = all machines).
    pub usage_host: Option<crate::hub::Host>,
    /// The project the settings a project may hold are set for, as
    /// t3code's "Applying settings for"; none, everywhere.
    pub scope: Option<std::path::PathBuf>,
    /// What is known of each forge here, and a token of yours for each,
    /// as it is typed (by `forge::Host::ALL`).
    pub forges: Vec<crate::forge::Seen>,
    /// Where the server shown reads secrets from, and its named references.
    pub secret_providers: Vec<crate::secrets::SecretProvider>,
    pub(super) secret_refs: Vec<crate::secrets::SecretRef>,
    pub(super) secrets_error: Option<String>,
    pub tokens: [Entity<InputState>; 5],
    /// Themes of yours that did not read, each said.
    pub themes_refused: Vec<String>,
    /// Search query in `Settings › Appearance › Themes`: your themes, and
    /// Open VSX's.
    pub theme_search: Entity<InputState>,
    /// What Open VSX found for the search, by the query it was asked.
    pub vsx: Option<(String, Result<Vec<crate::themes::Listed>, String>)>,
    /// The extension being brought from Open VSX, by its title.
    pub vsx_adding: Option<String>,
    /// What you ask the writer for a theme with, while it is open; and
    /// whether a theme is being written.
    pub theme_ask: Option<Entity<InputState>>,
    pub theme_asked: bool,
    /// Whether `Settings › Appearance › Themes` expands beyond the first 6 cards.
    pub show_all_themes: bool,
    /// Custom theme currently open in the `600px` `Customize <Theme>` drawer.
    pub editing_theme: Option<String>,
    /// What u0 runs (the agents among it, by id and process id), and
    /// the warnings and errors in its log: Settings › Diagnostics.
    pub processes: (Vec<(String, u32)>, crate::diagnostics::Processes),
    pub troubles: Vec<crate::diagnostics::LogTrouble>,
    /// Random install id read from `telemetry.json` for About and Telemetry.
    pub install_id: Option<String>,
    /// How sharing this u0 stands, as its server last said.
    pub shared: Option<crate::share::Shared>,
    /// The named tunnel's address and token as you write them.
    pub named_host: Entity<InputState>,
    pub named_token: Entity<InputState>,
    /// The servers paired with, why `servers.json` did not read if so, the
    /// link pasted to pair with another, and whether that is under way.
    pub servers: crate::servers::Servers,
    pub servers_refused: Option<String>,
    pub pair_link: Entity<InputState>,
    pub pairing: bool,
    /// What the next pairing link made lets in.
    pub grant: crate::access::Grant,
    /// The pairing link this desk last made, when, and what it lets in:
    /// told to this desk alone.
    pub offered: Option<(String, u64, crate::access::Grant)>,
    /// The way the next pairing link names; none, the best there is.
    pub route: Option<crate::reach::Route>,
    /// Active Carbon pairing dialog (`Show Pairing Link…` / `Pair a Device…`).
    pub pairing_modal: Option<pairing::PairingModal>,
    /// Recently approved device `(label, public_key, standing)` for the green `Alert`.
    pub recently_approved: Option<(String, String, String)>,
    /// The batch each telemetry level would send, as the server last showed it.
    pub sent: [Option<String>; 4],
    /// Incremented on tab/agent/machine change so each page opens at top.
    pub(super) scroll_gen: u64,
    /// Scroll handle and reveal flag for the settings sidebar list.
    pub(super) nav_scroll: ScrollHandle,
    pub(crate) nav_scroll_to_active: Rc<Cell<bool>>,
    /// Selected step (0..=3) in Settings › Voice › Preview.
    pub(super) voice_preview_tab: usize,
    /// Feedback shown after clicking Test microphone in Settings › Voice.
    pub(super) voice_test: Option<String>,
    /// Inline editor toggle and input for `snapshots.never_capture`.
    pub(super) snap_never_editing: bool,
    pub(super) snap_never_input: Entity<InputState>,
    /// Current telemetry level selected in Settings › Telemetry (`SteppedSlider`).
    pub(super) telemetry_level: crate::telemetry::Level,
    /// Whether the Settings › Telemetry batch preview block is expanded.
    pub(super) telemetry_preview_open: bool,
    /// Whether the Settings › Telemetry "Install id reset" alert is shown.
    pub(super) telemetry_reset_alert: bool,
    /// Whether the first-run Carbon `ConsentSheet` modal is open.
    pub(super) telemetry_consent_open: bool,
    /// Focus handle on General › Confirmations for the managed alert jump button.
    pub(super) confirmations_focus: gpui::FocusHandle,
    /// Expand the ACP registry list in Settings › Agents beyond the first 7 rows.
    pub(super) show_all_agents: bool,
    /// Inline custom ACP command form in Settings › Agents.
    pub(super) show_add_custom_agent: bool,
    pub(super) custom_agent_name: Entity<InputState>,
    pub(super) custom_agent_cmd: Entity<InputState>,
    /// Inline "Add instance" picker in Settings › Agents.
    pub(super) show_add_instance: bool,
    /// Collapse the new-account input in Settings › Agent behind "Add an account".
    pub(super) agent_show_add_account: bool,
    /// Account id currently awaiting sign-in confirmation in Settings › Agent.
    pub(super) agent_signing_in: Option<String>,
    /// Inline editor toggle for `writer.guides` in Settings › Writing.
    pub(super) writing_guides_open: bool,
    /// Selected run filter in Settings › Workflows (`0 = Need you`, `1 = Going`, `2 = All`).
    pub(super) workflows_run_filter: u8,
    /// Expanded run ids in Settings › Workflows.
    pub(super) workflows_expanded: std::collections::HashSet<u64>,
    /// Helper tools and devices reported by `Event::Devices` on `self.pages.on`.
    pub(super) device_tools: Vec<crate::devices::ToolStatus>,
    pub(super) device_list: Vec<crate::devices::Device>,
    /// Archive subtab (`0 = Threads`, `1 = Projects`) and filter (`0 = All`, `1 = Archived by you`, `2 = Not brought in`).
    pub(super) archive_subtab: u8,
    pub(super) archive_filter: u8,
    pub(super) worktree_dir_input: Entity<InputState>,
    pub(crate) worktrees_missing: Option<std::path::PathBuf>,
    pub(crate) local_port: u16,
    pub(super) branch_template_input: Entity<InputState>,
    pub(super) otlp_input: Entity<InputState>,
    /// Devices subtab (`0 = This Mac, shared`, `1 = Macs this one controls`).
    pub(super) devices_subtab: u8,
    /// Inline add-reference state in Settings › Secrets.
    pub(super) secrets_adding: bool,
    pub(super) secret_new_name: Entity<InputState>,
    pub(super) secret_new_val: Entity<InputState>,
    pub(super) secret_new_op: bool,
    /// Toggle for inline snooze presets editor in Settings › Threads.
    pub(super) threads_snooze_open: bool,
    /// Forge host whose token input is currently expanded in Source control.
    pub(super) hosts_editing: Option<crate::forge::Host>,
    /// Inline add-action form & remove-project confirmation in Settings › Projects.
    pub(super) proj_adding_action: bool,
    pub(super) proj_action_name: Entity<InputState>,
    pub(super) proj_action_cmd: Entity<InputState>,
    pub(super) confirm_remove_project: Option<crate::desk::Place>,
    /// Open state of `AlertDialog` confirmations inside Settings tabs.
    pub(super) confirm_reset_keys: bool,
    pub(super) confirm_clear_website_data: bool,
    pub(super) confirm_delete_task: bool,
    /// Pending draft-replace confirmation for `Desk::begin_about`.
    pub(crate) pending_about: Option<(u64, crate::desk::Place, Option<String>, crate::desk::Fill)>,
    /// Pending composer-replace confirmation for `u0://` link prompts.
    pub(crate) pending_link_prompt: Option<String>,
}

impl Pages {
    pub fn new(settings: &Settings, window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let field = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Desk>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(crate::tr(placeholder)))
        };
        let settings_search = field("Search settings", window, cx);
        // Filter the open page first (including an open Agent subpage);
        // if the active page has no hits, advance to the first matching tab.
        cx.subscribe_in(
            &settings_search,
            window,
            |this, input, _: &InputEvent, window, cx| {
                let query = input.read(cx).value().trim().to_owned();
                if !query.is_empty() {
                    let current_matches = if let Some(aid) = (this.pages.tab == Tab::Agents)
                        .then_some(this.pages.agent.as_deref())
                        .flatten()
                    {
                        this.agent_page_matches(this.pages.on, aid, &query)
                    } else {
                        this.settings_tab_matches(this.pages.tab, &query, cx)
                    };
                    if !current_matches
                        && let Some(first) = Tab::NAV_ORDER
                            .into_iter()
                            .find(|&t| this.settings_tab_matches(t, &query, cx))
                    {
                        if !matches!(first, Tab::Threads | Tab::Worktrees) {
                            this.pages.scope = None;
                        }
                        this.pages.tab = first;
                        this.pages.agent = None;
                        this.pages.scroll_gen = this.pages.scroll_gen.wrapping_add(1);
                        this.pages.nav_scroll_to_active.set(true);
                        this.tab_shown(first, window, cx);
                    }
                }
                cx.notify();
            },
        )
        .detach();
        let agent_search = field("Search the ACP registry", window, cx);
        cx.subscribe(&agent_search, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let theme_search = field("Search themes and Open VSX", window, cx);
        cx.subscribe(&theme_search, |this, _, _: &InputEvent, cx| {
            this.search_vsx(cx);
            cx.notify();
        })
        .detach();
        let copy_untracked = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(".env")
                .default_value(settings.copy_untracked.clone())
        });
        cx.subscribe(&copy_untracked, |this, input, e: &InputEvent, cx| {
            if let InputEvent::Change = e {
                if this.edited_offline()
                    || this.edited_unreadable()
                    || crate::policy::current().is_err()
                    || crate::policy::locked("copy_untracked").is_some()
                {
                    return;
                }
                let next = input.read(cx).value().trim().to_owned();
                let current = this.pages.scope.as_ref().map_or_else(
                    || this.edited().copy_untracked.clone(),
                    |p| this.edited().of(p).copy_untracked,
                );
                if next != current {
                    match this.pages.scope.clone() {
                        Some(p) => this.edited_mut().hold(&p, |s| s.copy_untracked = next),
                        None => this.edited_mut().copy_untracked = next,
                    }
                    this.save_edited();
                    this.settings_took(cx);
                    cx.notify();
                }
            }
        })
        .detach();
        let snoozes = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::tr("1h, tomorrow"))
                .default_value(settings.snoozes.join(", "))
        });
        cx.subscribe(&snoozes, |this, input, e: &InputEvent, cx| {
            if let InputEvent::Change = e {
                if this.settings_refused.is_some()
                    || crate::policy::current().is_err()
                    || crate::policy::locked("snoozes").is_some()
                {
                    return;
                }
                let next: Vec<String> = (input.read(cx).value().split(','))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                if this.settings.snoozes != next {
                    this.settings.snoozes = next;
                    this.save_settings();
                }
            }
        })
        .detach();
        let keys_search = field("Search commands, or type keys like ⌘J", window, cx);
        cx.subscribe(&keys_search, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let snap_never_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::tr("1Password, Keychain Access"))
                .default_value(settings.snapshots.never_capture.join(", "))
        });
        cx.subscribe(&snap_never_input, |this, input, e: &InputEvent, cx| {
            if let InputEvent::Change = e {
                if this.settings_refused.is_some()
                    || crate::policy::current().is_err()
                    || crate::policy::locked("snapshots.never_capture").is_some()
                    || crate::policy::locked("snapshots").is_some()
                {
                    return;
                }
                let next: Vec<String> = (input.read(cx).value().split(','))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                if this.settings.snapshots.never_capture != next {
                    this.settings.snapshots.never_capture = next;
                    this.save_settings();
                }
            }
        })
        .detach();
        let keys_when = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&keys_when, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let wt_default = settings
            .worktrees
            .as_ref()
            .map_or_else(|| "~/.u0/worktrees".into(), |p| Desk::shown(p));
        let worktree_dir_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("~/.u0/worktrees")
                .default_value(wt_default)
        });
        cx.subscribe(&worktree_dir_input, |this, input, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                if this.edited_offline()
                    || this.edited_unreadable()
                    || crate::policy::current().is_err()
                    || crate::policy::locked("worktrees").is_some()
                {
                    return;
                }
                let on = this.pages.on;
                let raw = input.read(cx).value().trim().to_owned();
                let default_wt = this.home_on(on).join("worktrees");
                let expanded = if raw.is_empty() || raw == "~/.u0/worktrees" {
                    None
                } else {
                    Some(this.expand_on_host(on, &raw))
                };
                let next = expanded.filter(|p| *p != default_wt);
                if this.edited().worktrees != next {
                    this.edited_mut().worktrees = next;
                    this.check_worktrees_dir();
                    this.save_edited();
                    cx.notify();
                }
            }
        })
        .detach();
        let branch_template_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("{type}/{thread}")
                .default_value(settings.branch_template.clone())
        });
        cx.subscribe(&branch_template_input, |this, input, e: &InputEvent, cx| {
            if let InputEvent::Change = e {
                if this.edited_offline()
                    || this.edited_unreadable()
                    || crate::policy::current().is_err()
                    || crate::policy::locked("branch_template").is_some()
                {
                    return;
                }
                let next = input.read(cx).value().trim().to_owned();
                let current = this.pages.scope.as_ref().map_or_else(
                    || this.edited().branch_template.clone(),
                    |p| this.edited().of(p).branch_template,
                );
                if !next.is_empty() && next != current {
                    match this.pages.scope.clone() {
                        Some(p) => this.edited_mut().hold(&p, |s| s.branch_template = next),
                        None => this.edited_mut().branch_template = next,
                    }
                    this.save_edited();
                    this.settings_took(cx);
                    cx.notify();
                }
            }
        })
        .detach();
        let otlp_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("http://localhost:4318")
                .default_value(settings.otlp_endpoint.clone().unwrap_or_default())
        });
        cx.subscribe(&otlp_input, |this, input, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                if this.edited_offline()
                    || this.edited_unreadable()
                    || crate::policy::current().is_err()
                    || crate::policy::locked("otlp_endpoint").is_some()
                {
                    return;
                }
                let raw = input.read(cx).value().trim().to_owned();
                let next = (!raw.is_empty()).then_some(raw);
                if this.edited().otlp_endpoint != next {
                    this.edited_mut().otlp_endpoint = next;
                    this.save_edited();
                    cx.notify();
                }
            }
        })
        .detach();
        let secret_new_val = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::tr("Secret value or op://vault/item/field"))
                .masked(true)
        });
        Self {
            open: false,
            tab: Tab::General,
            settings_search,
            agent_search,
            copy_untracked,
            snoozes,
            keys_search,
            keys_show: crate::pages::keybindings::Show::All,
            editing_keys: None,
            keys_when,
            sizes: crate::tidy::StorageReport::default(),
            tidied: None,
            agent: None,
            command: field("/path/to/agent --acp", window, cx),
            model: field("a model id", window, cx),
            var_name: field("NAME", window, cx),
            account: field("Work", window, cx),
            var_value: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(crate::tr("value, or op://vault/item/field"))
                    .masked(true)
            }),
            var_secret: true,
            project: None,
            period: Some(7),
            usage_project: None,
            usage_host: None,
            scope: None,
            forges: Vec::new(),
            secret_providers: Vec::new(),
            secret_refs: Vec::new(),
            secrets_error: None,
            themes_refused: Vec::new(),
            theme_search,
            vsx: None,
            vsx_adding: None,
            theme_ask: None,
            theme_asked: false,
            show_all_themes: false,
            editing_theme: None,
            processes: Default::default(),
            troubles: Vec::new(),
            install_id: None,

            tokens: crate::forge::Host::ALL.map(|_| {
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(crate::tr("a token"))
                        .masked(true)
                })
            }),
            on: crate::hub::Host::HERE,
            shared: None,
            named_host: field("u0.example.com", window, cx),
            named_token: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(crate::tr("Tunnel token"))
                    .masked(true)
            }),
            servers: crate::servers::Servers::default(),
            servers_refused: None,
            sent: Default::default(),
            scroll_gen: 0,
            nav_scroll: ScrollHandle::default(),
            nav_scroll_to_active: Rc::new(Cell::new(false)),
            voice_preview_tab: 0,
            voice_test: None,
            snap_never_editing: false,
            snap_never_input,
            telemetry_level: settings.telemetry.unwrap_or(crate::telemetry::Level::Off),
            telemetry_preview_open: false,
            telemetry_reset_alert: false,
            telemetry_consent_open: false,
            confirmations_focus: cx.focus_handle(),
            show_all_agents: false,
            show_add_custom_agent: false,
            custom_agent_name: field("My agent", window, cx),
            custom_agent_cmd: field("/usr/local/bin/my-agent --acp", window, cx),
            show_add_instance: false,
            agent_show_add_account: false,
            agent_signing_in: None,
            writing_guides_open: false,
            workflows_run_filter: 2,
            workflows_expanded: std::collections::HashSet::new(),
            device_tools: Vec::new(),
            device_list: Vec::new(),
            archive_subtab: 0,
            archive_filter: 0,
            worktree_dir_input,
            worktrees_missing: None,
            local_port: 0,
            branch_template_input,
            otlp_input,
            devices_subtab: 0,
            secrets_adding: false,
            secret_new_name: field("API_KEY", window, cx),
            secret_new_val,
            secret_new_op: false,
            threads_snooze_open: false,
            hosts_editing: None,
            proj_adding_action: false,
            proj_action_name: field("test", window, cx),
            proj_action_cmd: field("npm test", window, cx),
            confirm_remove_project: None,
            confirm_reset_keys: false,
            confirm_clear_website_data: false,
            confirm_delete_task: false,
            pair_link: field("u0://pair?host=…", window, cx),
            pairing: false,
            grant: crate::access::Grant::default(),
            offered: None,
            route: None,
            pairing_modal: None,
            recently_approved: None,
            changes: instructions_field(
                &settings.writer.changes,
                "As the repository's recent commits do",
                "writer.changes",
                |w| &mut w.changes,
                window,
                cx,
            ),
            titles: instructions_field(
                &settings.writer.titles,
                "What it is about, in 3 to 8 words",
                "writer.titles",
                |w| &mut w.titles,
                window,
                cx,
            ),
            branches: instructions_field(
                &settings.writer.branches,
                "2 to 6 words, lower case, joined by hyphens",
                "writer.branches",
                |w| &mut w.branches,
                window,
                cx,
            ),
            transcripts: instructions_field(
                &settings.writer.transcripts,
                "Correct what was misheard, take out fillers, punctuate",
                "writer.transcripts",
                |w| &mut w.transcripts,
                window,
                cx,
            ),
            guides: instructions_field(
                &settings.writer.guides,
                "Group the files by what they do, the riskiest first",
                "writer.guides",
                |w| &mut w.guides,
                window,
                cx,
            ),
            fillers: voice_field(
                &settings.voice.fillers,
                "voice.fillers",
                |v| &mut v.fillers,
                window,
                cx,
            ),
            cue: voice_field(
                &settings.voice.correction_cue,
                "voice.correction_cue",
                |v| &mut v.correction_cue,
                window,
                cx,
            ),
            pending_about: None,
            pending_link_prompt: None,
        }
    }
}

/// A field for your instructions to the writer, written with `set` as
/// you type.
fn instructions_field(
    now: &str,
    placeholder: &'static str,
    key: &'static str,
    set: fn(&mut crate::settings::Writer) -> &mut String,
    window: &mut Window,
    cx: &mut Context<Desk>,
) -> Entity<TextareaState> {
    let input = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(2, 8)
            .placeholder(crate::tr(placeholder))
            .default_value(now.to_owned())
    });
    cx.subscribe(&input, move |this, input, e: &InputEvent, cx| {
        if let InputEvent::Change = e {
            if this.writer_key_locked(key) {
                return;
            }
            let trimmed = input.read(cx).value().trim().to_owned();
            let slot = set(&mut this.edited_mut().writer);
            if *slot != trimmed {
                *slot = trimmed;
                this.save_edited();
            }
        }
    })
    .detach();
    input
}

/// A field for one of dictation's settings, written with `set` as you
/// type.
fn voice_field(
    now: &str,
    key: &'static str,
    set: fn(&mut crate::settings::Voice) -> &mut String,
    window: &mut Window,
    cx: &mut Context<Desk>,
) -> Entity<InputState> {
    let input = cx.new(|cx| InputState::new(window, cx).default_value(now.to_owned()));
    cx.subscribe(&input, move |this, input, e: &InputEvent, cx| {
        if let InputEvent::Change = e {
            if this.settings_refused.is_some()
                || crate::policy::current().is_err()
                || crate::policy::locked(key).is_some()
                || crate::policy::locked("voice").is_some()
            {
                return;
            }
            let trimmed = input.read(cx).value().trim().to_owned();
            let slot = set(&mut this.settings.voice);
            if *slot != trimmed {
                *slot = trimmed;
                this.save_settings();
            }
        }
    })
    .detach();
    input
}
