//! `Settings › Diffs & pull requests` (`SetDiffs.dc.html`): how a change
//! is drawn in the Diff tab and a pull request, with a preview that
//! follows what is picked.

use gpui::component::diff::{Diff, DiffChangeIndicator, DiffFile, DiffMode, DiffState};
use gpui::{
    AnyElement, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, div, px,
};

use super::{
    Tab,
    prefs::managed_info_banner,
    srow::{SGroup, SRow, carbon_page},
};
use crate::{desk::Desk, fonts::Faces, settings::Settings, theme};

/// What the preview shows: a change of two lines in a short file.
const SAMPLE: &str = concat!(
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
);

/// The preview's diff, as the page shows it.
pub(crate) fn preview(cx: &mut gpui::App) -> Entity<DiffState> {
    let file = (DiffFile::parse(SAMPLE).ok().into_iter().flatten())
        .map(|f| f.with_language("ts".to_owned()));
    gpui::AppContext::new(cx, |cx| DiffState::new(file, cx))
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
            "side_by_side",
            "highlight_words",
            "diff_folded",
            "collapse_large_diffs",
            "no_spacing",
            "hide_test_files",
        ]
        .into_iter()
        .any(|k| crate::policy::locked(k).is_some());
        let banner = any_managed.then(|| managed_info_banner(faces).into_any_element());
        let state = self.pages.diff_preview.clone();
        let mode = if self.settings.side_by_side {
            DiffMode::Split
        } else {
            DiffMode::Unified
        };
        let unit = crate::aside::diff::inline_unit(&self.settings);
        state.update(cx, |st, cx| {
            st.set_mode(mode, cx);
            st.set_inline_unit(unit, cx);
        });
        let shown = div()
            .mx(px(20.))
            .my(px(16.))
            .h(px(240.))
            .border_1()
            .border_color(theme::border())
            .child(
                Diff::new(&state)
                    .size_full()
                    .soft_wrap(self.settings.diff_wrap)
                    .change_indicator(DiffChangeIndicator::Bars),
            );
        let folded = if self.settings.diff_folded {
            (true, true)
        } else {
            (false, self.settings.collapse_large_diffs)
        };
        let desk_fold = cx.entity();
        let desk_fold_reset = cx.entity();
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
                self.global_segmented_srow(
                    "blue_orange",
                    "Diff colors",
                    "Pick blue and orange if red and green are hard to tell apart.",
                    [("Green and red", false), ("Blue and orange", true)],
                    self.settings.blue_orange,
                    defaults.blue_orange,
                    |s, v| s.blue_orange = v,
                    false,
                    cx,
                ),
                self.global_segmented_srow(
                    "side_by_side",
                    "Diff layout",
                    "Split widens the column beside the thread. Edits in a thread stay unified.",
                    [("Unified", false), ("Split", true)],
                    self.settings.side_by_side,
                    defaults.side_by_side,
                    |s, v| s.side_by_side = v,
                    false,
                    cx,
                ),
                self.switch_srow(
                    "highlight_words",
                    "Highlight changed words",
                    "Mark the words that changed inside a line.",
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
                    "Leave test files and folders out of the Diff tab.",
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
        carbon_page(
            "settings-diffs",
            Tab::Diffs.title(),
            crate::tr("How changes are drawn in the Diff tab and in pull requests."),
            banner,
            vec![diffs],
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
    use super::*;

    #[test]
    fn the_preview_reads_as_one_file_changed() {
        assert_eq!(DiffFile::parse(SAMPLE).map(|f| f.len()), Ok(1));
    }
}
