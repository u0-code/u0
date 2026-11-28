//! Updates, on the About page: where an update of u0 stands and what
//! to do about it, the channel, and whether u0 looks by itself.

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use u0ui::components::{
    button::{Button, ButtonSize, ButtonVariant},
    code_block::CopyButton,
};

use super::srow::{SGroup, SRow, whole_row};
use crate::{
    desk::{Desk, updates::Updating},
    settings::Settings,
    theme, ui,
    update::{self, Channel},
};

impl Desk {
    /// This build's version and commit, put on the clipboard: what to say
    /// in a bug.
    pub(crate) fn copy_version(cx: &mut gpui::App) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(update::this_build()));
    }

    /// The updates group: where an update stands and what to do, the
    /// channel, and whether u0 looks by itself.
    pub(super) fn updates_group(&self, cx: &mut Context<Self>) -> SGroup {
        let build = update::this_build();
        let said = match &self.updates.now {
            Updating::Idle => crate::tr_with("This is %{build}.", &[("build", &build)]),
            Updating::Checking => crate::tr("Looking on GitHub…"),
            Updating::Newest => {
                crate::tr_with("This is %{build}. It is the newest.", &[("build", &build)])
            }
            Updating::Found(found) => crate::tr_with(
                "u0 %{version} is out. This is %{build}.",
                &[("version", &found.name), ("build", &build)],
            ),
            Updating::Installing(what) => format!("{what}…").into(),
            Updating::Ready => crate::tr("The update is in place: u0 runs it once opened again."),
            Updating::Failed(why) => crate::tr_with("Couldn't look: %{why}", &[("why", why)]),
        };
        let mut rows: Vec<(SharedString, AnyElement)> = vec![
            SRow::new("updates-version", crate::tr("u0's version"))
                .description(said)
                .control(self.update_button(cx))
                .into_search_row(),
        ];
        // What the release says of itself, under it.
        if let Updating::Found(found) = &self.updates.now
            && !found.notes.trim().is_empty()
        {
            let notes = ui::fit(found.notes.trim(), 600);
            rows.push(whole_row(
                "updates-notes",
                "",
                ui::text(crate::fonts::faces(cx), notes)
                    .text_size(px(crate::style::CAPTION))
                    .line_height(px(18.))
                    .text_color(theme::text2()),
            ));
        }
        let defaults = Settings::default();
        let desk_check = cx.entity();
        let desk_check_reset = cx.entity();
        rows.push(
            self.global_segmented_srow(
                "channel",
                "Updates from",
                "Stable: each release. Nightly: main, rebuilt on each change.",
                [("Stable", Channel::Stable), ("Nightly", Channel::Nightly)],
                self.settings.channel,
                defaults.channel,
                |s, v| s.channel = v,
                false,
                cx,
            )
            .into_search_row(),
        );
        rows.push(
            self.local_srow(
                "check_updates",
                crate::tr("Look for updates"),
                crate::tr("At launch and every four hours. Installs only when you say."),
            )
            .modified(
                self.settings.check_updates != defaults.check_updates,
                move |_, cx| {
                    desk_check_reset.update(cx, |this, cx| {
                        this.settings.check_updates = defaults.check_updates;
                        this.save_settings();
                        cx.notify();
                    });
                },
            )
            .switch(self.settings.check_updates, move |on, _, cx| {
                desk_check.update(cx, |this, cx| {
                    this.settings.check_updates = on;
                    this.save_settings();
                    cx.notify();
                });
            })
            .into_search_row(),
        );
        SGroup::of(crate::tr("Updates"), rows)
    }

    /// What can be done about an update now: look, install, restart.
    fn update_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = match &self.updates.now {
            Updating::Idle | Updating::Newest => Some(("Check now", ButtonVariant::Tertiary)),
            Updating::Found(_) => Some(("Install", ButtonVariant::Primary)),
            Updating::Ready => Some(("Restart", ButtonVariant::Primary)),
            Updating::Failed(_) => Some(("Try again", ButtonVariant::Tertiary)),
            Updating::Checking | Updating::Installing(_) => None,
        };
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                CopyButton::new("copy-version", update::this_build())
                    .size(32.)
                    .quiet(true)
                    .label(crate::tr("Copy the version"))
                    .feedback(crate::tr("Copied")),
            )
            .children(button.map(|(label, variant)| {
                Button::new("update", crate::tr(label))
                    .variant(variant)
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, window, cx| match this.updates.now {
                        Updating::Found(_) => this.install_update(cx),
                        Updating::Ready => this.reopen(window, cx),
                        _ => {
                            this.check_update(true);
                            cx.notify();
                        }
                    }))
            }))
            .into_any_element()
    }
}
