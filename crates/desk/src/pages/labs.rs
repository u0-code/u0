//! Settings › Labs (`SetLabs.dc.html`): features still taking shape, plus
//! graduated links to where finished capabilities live now.

use gpui::{AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, div, px};
use u0ui::components::{
    alert::{Alert, AlertVariant},
    button::{Button, ButtonSize, ButtonVariant},
};

use super::srow::{SGroup, SRow, carbon_page};
use crate::{desk::Desk, fonts::Faces, settings::Settings, theme};

impl Desk {
    /// Carbon `Labs` page (`SetLabs.dc.html`).
    pub(super) fn labs_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let defaults = Settings::default();
        let preview_banner = Alert::new("labs-preview-banner")
            .variant(AlertVariant::Info)
            .full_width(true)
            .title(crate::tr("Everything here is a Preview"))
            .words(crate::tr(
                "Preview features can be slower and less tested; turn one off if something goes wrong. A few live on their own pages with the same Preview tag: Read-only pairing links (Devices), Workflows (Workflows) and Review guides (Source control & issues).",
            ))
            .into_any_element();
        let banner = match self.carbon_settings_banner(super::Tab::Labs, cx) {
            Some(top) => div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .w_full()
                .child(top)
                .child(preview_banner)
                .into_any_element(),
            None => preview_banner,
        };

        let desk_writing = cx.entity();
        let suggest_state = crate::tr(if self.settings.writer.suggest {
            "On"
        } else {
            "Off"
        });
        let suggest_link_row = SRow::new(
            "labs-suggest-graduated",
            crate::tr("Suggest what to say next"),
        )
        .description(crate::tr("Out of Labs: it is set with the writer."))
        .control(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(crate::style::BODY))
                        .line_height(px(20.))
                        .text_color(theme::text2())
                        .child(suggest_state),
                )
                .child(
                    Button::new(
                        "labs-open-writing",
                        crate::tr("Writing › Suggest what to say next"),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, window, cx| {
                        desk_writing.update(cx, |this, cx| {
                            this.pick_settings_tab(super::Tab::Writing, window, cx);
                        });
                    }),
                ),
        );

        let desk_workflows = cx.entity();
        let workflows_state = crate::tr(if self.settings.workflows_enabled {
            "On"
        } else {
            "Off"
        });
        let workflows_link_row = SRow::new("labs-workflows-graduated", crate::tr("Workflows"))
            .description(crate::tr(
                "Out of Labs: it is set on its own page, with Keep skipped runs.",
            ))
            .control(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(crate::style::BODY))
                            .line_height(px(20.))
                            .text_color(theme::text2())
                            .child(workflows_state),
                    )
                    .child(
                        Button::new("labs-open-workflows", crate::tr("Workflows"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                desk_workflows.update(cx, |this, cx| {
                                    this.pick_settings_tab(super::Tab::Workflows, window, cx);
                                });
                            }),
                    ),
            );

        let groups = vec![
            SGroup::new(
                crate::tr("Threads and sidebar"),
                vec![
                    self.global_switch_srow(
                        "two_line_projects",
                        "Two-line project rows",
                        "Show the branch under each project name in the sidebar.",
                        self.settings.two_line_projects,
                        defaults.two_line_projects,
                        |s, v| s.two_line_projects = v,
                        cx,
                    ),
                    suggest_link_row,
                    self.labs_server_switch(
                        "agent_feedback",
                        "Agent feedback",
                        "Agents can file feedback about u0 itself when something gets in their way.",
                        self.settings.agent_feedback,
                        defaults.agent_feedback,
                        |s, v| s.agent_feedback = v,
                        cx,
                    ),
                ],
            )
            .description(crate::tr(
                "How threads are listed and how agents work inside them.",
            )),
            SGroup::new(crate::tr("Automation"), vec![workflows_link_row])
                .description(crate::tr("Multi-stage automations built on threads.")),
            SGroup::new(
                crate::tr("Worktrees and devices"),
                vec![
                    self.labs_server_switch(
                        "fast_worktree",
                        "Fast worktree checkout",
                        "Clone with copy-on-write where the file system allows it.",
                        self.settings.fast_worktree,
                        defaults.fast_worktree,
                        |s, v| s.fast_worktree = v,
                        cx,
                    ),
                    self.labs_server_switch(
                        "simlock_pools",
                        "Simlock device pools",
                        "Lease simulators from a shared pool. Add one in Simulators & devices.",
                        self.settings.simlock_pools,
                        defaults.simlock_pools,
                        |s, v| s.simlock_pools = v,
                        cx,
                    ),
                    self.labs_server_switch(
                        "pr_sharing",
                        "Share pull requests with read-only Macs",
                        "Let read-only paired Macs view open pull requests and review notes.",
                        self.settings.pr_sharing,
                        defaults.pr_sharing,
                        |s, v| s.pr_sharing = v,
                        cx,
                    ),
                ],
            )
            .description(crate::tr("Faster worktrees and shared device pools.")),
        ];

        carbon_page(
            self.page_id("settings-labs"),
            super::Tab::Labs.title(),
            crate::tr("Features still taking shape. They may change or go away."),
            Some(banner),
            groups,
            query,
            faces,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "binds setting id, localized labels, current/default booleans, mutator and GPUI context"
    )]
    fn labs_server_switch(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        now: bool,
        default_val: bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> SRow {
        let desk_pick = cx.entity();
        let desk_reset = cx.entity();
        self.local_srow(id, crate::tr(title), crate::tr(about))
            .modified(now != default_val, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(&mut this.settings, default_val);
                    set(this.settings_on_mut(crate::hub::Host::HERE), default_val);
                    if let Some(m) = this.machine_mut(crate::hub::Host::HERE) {
                        set(&mut m.settings, default_val);
                    }
                    this.save_settings_on(crate::hub::Host::HERE);
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                desk_pick.update(cx, |this, cx| {
                    set(&mut this.settings, on);
                    set(this.settings_on_mut(crate::hub::Host::HERE), on);
                    if let Some(m) = this.machine_mut(crate::hub::Host::HERE) {
                        set(&mut m.settings, on);
                    }
                    this.save_settings_on(crate::hub::Host::HERE);
                    this.settings_took(cx);
                    cx.notify();
                });
            })
    }
}
