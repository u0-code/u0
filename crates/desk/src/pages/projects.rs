//! `Settings › Projects` (`SetProjects.dc.html`): inline project overview
//! (reorderable non-archived list + scratch row), `New projects` settings, and
//! inline detail for the selected project (header, Repositories + external
//! folders, Actions from `u0.json`, and Environment variables from `Prefs::env`).

use std::path::{Path, PathBuf};

use gpui::{AnyElement, Context, Div, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        alert_dialog::AlertDialog,
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        dropdown_menu::{DropdownMenu, DropdownMenuKind, DropdownMenuSize},
        form::FieldSize,
        input::Input as CarbonInput,
        list_box::ListItem,
        menu::MenuItem,
        select::Select,
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    theme::LayerLevel,
    tokens::ColorRole,
    u0::{
        primitives::{EnvVar, KeyValueEditor, key_value_editor::is_duplicate},
        settings::{ScriptRow, ScriptRowTexts},
    },
};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{
    desk::{Desk, Place, Renaming, projects::MARKS},
    fonts::{Faces, Weighted as _},
    proto::Call,
    theme, ui,
};

impl Desk {
    /// Carbon `Projects` page (`SetProjects.dc.html`): overview list + inline selected detail.
    pub(super) fn projects_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = self.pages.on;
        let active_folders: Vec<Place> = (self.edited().folders.iter())
            .map(|f| Place::new(on, f.clone()))
            .filter(|p| !self.prefs(p).archived && !self.is_scratch(p))
            .collect();

        let selected = self
            .pages
            .project
            .clone()
            .filter(|p| p.host == on && active_folders.contains(p))
            .or_else(|| active_folders.first().cloned());

        let desk_add = cx.entity();
        let desk_clone = cx.entity();
        let desk_folders = cx.entity();
        let host_folders = self.edited().host_folders;
        let folders_locked = self.edited_locked(&["folders"]);

        let mut groups = vec![
            SGroup::of(
                crate::tr("Project overview"),
                vec![
                    whole_row(
                        "projects-list",
                        "projects overview pinned reorder scratch",
                        self.project_overview_list(&active_folders, selected.as_ref(), faces, cx),
                    ),
                    whole_row(
                        "projects-actions",
                        "add clone",
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                CarbonButton::new("projects-add", crate::tr("Add project"))
                                    .variant(ButtonVariant::Tertiary)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Add)
                                    .disabled(folders_locked)
                                    .on_click(move |_, window, cx| {
                                        desk_add.update(cx, |this, cx| {
                                            this.close_settings(window, cx);
                                            this.add_project_page(window, cx);
                                            this.palette.on = on;
                                            cx.notify();
                                        });
                                    }),
                            )
                            .child(
                                CarbonButton::new(
                                    "projects-clone",
                                    crate::tr("Clone a repository…"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .disabled(folders_locked)
                                .on_click(move |_, window, cx| {
                                    desk_clone.update(cx, |this, cx| {
                                        this.close_settings(window, cx);
                                        this.clone_page(window, cx);
                                        this.palette.on = on;
                                        this.ask_repos(on);
                                        cx.notify();
                                    });
                                }),
                            ),
                    ),
                ],
            )
            .description(crate::tr(
                "Drag to reorder. Pinned projects stay on top; archived ones leave the sidebar.",
            )),
            SGroup::new(
                crate::tr("New projects"),
                vec![
                    self.srow(
                        "projects_in",
                        crate::tr("New projects go in"),
                        crate::tr_with(
                            "%{folder}: a project made or cloned in the palette.",
                            &[("folder", &Desk::shown(&self.projects_in(on)))],
                        ),
                    )
                    .disabled(on != crate::hub::Host::HERE)
                    .button(crate::tr("Choose…"), ButtonVariant::Tertiary, {
                        let d_parent = cx.entity();
                        move |window, cx| {
                            d_parent.update(cx, |_, cx| Desk::choose_parent(window, cx));
                        }
                    }),
                    self.srow(
                        "host_folders",
                        crate::tr("Clone into host folders"),
                        crate::tr(
                            "A clone goes in <host>/<owner>/<repo> there, as ghq lays them out.",
                        ),
                    )
                    .switch(host_folders, move |on, _, cx| {
                        desk_folders.update(cx, |this, cx| {
                            this.edited_mut().host_folders = on;
                            this.save_edited();
                            cx.notify();
                        });
                    }),
                ],
            )
            .description(crate::tr(
                "Where a project made or cloned in the palette goes.",
            )),
        ];

