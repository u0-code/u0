//! The Diff tab, as Carbon's right panel has it (`RightColumnStates` Columns 1 & 4):
//! the changes the scope picks, every file in one list as Carbon's `DiffFileHeader`
//! and `DiffView` (or side-by-side split view) draw their patch (folded or open,
//! unified or side by side, wrapped or not), a tree of the files beside it,
//! words found and lit across all of them, lines commented on for the agent,
//! and the contextual git footer cards under it.

use std::borrow::Cow;
use std::path::Path;

use gpui::component::scroll::ScrollableElement as _;
use gpui::{
    AnyElement, Context, Div, Hsla, SharedString, StrikethroughStyle, StyledText, TextRun, div,
    prelude::*, px,
};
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
    tokens::{ColorRole, FontFamilyKey, TypeStyle},
    typography::{self, TypeStyled as _},
};

use super::{empty, fine};
use crate::{
    desk::Desk,
    fonts::Faces,
    git::{self, FileDiff, Scope},
    session::{Item, Session, State},
    settings::Settings,
    theme, ui, when,
};

/// How tall a line of an edit stands in the thread, and how many show
/// before the rest scrolls.
const ROW: f32 = 20.;
const LINES_SHOWN: usize = 24;

/// The files `scope` changed in `s`: as git read them, or, for one call
/// and where git reads nothing (no repository), as the agent's edits were.
pub fn files_of<'a>(s: &'a Session, scope: &Scope) -> Option<Cow<'a, [FileDiff]>> {
    let sub_prefix = s.subrepo_prefix();
    let filter_sub = |files: Vec<FileDiff>| -> Vec<FileDiff> {
        match &sub_prefix {
            Some(pre) => files
                .into_iter()
                .filter(|f| f.path.starts_with(pre))
                .collect(),
            None => files,
        }
    };
    let from_git = match scope {
        Scope::All => s.total(),
        Scope::Turn(n) => s.turns.get(*n).and_then(|t| t.diff.as_ref()),
        Scope::Call(item) => return Some(Cow::Owned(filter_sub(edits(s, Some(*item))))),
        scope => s
            .git
            .scoped
            .as_ref()
            .filter(|(at, _)| at == scope)
            .map(|(_, files)| files),
    };
    match from_git {
        Some(files) => match &sub_prefix {
            Some(pre) => Some(Cow::Owned(
                files
                    .iter()
                    .filter(|f| f.path.starts_with(pre))
                    .cloned()
                    .collect(),
            )),
            None => Some(Cow::Borrowed(files)),
        },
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
pub(crate) fn is_test(path: &str) -> bool {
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
fn parse_hunks(patch: &str, highlight_words: bool) -> Vec<DiffHunk> {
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

/// Parse a unified diff `patch` and trim unchanged context runs around changes
/// to at most `context_lines` (`Settings::diff_context`).
pub(crate) fn parse_hunks_context(
    patch: &str,
    highlight_words: bool,
    context_lines: u32,
) -> Vec<DiffHunk> {
    trim_hunks_context(parse_hunks(patch, highlight_words), context_lines as usize)
}

fn trim_hunks_context(hunks: Vec<DiffHunk>, ctx: usize) -> Vec<DiffHunk> {
    let mut out = Vec::new();
    for hunk in hunks {
        let len = hunk.lines.len();
        if len == 0 {
            out.push(hunk);
            continue;
        }
        let changed: Vec<usize> = hunk
            .lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| (l.kind != LineKind::Context).then_some(i))
            .collect();
        if changed.is_empty() {
            let kept: Vec<DiffLine> = hunk.lines.into_iter().take(ctx).collect();
            if !kept.is_empty() {
                out.push(DiffHunk::new(hunk.header, kept));
            }
            continue;
        }
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for idx in changed {
            let s = idx.saturating_sub(ctx);
            let e = (idx + ctx).min(len - 1);
            if let Some(last) = ranges.last_mut()
                && s <= last.1 + 1
            {
                last.1 = last.1.max(e);
            } else {
                ranges.push((s, e));
            }
        }
        if ranges.len() == 1 && ranges[0] == (0, len - 1) {
            out.push(hunk);
            continue;
        }
        let suffix = hunk
            .header
            .strip_prefix("@@ ")
            .and_then(|s| s.split_once(" @@"))
            .map_or("", |(_, rest)| rest);
        for (s, e) in ranges {
            let slice = hunk.lines[s..=e].to_vec();
            let old_start = slice.iter().find_map(|l| l.old).unwrap_or(1);
            let new_start = slice.iter().find_map(|l| l.new).unwrap_or(1);
            let old_n = slice.iter().filter(|l| l.old.is_some()).count();
            let new_n = slice.iter().filter(|l| l.new.is_some()).count();
            let header = format!("@@ -{old_start},{old_n} +{new_start},{new_n} @@{suffix}");
            out.push(DiffHunk::new(header, slice));
        }
    }
    out
}

/// Pair removed/added runs in a hunk into side-by-side rows `(left_ix, right_ix)`.
fn pair_split_rows(lines: &[DiffLine]) -> Vec<(Option<usize>, Option<usize>)> {
    let mut rows = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        match lines[i].kind {
            LineKind::Context => {
                rows.push((Some(i), Some(i)));
                i += 1;
            }
            LineKind::Removed => {
                let del_start = i;
                while i < lines.len() && lines[i].kind == LineKind::Removed {
                    i += 1;
                }
                let del_end = i;
                let add_start = i;
                while i < lines.len() && lines[i].kind == LineKind::Added {
                    i += 1;
                }
                let add_end = i;
                let max_len = (del_end - del_start).max(add_end - add_start);
                for k in 0..max_len {
                    let l = (del_start + k < del_end).then_some(del_start + k);
                    let r = (add_start + k < add_end).then_some(add_start + k);
                    rows.push((l, r));
                }
            }
            LineKind::Added => {
                rows.push((None, Some(i)));
                i += 1;
            }
        }
    }
    rows
}

/// Palette `(row_bg, marker_ink, word_bg)` for `kind` honoring `diff_theme_colors` and `blue_orange`.
fn diff_palette(settings: &Settings, kind: LineKind) -> (Option<Hsla>, Option<Hsla>, Hsla) {
    match kind {
        LineKind::Context => (None, None, gpui::transparent_black()),
        LineKind::Added if settings.diff_theme_colors => (
            Some(theme::role(ColorRole::Highlight)),
            Some(theme::role(ColorRole::Interactive)),
            theme::role(ColorRole::Interactive).opacity(0.24),
        ),
        LineKind::Removed if settings.diff_theme_colors => (
            Some(theme::role(ColorRole::LayerAccent01)),
            Some(theme::role(ColorRole::TextSecondary)),
            theme::role(ColorRole::BorderStrong01).opacity(0.28),
        ),
        LineKind::Added if settings.blue_orange => (
            Some(theme::role(ColorRole::SupportInfo).opacity(0.14)),
            Some(theme::role(ColorRole::SupportInfo)),
            theme::role(ColorRole::SupportInfo).opacity(0.28),
        ),
        LineKind::Removed if settings.blue_orange => (
            Some(theme::role(ColorRole::StatusOrange).opacity(0.14)),
            Some(theme::role(ColorRole::StatusOrange)),
            theme::role(ColorRole::StatusOrange).opacity(0.28),
        ),
        LineKind::Added => (
            Some(theme::role(ColorRole::DiffAddedBackground)),
            Some(theme::role(ColorRole::SupportSuccess)),
            theme::role(ColorRole::DiffAddedWordBackground),
        ),
        LineKind::Removed => (
            Some(theme::role(ColorRole::DiffRemovedBackground)),
            Some(theme::role(ColorRole::TextError)),
            theme::role(ColorRole::DiffRemovedWordBackground),
        ),
    }
}

fn styled_diff_code(line: &DiffLine, settings: &Settings) -> StyledText {
    let font = typography::font(FontFamilyKey::Mono, 400);
    let base = theme::role(ColorRole::TextPrimary);
    let (_, _, word_bg) = diff_palette(settings, line.kind);
    let mut text = String::new();
    let mut runs = Vec::new();
    for seg in &line.code {
        let (s, word) = match seg {
            Segment::Text(s) => (s, false),
            Segment::Word(s) => (s, true),
        };
        if s.is_empty() {
            continue;
        }
        text.push_str(s);
        let strike = (word && line.kind == LineKind::Removed).then(|| StrikethroughStyle {
            thickness: px(1.),
            color: Some(base.opacity(0.4)),
        });
        runs.push(TextRun {
            len: s.len(),
            font: font.clone(),
            color: base,
            background_color: word.then_some(word_bg),
            underline: None,
            strikethrough: strike,
        });
    }
    if text.is_empty() {
        text.push(' ');
        runs.push(TextRun {
            len: 1,
            font,
            color: base,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    StyledText::new(text).with_runs(runs)
}

/// Shared unified and side-by-side hunk renderer honoring `diff_theme_colors`,
/// `blue_orange`, and `diff_wrap` across both the session Diff pane and PR `Code` tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiffCommentMode {
    Off,
    AllLines,
    AddedOnly,
}

#[allow(
    clippy::too_many_arguments,
    reason = "shared unified/split diff hunk renderer parameterized by layout, palette/wrap settings, comment trigger, and per-line annotations"
)]
pub(crate) fn render_diff_hunks(
    id_prefix: &str,
    fix: usize,
    hunks: &[DiffHunk],
    settings: &Settings,
    split: bool,
    wide_pad: bool,
    comment_mode: DiffCommentMode,
    on_comment: impl Fn(u64, &mut gpui::Window, &mut gpui::App) + Clone + 'static,
    mut annotations_for: impl FnMut(usize, usize, u64) -> Vec<AnyElement>,
) -> Div {
    let wrap_code = settings.diff_wrap;
    let mono_font = typography::font(FontFamilyKey::Mono, 400).family;
    let mut seen_annos = std::collections::HashSet::<u64>::new();
    let mut out = div()
        .flex()
        .flex_col()
        .font_family(mono_font)
        .text_size(px(12.))
        .line_height(px(ROW))
        .bg(theme::role(ColorRole::Background))
        .text_color(theme::role(ColorRole::TextPrimary));

    for (hi, hunk) in hunks.iter().enumerate() {
        out = out.child(
            div()
                .px(px(16.))
                .py(px(4.))
                .bg(theme::role(ColorRole::LayerAccent01))
                .text_color(theme::role(ColorRole::TextSecondary))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(hunk.header.clone()),
        );
        if !split {
            let mut line_annos: Vec<Vec<AnyElement>> =
                (0..hunk.lines.len()).map(|_| Vec::new()).collect();
            for pass_new_only in [true, false] {
                for (li, line) in hunk.lines.iter().enumerate() {
                    if pass_new_only && line.new.is_none() {
                        continue;
                    }
                    let line_no = u64::from(line.new.or(line.old).unwrap_or(0));
                    if line_no == 0 || seen_annos.contains(&line_no) {
                        continue;
                    }
                    let annos = annotations_for(hi, li, line_no);
                    if !annos.is_empty() {
                        seen_annos.insert(line_no);
                        line_annos[li] = annos;
                    }
                }
            }
            for (li, (line, annos)) in hunk.lines.iter().zip(line_annos).enumerate() {
                let line_no = u64::from(line.new.or(line.old).unwrap_or(0));
                let comment_ln = match comment_mode {
                    DiffCommentMode::Off => 0,
                    DiffCommentMode::AllLines => line_no,
                    DiffCommentMode::AddedOnly => u64::from(line.new.unwrap_or(0)),
                };
                let (bg, ink, _) = diff_palette(settings, line.kind);
                let num_ink = ink.unwrap_or_else(|| theme::role(ColorRole::TextHelper));
                let mark_ink = ink.unwrap_or_else(|| theme::role(ColorRole::TextSecondary));
                let marker = match line.kind {
                    LineKind::Context => " ",
                    LineKind::Added => "+",
                    LineKind::Removed => "-",
                };
                let group = SharedString::from(format!("{id_prefix}-ln-{fix}-{hi}-{li}"));
                let add_id = SharedString::from(format!("{id_prefix}-add-{fix}-{hi}-{li}"));
                let on_c = on_comment.clone();
                out = out.child(
                    div()
                        .id(group.clone())
                        .group(group.clone())
                        .relative()
                        .flex()
                        .when_some(bg, gpui::Styled::bg)
                        .hover(|st| st.bg(theme::role(ColorRole::BackgroundHover)))
                        .child(
                            div()
                                .flex_none()
                                .w(px(48.))
                                .pr(px(8.))
                                .text_right()
                                .text_color(num_ink)
                                .child(line.old.map(|n| n.to_string()).unwrap_or_default()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .w(px(48.))
                                .pr(px(8.))
                                .text_right()
                                .text_color(num_ink)
                                .child(line.new.map(|n| n.to_string()).unwrap_or_default()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .w(px(20.))
                                .text_center()
                                .text_color(mark_ink)
                                .child(marker),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .when(!wrap_code, gpui::Styled::whitespace_nowrap)
                                .child(styled_diff_code(line, settings)),
                        )
                        .when(comment_ln > 0, |d| {
                            d.child(
                                div()
                                    .id(add_id)
                                    .absolute()
                                    .left(px(84.))
                                    .top(px(1.))
                                    .size(px(18.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .bg(theme::role(ColorRole::ButtonPrimary))
                                    .invisible()
                                    .group_hover(group, gpui::Styled::visible)
                                    .on_click(move |_, window, cx| on_c(comment_ln, window, cx))
                                    .child(
                                        Icon::carbon(CarbonIcon::Add)
                                            .size_length(px(12.))
                                            .color(theme::role(ColorRole::TextOnColor)),
                                    ),
                            )
                        }),
                );
                if !annos.is_empty() {
                    out = out.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .pt(px(8.))
                            .pb(px(8.))
                            .pr(px(16.))
                            .pl(px(if wide_pad { 116. } else { 16. }))
                            .bg(theme::role(ColorRole::Layer01))
                            .border_t_1()
                            .border_b_1()
                            .border_color(theme::role(ColorRole::BorderSubtle01))
                            .children(annos),
                    );
                }
            }
            continue;
        }

        for (ri, (left_ix, right_ix)) in pair_split_rows(&hunk.lines).into_iter().enumerate() {
            let left_line = left_ix.map(|i| &hunk.lines[i]);
            let right_line = right_ix.map(|i| &hunk.lines[i]);
            let render_half = |side_tag: &'static str,
                               half_line: Option<&DiffLine>,
                               show_num: Option<u32>,
                               is_left: bool|
             -> gpui::Stateful<Div> {
                let group = SharedString::from(format!("{id_prefix}-{side_tag}-{fix}-{hi}-{ri}"));
                let add_id =
                    SharedString::from(format!("{id_prefix}-add-{side_tag}-{fix}-{hi}-{ri}"));
                let mut cell = div()
                    .id(group.clone())
                    .group(group.clone())
                    .relative()
                    .flex()
                    .flex_1()
                    .w_1_2()
                    .min_w(px(0.))
                    .when(is_left, |d| {
                        d.border_r_1()
                            .border_color(theme::role(ColorRole::BorderSubtle01))
                    });
                let Some(dl) = half_line else {
                    return cell
                        .bg(theme::role(ColorRole::Layer01))
                        .child(div().h(px(ROW)));
                };
                let cell_kind = if (is_left && dl.kind == LineKind::Added)
                    || (!is_left && dl.kind == LineKind::Removed)
                {
                    LineKind::Context
                } else {
                    dl.kind
                };
                let (bg, ink, _) = diff_palette(settings, cell_kind);
                let num_ink = ink.unwrap_or_else(|| theme::role(ColorRole::TextHelper));
                let mark_ink = ink.unwrap_or_else(|| theme::role(ColorRole::TextSecondary));
                let marker = match cell_kind {
                    LineKind::Context => " ",
                    LineKind::Added => "+",
                    LineKind::Removed => "-",
                };
                let target_ln = u64::from(show_num.unwrap_or(0));
                let on_c = on_comment.clone();
                cell = cell
                    .when_some(bg, gpui::Styled::bg)
                    .hover(|st| st.bg(theme::role(ColorRole::BackgroundHover)))
                    .child(
                        div()
                            .flex_none()
                            .w(px(44.))
                            .pr(px(8.))
                            .text_right()
                            .text_color(num_ink)
                            .child(show_num.map(|n| n.to_string()).unwrap_or_default()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(18.))
                            .text_center()
                            .text_color(mark_ink)
                            .child(marker),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .when(!wrap_code, gpui::Styled::whitespace_nowrap)
                            .child(styled_diff_code(dl, settings)),
                    );
                let cell_can_comment = match comment_mode {
                    DiffCommentMode::Off => false,
                    DiffCommentMode::AllLines => true,
                    DiffCommentMode::AddedOnly => !is_left,
                };
                if cell_can_comment && target_ln > 0 {
                    cell = cell.child(
                        div()
                            .id(add_id)
                            .absolute()
                            .left(px(42.))
                            .top(px(1.))
                            .size(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(theme::role(ColorRole::ButtonPrimary))
                            .invisible()
                            .group_hover(group, gpui::Styled::visible)
                            .on_click(move |_, window, cx| on_c(target_ln, window, cx))
                            .child(
                                Icon::carbon(CarbonIcon::Add)
                                    .size_length(px(12.))
                                    .color(theme::role(ColorRole::TextOnColor)),
                            ),
                    );
                }
                cell
            };

            let left_cell = render_half("l", left_line, left_line.and_then(|l| l.old), true);
            let right_cell = render_half("r", right_line, right_line.and_then(|l| l.new), false);
            out = out.child(div().flex().w_full().child(left_cell).child(right_cell));

            let mut row_annos = Vec::new();
            for cand in [
                right_line.and_then(|l| l.new),
                left_line.and_then(|l| l.old),
            ]
            .into_iter()
            .flatten()
            .map(u64::from)
            {
                if cand > 0 && !seen_annos.contains(&cand) {
                    let annos = annotations_for(hi, ri, cand);
                    if !annos.is_empty() {
                        seen_annos.insert(cand);
                        row_annos.extend(annos);
                    }
                }
            }
            if !row_annos.is_empty() {
                out = out.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .pt(px(8.))
                        .pb(px(8.))
                        .pl(px(if wide_pad { 62. } else { 16. }))
                        .pr(px(if wide_pad { 24. } else { 16. }))
                        .bg(theme::role(ColorRole::Layer01))
                        .border_t_1()
                        .border_b_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .children(row_annos),
                );
            }
        }
    }
    out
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
pub(crate) const LARGE: usize = 400;

impl Desk {
    /// Whether the active diff surface uses side-by-side split layout, honoring
    /// `Settings::diff_auto_layout` (auto from pane width) and `Settings::side_by_side`.
    pub(super) fn use_split_diff(&self) -> bool {
        if self.settings.diff_auto_layout {
            self.panes.whole || self.right_width() >= 860.
        } else {
            self.settings.side_by_side
        }
    }

    /// Whether the pull request `Code` tab uses side-by-side split layout.
    pub(crate) fn pr_use_split(&self) -> bool {
        if self.settings.diff_auto_layout {
            let win_w = self.settings.frame.map_or(1280., |[_, _, w, _]| w as f32);
            let left_w = if self.left_shown {
                (self.settings.left as f32).max(crate::style::SIDEBAR_MIN_WIDTH)
            } else {
                0.
            };
            (win_w - left_w - 80.) >= 860.
        } else {
            self.settings.side_by_side
        }
    }

    /// Keep per-scope file fold overrides and pending `reveal` requests in sync.
    pub(crate) fn sync_diff(&mut self, _cx: &mut Context<Self>) {
        let Some(key) = self.current else {
            return;
        };
        if self.review.folded_scope.as_ref() != Some(&(key, self.review.scope.clone())) {
            self.review.folded_files.clear();
            self.review.folded_scope = Some((key, self.review.scope.clone()));
        }
        if let Some(path) = self.review.reveal.take() {
            self.review.folded_files.insert(path.clone(), false);
            self.review.selected_file = Some(path);
        }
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
                    .disabled(self.session_shut(s))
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
        DiffFileTree::new(id)
            .files(tree_files)
            .selected(selected_file)
            .viewed_label(crate::tr("Viewed"))
            .on_select(move |path, _, cx| {
                let path_str = path.to_string();
                desk.update(cx, |this, cx| {
                    this.review.selected_file = Some(path_str.clone());
                    this.review.folded_files.insert(path_str, false);
                    cx.notify();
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
            reply: crate::tr("Reply…"),
            reply_label: crate::tr("Reply"),
            resolve: crate::tr("Resolve conversation"),
            unresolve: crate::tr("Unresolve"),
            add_to_chat: crate::tr("Add to thread"),
            pending: crate::tr("Pending"),
            not_sent: crate::tr("Not sent yet"),
            edit: crate::tr("Edit"),
            delete: crate::tr("Delete"),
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

    /// Build a `DiffFileHeader` for `f` with collapse toggle and `Viewed` checkbox wired.
    fn build_file_header(
        &self,
        id_prefix: &'static str,
        fix: usize,
        s: &Session,
        f: &FileDiff,
        folded: bool,
        comment_count: usize,
        cx: &Context<Self>,
    ) -> DiffFileHeader {
        let path = f.path.clone();
        let key = s.key;
        let desk = cx.entity();
        let (d_toggle, d_viewed) = (desk.clone(), desk);
        let t_path = path.clone();
        let v_path = path.clone();
        let mut header = DiffFileHeader::new(
            SharedString::from(format!("{id_prefix}-{fix}-{path}")),
            path.clone(),
        )
        .bar(self.panes.whole)
        .status(file_status_of(f))
        .stat(f.added, f.gone)
        .collapsed(folded)
        .comments(comment_count)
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
        header
    }

    /// The diff view: Carbon `DiffFileHeader` + `DiffView` (unified) or Carbon
    /// side-by-side split view, honoring `diff_auto_layout`, `diff_context`,
    /// `diff_theme_colors`, `blue_orange`, and `diff_wrap`.
    pub(super) fn diff_view(&self, s: &Session, cx: &mut Context<Self>) -> AnyElement {
        if self.use_split_diff() {
            return self.split_diff_view(s, cx).into_any_element();
        }
        let guest = self.is_read_only_host(s.host);
        let custom_look = guest
            || self.settings.diff_theme_colors
            || self.settings.blue_orange
            || self.settings.diff_wrap;
        let files = files_of(s, &self.review.scope).unwrap_or_default();
        let shown: Vec<&FileDiff> = files
            .iter()
            .filter(|f| !(self.settings.hide_test_files && is_test(&f.path)))
            .collect();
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
            let header = self.build_file_header("dfh", fix, s, f, folded, file_comments.len(), cx);
            list = list.child(header);
            if folded {
                continue;
            }
            let hunks = parse_hunks_context(
                &f.patch,
                self.settings.highlight_words,
                self.settings.diff_context,
            );
            if custom_look {
                list = list.child(self.themed_unified_file(
                    fix,
                    &path_buf,
                    &hunks,
                    &file_comments,
                    guest,
                    cx,
                ));
                continue;
            }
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
            let mut seen_annos = std::collections::HashSet::<usize>::new();
            for (hi, hunk) in hunks.iter().enumerate() {
                // Anchor comments on `+`/context rows (`l.new`) first so a `-N` + `+N`
                // modification pair mounts its annotation once under `+N`.
                for pass_new_only in [true, false] {
                    for (li, l) in hunk.lines.iter().enumerate() {
                        if pass_new_only && l.new.is_none() {
                            continue;
                        }
                        let line_no = l.new.or(l.old).unwrap_or(0) as usize;
                        if line_no == 0 || seen_annos.contains(&line_no) {
                            continue;
                        }
                        let is_commenting =
                            self.review.commenting.as_ref() == Some(&(path_buf.clone(), line_no));
                        let saved = file_comments.iter().find(|(ln, _, _)| *ln == line_no);
                        if !is_commenting && saved.is_none() {
                            continue;
                        }
                        seen_annos.insert(line_no);
                        let mut box_el = div().flex().flex_col().gap(px(8.));
                        if let Some((_, said, at)) = saved {
                            box_el =
                                box_el.child(self.comment_card(&path_buf, line_no, said, *at, cx));
                        }
                        if is_commenting {
                            box_el = box_el.child(self.draft_comment_box(
                                SharedString::from(format!("draft-{fix}-{hi}-{li}")),
                                cx,
                            ));
                        }
                        view = view.annotation(hi, li, box_el);
                    }
                }
            }
            let d_comment = desk.clone();
            let c_path = path_buf;
            view = view.hunks(hunks);
            if !guest {
                view = view.on_comment(move |hi, li, window, cx| {
                    if let Some(&line_no) = line_numbers.get(hi).and_then(|v| v.get(li)) {
                        let p = c_path.clone();
                        d_comment.update(cx, |d, cx| d.begin_comment(p, line_no, window, cx));
                    }
                });
            }
            list = list.child(view);
        }

        list.into_any_element()
    }

    /// Unified file renderer when `diff_theme_colors`, `blue_orange`, `diff_wrap`, or `guest` is active.
    #[allow(
        clippy::too_many_arguments,
        reason = "renders file index, path, parsed hunks, existing comments, read-only guest flag, and GPUI context"
    )]
    fn themed_unified_file(
        &self,
        fix: usize,
        path_buf: &Path,
        hunks: &[DiffHunk],
        file_comments: &[(usize, &str, std::time::SystemTime)],
        guest: bool,
        cx: &Context<Self>,
    ) -> Div {
        let desk = cx.entity();
        let c_path = path_buf.to_path_buf();
        render_diff_hunks(
            "uni",
            fix,
            hunks,
            &self.settings,
            false,
            true,
            if guest {
                DiffCommentMode::Off
            } else {
                DiffCommentMode::AllLines
            },
            move |ln, window, cx| {
                let p = c_path.clone();
                desk.update(cx, |d, cx| {
                    d.begin_comment(p, usize::try_from(ln).unwrap_or(0), window, cx);
                });
            },
            |hi, li, ln| {
                let line_no = usize::try_from(ln).unwrap_or(0);
                let mut annos = Vec::new();
                if let Some((_, said, at)) = file_comments.iter().find(|(n, _, _)| *n == line_no) {
                    annos.push(
                        self.comment_card(path_buf, line_no, said, *at, cx)
                            .into_any_element(),
                    );
                }
                if self.review.commenting.as_ref() == Some(&(path_buf.to_path_buf(), line_no)) {
                    annos.push(
                        self.draft_comment_box(
                            SharedString::from(format!("uni-draft-{fix}-{hi}-{li}")),
                            cx,
                        )
                        .into_any_element(),
                    );
                }
                annos
            },
        )
    }

    /// Carbon side-by-side split diff view (`DiffFileHeader` + 2-column paired hunks +
    /// path-scoped `ReviewThreadCard` / `CarbonInput` annotations).
    fn split_diff_view(&self, s: &Session, cx: &mut Context<Self>) -> impl IntoElement {
        let desk = cx.entity();
        let guest = self.is_read_only_host(s.host);
        let whole = self.panes.whole;
        let files = files_of(s, &self.review.scope).unwrap_or_default();
        let shown: Vec<&FileDiff> = files
            .iter()
            .filter(|f| !(self.settings.hide_test_files && is_test(&f.path)))
            .collect();

        let mut list = div()
            .id("diff-split-scroll")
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

            let header = self.build_file_header("sdfh", fix, s, f, folded, file_comments.len(), cx);
            list = list.child(header);
            if folded {
                continue;
            }

            let hunks = parse_hunks_context(
                &f.patch,
                self.settings.highlight_words,
                self.settings.diff_context,
            );
            let d_comment = desk.clone();
            let c_path = path_buf.clone();
            let file_box = render_diff_hunks(
                "spl",
                fix,
                &hunks,
                &self.settings,
                true,
                whole,
                if guest {
                    DiffCommentMode::Off
                } else {
                    DiffCommentMode::AllLines
                },
                move |ln, window, cx| {
                    let p = c_path.clone();
                    d_comment.update(cx, |d, cx| {
                        d.begin_comment(p, usize::try_from(ln).unwrap_or(0), window, cx);
                    });
                },
                |hi, ri, ln| {
                    let line_no = usize::try_from(ln).unwrap_or(0);
                    let mut annos = Vec::new();
                    if let Some((_, said, at)) =
                        file_comments.iter().find(|(n, _, _)| *n == line_no)
                    {
                        annos.push(
                            self.comment_card(&path_buf, line_no, said, *at, cx)
                                .into_any_element(),
                        );
                    }
                    if self.review.commenting.as_ref() == Some(&(path_buf.clone(), line_no)) {
                        annos.push(
                            self.draft_comment_box(
                                SharedString::from(format!("split-draft-{fix}-{hi}-{ri}")),
                                cx,
                            )
                            .into_any_element(),
                        );
                    }
                    annos
                },
            );
            list = list.child(file_box);
        }

        list
    }

    /// Under the diff (`RightColumnStates` Column 4): contextual `.ft` cards
    /// offering what git can do for the repository's current state.
    fn diff_foot(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Option<Div> {
        let guest = self.is_read_only_host(s.host);
        let (ahead, behind, origin) = s.git.upstream;
        let gh = s.host != crate::hub::Host::HERE || self.on_path.contains(&"gh");
        let idle = !matches!(s.state, State::Working | State::Opening);
        let file_count = s.repo_total().map_or(0, |f| f.len());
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
        } else if !guest
            && has_repo
            && !origin
            && gh
            && !(self.settings_on(s.host).prefs_at(&place.folder)).is_some_and(|p| p.closed.publish)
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
            let acts = (!guest && !self.review.committing).then(|| {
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
            let acts = (!guest).then(|| {
                div().flex().gap(px(8.)).child(
                    Button::new("pull", crate::tr("Pull"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d_pull.update(cx, |this, cx| {
                                this.git_action(crate::repo::GitAction::Pull, cx);
                            });
                        }),
                )
            });
            cards.push(ft_card(
                faces,
                crate::tr("Behind its upstream"),
                line,
                acts,
                crate::tr("Fast-forward only: nothing of yours is rewritten."),
            ));
        }

        if !guest && self.review.committing && has_repo {
            cards.push(self.commit_form(s, cx));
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

    /// An edit in the thread, `key` naming its card: Carbon `u0ui::DiffView`
    /// (`+/-` gutter marks, `LayerAccent01` hunk headers, word highlights),
    /// as tall as its lines up to `LINES_SHOWN`, the rest scrolled to.
    pub(crate) fn edit_view(
        &self,
        key: &str,
        file: &FileDiff,
        _cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hunks = parse_hunks(&file.patch, self.settings.highlight_words);
        let rows: usize = hunks
            .iter()
            .map(|h| 1 + h.lines.len())
            .sum::<usize>()
            .max(1);
        div()
            .id(SharedString::from(format!("edit-diff-scroll-{key}")))
            .max_h(px(ROW * rows.min(LINES_SHOWN) as f32 + 2.))
            .border_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .overflow_y_scrollbar()
            .child(DiffView::new(SharedString::from(format!("edit-dfv-{key}"))).hunks(hunks))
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
    fn an_edit_reads_numbered_from_where_it_starts_and_trims_context() {
        let d = agent_client_protocol::v1::schema::Diff::new(
            "src/a.rs",
            "fn a() {\n    keep_1();\n    keep_2();\n    2\n    keep_3();\n    keep_4();\n}\n",
        )
        .old_text(Some(
            "fn a() {\n    keep_1();\n    keep_2();\n    1\n    keep_3();\n    keep_4();\n}\n"
                .to_owned(),
        ));
        let file = git::edit_diff(&d, Some(10));
        assert_eq!(file.path, "src/a.rs");
        assert_eq!((file.added, file.gone), (1, 1));
        let hunks = parse_hunks(&file.patch, false);
        assert_eq!(hunks.len(), 1);
        assert!(hunks[0].lines.iter().any(|l| {
            l.kind == LineKind::Added
                && l.new == Some(13)
                && l.code == vec![Segment::Text("    2".into())]
        }));
        let trimmed = parse_hunks_context(&file.patch, false, 1);
        assert_eq!(trimmed.len(), 1);
        assert_eq!(trimmed[0].lines.len(), 4);
        let split_rows = pair_split_rows(&trimmed[0].lines);
        assert_eq!(split_rows.len(), 3);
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
