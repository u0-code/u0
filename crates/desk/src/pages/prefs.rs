//! The settings that are u0's own, a tab each (`General`, `New threads`,
//! `Chat`, `About`) row by row (`SRow`) inside `carbon_page`.

use gpui::{AnyElement, Context, IntoElement as _, SharedString};
use u0ui::components::{alert::AlertVariant, button::ButtonVariant};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{
    desk::Desk,
    fonts::Faces,
    hub::Host,
    settings::{Notify, Quit, Settings},
    ui,
};

impl Desk {
    /// Whether the settings file currently edited did not read (`unreadable`
    /// state on `SRow`).
    pub(crate) fn edited_unreadable(&self) -> bool {
        match self.pages.on {
            Host::HERE => self.settings_refused.is_some(),
            on => self.machine(on).is_some_and(|m| m.refused.is_some()),
        }
    }

    /// Whether the server whose settings are edited is out of reach.
    pub(crate) fn edited_offline(&self) -> bool {
        self.pages.on != Host::HERE
            && self
                .machine(self.pages.on)
                .is_some_and(|m| m.up != crate::hub::Up::On)
    }

    /// Build a Carbon `SRow` wired to organization policy (`policy_key`),
    /// unreadable-settings protection, and offline-server protection for the
    /// currently selected machine (`pages.on`).
    pub(crate) fn srow(
        &self,
        id: &'static str,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
    ) -> SRow {
        SRow::new(id, title)
            .description(about)
            .policy_key(id)
            .unreadable(self.edited_unreadable())
            .disabled(self.edited_offline())
    }

    /// Build a Carbon `SRow` for local app settings (`self.settings` on this
    /// Mac), unaffected by a remote machine's reachability or project scope.
    pub(crate) fn local_srow(
        &self,
        id: &'static str,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
    ) -> SRow {
        SRow::new(id, title)
            .description(about)
            .policy_key(id)
            .unreadable(self.settings_refused.is_some())
    }

