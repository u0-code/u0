//! The Diff tab, as Carbon's right panel has it (`RightColumnStates` Columns 1 & 4):
//! the changes the scope picks, every file in one list as gpui-kit's diff view
//! reads their patch (folded or open, one column or side by side, wrapped or
//! not), a tree of the files beside it, words found and lit across all of them,
//! lines commented on for the agent, and the contextual git footer cards under
//! it. An edit in the thread is drawn by the same view.

use std::borrow::Cow;
use std::path::Path;

use gpui::component::{
    diff::{
        Diff, DiffAnnotation, DiffChangeIndicator, DiffFile, DiffFileStatus as KitStatus,
        DiffInlineUnit, DiffLinePosition, DiffMode, DiffSide, DiffState,
    },
    scroll::ScrollableElement as _,
};
use gpui::{AnyElement, Context, Div, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        AvatarColor, Badge, BadgeSize, BadgeVariant, Button, ButtonSize, ButtonVariant, FieldSize,
        Input as CarbonInput,
    },
    icons::{CarbonIcon, Icon},
    t3::review::{
        DiffFileHeader, DiffFileHeaderTexts, DiffFileTree, DiffHunk, DiffLine, DiffView,
        FileStatus, LineKind, ReviewComment, ReviewThreadCard, ReviewThreadTexts, Segment,
        TreeFile,
    },
    theme::LayerLevel,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
};

use super::{empty, fine};
use crate::{
    desk::Desk,
    fonts::Faces,
    git::{self, FileDiff, Scope},
    session::{Item, Session, State},
    theme, ui, when,
};

/// How tall a line of an edit stands in the thread, and how many show
/// before the rest scrolls.
const ROW: f32 = 20.;
const LINES_SHOWN: usize = 24;

/// The files `scope` changed in `s`: as git read them, or, for one call
/// and where git reads nothing (no repository), as the agent's edits were.
pub fn files_of<'a>(s: &'a Session, scope: &Scope) -> Option<Cow<'a, [FileDiff]>> {
    let from_git = match scope {
        Scope::All => s.total(),
        Scope::Turn(n) => s.turns.get(*n).and_then(|t| t.diff.as_ref()),
        Scope::Call(item) => return Some(Cow::Owned(edits(s, Some(*item)))),
        scope => s
            .git
            .scoped
            .as_ref()
            .filter(|(at, _)| at == scope)
            .map(|(_, files)| files),
    };
    match from_git {
        Some(files) => Some(Cow::Borrowed(files)),
        None if s.git_dir().is_none() && *scope == Scope::All => Some(Cow::Owned(edits(s, None))),
        None => None,
    }
}

/// The agent's edits, each a file of its own, its path from the folder; a
/// file edited again is named with which edit it is.
fn edits(s: &Session, only: Option<usize>) -> Vec<FileDiff> {
    let mut out: Vec<FileDiff> = Vec::new();
    for (i, item) in s.items.iter().enumerate() {
        let Item::Tool(t) = item else { continue };
        if only.is_some_and(|o| o != i) {
            continue;
        }
        let diffs = t.call.content.iter().filter_map(|c| match c {
            agent_client_protocol::v1::schema::ToolCallContent::Diff(d) => Some(d),
            _ => None,
        });
        for (n, d) in diffs.enumerate() {
            let mut d = d.clone();
            d.path = d
                .path
                .strip_prefix(&s.meta.folder)
                .unwrap_or(&d.path)
                .to_path_buf();
            let mut file = git::edit_diff(&d, t.starts.get(n).copied().flatten());
            let again = out
                .iter()
                .filter(|f| f.path.starts_with(&file.path))
                .count();
            if again > 0 {
                let named = format!("{} \u{00b7} edit {}", file.path, again + 1);
                file.patch = file
                    .patch
                    .replace(&format!("b/{}\n", file.path), &format!("b/{named}\n"));
                file.patch = file
                    .patch
                    .replace(&format!("a/{}\n", file.path), &format!("a/{named}\n"));
                file.path = named;
            }
            out.push(file);
        }
    }
    out
}

/// What gpui-kit's view reads of `files`: each patch parsed, its language
/// from its own name (a second edit of a file is named for it).
fn parsed(files: &[&FileDiff]) -> Vec<DiffFile> {
    files
        .iter()
        .filter_map(|f| DiffFile::parse(&f.patch).ok())
        .flatten()
        .map(|d| {
            let path = d.path().to_string();
            match path.split_once(" \u{00b7} edit ") {
                Some((real, _)) => {
                    let ext = Path::new(real)
                        .extension()
                        .map(|e| e.to_string_lossy().into_owned());
                    d.with_language(ext.unwrap_or_default())
                }
                None => d,
            }
        })
        .collect()
}

/// Infer Carbon's `FileStatus` (`A`, `M`, `D`, `R`) from a `FileDiff` patch.
pub(crate) fn file_status_of(f: &FileDiff) -> FileStatus {
    if f.patch.contains("\nrename from ") {
        FileStatus::Renamed
    } else if f.patch.contains("\nnew file mode ") || f.patch.contains("--- /dev/null\n") {
        FileStatus::Added
    } else if f.patch.contains("\ndeleted file mode ") || f.patch.contains("+++ /dev/null\n") {
        FileStatus::Deleted
    } else {
        FileStatus::Modified
    }
}

/// Whether a file is a test's, by the names the common languages give
/// them: in a folder of tests, or named for one.
pub(super) fn is_test(path: &str) -> bool {
    let mut parts = path.split('/').rev();
    let name = parts.next().unwrap_or_default();
    let stem = name.split('.').next().unwrap_or_default();
    parts.any(|d| matches!(d, "test" | "tests" | "__tests__" | "spec" | "fixtures"))
        || name.contains(".test.")
        || name.contains(".spec.")
        || stem.starts_with("test_")
        || stem.ends_with("_test")
        || stem.ends_with("_spec")
        || stem.ends_with("Test")
        || stem.ends_with("Tests")
}

