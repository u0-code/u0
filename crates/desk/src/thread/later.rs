//! What waits beside the composer: what you put aside from it (⌘S), and
//! what is to be said later in the session (`.cmb-sched` status rows and
//! the `Say it later` footer clock popover from `ComposerMore.dc.html`).

use gpui::component::{
    menu::{PopupMenu, PopupMenuItem},
    popover::Popover,
};
use gpui::{Context, Div, Entity, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        form::FieldSize,
        input::Input as CarbonInput,
    },
    icons::{CarbonIcon, Icon as CarbonGlyph, IconSize},
    t3::composer::ComposerControl,
    theme::LayerLevel,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
};

use super::composer::over_box;
use crate::{
    desk::{Desk, Popup},
    fonts::Faces,
    theme, ui,
};

impl Desk {
    /// The mark that opens `popup`: its icon, and how many it holds when
    /// it holds any.
    fn popup_chip(
        _faces: &Faces,
        icon: &'static str,
        count: usize,
        tip: &'static str,
        open: bool,
    ) -> ComposerControl {
        let carbon_icon = match icon {
            "archive" => CarbonIcon::Archive,
            _ => CarbonIcon::Time,
        };
        let label = if count > 0 {
            SharedString::from(count.to_string())
        } else {
            crate::tr(tip)
        };
        ComposerControl::new(SharedString::from(format!("chip-{icon}")), label)
            .icon(carbon_icon)
            .active(open)
    }

    /// What you put aside (⌘S): a mark with how many, and under it each,
    /// the latest first, with how many things are attached to it, to take
    /// back into the line or let go.
    pub(super) fn stash_menu(&self, faces: &Faces, cx: &mut Context<Self>) -> Popover {
        let mark = Self::popup_chip(
            faces,
            "archive",
            self.composer.stashed.len(),
            "Stash",
            self.popup == Popup::Stash,
        );
        let faces = faces.clone();
        let anchor = if self.is_new_thread_page() {
            gpui::Anchor::TopLeft
        } else {
            gpui::Anchor::BottomLeft
        };
        over_box(
            self.menu(
                Popup::Stash,
                mark,
                move |d, menu, desk, _| d.stashed_list(&faces, menu, desk),
                cx,
            ),
            anchor,
        )
    }

    /// A line of a menu that can be let go (its ×), as `let_go` does.
    fn going_item(
        desk: &Entity<Self>,
        id: SharedString,
        line: impl Fn(&Faces) -> Div + 'static,
        faces: &Faces,
        let_go: impl Fn(&mut Self) + 'static,
    ) -> PopupMenuItem {
        let (desk, faces, let_go) = (desk.clone(), faces.clone(), std::rc::Rc::new(let_go));
        PopupMenuItem::element(move |_, _| {
            let (desk, let_go) = (desk.clone(), let_go.clone());
            line(&faces)
                .w(px(300.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    CarbonButton::new(id.clone(), crate::tr("Let it go"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Close)
                        .icon_only(true)
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            desk.update(cx, |d, cx| {
                                let_go(d);
                                d.menu_changed += 1;
                                cx.notify();
                            });
                        }),
                )
        })
    }

    /// What was put aside, the latest first: a click takes it back.
    fn stashed_list(&self, faces: &Faces, mut menu: PopupMenu, desk: &Entity<Self>) -> PopupMenu {
        menu = menu.label(crate::tr("Put aside"));
        for (n, stashed) in self.composer.stashed.iter().enumerate().rev() {
            let first = stashed.text.lines().next().unwrap_or_default().to_owned();
            let with = stashed.attached.len();
            let line = move |faces: &Faces| {
                div()
                    .child(
                        ui::one_line(
                            ui::text(faces, first.clone()).text_size(px(crate::style::LABEL)),
                        )
                        .flex_1()
                        .min_w(px(0.)),
                    )
                    .when(with > 0, |d| {
                        d.child(
                            ui::text(faces, format!("+{with}"))
                                .text_size(px(crate::style::CAPTION))
                                .text_color(theme::faint()),
                        )
                    })
            };
            let id = SharedString::from(format!("stash-drop-{n}"));
            menu = menu.item(
                Self::going_item(desk, id, line, faces, move |this| {
                    if n < this.composer.stashed.len() {
                        this.composer.stashed.remove(n);
                        this.save_stash();
                    }
                })
                .on_click(Self::does(desk, move |this, window, cx| {
                    this.take_stashed(n, window, cx);
                })),
            );
        }
        menu
    }

