//! Split thread panes (`SplitSideChat` board): two threads side by side,
//! with the unfocused thread collapsing into a `40px` vertical rail while the
//! right column is open over the split.

use gpui::component::scroll::ScrollableElement as _;
use gpui::{BoxShadow, Context, Div, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{Button, ButtonSize, ButtonVariant},
    icons::{CarbonIcon, Icon, IconSize},
    t3::{IdentitySize, ProjectMonogram, Spin},
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
};

use crate::{
    desk::{Desk, Place, TOPBAR, draggable, lists},
    fonts::Faces,
    session::{Session, State},
    theme,
    thread::drawer::Grid,
    ui,
};

/// Two threads open side by side: `Desk::current` is the focused pane, and
/// `other` is the second pane (`other_left` places `other` to the left of
/// `current`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split {
    pub other: u64,
    pub other_left: bool,
}

impl Split {
    /// The split once its other pane is the one shown, `shown` (the pane
    /// focused till now) the other: on the side the other was not.
    pub fn swapped(self, shown: u64) -> Self {
        Self {
            other: shown,
            other_left: !self.other_left,
        }
    }

    /// What is left of `split`, and of the pane `current`, once the
    /// session `gone` is archived or forgotten: its pane closes, and where
    /// it was the one shown, the other is.
    fn without(
        split: Option<Self>,
        current: Option<u64>,
        gone: u64,
    ) -> (Option<Self>, Option<u64>) {
        match split {
            Some(sp) if sp.other == gone => (None, current),
            Some(sp) if current == Some(gone) => (None, Some(sp.other)),
            _ => (split, current),
        }
    }
}

