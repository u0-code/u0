//! `Settings › Worktrees` (`SetWorktrees.dc.html`): where worktrees live,
//! branch template naming (`{type}/{thread}`), base, untracked copy, submodules,
//! `u0.json` setup action, cleanup rules (`worktree_cleanup`,
//! `keep_dirty_worktrees`), and the multi-select `Worktrees on <Machine>` `DataTable`.

use std::path::PathBuf;

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        data_table::{
            BatchAction, DataTable, DataTableColumn, DataTableRow, DataTableText, TableSize,
        },
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle},
        form::FieldSize,
        input::Input as CarbonInput,
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    theme::LayerLevel,
};

use super::{
    Tab,
    srow::{SGroup, SRow, carbon_page, whole_row},
};
use crate::{
    desk::Desk,
    fonts::Faces,
    hub::Host,
    settings::{Settings, Submodules, WorktreeBase, WorktreeCleanup},
};

impl Desk {
    /// Carbon `Worktrees` page (`SetWorktrees.dc.html`).
    pub(super) fn worktrees_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scope = self.pages.scope.clone();
        let scoped = scope.is_some();
        let effective = scope
            .as_ref()
            .map_or_else(|| self.edited().clone(), |p| self.edited().of(p));
        let global = self.edited();
        let defaults = Settings::default();

        let setup_cmd = scope
            .as_ref()
            .or_else(|| global.folders.first())
            .and_then(|dir| {
                crate::scripts::config(dir)
                    .scripts
                    .into_iter()
                    .find(|s| s.worktree)
                    .map(|s| s.command)
            });
        let desk_proj = cx.entity();
        let setup_row = SRow::new("worktree-setup", crate::tr("Setup action"))
            .description(
                setup_cmd.unwrap_or_else(|| crate::tr("None configured in u0.json.").to_string()),
            )
            .button(
                crate::tr("Edit in Projects"),
                ButtonVariant::Ghost,
                move |window, cx| {
                    desk_proj.update(cx, |this, cx| {
                        this.pick_settings_tab(Tab::Projects, window, cx);
                    });
                },
            );

        let creating = SGroup::new(
            crate::tr("Creating worktrees"),
            vec![
                self.worktree_location_srow(scoped, faces, cx),
                self.text_srow(
                    "branch_template",
                    "Worktree branch naming",
                    "Template using {type}, {thread}, {user}, {date}. Default: {type}/{thread}.",
                    |p| &p.branch_template_input,
                    |s| &mut s.branch_template,
                    faces,
                    cx,
                ),
                self.own_srow_select(
                    "worktree_from",
                    "New worktrees start from",
                    "Where a thread names no branch of its own.",
                    [
                        ("The remote's default, fetched", WorktreeBase::OriginDefault),
                        ("Your own default branch", WorktreeBase::LocalMain),
                        ("Where the folder is", WorktreeBase::CurrentBranch),
                    ],
                    |s| s.worktree_from,
                    |s, v| s.worktree_from = v,
                    cx,
                ),
                self.text_srow(
                    "copy_untracked",
                    "Copy untracked files",
                    "Comma-separated paths copied from your checkout into each new worktree.",
                    |p| &p.copy_untracked,
                    |s| &mut s.copy_untracked,
                    faces,
                    cx,
                ),
                self.own_srow_select(
                    "submodules",
                    "Submodules",
                    "How far a new worktree's submodules are checked out.",
                    [
                        ("Initialize and update", Submodules::Recursive),
                        ("Top level only", Submodules::Top),
                        ("Skip", Submodules::Skip),
                    ],
                    |s| s.submodules,
                    |s, v| s.submodules = v,
                    cx,
                ),
                setup_row,
            ],
        )
        .description(crate::tr(
            "Where new worktrees go and what they begin with.",
        ));

