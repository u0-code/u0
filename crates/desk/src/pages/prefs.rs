//! The settings that are u0's own (`General`, `New threads`, `Chat`, plus
//! routing for `Snapshots`, `Labs`, `Usage` and `Workflows`) row by row
//! (`SRow`) inside `carbon_page`.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Window, div, px,
};
use u0ui::components::alert::{Alert, AlertAction, AlertVariant};

use super::srow::{SGroup, SRow, carbon_page};
use crate::{
    desk::Desk,
    fonts::Faces,
    hub::Host,
    settings::{
        Announcements, Notify, ProjectGrouping, ProjectOrder, Quit, SendKey, Settings, Sort,
        SubagentPlace, View,
    },
};

/// Carbon `Alert` saying which keys an organization's policy locks (no Copy button).
pub(super) fn managed_banner() -> AnyElement {
    let body = crate::policy::organization().map_or_else(
        || crate::tr("Some settings are locked by policy and cannot be changed here."),
        |org| {
            crate::tr_with(
                "Some settings are locked by %{org} and cannot be changed here.",
                &[("org", &org)],
            )
        },
    );
    Alert::new("settings-managed-section")
        .variant(AlertVariant::Info)
        .full_width(true)
        .title(crate::tr("Managed by policy"))
        .words(body)
        .into_any_element()
}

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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use super::Tab;
        let defaults = Settings::default();
        match tab {
            Tab::General => {
                let locked_names: Vec<SharedString> = [
                    ("project_grouping", "Project grouping"),
                    ("project_order", "Project order"),
                    ("sort", "Thread order"),
                    ("working_section", "Working section"),
                    ("notify", "Thread notifications"),
                    ("in_app_notify", "In-app notifications"),
                    ("editor", "Files open in"),
                    ("language", "Language"),
                    ("twelve", "Time format"),
                    ("confirm-unpin", "Unpin confirmation"),
                    ("confirm-archive", "Archive confirmation"),
                    ("confirm.delete", "Delete confirmation"),
                    ("confirm-terminal", "Terminal close confirmation"),
                    ("confirm.quit", "Quit shortcut"),
                ]
                .into_iter()
                .filter_map(|(k, label)| crate::policy::locked(k).map(|_| crate::tr(label)))
                .collect();
                let banner = self.carbon_settings_banner(tab, cx).or_else(|| {
                    (!locked_names.is_empty()).then(|| {
                        let names = locked_names
                            .iter()
                            .map(AsRef::as_ref)
                            .collect::<Vec<_>>()
                            .join(", ");
                        let focus = self.pages.confirmations_focus.clone();
                        Alert::new("general-managed-alert")
                            .variant(AlertVariant::Info)
                            .full_width(true)
                            .title(crate::tr("Some settings are managed"))
                            .words(crate::tr_with(
                                "Your organization sets %{names}. Locked rows show their value and cannot be changed here.",
                                &[("names", &names)],
                            ))
                            .action(
                                AlertAction::new(crate::tr("Go to Confirmations")).on_click(
                                    move |window, cx| {
                                        focus.focus(window, cx);
                                    },
                                ),
                            )
                            .into_any_element()
                    })
                });
                let notify_choice = if self.settings.notify == Notify::Off {
                    2u8
                } else {
                    u8::from(self.settings.notify_on.finished)
                };
                let notify_def = if defaults.notify == Notify::Off {
                    2u8
                } else {
                    u8::from(defaults.notify_on.finished)
                };
                let (desk_notify_pick, desk_notify_reset) = (cx.entity(), cx.entity());
                let notify_row = self
                    .local_srow(
                        "notify",
                        crate::tr("Thread notifications"),
                        crate::tr("System notifications from threads you are not looking at."),
                    )
                    .modified(notify_choice != notify_def, move |_, cx| {
                        desk_notify_reset.update(cx, |this, cx| {
                            this.settings.notify = defaults.notify;
                            this.settings.notify_on = defaults.notify_on.clone();
                            this.save_settings();
                            cx.notify();
                        });
                    })
                    .select(
                        [
                            (crate::tr("When a thread needs me"), 0u8),
                            (crate::tr("Needs me or finishes"), 1u8),
                            (crate::tr("Off"), 2u8),
                        ],
                        &notify_choice,
                        move |picked, _, cx| {
                            desk_notify_pick.update(cx, |this, cx| {
                                match picked {
                                    0 => {
                                        if this.settings.notify == Notify::Off {
                                            this.settings.notify = Notify::Banner;
                                        }
                                        this.settings.notify_on.finished = false;
                                        this.settings.notify_on.failed = true;
                                        this.settings.notify_on.asks = true;
                                    }
                                    1 => {
                                        if this.settings.notify == Notify::Off {
                                            this.settings.notify = Notify::Banner;
                                        }
                                        this.settings.notify_on.finished = true;
                                        this.settings.notify_on.failed = true;
                                        this.settings.notify_on.asks = true;
                                    }
                                    _ => {
                                        this.settings.notify = Notify::Off;
                                    }
                                }
                                this.save_settings();
                                cx.notify();
                            });
                        },
                    );
                let in_app_checked = self.settings.in_app_notify;
                let in_app_def = defaults.in_app_notify;
                let (desk_in_app, desk_in_app_reset) = (cx.entity(), cx.entity());
                let in_app_row = self
                    .local_srow(
                        "in_app_notify",
                        crate::tr("In-app notifications"),
                        crate::tr("Toasts for threads you are not looking at."),
                    )
                    .modified(in_app_checked != in_app_def, move |_, cx| {
                        desk_in_app_reset.update(cx, |this, cx| {
                            this.settings.in_app_notify = in_app_def;
                            this.save_settings();
                            cx.notify();
                        });
                    })
                    .switch(in_app_checked, move |on, _, cx| {
                        desk_in_app.update(cx, |this, cx| {
                            this.settings.in_app_notify = on;
                            this.save_settings();
                            cx.notify();
                        });
                    });
                let (desk_working, desk_working_reset) = (cx.entity(), cx.entity());
                let working_checked = self.settings.working_section;
                let working_def = defaults.working_section;
                let working_row = self
                    .local_srow(
                        "working_section",
                        crate::tr("Working section"),
                        crate::tr("Keep threads that are running or need you at the top."),
                    )
                    .modified(working_checked != working_def, move |_, cx| {
                        desk_working_reset.update(cx, |this, cx| {
                            this.settings.working_section = working_def;
                            this.save_settings();
                            this.settings_took(cx);
                            cx.notify();
                        });
                    })
                    .switch(working_checked, move |on, _, cx| {
                        desk_working.update(cx, |this, cx| {
                            this.settings.working_section = on;
                            this.save_settings();
                            this.settings_took(cx);
                            cx.notify();
                        });
                    });
                let reveal_row = SRow::new("reveal-in", crate::tr("Reveal in"))
                    .description(crate::tr("Opens a file selected in its folder."))
                    .control(
                        div()
                            .text_size(px(crate::style::BODY))
                            .line_height(px(20.))
                            .text_color(crate::theme::text2())
                            .child(crate::tr("Finder")),
                    );
                let confirmations_anchor = div()
                    .track_focus(&self.pages.confirmations_focus)
                    .h(px(0.))
                    .w_full()
                    .into_any_element();
                let groups = vec![
                    SGroup::new(
                        crate::tr("Sidebar"),
                        vec![
                            self.global_segmented_srow(
                                "project_grouping",
                                "Project grouping",
                                "Under their project, under the machine they run on, or as one list.",
                                [
                                    ("By project", ProjectGrouping::ByProject),
                                    ("By machine", ProjectGrouping::ByMachine),
                                    ("Flat", ProjectGrouping::Flat),
                                ],
                                self.settings.project_grouping,
                                defaults.project_grouping,
                                |s, v| s.project_grouping = v,
                                false,
                                cx,
                            ),
                            self.global_select_srow(
                                "project_order",
                                "Project order",
                                "Manual keeps the order you drag in Projects.",
                                [
                                    ("Manual", ProjectOrder::Manual),
                                    ("Recent activity", ProjectOrder::Activity),
                                    ("Name", ProjectOrder::Name),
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
                                "A project's threads: by your last message, anything happening, when each began, or name. Pinned ones stay on top.",
                                [
                                    ("Your last message", Sort::Used),
                                    ("Activity", Sort::Updated),
                                    ("Began", Sort::Begun),
                                    ("Name", Sort::Name),
                                ],
                                self.settings.sort,
                                defaults.sort,
                                |s, v| s.sort = v,
                                false,
                                cx,
                            ),
                            working_row,
                        ],
                    )
                    .description(crate::tr("How projects and threads are ordered.")),
                    SGroup::new(crate::tr("Notifications"), vec![notify_row, in_app_row])
                        .description(crate::tr("When u0 tells you a thread needs you.")),
                    SGroup::new(crate::tr("Files"), vec![self.editor_srow(cx), reveal_row])
                        .description(crate::tr("Where Open in your editor opens a file.")),
                    SGroup::new(
                        crate::tr("Language and time"),
                        vec![
                            self.window_language_srow(cx),
                            self.global_segmented_srow(
                                "twelve",
                                "Time format",
                                "When a message was said, and what u0 says of times.",
                                [("12-hour", true), ("24-hour", false)],
                                self.settings.twelve,
                                defaults.twelve,
                                |s, v| s.twelve = v,
                                false,
                                cx,
                            ),
                        ],
                    )
                    .description(crate::tr("Interface language and how times are shown.")),
                    SGroup::new(
                        crate::tr("Confirmations"),
                        vec![
                            self.asks_srow(
                                "confirm-unpin",
                                "Unpin confirmation",
                                "Ask before a thread is unpinned.",
                                |c| &mut c.unpin,
                                cx,
                            ),
                            self.asks_srow(
                                "confirm-archive",
                                "Archive confirmation",
                                "Ask before a thread is archived.",
                                |c| &mut c.archive,
                                cx,
                            ),
                            self.asks_srow(
                                "confirm-delete",
                                "Delete confirmation",
                                "Ask before a thread and what was said in it are deleted.",
                                |c| &mut c.delete,
                                cx,
                            ),
                            self.asks_srow(
                                "confirm-terminal",
                                "Terminal close confirmation",
                                "Ask when a terminal still has a running process.",
                                |c| &mut c.terminal,
                                cx,
                            ),
                            self.global_select_srow(
                                "confirm-quit",
                                "Quit shortcut",
                                "What ⌘Q does while agents are working.",
                                [
                                    ("Hold ⌘Q to quit", Quit::Hold),
                                    ("Press ⌘Q twice", Quit::Double),
                                    ("Quit at once", Quit::Direct),
                                ],
                                self.settings.confirm.quit,
                                defaults.confirm.quit,
                                |s, v| s.confirm.quit = v,
                                false,
                                cx,
                            ),
                        ],
                    )
                    .description(crate::tr("Ask before actions that are hard to undo."))
                    .lead(confirmations_anchor),
                ];
                carbon_page(
                    self.page_id("settings-general"),
                    tab.title(),
                    crate::tr(
                        "Sidebar, notifications, files, language and confirmations for this app.",
                    ),
                    banner,
                    groups,
                    query,
                    faces,
                )
            }
            Tab::NewThreads => {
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
                            false,
                            cx,
                        )],
                    ),
                ];
                groups.extend(self.per_project_group(cx));
                carbon_page(
                    self.page_id("settings-new-threads"),
                    tab.title(),
                    crate::tr(
                        "What a new thread begins with, until you change it on the composer.",
                    ),
                    self.carbon_settings_banner(tab, cx),
                    groups,
                    query,
                    faces,
                )
            }
            Tab::Chat => self.chat_tab(query, faces, cx),
            Tab::Browser => self.browser_tab(query, faces, cx),
            Tab::Snapshots => self.snapshots_tab(query, faces, cx),
            Tab::Writing => self.writing_tab(query, faces, cx),
            Tab::Agents => self.agents_tab(query, faces, cx),
            Tab::Archive => self.archive_tab(query, faces, cx),
            Tab::Projects => self.projects_tab(query, faces, cx),
            Tab::SourceControl => self.source_control_tab(query, faces, cx),
            Tab::Diagnostics => self.diagnostics_tab(query, faces, cx),
            Tab::Devices => self.devices_tab(query, faces, cx),
            Tab::Tasks => self.tasks_tab(query, faces, cx),
            Tab::Workflows => div()
                .id(self.page_id("settings-workflows"))
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                .child(self.workflows_page(window, cx))
                .into_any_element(),
            Tab::Usage => div()
                .id(self.page_id("settings-usage"))
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                .child(self.usage_page(cx))
                .into_any_element(),
            Tab::Telemetry => self.telemetry_tab(query, faces, cx),
            Tab::Labs => self.labs_tab(query, faces, cx),
            Tab::About => self.about_tab(query, faces, cx),
            Tab::Worktrees => self.worktrees_tab(query, faces, cx),
            Tab::Threads => self.threads_tab(query, faces, cx),
            Tab::Diffs => self.diffs_tab(query, faces, cx),
            Tab::Simulators => self.simulators_tab(query, faces, cx),
            Tab::Secrets => self.secrets_tab(query, faces, cx),
            Tab::Appearance => self.appearance_tab(query, faces, cx),
            Tab::Keybindings => self.keybindings_tab(query, faces, cx),
            Tab::Voice => self.voice_tab(query, faces, cx),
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

    #[allow(
        clippy::too_many_arguments,
        reason = "a switch setting row binds its key, copy, current/default values and setter"
    )]
    pub(super) fn global_switch_srow(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        now: bool,
        default_val: bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> SRow {
        let desk_pick = cx.entity();
        let desk_reset = cx.entity();
        self.local_srow(id, crate::tr(title), crate::tr(about))
            .modified(now != default_val, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(&mut this.settings, default_val);
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                desk_pick.update(cx, |this, cx| {
                    set(&mut this.settings, on);
                    this.save_settings();
                    this.settings_took(cx);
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
        let any_managed = [
            "rich_composer",
            "send",
            "steer",
            "spell_check",
            "slash_skills",
            "view",
            "open_subagents",
            "announcements",
            "title_status",
        ]
        .into_iter()
        .any(|k| crate::policy::locked(k).is_some());
        let banner = self
            .carbon_settings_banner(super::Tab::Chat, cx)
            .or_else(|| any_managed.then(managed_banner));
        let desk_spell = cx.entity();
        let desk_spell_reset = cx.entity();
        let send_now = if self.settings.send == SendKey::Command {
            SendKey::Command
        } else {
            SendKey::Return
        };
        let groups = vec![
            SGroup::new(
                crate::tr("Composer"),
                vec![
                    self.global_switch_srow(
                        "rich_composer",
                        "Rich text composer",
                        "Formatting, code blocks and inline chips while you type. Off gives a plain text box.",
                        self.settings.rich_composer,
                        defaults.rich_composer,
                        |s, v| s.rich_composer = v,
                        cx,
                    ),
                    self.global_segmented_srow(
                        "send",
                        "Send shortcut",
                        "⇧↵ always adds a new line.",
                        [
                            ("↵ sends", SendKey::Return),
                            ("⌘↵ sends", SendKey::Command),
                        ],
                        send_now,
                        defaults.send,
                        |s, v| s.send = v,
                        false,
                        cx,
                    ),
                    self.global_segmented_srow(
                        "steer",
                        "What you send waits, or steers",
                        "Waiting sends it once the turn ends; Steer stops the turn and says it now.",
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
                    self.global_switch_srow(
                        "slash_skills",
                        "Show skills in slash menu",
                        "List provider and repository skills after the built-in commands.",
                        self.settings.slash_skills,
                        defaults.slash_skills,
                        |s, v| s.slash_skills = v,
                        cx,
                    ),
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
                            ("Answers only", View::Zen),
                            ("Calls that went wrong", View::Quiet),
                            ("Normal", View::Normal),
                            ("Thinking", View::Thinking),
                            ("Verbose", View::Verbose),
                        ],
                        self.settings.view,
                        defaults.view,
                        |s, v| s.view = v,
                        false,
                        cx,
                    ),
                    self.global_select_srow(
                        "open_subagents",
                        "Open subagents and side chats in",
                        "Where a subagent card or side chat opens.",
                        [
                            ("Right panel", SubagentPlace::RightPanel),
                            ("Split beside the thread", SubagentPlace::Split),
                            ("New window", SubagentPlace::NewWindow),
                        ],
                        self.settings.open_subagents,
                        defaults.open_subagents,
                        |s, v| s.open_subagents = v,
                        false,
                        cx,
                    ),
                ],
            )
            .description(crate::tr(
                "What a thread shows between your messages and the replies.",
            )),
            SGroup::new(
                crate::tr("Screen reader"),
                vec![
                    self.global_select_srow(
                        "announcements",
                        "Screen reader announcements",
                        "Read out replies and threads that need you.",
                        [
                            ("Replies and alerts", Announcements::RepliesAndAlerts),
                            ("Alerts only", Announcements::AlertsOnly),
                            ("Off", Announcements::Off),
                        ],
                        self.settings.announcements,
                        defaults.announcements,
                        |s, v| s.announcements = v,
                        false,
                        cx,
                    ),
                    self.global_switch_srow(
                        "title_status",
                        "Screen reader window title",
                        "Put the thread status in the window title.",
                        self.settings.title_status,
                        defaults.title_status,
                        |s, v| s.title_status = v,
                        cx,
                    ),
                ],
            )
            .description(crate::tr(
                "What a screen reader hears in threads. Motion and contrast are in Appearance.",
            )),
        ];
        carbon_page(
            self.page_id("settings-chat"),
            super::Tab::Chat.title(),
            crate::tr("The composer, what the transcript shows, and what a screen reader hears."),
            banner,
            groups,
            query,
            faces,
        )
    }
}