impl Desk {
    /// Open `key` in a split pane beside the current thread (`Open beside`,
    /// `⇧↵` in the command palette).
    pub fn open_beside(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cur) = self.current else {
            self.show(key, window, cx);
            return;
        };
        if cur == key {
            if let Some(other) = self.ordered().into_iter().find(|k| *k != cur) {
                if self.pages.open {
                    self.close_settings(window, cx);
                }
                self.page = crate::desk::Page::Thread;
                self.popup = crate::desk::Popup::Closed;
                self.panes.whole = false;
                self.split = Some(Split {
                    other,
                    other_left: false,
                });
                self.mark_session_seen(cur);
                self.mark_session_seen(other);
                self.refresh_git(other);
                self.look(other);
                if self.sessions.at(other).is_some_and(|s| {
                    !s.recorded
                        && (s.state == State::Closed
                            || (s.items.is_empty() && matches!(s.state, State::Broken(_))))
                }) {
                    self.read_record(other);
                }
                cx.notify();
            }
            return;
        }
        self.panes.whole = false;
        self.split = Some(Split {
            other: cur,
            other_left: true,
        });
        self.bring(key, window, cx);
        if self.has_writable_composer() {
            window.focus(
                &gpui::Focusable::focus_handle(self.composer.input.read(cx), cx),
                cx,
            );
        }
    }

    /// Focus the unfocused split pane, swapping `current` and `split.other`.
    pub fn focus_split_other(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(sp), Some(cur)) = (self.split, self.current) else {
            return;
        };
        self.split = None;
        self.bring(sp.other, window, cx);
        self.split = Some(sp.swapped(cur));
        if self.has_writable_composer() {
            window.focus(
                &gpui::Focusable::focus_handle(self.composer.input.read(cx), cx),
                cx,
            );
        }
        cx.notify();
    }

    /// Close either the focused pane or the unfocused pane of the split.
    pub fn close_split(
        &mut self,
        close_focused: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sp) = self.split.take() else {
            return;
        };
        if close_focused {
            self.show(sp.other, window, cx);
        } else {
            cx.notify();
        }
    }

    /// Keep `split` and `current` valid when session `gone` is archived or
    /// forgotten, isolating composer drafts and loading any promoted pane.
    pub(crate) fn clean_split(&mut self, gone: u64) {
        self.chosen.remove(&gone);
        let was_current = self.current == Some(gone);
        let kept = self.sessions.at(gone).is_some();
        let (next_split, next_cur) = Split::without(self.split, self.current, gone);
        self.split = next_split;
        if !kept {
            self.composer.drafts.remove(&gone);
        }
        if self
            .composer
            .editing_queued
            .as_ref()
            .is_some_and(|(k, _)| *k == gone)
        {
            self.composer.editing_queued = None;
        }
        if !was_current {
            return;
        }
        if let Some((session, dictated)) = self.composer.pending_dictated.take() {
            let target = session.unwrap_or(gone);
            if let Some(s) = self.sessions.at_mut(target) {
                crate::desk::dictation::append_dictated(&mut s.meta.unsent, &dictated);
            }
        }
        if let Some(other) = next_cur.filter(|&k| k != gone) {
            self.swap_drafts(kept.then_some(gone), other);
            let unsent = self
                .sessions
                .at(other)
                .map(|s| s.meta.unsent.clone())
                .unwrap_or_default();
            self.composer.pending_line = Some(unsent);
            self.panes.whole = false;
            self.reset_review_draft();
            self.drawer.writing = None;
            self.current = Some(other);
            self.mark_session_seen(other);
            self.refresh_git(other);
            self.look(other);
            if self.sessions.at(other).is_some_and(|s| {
                !s.recorded
                    && (s.state == State::Closed
                        || (s.items.is_empty() && matches!(s.state, State::Broken(_))))
            }) {
                self.read_record(other);
            }
        } else {
            if kept {
                let draft = std::mem::take(&mut self.composer.draft);
                if !draft.is_empty() {
                    self.composer.drafts.insert(gone, draft);
                }
            } else {
                self.composer.draft = crate::desk::mention::Draft::default();
            }
            self.composer.dismissed_offers = None;
            self.composer.noting = None;
            self.composer.previewing_chip = None;
            self.composer.viewing_attached = None;
            self.composer.pending_line = Some(String::new());
            self.panes.whole = false;
            self.reset_review_draft();
            self.drawer.writing = None;
            self.current = None;
        }
    }

    /// Header bar for one split pane (`ph` / `ph--focus` in `SplitSideChat`).
    #[allow(
        clippy::too_many_arguments,
        reason = "split pane header takes session, focus state, left inset, pane width, right column visibility, window, and context"
    )]
    fn split_pane_header(
        &self,
        s: &Session,
        focused: bool,
        (left_inset, is_leftmost): (f32, bool),
        header_width: f32,
        right_shown: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let border_bottom = if focused {
            theme::role(ColorRole::BorderInteractive)
        } else {
            theme::role(ColorRole::BorderSubtle01)
        };
        let mut bar = draggable()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(TOPBAR))
            .pl(px(left_inset))
            .pr(px(8.))
            .bg(theme::role(ColorRole::Background))
            .border_b_1()
            .border_color(border_bottom);
        if focused {
            bar = bar.shadow(vec![
                BoxShadow::new(px(0.), px(-1.), theme::role(ColorRole::BorderInteractive)).inset(),
            ]);
        }
        if is_leftmost && !self.left_shown {
            bar = bar.child(Self::sidebar_folded(cx));
        }
        let narrow_head = header_width < 460.;
        let narrow_box = header_width < 560.;
        let terminal_open = self.terminal_shown();
        bar.child(
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .items_center()
                .when(!focused, |d| d.opacity(0.85))
                .child(self.chat_header_for(
                    "split-chat-head",
                    s,
                    narrow_head,
                    focused,
                    window,
                    cx,
                )),
        )
        .when(focused, |d| {
            let least = super::topbar::COMMAND_BOX_LEAST;
            d.child(
                div()
                    .flex()
                    .items_center()
                    .map(|c| {
                        if narrow_box {
                            c.flex_none().w(px(least))
                        } else {
                            c.flex_shrink(1000.).flex_basis(px(280.)).min_w(px(least))
                        }
                    })
                    .child(self.command_box(cx)),
            )
        })
        .when(
            focused && !right_shown && !self.is_read_only_host(s.host),
            |d| {
                d.child(
                    Button::new(
                        "split-toggle-drawer",
                        crate::keys::hint(cx, &crate::tr("Terminal"), "drawer"),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Terminal)
                    .icon_only(true)
                    .selected(terminal_open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_drawer(window, cx))),
                )
            },
        )
        .when(focused && !right_shown, |d| {
            d.child(
                Button::new(
                    "split-toggle-aside",
                    crate::keys::hint(
                        cx,
                        &crate::tr("Show or hide the right column"),
                        "right_column",
                    ),
                )
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon(CarbonIcon::RightPanelOpen)
                .icon_only(true)
                .selected(right_shown)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_aside(window, cx))),
            )
        })
        .child(
            Button::new(
                SharedString::from(format!("close-split-{}", s.key)),
                crate::tr("Close pane"),
            )
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .icon(CarbonIcon::Close)
            .icon_only(true)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_split(focused, window, cx);
            })),
        )
    }

    /// Unfocused split pane: scrollable conversation + click-to-focus composer.
    #[allow(
        clippy::too_many_arguments,
        reason = "unfocused split pane takes font faces, session, left inset, pane width, right column visibility, window, and context"
    )]
    fn split_other_pane(
        &self,
        faces: &Faces,
        s: &Session,
        left_pos: (f32, bool),
        pane_width: f32,
        right_shown: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let is_guest = self.is_read_only_host(s.host);
        let col = self.settings.width.column(pane_width);
        let lines = self.session_lines(s);
        let mut items = div().flex().flex_col().w_full();
        if lines.is_empty() {
            items = items.child(
                div()
                    .w(px(col))
                    .self_center()
                    .py(px(64.))
                    .text_center()
                    .type_style(TypeStyle::Body01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(crate::tr(if is_guest {
                        "Read only"
                    } else {
                        "Click to write in this thread"
                    })),
            );
        } else {
            for (ix, line) in lines.iter().enumerate() {
                let before = ix.checked_sub(1).and_then(|p| lines.get(p));
                let last = ix + 1 == lines.len();
                items = items.child(self.render_line(faces, s, line, before, last, col, None, cx));
            }
        }
        let agent_name = self.short_name_of(&s.meta.agent);
        let shut = self.session_shut(s);
        let draft = if is_guest {
            crate::tr("Read-only · suggesting a message is coming later").to_string()
        } else if self.worktree_removed(s) {
            crate::tr("Read only · its worktree was removed").to_string()
        } else if let Some(up) = s.parent {
            let parent = self
                .sessions
                .at(up)
                .map(|p| ui::fit(&p.meta.title, 40))
                .unwrap_or_default();
            crate::tr_with(
                "A subagent of “%{parent}”: it answers to it.",
                &[("parent", &parent)],
            )
            .to_string()
        } else if s.meta.flags.archived {
            crate::tr("Archived. Restore it to write in it again.").to_string()
        } else if s.meta.unsent.trim().is_empty() {
            crate::tr_with("Reply to %{name}…", &[("name", &agent_name)]).to_string()
        } else {
            s.meta.unsent.clone()
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_hidden()
            .child(self.split_pane_header(s, false, left_pos, pane_width, right_shown, window, cx))
            .child(
                div()
                    .id("split-other-scroll")
                    .flex()
                    .flex_col()
                    .items_center()
                    .flex_1()
                    .min_h(px(0.))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.focus_split_other(window, cx);
                    }))
                    .child(items)
                    .overflow_y_scrollbar(),
            )
            .child(
                div().flex().justify_center().px(px(24.)).pb(px(16.)).child(
                    div()
                        .id("split-other-composer")
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .w(px(col))
                        .min_h(px(44.))
                        .px(px(12.))
                        .py(px(10.))
                        .bg(theme::role(ColorRole::Field01))
                        .border_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .when(!shut, gpui::Styled::cursor_text)
                        .when(shut, gpui::Styled::cursor_pointer)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.focus_split_other(window, cx);
                        }))
                        .child(ui::mark(faces, &self.mark_of(&s.meta.agent), 16.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .type_style(TypeStyle::BodyCompact01)
                                .text_color(if shut {
                                    theme::role(ColorRole::TextDisabled)
                                } else if s.meta.unsent.trim().is_empty() {
                                    theme::role(ColorRole::TextPlaceholder)
                                } else {
                                    theme::role(ColorRole::TextPrimary)
                                })
                                .child(draft),
                        ),
                ),
            )
    }

    /// Middle area when `self.split` is active: either two full panes side by
    /// side, or the focused pane alone while `right_shown` collapses `other`
    /// into `split_rail`.
    #[allow(
        clippy::too_many_arguments,
        reason = "layout inputs computed once in Desk::render"
    )]
    pub(crate) fn split_middle(
        &self,
        faces: &Faces,
        lights: f32,
        left_beside: bool,
        pane_width: f32,
        right_beside: bool,
        right_shown: bool,
        cell: Grid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let sp = self.split?;
        let cur = self.session()?;
        let cur_guest = self.is_read_only_host(cur.host);
        let other = self.sessions.at(sp.other)?;
        let first_inset = if left_beside { 16. } else { lights };
        if right_beside {
            let col = self.settings.width.column(pane_width);
            return Some(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .overflow_hidden()
                    .border_r_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .child(self.split_pane_header(
                        cur,
                        true,
                        (first_inset, true),
                        pane_width,
                        right_shown,
                        window,
                        cx,
                    ))
                    .children(self.thread_banners(faces, cx))
                    .children(
                        cur_guest
                            .then(|| self.guest_thread_header(faces, col))
                            .flatten(),
                    )
                    .child(self.thread(faces, col, window, cx))
                    .child(self.composer(faces, col, window, cx))
                    .children(self.drawer(faces, cell, window, cx)),
            );
        }
        let half = ((pane_width - 1.) / 2.).max(240.);
        let col = self.settings.width.column(half);
        let focused_pos = if sp.other_left {
            (16., false)
        } else {
            (first_inset, true)
        };
        let other_pos = if sp.other_left {
            (first_inset, true)
        } else {
            (16., false)
        };
        let focused_pane = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_hidden()
            .when(!sp.other_left, |d| {
                d.border_r_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
            })
            .child(self.split_pane_header(cur, true, focused_pos, half, right_shown, window, cx))
            .children(self.thread_banners(faces, cx))
            .children(
                cur_guest
                    .then(|| self.guest_thread_header(faces, col))
                    .flatten(),
            )
            .child(self.thread(faces, col, window, cx))
            .child(self.composer(faces, col, window, cx))
            .children(self.drawer(faces, cell, window, cx));
        let other_pane = self
            .split_other_pane(faces, other, other_pos, half, right_shown, window, cx)
            .when(sp.other_left, |d| {
                d.border_r_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
            });
        Some(
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .overflow_hidden()
                .children(if sp.other_left {
                    vec![other_pane, focused_pane]
                } else {
                    vec![focused_pane, other_pane]
                }),
        )
    }

    /// `40px` collapsed rail (`SplitSideChat` `.rail`) shown on the far right
    /// while `panes.right` is open over a split view.
    pub(crate) fn split_rail(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        let sp = self.split?;
        let other = self.sessions.at(sp.other)?;
        let project = self.project_name(&Place::project_of(other));
        let st = lists::status(other);
        let st_word = st.map_or_else(|| crate::tr("Done"), |s| crate::tr(s.word()));
        let tip = format!(
            "{} · {} · {} — {}",
            other.shown_title(),
            project,
            st_word,
            crate::tr("Click to expand")
        );
        let status_mark = match &other.state {
            State::Working | State::Opening => Spin::new("rail-spin").size(14.).into_any_element(),
            State::Broken(_) => Icon::carbon(CarbonIcon::ErrorFilled)
                .size(IconSize::S16)
                .color(theme::role(ColorRole::SupportError))
                .into_any_element(),
            _ if other.asks() => Icon::carbon(CarbonIcon::WarningAltFilled)
                .size(IconSize::S16)
                .color(theme::role(ColorRole::SupportWarning))
                .into_any_element(),
            _ => Icon::carbon(CarbonIcon::CheckmarkFilled)
                .size(IconSize::S16)
                .color(theme::role(ColorRole::IconSecondary))
                .into_any_element(),
        };
        Some(
            div()
                .id("split-rail")
                .flex()
                .flex_col()
                .flex_none()
                .items_center()
                .w(px(40.))
                .h_full()
                .bg(theme::role(ColorRole::Layer01))
                .border_l_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .cursor_pointer()
                .tooltip(ui::tip(tip.clone()))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.panes.right = false;
                    this.focus_split_other(window, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w_full()
                        .h(px(TOPBAR))
                        .border_b_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .child(
                            Button::new("rail-expand", tip)
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::ChevronLeft)
                                .icon_only(true)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.panes.right = false;
                                    this.focus_split_other(window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_hidden()
                        .items_center()
                        .gap(px(10.))
                        .pt(px(12.))
                        .pb(px(12.))
                        .child(status_mark)
                        .child(ui::mark(
                            crate::fonts::faces(cx),
                            &self.mark_of(&other.meta.agent),
                            16.,
                        ))
                        .child(ProjectMonogram::new(project.clone()).size(IdentitySize::Xs))
                        .child(vertical_rail_text(
                            other.shown_title(),
                            18,
                            14.,
                            theme::role(ColorRole::TextPrimary),
                        ))
                        .child(
                            div()
                                .w(px(16.))
                                .h(px(1.))
                                .flex_none()
                                .bg(theme::role(ColorRole::BorderSubtle01)),
                        )
                        .child(vertical_rail_text(
                            &format!("{project} · {st_word}"),
                            12,
                            12.,
                            theme::role(ColorRole::TextHelper),
                        )),
                ),
        )
    }
}

