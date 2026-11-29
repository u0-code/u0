//! The column's changes as git reads them (`RightColumnStates` Columns 1 & 3):
//! multi-repository `.rp-bar` with the `376px` `Layer02` repository picker
//! popover and inline Carbon `Select` for `Changes` scope, commit message form,
//! and the `Pull request` tab with `.pr-box` merge readiness, `Watch` switch,
//! `ChecksList`, and conflict resolution card.

use std::{collections::BTreeSet, rc::Rc, time::SystemTime};

use gpui::component::popover::Popover;
use gpui::{AnyElement, Context, Div, FontWeight, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        Badge, BadgeSize, BadgeVariant, Button, ButtonSize, ButtonVariant, DropdownMenu,
        DropdownMenuKind, DropdownMenuSize, FieldSize, MenuItem, Select, SelectType, Switch,
        SwitchSize, Tooltip, list_box::ListItem as SelectItem,
    },
    icons::{CarbonIcon, Icon},
    t3::review::{Check, ChecksList, ChecksStatus, ReviewDecision, ReviewDecisionBadge},
    theme::LayerLevel,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::{
        foundations::truncate::{Truncate, TruncateMode},
        panels::{ChangedFile, CommitComposer, CommitComposerTexts},
    },
};

use super::diff::{file_status_of, files_of};
use crate::{
    desk::{Desk, Popup},
    fonts::Faces,
    git::{Method, Scope},
    repo::GitAction,
    session::Session,
    theme, ui, when,
};

