//! `Settings › Diffs & pull requests` (`SetDiffs.dc.html`): how a change
//! is drawn in the Diff tab and a pull request, with an auto-height
//! `DiffFileHeader` + `DiffView` preview that follows what is picked.

use gpui::{AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, div, px, rems};
use u0ui::{
    t3::review::{DiffFileHeader, DiffHunk, DiffLine, DiffView, FileStatus, Segment},
    tokens::ColorRole,
    u0::primitives::Stepper,
};

use super::{
    Tab,
    prefs::managed_banner,
    srow::{SGroup, SRow, carbon_page},
};
use crate::{desk::Desk, fonts::Faces, settings::Settings, theme};

fn sample_hunks(highlight_words: bool, context_lines: u32) -> Vec<DiffHunk> {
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
    if context_lines >= 1 {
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
        let banner = any_managed.then(managed_banner);
        let preview_header = DiffFileHeader::new("diffs-preview-head", "src/server/limits.ts")
            .status(FileStatus::Modified)
            .stat(2, 1)
            .bar(true);
        let preview_body = DiffView::new("diffs-preview-body").hunks(sample_hunks(
            self.settings.highlight_words,
            self.settings.diff_context,
        ));
        let shown = div()
            .mx(px(20.))
            .my(px(16.))
            .border_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .bg(theme::role(ColorRole::Background))
            .child(preview_header)
            .child(preview_body);

        let active_colors = if self.settings.diff_theme_colors {
            DiffColors::Theme
        } else if self.settings.blue_orange {
            DiffColors::BlueOrange
        } else {
            DiffColors::GreenRed
        };
        let colors_def = if defaults.diff_theme_colors {
            DiffColors::Theme
        } else if defaults.blue_orange {
            DiffColors::BlueOrange
        } else {
            DiffColors::GreenRed
        };
        let (desk_col, desk_col_reset) = (cx.entity(), cx.entity());
        let colors_row = self
            .srow(
                "blue_orange",
                crate::tr("Diff colors"),
                crate::tr("Pick blue and orange if red and green are hard to tell apart."),
            )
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

        let active_layout = if self.settings.diff_auto_layout {
            DiffLayout::Auto
        } else if self.settings.side_by_side {
            DiffLayout::Split
        } else {
            DiffLayout::Unified
        };
        let layout_def = if defaults.diff_auto_layout {
            DiffLayout::Auto
        } else if defaults.side_by_side {
            DiffLayout::Split
        } else {
            DiffLayout::Unified
        };
        let (desk_lay, desk_lay_reset) = (cx.entity(), cx.entity());
        let layout_row = self
            .srow(
                "side_by_side",
                crate::tr("Diff layout"),
                crate::tr("In the diff pane and the review view. Edit cards in chat stay unified."),
            )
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
        let ctx_row = self
            .srow(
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
            })
            .control(
                Stepper::new("diff-context-stepper")
                    .value(f64::from(active_ctx))
                    .min(0.)
                    .max(20.)
                    .step(1.)
                    .unit(crate::tr("lines"))
                    .width(rems(8.5))
                    .on_value_change(move |v, _, cx| {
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
            .srow(
                "diff_folded",
                crate::tr("Default diff file state"),
                crate::tr("Large means over 400 changed lines."),
            )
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
        self.srow(id, crate::tr(title), crate::tr(about))
            .modified(now != default, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(&mut this.settings, default);
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                desk_set.update(cx, |this, cx| {
                    set(&mut this.settings, on);
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
    }
}

#[cfg(test)]
mod tests {
    use gpui::component::diff::DiffFile;

    #[test]
    fn the_preview_reads_as_one_file_changed() {
        let hunks = super::sample_hunks(true, 3);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].lines.len(), 9);
        assert_eq!(
            DiffFile::parse(concat!(
                "diff --git a/src/server/limits.ts b/src/server/limits.ts\n",
                "--- a/src/server/limits.ts\n",
                "+++ b/src/server/limits.ts\n",
                "@@ -1,7 +1,8 @@\n",
                " import { env } from \"./env\";\n",
                " \n",
                " export const limits = {\n",
                "-  perMinute: 60,\n",
                "+  perMinute: 120,\n",
                "+  burst: 20,\n",
                "   window: \"1m\",\n",
                " };\n",
                " export default limits;\n",
            ))
            .map(|f| f.len()),
            Ok(1)
        );
    }
}