    /// The clock chip in the composer footer (`ComposerMore.dc.html:151-163`):
    /// presets (`In 30 minutes`, `In an hour`, `In 3 hours`, `Tomorrow at 9:00`,
    /// `Each day at 9:00`) plus a custom `"Say when, such as tomorrow, 5pm or in 3h."`
    /// Carbon input.
    pub(super) fn later_menu(
        &self,
        faces: &Faces,
        s: &crate::session::Session,
        cx: &mut Context<Self>,
    ) -> Popover {
        let mark = Self::popup_chip(
            faces,
            "clock",
            self.waiting_in(s).len(),
            "Say it later",
            self.popup == Popup::Later,
        );
        let anchor = if self.is_new_thread_page() {
            gpui::Anchor::TopLeft
        } else {
            gpui::Anchor::BottomLeft
        };
        over_box(
            self.popover(Popup::Later, mark, |d, _, cx| d.later_panel(cx), cx)
                .p_0(),
            anchor,
        )
    }

    fn later_panel(&self, cx: &mut Context<Self>) -> Div {
        use crate::desk::Later;
        let written = !self.typed(cx).trim().is_empty();
        let desk = cx.entity();
        let mut panel = div()
            .w(px(280.))
            .py(px(4.))
            .flex()
            .flex_col()
            .bg(theme::role(ColorRole::Layer02))
            .child(
                div()
                    .px(px(12.))
                    .pt(px(8.))
                    .pb(px(4.))
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(crate::tr(if written {
                        "Say it later"
                    } else {
                        "Write it first, then say when"
                    })),
            );
        for (idx, (label, when)) in [
            ("In 30 minutes", Later::In(30)),
            ("In an hour", Later::In(60)),
            ("In 3 hours", Later::In(180)),
            ("Tomorrow at 9:00", Later::Tomorrow),
            ("Each day at 9:00", Later::Daily),
        ]
        .into_iter()
        .enumerate()
        {
            let click_desk = desk.clone();
            panel = panel.child(
                div()
                    .id(SharedString::from(format!("later-preset-{idx}")))
                    .min_h(px(32.))
                    .px(px(12.))
                    .w_full()
                    .flex()
                    .items_center()
                    .type_style(TypeStyle::BodyCompact01)
                    .text_color(theme::role(if written {
                        ColorRole::TextPrimary
                    } else {
                        ColorRole::TextDisabled
                    }))
                    .when(written, |row| {
                        row.cursor_pointer()
                            .hover(|s| s.bg(theme::role(ColorRole::LayerHover02)))
                            .on_click(move |_, window, cx| {
                                click_desk.update(cx, |this, cx| {
                                    this.send_later(when, window, cx);
                                });
                            })
                    })
                    .child(crate::tr(label)),
            );
        }
        panel
            .child(
                div()
                    .my(px(4.))
                    .h(px(1.))
                    .w_full()
                    .bg(theme::role(ColorRole::BorderSubtle01)),
            )
            .child(
                div()
                    .px(px(12.))
                    .pt(px(4.))
                    .pb(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(crate::tr("Say when, such as tomorrow, 5pm or in 3h.")),
                    )
                    .child(
                        CarbonInput::new("later-when-input", &self.composer.later_when)
                            .placeholder(crate::tr("tomorrow, 5pm, in 3h"))
                            .size(FieldSize::Sm)
                            .layer(LayerLevel::One)
                            .disabled(!written),
                    ),
            )
    }