fn vertical_rail_text(text: &str, max_chars: usize, size: f32, ink: gpui::Hsla) -> Div {
    let mut col = div()
        .flex()
        .flex_col()
        .items_center()
        .text_size(px(size))
        .line_height(px(size + 2.))
        .text_color(ink);
    for slot in rail_glyphs(text, max_chars) {
        col = match slot {
            Some(ch) => col.child(SharedString::from(ch.to_string())),
            None => col.child(div().h(px(5.)).flex_none()),
        };
    }
    col
}

fn rail_glyphs(text: &str, max_chars: usize) -> Vec<Option<char>> {
    let mut out = Vec::new();
    let mut prev_space = true;
    for ch in text.trim().chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(None);
                prev_space = true;
            }
            continue;
        }
        prev_space = false;
        if out.len() >= max_chars {
            if out.last() == Some(&None) {
                out.pop();
            }
            out.push(Some('…'));
            break;
        }
        out.push(Some(ch));
    }
    if out.last() == Some(&None) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Split, rail_glyphs};

    #[test]
    fn rail_glyphs_compact_whitespace_and_append_ellipsis_at_cap() {
        assert_eq!(
            rail_glyphs("Rate  limiter", 6),
            vec![
                Some('R'),
                Some('a'),
                Some('t'),
                Some('e'),
                None,
                Some('l'),
                Some('…')
            ]
        );
    }

    #[test]
    fn focusing_the_other_pane_twice_puts_both_back() {
        let sp = Split {
            other: 2,
            other_left: true,
        };
        let once = sp.swapped(1);
        assert_eq!((once.other, once.other_left), (1, false));
        let twice = once.swapped(2);
        assert_eq!((twice.other, twice.other_left), (2, true));
    }

    #[test]
    fn a_split_pane_archived_closes_and_the_one_shown_gone_shows_the_other() {
        let sp = Some(Split {
            other: 2,
            other_left: false,
        });
        assert!(matches!(Split::without(sp, Some(1), 2), (None, Some(1))));
        assert!(matches!(Split::without(sp, Some(1), 1), (None, Some(2))));
        let (kept, shown) = Split::without(sp, Some(1), 9);
        assert_eq!((kept.map(|s| s.other), shown), (Some(2), Some(1)));
    }
}
