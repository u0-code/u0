//! The full-window Review & Commit workspace (`ReviewCommit` board), shown when
//! the Diff surface is widened (`⌘⇧B`):
//! - 38px unified window header with `WorkspaceBreadcrumb`, waiting permission
//!   jump link, other-threads status counts, turn-history overflow menu, and Close
//! - 36px `.rc-bar` with inline `Changes` scope `Select`, file count, `DiffStat`,
//!   `Hide whitespace` `Checkbox`, and `Unified` / `Side by side` `ToggleGroup`
//! - 360px left `Files`, `Commits on <branch>`, and `Stashes` history rail
//! - Center syntax-highlighted `Diff` with `Viewed` checkboxes and pending
//!   `.t3-rthread--pending` inline comment cards
//! - 400px right `Commit` rail with pending comments card and staged changes /
//!   message / unsent-comments warning / commit & push controls.

use std::rc::Rc;

use gpui::component::scroll::ScrollableElement as _;
use gpui::{AnyElement, Context, Div, FontWeight, SharedString, StyledText, div, prelude::*, px};
use u0ui::{
    components::{
        AlertDialog, Button, ButtonSize, ButtonVariant, Checkbox, MenuItem, ToggleGroup,
        ToggleGroupItem, toggle::ToggleSize,
    },
    icons::{CarbonIcon, Icon},
    t3::{
        review::DiffStat,
        shell::{Crumb, IconMenu, WorkspaceBreadcrumb},
    },
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::panels::{CommitGraph, CommitRow, StashRow, StashRowTexts},
};

use super::{
    diff::{files_of, is_test},
    empty,
};
use crate::{
    desk::{Desk, lists},
    fonts::Faces,
    git::Scope,
    repo::GitAction,
    session::{Item, Session},
    theme, ui,
};

/// `.rc-h`: `display: flex; align-items: baseline; gap: 8px; padding: 16px 16px 8px; font-size: 12px; font-weight: 600`.
fn rc_heading(faces: &Faces, title: impl Into<SharedString>, meta: Option<SharedString>) -> Div {
    div()
        .flex()
        .items_baseline()
        .gap(px(8.))
        .pt(px(16.))
        .pb(px(8.))
        .px(px(16.))
        .child(
            ui::text(faces, title)
                .type_style(TypeStyle::Label01)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::role(ColorRole::TextPrimary)),
        )
        .children(meta.map(|m| {
            ui::text(faces, m)
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextSecondary))
        }))
}

/// `.rc-vsep`: `width: 1px; height: 20px; background: var(--border-subtle-01); margin: 0 4px`.
fn vsep() -> Div {
    div()
        .flex_none()
        .w(px(1.))
        .h(px(20.))
        .mx(px(4.))
        .bg(theme::role(ColorRole::BorderSubtle01))
}

/// 8px round status dot in `.rc-need` / `.rc-others`.
fn status_dot(role: ColorRole) -> Div {
    div()
        .flex_none()
        .size(px(8.))
        .rounded_full()
        .bg(theme::role(role))
}