    /// Parse the custom `"Say when"` input and schedule the composer message.
    pub(crate) fn submit_custom_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.composer.later_when.read(cx).value().trim().to_owned();
        if raw.is_empty() || self.typed(cx).trim().is_empty() {
            return;
        }
        let Some(at) = crate::when::ahead(&raw, std::time::SystemTime::now()) else {
            self.trouble(
                crate::tr("Could not read when to say it"),
                Some(crate::tr("Say when, such as tomorrow, 5pm or in 3h.").into()),
                None,
            );
            return;
        };
        self.composer
            .later_when
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.send_later(crate::desk::Later::At(at), window, cx);
    }

    /// `.cmb-sched` status rows beneath the composer (`ComposerMore.dc.html:78-81, 165-167`)
    /// showing scheduled tasks queued for this thread.
    pub(super) fn scheduled_later_rows(
        &self,
        faces: &Faces,
        s: &crate::session::Session,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let waiting = self.waiting_in(s);
        if waiting.is_empty() {
            return Vec::new();
        }
        let now = std::time::SystemTime::now();
        let host = s.host;
        let read_only = self.is_read_only_host(host);
        let desk = cx.entity();
        waiting
            .into_iter()
            .map(|task| {
                let id = task.id;
                let when = match &task.schedule {
                    crate::tasks::Schedule::Once(at) => {
                        crate::when::said_at(crate::store::time(*at), now, self.settings.twelve)
                    }
                    other => other.said(self.settings.twelve),
                };
                let prompt = task.prompt.lines().next().unwrap_or_default().to_owned();
                let drop_desk = desk.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_h(px(36.))
                    .pl(px(12.))
                    .pr(px(4.))
                    .bg(theme::role(ColorRole::Layer01))
                    .border_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .child(
                        CarbonGlyph::carbon(CarbonIcon::Time)
                            .size(IconSize::S16)
                            .color(theme::role(ColorRole::IconSecondary)),
                    )
                    .child(
                        ui::one_line(
                            ui::text(faces, prompt)
                                .type_style(TypeStyle::BodyCompact01)
                                .text_color(theme::role(ColorRole::TextPrimary)),
                        )
                        .flex_1()
                        .min_w(px(0.)),
                    )
                    .child(
                        ui::text(
                            faces,
                            crate::tr_with("%{when} · in Scheduled tasks", &[("when", &when)]),
                        )
                        .flex_none()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary)),
                    )
                    .when(!read_only, |row| {
                        row.child(
                            CarbonButton::new(
                                SharedString::from(format!("later-drop-{}-{id}", s.key)),
                                crate::tr("Don’t say it"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Close)
                            .icon_only(true)
                            .on_click(move |_, _, cx| {
                                drop_desk.update(cx, |this, _| {
                                    this.drop_task_on(host, id);
                                });
                            }),
                        )
                    })
            })
            .collect()
    }
    /// The scheduled tasks said in the session `s` that are still to run.
    fn waiting_in(&self, s: &crate::session::Session) -> Vec<&crate::tasks::Task> {
        let tasks = self
            .tasks_on(s.host)
            .and_then(|r| r.as_ref().ok())
            .map(Vec::as_slice)
            .unwrap_or_default();
        (tasks.iter())
            .filter(|t| t.same && !t.paused && t.next.is_some() && t.agent == s.meta.agent)
            .filter(|t| t.session.is_some() && t.session == s.meta.id)
            .collect()
    }

    /// Take back what was put aside `n`th: into the line, after what is
    /// in it, and what was attached to it with it.
    pub(crate) fn take_stashed(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if n >= self.composer.stashed.len() {
            return;
        }
        if self.page == crate::desk::Page::Thread
            && self.current.is_none()
            && self.unbegun().is_some()
        {
            self.begin_unbegun(window, cx);
        }
        let crate::desk::mention::Stashed {
            text,
            attached,
            mentions,
        } = self.composer.stashed.remove(n);
        self.composer.draft.attached.extend(attached);
        self.composer.draft.mentions.extend(mentions);
        self.save_stash();
        self.popup = Popup::Closed;
        let typed = self.typed(cx);
        let line = if typed.is_empty() {
            text
        } else {
            format!("{typed}\n{text}")
        };
        self.put_line(&line, window, cx);
        window.focus(
            &gpui::Focusable::focus_handle(self.composer.input.read(cx), cx),
            cx,
        );
        cx.notify();
    }
}