        let (d_keep1, d_keep2, d_keep3) = (cx.entity(), cx.entity(), cx.entity());
        let scope_name = scope.as_ref().map(|p| {
            SharedString::from(
                self.project_name(&crate::desk::Place::new(self.pages.on, p.clone())),
            )
        });
        let keep_dirty_row = self
            .srow(
                "keep_dirty_worktrees",
                crate::tr("Keep worktrees with local changes"),
                crate::tr("Never remove a worktree that still holds uncommitted edits."),
            )
            .project_override(
                scoped && effective.keep_dirty_worktrees != global.keep_dirty_worktrees,
                scope_name,
                crate::tr(if global.keep_dirty_worktrees {
                    "On"
                } else {
                    "Off"
                }),
                move |_, cx| {
                    d_keep1.update(cx, |this, cx| {
                        if let Some(p) = this.pages.scope.clone() {
                            let g = this.edited().keep_dirty_worktrees;
                            this.edited_mut().hold(&p, |s| s.keep_dirty_worktrees = g);
                            this.save_edited();
                            this.settings_took(cx);
                        }
                        cx.notify();
                    });
                },
            )
            .modified(
                !scoped && global.keep_dirty_worktrees != defaults.keep_dirty_worktrees,
                move |_, cx| {
                    d_keep2.update(cx, |this, cx| {
                        this.edited_mut().keep_dirty_worktrees = defaults.keep_dirty_worktrees;
                        this.save_edited();
                        this.settings_took(cx);
                        cx.notify();
                    });
                },
            )
            .switch(effective.keep_dirty_worktrees, move |on, _, cx| {
                let sc = scope.clone();
                d_keep3.update(cx, |this, cx| {
                    match &sc {
                        Some(p) => this.edited_mut().hold(p, |s| s.keep_dirty_worktrees = on),
                        None => this.edited_mut().keep_dirty_worktrees = on,
                    }
                    this.save_edited();
                    this.settings_took(cx);
                    cx.notify();
                });
            });

        let cleanup = SGroup::new(
            crate::tr("Cleanup"),
            vec![
                self.own_srow_select(
                    "worktree_cleanup",
                    "Worktree cleanup",
                    "When finished worktrees are removed from disk; their branches stay.",
                    [
                        ("When thread is archived", WorktreeCleanup::WhenArchived),
                        ("When PR merges", WorktreeCleanup::WhenMerged),
                        ("Never", WorktreeCleanup::Never),
                    ],
                    |s| s.worktree_cleanup,
                    |s, v| s.worktree_cleanup = v,
                    cx,
                ),
                keep_dirty_row,
            ],
        )
        .description(crate::tr("When finished worktrees are removed."));

        let mname = self
            .machine(self.pages.on)
            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
        let wt_table = self.worktrees_table_group(&mname, cx);