impl Desk {
    /// Full-window 3-column `ReviewCommit` workspace.
    pub(super) fn review_workspace(
        &self,
        faces: &Faces,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> Div {
        let guest = self.is_read_only_host(s.host);
        let header = self.review_header(faces, s, cx);
        let subbar = self.review_subbar(faces, s, cx);
        let left_rail = self.review_left_rail(faces, s, cx);
        let center_diff = self.review_center_diff(s, cx);
        let right_rail = (!guest || !self.review.comments.is_empty())
            .then(|| self.review_commit_rail(faces, s, cx));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .overflow_hidden()
            .bg(theme::role(ColorRole::Background))
            .child(header)
            .child(subbar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .child(left_rail)
                    .child(center_diff)
                    .children(right_rail),
            )
    }

    /// 38px top header (`TitleBar` inset + `WorkspaceBreadcrumb` + waiting permission +
    /// other-threads status + turn-history `IconMenu` + `Close`).
    fn review_header(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let desk = cx.entity();
        let project_name = s.meta.project.file_name().map_or_else(
            || Desk::shown(&s.meta.project),
            |n| n.to_string_lossy().into_owned(),
        );
        let (d_proj, d_thread) = (desk.clone(), desk.clone());
        let crumbs = WorkspaceBreadcrumb::new(
            "rc-crumbs",
            [
                Crumb::new(project_name).on_click(move |_, cx| {
                    d_proj.update(cx, |this, cx| {
                        this.panes.whole = false;
                        cx.notify();
                    });
                }),
                Crumb::new(s.meta.title.clone()).on_click(move |_, cx| {
                    d_thread.update(cx, |this, cx| {
                        this.panes.whole = false;
                        cx.notify();
                    });
                }),
                Crumb::new(crate::tr("Review changes")),
            ],
        );

        let waiting_asked = s.items.iter().rev().find_map(|it| match it {
            Item::Asked(a) if a.chosen.is_none() => Some(a.title.clone()),
            _ => None,
        });
        let need_link = waiting_asked.map(|title| {
            let label = if title.trim().is_empty() {
                crate::tr("Answer the permission request")
            } else {
                crate::tr_with("Answer the %{title} request", &[("title", &title.trim())])
            };
            let d_back = desk.clone();
            div()
                .id("rc-need")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(px(32.))
                .px(px(8.))
                .cursor_pointer()
                .hover(|st| st.bg(theme::role(ColorRole::LayerHover01)))
                .on_click(move |_, _, cx| {
                    d_back.update(cx, |this, cx| {
                        this.panes.whole = false;
                        cx.notify();
                    });
                })
                .child(status_dot(ColorRole::SupportWarning))
                .child(
                    ui::text(faces, label)
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::LinkPrimary)),
                )
                .child(
                    Icon::carbon(CarbonIcon::ArrowRight)
                        .size_length(px(16.))
                        .color(theme::role(ColorRole::LinkPrimary)),
                )
        });

