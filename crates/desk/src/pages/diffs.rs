//! `Settings › Diffs & pull requests` (`SetDiffs.dc.html`): how a change
//! is drawn in the Diff tab and a pull request, with an auto-height
//! `DiffFileHeader` + `DiffView` preview that follows what is picked.

use gpui::{
    AnyElement, Context, Hsla, IntoElement as _, ParentElement as _, Styled as _, StyledText,
    TextRun, div, prelude::FluentBuilder as _, px, rems,
};
use u0ui::{
    t3::review::{DiffFileHeader, DiffHunk, DiffLine, DiffView, FileStatus, LineKind, Segment},
    tokens::ColorRole,
    u0::primitives::Stepper,
};

use super::{
    Tab,
    prefs::managed_banner,
    srow::{SGroup, SRow, carbon_page},
};
use crate::{desk::Desk, fonts::Faces, settings::Settings, theme};

fn sample_hunks(highlight_words: bool, context_lines: u32, hide_whitespace: bool) -> Vec<DiffHunk> {
    let del = if highlight_words {
        DiffLine::removed(4, "").segments([
            Segment::Text("  perMinute: ".into()),
            Segment::Word("60".into()),
            Segment::Text(",".into()),
        ])
    } else {
        DiffLine::removed(4, "  perMinute: 60,")
    };
    let add = if highlight_words {
        DiffLine::added(4, "").segments([
            Segment::Text("  perMinute: ".into()),
            Segment::Word("120".into()),
            Segment::Text(",".into()),
        ])
    } else {
        DiffLine::added(4, "  perMinute: 120,")
    };
    let add_burst = if highlight_words {
        DiffLine::added(5, "").segments([Segment::Word("  burst: 20,".into())])
    } else {
        DiffLine::added(5, "  burst: 20,")
    };
    let mut lines = Vec::new();
    if context_lines >= 3 {
        lines.push(DiffLine::context(1, 1, "import { env } from \"./env\";"));
    }
    if context_lines >= 2 {
        lines.push(DiffLine::context(2, 2, ""));
    }
    if context_lines >= 1 {
        lines.push(DiffLine::context(3, 3, "export const limits = {"));
    }
    lines.push(del);
    lines.push(add);
    lines.push(add_burst);
    if !hide_whitespace {
        lines.push(DiffLine::removed(5, "  window: \"1m\","));
        lines.push(if highlight_words {
            DiffLine::added(6, "").segments([
                Segment::Word("    ".into()),
                Segment::Text("window: \"1m\",".into()),
            ])
        } else {
            DiffLine::added(6, "    window: \"1m\",")
        });
    } else if context_lines >= 1 {
        lines.push(DiffLine::context(5, 6, "  window: \"1m\","));
    }
    if context_lines >= 2 {
        lines.push(DiffLine::context(6, 7, "};"));
    }
    if context_lines >= 3 {
        lines.push(DiffLine::context(7, 8, "export default limits;"));
    }
    vec![DiffHunk::new("@@ -1,7 +1,8 @@", lines)]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiffColors {
    GreenRed,
    BlueOrange,
    Theme,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiffLayout {
    Unified,
    Split,
    Auto,
}

fn line_palette(colors: DiffColors, kind: LineKind) -> (Option<Hsla>, Option<Hsla>, Hsla) {
    match (colors, kind) {
        (_, LineKind::Context) => (None, None, Hsla::transparent_black()),
        (DiffColors::GreenRed, LineKind::Added) => (
            Some(theme::role(ColorRole::DiffAddedBackground)),
            Some(theme::role(ColorRole::SupportSuccess)),
            theme::role(ColorRole::DiffAddedWordBackground),
        ),
        (DiffColors::GreenRed, LineKind::Removed) => (
            Some(theme::role(ColorRole::DiffRemovedBackground)),
            Some(theme::role(ColorRole::TextError)),
            theme::role(ColorRole::DiffRemovedWordBackground),
        ),
        (DiffColors::BlueOrange, LineKind::Added) => {
            let c = theme::role(ColorRole::SupportInfo);
            (Some(c.opacity(0.14)), Some(c), c.opacity(0.28))
        }
        (DiffColors::BlueOrange, LineKind::Removed) => {
            let c = theme::role(ColorRole::StatusOrange);
            (Some(c.opacity(0.14)), Some(c), c.opacity(0.28))
        }
        (DiffColors::Theme, LineKind::Added) => {
            let fg = theme::role(ColorRole::SyntaxKeyword);
            (
                Some(theme::role(ColorRole::TagBackgroundCyan).opacity(0.45)),
                Some(fg),
                theme::role(ColorRole::TagBackgroundCyan),
            )
        }
        (DiffColors::Theme, LineKind::Removed) => {
            let fg = theme::role(ColorRole::SyntaxRegexp);
            (
                Some(theme::role(ColorRole::TagBackgroundPurple).opacity(0.45)),
                Some(fg),
                theme::role(ColorRole::TagBackgroundPurple),
            )
        }
    }
}

fn styled_code(line: &DiffLine, word_bg: Hsla, faces: &Faces) -> StyledText {
    let font = gpui::Font {
        family: faces.mono.clone(),
        features: gpui::FontFeatures::default(),
        fallbacks: None,
        weight: gpui::FontWeight::NORMAL,
        style: gpui::FontStyle::Normal,
    };
    let base = theme::text();
    let mut text = String::new();
    let mut runs = Vec::new();
    for seg in &line.code {
        let (s, is_word) = match seg {
            Segment::Text(s) => (s, false),
            Segment::Word(s) => (s, true),
        };
        if s.is_empty() {
            continue;
        }
        text.push_str(s);
        let strike =
            (is_word && line.kind == LineKind::Removed).then(|| gpui::StrikethroughStyle {
                thickness: px(1.),
                color: Some(base.opacity(0.4)),
            });
        runs.push(TextRun {
            len: s.len(),
            font: font.clone(),
            color: base,
            background_color: is_word.then_some(word_bg),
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

fn render_custom_preview(
    hunks: &[DiffHunk],
    colors: DiffColors,
    split: bool,
    wrap: bool,
    faces: &Faces,
) -> AnyElement {
    let mut rows: Vec<AnyElement> = Vec::new();
    for hunk in hunks {
        rows.push(
            div()
                .px(px(16.))
                .py(px(4.))
                .bg(theme::role(ColorRole::LayerAccent01))
                .text_color(theme::text2())
                .whitespace_nowrap()
                .overflow_hidden()
                .child(hunk.header.clone())
                .into_any_element(),
        );
        if split {
            let mut i = 0;
            while i < hunk.lines.len() {
                let line = &hunk.lines[i];
                match line.kind {
                    LineKind::Context => {
                        rows.push(
                            div()
                                .flex()
                                .w_full()
                                .child(split_cell(Some(line), true, colors, wrap, faces))
                                .child(
                                    div()
                                        .w(px(1.))
                                        .bg(theme::role(ColorRole::BorderSubtle01))
                                        .flex_none(),
                                )
                                .child(split_cell(Some(line), false, colors, wrap, faces))
                                .into_any_element(),
                        );
                        i += 1;
                    }
                    LineKind::Removed => {
                        let start_del = i;
                        while i < hunk.lines.len() && hunk.lines[i].kind == LineKind::Removed {
                            i += 1;
                        }
                        let dels = &hunk.lines[start_del..i];
                        let start_add = i;
                        while i < hunk.lines.len() && hunk.lines[i].kind == LineKind::Added {
                            i += 1;
                        }
                        let adds = &hunk.lines[start_add..i];
                        for k in 0..dels.len().max(adds.len()) {
                            rows.push(
                                div()
                                    .flex()
                                    .w_full()
                                    .child(split_cell(dels.get(k), true, colors, wrap, faces))
                                    .child(
                                        div()
                                            .w(px(1.))
                                            .bg(theme::role(ColorRole::BorderSubtle01))
                                            .flex_none(),
                                    )
                                    .child(split_cell(adds.get(k), false, colors, wrap, faces))
                                    .into_any_element(),
                            );
                        }
                    }
                    LineKind::Added => {
                        rows.push(
                            div()
                                .flex()
                                .w_full()
                                .child(split_cell(None, true, colors, wrap, faces))
                                .child(
                                    div()
                                        .w(px(1.))
                                        .bg(theme::role(ColorRole::BorderSubtle01))
                                        .flex_none(),
                                )
                                .child(split_cell(Some(line), false, colors, wrap, faces))
                                .into_any_element(),
                        );
                        i += 1;
                    }
                }
            }
        } else {
            for line in &hunk.lines {
                let (bg, ink, word_bg) = line_palette(colors, line.kind);
                let num_ink = ink.unwrap_or(theme::faint());
                let mark_ink = ink.unwrap_or(theme::text2());
                let marker = match line.kind {
                    LineKind::Context => " ",
                    LineKind::Added => "+",
                    LineKind::Removed => "-",
                };
                let num = |n: Option<u32>| {
                    div()
                        .flex_none()
                        .w(px(48.))
                        .pr(px(8.))
                        .text_right()
                        .text_color(num_ink)
                        .child(n.map(|n| n.to_string()).unwrap_or_default())
                };
                rows.push(
                    div()
                        .flex()
                        .w_full()
                        .when_some(bg, gpui::Styled::bg)
                        .child(num(line.old))
                        .child(num(line.new))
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
                                .pr(px(12.))
                                .when(!wrap, |d| d.overflow_hidden().whitespace_nowrap())
                                .child(styled_code(line, word_bg, faces)),
                        )
                        .into_any_element(),
                );
            }
        }
    }
    div()
        .font_family(faces.mono.clone())
        .text_size(px(12.))
        .line_height(px(20.))
        .flex()
        .flex_col()
        .bg(theme::role(ColorRole::Background))
        .text_color(theme::text())
        .children(rows)
        .into_any_element()
}

fn split_cell(
    line: Option<&DiffLine>,
    left: bool,
    colors: DiffColors,
    wrap: bool,
    faces: &Faces,
) -> gpui::Div {
    let Some(line) = line else {
        return div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(20.))
            .bg(theme::role(ColorRole::Layer01).opacity(0.45));
    };
    let (bg, ink, word_bg) = line_palette(colors, line.kind);
    let num = if left { line.old } else { line.new };
    let marker = match line.kind {
        LineKind::Context => " ",
        LineKind::Added => "+",
        LineKind::Removed => "-",
    };
    div()
        .flex()
        .flex_1()
        .min_w(px(0.))
        .when_some(bg, gpui::Styled::bg)
        .child(
            div()
                .flex_none()
                .w(px(36.))
                .pr(px(6.))
                .text_right()
                .text_color(ink.unwrap_or(theme::faint()))
                .child(num.map(|n| n.to_string()).unwrap_or_default()),
        )
        .child(
            div()
                .flex_none()
                .w(px(16.))
                .text_center()
                .text_color(ink.unwrap_or(theme::text2()))
                .child(marker),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .pr(px(8.))
                .when(!wrap, |d| d.overflow_hidden().whitespace_nowrap())
                .child(styled_code(line, word_bg, faces)),
        )
}

impl Desk {
    /// Carbon `Diffs & pull requests` page.
    pub(super) fn diffs_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let defaults = Settings::default();
        let any_managed = [
            "blue_orange",
            "diff_theme_colors",
            "side_by_side",
            "diff_auto_layout",
            "diff_context",
            "highlight_words",
            "diff_folded",
            "collapse_large_diffs",
            "no_spacing",
            "hide_test_files",
            "open_prs_here",
            "proactive_panels",
        ]
        .into_iter()
        .any(|k| crate::policy::locked(k).is_some());
        let banner = self
            .carbon_settings_banner(Tab::Diffs, cx)
            .or_else(|| any_managed.then(managed_banner));

        let active_colors = if self.settings.diff_theme_colors {
            DiffColors::Theme
        } else if self.settings.blue_orange {
            DiffColors::BlueOrange
        } else {
            DiffColors::GreenRed
        };
        let active_layout = if self.settings.diff_auto_layout {
            DiffLayout::Auto
        } else if self.settings.side_by_side {
            DiffLayout::Split
        } else {
            DiffLayout::Unified
        };

        let hunks = sample_hunks(
            self.settings.highlight_words,
            self.settings.diff_context,
            self.settings.no_spacing,
        );
        let (added_stat, removed_stat) = if self.settings.no_spacing {
            (2, 1)
        } else {
            (3, 2)
        };
        let preview_collapsed = self.settings.diff_folded;
        let preview_header = DiffFileHeader::new("diffs-preview-head", "src/server/limits.ts")
            .status(FileStatus::Modified)
            .stat(added_stat, removed_stat)
            .collapsed(preview_collapsed)
            .bar(true);
        let use_split = active_layout == DiffLayout::Split;
        let preview_body: Option<AnyElement> = (!preview_collapsed).then(|| {
            if !use_split && active_colors == DiffColors::GreenRed && !self.settings.diff_wrap {
                DiffView::new("diffs-preview-body")
                    .hunks(hunks)
                    .into_any_element()
            } else {
                render_custom_preview(
                    &hunks,
                    active_colors,
                    use_split,
                    self.settings.diff_wrap,
                    faces,
                )
            }
        });
        let shown = div()
            .mx(px(20.))
            .my(px(16.))
            .border_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .bg(theme::role(ColorRole::Background))
            .child(preview_header)
            .children(preview_body);

        let colors_def = if defaults.diff_theme_colors {
            DiffColors::Theme
        } else if defaults.blue_orange {
            DiffColors::BlueOrange
        } else {
            DiffColors::GreenRed
        };
        let (desk_col, desk_col_reset) = (cx.entity(), cx.entity());
        let colors_row = self
            .local_srow(
                "blue_orange",
                crate::tr("Diff colors"),
                crate::tr("Pick blue and orange if red and green are hard to tell apart."),
            )
            .also_policy_key("diff_theme_colors")
            .modified(active_colors != colors_def, move |_, cx| {
                desk_col_reset.update(cx, |this, cx| {
                    this.settings.blue_orange = defaults.blue_orange;
                    this.settings.diff_theme_colors = defaults.diff_theme_colors;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .select(
                [
                    (crate::tr("Green and red"), DiffColors::GreenRed),
                    (crate::tr("Blue and orange"), DiffColors::BlueOrange),
                    (crate::tr("Theme colors"), DiffColors::Theme),
                ],
                &active_colors,
                move |picked, _, cx| {
                    desk_col.update(cx, |this, cx| {
                        this.settings.blue_orange = picked == DiffColors::BlueOrange;
                        this.settings.diff_theme_colors = picked == DiffColors::Theme;
                        this.save_settings();
                        this.settings_took(cx);
                        cx.notify();
                    });
                },
            );

        let layout_def = if defaults.diff_auto_layout {
            DiffLayout::Auto
        } else if defaults.side_by_side {
            DiffLayout::Split
        } else {
            DiffLayout::Unified
        };
        let (desk_lay, desk_lay_reset) = (cx.entity(), cx.entity());
        let layout_row = self
            .local_srow(
                "side_by_side",
                crate::tr("Diff layout"),
                crate::tr("In the diff pane and the review view. Edit cards in chat stay unified."),
            )
            .also_policy_key("diff_auto_layout")
            .modified(active_layout != layout_def, move |_, cx| {
                desk_lay_reset.update(cx, |this, cx| {
                    this.settings.diff_auto_layout = defaults.diff_auto_layout;
                    this.settings.side_by_side = defaults.side_by_side;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .segmented(
                [
                    (crate::tr("Unified"), DiffLayout::Unified),
                    (crate::tr("Split"), DiffLayout::Split),
                    (crate::tr("Auto"), DiffLayout::Auto),
                ],
                active_layout,
                move |picked, _, cx| {
                    desk_lay.update(cx, |this, cx| {
                        this.settings.diff_auto_layout = picked == DiffLayout::Auto;
                        this.settings.side_by_side = picked == DiffLayout::Split;
                        this.save_settings();
                        this.settings_took(cx);
                        cx.notify();
                    });
                },
            );

        let active_ctx = self.settings.diff_context;
        let ctx_def = defaults.diff_context;
        let (desk_ctx, desk_ctx_reset) = (cx.entity(), cx.entity());
        let mut ctx_row = self
            .local_srow(
                "diff_context",
                crate::tr("Context lines"),
                crate::tr("Unchanged lines shown around each change."),
            )
            .modified(active_ctx != ctx_def, move |_, cx| {
                desk_ctx_reset.update(cx, |this, cx| {
                    this.settings.diff_context = ctx_def;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            });
        let ctx_locked = ctx_row.is_locked();
        ctx_row = ctx_row.control(
            Stepper::new("diff-context-stepper")
                .value(f64::from(active_ctx))
                .min(0.)
                .max(20.)
                .step(1.)
                .unit(crate::tr("lines"))
                .width(rems(8.5))
                .disabled(ctx_locked)
                .on_value_change(move |v, _, cx| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped positive stepper range 0..=20 fits u32"
                    )]
                    let lines = (v.round().clamp(0., 20.)) as u32;
                    desk_ctx.update(cx, |this, cx| {
                        this.settings.diff_context = lines;
                        this.save_settings();
                        this.settings_took(cx);
                        cx.notify();
                    });
                }),
        );

        let folded = if self.settings.diff_folded {
            (true, true)
        } else {
            (false, self.settings.collapse_large_diffs)
        };
        let (desk_fold, desk_fold_reset) = (cx.entity(), cx.entity());
        let fold_row = self
            .local_srow(
                "diff_folded",
                crate::tr("Default diff file state"),
                crate::tr("Large means over 400 changed lines."),
            )
            .also_policy_key("collapse_large_diffs")
            .modified(
                folded != (defaults.diff_folded, defaults.collapse_large_diffs),
                move |_, cx| {
                    desk_fold_reset.update(cx, |this, cx| {
                        this.settings.diff_folded = defaults.diff_folded;
                        this.settings.collapse_large_diffs = defaults.collapse_large_diffs;
                        this.save_settings();
                        this.settings_took(cx);
                        cx.notify();
                    });
                },
            )
            .select(
                [
                    (crate::tr("Expanded"), (false, false)),
                    (crate::tr("Collapsed"), (true, true)),
                    (crate::tr("Collapse large files"), (false, true)),
                ],
                &folded,
                move |(fold, large), _, cx| {
                    desk_fold.update(cx, |this, cx| {
                        this.settings.diff_folded = fold;
                        this.settings.collapse_large_diffs = large;
                        this.save_settings();
                        this.settings_took(cx);
                        cx.notify();
                    });
                },
            );

        let diffs = SGroup::new(
            crate::tr("Diffs"),
            vec![
                colors_row,
                layout_row,
                ctx_row,
                self.switch_srow(
                    "highlight_words",
                    "Highlight changed words",
                    "Mark the exact characters that changed inside a line.",
                    self.settings.highlight_words,
                    defaults.highlight_words,
                    |s, v| s.highlight_words = v,
                    cx,
                ),
                fold_row,
                self.switch_srow(
                    "no_spacing",
                    "Hide whitespace changes",
                    "Lines that only change indentation or spacing.",
                    self.settings.no_spacing,
                    defaults.no_spacing,
                    |s, v| s.no_spacing = v,
                    cx,
                ),
                self.switch_srow(
                    "hide_test_files",
                    "Hide test files",
                    "Collapse *.test.* and __tests__ under one row.",
                    self.settings.hide_test_files,
                    defaults.hide_test_files,
                    |s, v| s.hide_test_files = v,
                    cx,
                ),
            ],
        )
        .description(crate::tr(
            "How changes are laid out and compared. The preview follows what you pick.",
        ))
        .lead(shown.into_any_element());

        let pr_view = SGroup::new(
            crate::tr("Pull request view"),
            vec![
                self.switch_srow(
                    "open_prs_here",
                    "Open pull requests in u0",
                    "Links to pull requests open the built-in pull request view instead of the browser.",
                    self.settings.open_prs_here,
                    defaults.open_prs_here,
                    |s, v| s.open_prs_here = v,
                    cx,
                ),
                self.switch_srow(
                    "proactive_panels",
                    "Open pull requests and changes panels proactively",
                    "Show the changes panel when a turn edits files, and the PR panel when one is linked.",
                    self.settings.proactive_panels,
                    defaults.proactive_panels,
                    |s, v| s.proactive_panels = v,
                    cx,
                ),
            ],
        )
        .description(crate::tr(
            "Where pull requests open. Draft, template and merge defaults are in Source control & issues.",
        ));

        carbon_page(
            self.page_id("settings-diffs"),
            Tab::Diffs.title(),
            crate::tr("How changes are drawn in the diff pane, the review view and pull requests."),
            banner,
            vec![diffs, pr_view],
            query,
            faces,
        )
    }

    /// A setting of this app's that is on or off.
    #[allow(
        clippy::too_many_arguments,
        reason = "a setting row binds its key, copy, current and default values and setter"
    )]
    fn switch_srow(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        now: bool,
        default: bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> SRow {
        let desk_set = cx.entity();
        let desk_reset = cx.entity();
        self.local_srow(id, crate::tr(title), crate::tr(about))
            .modified(now != default, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(&mut this.settings, default);
                    this.save_settings();
                    if id == "no_spacing" {
                        for sk in [this.current, this.split.map(|sp| sp.other)]
                            .into_iter()
                            .flatten()
                        {
                            this.refresh_diffs(sk);
                        }
                    }
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                desk_set.update(cx, |this, cx| {
                    set(&mut this.settings, on);
                    this.save_settings();
                    if id == "no_spacing" {
                        for sk in [this.current, this.split.map(|sp| sp.other)]
                            .into_iter()
                            .flatten()
                        {
                            this.refresh_diffs(sk);
                        }
                    }
                    this.settings_took(cx);
                    cx.notify();
                });
            })
    }
}

#[cfg(test)]
mod tests {
    use u0ui::t3::review::{LineKind, Segment};

    #[test]
    fn the_preview_follows_context_word_highlights_and_whitespace_hiding() {
        let hunks = super::sample_hunks(true, 3, true);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].lines.len(), 9);
        assert!(
            hunks[0]
                .lines
                .iter()
                .any(|l| l.code.iter().any(|s| matches!(s, Segment::Word(_))))
        );

        let plain = super::sample_hunks(false, 0, true);
        assert_eq!(plain[0].lines.len(), 3);
        assert!(
            plain[0]
                .lines
                .iter()
                .all(|l| l.code.iter().all(|s| matches!(s, Segment::Text(_))))
        );

        let with_ws = super::sample_hunks(false, 0, false);
        assert_eq!(with_ws[0].lines.len(), 5);
        assert_eq!(
            with_ws[0]
                .lines
                .iter()
                .filter(|l| l.kind == LineKind::Added)
                .count(),
            3
        );
    }
}