        carbon_page(
            self.page_id("settings-worktrees"),
            Tab::Worktrees.title(),
            crate::tr(
                "A thread can work in a worktree of its own and leave your checkout as it is.",
            ),
            Some(
                self.scoped_banners(Tab::Worktrees, faces, cx)
                    .into_any_element(),
            ),
            vec![creating, cleanup, wt_table],
            query,
            faces,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "project-scoped Select SRow helper mirrors own_srow"
    )]
    fn own_srow_select<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        choices: [(&'static str, T); N],
        get: fn(&Settings) -> T,
        set: fn(&mut Settings, T),
        cx: &mut Context<Self>,
    ) -> SRow {
        let scope = self.pages.scope.clone();
        let shown = (scope.as_ref()).map_or_else(|| self.edited().clone(), |p| self.edited().of(p));
        let now = get(&shown);
        let everywhere = get(self.edited());
        let default_val = get(&Settings::default());
        let held = scope.is_some() && now != everywhere;
        let over_by = scope.as_ref().map(|p| {
            SharedString::from(
                self.project_name(&crate::desk::Place::new(self.pages.on, p.clone())),
            )
        });
        let inherited = choices
            .iter()
            .find(|(_, v)| *v == everywhere)
            .map(|(l, _)| crate::tr(l))
            .unwrap_or_default();
        let translated = choices.map(|(l, v)| (crate::tr(l), v));
        let (d_reset, d_mod, d_pick) = (cx.entity(), cx.entity(), cx.entity());
        self.srow(id, crate::tr(title), crate::tr(about))
            .project_override(held, over_by, inherited, move |_, cx| {
                d_reset.update(cx, |this, cx| {
                    if let Some(p) = this.pages.scope.clone() {
                        this.edited_mut().hold(&p, |s| set(s, everywhere));
                        this.save_edited();
                        this.settings_took(cx);
                    }
                    cx.notify();
                });
            })
            .modified(scope.is_none() && now != default_val, move |_, cx| {
                d_mod.update(cx, |this, cx| {
                    set(this.edited_mut(), default_val);
                    this.save_edited();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .select(translated, &now, move |picked, _, cx| {
                let sc = scope.clone();
                d_pick.update(cx, |this, cx| {
                    match &sc {
                        Some(p) => this.edited_mut().hold(p, |s| set(s, picked)),
                        None => set(this.edited_mut(), picked),
                    }
                    this.save_edited();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "a text setting row binds its key, copy, field and the setting it writes"
    )]
    fn text_srow(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        field: fn(&super::Pages) -> &gpui::Entity<u0ui::components::input::InputState>,
        of: fn(&mut Settings) -> &mut String,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> SRow {
        let default = of(&mut Settings::default()).clone();
        let changed = field(&self.pages).read(cx).value().trim() != default;
        let desk = cx.entity();
        self.srow(id, crate::tr(title), crate::tr(about))
            .disabled(self.pages.scope.is_some())
            .modified(changed, move |window, cx| {
                let default = default.clone();
                desk.update(cx, |this, cx| {
                    default.clone_into(of(this.edited_mut()));
                    field(&this.pages)
                        .clone()
                        .update(cx, |i, cx| i.set_value(default, window, cx));
                    this.save_edited();
                    cx.notify();
                });
            })
            .text_input(field(&self.pages), faces, true)
    }

    fn worktree_location_srow(&self, scoped: bool, faces: &Faces, cx: &mut Context<Self>) -> SRow {
        let here = self.pages.on == Host::HERE;
        let folder = &self.worktree_folders(self.pages.on)[0];
        let missing_err = (self.edited().worktrees.as_ref())
            .filter(|p| here && !p.exists())
            .map(|p| {
                crate::tr_with(
                    "That folder is not there: %{folder}",
                    &[("folder", &Desk::shown(p))],
                )
            });
        let desk_choose = cx.entity();
        let desk_reset = cx.entity();
        let custom = self.edited().worktrees.is_some();

        let row = self
            .srow(
                "worktrees",
                crate::tr("Worktree location"),
                crate::tr_with(
                    "New worktrees go in %{folder}.",
                    &[("folder", &Desk::shown(folder))],
                ),
            )
            .disabled(self.edited_offline() || scoped)
            .modified(custom, move |window, cx| {
                desk_reset.update(cx, |this, cx| {
                    this.edited_mut().worktrees = None;
                    let def = Desk::shown(&this.worktree_folders(this.pages.on)[0]);
                    this.pages
                        .worktree_dir_input
                        .update(cx, |i, cx| i.set_value(def, window, cx));
                    this.save_edited();
                    cx.notify();
                });
            })
            .error(missing_err);
        let locked = row.is_locked();
        row.control(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div().w(px(220.)).font_family(faces.mono.clone()).child(
                        CarbonInput::new("worktrees-dir-input", &self.pages.worktree_dir_input)
                            .layer(LayerLevel::Two)
                            .size(FieldSize::Sm)
                            .disabled(locked),
                    ),
                )
                .when(here, |d| {
                    d.child(
                        CarbonButton::new("worktrees-choose", crate::tr("Choose…"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .disabled(locked)
                            .on_click(move |_, _, cx| {
                                desk_choose.update(cx, |_, cx| {
                                    Desk::ask_folder(
                                        &crate::tr("Make worktrees here"),
                                        |d, f| {
                                            d.edited_mut().worktrees = Some(f);
                                            d.save_edited();
                                        },
                                        cx,
                                    );
                                });
                            }),
                    )
                }),
        )
    }

    fn worktrees_table_group(&self, machine: &str, cx: &mut Context<Self>) -> SGroup {
        let on = self.pages.on;
        let mut items: Vec<(crate::git::Worktree, u64, String, PathBuf)> = Vec::new();
        for s in self.sessions.all.iter().filter(|s| s.host == on) {
            let Some(wt) = &s.meta.worktree else {
                continue;
            };
            if !items.iter().any(|(w, ..)| w.path == wt.path) {
                items.push((
                    wt.clone(),
                    s.key,
                    s.meta.title.clone(),
                    s.meta.folder.clone(),
                ));
            }
        }

        let content: AnyElement = if items.is_empty() {
            let media = EmptyMedia::new();
            let icon_color = media.icon_color();
            Empty::new()
                .child(
                    EmptyHeader::new()
                        .child(
                            media.child(
                                CarbonGlyph::carbon(CarbonIcon::Fork)
                                    .size_length(px(32.))
                                    .color(icon_color),
                            ),
                        )
                        .child(EmptyTitle::new(crate::tr("No active worktrees")))
                        .child(EmptyDescription::new(crate::tr(
                            "Threads started in a new worktree appear here until cleaned up.",
                        ))),
                )
                .into_any_element()
        } else {
            let lookup: Vec<(String, crate::git::Worktree, u64)> = items
                .iter()
                .map(|(wt, key, ..)| (wt.path.display().to_string(), wt.clone(), *key))
                .collect();
            let rows: Vec<DataTableRow> = items
                .into_iter()
                .map(|(wt, key, title, _)| {
                    DataTableRow::new(wt.path.display().to_string())
                        .cell("branch", wt.branch)
                        .cell("thread", title)
                        .cell("folder", Desk::shown(&wt.path))
                        .cell("act", key.to_string())
                })
                .collect();

            let desk_batch = cx.entity();
            let desk_single = cx.entity();
            let lookup_single = lookup.clone();

            let cols = vec![
                DataTableColumn::new("branch", crate::tr("Branch")),
                DataTableColumn::new("thread", crate::tr("Thread")),
                DataTableColumn::new("folder", crate::tr("Folder")),
                DataTableColumn::new("act", "")
                    .align_end()
                    .render(move |_, row| {
                        let row_id = row.id.to_string();
                        let found = lookup_single
                            .iter()
                            .find(|(id, ..)| *id == row_id)
                            .map(|(_, wt, k)| (wt.clone(), *k));
                        let d = desk_single.clone();
                        CarbonButton::new(
                            SharedString::from(format!("wt-rm-{}", row.id)),
                            crate::tr("Remove"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            if let Some((wt, key)) = found.clone() {
                                d.update(cx, |this, cx| {
                                    this.remove_checkout(wt, key);
                                    cx.notify();
                                });
                            }
                        })
                        .into_any_element()
                    }),
            ];

            DataTable::new("worktrees-active-table")
                .columns(cols)
                .rows(rows)
                .selectable(true)
                .search(false)
                .size(TableSize::Md)
                .layer(LayerLevel::One)
                .text(DataTableText {
                    cancel: crate::tr("Cancel"),
                    items_selected: std::rc::Rc::new(|n| {
                        crate::tr_with("%{n} selected", &[("n", &n)])
                    }),
                    ..DataTableText::default()
                })
                .batch_actions(vec![
                    BatchAction::new(crate::tr("Delete selected"), move |ids, _, cx| {
                        let to_rm: Vec<(crate::git::Worktree, u64)> = ids
                            .iter()
                            .filter_map(|id| {
                                lookup
                                    .iter()
                                    .find(|(k, ..)| k == id.as_ref())
                                    .map(|(_, wt, key)| (wt.clone(), *key))
                            })
                            .collect();
                        desk_batch.update(cx, |this, cx| {
                            for (wt, key) in to_rm {
                                this.remove_checkout(wt, key);
                            }
                            cx.notify();
                        });
                    })
                    .icon(CarbonIcon::TrashCan),
                ])
                .into_any_element()
        };

        SGroup::of(
            crate::tr_with("Worktrees on %{machine}", &[("machine", &machine)]),
            vec![whole_row(
                "worktrees-table-row",
                "worktrees active list branch delete",
                content,
            )],
        )
    }
}