        if let Some(folder) = &selected {
            groups.extend(self.selected_project_groups(folder, faces, cx));
        }

        carbon_page(
            self.page_id("settings-projects"),
            super::Tab::Projects.title(),
            crate::tr("Each project is a folder: one repository, several, or none."),
            self.carbon_settings_banner(super::Tab::Projects, cx),
            groups,
            query,
            faces,
        )
    }

    fn project_overview_list(
        &self,
        active_folders: &[Place],
        selected: Option<&Place>,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> Div {
        let on = self.pages.on;
        let machine_name = self
            .machine(on)
            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
        let mut folders: Vec<Place> = active_folders.to_vec();
        folders.sort_by_key(|f| !self.prefs(f).pinned);

        let scratch_count = (self.sessions.all.iter())
            .filter(|s| {
                s.host == on
                    && s.parent.is_none()
                    && s.beside.is_none()
                    && !s.is_draft()
                    && !s.meta.flags.archived
                    && (s.meta.project.as_os_str().is_empty()
                        || self.is_scratch(&Place::project_of(s)))
            })
            .count();

        let reorder_locked = self.edited_locked(&["folders", "prefs"]);

        div()
            .flex()
            .flex_col()
            .w_full()
            .children(folders.into_iter().enumerate().map(|(n, folder)| {
                let prefs = self.prefs(&folder);
                let is_selected = selected == Some(&folder);
                let open = folder.clone();
                let icon = self.icon_of(&folder);
                let threads = (self.sessions.all.iter())
                    .filter(|s| {
                        s.parent.is_none()
                            && s.beside.is_none()
                            && !s.is_draft()
                            && !s.meta.flags.archived
                            && Place::project_of(s) == folder
                    })
                    .count();
                let thread_word = crate::tr_with(
                    if threads == 1 {
                        "%{sessions} thread"
                    } else {
                        "%{sessions} threads"
                    },
                    &[("sessions", &threads)],
                );
                let dragged = Moved {
                    folder: folder.folder.clone(),
                    name: self.project_name(&folder).into(),
                };
                let onto = folder.folder.clone();
                div()
                    .id(SharedString::from(format!("project-{n}")))
                    .relative()
                    .when(!reorder_locked, |d| {
                        d.on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
                            .drag_over::<Moved>(|st, _, _, _| {
                                st.bg(theme::role(ColorRole::LayerHover01))
                            })
                            .on_drop(cx.listener(move |this, d: &Moved, _, cx| {
                                this.move_project(&d.folder, &onto, cx);
                            }))
                    })
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .h(px(52.))
                    .border_b_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .when(is_selected, |d| {
                        d.bg(theme::role(ColorRole::LayerSelected01)).child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .bottom_0()
                                .w(px(3.))
                                .bg(theme::role(ColorRole::BorderInteractive)),
                        )
                    })
                    .when(!is_selected, |d| {
                        d.hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                    })
                    .cursor_pointer()
                    .child(
                        CarbonGlyph::carbon(CarbonIcon::Draggable)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::IconSecondary))
                            .flex_none(),
                    )
                    .child(crate::desk::projects::project_icon(icon, 20.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                ui::text(faces, self.project_name(&folder))
                                    .text_size(px(crate::style::BODY))
                                    .text_color(theme::text()),
                            )
                            .child(ui::fine(faces, format!("{machine_name} · {thread_word}"))),
                    )
                    .when(prefs.pinned, |d| {
                        d.child(
                            CarbonGlyph::carbon(CarbonIcon::PinFilled)
                                .size_length(px(14.))
                                .color(theme::role(ColorRole::IconSecondary))
                                .flex_none(),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pages.project = Some(open.clone());
                        cx.notify();
                    }))
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .h(px(44.))
                    .text_color(theme::text2())
                    .child(
                        CarbonGlyph::carbon(CarbonIcon::Chat)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::IconSecondary)),
                    )
                    .child(ui::fine(
                        faces,
                        crate::tr_with(
                            "No project (scratch threads) · %{n} threads",
                            &[("n", &scratch_count)],
                        ),
                    )),
            )
    }

    fn move_project(&mut self, folder: &Path, onto: &Path, cx: &mut Context<Self>) {
        if self.edited_locked(&["folders", "prefs"]) {
            return;
        }
        let folders = &mut self.edited_mut().folders;
        let (Some(from), Some(to)) = (
            folders.iter().position(|f| f == folder),
            folders.iter().position(|f| f == onto),
        ) else {
            return;
        };
        let moved = folders.remove(from);
        folders.insert(to, moved);
        self.save_edited();
        cx.notify();
    }

    fn selected_project_groups(
        &self,
        folder: &Place,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> Vec<SGroup> {
        let name = self.project_name(folder);
        let prefs = self.prefs(folder);
        let icon = self.icon_of(folder);
        let offline = self.edited_offline();
        let prefs_locked = self.edited_locked(&["prefs"]);

        let renaming = matches!(&self.renaming, Some(Renaming::Project(f)) if f == folder);
        let marking = matches!(&self.renaming, Some(Renaming::Mark(f)) if f == folder);
        let (desk_bring, desk_archive) = (cx.entity(), cx.entity());
        let dir_arch = folder.clone();

        let title_el: AnyElement = if renaming {
            div()
                .w(px(220.))
                .child(
                    CarbonInput::new("proj-rename-input", &self.rename)
                        .placeholder(crate::tr("Name"))
                        .layer(LayerLevel::Two)
                        .size(FieldSize::Sm),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    ui::text(faces, name.clone())
                        .text_size(px(16.))
                        .weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::text()),
                )
                .child(
                    CarbonButton::new("proj-rename", crate::tr("Rename"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .disabled(prefs_locked)
                        .on_click(Self::on_project(cx, folder, |d, f, window, cx| {
                            d.begin_rename(Renaming::Project(f.clone()), window, cx);
                        })),
                )
                .into_any_element()
        };

        let header_card = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .w_full()
            .child(crate::desk::projects::project_icon(icon, 32.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(2.))
                    .child(title_el)
                    .child(ui::fine(faces, Desk::shown(&folder.folder))),
            )
            .when(marking, |d| {
                d.child(
                    div().w(px(80.)).child(
                        CarbonInput::new("proj-mark-input", &self.rename)
                            .placeholder(crate::tr("Name"))
                            .layer(LayerLevel::Two)
                            .size(FieldSize::Sm),
                    ),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        CarbonButton::new("proj-bring-in", crate::tr("Bring in threads…"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .disabled(offline)
                            .on_click({
                                let p = folder.clone();
                                move |_, window, cx| {
                                    desk_bring.update(cx, |this, cx| {
                                        this.bring_threads(&p, window, cx);
                                    });
                                }
                            }),
                    )
                    .child(Self::icon_dropdown(folder, prefs_locked, cx))
                    .child(
                        CarbonButton::new("proj-archive", crate::tr("Archive project"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .disabled(prefs_locked)
                            .on_click(move |_, _, cx| {
                                let p = dir_arch.clone();
                                desk_archive.update(cx, |this, cx| this.archive_project(&p, cx));
                            }),
                    ),
            );

        let mut agent_row = self
            .srow(
                "project-agent-row",
                crate::tr("Agent"),
                crate::tr("The agent its new threads begin with."),
            )
            .policy_key("prefs");
        let agent_locked = agent_row.is_locked();
        agent_row = agent_row.control(self.project_agent_select(folder, agent_locked, cx));

        let mut settings_rows = vec![
            whole_row("proj-header-card", name.clone(), header_card),
            agent_row.into_search_row(),
        ];
        if self
            .held
            .get(folder)
            .is_some_and(|h| h.repo || !h.repos.is_empty())
        {
            let worktree = self.settings_in(Some(folder)).worktree;
            let (desk, dir) = (cx.entity(), folder.clone());
            settings_rows.push(
                self.srow(
                    "project-worktree",
                    crate::tr("New threads"),
                    crate::tr("In the folder, or a worktree on a new branch."),
                )
                .policy_key("prefs")
                .also_policy_key("worktree")
                .segmented(
                    [
                        (crate::tr("Local"), false),
                        (crate::tr("New worktree"), true),
                    ],
                    worktree,
                    move |picked, _, cx| {
                        desk.update(cx, |d, cx| d.set_project_worktree(&dir, picked, cx));
                    },
                )
                .into_search_row(),
            );
        }
        let (dp, fp) = (cx.entity(), folder.clone());
        settings_rows.push(
            self.srow(
                "project-pinned",
                crate::tr("Pinned"),
                crate::tr("Pinned projects come first in the sidebar and in project pickers."),
            )
            .policy_key("prefs")
            .switch(prefs.pinned, move |_, _, cx| {
                dp.update(cx, |d, cx| d.toggle_project_pin(&fp, cx));
            })
            .into_search_row(),
        );
        let (du, fu) = (cx.entity(), folder.clone());
        settings_rows.push(
            self.srow(
                "project-pull",
                crate::tr("Pull its default branch"),
                crate::tr("On start and each fetch, when clean and it can fast-forward."),
            )
            .policy_key("prefs")
            .switch(prefs.pull, move |_, _, cx| {
                du.update(cx, |d, cx| d.set_prefs(&fu, cx, |p| p.pull = !p.pull));
            })
            .into_search_row(),
        );
        settings_rows.push(
            self.srow(
                "remove-project-row",
                crate::tr("Remove project"),
                crate::tr(
                    "Forgets the project and its threads here. Files on disk are not touched.",
                ),
            )
            .policy_key("folders")
            .also_policy_key("prefs")
            .button(crate::tr("Remove…"), ButtonVariant::DangerTertiary, {
                let (dr, fr) = (cx.entity(), folder.clone());
                move |window, cx| {
                    dr.update(cx, |d, cx| d.ask_remove_project(&fr, window, cx));
                }
            })
            .into_search_row(),
        );

        vec![
            SGroup::of("", settings_rows),
            self.project_repositories_group(folder, &name, cx),
            self.project_actions_group(folder, &name, cx),
            self.project_env_group(folder, &name, cx),
        ]
    }

    fn project_agent_select(
        &self,
        folder: &Place,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let prefs = self.prefs(folder);
        let current = prefs.agent.as_deref().unwrap_or("__default__");
        let mut items = vec![ListItem::labeled(
            "__default__",
            crate::tr("The one on screen"),
        )];
        for slot in self.slots_on(folder.host) {
            items.push(ListItem::labeled(
                slot.entry.id.clone(),
                self.name_of(&slot.entry.id),
            ));
        }
        let (desk, dir) = (cx.entity(), folder.clone());
        div()
            .w(px(240.))
            .child(
                Select::new("project-agent")
                    .size(FieldSize::Sm)
                    .layer(LayerLevel::Two)
                    .items(items)
                    .value(Some(SharedString::from(current.to_owned())))
                    .disabled(locked)
                    .on_value_change(move |val, _, cx| {
                        let picked = val
                            .filter(|v| v.as_ref() != "__default__")
                            .map(std::string::ToString::to_string);
                        desk.update(cx, |d, cx| d.set_project_agent(&dir, picked, cx));
                    }),
            )
            .into_any_element()
    }

    fn icon_dropdown(folder: &Place, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        let (d_auto, d_pic, d_mark) = (cx.entity(), cx.entity(), cx.entity());
        let (f_auto, f_pic, f_mark) = (folder.clone(), folder.clone(), folder.clone());
        let mut menu = DropdownMenu::new("project-icon-menu")
            .kind(DropdownMenuKind::Ghost)
            .size(DropdownMenuSize::Sm)
            .label(crate::tr("Change icon"))
            .item(
                MenuItem::item(crate::tr("Automatic")).on_select(move |_, cx| {
                    d_auto.update(cx, |d, cx| d.set_prefs(&f_auto, cx, |p| p.icon = None));
                }),
            );
        if folder.host == crate::hub::Host::HERE {
            menu = menu.item(MenuItem::item(crate::tr("Choose a picture…")).on_select(
                move |_, cx| {
                    d_pic.update(cx, |_, cx| Desk::choose_icon(&f_pic, cx));
                },
            ));
        }
        menu = menu
            .item(
                MenuItem::item(crate::tr("Letters or an emoji…")).on_select(move |window, cx| {
                    d_mark.update(cx, |d, cx| {
                        d.begin_rename(Renaming::Mark(f_mark.clone()), window, cx);
                    });
                }),
            )
            .item(MenuItem::divider());

        for (n, (name, _)) in MARKS.iter().enumerate() {
            let (d_col, f_col) = (cx.entity(), folder.clone());
            menu = menu.item(MenuItem::item(crate::tr(name)).on_select(move |_, cx| {
                #[allow(clippy::cast_possible_truncation, reason = "MARKS has 8 elements")]
                let col = n as u8;
                d_col.update(cx, |d, cx| d.mark_colour(&f_col, col, cx));
            }));
        }
        div()
            .relative()
            .when(locked, |d| d.opacity(0.5))
            .child(menu)
            .when(locked, |d| {
                d.child(div().absolute().inset_0().cursor_not_allowed().occlude())
            })
            .into_any_element()
    }

    fn project_repositories_group(
        &self,
        folder: &Place,
        project_name: &str,
        cx: &mut Context<Self>,
    ) -> SGroup {
        let unreadable = self.edited_unreadable();
        let offline = self.edited_offline();
        let prefs_locked = self.edited_locked(&["prefs"]);
        let mut rows: Vec<(SharedString, AnyElement)> = Vec::new();
        if let Some(held) = self.held.get(folder) {
            if held.repo {
                rows.push(
                    SRow::new("proj-repo-self", crate::tr("The folder itself"))
                        .description(crate::tr("Main git repository."))
                        .into_search_row(),
                );
            } else {
                for (n, r) in held.repos.iter().enumerate() {
                    let rel = r.strip_prefix(&folder.folder).unwrap_or(r);
                    let excluded = self.prefs(folder).excluded_submodules.contains(r);
                    let (desk, dir, path) = (cx.entity(), folder.clone(), r.clone());
                    rows.push(
                        SRow::new(
                            SharedString::from(format!("proj-sub-{n}")),
                            rel.display().to_string(),
                        )
                        .description(crate::tr(if excluded {
                            "Excluded from worktrees"
                        } else {
                            "Included in worktrees"
                        }))
                        .policy_key("prefs")
                        .unreadable(unreadable)
                        .disabled(offline)
                        .switch(!excluded, move |include, _, cx| {
                            let path = path.clone();
                            desk.update(cx, |d, cx| {
                                d.set_prefs(&dir, cx, |p| {
                                    p.excluded_submodules.retain(|x| x != &path);
                                    if !include {
                                        p.excluded_submodules.push(path);
                                    }
                                });
                            });
                        })
                        .into_search_row(),
                    );
                }
            }
        }
        for (n, ext) in self.prefs(folder).external_folders.iter().enumerate() {
            let (desk, dir, path) = (cx.entity(), folder.clone(), ext.clone());
            rows.push(
                SRow::new(
                    SharedString::from(format!("proj-ext-{n}")),
                    Desk::shown(ext),
                )
                .description(crate::tr("External folder"))
                .policy_key("prefs")
                .unreadable(unreadable)
                .disabled(offline)
                .button(crate::tr("Remove"), ButtonVariant::Ghost, move |_, cx| {
                    let path = path.clone();
                    desk.update(cx, |d, cx| {
                        d.set_prefs(&dir, cx, |p| p.external_folders.retain(|x| x != &path));
                    });
                })
                .into_search_row(),
            );
        }

        let (desk_ext, dir_ext) = (cx.entity(), folder.clone());
        let can_pick_external = !prefs_locked && folder.host == crate::hub::Host::HERE;
        rows.push(whole_row(
            "proj-add-external-row",
            "external folder",
            CarbonButton::new("proj-add-external", crate::tr("Add external folder"))
                .variant(ButtonVariant::Tertiary)
                .size(ButtonSize::Sm)
                .icon(CarbonIcon::Add)
                .disabled(!can_pick_external)
                .on_click(move |_, window, cx| {
                    let dir = dir_ext.clone();
                    if dir.host != crate::hub::Host::HERE {
                        return;
                    }
                    desk_ext.update(cx, |this, cx| {
                        this.pages.project = Some(dir);
                        Desk::ask_folder(
                            "Add external folder",
                            |d, f, _, _| {
                                if let Some(dir) = d.pages.project.clone()
                                    && dir.host == crate::hub::Host::HERE
                                    && !d.setting_locked_on(dir.host, &["prefs"])
                                {
                                    let prefs = d.edited_mut().prefs.entry(dir.folder).or_default();
                                    if !prefs.external_folders.contains(&f) {
                                        prefs.external_folders.push(f);
                                        d.save_edited();
                                    }
                                }
                            },
                            window,
                            cx,
                        );
                    });
                }),
        ));

        SGroup::of(
            crate::tr_with("Repositories in %{project}", &[("project", &project_name)]),
            rows,
        )
        .description(crate::tr(
            "Repositories in this folder, external folders and submodules. Worktrees are made for each one.",
        ))
    }

    fn project_actions_group(
        &self,
        folder: &Place,
        project_name: &str,
        cx: &mut Context<Self>,
    ) -> SGroup {
        let offline = self.edited_offline();
        let scripts = self
            .held
            .get(folder)
            .map_or(&[][..], |h| h.scripts.as_slice());
        let mut rows: Vec<(SharedString, AnyElement)> = scripts
            .iter()
            .enumerate()
            .map(|(ix, sc)| {
                let kind = if sc.worktree {
                    "setup"
                } else if sc.settle {
                    "settle"
                } else {
                    "run"
                };
                let (desk_del, dir_del, host) = (cx.entity(), folder.folder.clone(), folder.host);
                let mut row = ScriptRow::new(
                    SharedString::from(format!("proj-script-row-{ix}")),
                    sc.name.clone(),
                    sc.command.clone(),
                )
                .kind(kind)
                .texts(ScriptRowTexts {
                    run: std::rc::Rc::new(|name| crate::tr_with("Run %{name}", &[("name", &name)])),
                    stop: crate::tr("Stop"),
                    edit: std::rc::Rc::new(|_| crate::tr("Remove")),
                });
                if !offline {
                    row = row.on_edit(move |_, cx| {
                        let d = dir_del.clone();
                        desk_del.update(cx, |this, cx| {
                            this.call(
                                host,
                                Call::SaveScript {
                                    dir: d,
                                    at: Some(ix),
                                    script: None,
                                    key: 0,
                                },
                            );
                            cx.notify();
                        });
                    });
                }
                whole_row(
                    SharedString::from(format!("proj-script-{ix}")),
                    format!("{} {}", sc.name, sc.command),
                    row,
                )
            })
            .collect();

        if self.pages.proj_adding_action {
            let (d_save, d_cancel) = (cx.entity(), cx.entity());
            let (dir_save, host) = (folder.folder.clone(), folder.host);
            rows.push(whole_row(
                "proj-add-action-form",
                "add action script",
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .w_full()
                    .child(
                        div().w(px(140.)).child(
                            CarbonInput::new("proj-action-name", &self.pages.proj_action_name)
                                .placeholder("test")
                                .layer(LayerLevel::Two)
                                .size(FieldSize::Sm)
                                .disabled(offline),
                        ),
                    )
                    .child(
                        div().flex_1().child(
                            CarbonInput::new("proj-action-cmd", &self.pages.proj_action_cmd)
                                .placeholder("npm test")
                                .layer(LayerLevel::Two)
                                .size(FieldSize::Sm)
                                .disabled(offline),
                        ),
                    )
                    .child(
                        CarbonButton::new("proj-action-save", crate::tr("Save"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .disabled(offline)
                            .on_click(move |_, window, cx| {
                                let d = dir_save.clone();
                                d_save.update(cx, |this, cx| {
                                    let name = this
                                        .pages
                                        .proj_action_name
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_owned();
                                    let cmd = this
                                        .pages
                                        .proj_action_cmd
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_owned();
                                    if !name.is_empty() && !cmd.is_empty() {
                                        this.call(
                                            host,
                                            Call::SaveScript {
                                                dir: d,
                                                at: None,
                                                script: Some(crate::scripts::Script {
                                                    name,
                                                    command: cmd,
                                                    ..Default::default()
                                                }),
                                                key: 0,
                                            },
                                        );
                                        this.pages.proj_adding_action = false;
                                        this.pages
                                            .proj_action_name
                                            .update(cx, |i, cx| i.set_value("", window, cx));
                                        this.pages
                                            .proj_action_cmd
                                            .update(cx, |i, cx| i.set_value("", window, cx));
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        CarbonButton::new("proj-action-cancel", crate::tr("Cancel"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                d_cancel.update(cx, |this, cx| {
                                    this.pages.proj_adding_action = false;
                                    cx.notify();
                                });
                            }),
                    ),
            ));
        }

        let desk_add = cx.entity();
        let u0_json = folder.folder.join("u0.json");
        rows.push(whole_row(
            "proj-actions-footer",
            "add action u0.json",
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    CarbonButton::new("proj-add-action-btn", crate::tr("Add action"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Add)
                        .disabled(offline)
                        .on_click(move |_, _, cx| {
                            desk_add.update(cx, |this, cx| {
                                this.pages.proj_adding_action = true;
                                cx.notify();
                            });
                        }),
                )
                .when(folder.host == crate::hub::Host::HERE, |d| {
                    d.child(
                        CarbonButton::new("proj-open-u0-json", crate::tr("Open u0.json"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| cx.reveal_path(&u0_json)),
                    )
                }),
        ));

        SGroup::of(
            crate::tr_with("Actions in %{project}", &[("project", &project_name)]),
            rows,
        )
        .description(crate::tr(
            "From u0.json at the repository root. Run them from the commands drawer or the title bar.",
        ))
    }

    fn project_env_group(
        &self,
        folder: &Place,
        project_name: &str,
        cx: &mut Context<Self>,
    ) -> SGroup {
        let prefs = self.prefs(folder);
        let seed: Vec<EnvVar> = prefs
            .env
            .iter()
            .map(|(k, v)| {
                if v.starts_with("secret:") {
                    EnvVar::new(k.clone(), String::new()).secret(true)
                } else {
                    EnvVar::new(k.clone(), v.clone())
                }
            })
            .collect();
        let search_terms = prefs.env.keys().cloned().collect::<Vec<_>>().join(" ");
        let heading = crate::tr_with(
            "Environment variables in %{project}",
            &[("project", &project_name)],
        );
        let env_locked = self.edited_locked(&["prefs"]);
        let desk_kv = cx.entity();
        let dir_kv = folder.clone();
        let mut editor = KeyValueEditor::new(
            SharedString::from(format!(
                "proj-kv-{}-{}",
                folder.host.0,
                folder.folder.display()
            )),
            seed,
        )
        .label(heading.clone())
        .texts([
            crate::tr("Name"),
            crate::tr("Value"),
            crate::tr("Secret"),
            crate::tr("Duplicate name"),
            crate::tr("Add variable"),
            crate::tr("Paste .env"),
            crate::tr("value"),
        ]);
        if !env_locked {
            editor = editor.on_change(move |vars, _, cx| {
                let dir = dir_kv.clone();
                desk_kv.update(cx, |this, cx| {
                    let prev_env = this.prefs(&dir).env.clone();
                    let mut next = std::collections::BTreeMap::new();
                    for var in &vars {
                        let key = var.key.trim().to_owned();
                        if key.is_empty() || is_duplicate(&vars, &key) {
                            continue;
                        }
                        let stored = if var.secret {
                            let sec_name = prev_env
                                .get(&key)
                                .and_then(|v| v.strip_prefix("secret:"))
                                .filter(|s| !s.is_empty())
                                .unwrap_or(&key)
                                .to_owned();
                            if !var.value.is_empty() && !var.value.chars().all(|c| c == '•') {
                                let trimmed = var.value.trim();
                                let cache_key = (dir.host.0, dir.folder.clone(), sec_name.clone());
                                if this.pages.proj_sent_secrets.get(&cache_key) != Some(&var.value)
                                {
                                    this.pages
                                        .proj_sent_secrets
                                        .insert(cache_key, var.value.clone());
                                    let existing = this
                                        .pages
                                        .secret_refs
                                        .iter()
                                        .find(|r| r.name == sec_name)
                                        .cloned();
                                    let projects = match existing {
                                        Some(r) if r.projects.is_empty() => Vec::new(),
                                        Some(mut r) => {
                                            if !r.projects.contains(&dir.folder) {
                                                r.projects.push(dir.folder.clone());
                                            }
                                            r.projects
                                        }
                                        None => vec![dir.folder.clone()],
                                    };
                                    let (source, reference, value) = if trimmed.starts_with("op://")
                                    {
                                        (
                                            crate::secrets::SecretSource::OnePassword,
                                            Some(trimmed.to_owned()),
                                            None,
                                        )
                                    } else {
                                        (
                                            crate::secrets::SecretSource::Plain,
                                            None,
                                            Some(var.value.clone()),
                                        )
                                    };
                                    let entry = crate::secrets::SecretRef {
                                        name: sec_name.clone(),
                                        source,
                                        reference,
                                        projects,
                                    };
                                    match this
                                        .pages
                                        .secret_refs
                                        .iter_mut()
                                        .find(|r| r.name == sec_name)
                                    {
                                        Some(r) => *r = entry.clone(),
                                        None => this.pages.secret_refs.push(entry.clone()),
                                    }
                                    this.call(dir.host, Call::SetSecretRef { entry, value });
                                }
                            }
                            format!("secret:{sec_name}")
                        } else {
                            var.value.clone()
                        };
                        next.insert(key, stored);
                    }
                    this.set_prefs(&dir, cx, |p| p.env = next);
                });
            });
        }

        let editor_wrap = div()
            .relative()
            .w_full()
            .when(env_locked, |d| d.opacity(0.5))
            .child(editor)
            .when(env_locked, |d| {
                d.child(
                    div()
                        .id("proj-env-editor-disabled")
                        .absolute()
                        .inset_0()
                        .cursor_not_allowed()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        }),
                )
            });

        SGroup::of(
            heading,
            vec![whole_row(
                "proj-env-editor-row",
                format!("{search_terms} environment variables secret add paste .env"),
                editor_wrap,
            )],
        )
        .description(crate::tr(
            "Given to agents and actions in this project. A secret is a reference to an entry in Secrets, never a value stored here.",
        ))
    }

    fn on_project<E: 'static>(
        cx: &mut Context<Desk>,
        dir: &Place,
        f: fn(&mut Desk, &Place, &mut Window, &mut Context<Desk>),
    ) -> impl Fn(&E, &mut Window, &mut gpui::App) + 'static {
        let dir = dir.clone();
        cx.listener(move |this, _: &E, window, cx| f(this, &dir, window, cx))
    }

    /// Settings → Projects, selecting `folder` inline.
    pub fn project_settings(
        &mut self,
        folder: &Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_read_only_host(folder.host) {
            return;
        }
        self.set_settings_host(folder.host);
        self.pages.project = Some(folder.clone());
        self.open_tab(super::Tab::Projects, window, cx);
    }

    /// Ask before removing the project `folder`: its threads are forgotten
    /// here while agents and disk files stay untouched.
    pub(crate) fn ask_remove_project(
        &mut self,
        folder: &Place,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.setting_locked_on(folder.host, &["folders", "prefs"]) {
            return;
        }
        self.pages.confirm_remove_project = Some(folder.clone());
        cx.notify();
    }

    /// Carbon `AlertDialog` confirmation before removing a project.
    pub(crate) fn remove_project_dialog_overlay(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let folder = self.pages.confirm_remove_project.clone()?;
        let n = self
            .sessions
            .all
            .iter()
            .filter(|s| Place::project_of(s) == folder && s.parent.is_none())
            .count();
        let title = crate::tr_with(
            if n == 1 {
                "Remove project “%{name}” and forget its %{n} thread?"
            } else {
                "Remove project “%{name}” and forget its %{n} threads?"
            },
            &[("name", &self.project_name(&folder)), ("n", &n)],
        );
        let said = crate::tr_with(
            "Path: %{path}\nFiles on disk and the agents' own threads are kept.\nThis cannot be undone.",
            &[("path", &Desk::shown(&folder.folder))],
        );
        let (desk_open, desk_act) = (cx.entity(), cx.entity());
        Some(
            AlertDialog::new("confirm-remove-project")
                .open(true)
                .on_open_change(move |open, _, cx| {
                    if !open {
                        desk_open.update(cx, |d, cx| {
                            d.pages.confirm_remove_project = None;
                            cx.notify();
                        });
                    }
                })
                .title(title)
                .description(said)
                .action_text(crate::tr("Remove"))
                .cancel_text(crate::tr("Cancel"))
                .close_label(crate::tr("Close"))
                .on_action(move |_, cx| {
                    let target = folder.clone();
                    desk_act.update(cx, |d, cx| {
                        d.pages.confirm_remove_project = None;
                        d.remove_project(&target, cx);
                    });
                })
                .into_any_element(),
        )
    }

    fn remove_project(&mut self, folder: &Place, cx: &mut Context<Self>) {
        if self.setting_locked_on(folder.host, &["folders", "prefs"]) {
            return;
        }
        let keys: Vec<u64> = self
            .sessions
            .all
            .iter()
            .filter(|s| Place::project_of(s) == *folder && s.parent.is_none())
            .map(|s| s.key)
            .collect();
        for key in keys {
            self.keep_worktree.insert(key);
            self.forget_session(key, false, cx);
        }
        self.filter.retain(|f| f != folder);
        let settings = self.settings_on_mut(folder.host);
        settings.forget(&folder.folder);
        settings.prefs.remove(&folder.folder);
        self.closed.remove(folder);
        self.pages.project = None;
        self.save_settings_on(folder.host);
        self.save_index();
        cx.notify();
    }
}

#[derive(Clone)]
struct Moved {
    folder: PathBuf,
    name: SharedString,
}

impl gpui::Render for Moved {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        crate::sidebar::dragged_label(self.name.clone())
    }
}
