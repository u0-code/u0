//! `Settings › Projects` (`SetProjects.dc.html`): inline project overview
//! (reorderable non-archived list + scratch row), `New projects` settings, and
//! inline detail for the selected project (header, Repositories + external
//! folders, Actions from `u0.json`, and Environment variables from `Prefs::env`).

use std::path::{Path, PathBuf};

use gpui::component::WindowExt as _;
use gpui::{AnyElement, Context, Div, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        checkbox::Checkbox,
        dropdown_menu::{DropdownMenu, DropdownMenuKind, DropdownMenuSize},
        form::FieldSize,
        input::Input as CarbonInput,
        list_box::ListItem,
        menu::MenuItem,
        select::Select,
        textarea::Textarea as CarbonTextarea,
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    theme::LayerLevel,
    tokens::ColorRole,
    u0::settings::{ScriptRow, ScriptRowTexts},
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
            .filter(|p| !self.prefs(p).archived)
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
                                    .on_click(move |_, window, cx| {
                                        desk_add.update(cx, |this, cx| {
                                            this.close_settings(window, cx);
                                            this.add_project_page(window, cx);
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
                                .on_click(move |_, window, cx| {
                                    desk_clone.update(cx, |this, cx| {
                                        this.close_settings(window, cx);
                                        this.clone_page(window, cx);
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
                    .button(crate::tr("Choose…"), ButtonVariant::Tertiary, {
                        let d_parent = cx.entity();
                        move |_, cx| {
                            d_parent.update(cx, |_, cx| Desk::choose_parent(cx));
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
            ),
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
                    && s.meta.project.as_os_str().is_empty()
            })
            .count();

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
                    .filter(|s| s.parent.is_none() && Place::project_of(s) == folder)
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
                    .on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
                    .drag_over::<Moved>(|st, _, _, _| st.bg(theme::role(ColorRole::LayerHover01)))
                    .on_drop(cx.listener(move |this, d: &Moved, _, cx| {
                        this.move_project(&d.folder, &onto, cx);
                    }))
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

        let renaming = matches!(&self.renaming, Some(Renaming::Project(f)) if f == folder);
        let marking = matches!(&self.renaming, Some(Renaming::Mark(f)) if f == folder);
        let (desk_bring, desk_archive) = (cx.entity(), cx.entity());
        let dir_arch = folder.clone();

        let title_el: AnyElement = if renaming {
            div()
                .w(px(220.))
                .child(
                    CarbonInput::new("proj-rename-input", &self.rename)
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
                            .on_click({
                                let p = folder.clone();
                                move |_, window, cx| {
                                    desk_bring.update(cx, |this, cx| {
                                        this.bring_threads(&p, window, cx);
                                    });
                                }
                            }),
                    )
                    .child(Self::icon_dropdown(folder, cx))
                    .child(
                        CarbonButton::new("proj-archive", crate::tr("Archive project"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                let p = dir_arch.clone();
                                desk_archive.update(cx, |this, cx| this.archive_project(&p, cx));
                            }),
                    ),
            );

        let mut settings_rows = vec![
            whole_row("proj-header-card", name.clone(), header_card),
            self.srow(
                "project-agent-row",
                crate::tr("Agent"),
                crate::tr("The agent its new threads begin with."),
            )
            .policy_key("prefs")
            .control(self.project_agent_select(folder, cx))
            .into_search_row(),
        ];
        if self.held.get(folder).is_some_and(|h| h.repo) {
            let worktree = prefs
                .worktree
                .unwrap_or(self.settings_on(folder.host).worktree);
            let (desk, dir) = (cx.entity(), folder.clone());
            settings_rows.push(
                self.srow(
                    "project-worktree",
                    crate::tr("New threads"),
                    crate::tr("In the folder, or a worktree on a new branch."),
                )
                .policy_key("prefs")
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
            self.project_env_group(folder, &name, faces, cx),
        ]
    }

    fn project_agent_select(&self, folder: &Place, cx: &mut Context<Self>) -> AnyElement {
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
                    .on_value_change(move |val, _, cx| {
                        let picked = val
                            .filter(|v| v.as_ref() != "__default__")
                            .map(std::string::ToString::to_string);
                        desk.update(cx, |d, cx| d.set_project_agent(&dir, picked, cx));
                    }),
            )
            .into_any_element()
    }

    fn icon_dropdown(folder: &Place, cx: &mut Context<Self>) -> DropdownMenu {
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
            )
            .item(
                MenuItem::item(crate::tr("Choose a picture…")).on_select(move |_, cx| {
                    d_pic.update(cx, |_, cx| Desk::choose_icon(&f_pic, cx));
                }),
            )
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
        menu
    }

    fn project_repositories_group(
        &self,
        folder: &Place,
        project_name: &str,
        cx: &mut Context<Self>,
    ) -> SGroup {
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
        rows.push(whole_row(
            "proj-add-external-row",
            "external folder",
            CarbonButton::new("proj-add-external", crate::tr("Add external folder"))
                .variant(ButtonVariant::Tertiary)
                .size(ButtonSize::Sm)
                .icon(CarbonIcon::Add)
                .on_click(move |_, _, cx| {
                    let dir = dir_ext.clone();
                    desk_ext.update(cx, |this, cx| {
                        this.pages.project = Some(dir);
                        Desk::ask_folder(
                            &crate::tr("Add external folder"),
                            |d, f| {
                                if let Some(dir) = d.pages.project.clone() {
                                    let prefs = d.edited_mut().prefs.entry(dir.folder).or_default();
                                    if !prefs.external_folders.contains(&f) {
                                        prefs.external_folders.push(f);
                                        d.save_edited();
                                    }
                                }
                            },
                            cx,
                        );
                    });
                }),
        ));

        SGroup::of(
            crate::tr_with("Repositories in %{project}", &[("project", &project_name)]),
            rows,
        )
    }

    fn project_actions_group(
        &self,
        folder: &Place,
        project_name: &str,
        cx: &mut Context<Self>,
    ) -> SGroup {
        let cfg = crate::scripts::config(&folder.folder);
        let mut rows: Vec<(SharedString, AnyElement)> = cfg
            .scripts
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
                whole_row(
                    SharedString::from(format!("proj-script-{ix}")),
                    format!("{} {}", sc.name, sc.command),
                    ScriptRow::new(
                        SharedString::from(format!("proj-script-row-{ix}")),
                        sc.name.clone(),
                        sc.command.clone(),
                    )
                    .kind(kind)
                    .texts(ScriptRowTexts {
                        edit: std::rc::Rc::new(|_| crate::tr("Remove")),
                        ..ScriptRowTexts::default()
                    })
                    .on_edit(move |_, cx| {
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
                    }),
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
                                .layer(LayerLevel::Two)
                                .size(FieldSize::Sm),
                        ),
                    )
                    .child(
                        div().flex_1().child(
                            CarbonInput::new("proj-action-cmd", &self.pages.proj_action_cmd)
                                .layer(LayerLevel::Two)
                                .size(FieldSize::Sm),
                        ),
                    )
                    .child(
                        CarbonButton::new("proj-action-save", crate::tr("Save"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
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
    }

    fn project_env_group(
        &self,
        folder: &Place,
        project_name: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> SGroup {
        let prefs = self.prefs(folder);
        let mut rows: Vec<(SharedString, AnyElement)> = prefs
            .env
            .iter()
            .enumerate()
            .map(|(ix, (k, v))| {
                let is_secret = v.starts_with("secret:");
                let display_val = if is_secret {
                    v.strip_prefix("secret:")
                        .map_or_else(|| v.clone(), |r| format!("•••••••• ({r})"))
                } else {
                    v.clone()
                };
                let (desk_rm, dir_rm, key_rm) = (cx.entity(), folder.clone(), k.clone());
                whole_row(
                    SharedString::from(format!("proj-env-{ix}")),
                    format!("{k} env variable"),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .w_full()
                        .child(
                            ui::mono(faces, k.clone())
                                .w(px(180.))
                                .truncate()
                                .text_size(px(13.))
                                .text_color(theme::text()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w(px(0.))
                                .items_center()
                                .gap(px(8.))
                                .when(is_secret, |d| {
                                    d.child(
                                        Badge::new(crate::tr("Secret"))
                                            .variant(BadgeVariant::Blue)
                                            .size(BadgeSize::Sm),
                                    )
                                })
                                .child(
                                    ui::mono(faces, display_val)
                                        .truncate()
                                        .text_size(px(12.))
                                        .text_color(theme::text2()),
                                ),
                        )
                        .child(
                            CarbonButton::new(
                                SharedString::from(format!("proj-env-rm-{ix}")),
                                crate::tr("Remove"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                let k = key_rm.clone();
                                desk_rm.update(cx, |d, cx| {
                                    d.set_prefs(&dir_rm, cx, |p| {
                                        p.env.remove(&k);
                                    });
                                });
                            }),
                        ),
                )
            })
            .collect();

        if self.pages.proj_adding_env {
            let (d_save, d_sec, d_cancel) = (cx.entity(), cx.entity(), cx.entity());
            let dir_save = folder.clone();
            rows.push(whole_row(
                "proj-add-env-form",
                "add variable env",
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .w_full()
                    .child(
                        div().w(px(150.)).child(
                            CarbonInput::new("proj-env-name", &self.pages.proj_env_name)
                                .layer(LayerLevel::Two)
                                .size(FieldSize::Sm),
                        ),
                    )
                    .child(
                        div().flex_1().child(
                            CarbonInput::new("proj-env-val", &self.pages.proj_env_val)
                                .layer(LayerLevel::Two)
                                .size(FieldSize::Sm)
                                .password(self.pages.proj_env_secret),
                        ),
                    )
                    .child(
                        Checkbox::new("proj-env-secret")
                            .label(crate::tr("Secret"))
                            .checked(self.pages.proj_env_secret)
                            .on_checked_change(move |on, _, cx| {
                                d_sec.update(cx, |this, cx| {
                                    this.pages.proj_env_secret = on;
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        CarbonButton::new("proj-env-save", crate::tr("Save"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                let dir = dir_save.clone();
                                d_save.update(cx, |this, cx| {
                                    let k =
                                        this.pages.proj_env_name.read(cx).value().trim().to_owned();
                                    let v = this.pages.proj_env_val.read(cx).value().clone();
                                    if !k.is_empty() {
                                        let stored = if this.pages.proj_env_secret {
                                            format!("secret:{k}")
                                        } else {
                                            v.to_string()
                                        };
                                        if this.pages.proj_env_secret {
                                            this.call(
                                                dir.host,
                                                Call::SetSecretRef {
                                                    entry: crate::secrets::SecretRef {
                                                        name: k.clone(),
                                                        source:
                                                            crate::secrets::SecretSource::Keychain,
                                                        reference: None,
                                                        projects: vec![dir.folder.clone()],
                                                    },
                                                    value: Some(v.to_string()),
                                                },
                                            );
                                        }
                                        this.set_prefs(&dir, cx, |p| {
                                            p.env.insert(k, stored);
                                        });
                                        this.pages.proj_adding_env = false;
                                        this.pages
                                            .proj_env_name
                                            .update(cx, |i, cx| i.set_value("", window, cx));
                                        this.pages
                                            .proj_env_val
                                            .update(cx, |i, cx| i.set_value("", window, cx));
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        CarbonButton::new("proj-env-cancel", crate::tr("Cancel"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                d_cancel.update(cx, |this, cx| {
                                    this.pages.proj_adding_env = false;
                                    cx.notify();
                                });
                            }),
                    ),
            ));
        }

        if self.pages.proj_pasting_env {
            let (d_apply, d_cancel) = (cx.entity(), cx.entity());
            let dir_paste = folder.clone();
            rows.push(whole_row(
                "proj-paste-env-form",
                "paste .env",
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .w_full()
                    .child(
                        CarbonTextarea::new("proj-env-paste-area", &self.pages.proj_env_paste)
                            .layer(LayerLevel::Two)
                            .rows(4),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                CarbonButton::new("proj-env-paste-cancel", crate::tr("Cancel"))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .on_click(move |_, _, cx| {
                                        d_cancel.update(cx, |this, cx| {
                                            this.pages.proj_pasting_env = false;
                                            cx.notify();
                                        });
                                    }),
                            )
                            .child(
                                CarbonButton::new("proj-env-paste-add", crate::tr("Import .env"))
                                    .variant(ButtonVariant::Primary)
                                    .size(ButtonSize::Sm)
                                    .on_click(move |_, window, cx| {
                                        let dir = dir_paste.clone();
                                        d_apply.update(cx, |this, cx| {
                                            let raw =
                                                this.pages.proj_env_paste.read(cx).value().clone();
                                            let parsed: Vec<(String, String)> = raw
                                                .lines()
                                                .filter_map(|line| {
                                                    let t = line.trim();
                                                    if t.is_empty() || t.starts_with('#') {
                                                        return None;
                                                    }
                                                    let (k, v) = t.split_once('=')?;
                                                    let key = k
                                                        .trim()
                                                        .trim_start_matches("export ")
                                                        .trim();
                                                    let val = v
                                                        .trim()
                                                        .trim_matches('"')
                                                        .trim_matches('\'');
                                                    (!key.is_empty())
                                                        .then(|| (key.to_owned(), val.to_owned()))
                                                })
                                                .collect();
                                            if !parsed.is_empty() {
                                                this.set_prefs(&dir, cx, |p| {
                                                    for (k, v) in parsed {
                                                        p.env.insert(k, v);
                                                    }
                                                });
                                            }
                                            this.pages.proj_pasting_env = false;
                                            this.pages
                                                .proj_env_paste
                                                .update(cx, |t, cx| t.set_value("", window, cx));
                                            cx.notify();
                                        });
                                    }),
                            ),
                    ),
            ));
        }

        let (d_add_env, d_paste_env) = (cx.entity(), cx.entity());
        rows.push(whole_row(
            "proj-env-footer",
            "add variable paste .env",
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    CarbonButton::new("proj-add-env-btn", crate::tr("Add variable"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Add)
                        .on_click(move |_, _, cx| {
                            d_add_env.update(cx, |this, cx| {
                                this.pages.proj_adding_env = true;
                                this.pages.proj_pasting_env = false;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    CarbonButton::new("proj-paste-env-btn", crate::tr("Paste .env"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d_paste_env.update(cx, |this, cx| {
                                this.pages.proj_pasting_env = true;
                                this.pages.proj_adding_env = false;
                                cx.notify();
                            });
                        }),
                ),
        ));

        SGroup::of(
            crate::tr_with(
                "Environment variables in %{project}",
                &[("project", &project_name)],
            ),
            rows,
        )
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
        self.pages.on = folder.host;
        self.pages.project = Some(folder.clone());
        self.open_tab(super::Tab::Projects, window, cx);
    }

    /// Ask before removing the project `folder`: its threads are forgotten
    /// here while agents and disk files stay untouched.
    pub(crate) fn ask_remove_project(
        &mut self,
        folder: &Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let n = self
            .sessions
            .all
            .iter()
            .filter(|s| Place::project_of(s) == *folder && s.parent.is_none())
            .count();
        let title = crate::tr_with(
            if n == 1 {
                "Remove project “%{name}” and forget its %{n} thread?"
            } else {
                "Remove project “%{name}” and forget its %{n} threads?"
            },
            &[("name", &self.project_name(folder)), ("n", &n)],
        );
        let said = crate::tr_with(
            "Path: %{path}\nFiles on disk and the agents' own threads are kept.\nThis cannot be undone.",
            &[("path", &Desk::shown(&folder.folder))],
        );
        let (desk, folder) = (cx.entity(), folder.clone());
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (desk, folder) = (desk.clone(), folder.clone());
            alert
                .title(title.clone())
                .description(said.clone())
                .ok_text(crate::tr("Remove"))
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    desk.update(cx, |d, cx| d.remove_project(&folder, cx));
                    true
                })
        });
    }

    fn remove_project(&mut self, folder: &Place, cx: &mut Context<Self>) {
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