    /// Carbon-native settings page for every tab in the settings dialog.
    pub(super) fn carbon_tab(
        &self,
        tab: super::Tab,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use super::Tab;
        let defaults = Settings::default();
        match tab {
            Tab::General => {
                let any_managed = [
                    "project_order",
                    "sort",
                    "working_section",
                    "notify",
                    "awake",
                    "editor",
                    "language",
                    "twelve",
                    "snoozes",
                    "fetch_every",
                    "check_agents",
                    "confirm",
                ]
                .into_iter()
                .any(|k| crate::policy::locked(k).is_some());
                let banner = self
                    .carbon_settings_banner(tab, cx)
                    .or_else(|| any_managed.then(managed_banner));
                let groups = vec![
                    SGroup::new(
                        crate::tr("Sidebar"),
                        vec![
                            self.global_select_srow(
                                "project_order",
                                "Project order",
                                "Manual keeps the order you drag in Projects.",
                                [
                                    ("Manual", crate::settings::ProjectOrder::Manual),
                                    ("Activity", crate::settings::ProjectOrder::Activity),
                                    ("Name", crate::settings::ProjectOrder::Name),
                                ],
                                self.settings.project_order,
                                defaults.project_order,
                                |s, v| s.project_order = v,
                                false,
                                cx,
                            ),
                            self.global_select_srow(
                                "sort",
                                "Thread order",
                                "A project's threads; pinned ones stay on top.",
                                [
                                    ("Your last message", crate::settings::Sort::Used),
                                    ("Activity", crate::settings::Sort::Updated),
                                    ("Began", crate::settings::Sort::Begun),
                                    ("Name", crate::settings::Sort::Name),
                                ],
                                self.settings.sort,
                                defaults.sort,
                                |s, v| s.sort = v,
                                false,
                                cx,
                            ),
                            self.global_segmented_srow(
                                "working_section",
                                "Needs you",
                                "Threads that wait on you, above the projects.",
                                [("On top", true), ("In their project", false)],
                                self.settings.working_section,
                                defaults.working_section,
                                |s, v| s.working_section = v,
                                false,
                                cx,
                            ),
                            {
                                let desk_reset = cx.entity();
                                let def_snoozes = defaults.snoozes.clone();
                                let changed = self.settings.snoozes != def_snoozes;
                                self.local_srow(
                                    "snoozes",
                                    crate::tr("Snooze for"),
                                    crate::tr(
                                        "Comma-separated, as typed in Custom…: 1h, 5pm, tomorrow.",
                                    ),
                                )
                                .modified(changed, move |window, cx| {
                                    let joined = def_snoozes.join(", ");
                                    desk_reset.update(cx, |this, cx| {
                                        this.settings.snoozes.clone_from(&def_snoozes);
                                        this.pages
                                            .snoozes
                                            .update(cx, |i, cx| i.set_value(joined, window, cx));
                                        this.save_settings();
                                        cx.notify();
                                    });
                                })
                                .text_input(&self.pages.snoozes, faces, false)
                            },
                        ],
                    )
                    .description(crate::tr("How projects and threads are ordered.")),
                    SGroup::new(
                        crate::tr("Notifications"),
                        vec![
                            self.global_select_srow(
                                "notify",
                                "Thread notifications",
                                "From threads you are not looking at.",
                                [
                                    ("Off", Notify::Off),
                                    ("Notify", Notify::Banner),
                                    ("Notify and sound", Notify::BannerAndSound),
                                ],
                                self.settings.notify,
                                defaults.notify,
                                |s, v| s.notify = v,
                                false,
                                cx,
                            ),
                            self.told_srow(
                                "notify-finished",
                                "A turn finished",
                                "Its answer is in.",
                                |n| &mut n.finished,
                                cx,
                            ),
                            self.told_srow(
                                "notify-failed",
                                "A turn failed or was stopped",
                                "It ended in an error, or you stopped it.",
                                |n| &mut n.failed,
                                cx,
                            ),
                            self.told_srow(
                                "notify-asks",
                                "An agent asks before it goes on",
                                "A permission or a question waits on you.",
                                |n| &mut n.asks,
                                cx,
                            ),
                            {
                                let now = self.settings.awake;
                                let def = defaults.awake;
                                let desk_set = cx.entity();
                                let desk_reset = cx.entity();
                                self.local_srow(
                                    "awake",
                                    crate::tr("Keep the Mac awake while an agent works"),
                                    crate::tr("The display may still sleep."),
                                )
                                .modified(now != def, move |_, cx| {
                                    desk_reset.update(cx, |this, cx| {
                                        this.settings.awake = def;
                                        this.save_settings();
                                        this.stay_awake();
                                        cx.notify();
                                    });
                                })
                                .switch(now, move |on, _, cx| {
                                    desk_set.update(cx, |this, cx| {
                                        this.settings.awake = on;
                                        this.save_settings();
                                        this.stay_awake();
                                        cx.notify();
                                    });
                                })
                            },
                        ],
                    )
                    .description(crate::tr("When u0 tells you a thread needs you.")),
                    SGroup::new(crate::tr("Files"), vec![self.editor_srow(cx)]),
                    SGroup::new(
                        crate::tr("Language and time"),
                        vec![
                            self.window_language_srow(cx),
                            self.global_segmented_srow(
                                "twelve",
                                "Time format",
                                "When a message was said, and what u0 says of times.",
                                [("24-hour", false), ("12-hour", true)],
                                self.settings.twelve,
                                defaults.twelve,
                                |s, v| s.twelve = v,
                                false,
                                cx,
                            ),
                        ],
                    ),
                    SGroup::new(
                        crate::tr("In the background"),
                        vec![
                            self.global_select_srow(
                                "fetch_every",
                                "Fetch each project's remote every",
                                "Keeps branches and pull requests current; pulls projects set to pull.",
                                [
                                    ("Minute", Some(1)),
                                    ("5 minutes", Some(5)),
                                    ("15 minutes", Some(15)),
                                    ("Never", None),
                                ],
                                self.settings.fetch_every,
                                defaults.fetch_every,
                                |s, v| s.fetch_every = v,
                                false,
                                cx,
                            ),
                            self.global_segmented_srow(
                                "check_agents",
                                "Look for agents' new versions",
                                "An agent that stops working is updated from the ACP registry.",
                                [("Each hour", true), ("Never", false)],
                                self.settings.check_agents,
                                defaults.check_agents,
                                |s, v| s.check_agents = v,
                                false,
                                cx,
                            ),
                        ],
                    ),
                    SGroup::new(
                        crate::tr("Confirmations"),
                        vec![
                            self.asks_srow(
                                "confirm-unpin",
                                "Unpin",
                                "Ask before a thread is unpinned.",
                                |c| &mut c.unpin,
                                cx,
                            ),
                            self.asks_srow(
                                "confirm-archive",
                                "Archive",
                                "Ask before a thread is archived.",
                                |c| &mut c.archive,
                                cx,
                            ),
                            self.asks_srow(
                                "confirm-delete",
                                "Delete",
                                "Ask before a thread and what was said in it are deleted.",
                                |c| &mut c.delete,
                                cx,
                            ),
                            self.asks_srow(
                                "confirm-terminal",
                                "Close a terminal",
                                "Ask before a terminal is closed with something running in it.",
                                |c| &mut c.terminal,
                                cx,
                            ),
                            self.global_segmented_srow(
                                "confirm-quit",
                                "Quit with ⌘Q",
                                "Quit in the menu always quits at once.",
                                [
                                    ("Hold", Quit::Hold),
                                    ("Double press", Quit::Double),
                                    ("Direct", Quit::Direct),
                                ],
                                self.settings.confirm.quit,
                                defaults.confirm.quit,
                                |s, v| s.confirm.quit = v,
                                false,
                                cx,
                            ),
                        ],
                    ),
                ];
                Some(carbon_page(
                    "settings-general",
                    tab.title(),
                    crate::tr("The sidebar, notifications, files, language and confirmations."),
                    banner,
                    groups,
                    query,
                    faces,
                ))
            }
            Tab::NewThreads => {
                let scoped = self.pages.scope.is_some();
                let mut groups = vec![
                    self.everywhere_group(cx),
                    SGroup::new(
                        crate::tr("In a repository"),
                        vec![self.global_segmented_srow(
                            "worktree",
                            "A new thread works",
                            "A project can choose otherwise from its menu.",
                            [("In the folder", false), ("In a new worktree", true)],
                            self.settings.worktree,
                            defaults.worktree,
                            |s, v| s.worktree = v,
                            scoped,
                            cx,
                        )],
                    ),
                ];
                groups.extend(self.per_project_group(cx));
                Some(carbon_page(
                    "settings-new-threads",
                    tab.title(),
                    crate::tr(
                        "What a new thread begins with, until you change it on the composer.",
                    ),
                    Some(self.scoped_banners(tab, faces, cx).into_any_element()),
                    groups,
                    query,
                    faces,
                ))
            }
            Tab::Chat => Some(self.chat_tab(query, faces, cx)),
            Tab::Browser => Some(self.browser_tab(query, faces, cx)),
            Tab::Writing => Some(self.writing_tab(query, faces, cx)),
            Tab::Agents => Some(self.agents_tab(query, faces, cx)),
            Tab::Archive => Some(self.archive_tab(query, faces, cx)),
            Tab::Projects => Some(self.projects_tab(query, faces, cx)),
            Tab::SourceControl => Some(self.source_control_tab(query, faces, cx)),
            Tab::Devices => Some(self.devices_tab(query, faces, cx)),
            Tab::Diagnostics => Some(self.diagnostics_tab(query, faces, cx)),
            Tab::Tasks => Some(self.tasks_tab(query, faces, cx)),
            Tab::Telemetry => Some(self.telemetry_tab(query, faces, cx)),
            Tab::About => Some(self.about_tab(query, faces, cx)),
            Tab::Worktrees => Some(self.worktrees_tab(query, faces, cx)),
            Tab::Threads => Some(self.threads_tab(query, faces, cx)),
            Tab::Diffs => Some(self.diffs_tab(query, faces, cx)),
            Tab::Simulators => Some(self.simulators_tab(query, faces, cx)),
            Tab::Secrets => Some(self.secrets_tab(query, faces, cx)),
            Tab::Appearance => Some(self.appearance_tab(query, faces, cx)),
            Tab::Keybindings => Some(self.keybindings_tab(query, faces, cx)),
            Tab::Voice => Some(self.voice_tab(query, faces, cx)),
            Tab::Usage | Tab::Workflows => None,
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "a setting row binds its key, copy, choices, current/default values and setter"
    )]
    pub(super) fn global_segmented_srow<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        choices: [(&'static str, T); N],
        now: T,
        default_val: T,
        set: fn(&mut Settings, T),
        scoped: bool,
        cx: &mut Context<Self>,
    ) -> SRow {
        let desk_pick = cx.entity();
        let desk_reset = cx.entity();
        let translated = choices.map(|(l, v)| (crate::tr(l), v));
        self.local_srow(id, crate::tr(title), crate::tr(about))
            .disabled(scoped)
            .modified(now != default_val, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(&mut this.settings, default_val);
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .segmented(translated, now, move |picked, _, cx| {
                desk_pick.update(cx, |this, cx| {
                    set(&mut this.settings, picked);
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "a setting row binds its key, copy, choices, current/default values and setter"
    )]
    pub(super) fn global_select_srow<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        choices: [(&'static str, T); N],
        now: T,
        default_val: T,
        set: fn(&mut Settings, T),
        scoped: bool,
        cx: &mut Context<Self>,
    ) -> SRow {
        let desk_pick = cx.entity();
        let desk_reset = cx.entity();
        let translated = choices.map(|(l, v)| (crate::tr(l), v));
        self.local_srow(id, crate::tr(title), crate::tr(about))
            .disabled(scoped)
            .modified(now != default_val, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(&mut this.settings, default_val);
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .select(translated, &now, move |picked, _, cx| {
                desk_pick.update(cx, |this, cx| {
                    set(&mut this.settings, picked);
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
    }

    fn told_srow(
        &self,
        id: &'static str,
        name: &'static str,
        about: &'static str,
        of: fn(&mut crate::settings::NotifyOn) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> SRow {
        let mut copy = self.settings.notify_on.clone();
        let mut def_copy = Settings::default().notify_on;
        let now = *of(&mut copy);
        let def = *of(&mut def_copy);
        let off = self.settings.notify == Notify::Off;
        let desk_set = cx.entity();
        let desk_reset = cx.entity();
        self.local_srow(id, crate::tr(name), crate::tr(about))
            .disabled(off)
            .modified(now != def, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    *of(&mut this.settings.notify_on) = def;
                    this.save_settings();
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                desk_set.update(cx, |this, cx| {
                    *of(&mut this.settings.notify_on) = on;
                    this.save_settings();
                    cx.notify();
                });
            })
    }

    fn asks_srow(
        &self,
        id: &'static str,
        name: &'static str,
        about: &'static str,
        of: fn(&mut crate::settings::Confirm) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> SRow {
        let mut copy = self.settings.confirm.clone();
        let mut def_copy = Settings::default().confirm;
        let now = *of(&mut copy);
        let def = *of(&mut def_copy);
        let desk_set = cx.entity();
        let desk_reset = cx.entity();
        self.local_srow(id, crate::tr(name), crate::tr(about))
            .modified(now != def, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    *of(&mut this.settings.confirm) = def;
                    this.save_settings();
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                desk_set.update(cx, |this, cx| {
                    *of(&mut this.settings.confirm) = on;
                    this.save_settings();
                    cx.notify();
                });
            })
    }

    fn editor_srow(&self, cx: &mut Context<Self>) -> SRow {
        let mut choices: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("First found"), None)];
        for (command, name) in crate::desk::EDITORS {
            if self.on_path.contains(&command) || self.settings.editor.as_deref() == Some(command) {
                choices.push((name.into(), Some(command.to_owned())));
            }
        }
        let now = self.settings.editor.clone();
        let desk_pick = cx.entity();
        let desk_reset = cx.entity();
        self.local_srow(
            "editor",
            crate::tr("Files open in"),
            crate::tr("A file the agent named, an edit, or keybindings.json."),
        )
        .modified(now.is_some(), move |_, cx| {
            desk_reset.update(cx, |this, cx| {
                this.settings.editor = None;
                this.save_settings();
                this.settings_took(cx);
                cx.notify();
            });
        })
        .select(choices, &now, move |picked, _, cx| {
            desk_pick.update(cx, |this, cx| {
                this.settings.editor = picked;
                this.save_settings();
                this.settings_took(cx);
                cx.notify();
            });
        })
    }

    /// The language of u0's window: as the system's, or one chosen.
    fn window_language_srow(&self, cx: &mut Context<Self>) -> SRow {
        let mut choices = vec![(crate::tr("As the system"), None)];
        choices.extend(
            (crate::i18n::LANGUAGES.iter())
                .map(|(l, name)| ((*name).into(), Some((*l).to_owned()))),
        );
        let desk = cx.entity();
        self.local_srow(
            "language",
            crate::tr("Language"),
            crate::tr("The words of u0's window; agents' stay as they say them."),
        )
        .select(choices, &self.settings.language, move |locale, _, cx| {
            desk.update(cx, |d, cx| {
                d.settings.language = locale;
                d.save_settings();
                d.settings_took(cx);
                cx.notify();
            });
        })
    }

    fn chat_tab(&self, query: &str, faces: &Faces, cx: &mut Context<Self>) -> AnyElement {
        let defaults = Settings::default();
        let any_managed = ["send", "steer", "spell_check", "view", "paragraphs", "math"]
            .into_iter()
            .any(|k| crate::policy::locked(k).is_some());
        let banner = self
            .carbon_settings_banner(super::Tab::Chat, cx)
            .or_else(|| any_managed.then(managed_banner));
        let desk_spell = cx.entity();
        let desk_spell_reset = cx.entity();
        let groups = vec![
            SGroup::new(
                crate::tr("Composer"),
                vec![
                    self.global_segmented_srow(
                        "send",
                        "Send shortcut",
                        "Where ↵ does not send, it adds a new line.",
                        [
                            ("↵ sends", crate::settings::SendKey::Return),
                            ("⌘↵ once multiline", crate::settings::SendKey::Multiline),
                            ("⌘↵ sends", crate::settings::SendKey::Command),
                        ],
                        self.settings.send,
                        defaults.send,
                        |s, v| s.send = v,
                        false,
                        cx,
                    ),
                    self.global_segmented_srow(
                        "steer",
                        "What you send waits, or steers",
                        "Waiting sends it once the turn ends; Steer says it now.",
                        [("Waits its turn", false), ("Steer", true)],
                        self.settings.steer,
                        defaults.steer,
                        |s, v| s.steer = v,
                        false,
                        cx,
                    ),
                    self.local_srow(
                        "spell_check",
                        crate::tr("Check spelling as you type"),
                        crate::tr("Unknown words are underlined; right-click one for its guesses."),
                    )
                    .modified(
                        self.settings.spell_check != defaults.spell_check,
                        move |_, cx| {
                            desk_spell_reset.update(cx, |this, cx| {
                                this.settings.spell_check = defaults.spell_check;
                                this.save_settings();
                                this.sync_spelling(cx);
                                cx.notify();
                            });
                        },
                    )
                    .switch(self.settings.spell_check, move |on, _, cx| {
                        desk_spell.update(cx, |this, cx| {
                            this.settings.spell_check = on;
                            this.save_settings();
                            this.sync_spelling(cx);
                            cx.notify();
                        });
                    }),
                ],
            )
            .description(crate::tr("How the message box behaves while you write.")),
            SGroup::new(
                crate::tr("Transcript"),
                vec![
                    self.global_select_srow(
                        "view",
                        "Transcript view (⌃O)",
                        "How much of the agent's work a thread shows; ⌃O goes round them.",
                        [
                            ("Answers", crate::settings::View::Zen),
                            ("Quiet", crate::settings::View::Quiet),
                            ("Normal", crate::settings::View::Normal),
                            ("Thinking", crate::settings::View::Thinking),
                            ("Verbose", crate::settings::View::Verbose),
                        ],
                        self.settings.view,
                        defaults.view,
                        |s, v| s.view = v,
                        false,
                        cx,
                    ),
                    self.global_segmented_srow(
                        "paragraphs",
                        "An answer streams in",
                        "A paragraph at a time holds each back until it is whole.",
                        [("Word by word", false), ("A paragraph at a time", true)],
                        self.settings.paragraphs,
                        defaults.paragraphs,
                        |s, v| s.paragraphs = v,
                        false,
                        cx,
                    ),
                    self.global_segmented_srow(
                        "math",
                        "Math",
                        "TeX in what an agent says, $…$ and $$…$$, set as formulas.",
                        [("As written", false), ("Set as formulas", true)],
                        self.settings.math,
                        defaults.math,
                        |s, v| s.math = v,
                        false,
                        cx,
                    ),
                ],
            )
            .description(crate::tr(
                "What a thread shows between your messages and the replies.",
            )),
        ];
        carbon_page(
            "settings-chat",
            super::Tab::Chat.title(),
            crate::tr("The composer, and what the transcript shows."),
            banner,
            groups,
            query,
            faces,
        )
    }

    fn about_tab(&self, query: &str, faces: &Faces, cx: &mut Context<Self>) -> AnyElement {
        let defaults = Settings::default();
        let home = self.home.clone();
        let logs = self.home.join("logs");
        let desk_cmd = cx.entity();
        let desk_reg = cx.entity();
        let mac_rows = vec![
            SRow::new("install-command", crate::tr("The u0 command"))
                .description(crate::tr(
                    "u0 <folder> opens a folder as a project. Installed in ~/.local/bin.",
                ))
                .button(
                    crate::tr("Install command"),
                    ButtonVariant::Tertiary,
                    move |_, cx| {
                        desk_cmd.update(cx, |this, _| this.install_command());
                    },
                ),
            SRow::new("show-home", crate::tr("Where u0 keeps its files"))
                .description(Desk::shown(&self.home))
                .button(crate::tr("Show"), ButtonVariant::Tertiary, move |_, cx| {
                    cx.open_with_system(&home);
                }),
            SRow::new("show-logs", crate::tr("u0's log"))
                .description(crate::tr(
                    "A file a day in logs/: send it with a bug report.",
                ))
                .button(crate::tr("Show"), ButtonVariant::Tertiary, move |_, cx| {
                    cx.open_with_system(&logs);
                }),
            self.global_segmented_srow(
                "log_days",
                "Keep logs",
                "The days of log kept; older files go as u0 starts.",
                [("3 days", 3), ("14 days", 14), ("30 days", 30)],
                self.settings.log_days,
                defaults.log_days,
                |s, v| s.log_days = v,
                false,
                cx,
            ),
            SRow::new("open-registry", crate::tr("The agents come from"))
                .description(crate::tr("The ACP registry, read again each hour."))
                .button(crate::tr("Open"), ButtonVariant::Tertiary, move |_, cx| {
                    desk_reg.update(cx, |this, cx| {
                        this.browse("https://agentclientprotocol.com/registry", cx);
                    });
                }),
        ];
        let channel = match self.settings.channel {
            crate::update::Channel::Stable => crate::tr("Stable"),
            crate::update::Channel::Nightly => crate::tr("Nightly"),
        };
        let groups = vec![
            self.updates_group(cx),
            SGroup::new(crate::tr("u0 on this Mac"), mac_rows),
            SGroup::of(
                crate::tr("Get u0 elsewhere"),
                vec![whole_row(
                    "about-install-row",
                    "download linux",
                    super::pairing::install_u0_elsewhere_card("about-install", faces, cx),
                )],
            ),
        ];
        carbon_page(
            "settings-about",
            super::Tab::About.title(),
            format!("{} · {channel} · Apache-2.0", crate::update::this_build()).into(),
            self.carbon_settings_banner(super::Tab::About, cx),
            groups,
            query,
            faces,
        )
    }
}

/// Carbon info `Alert` shown atop pages where at least one control is locked by
/// organization policy.
pub(super) fn managed_banner() -> AnyElement {
    ui::alert("settings-managed", AlertVariant::Info)
        .title(crate::tr("Some settings are managed"))
        .words(crate::tr("Locked controls are set by your organization."))
        .into_any_element()
}