/// Parse `@@ -a[,b] +c[,d] @@` start line numbers `(old_start, new_start)`.
fn parse_hunk_starts(header: &str) -> (u32, u32) {
    let inner = header
        .strip_prefix("@@ ")
        .and_then(|s| s.split(" @@").next())
        .unwrap_or_default();
    let mut parts = inner.split_whitespace();
    let old_start = parts
        .next()
        .and_then(|p| p.strip_prefix('-'))
        .and_then(|p| p.split(',').next())
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(1);
    let new_start = parts
        .next()
        .and_then(|p| p.strip_prefix('+'))
        .and_then(|p| p.split(',').next())
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(1);
    (old_start, new_start)
}

/// Split `old` and `new` into common prefix, changed middle (`Segment::Word`),
/// and common suffix when `highlight_words` is active.
fn word_segments(old: &str, new: &str) -> (Vec<Segment>, Vec<Segment>) {
    let prefix = old
        .char_indices()
        .zip(new.chars())
        .take_while(|((_, a), b)| a == b)
        .map(|((i, a), _)| i + a.len_utf8())
        .last()
        .unwrap_or(0);
    let old_tail = &old[prefix..];
    let new_tail = &new[prefix..];
    let suffix = old_tail
        .chars()
        .rev()
        .zip(new_tail.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let old_mid_end = old.len().saturating_sub(suffix);
    let new_mid_end = new.len().saturating_sub(suffix);
    let build = |s: &str, mid_end: usize| {
        let mut out = Vec::new();
        if prefix > 0 {
            out.push(Segment::Text(s[..prefix].to_owned().into()));
        }
        if mid_end > prefix {
            out.push(Segment::Word(s[prefix..mid_end].to_owned().into()));
        }
        if mid_end < s.len() {
            out.push(Segment::Text(s[mid_end..].to_owned().into()));
        }
        out
    };
    (build(old, old_mid_end), build(new, new_mid_end))
}

/// Parse a unified diff `patch` into `u0ui` [`DiffHunk`]s.
pub(crate) fn parse_hunks(patch: &str, highlight_words: bool) -> Vec<DiffHunk> {
    let mut hunks: Vec<DiffHunk> = Vec::new();
    let mut old_ln = 1u32;
    let mut new_ln = 1u32;
    for raw in patch.lines() {
        if raw.starts_with("@@ ") {
            (old_ln, new_ln) = parse_hunk_starts(raw);
            hunks.push(DiffHunk::new(raw.to_owned(), []));
            continue;
        }
        let Some(hunk) = hunks.last_mut() else {
            continue;
        };
        if let Some(code) = raw.strip_prefix('+') {
            hunk.lines.push(DiffLine::added(new_ln, code.to_owned()));
            new_ln += 1;
        } else if let Some(code) = raw.strip_prefix('-') {
            hunk.lines.push(DiffLine::removed(old_ln, code.to_owned()));
            old_ln += 1;
        } else if let Some(code) = raw.strip_prefix(' ') {
            hunk.lines
                .push(DiffLine::context(old_ln, new_ln, code.to_owned()));
            old_ln += 1;
            new_ln += 1;
        }
    }
    if highlight_words {
        for hunk in &mut hunks {
            let mut i = 0;
            while i < hunk.lines.len() {
                if hunk.lines[i].kind != LineKind::Removed {
                    i += 1;
                    continue;
                }
                let del_start = i;
                while i < hunk.lines.len() && hunk.lines[i].kind == LineKind::Removed {
                    i += 1;
                }
                let del_end = i;
                let add_start = i;
                while i < hunk.lines.len() && hunk.lines[i].kind == LineKind::Added {
                    i += 1;
                }
                let add_end = i;
                if del_end - del_start == add_end - add_start && del_end > del_start {
                    for k in 0..(del_end - del_start) {
                        let old_s = match hunk.lines[del_start + k].code.first() {
                            Some(Segment::Text(t)) => t.to_string(),
                            _ => continue,
                        };
                        let new_s = match hunk.lines[add_start + k].code.first() {
                            Some(Segment::Text(t)) => t.to_string(),
                            _ => continue,
                        };
                        let (old_segs, new_segs) = word_segments(&old_s, &new_s);
                        hunk.lines[del_start + k].code = old_segs;
                        hunk.lines[add_start + k].code = new_segs;
                    }
                }
            }
        }
    }
    hunks
}

/// Extract the old path from a `rename from <path>` patch line, if present.
pub(crate) fn renamed_from(patch: &str) -> Option<String> {
    patch
        .lines()
        .find_map(|l| l.strip_prefix("rename from "))
        .map(str::to_owned)
}

/// Build `TreeFile` entries for a diff file tree, honoring `hide_tests`.
pub(super) fn diff_tree_files(s: &Session, scope: &Scope, hide_tests: bool) -> Vec<TreeFile> {
    files_of(s, scope)
        .unwrap_or_default()
        .iter()
        .filter(|f| !(hide_tests && is_test(&f.path)))
        .map(|f| {
            TreeFile::new(f.path.clone(), file_status_of(f), f.added, f.gone)
                .viewed(s.git.viewed.contains(&f.path))
        })
        .collect()
}

/// One `.ft` contextual git card under the diff (`RightColumnStates` Column 4).
fn ft_card(
    faces: &Faces,
    heading: impl Into<SharedString>,
    line: Div,
    actions: Option<Div>,
    note: impl Into<SharedString>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme::role(ColorRole::Background))
        .border_1()
        .border_color(theme::role(ColorRole::BorderSubtle01))
        .child(
            div().px(px(16.)).pt(px(12.)).pb(px(4.)).child(
                ui::text(faces, heading)
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextSecondary)),
            ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .px(px(16.))
                .pt(px(8.))
                .pb(px(16.))
                .child(line)
                .children(actions)
                .child(
                    ui::text(faces, note)
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary)),
                ),
        )
}