        let (mut need_n, mut work_n, mut fail_n) = (0usize, 0usize, 0usize);
        for other in self
            .sessions
            .all
            .iter()
            .filter(|o| o.key != s.key && self.listed_now(o))
        {
            if lists::needs_you_why(other).is_some() {
                need_n += 1;
            } else {
                match lists::status(other) {
                    Some(lists::Status::Working) => work_n += 1,
                    Some(lists::Status::Failed) => fail_n += 1,
                    _ => {}
                }
            }
        }
        let has_others = need_n + work_n + fail_n > 0;
        let others = has_others.then(|| {
            let mut row = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .px(px(8.));
            if need_n > 0 {
                row = row.child(status_dot(ColorRole::SupportWarning)).child(
                    ui::text(faces, crate::tr_with("%{n} needs you", &[("n", &need_n)]))
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary)),
                );
            }
            if work_n > 0 {
                row = row
                    .child(
                        div()
                            .when(need_n > 0, |d| d.ml(px(6.)))
                            .child(status_dot(ColorRole::SupportInfo)),
                    )
                    .child(
                        ui::text(faces, crate::tr_with("%{n} working", &[("n", &work_n)]))
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary)),
                    );
            }
            if fail_n > 0 {
                row = row
                    .child(
                        div()
                            .when(need_n + work_n > 0, |d| d.ml(px(6.)))
                            .child(status_dot(ColorRole::SupportError)),
                    )
                    .child(
                        ui::text(faces, crate::tr_with("%{n} failed", &[("n", &fail_n)]))
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary)),
                    );
            }
            row.child(
                ui::text(faces, crate::tr("in other threads"))
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextHelper)),
            )
        });

        let guest = self.is_read_only_host(s.host);
        let mut turn_items: Vec<MenuItem> = Vec::new();
        for (i, t) in s.turns.iter().enumerate().rev() {
            let is_redo = s.redo.as_ref().is_some_and(|(rt, _)| *rt == i);
            let can_act = !guest && (is_redo || t.before.is_some());
            let label = if is_redo {
                crate::tr_with("Redo turn %{n}", &[("n", &(i + 1))])
            } else {
                crate::tr_with("Undo turn %{n}", &[("n", &(i + 1))])
            };
            let d_undo = desk.clone();
            turn_items.push(
                MenuItem::item(label)
                    .icon(if is_redo {
                        CarbonIcon::Redo
                    } else {
                        CarbonIcon::Undo
                    })
                    .disabled(!can_act)
                    .on_select(move |window, cx| {
                        d_undo.update(cx, |this, cx| this.ask_undo(i, window, cx));
                    }),
            );
        }
        if turn_items.is_empty() {
            turn_items.push(MenuItem::item(crate::tr("No turns checkpointed yet")).disabled(true));
        }
        let history_menu = IconMenu::new(
            "rc-turn-history",
            crate::tr("Turn history: undo or restore a checkpoint"),
        )
        .icon(CarbonIcon::OverflowMenuHorizontal)
        .variant(ButtonVariant::Ghost)
        .items(turn_items);

        let d_close = desk.clone();
        let close_btn = Button::new("rc-close", crate::tr("Close review (Esc)"))
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .icon(CarbonIcon::Close)
            .icon_only(true)
            .on_click(move |_, _, cx| {
                d_close.update(cx, |this, cx| {
                    this.panes.whole = false;
                    cx.notify();
                });
            });

        let d_back = desk.clone();
        let back_btn = Button::new("rc-back", crate::tr("Back to thread"))
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .icon(CarbonIcon::ArrowLeft)
            .on_click(move |_, _, cx| {
                d_back.update(cx, |this, cx| {
                    this.panes.whole = false;
                    cx.notify();
                });
            });
        let left = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(back_btn)
            .child(crumbs);

        let right = div()
            .when_some(need_link, |d, link| d.child(link).child(vsep()))
            .when_some(others, |d, row| d.child(row).child(vsep()))
            .child(history_menu)
            .child(close_btn);
        self.around_box(ui::title_bar(true), left, right, cx)
    }

    /// 36px `.rc-bar`: inline `Select` (`Changes`), file count, `DiffStat` with bar,
    /// `Hide whitespace` `Checkbox`, and `Unified` / `Side by side` `ToggleGroup`.
    fn review_subbar(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let all_files = files_of(s, &self.review.scope).unwrap_or_default();
        let files: Vec<_> = all_files
            .iter()
            .filter(|f| !(self.settings.hide_test_files && is_test(&f.path)))
            .collect();
        let (added, gone) = files
            .iter()
            .fold((0usize, 0usize), |(a, g), f| (a + f.added, g + f.gone));
        let count_text = if files.len() == 1 {
            crate::tr("1 file")
        } else {
            crate::tr_with("%{n} files", &[("n", &files.len())])
        };
        let key = s.key;
        let (d_ws, d_mode) = (cx.entity(), cx.entity());

        let ws_locked = self.setting_locked_on(crate::hub::Host::HERE, &["no_spacing"]);
        let hide_ws = Checkbox::new("rc-hide-ws")
            .label(crate::tr("Hide whitespace"))
            .checked(self.settings.no_spacing)
            .disabled(ws_locked)
            .on_checked_change(move |on, _, cx| {
                d_ws.update(cx, |this, cx| {
                    if this.setting_locked_on(crate::hub::Host::HERE, &["no_spacing"]) {
                        return;
                    }
                    this.settings.no_spacing = on;
                    this.save_settings();
                    this.refresh_diffs(key);
                    cx.notify();
                });
            });

        let mode_val = if self.use_split_diff() {
            "split"
        } else {
            "unified"
        };
        let mode_locked = self.setting_locked_on(
            crate::hub::Host::HERE,
            &["side_by_side", "diff_auto_layout"],
        );
        let switcher = ToggleGroup::new("rc-diff-mode")
            .size(ToggleSize::Sm)
            .fit_content(true)
            .value([mode_val])
            .item(
                ToggleGroupItem::new("unified")
                    .disabled(mode_locked)
                    .child(crate::tr("Unified")),
            )
            .item(
                ToggleGroupItem::new("split")
                    .disabled(mode_locked)
                    .child(crate::tr("Side by side")),
            )
            .on_value_change(move |vals, _, cx| {
                let split = vals.first().is_some_and(|v| v.as_ref() == "split");
                d_mode.update(cx, |this, cx| {
                    if this.setting_locked_on(
                        crate::hub::Host::HERE,
                        &["side_by_side", "diff_auto_layout"],
                    ) {
                        return;
                    }
                    this.settings.diff_auto_layout = false;
                    this.settings.side_by_side = split;
                    this.save_settings();
                    cx.notify();
                });
            });

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(16.))
            .h(px(36.))
            .px(px(16.))
            .border_b_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .bg(theme::role(ColorRole::Background))
            .when(!s.git.repos.is_empty(), |d| d.child(self.repo_chip(s, cx)))
            .when(s.git_dir().is_some(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .w(px(240.))
                        .child(self.scope_select(s, cx)),
                )
            })
            .when(
                self.review.scope == Scope::Branch && !s.git.branches.is_empty(),
                |d| d.child(self.compare_chip(s, cx)),
            )
            .child(
                ui::text(faces, count_text)
                    .flex_none()
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextSecondary)),
            )
            .when(!files.is_empty(), |d| {
                d.child(DiffStat::new(added, gone).bar(true))
            })
            .child(div().flex_1())
            .child(div().flex_none().child(hide_ws))
            .child(div().flex_none().child(switcher))
    }

    /// 360px left column: `Files` (`DiffFileTree`), `Commits on <branch>` (`CommitRow`),
    /// and `Stashes` (`StashRow` + warning note + Carbon `AlertDialog` confirmation).
    fn review_left_rail(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let all_files = files_of(s, &self.review.scope).unwrap_or_default();
        let files: Vec<_> = all_files
            .iter()
            .filter(|f| !(self.settings.hide_test_files && is_test(&f.path)))
            .collect();
        let viewed_count = files
            .iter()
            .filter(|f| s.git.viewed.contains(&f.path))
            .count();
        let desk = cx.entity();
        let file_tree = self.diff_file_tree("rc-file-tree", s, cx);

        let mut rail = div()
            .flex()
            .flex_col()
            .child(rc_heading(
                faces,
                crate::tr("Files"),
                Some(crate::tr_with(
                    "%{viewed} of %{total} viewed",
                    &[("viewed", &viewed_count), ("total", &files.len())],
                )),
            ))
            .child(file_tree);

        if !s.git.commits.is_empty() {
            let branch = s.branch.as_deref().unwrap_or("HEAD");
            let unpushed = s.git.commits.iter().filter(|c| c.unpushed).count();
            let meta =
                (unpushed > 0).then(|| crate::tr_with("%{n} not pushed", &[("n", &unpushed)]));
            rail = rail.child(div().mt(px(24.)).child(rc_heading(
                faces,
                crate::tr_with("Commits on %{branch}", &[("branch", &branch)]),
                meta,
            )));
            let total_commits = s.git.commits.len();
            for (idx, c) in s.git.commits.iter().enumerate() {
                let graph = if idx == 0 {
                    CommitGraph::Start
                } else if idx + 1 == total_commits {
                    CommitGraph::End
                } else {
                    CommitGraph::Line
                };
                let current = match &self.review.scope {
                    Scope::Commit(id) => id == &c.id,
                    _ => idx == 0,
                };
                let cid = c.id.clone();
                let d_commit = desk.clone();
                rail = rail.child(
                    CommitRow::new(
                        SharedString::from(format!("rc-commit-{cid}")),
                        c.id.clone(),
                        c.subject.clone(),
                    )
                    .author(c.author.clone())
                    .time(c.ago.clone())
                    .refs(c.refs.iter().cloned())
                    .stat(c.added, c.gone)
                    .graph(graph)
                    .current(current)
                    .on_click(move |_, cx| {
                        let cid = cid.clone();
                        d_commit.update(cx, |this, cx| {
                            if this.review.scope == Scope::Commit(cid.clone()) {
                                this.show_changes(Scope::All, cx);
                            } else {
                                this.show_commit(&cid, cx);
                            }
                        });
                    }),
                );
            }
        }

        let guest = self.is_read_only_host(s.host);
        if !guest && !s.git.stashes.is_empty() {
            rail = rail.child(div().mt(px(24.)).child(rc_heading(
                faces,
                crate::tr("Stashes"),
                None,
            )));
            let uncommitted_n = files_of(s, &Scope::All).map_or(0, |f| f.len());
            for st in &s.git.stashes {
                let index = st.index;
                let (d_apply, d_pop, d_drop) = (desk.clone(), desk.clone(), desk.clone());
                let texts = StashRowTexts {
                    files: Rc::new(|n| {
                        if n == 1 {
                            crate::tr("1 file")
                        } else {
                            crate::tr_with("%{n} files", &[("n", &n)])
                        }
                    }),
                    apply: crate::tr("Apply"),
                    pop: crate::tr("Pop"),
                    drop: crate::tr("Drop stash"),
                };
                rail = rail.child(
                    StashRow::new(
                        SharedString::from(format!("rc-stash-{index}")),
                        index,
                        st.message.clone(),
                    )
                    .branch(st.branch.clone())
                    .files(st.files)
                    .time(st.ago.clone())
                    .texts(texts)
                    .on_apply(move |_, cx| {
                        d_apply.update(cx, |this, cx| {
                            this.git_action(GitAction::StashApply { index, pop: false }, cx);
                        });
                    })
                    .on_pop(move |_, cx| {
                        d_pop.update(cx, |this, cx| {
                            this.git_action(GitAction::StashApply { index, pop: true }, cx);
                        });
                    })
                    .on_drop(move |_, cx| {
                        d_drop.update(cx, |this, cx| {
                            this.review.confirm_drop_stash = Some(index);
                            cx.notify();
                        });
                    }),
                );
            }
            if let Some(first_stash) = s.git.stashes.first().filter(|st| !st.branch.is_empty()) {
                let note_text = if uncommitted_n > 0 {
                    crate::tr_with(
                        "Made on %{branch}. Apply and Pop change your %{n} uncommitted files.",
                        &[("branch", &first_stash.branch), ("n", &uncommitted_n)],
                    )
                    .to_string()
                } else {
                    crate::tr_with("Made on %{branch}.", &[("branch", &first_stash.branch)])
                        .to_string()
                };
                let branch_hl = note_text.find(&first_stash.branch).map(|at| {
                    (
                        at..at + first_stash.branch.len(),
                        gpui::HighlightStyle {
                            color: Some(theme::role(ColorRole::TextPrimary)),
                            font_weight: Some(FontWeight::SEMIBOLD),
                            ..Default::default()
                        },
                    )
                });
                rail = rail.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .px(px(16.))
                        .py(px(12.))
                        .child(
                            Icon::carbon(CarbonIcon::WarningAltFilled)
                                .size_length(px(16.))
                                .color(theme::role(ColorRole::SupportWarning))
                                .flex_none(),
                        )
                        .child(
                            div()
                                .font_family(faces.ui.clone())
                                .flex_1()
                                .min_w(px(0.))
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextSecondary))
                                .child(StyledText::new(note_text).with_highlights(branch_hl)),
                        ),
                );
            }
        }

        let drop_open = !guest && self.review.confirm_drop_stash.is_some();
        let drop_idx = self.review.confirm_drop_stash.unwrap_or(0);
        let (d_drop_change, d_drop_act) = (desk.clone(), desk);
        let drop_alert = AlertDialog::new("rc-stash-drop-alert")
            .close_label(crate::tr("Close"))
            .open(drop_open)
            .on_open_change(move |open, _, cx| {
                if !open {
                    d_drop_change.update(cx, |this, cx| {
                        this.review.confirm_drop_stash = None;
                        cx.notify();
                    });
                }
            })
            .title(crate::tr_with(
                "Drop stash %{index}?",
                &[("index", &drop_idx)],
            ))
            .description(crate::tr("The stashed changes will be removed for good."))
            .cancel_text(crate::tr("Cancel"))
            .action_text(crate::tr("Drop stash"))
            .on_action(move |_, cx| {
                d_drop_act.update(cx, |this, cx| {
                    if let Some(ix) = this.review.confirm_drop_stash.take() {
                        this.git_action(GitAction::StashDrop(ix), cx);
                    }
                    cx.notify();
                });
            });

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(360.))
            .h_full()
            .border_r_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .bg(theme::role(ColorRole::Layer01))
            .child(drop_alert)
            .child(
                div()
                    .id("rc-left-rail")
                    .flex_1()
                    .min_h(px(0.))
                    .child(rail.pb(px(16.)))
                    .overflow_y_scrollbar(),
            )
    }

    /// Center column: syntax-highlighted `Diff` with `Viewed` checkboxes and
    /// inline pending review comment cards.
    fn review_center_diff(&self, s: &Session, cx: &mut Context<Self>) -> Div {
        let files = files_of(s, &self.review.scope);
        let reading = matches!(
            self.review.scope,
            Scope::Branch | Scope::Commit(_) | Scope::Uncommitted
        ) && files.is_none();
        let files = files.unwrap_or_default();
        let shown = files
            .iter()
            .filter(|f| !(self.settings.hide_test_files && is_test(&f.path)))
            .count();

        let content = if reading {
            div()
                .flex_1()
                .px(px(24.))
                .child(empty(crate::tr("Reading git…")))
        } else if shown == 0 {
            div()
                .flex_1()
                .px(px(24.))
                .child(empty(if s.git_dir().is_some() {
                    crate::tr("Nothing changed here.")
                } else {
                    crate::tr("Files the agent changes show here.")
                }))
        } else {
            div()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(self.diff_view(s, cx))
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_hidden()
            .bg(theme::role(ColorRole::Background))
            .child(content)
    }

    /// 400px right `Commit` rail: pending comments card, unsent-comments
    /// warning, and `CommitComposer`.
    fn review_commit_rail(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let guest = self.is_read_only_host(s.host);
        let desk = cx.entity();
        let comment_count = self.review.comments.len();
        let agent_short = self.name_of(&s.meta.agent);

        let pending_card = (comment_count > 0).then(|| {
            let heading = if comment_count == 1 {
                crate::tr("1 pending comment")
            } else {
                crate::tr_with("%{n} pending comments", &[("n", &comment_count)])
            };
            let places = self
                .review
                .comments
                .iter()
                .map(|(p, line, _)| {
                    let short = p.file_name().map_or_else(
                        || p.display().to_string(),
                        |n| n.to_string_lossy().into_owned(),
                    );
                    format!("{short}:{line}")
                })
                .collect::<Vec<_>>()
                .join(" \u{00b7} ");
            let d_send = desk.clone();
            div().p(px(16.)).bg(theme::role(ColorRole::Layer02)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                ui::text(faces, heading)
                                    .type_style(TypeStyle::HeadingCompact01)
                                    .text_color(theme::role(ColorRole::TextPrimary)),
                            )
                            .child(ui::one_line(
                                ui::text(faces, places)
                                    .mt(px(2.))
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextSecondary)),
                            )),
                    )
                    .child(
                        Button::new(
                            "rc-send-comments",
                            crate::tr_with("Send to %{name}", &[("name", &agent_short)]),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .disabled(self.session_shut(s))
                        .on_click(move |_, window, cx| {
                            d_send.update(cx, |this, cx| {
                                this.send_comments(window, cx);
                                this.panes.whole = false;
                                cx.notify();
                            });
                        }),
                    ),
            )
        });

        let warn_banner: Option<AnyElement> =
            (!self.session_shut(s) && comment_count > 0).then(|| {
                let title = if comment_count == 1 {
                    crate::tr("1 comment isn’t sent yet.").to_string()
                } else {
                    crate::tr_with("%{n} comments aren’t sent yet.", &[("n", &comment_count)])
                        .to_string()
                };
                let body = if comment_count == 1 {
                    crate::tr("Committing now leaves it for a later turn.").to_string()
                } else {
                    crate::tr("Committing now leaves them for a later turn.").to_string()
                };
                let full = format!("{title} {body}");
                let bold_range = 0..title.len();
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        Icon::carbon(CarbonIcon::WarningAltFilled)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::SupportWarning))
                            .flex_none(),
                    )
                    .child(
                        div()
                            .font_family(faces.ui.clone())
                            .flex_1()
                            .min_w(px(0.))
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(StyledText::new(full).with_highlights([(
                                bold_range,
                                gpui::HighlightStyle {
                                    color: Some(theme::role(ColorRole::TextPrimary)),
                                    font_weight: Some(FontWeight::SEMIBOLD),
                                    ..Default::default()
                                },
                            )])),
                    )
                    .into_any_element()
            });

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(400.))
            .h_full()
            .border_l_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .bg(theme::role(ColorRole::Layer01))
            .child(
                div()
                    .id("rc-commit-rail")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .p(px(16.))
                    .gap(px(16.))
                    .children(pending_card)
                    .when(!guest && s.git_dir().is_some(), |d| {
                        d.child(self.commit_composer("rc-commit-composer", s, warn_banner, cx))
                    })
                    .overflow_y_scrollbar(),
            )
    }
}
