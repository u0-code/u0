//! Settings → Projects, as t3code's: the projects, each a click from its
//! page, where it is named, its icon shown, the agent and the way of
//! working its new sessions take chosen, pinned, archived, or removed.

use std::path::{Path, PathBuf};

use gpui::component::{
    Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Input,
    menu::{DropdownMenu as _, PopupMenuItem},
};
use gpui::{AnyElement, Context, Div, SharedString, Window, div, prelude::*, px};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{
    desk::{Desk, Place, Renaming},
    fonts::Faces,
    theme, ui,
};

impl Desk {
    /// The projects, each a row that opens its page; archived ones too.
    /// With a project chosen, its page.
    pub(super) fn projects_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(folder) = self.pages.project.clone() {
            return self.project_page(&folder, query, faces, cx);
        }
        let desk_folders = cx.entity();
        let host_folders = self.edited().host_folders;
        let groups = vec![
            SGroup::of(
                "",
                vec![
                    whole_row(
                        "projects-list",
                        "projects folders pinned archived",
                        self.project_list(faces, cx),
                    ),
                    whole_row(
                        "projects-actions",
                        "add clone",
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                super::srow::button(
                                    "projects-add",
                                    crate::tr("Add project"),
                                    ui::Weight::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.close_settings(window, cx);
                                        this.add_project_page(window, cx);
                                    },
                                )),
                            )
                            .child(
                                super::srow::button(
                                    "projects-clone",
                                    crate::tr("Clone a repository…"),
                                    ui::Weight::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.close_settings(window, cx);
                                        this.clone_page(window, cx);
                                    },
                                )),
                            ),
                    ),
                ],
            ),
            SGroup::new(
                crate::tr("New projects"),
                vec![
                    SRow::new("projects-in-row", crate::tr("New projects go in"))
                        .description(crate::tr_with(
                            "%{folder}: a project made or cloned in the palette.",
                            &[("folder", &Desk::shown(&self.projects_in(self.pages.on)))],
                        ))
                        .control(
                            // macOS's folder picker shows this Mac's folders.
                            super::srow::button(
                                "projects-in",
                                crate::tr("Choose…"),
                                ui::Weight::Secondary,
                            )
                            .on_click(cx.listener(|_, _, _, cx| Desk::choose_parent(cx))),
                        ),
                    SRow::new("host-folders", crate::tr("Clone into host folders"))
                        .description(crate::tr(
                            "A clone goes in <host>/<owner>/<repo> there, as ghq lays them out.",
                        ))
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
        carbon_page(
            "settings-projects",
            super::Tab::Projects.title(),
            crate::tr("Each project is a folder: one repository, several, or none."),
            self.carbon_settings_banner(super::Tab::Projects, cx),
            groups,
            query,
            faces,
        )
    }

    /// The projects, each a row that opens its page, with its threads
    /// counted; dragged onto another, it goes before it, in the order the
    /// sidebar keeps by hand.
    fn project_list(&self, faces: &Faces, cx: &mut Context<Self>) -> Div {
        let on = self.pages.on;
        let mut folders: Vec<Place> = (self.edited().folders.iter())
            .map(|f| Place::new(on, f.clone()))
            .collect();
        folders.sort_by_key(|f| (self.prefs(f).archived, !self.prefs(f).pinned));
        div()
            .flex()
            .flex_col()
            .w_full()
            .children(folders.into_iter().enumerate().map(|(n, folder)| {
                let prefs = self.prefs(&folder);
                let open = folder.clone();
                let icon = self.icon_of(&folder);
                let threads = (self.sessions.all.iter())
                    .filter(|s| s.parent.is_none() && Place::project_of(s) == folder)
                    .count();
                let threads = crate::tr_with(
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
                    .on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
                    .drag_over::<Moved>(|st, _, _, _| st.bg(theme::row_hover()))
                    .on_drop(cx.listener(move |this, d: &Moved, _, cx| {
                        this.move_project(&d.folder, &onto, cx);
                    }))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(4.))
                    .h(px(52.))
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::row_hover()))
                    .child(crate::desk::projects::project_icon(icon, 16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                ui::text(faces, self.project_name(&folder))
                                    .text_size(px(crate::style::LABEL)),
                            )
                            .child(ui::fine(
                                faces,
                                format!("{} · {threads}", Desk::shown(&folder.folder)),
                            )),
                    )
                    .when(prefs.pinned, |d| {
                        d.child(ui::fine(faces, crate::tr("Pinned")))
                    })
                    .when(prefs.archived, |d| {
                        d.child(ui::fine(faces, crate::tr("Archived")))
                    })
                    .child(ui::icon("chevron-right", 12.).text_color(theme::faint()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pages.project = Some(open.clone());
                        cx.notify();
                    }))
            }))
    }

    /// Put the project `folder` before `onto` among the server's
    /// projects, the order they keep by hand.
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

    /// One project's page.
    fn project_page(
        &self,
        folder: &Place,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut rows: Vec<(SharedString, AnyElement)> = vec![
            whole_row(
                "project-back",
                "",
                div().flex().child(
                    Button::new("all-projects")
                        .ghost()
                        .small()
                        .icon(ui::glyph("chevron-left"))
                        .label(crate::tr("Projects"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pages.project = None;
                            cx.notify();
                        })),
                ),
            ),
            SRow::new("project-name", crate::tr("Name"))
                .description(crate::tr("What the sidebar calls it."))
                .control(self.project_name_control(folder, faces, cx))
                .into_search_row(),
            SRow::new("project-icon-row", crate::tr("Icon"))
                .description(crate::tr(
                    "An image, or letters or an emoji on a colour. Automatic uses its own icon.",
                ))
                .control(self.icon_control(folder, self.icon_of(folder), cx))
                .into_search_row(),
            SRow::new("project-agent-row", crate::tr("Agent"))
                .description(crate::tr("The agent its new threads begin with."))
                .control(self.project_agent(folder, cx))
                .into_search_row(),
        ];
        if self.held.get(folder).is_some_and(|h| h.repo) {
            let worktree = self
                .prefs(folder)
                .worktree
                .unwrap_or(self.settings_on(folder.host).worktree);
            let (desk, dir) = (cx.entity(), folder.clone());
            rows.push(
                SRow::new("project-worktree", crate::tr("New threads"))
                    .description(crate::tr("In the folder, or a worktree on a new branch."))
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
        let prefs = self.prefs(folder);
        let switch =
            |id: &'static str,
             title: &'static str,
             about: &'static str,
             on: bool,
             flip: fn(&mut Desk, &Place, &mut Window, &mut Context<Desk>)| {
                let (desk, dir) = (cx.entity(), folder.clone());
                SRow::new(id, crate::tr(title))
                    .description(crate::tr(about))
                    .switch(on, move |_, window, cx| {
                        desk.update(cx, |d, cx| flip(d, &dir, window, cx));
                    })
                    .into_search_row()
            };
        rows.push(switch(
            "project-pinned",
            "Pinned",
            "Pinned projects come first in the sidebar and in project pickers.",
            prefs.pinned,
            |d, f, _, cx| d.toggle_project_pin(f, cx),
        ));
        rows.push(switch(
            "project-pull",
            "Pull its default branch",
            "On start and each fetch, when clean and it can fast-forward.",
            prefs.pull,
            |d, f, _, cx| d.set_prefs(f, cx, |p| p.pull = !p.pull),
        ));
        rows.push(switch(
            "project-archived",
            "Archived",
            "Hidden from the sidebar and pickers. Threads and files are kept.",
            prefs.archived,
            |d, f, _, cx| {
                if d.prefs(f).archived {
                    d.restore_project(f, cx);
                } else {
                    d.archive_project(f, cx);
                }
            },
        ));
        let danger = SRow::new("remove-project-row", crate::tr("Remove project"))
            .description(crate::tr(
                "Forgets the project and its threads here. Files on disk are not touched.",
            ))
            .control(
                Button::new("remove-project")
                    .danger()
                    .small()
                    .label(crate::tr("Remove…"))
                    .on_click(Self::on_project(cx, folder, Desk::ask_remove_project)),
            );
        let mut groups = vec![SGroup::of("", rows)];
        groups.extend(self.repositories(folder));
        groups.push(SGroup::new(
            crate::tr("Checkouts"),
            self.checkouts(folder, cx),
        ));
        groups.push(SGroup::new(crate::tr("Danger zone"), vec![danger]));
        carbon_page(
            "settings-project",
            self.project_name(folder).into(),
            Desk::shown(&folder.folder).into(),
            self.carbon_settings_banner(super::Tab::Projects, cx),
            groups,
            query,
            faces,
        )
    }

    /// The project's name, and the way to rename it, or the field it is
    /// renamed in.
    fn project_name_control(
        &self,
        folder: &Place,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if matches!(&self.renaming, Some(Renaming::Project(f)) if f == folder) {
            return div()
                .w(px(220.))
                .child(Input::new(&self.rename).small())
                .into_any_element();
        }
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(ui::text(faces, self.project_name(folder)).text_size(px(crate::style::LABEL)))
            .child(
                Button::new("rename-project")
                    .ghost()
                    .small()
                    .label(crate::tr("Rename"))
                    .on_click(Self::on_project(cx, folder, |d, f, window, cx| {
                        d.begin_rename(Renaming::Project(f.clone()), window, cx);
                    })),
            )
            .into_any_element()
    }

    /// The agent the project's new sessions begin with, and the menu of
    /// those there are.
    fn project_agent(&self, folder: &Place, cx: &mut Context<Self>) -> AnyElement {
        let prefs = self.prefs(folder);
        let agent_name = prefs.agent.as_deref().map_or_else(
            || crate::tr("The one on screen").to_string(),
            |a| self.name_of(a),
        );
        let desk = cx.entity();
        let (menu_dir, menu_agent) = (folder.clone(), prefs.agent.clone());
        let agents: Vec<(Option<String>, String)> =
            std::iter::once((None, crate::tr("The one on screen").to_string()))
                .chain(
                    self.slots_on(folder.host)
                        .map(|s| (Some(s.entry.id.clone()), self.name_of(&s.entry.id))),
                )
                .collect();
        Button::new("project-agent")
            .outline()
            .small()
            .label(agent_name)
            .dropdown_menu(move |mut menu, _, _| {
                for (id, name) in &agents {
                    let (desk, dir, id) = (desk.clone(), menu_dir.clone(), id.clone());
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(menu_agent == id)
                            .on_click(move |_, _, cx| {
                                desk.update(cx, |d, cx| d.set_project_agent(&dir, id.clone(), cx));
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }

    /// The repositories the project's folder holds, as it was found to:
    /// itself, or each inside it. None for a folder of none.
    fn repositories(&self, folder: &Place) -> Option<SGroup> {
        let held = self.held.get(folder)?;
        let rows: Vec<SRow> = if held.repo {
            vec![
                SRow::new("project-repo-self", crate::tr("The folder itself"))
                    .description(crate::tr("One repository.")),
            ]
        } else {
            (held.repos.iter())
                .enumerate()
                .map(|(n, r)| {
                    let shown = r.strip_prefix(&folder.folder).unwrap_or(r);
                    SRow::new(
                        SharedString::from(format!("project-repo-{n}")),
                        shown.display().to_string(),
                    )
                })
                .collect()
        };
        (!rows.is_empty()).then(|| {
            SGroup::new(crate::tr("Repositories"), rows).description(crate::tr(
                "Each has its own changes, commits and pull request in the Diff tab.",
            ))
        })
    }

    /// Where the project is checked out: its folder, and each of u0's
    /// worktrees of it, with the sessions in it, each one removable.
    fn checkouts(&self, folder: &Place, cx: &mut Context<Self>) -> Vec<SRow> {
        let mut worktrees: Vec<(crate::git::Worktree, u64, usize)> = Vec::new();
        for s in self
            .sessions
            .all
            .iter()
            .filter(|s| Place::project_of(s) == *folder)
        {
            let Some(wt) = &s.meta.worktree else { continue };
            match worktrees.iter_mut().find(|(w, ..)| w.path == wt.path) {
                Some((.., n)) => *n += 1,
                None => worktrees.push((wt.clone(), s.key, 1)),
            }
        }
        let mut rows = vec![
            SRow::new("checkout-main", Desk::shown(&folder.folder))
                .description(crate::tr("The project's own folder.")),
        ];
        for (n, (wt, key, sessions)) in worktrees.into_iter().enumerate() {
            let about = crate::tr_with(
                if sessions == 1 {
                    "%{branch} · %{sessions} thread"
                } else {
                    "%{branch} · %{sessions} threads"
                },
                &[("branch", &wt.branch), ("sessions", &sessions)],
            );
            rows.push(
                SRow::new(
                    SharedString::from(format!("checkout-{n}")),
                    Desk::shown(&wt.path),
                )
                .description(about)
                .control(
                    Button::new(SharedString::from(format!("remove-checkout-{n}")))
                        .ghost()
                        .small()
                        .label(crate::tr("Remove"))
                        .tooltip(crate::tr(
                            "Its branch is kept; one with changes not committed is refused",
                        ))
                        .on_click(cx.listener(move |this, _, _, _| {
                            this.remove_checkout(wt.clone(), key);
                        })),
                ),
            );
        }
        rows
    }

    /// The project's icon, and the menu that changes it; its mark's
    /// letters typed in place.
    fn icon_control(
        &self,
        folder: &Place,
        icon: Option<crate::settings::Icon>,
        cx: &mut Context<Self>,
    ) -> Div {
        use crate::desk::projects::MARKS;
        let marking = matches!(&self.renaming, Some(Renaming::Mark(f)) if f == folder);
        let (desk, dir) = (cx.entity(), folder.clone());
        let menu = Button::new("project-icon")
            .outline()
            .small()
            .label(crate::tr("Change"))
            .dropdown_menu(move |mut menu, _, _| {
                let on = |f: fn(&mut Desk, &Place, &mut Window, &mut Context<Desk>)| {
                    let (desk, dir) = (desk.clone(), dir.clone());
                    move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut gpui::App| {
                        desk.update(cx, |d, cx| f(d, &dir, window, cx));
                    }
                };
                menu = menu
                    .item(
                        PopupMenuItem::new(crate::tr("Automatic")).on_click(on(|d, f, _, cx| {
                            d.set_prefs(f, cx, |p| p.icon = None);
                        })),
                    )
                    .item(
                        PopupMenuItem::new(crate::tr("Choose a picture…"))
                            .on_click(on(|_, f, _, cx| Desk::choose_icon(f, cx))),
                    )
                    .item(
                        PopupMenuItem::new(crate::tr("Letters or an emoji…")).on_click(on(
                            |d, f, w, cx| {
                                d.begin_rename(Renaming::Mark(f.clone()), w, cx);
                            },
                        )),
                    )
                    .separator();
                for (n, (name, _)) in MARKS.iter().enumerate() {
                    let (desk, dir) = (desk.clone(), dir.clone());
                    menu = menu.item(PopupMenuItem::new(crate::tr(name)).on_click(
                        move |_, _, cx| {
                            desk.update(cx, |d, cx| d.mark_colour(&dir, n as u8, cx));
                        },
                    ));
                }
                menu
            });
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(crate::desk::projects::project_icon(icon, 20.))
            .when(marking, |d| {
                d.child(div().w(px(80.)).child(Input::new(&self.rename).small()))
            })
            .child(menu)
    }

    /// A listener doing `f` to the project `dir`, whatever its event.
    fn on_project<E: 'static>(
        cx: &mut Context<Desk>,
        dir: &Place,
        f: fn(&mut Desk, &Place, &mut Window, &mut Context<Desk>),
    ) -> impl Fn(&E, &mut Window, &mut gpui::App) + 'static {
        let dir = dir.clone();
        cx.listener(move |this, _: &E, window, cx| f(this, &dir, window, cx))
    }

    /// Settings → Projects, at the page of `folder`.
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

    /// Ask before removing the project `folder`, in t3code's words: its
    /// sessions are forgotten here, the agents keep theirs.
    pub(crate) fn ask_remove_project(
        &mut self,
        folder: &Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui::component::WindowExt as _;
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

    /// Take the project `folder` off the list, and forget its sessions
    /// and their records; their worktrees and the files are left alone.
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

/// A project being dragged in the list, to its place among the others.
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