/// How many lines a file's diff changes before it is large: folded where
/// the settings fold large files (`collapse_large_diffs`).
const LARGE: usize = 400;

/// The unit a diff marks the changes inside a line in, as the settings
/// say (`highlight_words`): words, or none.
pub(crate) fn inline_unit(settings: &crate::settings::Settings) -> Option<DiffInlineUnit> {
    settings.highlight_words.then_some(DiffInlineUnit::Word)
}

impl Desk {
    /// Give the column's diff view the files the scope picks now, when they
    /// are not what it holds: drawn each frame, so set only on a change.
    pub(crate) fn sync_diff(&mut self, cx: &mut Context<Self>) {
        let Some((key, held, parsed, large)) = self.session().map(|s| {
            let files = files_of(s, &self.review.scope).unwrap_or_default();
            let shown: Vec<&FileDiff> = files
                .iter()
                .filter(|f| !(self.settings.hide_test_files && is_test(&f.path)))
                .collect();
            let held = (
                s.key,
                self.review.scope.clone(),
                shown.len(),
                shown.iter().map(|f| f.patch.len()).sum::<usize>(),
            );
            let parsed = (self.review.shown.as_ref() != Some(&held)).then(|| parsed(&shown));
            let folded = self.settings.diff_folded;
            let large: Vec<SharedString> = (shown.iter())
                .filter(|_| !folded && self.settings.collapse_large_diffs)
                .filter(|f| f.added + f.gone > LARGE)
                .map(|f| f.path.clone().into())
                .collect();
            (s.key, held, parsed, large)
        }) else {
            return;
        };
        if self.review.folded_scope.as_ref() != Some(&(key, self.review.scope.clone())) {
            self.review.folded_files.clear();
            self.review.folded_scope = Some((key, self.review.scope.clone()));
        }
        let mode = if self.settings.side_by_side {
            DiffMode::Split
        } else {
            DiffMode::Unified
        };
        let state = self.review.diff.clone();
        if let Some(parsed) = parsed {
            let folded = self.settings.diff_folded;
            state.update(cx, |st, cx| {
                st.set_files(parsed, cx);
                st.set_all_files_collapsed(folded, cx);
                st.set_files_collapsed(large, true, cx);
            });
            self.review.shown = Some(held);
        }
        let reveal = self.review.reveal.take();
        if let Some(ref path) = reveal {
            self.review.folded_files.insert(path.clone(), false);
        }
        let unit = inline_unit(&self.settings);
        state.update(cx, |st, cx| {
            st.set_mode(mode, cx);
            st.set_inline_unit(unit, cx);
            if let Some(path) = reveal.filter(|p| st.files().iter().any(|f| f.path() == p)) {
                st.set_file_collapsed(&path, false, cx);
                st.scroll_to_file(&path, cx);
            }
        });
    }

    /// Show `path`'s changes: the Diff tab, its file open and in view.
    pub fn reveal_in_diff(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(folder) = self.session().map(|s| s.meta.folder.clone()) else {
            return;
        };
        let named = path
            .strip_prefix(&folder)
            .unwrap_or(path)
            .display()
            .to_string();
        self.review.reveal = Some(named);
        self.open_surface(crate::desk::Surface::Diff, cx);
    }

    /// Show the commit `id` in the Diff tab, when the session on screen works
    /// in a repository: true when it does.
    pub fn show_commit(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        if self.session().is_none_or(|s| s.git_dir().is_none()) {
            return false;
        }
        self.show_changes(Scope::Commit(id.to_owned()), cx);
        true
    }

    /// Whether `f` is currently folded in the diff view.
    fn is_file_folded(&self, s: &Session, f: &FileDiff) -> bool {
        self.review
            .folded_files
            .get(&f.path)
            .copied()
            .unwrap_or_else(|| {
                self.settings.diff_folded
                    || (self.settings.collapse_large_diffs && f.added + f.gone > LARGE)
                    || s.git.viewed.contains(&f.path)
            })
    }

