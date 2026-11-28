//! `Settings › Threads` (`SetThreads.dc.html`): when a thread is done for
//! now, when a thread done is archived, and what it does when it waits:
//! snoozed, or stopped by a usage limit.

use gpui::{AnyElement, Context, IntoElement as _};

use super::{
    Tab,
    srow::{SGroup, carbon_page},
};
use crate::{desk::Desk, fonts::Faces, settings::Settings};

impl Desk {
    /// Carbon `Threads` page.
    pub(super) fn threads_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scoped = self.pages.scope.is_some();
        let defaults = Settings::default();
        let groups = vec![
            SGroup::new(
                crate::tr("Settling and archiving"),
                vec![
                    self.global_select_srow(
                        "settle_days",
                        "A thread is done after it is left for",
                        "It moves to Settled in the sidebar; anything said to it brings it back.",
                        [
                            ("3 days", Some(3)),
                            ("7 days", Some(7)),
                            ("14 days", Some(14)),
                            ("30 days", Some(30)),
                            ("Never", None),
                        ],
                        self.settings.settle_days,
                        defaults.settle_days,
                        |s, v| s.settle_days = v,
                        scoped,
                        cx,
                    ),
                    self.global_segmented_srow(
                        "settle_merged",
                        "When its pull request merges or closes",
                        "The thread is done then, while it waits on nothing.",
                        [("Settle it", true), ("Leave it", false)],
                        self.settings.settle_merged,
                        defaults.settle_merged,
                        |s, v| s.settle_merged = v,
                        scoped,
                        cx,
                    ),
                    self.global_segmented_srow(
                        "keep_with_pr",
                        "Keep threads with a pull request",
                        "One whose pull request is open is never done for being left.",
                        [("Keep them", true), ("Let them settle", false)],
                        self.settings.keep_with_pr,
                        defaults.keep_with_pr,
                        |s, v| s.keep_with_pr = v,
                        scoped,
                        cx,
                    ),
                    self.global_select_srow(
                        "archive_after",
                        "Archive settled threads after",
                        "It leaves the sidebar; restore it from Archive.",
                        [
                            ("7 days", Some(7)),
                            ("30 days", Some(30)),
                            ("90 days", Some(90)),
                            ("Never", None),
                        ],
                        self.settings.archive_after,
                        defaults.archive_after,
                        |s, v| s.archive_after = v,
                        scoped,
                        cx,
                    ),
                ],
            )
            .description(crate::tr(
                "Settled is done for now; archived is out of the sidebar.",
            )),
            SGroup::new(
                crate::tr("Snooze and limits"),
                vec![
                    {
                        let desk_reset = cx.entity();
                        let def_snoozes = defaults.snoozes.clone();
                        let changed = self.settings.snoozes != def_snoozes;
                        self.srow(
                            "snoozes",
                            crate::tr("Snooze for"),
                            crate::tr("Comma-separated, as typed in Custom…: 1h, 5pm, tomorrow."),
                        )
                        .disabled(scoped)
                        .modified(changed, move |window, cx| {
                            let joined = def_snoozes.join(", ");
                            desk_reset.update(cx, |this, cx| {
                                this.settings.snoozes.clone_from(&def_snoozes);
                                this.pages
                                    .snoozes
                                    .update(cx, |i, cx| i.set_value(joined, window, cx));
                                this.save_settings();
                                cx.notify();
                            });
                        })
                        .text_input(&self.pages.snoozes, faces, false)
                    },
                    self.own_srow(
                        "resume_at_reset",
                        "Go on when a limit resets",
                        "A turn stopped by a usage limit resumes when the limit resets.",
                        [("Go on", true), ("Wait for me", false)],
                        |s| s.resume_at_reset,
                        |s, v| s.resume_at_reset = v,
                        cx,
                    ),
                ],
            )
            .description(crate::tr("When threads pause.")),
        ];
        carbon_page(
            "settings-threads",
            Tab::Threads.title(),
            crate::tr("When threads settle, archive and pause. A project can hold its own."),
            Some(
                self.scoped_banners(Tab::Threads, faces, cx)
                    .into_any_element(),
            ),
            groups,
            query,
            faces,
        )
    }
}