impl Desk {
    /// `.rp-bar` (`RightColumnStates`) with a repository picker on the left
    /// for multi-repo threads, `.rp-scope` (`Main`) without one: the inline
    /// Carbon `Select` (`Changes`), then `Split view` (`ReviewCommit`).
    pub(super) fn diff_bar(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let chip = (!s.git.repos.is_empty()).then(|| self.repo_chip(faces, s, cx));
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .pl(px(if chip.is_some() { 12. } else { 16. }))
            .pr(px(8.))
            .py(px(8.))
            .children(chip);

        if s.git_dir().is_some() {
            bar = bar.child(div().flex_1().min_w(px(0.)).child(self.scope_select(s, cx)));
            if self.review.scope == Scope::Branch && !s.git.branches.is_empty() {
                bar = bar.child(self.compare_chip(s, cx));
            }
        } else {
            bar = bar.child(div().flex_1());
        }
        bar.child(
            Button::new("diff-split", crate::tr("Split view"))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon(CarbonIcon::Grid)
                .icon_only(true)
                .selected(self.panes.whole)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.panes.whole = !this.panes.whole;
                    cx.notify();
                })),
        )
    }

    /// Inline Carbon `Select` (`Changes`: `Last turn`, `All turns`, `Uncommitted`, `Against <base>`).
    pub(super) fn scope_select(&self, s: &Session, cx: &mut Context<Self>) -> Select {
        let last = s.turns.iter().rposition(|t| t.diff.is_some());
        let turn_ix = match self.review.scope {
            Scope::Turn(n) => Some(n),
            _ => last,
        };
        let base = s
            .git
            .compare_to
            .as_deref()
            .or_else(|| s.git.pr.as_ref().map(|p| p.base.as_str()))
            .filter(|b| !b.is_empty())
            .unwrap_or("main");

        let mut options: Vec<(String, String, Scope)> = Vec::new();
        if let Some(n) = turn_ix {
            let label = if Some(n) == last {
                crate::tr("Last turn").to_string()
            } else {
                crate::tr_with("Turn %{n}", &[("n", &(n + 1))]).to_string()
            };
            options.push((format!("turn:{n}"), label, Scope::Turn(n)));
            options.push(("all".into(), crate::tr("All turns").to_string(), Scope::All));
            options.push((
                "wip".into(),
                crate::tr("Uncommitted").to_string(),
                Scope::Uncommitted,
            ));
        } else {
            options.push((
                "all".into(),
                crate::tr("Uncommitted").to_string(),
                Scope::All,
            ));
        }
        options.push((
            "base".into(),
            crate::tr_with("Against %{base}", &[("base", &base)]).to_string(),
            Scope::Branch,
        ));
        match &self.review.scope {
            Scope::Commit(id) => options.push((
                format!("commit:{id}"),
                crate::tr_with("Commit %{id}", &[("id", &id)]).to_string(),
                Scope::Commit(id.clone()),
            )),
            Scope::Call(i) => options.push((
                format!("call:{i}"),
                crate::tr("Edit").to_string(),
                Scope::Call(*i),
            )),
            _ => {}
        }

        let current_value = options
            .iter()
            .find(|(_, _, sc)| match (sc, &self.review.scope) {
                (Scope::Turn(_), Scope::Turn(_)) => true,
                (a, b) => a == b,
            })
            .map_or_else(|| "all".into(), |(v, _, _)| v.clone());

        let items: Vec<SelectItem> = options
            .iter()
            .map(|(v, l, _)| SelectItem::labeled(v.clone(), l.clone()))
            .collect();
        let desk = cx.entity();
        Select::new("diff-scope")
            .kind(SelectType::Inline)
            .size(FieldSize::Sm)
            .layer(LayerLevel::One)
            .label(crate::tr("Changes"))
            .items(items)
            .value(Some(current_value))
            .on_value_change(move |val, _, cx| {
                let Some(val) = val else { return };
                if let Some((_, _, to)) = options.iter().find(|(v, _, _)| v == val.as_ref()) {
                    let to = to.clone();
                    desk.update(cx, |this, cx| this.show_changes(to, cx));
                }
            })
    }

    /// Multi-repository picker (`RightColumnStates` Column 1): a ghost `sm`
    /// button (32px, its chevron 16) opening the `Layer02` popover listing
    /// each repository's branch and changes.
    pub(super) fn repo_chip(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Popover {
        let shown = s
            .git
            .repo
            .as_deref()
            .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| crate::tr("Repository").into());
        let chip = Button::new("repository", shown)
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .icon(CarbonIcon::ChevronDown);
        let (faces, key) = (faces.clone(), s.key);
        self.popover(
            Popup::Repository,
            chip,
            move |d, _, cx| d.repo_popover(&faces, key, cx),
            cx,
        )
        .p(px(0.))
        .rounded(px(0.))
        .anchor(gpui::Anchor::TopLeft)
    }

    /// `.rp-menu`: the `Layer02` popover, the column's width less its 12px
    /// sides, with its header and `.rp-opt` rows.
    fn repo_popover(&self, faces: &Faces, key: u64, cx: &mut Context<Self>) -> Div {
        let Some(s) = self.sessions.at(key) else {
            return div();
        };
        let project = s.meta.project.file_name().map_or_else(
            || Desk::shown(&s.meta.project),
            |n| n.to_string_lossy().into_owned(),
        );
        let total = s.git.repos.len();
        let header = crate::tr_with(
            "%{project} \u{00b7} %{n} repositories \u{00b7} each turn checkpointed in all %{n}",
            &[("project", &project), ("n", &total)],
        );
        let pop_w = (self.right_width() - 24.).max(252.);
        let mut list = div()
            .w(px(pop_w))
            .flex()
            .flex_col()
            .bg(theme::role(ColorRole::Layer02))
            .child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .border_b_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .child(
                        ui::text(faces, header)
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary)),
                    ),
            );
        for (i, r) in s.git.repos.iter().enumerate() {
            let selected = s.git.repo.as_ref() == Some(r);
            let chosen = r.clone();
            let leaf = r.file_name().map_or_else(
                || r.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            let rel = r
                .strip_prefix(&s.meta.folder)
                .ok()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.display().to_string());
            let linked = s
                .meta
                .worktree
                .as_ref()
                .is_some_and(|w| w.repos.iter().any(|wt| &wt.path == r));
            let summary = s.git.summaries.iter().find(|sum| &sum.path == r);
            let branch_label = summary.and_then(|sum| sum.branch.as_deref()).map(|b| {
                if linked {
                    crate::tr_with("%{name}, linked", &[("name", &b)]).to_string()
                } else {
                    b.to_owned()
                }
            });
            let sub = match (rel, branch_label) {
                (Some(rel), Some(b)) => format!("{rel} \u{00b7} {b}"),
                (None, Some(b)) => b,
                (Some(rel), None) => rel,
                (None, None) => leaf.clone(),
            };
            let state_text = match summary {
                Some(sum) if sum.files > 0 => {
                    let files_word = if sum.files == 1 {
                        crate::tr("1 file").to_string()
                    } else {
                        crate::tr_with("%{n} files", &[("n", &sum.files)]).to_string()
                    };
                    SharedString::from(format!(
                        "+{} \u{2212}{} \u{00b7} {files_word}",
                        sum.added, sum.gone
                    ))
                }
                Some(sum) if sum.behind > 0 => crate::tr_with("%{n} behind", &[("n", &sum.behind)]),
                _ => crate::tr("No changes"),
            };
            list = list.child(
                div()
                    .id(SharedString::from(format!("repo-opt-{i}")))
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_h(px(48.))
                    .px(px(12.))
                    .py(px(6.))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(theme::role(ColorRole::LayerSelected02)))
                    .hover(|st| st.bg(theme::role(ColorRole::LayerHover02)))
                    .when(selected, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .bottom_0()
                                .w(px(3.))
                                .bg(theme::role(ColorRole::BorderInteractive)),
                        )
                    })
                    .child(
                        Icon::carbon(CarbonIcon::Folder)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::IconSecondary)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.))
                            .child(ui::one_line(
                                ui::text(faces, leaf)
                                    .type_style(TypeStyle::Body01)
                                    .text_color(theme::role(ColorRole::TextPrimary)),
                            ))
                            .child(
                                // A path and a branch keep both ends (`LongAndMany`).
                                div()
                                    .min_w(px(0.))
                                    .font_family(faces.mono.clone())
                                    .type_style(TypeStyle::Code01)
                                    .text_color(theme::role(ColorRole::TextSecondary))
                                    .child(
                                        Truncate::new(
                                            SharedString::from(format!("repo-sub-{i}")),
                                            sub,
                                        )
                                        .mode(TruncateMode::Middle),
                                    ),
                            ),
                    )
                    .child(
                        ui::text(faces, state_text)
                            .flex_none()
                            .max_w(px(88.))
                            .text_right()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.popup = Popup::Closed;
                        if let Some(s) = this.sessions.at_mut(key) {
                            s.git = crate::git::View {
                                repos: std::mem::take(&mut s.git.repos),
                                summaries: std::mem::take(&mut s.git.summaries),
                                repo: Some(chosen.clone()),
                                ..crate::git::View::default()
                            };
                        }
                        this.refresh_diffs(key);
                        this.refresh_git(key);
                        cx.notify();
                    })),
            );
        }
        list
    }

    /// What the branch is compared with: the main branch, or one chosen.
    pub(super) fn compare_chip(&self, s: &Session, cx: &mut Context<Self>) -> DropdownMenu {
        let shown = s.git.compare_to.clone().unwrap_or_else(|| "main".into());
        let key = s.key;
        let desk = cx.entity();
        let mut items: Vec<MenuItem> = Vec::new();
        for b in s
            .git
            .branches
            .iter()
            .filter(|b| Some(*b) != s.branch.as_ref())
        {
            let chosen = b.clone();
            let desk = desk.clone();
            let mut item = MenuItem::item(ui::fit(b, 28)).on_select(move |_, cx| {
                let chosen = chosen.clone();
                desk.update(cx, |this, cx| {
                    if let Some(s) = this.sessions.at_mut(key) {
                        s.git.compare_to = Some(chosen);
                    }
                    this.refresh_diffs(key);
                    cx.notify();
                });
            });
            if s.git.compare_to.as_ref() == Some(b) {
                item = item.icon(CarbonIcon::Checkmark);
            }
            items.push(item);
        }
        if items.is_empty() {
            items.push(
                MenuItem::item(crate::tr("No other branch here to compare with.")).disabled(true),
            );
        }
        DropdownMenu::new("compare-branch")
            .kind(DropdownMenuKind::Ghost)
            .size(DropdownMenuSize::Sm)
            .label(ui::fit(&shown, 18))
            .open(self.popup == Popup::Compare)
            .on_open_change(move |open, _, cx| {
                desk.update(cx, |this, cx| {
                    this.popup = if open { Popup::Compare } else { Popup::Closed };
                    cx.notify();
                });
            })
            .items(items)
    }

    /// Shared `CommitComposer` for the inline diff footer and the Review & Commit right rail.
    pub(super) fn commit_composer(
        &self,
        id: &'static str,
        s: &Session,
        close_on_commit: bool,
        warning: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> CommitComposer {
        fn apply_staged(
            this: &mut Desk,
            key: u64,
            close_on_commit: bool,
            paths: &[String],
            selected: &[SharedString],
        ) {
            if let Some(s) = this.sessions.at_mut(key) {
                let kept: BTreeSet<&str> = selected.iter().map(SharedString::as_ref).collect();
                s.git.left_out = paths
                    .iter()
                    .filter(|p| !kept.contains(p.as_str()))
                    .cloned()
                    .collect();
            }
            if close_on_commit {
                this.review.committing = false;
            }
        }
        let key = s.key;
        let desk = cx.entity();
        let work_files = files_of(s, &Scope::All).unwrap_or_default();
        let all_paths: Rc<Vec<String>> =
            Rc::new(work_files.iter().map(|f| f.path.clone()).collect());
        let files: Vec<ChangedFile> = work_files
            .iter()
            .map(|f| ChangedFile::new(f.path.clone(), file_status_of(f), f.added, f.gone))
            .collect();
        let branch = s.branch.as_deref().unwrap_or("HEAD").to_owned();
        let ahead = s.git.upstream.0;
        let unpushed_sha: Option<String> = s
            .git
            .commits
            .iter()
            .rfind(|c| c.unpushed)
            .map(|c| c.id.clone());
        let texts = CommitComposerTexts {
            changes: crate::tr("Changes"),
            staged: Rc::new(|staged, total| {
                crate::tr_with(
                    "%{staged} of %{total} staged",
                    &[("staged", &staged), ("total", &total)],
                )
            }),
            message: crate::tr("Commit message"),
            generate: crate::tr("Write it for me"),
            generating: crate::tr("Writing…"),
            commit: Rc::new(|n| {
                if n == 1 {
                    crate::tr("Commit 1 file")
                } else {
                    crate::tr_with("Commit %{n} files", &[("n", &n)])
                }
            }),
            commit_and_push: crate::tr("Commit & push"),
            ahead: Rc::new(move |n| match (n, unpushed_sha.as_deref()) {
                (1, Some(sha)) => crate::tr_with(
                    "1 earlier commit isn’t pushed (%{sha}). Commit & push sends it with this one.",
                    &[("sha", &sha)],
                ),
                (1, None) => crate::tr(
                    "1 earlier commit isn’t pushed. Commit & push sends it with this one.",
                ),
                _ => crate::tr_with(
                    "%{n} earlier commits aren’t pushed. Commit & push sends them with this one.",
                    &[("n", &n)],
                ),
            }),
        };

        let (d_toggle, d_gen, d_commit, d_push) = (desk.clone(), desk.clone(), desk.clone(), desk);
        let (paths_commit, paths_push) = (all_paths.clone(), all_paths);
        let msg_state = self.review.message.clone();

        CommitComposer::new(id, files)
            .message_state(msg_state)
            .unstaged(s.git.left_out.iter().cloned())
            .on_toggle_staged(move |path, staged, _, cx| {
                d_toggle.update(cx, |this, cx| {
                    if let Some(s) = this.sessions.at_mut(key) {
                        if staged {
                            s.git.left_out.remove(path.as_ref());
                        } else {
                            s.git.left_out.insert(path.to_string());
                        }
                    }
                    cx.notify();
                });
            })
            .push_variant(ButtonVariant::Ghost)
            .when_some(warning, CommitComposer::warning)
            .branch(branch)
            .ahead(ahead)
            .generating(s.git.writing_message)
            .texts(texts)
            .on_generate(move |_, _, cx| {
                d_gen.update(cx, |this, cx| this.ask_message(key, cx));
            })
            .on_commit(move |message, selected, window, cx| {
                let paths = paths_commit.clone();
                d_commit.update(cx, |this, cx| {
                    apply_staged(this, key, close_on_commit, &paths, &selected);
                    let trimmed = message.trim().to_owned();
                    this.review
                        .message
                        .update(cx, |m, cx| m.set_value("", window, cx));
                    this.git_action(GitAction::Commit(trimmed), cx);
                });
            })
            .on_commit_and_push(move |message, selected, window, cx| {
                let paths = paths_push.clone();
                d_push.update(cx, |this, cx| {
                    apply_staged(this, key, close_on_commit, &paths, &selected);
                    let trimmed = message.trim().to_owned();
                    this.review
                        .message
                        .update(cx, |m, cx| m.set_value("", window, cx));
                    this.git_action(GitAction::CommitPush(trimmed), cx);
                });
            })
    }

    /// Inline commit composer under the diff.
    pub(super) fn commit_form(&self, s: &Session, cx: &mut Context<Self>) -> Div {
        let key = s.key;
        let can_open_pr = s.git.upstream.2 && s.git.pr.is_none();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(self.commit_composer("diff-commit-composer", s, true, None, cx))
            .when(can_open_pr, |d| {
                d.child(
                    div().flex().px(px(16.)).pb(px(12.)).child(
                        Tooltip::new(
                            "do-pr-tip",
                            Button::new("do-pr", crate::tr("Create PR"))
                                .variant(ButtonVariant::Secondary)
                                .size(ButtonSize::Sm)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.ask_pr(key, cx);
                                })),
                        )
                        .content(crate::tr(
                            "Its title and description by the writer, from the branch's work",
                        )),
                    ),
                )
            })
    }

    /// The `Pull request` tab (`RightColumnStates` Column 3).
    pub(super) fn pull_request(
        &self,
        faces: &Faces,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let pr = s.git.pr.as_ref()?;
        let open = pr.state == "open" && !pr.draft;
        let (state_label, badge_variant) = if pr.draft {
            (crate::tr("Draft"), BadgeVariant::Gray)
        } else if pr.state == "merged" {
            (crate::tr("Merged"), BadgeVariant::Purple)
        } else if pr.state == "closed" {
            (crate::tr("Closed"), BadgeVariant::Red)
        } else {
            (crate::tr("Open"), BadgeVariant::Green)
        };
        let decision = match pr.review.as_str() {
            "approved" => Some(ReviewDecision::Approved),
            s if s.contains("changes") => Some(ReviewDecision::Changes),
            s if s.contains("review") => Some(ReviewDecision::Awaiting),
            _ => None,
        };
        let slug = pr
            .url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .skip(1)
            .take(2)
            .collect::<Vec<_>>()
            .join("/");
        let head = if pr.head.is_empty() {
            s.branch.as_deref().unwrap_or("HEAD")
        } else {
            pr.head.as_str()
        };
        let base = if pr.base.is_empty() {
            "main"
        } else {
            pr.base.as_str()
        };
        let meta_line = if slug.is_empty() {
            format!("#{} \u{00b7} {head} \u{2192} {base}", pr.number)
        } else {
            format!(
                "{slug} \u{00b7} #{} \u{00b7} {head} \u{2192} {base}",
                pr.number
            )
        };

        // Condition rows inside `.pr-box`.
        let cond_row =
            |icon: CarbonIcon, ink: ColorRole, main: SharedString, sub: Option<String>| {
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div().mt(px(2.)).flex_none().child(
                            Icon::carbon(icon)
                                .size_length(px(16.))
                                .color(theme::role(ink)),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                ui::text(faces, main)
                                    .type_style(TypeStyle::Body01)
                                    .text_color(theme::role(ColorRole::TextPrimary)),
                            )
                            .children(sub.map(|small| {
                                ui::text(faces, small)
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextSecondary))
                            })),
                    )
            };

        let mut conds = div().flex().flex_col().gap(px(8.));
        let mut any_cond = false;
        if pr.failed > 0 {
            any_cond = true;
            let main = if pr.failed == 1 {
                crate::tr_with(
                    "%{failed} check failed, %{passed} passed",
                    &[("failed", &pr.failed), ("passed", &pr.passed)],
                )
            } else {
                crate::tr_with(
                    "%{failed} checks failed, %{passed} passed",
                    &[("failed", &pr.failed), ("passed", &pr.passed)],
                )
            };
            let first_failed = pr
                .checks
                .iter()
                .find(|c| {
                    matches!(
                        c.state.as_str(),
                        "failure" | "error" | "cancelled" | "timed_out" | "action_required"
                    )
                })
                .map(|c| match c.duration.as_deref() {
                    Some(d) if !d.is_empty() => format!("{} ({d})", c.name),
                    _ => c.name.clone(),
                });
            conds = conds.child(cond_row(
                CarbonIcon::ErrorFilled,
                ColorRole::SupportError,
                main,
                first_failed,
            ));
        } else if pr.going > 0 {
            any_cond = true;
            let main = crate::tr_with(
                "%{going} checks running, %{passed} passed",
                &[("going", &pr.going), ("passed", &pr.passed)],
            );
            conds = conds.child(cond_row(
                CarbonIcon::InProgress,
                ColorRole::Interactive,
                main,
                None,
            ));
        } else if pr.passed > 0 {
            any_cond = true;
            let main = crate::tr_with("%{passed} checks passed", &[("passed", &pr.passed)]);
            conds = conds.child(cond_row(
                CarbonIcon::CheckmarkFilled,
                ColorRole::SupportSuccess,
                main,
                None,
            ));
        }

        if pr.behind {
            any_cond = true;
            let behind_n = s.git.upstream.1;
            let main = if behind_n > 0 {
                crate::tr_with(
                    "%{n} commits behind %{base}",
                    &[("n", &behind_n), ("base", &base)],
                )
            } else {
                crate::tr_with("Behind %{base}", &[("base", &base)])
            };
            let sub = (!pr.conflicts).then(|| crate::tr("No conflicts yet").to_string());
            conds = conds.child(cond_row(
                CarbonIcon::WarningFilled,
                ColorRole::SupportWarning,
                main,
                sub,
            ));
        }

        if let Some((who, _, body)) = &pr.review_note {
            any_cond = true;
            let main = if decision == Some(ReviewDecision::Changes) {
                crate::tr_with("Changes requested by %{who}", &[("who", &who)])
            } else {
                crate::tr_with("Review from %{who}", &[("who", &who)])
            };
            conds = conds.child(cond_row(
                CarbonIcon::WarningFilled,
                ColorRole::SupportWarning,
                main,
                Some(format!("\u{201c}{body}\u{201d}")),
            ));
        }

        let project_scope = crate::desk::Place::project_of(s);
        let merge_method = self.settings_in(Some(&project_scope)).merge;
        let merge_label = match merge_method {
            Method::Squash => crate::tr("Squash and merge…"),
            Method::Merge => crate::tr("Create merge commit…"),
            Method::Rebase => crate::tr("Rebase and merge…"),
        };
        // Why Merge waits, said where it is pressed (`title="1 check failed"`).
        let merge_waits = if pr.failed == 1 {
            Some(crate::tr("1 check failed"))
        } else if pr.failed > 1 {
            Some(crate::tr_with("%{n} checks failed", &[("n", &pr.failed)]))
        } else if pr.going > 0 {
            Some(crate::tr("Its checks are still running"))
        } else if pr.conflicts {
            Some(crate::tr_with(
                "It conflicts with %{base}",
                &[("base", &base)],
            ))
        } else if pr.draft {
            Some(crate::tr("A draft is not merged"))
        } else {
            None
        };
        let merge_blocked = !open || merge_waits.is_some();
        let (key, url) = (s.key, pr.url.clone());
        let desk = cx.entity();

        let has_fix_or_update = open && (pr.failed > 0 || (pr.behind && !pr.conflicts));
        let mut acts_top = div().flex().flex_wrap().gap(px(8.));
        if open && pr.failed > 0 {
            let d = desk.clone();
            acts_top = acts_top.child(
                Button::new("fix-checks", crate::tr("Have it fix the checks"))
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Chat)
                    .on_click(move |_, _, cx| {
                        d.update(cx, |this, cx| {
                            this.say(
                                "The pull request's checks failed. Look at them (gh pr checks, and the failed runs' logs), fix what broke, commit and push.",
                                cx,
                            );
                        });
                    }),
            );
        }
        if open && pr.behind && !pr.conflicts {
            let (d1, d2) = (desk.clone(), desk.clone());
            acts_top = acts_top
                .child(
                    Button::new("update-branch", crate::tr("Update branch"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d1.update(cx, |this, cx| {
                                this.git_action(crate::repo::GitAction::UpdateBranch(false), cx);
                            });
                        }),
                )
                .child(
                    Button::new("update-rebase", crate::tr("Update with rebase"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d2.update(cx, |this, cx| {
                                this.git_action(crate::repo::GitAction::UpdateBranch(true), cx);
                            });
                        }),
                );
        }

        let (d_merge, d_refresh) = (desk.clone(), desk.clone());
        let open_url = url.clone();
        let acts_bottom = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .when(pr.state == "open", |d| {
                let merge = Button::new("merge-pr", merge_label)
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Sm)
                    .disabled(merge_blocked)
                    .on_click(move |_, _, cx| {
                        d_merge.update(cx, |this, cx| {
                            let p = this.session().map(crate::desk::Place::project_of);
                            let cfg = this.settings_in(p.as_ref());
                            this.git_action(
                                crate::repo::GitAction::Merge(cfg.merge, cfg.uncredit),
                                cx,
                            );
                        });
                    });
                match merge_waits {
                    Some(why) => d.child(Tooltip::new("merge-pr-why", merge).content(why)),
                    None => d.child(merge),
                }
            })
            .child(
                Button::new("open-pr", crate::tr("Open"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Launch)
                    .on_click(cx.listener(move |this, _, _, cx| this.browse(&open_url, cx))),
            )
            .child(
                Button::new("refresh-pr", crate::tr("Check again"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, _, cx| {
                        d_refresh.update(cx, |this, cx| {
                            this.refresh_git(key);
                            cx.notify();
                        });
                    }),
            );

        let blocked_reasons: Vec<String> = [
            (pr.failed == 1).then(|| crate::tr("1 check failed").to_string()),
            (pr.failed > 1)
                .then(|| crate::tr_with("%{n} checks failed", &[("n", &pr.failed)]).to_string()),
            (decision == Some(ReviewDecision::Changes))
                .then(|| crate::tr("changes requested").to_string()),
        ]
        .into_iter()
        .flatten()
        .collect();
        let blocked_red = open && (!blocked_reasons.is_empty() || pr.conflicts);
        let blocked_heading = (!blocked_reasons.is_empty())
            .then(|| crate::tr_with("Blocked: %{why}", &[("why", &blocked_reasons.join(", "))]));

        let merge_box = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(16.))
            .bg(theme::role(ColorRole::Layer02))
            .border_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .when(blocked_red, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(3.))
                        .bg(theme::role(ColorRole::SupportError)),
                )
            })
            .when_some(blocked_heading, |d, heading| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            Icon::carbon(CarbonIcon::ErrorFilled)
                                .size_length(px(16.))
                                .color(theme::role(ColorRole::SupportError)),
                        )
                        .child(
                            ui::text(faces, heading)
                                .type_style(TypeStyle::HeadingCompact01)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::role(ColorRole::TextPrimary)),
                        ),
                )
            })
            .when(any_cond, |d| d.child(conds))
            .when(has_fix_or_update, |d| d.child(acts_top))
            .child(acts_bottom);

        let watch_row = (pr.state == "open").then(|| {
            let (watching, number) = (s.meta.watch == Some(pr.number), pr.number);
            let agent_name = self.name_of(&s.meta.agent);
            let checked_at = *self
                .review
                .pr_checked_at
                .borrow_mut()
                .entry(key)
                .or_insert_with(SystemTime::now);
            let last_checked = when::clock(checked_at, self.settings.twelve);
            let watch_desc = format!(
                "{} {}",
                crate::tr_with(
                    "Checked every two minutes; when its checks finish or a review arrives, %{name} is told in this thread.",
                    &[("name", &agent_name)],
                ),
                crate::tr_with("Last checked %{when}.", &[("when", &last_checked)]),
            );
            let d_watch = desk.clone();
            div()
                .flex()
                .items_start()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(
                            ui::text(faces, crate::tr("Watch"))
                                .type_style(TypeStyle::Body01)
                                .text_color(theme::role(ColorRole::TextPrimary)),
                        )
                        .child(
                            ui::text(faces, watch_desc)
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextSecondary)),
                        ),
                )
                .child(
                    Switch::new("watch-pr")
                        .label(crate::tr("Watch"))
                        .hide_label(true)
                        .size(SwitchSize::Sm)
                        .checked(watching)
                        .on_checked_change(move |on, _, cx| {
                            d_watch.update(cx, |this, cx| {
                                if let Some(s) = this.sessions.at_mut(key) {
                                    s.meta.watch = on.then_some(number);
                                }
                                this.save_index();
                                cx.notify();
                            });
                        }),
                )
        });

        let checks_list = (!pr.checks.is_empty()).then(|| {
            let desk = desk.clone();
            let urls: Vec<String> = pr.checks.iter().map(|c| c.url.clone()).collect();
            let items: Vec<Check> = pr
                .checks
                .iter()
                .map(|c| {
                    let st = match c.state.as_str() {
                        "success" | "neutral" | "skipped" => ChecksStatus::Passed,
                        "failure" | "error" | "cancelled" | "timed_out" | "action_required" => {
                            ChecksStatus::Failed
                        }
                        "pending" | "queued" | "in_progress" | "expected" | "" => {
                            ChecksStatus::Running
                        }
                        _ => ChecksStatus::Passed,
                    };
                    Check::new(c.name.clone(), st, c.duration.clone().unwrap_or_default())
                })
                .collect();
            ChecksList::new("pr-checks")
                .checks(items)
                .details_label(crate::tr("Details"))
                .on_details(move |ix, _, cx| {
                    if let Some(u) = urls.get(ix).filter(|u| !u.is_empty()) {
                        desk.update(cx, |d, cx| d.browse(u, cx));
                    }
                })
        });

        let conflict_files: Option<String> = {
            let list: Vec<String> = files_of(s, &Scope::All)
                .unwrap_or_default()
                .iter()
                .filter(|f| f.patch.contains("<<<<<<<") || f.patch.contains("======="))
                .map(|f| f.path.clone())
                .collect();
            (!list.is_empty()).then(|| list.join(", "))
        };
        let conflict_box = (open && pr.conflicts).then(|| {
            let d_conf = desk.clone();
            let base_str = base.to_owned();
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(12.))
                .p(px(16.))
                .bg(theme::role(ColorRole::Layer02))
                .border_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(3.))
                        .bg(theme::role(ColorRole::SupportError)),
                )
                .child(cond_row(
                    CarbonIcon::ErrorFilled,
                    ColorRole::SupportError,
                    crate::tr_with("Conflicts with %{base}", &[("base", &base_str)]),
                    conflict_files,
                ))
                .child(
                    div().flex().gap(px(8.)).child(
                        Button::new("fix-conflicts", crate::tr("Have it resolve the conflicts"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Chat)
                            .on_click(move |_, _, cx| {
                                d_conf.update(cx, |this, cx| {
                                    this.say(
                                        "The pull request conflicts with its base branch. Bring the base in, resolve the conflicts, run the tests, commit and push.",
                                        cx,
                                    );
                                });
                            }),
                    ),
                )
        });

        let loaded_detail = self
            .forge
            .detail
            .as_ref()
            .and_then(|res| res.as_ref().ok())
            .filter(|d| d.item.number == pr.number);
        let loaded_item = loaded_detail.map(|d| &d.item).or_else(|| {
            self.forge
                .rows
                .items()
                .iter()
                .find(|i| i.number == pr.number)
        });
        let author = match loaded_item {
            Some(item) if item.viewer_authored || item.author.is_empty() => {
                crate::tr("you").to_string()
            }
            Some(item) => item.author.clone(),
            None if s.meta.worktree.is_some() => crate::tr("you").to_string(),
            None => s
                .git
                .commits
                .first()
                .map(|c| c.author.clone())
                .filter(|a| !a.is_empty())
                .unwrap_or_else(|| crate::tr("you").to_string()),
        };
        let created_clock = loaded_detail
            .and_then(|d| d.commits.first())
            .and_then(|c| when::parse(&c.when))
            .or_else(|| {
                (s.meta.worktree.is_some() && loaded_item.is_none_or(|it| it.viewer_authored))
                    .then_some(s.meta.begun)
            })
            .map(|t| when::clock(t, self.settings.twelve));
        let opened_by = match created_clock.filter(|c| !c.is_empty()) {
            Some(clock) => crate::tr_with(
                "Opened by %{author} at %{time}",
                &[("author", &author), ("time", &clock)],
            ),
            None => crate::tr_with("Opened by %{author}", &[("author", &author)]),
        };

        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(20.))
                .p(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            ui::mono(faces, meta_line)
                                .type_style(TypeStyle::Code01)
                                .text_color(theme::role(ColorRole::TextSecondary)),
                        )
                        .child(
                            // `.pr-title`: 20/28 at 600.
                            ui::text(faces, pr.title.clone())
                                .type_style(TypeStyle::Heading03)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::role(ColorRole::TextPrimary)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    Badge::new(state_label)
                                        .variant(badge_variant)
                                        .size(BadgeSize::Sm),
                                )
                                .child(
                                    ui::text(faces, opened_by)
                                        .type_style(TypeStyle::Label01)
                                        .text_color(theme::role(ColorRole::TextSecondary)),
                                )
                                .children(
                                    decision
                                        .map(|d| ReviewDecisionBadge::new(d).neutral_text(true)),
                                ),
                        ),
                )
                .child(merge_box)
                .children(watch_row)
                .children(checks_list)
                .children(conflict_box),
        )
    }
}