    /// The Diff tab.
    pub(super) fn diff_tab(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let files = files_of(s, &self.review.scope);
        let reading = matches!(
            self.review.scope,
            Scope::Branch | Scope::Commit(_) | Scope::Uncommitted
        ) && files.is_none();
        let files = files.unwrap_or_default();
        let tests = files.iter().filter(|f| is_test(&f.path)).count();
        let shown = files.len()
            - if self.settings.hide_test_files {
                tests
            } else {
                0
            };
        let head = self.diff_bar(faces, s, cx);

        let body = if reading {
            div()
                .flex_1()
                .px(px(16.))
                .border_t_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(empty(crate::tr("Reading git…")))
        } else if shown == 0 {
            div()
                .flex_1()
                .px(px(16.))
                .border_t_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(empty(if s.git_dir().is_some() {
                    crate::tr("Nothing changed here.")
                } else {
                    crate::tr("Files the agent changes show here.")
                }))
        } else {
            div()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .border_t_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(self.diff_view(s, cx))
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(head)
            .children(self.pending_strip(faces, s, cx))
            .child(body)
            .children(self.diff_foot(faces, s, cx))
    }

    /// `.rp-pending` (`Main`): the comments not sent yet, over the files,
    /// with `Send to <agent>`.
    fn pending_strip(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Option<Div> {
        let said = self.review.comments.len();
        if said == 0 {
            return None;
        }
        let count = if said == 1 {
            crate::tr("1 pending comment")
        } else {
            crate::tr_with("%{n} pending comments", &[("n", &said)])
        };
        let desk = cx.entity();
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .min_h(px(36.))
                .pl(px(16.))
                .pr(px(8.))
                .bg(theme::role(ColorRole::Layer01))
                .border_b_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(
                    Icon::carbon(CarbonIcon::Chat)
                        .size_length(px(16.))
                        .color(theme::role(ColorRole::IconSecondary)),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .gap(px(4.))
                        .child(
                            ui::text(faces, count)
                                .flex_none()
                                .type_style(TypeStyle::Label01)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::role(ColorRole::TextPrimary)),
                        )
                        .child(ui::one_line(
                            ui::text(faces, crate::tr("\u{00b7} not sent yet"))
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextSecondary)),
                        )),
                )
                .child(
                    Button::new(
                        "send-comments",
                        crate::tr_with(
                            "Send to %{name}",
                            &[("name", &self.name_of(&s.meta.agent))],
                        ),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, window, cx| {
                        desk.update(cx, |this, cx| this.send_comments(window, cx));
                    }),
                ),
        )
    }

    /// Carbon `DiffFileTree` over the current scope's changed files.
    pub(super) fn diff_file_tree(
        &self,
        id: &'static str,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> DiffFileTree {
        let tree_files = diff_tree_files(s, &self.review.scope, self.settings.hide_test_files);
        let selected_file = self
            .review
            .selected_file
            .clone()
            .filter(|sel| tree_files.iter().any(|f| f.path.as_ref() == sel.as_str()))
            .or_else(|| tree_files.first().map(|f| f.path.to_string()))
            .map(SharedString::from);
        let desk = cx.entity();
        let diff_state = self.review.diff.clone();
        DiffFileTree::new(id)
            .files(tree_files)
            .selected(selected_file)
            .viewed_label(crate::tr("Viewed"))
            .on_select(move |path, _, cx| {
                let path_str = path.to_string();
                desk.update(cx, |this, cx| {
                    this.review.selected_file = Some(path_str.clone());
                    this.review.folded_files.insert(path_str.clone(), false);
                    cx.notify();
                });
                diff_state.update(cx, |st, cx| {
                    st.set_file_collapsed(&path_str, false, cx);
                    st.scroll_to_file(&path_str, cx);
                });
            })
    }

    /// Render a draft comment input box or a saved `ReviewThreadCard`.
    fn comment_card(
        &self,
        path: &Path,
        line: usize,
        said: &str,
        at: std::time::SystemTime,
        cx: &Context<Self>,
    ) -> ReviewThreadCard {
        let desk = cx.entity();
        let (d_edit, d_del) = (desk.clone(), desk);
        let edit_path = path.to_path_buf();
        let del_path = path.to_path_buf();
        let clock = when::clock(at, self.settings.twelve);
        let you = ReviewComment::new(crate::tr("You"), clock, said.to_owned())
            .note(crate::tr_with("on line %{n}", &[("n", &line)]))
            .icon(CarbonIcon::User)
            .color(AvatarColor::Gray);
        ReviewThreadCard::new(SharedString::from(format!(
            "comment-{}-{line}",
            path.display()
        )))
        .draft(true)
        .in_diff(true)
        .comments([you])
        .texts(ReviewThreadTexts {
            pending: crate::tr("Pending"),
            not_sent: crate::tr("Not sent yet"),
            edit: crate::tr("Edit"),
            delete: crate::tr("Delete"),
            ..ReviewThreadTexts::default()
        })
        .on_edit(move |window, cx| {
            let p = edit_path.clone();
            d_edit.update(cx, |d, cx| d.begin_comment(p, line, window, cx));
        })
        .on_delete(move |_, cx| {
            let p = del_path.clone();
            d_del.update(cx, |d, cx| d.drop_comment(&p, line, cx));
        })
    }

    /// Render the `Field02` draft input card with Save & Cancel.
    fn draft_comment_box(&self, id: SharedString, cx: &Context<Self>) -> Div {
        let desk_save = cx.entity();
        let desk_cancel = cx.entity();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            .bg(theme::role(ColorRole::Layer02))
            .border_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .child(
                CarbonInput::new(id, &self.review.comment)
                    .placeholder(crate::tr("What of this line?"))
                    .size(FieldSize::Sm)
                    .layer(LayerLevel::Two),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        Button::new("draft-comment-cancel", crate::tr("Cancel"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                desk_cancel.update(cx, |d, cx| d.cancel_comment(window, cx));
                            }),
                    )
                    .child(
                        Button::new("draft-comment-save", crate::tr("Save"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                desk_save.update(cx, |d, cx| d.save_comment(window, cx));
                            }),
                    ),
            )
    }

    /// The diff view: Carbon `DiffFileHeader` + `DiffView` (unified, in the
    /// narrow column and `ReviewCommit`'s Unified mode), or `gpui-kit`'s
    /// side-by-side split view when `ReviewCommit` selects Side by side.
    pub(super) fn diff_view(&self, s: &Session, cx: &mut Context<Self>) -> AnyElement {
        if self.panes.whole && self.settings.side_by_side {
            return self.split_diff_view(s, cx).into_any_element();
        }
        let whole = self.panes.whole;
        let files = files_of(s, &self.review.scope).unwrap_or_default();
        let shown: Vec<&FileDiff> = files
            .iter()
            .filter(|f| !(self.settings.hide_test_files && is_test(&f.path)))
            .collect();
        let key = s.key;
        let desk = cx.entity();
        let mut list = div()
            .id("diff-unified-scroll")
            .flex()
            .flex_col()
            .size_full()
            .bg(theme::role(ColorRole::Background))
            .overflow_y_scrollbar();

        for (fix, f) in shown.into_iter().enumerate() {
            let path = f.path.clone();
            let path_buf = std::path::PathBuf::from(&path);
            let folded = self.is_file_folded(s, f);
            let file_comments: Vec<(usize, &str, std::time::SystemTime)> = self
                .review
                .comments
                .iter()
                .filter(|c| c.0 == path_buf)
                .map(|c| {
                    let at = self
                        .review
                        .comment_times
                        .get(&(c.0.clone(), c.1))
                        .copied()
                        .unwrap_or_else(std::time::SystemTime::now);
                    (c.1, c.2.as_str(), at)
                })
                .collect();
            let (d_toggle, d_viewed) = (desk.clone(), desk.clone());
            let t_path = path.clone();
            let v_path = path.clone();
            let mut header = DiffFileHeader::new(
                SharedString::from(format!("dfh-{fix}-{path}")),
                path.clone(),
            )
            .bar(whole)
            .status(file_status_of(f))
            .stat(f.added, f.gone)
            .collapsed(folded)
            .comments(file_comments.len())
            .viewed(s.git.viewed.contains(&path))
            .texts(DiffFileHeaderTexts {
                collapse: crate::tr("Collapse file"),
                expand: crate::tr("Expand file"),
                copy: crate::tr("Copy path"),
                copied: crate::tr("Copied!"),
                viewed: crate::tr("Viewed"),
            })
            .on_toggle(move |_, cx| {
                let p = t_path.clone();
                d_toggle.update(cx, |d, cx| {
                    d.review.folded_files.insert(p, !folded);
                    cx.notify();
                });
            })
            .on_viewed(move |next, _, cx| {
                let p = v_path.clone();
                d_viewed.update(cx, |d, cx| {
                    if let Some(s) = d.sessions.at_mut(key) {
                        if next {
                            s.git.viewed.insert(p.clone());
                        } else {
                            s.git.viewed.remove(&p);
                        }
                    }
                    d.review.folded_files.insert(p, next);
                    cx.notify();
                });
            });
            if let Some(old) = renamed_from(&f.patch) {
                header = header.renamed_from(old);
            }
            list = list.child(header);
            if folded {
                continue;
            }
            let hunks = parse_hunks(&f.patch, self.settings.highlight_words);
            let line_numbers: Vec<Vec<usize>> = hunks
                .iter()
                .map(|h| {
                    h.lines
                        .iter()
                        .map(|l| l.new.or(l.old).unwrap_or(0) as usize)
                        .collect()
                })
                .collect();
            let mut view = DiffView::new(SharedString::from(format!("dfv-{fix}-{path}")))
                .comment_label(crate::tr("Comment on this line"));
            for (hi, lines) in line_numbers.iter().enumerate() {
                for (li, &line_no) in lines.iter().enumerate() {
                    if self.review.commenting.as_ref() == Some(&(path_buf.clone(), line_no)) {
                        view = view.annotation(
                            hi,
                            li,
                            self.draft_comment_box(
                                SharedString::from(format!("draft-{fix}-{hi}-{li}")),
                                cx,
                            ),
                        );
                    } else if let Some((_, said, at)) =
                        file_comments.iter().find(|(ln, _, _)| *ln == line_no)
                    {
                        view = view.annotation(
                            hi,
                            li,
                            self.comment_card(&path_buf, line_no, said, *at, cx),
                        );
                    }
                }
            }
            let d_comment = desk.clone();
            let c_path = path_buf;
            view = view.hunks(hunks).on_comment(move |hi, li, window, cx| {
                if let Some(&line_no) = line_numbers.get(hi).and_then(|v| v.get(li)) {
                    let p = c_path.clone();
                    d_comment.update(cx, |d, cx| d.begin_comment(p, line_no, window, cx));
                }
            });
            list = list.child(view);
        }

        list.into_any_element()
    }

    /// `gpui-kit`'s side-by-side split view for `ReviewCommit`'s `Side by side` mode.
    fn split_diff_view(&self, s: &Session, cx: &mut Context<Self>) -> impl IntoElement {
        let desk = cx.entity();
        let commenting = self.review.commenting.clone();
        let comments = self.review.comments.clone();
        let comment_times = self.review.comment_times.clone();
        let mut notes: Vec<DiffAnnotation> = comments
            .iter()
            .map(|(path, line, _)| {
                let path = path.display().to_string();
                DiffAnnotation::line(
                    SharedString::from(format!("said-{path}-{line}")),
                    DiffLinePosition::new(path, DiffSide::Modified, *line),
                )
            })
            .collect();
        if let Some((path, line)) = &commenting {
            let path = path.display().to_string();
            notes.push(DiffAnnotation::line(
                "saying",
                DiffLinePosition::new(path, DiffSide::Modified, *line),
            ));
        }
        let input = self.review.comment.clone();
        let twelve = self.settings.twelve;
        let (viewed_set, whole) = (s.git.viewed.clone(), self.panes.whole);
        let said_paths: Vec<String> = (self.review.comments.iter())
            .map(|c| c.0.display().to_string())
            .collect();
        let diff_state = self.review.diff.clone();
        let key = s.key;
        Diff::new(&self.review.diff)
            .size_full()
            .soft_wrap(self.settings.diff_wrap)
            .change_indicator(DiffChangeIndicator::None)
            .annotations(notes)
            .render_annotation({
                let desk = desk.clone();
                move |note, _, _| -> AnyElement {
                    let Some(at) = note.position() else {
                        return div().into_any_element();
                    };
                    let (path, line) = (std::path::PathBuf::from(at.path().as_ref()), at.line());
                    let wrap = div()
                        .pt(px(12.))
                        .pb(px(16.))
                        .pl(px(if whole { 116. } else { 16. }))
                        .pr(px(if whole { 24. } else { 16. }))
                        .bg(theme::role(ColorRole::Background));
                    if *note.id() == gpui::ElementId::from("saying") {
                        let (d_save, d_cancel) = (desk.clone(), desk.clone());
                        return wrap
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.))
                                    .p(px(12.))
                                    .bg(theme::role(ColorRole::Layer02))
                                    .border_1()
                                    .border_color(theme::role(ColorRole::BorderSubtle01))
                                    .child(
                                        CarbonInput::new("split-draft-comment", &input)
                                            .placeholder(crate::tr("What of this line?"))
                                            .size(FieldSize::Sm)
                                            .layer(LayerLevel::Two),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .justify_end()
                                            .gap(px(8.))
                                            .child(
                                                Button::new(
                                                    "split-draft-cancel",
                                                    crate::tr("Cancel"),
                                                )
                                                .variant(ButtonVariant::Ghost)
                                                .size(ButtonSize::Sm)
                                                .on_click(move |_, window, cx| {
                                                    d_cancel.update(cx, |d, cx| {
                                                        d.cancel_comment(window, cx);
                                                    });
                                                }),
                                            )
                                            .child(
                                                Button::new("split-draft-save", crate::tr("Save"))
                                                    .variant(ButtonVariant::Primary)
                                                    .size(ButtonSize::Sm)
                                                    .on_click(move |_, window, cx| {
                                                        d_save.update(cx, |d, cx| {
                                                            d.save_comment(window, cx);
                                                        });
                                                    }),
                                            ),
                                    ),
                            )
                            .into_any_element();
                    }
                    let said = comments
                        .iter()
                        .find(|c| c.0 == path && c.1 == line)
                        .map(|c| c.2.clone())
                        .unwrap_or_default();
                    let at = comment_times
                        .get(&(path.clone(), line))
                        .copied()
                        .unwrap_or_else(std::time::SystemTime::now);
                    let (d_edit, d_del) = (desk.clone(), desk.clone());
                    let edit_path = path.clone();
                    let you = ReviewComment::new(crate::tr("You"), when::clock(at, twelve), said)
                        .note(crate::tr_with("on line %{n}", &[("n", &line)]))
                        .icon(CarbonIcon::User)
                        .color(AvatarColor::Gray);
                    wrap.child(
                        ReviewThreadCard::new(SharedString::from(format!("comment-{line}")))
                            .draft(true)
                            .in_diff(true)
                            .comments([you])
                            .texts(ReviewThreadTexts {
                                pending: crate::tr("Pending"),
                                not_sent: crate::tr("Not sent yet"),
                                edit: crate::tr("Edit"),
                                delete: crate::tr("Delete"),
                                ..ReviewThreadTexts::default()
                            })
                            .on_edit(move |window, cx| {
                                let p = edit_path.clone();
                                d_edit.update(cx, |d, cx| d.begin_comment(p, line, window, cx));
                            })
                            .on_delete(move |_, cx| {
                                let p = path.clone();
                                d_del.update(cx, |d, cx| d.drop_comment(&p, line, cx));
                            }),
                    )
                    .into_any_element()
                }
            })
            .on_add_annotation({
                let desk = desk.clone();
                move |range, window, cx| {
                    let (path, line) =
                        (std::path::PathBuf::from(range.path().as_ref()), range.end());
                    desk.update(cx, |d, cx| d.begin_comment(path, line, window, cx));
                }
            })
            .render_header({
                let said = said_paths.clone();
                move |file, _, cx| {
                    let path = file.path().to_string();
                    let status = match file.status() {
                        KitStatus::Added => FileStatus::Added,
                        KitStatus::Deleted => FileStatus::Deleted,
                        KitStatus::Renamed | KitStatus::Copied => FileStatus::Renamed,
                        _ => FileStatus::Modified,
                    };
                    let folded = diff_state.read(cx).is_file_collapsed(file.path());
                    let (desk, diff_state) = (desk.clone(), diff_state.clone());
                    let vpath = path.clone();
                    DiffFileHeader::new(SharedString::from(format!("head-{path}")), path.clone())
                        .bare(true)
                        .bar(whole)
                        .status(status)
                        .stat(file.additions(), file.deletions())
                        .collapsed(folded)
                        .comments(said.iter().filter(|p| **p == path).count())
                        .viewed(viewed_set.contains(&path))
                        .when_some(
                            match (file.original_path(), file.modified_path()) {
                                (Some(old), Some(new)) if old != new => Some(old.clone()),
                                _ => None,
                            },
                            DiffFileHeader::renamed_from,
                        )
                        .texts(DiffFileHeaderTexts {
                            copy: crate::tr("Copy path"),
                            copied: crate::tr("Copied!"),
                            viewed: crate::tr("Viewed"),
                            ..DiffFileHeaderTexts::default()
                        })
                        .on_viewed(move |next, _, cx| {
                            let p = vpath.clone();
                            desk.update(cx, |d, cx| {
                                if let Some(s) = d.sessions.at_mut(key) {
                                    if next {
                                        s.git.viewed.insert(p.clone());
                                    } else {
                                        s.git.viewed.remove(&p);
                                    }
                                }
                                cx.notify();
                            });
                            diff_state.update(cx, |st, cx| st.set_file_collapsed(&p, next, cx));
                        })
                }
            })
    }

    /// Under the diff (`RightColumnStates` Column 4): contextual `.ft` cards
    /// offering what git can do for the repository's current state.
    fn diff_foot(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Option<Div> {
        let (ahead, behind, origin) = s.git.upstream;
        let gh = self.on_path.contains(&"gh");
        let idle = !matches!(s.state, State::Working | State::Opening);
        let file_count = files_of(s, &Scope::All).map_or(0, |f| f.len());
        let clean = file_count == 0;
        let has_repo = s.git_dir().is_some();
        let place = crate::desk::Place::project_of(s);
        let desk = cx.entity();

        let mut cards: Vec<Div> = Vec::new();

        if let Some(pr) = s.git.pr.as_ref().filter(|p| p.state == "merged") {
            let base = if pr.base.is_empty() {
                "main"
            } else {
                pr.base.as_str()
            };
            let line = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    Badge::new(crate::tr("Merged"))
                        .variant(BadgeVariant::Purple)
                        .size(BadgeSize::Sm),
                )
                .child(
                    ui::text(
                        faces,
                        match (pr.merged_at.as_deref()).and_then(crate::when::parse) {
                            Some(t) => crate::tr_with(
                                "#%{n} merged into %{base} at %{time}",
                                &[
                                    ("n", &pr.number),
                                    ("base", &base),
                                    (
                                        "time",
                                        &crate::when::short_at(
                                            t,
                                            std::time::SystemTime::now(),
                                            self.settings.twelve,
                                        ),
                                    ),
                                ],
                            ),
                            None => crate::tr_with(
                                "#%{n} merged into %{base}",
                                &[("n", &pr.number), ("base", &base)],
                            ),
                        },
                    )
                    .type_style(TypeStyle::Body01)
                    .text_color(theme::role(ColorRole::TextPrimary)),
                );
            cards.push(ft_card(
                faces,
                crate::tr("Its pull request merged"),
                line,
                None,
                if self.settings_on(s.host).settle_merged {
                    crate::tr(
                        "The thread settles on its own (Threads › Auto-settle merged threads). Its worktree stays until you archive it.",
                    )
                } else {
                    crate::tr("Its worktree stays until you archive it.")
                },
            ));
        } else if has_repo
            && !origin
            && gh
            && !(self.settings_on(s.host).prefs.get(&place.folder))
                .is_some_and(|p| p.closed.publish)
        {
            let project = s.meta.project.file_name().map_or_else(
                || Desk::shown(&s.meta.project),
                |n| n.to_string_lossy().into_owned(),
            );
            let line = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    Icon::carbon(CarbonIcon::Earth)
                        .size_length(px(16.))
                        .color(theme::role(ColorRole::IconSecondary)),
                )
                .child(
                    ui::text(faces, crate::tr("Not on any host"))
                        .type_style(TypeStyle::Body01)
                        .text_color(theme::role(ColorRole::TextPrimary)),
                );
            let (d_priv, d_pub) = (desk.clone(), desk.clone());
            let acts = div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    Button::new("pub-private", crate::tr("Publish, private"))
                        .variant(ButtonVariant::Primary)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d_priv.update(cx, |this, cx| {
                                this.git_action(crate::repo::GitAction::Publish(false), cx);
                            });
                        }),
                )
                .child(
                    Button::new("pub-public", crate::tr("Public"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d_pub.update(cx, |this, cx| {
                                this.git_action(crate::repo::GitAction::Publish(true), cx);
                            });
                        }),
                );
            cards.push(ft_card(
                faces,
                crate::tr_with(
                    "No remote yet \u{00b7} %{project}",
                    &[("project", &project)],
                ),
                line,
                Some(acts),
                crate::tr(
                    "A new GitHub repository under your gh login, pushed. Offered where gh is installed.",
                ),
            ));
        } else if has_repo && s.git.pr.is_none() && (!clean || ahead > 0) {
            let branch = s.branch.as_deref().unwrap_or("HEAD");
            let files_word = if file_count == 1 {
                crate::tr("1 file")
            } else {
                crate::tr_with("%{n} files", &[("n", &file_count)])
            };
            let ahead_word = if ahead == 1 {
                crate::tr("1 commit ahead")
            } else {
                crate::tr_with("%{n} commits ahead", &[("n", &ahead)])
            };
            let summary = crate::tr_with(
                "%{branch} \u{00b7} %{files}, %{ahead}",
                &[
                    ("branch", &branch),
                    ("files", &files_word),
                    ("ahead", &ahead_word),
                ],
            );
            let line = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    Icon::carbon(CarbonIcon::Branch)
                        .size_length(px(16.))
                        .color(theme::role(ColorRole::IconSecondary)),
                )
                .child(
                    ui::mono(faces, summary)
                        .type_style(TypeStyle::Code01)
                        .text_color(theme::role(ColorRole::TextPrimary)),
                );
            let (d_commit, d_pr, key) = (desk.clone(), desk.clone(), s.key);
            let acts = (!self.review.committing).then(|| {
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        Button::new("commit", crate::tr("Commit…"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .disabled(clean || !idle)
                            .on_click(move |_, window, cx| {
                                d_commit.update(cx, |this, cx| this.toggle_commit(window, cx));
                            }),
                    )
                    // A pull request needs a remote to push to.
                    .when(origin, |acts| {
                        acts.child(
                            Button::new("create-pr-ft", crate::tr("Create PR"))
                                .variant(ButtonVariant::Primary)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::PullRequest)
                                .disabled(!idle)
                                .on_click(move |_, _, cx| {
                                    d_pr.update(cx, |this, cx| this.ask_pr(key, cx));
                                }),
                        )
                    })
            });
            cards.push(ft_card(
                faces,
                crate::tr("On its own branch, no pull request yet"),
                line,
                acts,
                if origin {
                    crate::tr(
                        "Create PR has the writer write the title and description, then commits, pushes and opens it with gh pr create.",
                    )
                } else {
                    crate::tr("It has no remote: a commit stays here, and a pull request waits for one.")
                },
            ));
        }

        if behind > 0 {
            let base = s.git.compare_to.as_deref().unwrap_or("main");
            let line = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    Icon::carbon(CarbonIcon::ArrowDown)
                        .size_length(px(16.))
                        .color(theme::role(ColorRole::IconSecondary)),
                )
                .child(
                    ui::text(
                        faces,
                        crate::tr_with(
                            "%{n} behind origin/%{base}",
                            &[("n", &behind), ("base", &base)],
                        ),
                    )
                    .type_style(TypeStyle::Body01)
                    .text_color(theme::role(ColorRole::TextPrimary)),
                );
            let d_pull = desk.clone();
            let acts = div().flex().gap(px(8.)).child(
                Button::new("pull", crate::tr("Pull"))
                    .variant(ButtonVariant::Tertiary)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, _, cx| {
                        d_pull.update(cx, |this, cx| {
                            this.git_action(crate::repo::GitAction::Pull, cx);
                        });
                    }),
            );
            cards.push(ft_card(
                faces,
                crate::tr("Behind its upstream"),
                line,
                Some(acts),
                crate::tr("Fast-forward only: nothing of yours is rewritten."),
            ));
        }

        if self.review.committing && has_repo {
            cards.push(Self::commit_form(s, cx));
        }
        if let Some(step) = &s.git.step {
            cards.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ui::live_dot())
                    .child(
                        fine(faces, format!("{step}…"))
                            .text_color(theme::role(ColorRole::LinkPrimary)),
                    ),
            );
        }

        if cards.is_empty() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(12.))
                .px(px(8.))
                .pt(px(8.))
                .pb(px(16.))
                .border_t_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .children(cards),
        )
    }

    /// An edit in the thread, `key` naming its card: gpui-kit's view of it,
    /// as tall as its lines up to `LINES_SHOWN`, the rest scrolled to.
    pub(crate) fn edit_view(
        &self,
        key: &str,
        file: &FileDiff,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let state = self
            .edits
            .borrow_mut()
            .entry(key.to_owned())
            .or_insert_with(|| cx.new(|cx| DiffState::new(parsed(&[file]), cx)))
            .clone();
        let rows = file
            .patch
            .lines()
            .filter(|l| !l.starts_with("---") && !l.starts_with("+++"))
            .count();
        div().h(px(ROW * rows.min(LINES_SHOWN) as f32 + 8.)).child(
            Diff::new(&state)
                .size_full()
                .header_visible(false)
                .soft_wrap(self.settings.diff_wrap)
                .change_indicator(DiffChangeIndicator::Bars),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_files_are_known_by_their_folder_or_name() {
        for named in [
            "tests/hub.rs",
            "src/__tests__/a.tsx",
            "web/a.test.ts",
            "web/a.spec.js",
            "py/test_store.py",
            "go/store_test.go",
            "App/StoreTests.swift",
        ] {
            assert!(is_test(named), "{named}");
        }
        for named in ["src/hub.rs", "src/testing.md", "contest/a.rs", "README.md"] {
            assert!(!is_test(named), "{named}");
        }
    }

    #[test]
    fn hunks_and_word_segments_parse_from_unified_patch() {
        let patch = "--- a/a.rs\n+++ b/a.rs\n@@ -10,2 +10,2 @@\n keep Foo\n-old foo\n+new foo\n";
        let hunks = parse_hunks(patch, true);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].lines.len(), 3);
        assert_eq!(hunks[0].lines[0].old, Some(10));
        assert_eq!(hunks[0].lines[1].kind, LineKind::Removed);
        assert_eq!(
            hunks[0].lines[1].code,
            vec![Segment::Word("old".into()), Segment::Text(" foo".into()),]
        );
        assert_eq!(
            hunks[0].lines[2].code,
            vec![Segment::Word("new".into()), Segment::Text(" foo".into()),]
        );
    }

    #[test]
    fn an_edit_reads_as_gpui_kit_reads_a_file_it_numbered_from_where_it_starts() {
        let d = agent_client_protocol::v1::schema::Diff::new("src/a.rs", "fn a() {\n    2\n}\n")
            .old_text(Some("fn a() {\n    1\n}\n".to_owned()));
        let file = git::edit_diff(&d, Some(10));
        let read = parsed(&[&file]);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].path().as_ref(), "src/a.rs");
        assert_eq!((read[0].additions(), read[0].deletions()), (1, 1));
        let hunks = parse_hunks(&file.patch, false);
        assert_eq!(hunks.len(), 1);
        assert!(hunks[0].lines.iter().any(|l| {
            l.kind == LineKind::Added
                && l.new == Some(11)
                && l.code == vec![Segment::Text("    2".into())]
        }));
    }

    #[test]
    fn tree_file_statuses_match_diff_patches() {
        let mk = |path: &str, patch: &str| FileDiff {
            path: path.into(),
            added: 1,
            gone: 0,
            patch: patch.into(),
        };
        assert_eq!(
            file_status_of(&mk("src/a.rs", "--- /dev/null\n+++ b/src/a.rs\n")),
            FileStatus::Added
        );
        assert_eq!(
            file_status_of(&mk("src/b.rs", "--- a/src/b.rs\n+++ /dev/null\n")),
            FileStatus::Deleted
        );
        assert_eq!(
            file_status_of(&mk(
                "src/c.rs",
                "diff --git a/old.rs b/src/c.rs\nrename from old.rs\n"
            )),
            FileStatus::Renamed
        );
        assert_eq!(
            file_status_of(&mk("README.md", "--- a/README.md\n+++ b/README.md\n")),
            FileStatus::Modified
        );
    }
}
