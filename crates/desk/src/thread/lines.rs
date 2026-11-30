//! The thread as gpui-kit's `MessageScroller`, a list drawn only where it is
//! seen: a session of a thousand items lays out the few on screen. The
//! list is kept in step with the session's rows, measured again only from
//! the first that changed, and follows its foot while it is read there. Over it, find (⌘F), which brings a row into view, opening what folds
//! it away; ⌃⇧↑ and ⌃⇧↓ go from one thing you said to the next.

use std::collections::HashSet;

use agent_client_protocol::v1::schema::ToolCallStatus;
use gpui::{
    AnyElement, App, Context, Div, Entity, SharedString, StyleRefinement, Window, div, prelude::*,
    px,
};

use gpui::component::{
    input::{InputEvent, InputState},
    message_scroller::{MessageScroller, MessageScrollerState},
};
use u0ui::{
    components::button::{Button as CarbonButton, ButtonSize, ButtonVariant},
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::{
        Spin,
        timeline::{
            DividerKind, FindTexts, MinimapKind, MinimapMark, ScrollToEndButton, ThreadFindBar,
            TimelineDivider, TimelineMinimap,
        },
    },
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::thread::{TranscriptViewSwitch, TranscriptViewSwitchTexts},
};

use super::fold::{self, Line, WorkGroup};
use crate::{
    desk::Desk,
    fonts,
    session::{Item, Session, State},
    settings::View,
    theme, ui,
};

fn view_id(view: View) -> &'static str {
    match view {
        View::Zen => "zen",
        View::Quiet => "quiet",
        View::Normal => "normal",
        View::Thinking => "thinking",
        View::Verbose => "verbose",
    }
}

fn view_from_id(id: &str) -> View {
    match id {
        "zen" => View::Zen,
        "quiet" => View::Quiet,
        "thinking" => View::Thinking,
        "verbose" => View::Verbose,
        _ => View::Normal,
    }
}

/// Find over the thread (⌘F): whether it is open, its line, and which of
/// what it found is on screen.
pub struct Find {
    pub open: bool,
    pub input: Entity<InputState>,
    pub at: usize,
}

impl Find {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
            InputEvent::Change => {
                this.find.at = 0;
                if this.find.open {
                    let output_open = this.panes.right
                        && matches!(this.surface(), Some(crate::aside::Surface::Output(_)));
                    if output_open {
                        if let Some(crate::aside::Surface::Output(id)) = this.surface()
                            && let Some(s) = this.session()
                        {
                            let q = this.find.input.read(cx).value().trim().to_lowercase();
                            if !q.is_empty() {
                                let full = Desk::tool_output_text(s, &id);
                                if let Some((first, _)) = crate::thread::output::lines(&full)
                                    .into_iter()
                                    .enumerate()
                                    .find(|(_, l)| l.text.to_lowercase().contains(&q))
                                {
                                    this.output_scroll
                                        .scroll_to_item(first, gpui::ScrollStrategy::Center);
                                }
                            }
                        }
                        cx.notify();
                    } else if let Some(&first) = this.find_hits(cx).first() {
                        this.reveal_item(first, cx);
                    } else {
                        cx.notify();
                    }
                } else {
                    cx.notify();
                }
            }
            // In Surface::Output, the plain Input emits PressEnter; ThreadFindBar
            // handles Enter / Shift+Enter itself via on_next / on_previous.
            InputEvent::PressEnter { shift, .. } => {
                let output_open = this.panes.right
                    && matches!(this.surface(), Some(crate::aside::Surface::Output(_)));
                if output_open {
                    this.find_next(*shift, cx);
                }
            }
            _ => {}
        })
        .detach();
        Self {
            open: false,
            input,
            at: 0,
        }
    }
}

impl Desk {
    /// The lines of `s` projected for `self.settings.view`; empty for a draft.
    pub(super) fn session_lines(&self, s: &Session) -> Vec<Line> {
        fold::project(s, &self.expanded, self.settings.view)
    }

    /// The lines of the session on screen, now; none for a draft not begun.
    fn lines_now(&self) -> (Vec<Line>, Vec<u64>) {
        let Some(s) = self.session() else {
            return (Vec::new(), Vec::new());
        };
        let place = crate::desk::Place::project_of(s);
        let streaming = self.settings_in(Some(&place)).streaming;
        let view = self.settings.view;
        let telling = self
            .telling
            .filter(|(k, _, _)| *k == s.key)
            .map(|(_, req, rev)| (req, rev));
        let resuming_task = self
            .tasks_on(s.host)
            .and_then(|r| r.as_ref().ok())
            .and_then(|list| {
                list.iter().find_map(|t| {
                    (t.same
                        && t.session == s.meta.id
                        && t.prompt == "Continue"
                        && matches!(t.schedule, crate::tasks::Schedule::Once(_))
                        && t.next.is_some())
                    .then_some((t.id, t.next))
                })
            });
        let lines = self.session_lines(s);
        let stamps = lines
            .iter()
            .map(|l| {
                line_stamp(
                    s,
                    l,
                    &self.expanded,
                    view,
                    streaming,
                    telling,
                    resuming_task,
                )
            })
            .collect();
        (lines, stamps)
    }

    /// Bring the list in step with the session on screen: another session
    /// starts it afresh; in the same one, what follows the first line that
    /// changed is measured again, and surviving rows whose underlying item
    /// mutated in place are remeasured without disturbing the scroll anchor.
    pub(crate) fn sync_lines(&mut self, cx: &mut App) {
        let (lines, stamps) = self.lines_now();
        let (old, now) = (self.lines.len(), lines.len());
        if self.lines_of == self.current {
            let same = self
                .lines
                .iter()
                .zip(&lines)
                .take_while(|(a, b)| a == b)
                .count();
            let mutated = changed_stamps(&self.line_stamps, &stamps, same);
            if same < old || same < now {
                self.list
                    .update(cx, |l, cx| l.splice(same..old, now - same, cx));
            }
            if !mutated.is_empty() {
                self.list.update(cx, |l, cx| {
                    for ix in mutated {
                        l.remeasure_items(ix..ix + 1, cx);
                    }
                });
            }
        } else {
            self.lines_of = self.current;
            self.list.update(cx, |l, cx| l.reset(now, cx));
        }
        self.lines = lines;
        self.line_stamps = stamps;
        if let Some(item) = self.reveal.take()
            && let Some(ix) = self.lines.iter().position(|l| match l {
                Line::Item(i) => *i == item,
                Line::Work(w) => w.steps.contains(&item) || w.children.contains(&item),
                _ => false,
            })
        {
            self.list.update(cx, |l, cx| l.scroll_to_item(ix, cx));
        }
    }

    /// Go to the foot of the thread, and follow it.
    pub fn to_bottom(&self, cx: &mut App) {
        self.list.update(cx, MessageScrollerState::scroll_to_end);
    }

    /// Bring the item `item` into view, opening the folds it is in.
    pub fn reveal_item(&mut self, item: usize, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let key = s.key;
        let lines = self.session_lines(s);
        let extra = match s.items.get(item) {
            Some(Item::Tool(t)) => Some(super::tool_key(key, t)),
            Some(Item::Thought { .. }) => Some(format!("{key}-{item}")),
            _ => None,
        };
        for line in lines {
            if let Line::Work(w) = line
                && (w.steps.contains(&item) || w.children.contains(&item))
            {
                self.expanded.insert(fold::turn_key(key, w.from));
                if let Some(k) = extra.as_ref() {
                    self.expanded.insert(k.clone());
                }
            }
        }
        self.reveal = Some(item);
        cx.notify();
    }

    /// Bring into view what you said next (`ahead`) or before, from the
    /// line at the top of the thread.
    pub fn step_turn(&mut self, ahead: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let top = self.list.read(cx).logical_scroll_top().item_ix;
        let at = (self.lines.iter().take(top + 1).rev()).find_map(|l| match l {
            Line::Item(i) | Line::Work(WorkGroup { from: i, .. }) => Some(*i),
            _ => None,
        });
        let yours = |i: &usize| matches!(s.items.get(*i), Some(Item::You(_)));
        let to = if ahead {
            (at.map_or(0, |a| a + 1)..s.items.len()).find(yours)
        } else {
            (0..at.unwrap_or(0)).rev().find(yours)
        };
        if let Some(to) = to {
            self.reveal_item(to, cx);
        }
    }

    /// The thread as a list, with `.find-float`, right-edge `TimelineMinimap`,
    /// and centered `ScrollToEndButton`.
    pub(crate) fn thread_list(&self, column: f32, cx: &mut Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let list = MessageScroller::new("thread", self.list.clone(), move |ix, window, cx| {
            this.update(cx, |desk, cx| desk.line(ix, column, window, cx))
                .unwrap_or_else(|_| div().into_any_element())
        })
        .with_list_style(StyleRefinement::default().p_0())
        .with_row_style(StyleRefinement::default().p_0())
        .jump_button(false)
        .size_full();
        let output_open =
            self.panes.right && matches!(self.surface(), Some(crate::aside::Surface::Output(_)));
        let scrolled_up = self.list.read(cx).is_scrolled_up();
        let jump_button = scrolled_up.then(|| {
            let unread = self
                .session()
                .and_then(|s| s.seen.map(|n| s.items.len().saturating_sub(n)))
                .unwrap_or(0);
            let desk = cx.entity();
            div()
                .absolute()
                .bottom(px(12.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    ScrollToEndButton::new("thread-to-end", unread)
                        .idle_label(crate::tr("Jump to latest"))
                        .on_click(move |_, cx| {
                            desk.update(cx, |this, cx| this.to_bottom(cx));
                        }),
                )
        });
        let minimap = self.minimap(cx);
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .children(self.family_tabs(cx))
            .children((self.find.open && !output_open).then(|| self.find_float(column, cx)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(list)
                    .children(minimap)
                    .children(jump_button),
            )
    }

    fn minimap(&self, cx: &mut Context<Self>) -> Option<Div> {
        let s = self.session()?;
        if s.items.is_empty() {
            return None;
        }
        let hits: HashSet<usize> = if self.find.open {
            self.find_hits(cx).into_iter().collect()
        } else {
            HashSet::new()
        };
        let total = s.items.len().max(1) as f32;
        let mut marks = Vec::new();
        let mut target_items = Vec::new();
        for (idx, item) in s.items.iter().enumerate() {
            let kind = if hits.contains(&idx) {
                Some((MinimapKind::Find, crate::tr("Find match")))
            } else {
                match item {
                    Item::You(_) => Some((MinimapKind::User, crate::tr("You"))),
                    Item::Asked(a) if a.chosen.is_none() => {
                        Some((MinimapKind::Approval, SharedString::from(a.title.clone())))
                    }
                    Item::Elicited(e) if e.answered.is_none() => {
                        Some((MinimapKind::Approval, SharedString::from(e.message.clone())))
                    }
                    Item::Note { trouble: true, .. } => {
                        Some((MinimapKind::Error, crate::tr("Error")))
                    }
                    Item::Tool(t) if t.call.status == ToolCallStatus::Failed => {
                        Some((MinimapKind::Error, SharedString::from(t.call.title.clone())))
                    }
                    _ => None,
                }
            };
            if let Some((k, label)) = kind {
                marks.push(MinimapMark::new((idx as f32) / total, k, label));
                target_items.push(idx);
            }
        }
        if marks.is_empty() {
            return None;
        }
        let scroller = self.list.read(cx);
        let lines_total = self.lines.len().max(1) as f32;
        let top = (scroller.logical_scroll_top().item_ix as f32 / lines_total).clamp(0., 0.9);
        let end = (top + (5. / lines_total).max(0.12_f32)).min(1.);
        let desk = cx.entity();
        Some(
            div().absolute().right(px(8.)).top(px(62.)).child(
                TimelineMinimap::new(SharedString::from(format!("minimap-{}", s.key)), marks)
                    .viewport(top, end)
                    .on_jump(move |mark_ix, _, cx| {
                        if let Some(&item_ix) = target_items.get(mark_ix) {
                            desk.update(cx, |this, cx| this.reveal_item(item_ix, cx));
                        }
                    }),
            ),
        )
    }

    /// Tabs over the thread: the session's, and one for each subagent you
    /// opened, or at work or waiting on you. A subagent's tab stays till ×
    /// closes it, its work going on (the right column brings it back).
    /// Past the thread's width the tabs scroll sideways. None once no
    /// subagent has a tab.
    fn family_tabs(&self, cx: &mut Context<Self>) -> Option<Div> {
        let s = self.session()?;
        let family = s.parent.unwrap_or(s.key);
        let parent = self.sessions.at(family)?;
        let kids: Vec<&crate::session::Session> = self
            .sessions
            .all
            .iter()
            .filter(|c| c.parent == Some(family))
            .filter(|c| {
                c.key == s.key
                    || (self.tabs.get(&c.key).copied())
                        .unwrap_or(c.sub.working() || c.sub.needs_you)
            })
            .collect();
        if kids.is_empty() {
            return None;
        }
        let tab = |key: u64, mark: Div, title: &str, closable: bool, cx: &mut Context<Self>| {
            let selected = key == s.key;
            let group = SharedString::from(format!("family-{key}"));
            div()
                .id(SharedString::from(format!("family-tab-{key}")))
                .group(group.clone())
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(32.))
                .max_w(px(220.))
                .pl(px(12.))
                .pr(px(if closable { 2. } else { 12. }))
                .cursor_pointer()
                .border_b_2()
                .border_color(theme::role(if selected {
                    ColorRole::BorderInteractive
                } else {
                    ColorRole::BorderSubtle01
                }))
                .when(selected, |d| {
                    d.bg(theme::role(ColorRole::Layer01))
                        .text_color(theme::role(ColorRole::TextPrimary))
                })
                .when(!selected, |d| {
                    d.text_color(theme::role(ColorRole::TextSecondary))
                        .hover(|st| {
                            st.bg(theme::role(ColorRole::LayerHover01))
                                .text_color(theme::role(ColorRole::TextPrimary))
                        })
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.show(key, window, cx);
                }))
                .child(mark)
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .type_style(TypeStyle::BodyCompact01)
                        .child(title.to_owned()),
                )
                .when(closable, |d| {
                    d.child(
                        div()
                            .invisible()
                            .group_hover(group, gpui::Styled::visible)
                            .when(selected, gpui::Styled::visible)
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!("family-x-{key}")),
                                    crate::tr("Hide this tab; it goes on"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::Close)
                                .icon_only(true)
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.tabs.insert(key, false);
                                        if this.current == Some(key) {
                                            this.show(family, window, cx);
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                })
        };
        let mut bar = div()
            .flex()
            .items_center()
            .gap(px(1.))
            .overflow_x_hidden()
            .child(tab(
                parent.key,
                div().child(
                    CarbonGlyph::carbon(CarbonIcon::List)
                        .size_length(px(14.))
                        .color(theme::role(ColorRole::IconSecondary)),
                ),
                &parent.meta.title,
                false,
                cx,
            ));
        for c in kids {
            bar = bar.child(tab(
                c.key,
                super::subagent::mark(c),
                &c.meta.title,
                true,
                cx,
            ));
        }
        Some(
            div()
                .flex_none()
                .w_full()
                .min_w(px(0.))
                .px(px(12.))
                .border_b_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(bar),
        )
    }

    /// The line `ix` of the list, in the reading column.
    fn line(
        &self,
        ix: usize,
        column: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.lines_of != self.current {
            return div().into_any_element();
        }
        let faces = fonts::faces(cx).clone();
        let (Some(line), Some(s)) = (self.lines.get(ix), self.session()) else {
            return div().into_any_element();
        };
        let before = ix.checked_sub(1).and_then(|p| self.lines.get(p));
        let last = ix + 1 == self.lines.len();
        self.render_line(&faces, s, line, before, last, column, Some(window), cx)
    }

    /// Render one projected `Line` of `s` in a reading column of `column` px.
    #[allow(
        clippy::too_many_arguments,
        reason = "renders one timeline line for either the active thread or an unfocused split pane"
    )]
    pub(super) fn render_line(
        &self,
        faces: &fonts::Faces,
        s: &Session,
        line: &Line,
        before: Option<&Line>,
        last: bool,
        column: f32,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pane = if window.is_some() { "m" } else { "s" };
        let row_id = SharedString::from(match line {
            Line::Head => format!("tl-{pane}-{}-head", s.key),
            Line::Said(you) => format!("tl-{pane}-{}-said-{you}", s.key),
            Line::Work(w) => format!("tl-{pane}-{}-work-{}", s.key, w.from),
            Line::Item(i) => format!("tl-{pane}-{}-item-{i}", s.key),
            Line::Since => format!("tl-{pane}-{}-since", s.key),
            Line::State => format!("tl-{pane}-{}-state", s.key),
        });
        let gap = match (before, line) {
            (None, _) => 16.,
            (Some(_), Line::Item(i))
                if matches!(s.items.get(*i), Some(Item::You(_) | Item::Told(_))) =>
            {
                24.
            }
            (Some(_), _) => 12.,
        };
        let el: AnyElement = match line {
            Line::Head => self.turn_header(faces, s, cx).into_any_element(),
            Line::Said(you) => self.said_head(faces, s, *you, cx).into_any_element(),
            Line::Work(w) => self.work_log(faces, s, w, cx),
            Line::Item(i) => {
                if let Some(it) = s.items.get(*i) {
                    self.item(faces, s, *i, it, window, cx)
                } else {
                    div().into_any_element()
                }
            }
            Line::Since => {
                let unread = s.seen.map_or(0, |n| s.items.len().saturating_sub(n));
                let label = if unread <= 1 {
                    crate::tr("1 new since you last looked")
                } else {
                    crate::tr_with("%{n} new since you last looked", &[("n", &unread)])
                };
                TimelineDivider::new(DividerKind::Unread, label).into_any_element()
            }
            Line::State => match &s.state {
                // One the agent keeps, of which u0 has no record: the agent
                // says it all again, recorded as it comes.
                State::Opening if s.meta.id.is_some() && s.items.is_empty() => div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .py(px(48.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(Spin::new(SharedString::from(format!(
                                "opening-load-spin-{}",
                                s.key
                            ))))
                            .child(
                                div()
                                    .type_style(TypeStyle::BodyCompact01)
                                    .text_color(theme::role(ColorRole::TextSecondary))
                                    .child(crate::tr("Reading…")),
                            ),
                    )
                    .child(
                        ui::text(
                            faces,
                            crate::tr_with(
                                "u0 has no record of this thread yet, so %{name} sends it again; it shows at once next time.",
                                &[("name", &self.short_name_of(&s.meta.agent))],
                            ),
                        )
                        .max_w(px(480.))
                        .text_center()
                        .text_size(px(crate::style::CAPTION))
                        .text_color(theme::muted()),
                    )
                    .into_any_element(),
                State::Opening => div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_h(px(32.))
                    .child(Spin::new(SharedString::from(format!(
                        "opening-state-spin-{}",
                        s.key
                    ))))
                    .child(
                        div()
                            .type_style(TypeStyle::BodyCompact01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(crate::tr_with(
                                if s.meta.id.is_some() {
                                    "%{name} is opening this thread"
                                } else {
                                    "Starting %{name}"
                                },
                                &[("name", &self.short_name_of(&s.meta.agent))],
                            )),
                    )
                    .into_any_element(),
                State::SignIn => self.sign_in_card(faces, s, cx).into_any_element(),
                State::Broken(why) => self.broken(s, why, cx).into_any_element(),
                _ => div().into_any_element(),
            },
        };
        div()
            .id(row_id)
            .w_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(column))
                    .pt(px(gap))
                    .when(last, |d| d.pb(px(24.)))
                    .child(el),
            )
            .into_any_element()
    }

    /// The items of the session on screen that hold what is looked for.
    pub(crate) fn find_hits(&self, cx: &gpui::App) -> Vec<usize> {
        let query = self.find.input.read(cx).value().trim().to_lowercase();
        let Some(s) = self.session() else {
            return Vec::new();
        };
        if query.is_empty() {
            return Vec::new();
        }
        s.items
            .iter()
            .enumerate()
            .filter(|(_, item)| match item {
                Item::You(t) | Item::Agent(t) | Item::Thought { text: t, .. } => {
                    t.to_lowercase().contains(&query)
                }
                Item::Tool(t) => t.call.title.to_lowercase().contains(&query),
                Item::Note { text, .. } => text.to_lowercase().contains(&query),
                _ => false,
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Go to the next (or, `back`, the one before) item that holds what is
    /// looked for — or, when `Surface::Output` is shown in the right column,
    /// the next matching output line there.
    pub fn find_next(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.panes.right
            && let Some(crate::aside::Surface::Output(id)) = self.surface()
            && let Some(s) = self.session()
        {
            let query = self.find.input.read(cx).value().trim().to_lowercase();
            if query.is_empty() {
                return;
            }
            let full = Self::tool_output_text(s, &id);
            let hits: Vec<usize> = crate::thread::output::lines(&full)
                .into_iter()
                .enumerate()
                .filter(|(_, l)| l.text.to_lowercase().contains(&query))
                .map(|(i, _)| i)
                .collect();
            if hits.is_empty() {
                return;
            }
            self.find.at = match (self.find.at < hits.len(), back) {
                (false, false) => 0,
                (false, true) => hits.len() - 1,
                (true, false) => (self.find.at + 1) % hits.len(),
                (true, true) => (self.find.at + hits.len() - 1) % hits.len(),
            };
            self.output_scroll
                .scroll_to_item(hits[self.find.at], gpui::ScrollStrategy::Center);
            cx.notify();
            return;
        }
        let hits = self.find_hits(cx);
        if hits.is_empty() {
            return;
        }
        // A new search begins at its first match (or, going back, its last).
        self.find.at = match (self.find.at < hits.len(), back) {
            (false, false) => 0,
            (false, true) => hits.len() - 1,
            (true, false) => (self.find.at + 1) % hits.len(),
            (true, true) => (self.find.at + hits.len() - 1) % hits.len(),
        };
        self.reveal_item(hits[self.find.at], cx);
    }

    /// Open the find bar over the thread, or close it (⌘F).
    pub fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find.open = !self.find.open;
        if self.find.open {
            window.focus(
                &gpui::Focusable::focus_handle(self.find.input.read(cx), cx),
                cx,
            );
        } else if self.has_writable_composer() {
            window.focus(
                &gpui::Focusable::focus_handle(self.composer.input.read(cx), cx),
                cx,
            );
        }
        cx.notify();
    }

    /// Put the composer's selected text into the find bar and open it (⌘E).
    pub fn use_selection_for_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.composer.input.read(cx).selected_value().to_string();
        self.find.open = true;
        if !chosen.is_empty() {
            self.find
                .input
                .update(cx, |i, cx| i.set_value(&chosen, window, cx));
            self.find.at = 0;
        }
        window.focus(
            &gpui::Focusable::focus_handle(self.find.input.read(cx), cx),
            cx,
        );
        cx.notify();
    }

    /// `.find-float`: `TranscriptViewSwitch` on left + `ThreadFindBar` on right.
    fn find_float(&self, column: f32, cx: &mut Context<Self>) -> Div {
        let hits = self.find_hits(cx);
        let current = if hits.is_empty() {
            0
        } else {
            self.find.at.min(hits.len() - 1) + 1
        };
        let query = self.find.input.read(cx).value().clone();
        let desk_view = cx.entity();
        let switch = TranscriptViewSwitch::new("transcript-view")
            .views([
                ("zen", crate::tr("Answers only")),
                ("quiet", crate::tr("Calls that went wrong")),
                ("normal", crate::tr("Normal")),
                ("thinking", crate::tr("Thinking")),
                ("verbose", crate::tr("Verbose")),
            ])
            .value(view_id(self.settings.view))
            .global_shortcut(false)
            .texts(TranscriptViewSwitchTexts {
                label: crate::tr("Transcript view (Control+O cycles)"),
                keys: ("\u{2303}".into(), "O".into()),
                cycle: crate::tr("cycle"),
            })
            .on_value_change(move |id, _, cx| {
                let next = view_from_id(id.as_ref());
                desk_view.update(cx, |this, cx| this.set_view(next, cx));
            });

        let (desk_prev, desk_next, desk_close) = (cx.entity(), cx.entity(), cx.entity());
        let bar = ThreadFindBar::new("thread-find", query)
            .input(&self.find.input)
            .matches(current, hits.len())
            .texts(FindTexts {
                placeholder: crate::tr("Find in thread"),
                count: std::rc::Rc::new(|c, t| {
                    crate::tr_with("%{n} of %{all}", &[("n", &c), ("all", &t)])
                }),
                none: crate::tr("No results"),
                previous: crate::tr("Previous match (⇧↵)"),
                next: crate::tr("Next match (↵)"),
                close: crate::tr("Close (Esc)"),
            })
            .on_previous(move |_, cx| {
                desk_prev.update(cx, |this, cx| this.find_next(true, cx));
            })
            .on_next(move |_, cx| {
                desk_next.update(cx, |this, cx| this.find_next(false, cx));
            })
            .on_close(move |window, cx| {
                desk_close.update(cx, |this, cx| this.toggle_find(window, cx));
            });

        div().flex().justify_center().pt(px(8.)).pb(px(4.)).child(
            div()
                .w(px(column))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(switch)
                .child(bar),
        )
    }
}

/// Indices within `0..limit` whose content stamp changed while their `Line`
/// variant and item index stayed equal.
fn changed_stamps(old: &[u64], now: &[u64], limit: usize) -> Vec<usize> {
    let cap = limit.min(old.len()).min(now.len());
    (0..cap).filter(|&ix| old[ix] != now[ix]).collect()
}

fn state_stamp(state: &State, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash as _;
    match state {
        State::Idle => 0u8.hash(h),
        State::Opening => 1u8.hash(h),
        State::Working => 2u8.hash(h),
        State::SignIn => 3u8.hash(h),
        State::Closed => 4u8.hash(h),
        State::Broken(why) => {
            5u8.hash(h);
            why.hash(h);
        }
        State::Draft => 6u8.hash(h),
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "hashes deterministic row state across streaming, permission tell editor, and resume tasks"
)]
fn item_stamp(
    s: &Session,
    ix: usize,
    item: &Item,
    streaming: bool,
    telling: Option<(u64, bool)>,
    resuming_task: Option<(u64, Option<u64>)>,
    h: &mut impl std::hash::Hasher,
) {
    use std::hash::Hash as _;
    match item {
        Item::You(text) => {
            0u8.hash(h);
            text.hash(h);
            let mut k = ix + 1;
            while let Some(next) = s.items.get(k) {
                match next {
                    Item::File { name, uri } => {
                        name.hash(h);
                        uri.hash(h);
                    }
                    Item::Image { yours: true, .. } => {}
                    _ => break,
                }
                k += 1;
            }
        }
        Item::Agent(text) => {
            1u8.hash(h);
            let hold = !streaming && ix + 1 == s.items.len() && matches!(s.state, State::Working);
            hold.hash(h);
            text.hash(h);
        }
        Item::Thought { text, secs } => {
            2u8.hash(h);
            text.hash(h);
            secs.hash(h);
        }
        Item::Tool(tool) => {
            3u8.hash(h);
            tool.call.tool_call_id.0.hash(h);
            tool.call.title.hash(h);
            std::mem::discriminant(&tool.call.status).hash(h);
            tool.call.content.len().hash(h);
            for c in &tool.call.content {
                format!("{c:?}").len().hash(h);
            }
            tool.took.map(|d| d.as_secs()).hash(h);
        }
        Item::Asked(asked) => {
            4u8.hash(h);
            asked.id.hash(h);
            asked.chosen.as_ref().map(|(n, _)| n).hash(h);
            asked.noted.hash(h);
            telling.filter(|(req, _)| *req == asked.id).hash(h);
        }
        Item::Elicited(elicit) => {
            5u8.hash(h);
            elicit.id.hash(h);
            elicit.answered.hash(h);
        }
        Item::Plan(plan) => {
            6u8.hash(h);
            plan.entries.len().hash(h);
            for e in &plan.entries {
                e.content.hash(h);
                std::mem::discriminant(&e.status).hash(h);
            }
            let latest = !s
                .items
                .get(ix + 1..)
                .unwrap_or(&[])
                .iter()
                .any(|x| matches!(x, Item::Plan(_) | Item::You(_)));
            let resting = matches!(s.state, State::Idle | State::Closed);
            latest.hash(h);
            resting.hash(h);
            crate::desk::lists::out_of_planning(s).is_some().hash(h);
        }
        Item::Note { text, trouble } => {
            7u8.hash(h);
            text.hash(h);
            trouble.hash(h);
            if *trouble {
                let latest = !s
                    .items
                    .get(ix..)
                    .unwrap_or(&[])
                    .iter()
                    .any(|x| matches!(x, Item::You(_)));
                latest.hash(h);
                resuming_task.hash(h);
            }
        }
        Item::Image { image, yours } => {
            8u8.hash(h);
            image.bytes.len().hash(h);
            yours.hash(h);
        }
        Item::File { name, uri } => {
            9u8.hash(h);
            name.hash(h);
            uri.hash(h);
        }
        Item::Child {
            id,
            title,
            role,
            task,
            answer,
        } => {
            10u8.hash(h);
            id.0.hash(h);
            title.hash(h);
            role.hash(h);
            task.hash(h);
            answer.hash(h);
        }
        Item::Told(text) => {
            11u8.hash(h);
            text.hash(h);
        }
        Item::Compacted {
            before,
            after,
            summary,
        } => {
            12u8.hash(h);
            before.hash(h);
            after.hash(h);
            summary.hash(h);
        }
        Item::Ended { reason, secs } => {
            13u8.hash(h);
            std::mem::discriminant(reason).hash(h);
            secs.hash(h);
            if let Some(turn_ix) = s.turn_of(ix)
                && let Some(turn) = s.turns.get(turn_ix)
            {
                turn.before.hash(h);
                turn.after.hash(h);
                turn.diff.as_ref().map(Vec::len).hash(h);
                turn.checkpoint_error.hash(h);
            }
        }
    }
}

/// Deterministic content fingerprint for one projected `Line` of `s` so
/// in-place item mutations invalidate cached row heights without polling clocks.
#[allow(
    clippy::too_many_arguments,
    reason = "forwards view, streaming, tell-editor, and resume-task state into item_stamp"
)]
fn line_stamp(
    s: &Session,
    line: &Line,
    expanded: &HashSet<String>,
    view: View,
    streaming: bool,
    telling: Option<(u64, bool)>,
    resuming_task: Option<(u64, Option<u64>)>,
) -> u64 {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    let mut h = DefaultHasher::new();
    std::mem::discriminant(&view).hash(&mut h);
    match line {
        Line::Head => {
            0u8.hash(&mut h);
            s.setup.hash(&mut h);
            s.holding.len().hash(&mut h);
            s.meta.worktree.as_ref().map(|w| &w.branch).hash(&mut h);
            s.handoff_agent().hash(&mut h);
            state_stamp(&s.state, &mut h);
        }
        Line::Said(you) => {
            1u8.hash(&mut h);
            you.hash(&mut h);
            let after = s.items.get(you + 1..).unwrap_or(&[]);
            let end = after
                .iter()
                .position(|x| matches!(x, Item::You(_) | Item::Told(_)))
                .map_or(s.items.len(), |p| you + 1 + p);
            let turn_items = s.items.get(you + 1..end).unwrap_or(&[]);
            let secs = turn_items.iter().find_map(|x| match x {
                Item::Ended { secs, .. } => Some(*secs),
                _ => None,
            });
            let has_answer = turn_items.iter().any(|x| matches!(x, Item::Agent(_)));
            secs.hash(&mut h);
            has_answer.hash(&mut h);
            matches!(s.state, State::Idle | State::Closed).hash(&mut h);
        }
        Line::Work(w) => {
            2u8.hash(&mut h);
            w.from.hash(&mut h);
            w.live.hash(&mut h);
            w.open.hash(&mut h);
            w.secs.hash(&mut h);
            expanded
                .contains(&fold::turn_key(s.key, w.from))
                .hash(&mut h);
            for &idx in &w.steps {
                if let Some(it) = s.items.get(idx) {
                    item_stamp(s, idx, it, streaming, telling, resuming_task, &mut h);
                    if let Item::Tool(t) = it {
                        let tk = super::tool_key(s.key, t);
                        expanded.contains(&tk).hash(&mut h);
                        expanded.contains(&format!("{tk}-all")).hash(&mut h);
                    } else if matches!(it, Item::Thought { .. }) {
                        expanded.contains(&format!("{}-{idx}", s.key)).hash(&mut h);
                    }
                }
            }
            for &idx in &w.children {
                if let Some(it) = s.items.get(idx) {
                    item_stamp(s, idx, it, streaming, telling, resuming_task, &mut h);
                }
            }
            if let Some(&first_child) = w.children.first() {
                expanded
                    .contains(&format!("subbar-open-{}-{first_child}", s.key))
                    .hash(&mut h);
            }
        }
        Line::Item(i) => {
            3u8.hash(&mut h);
            i.hash(&mut h);
            expanded.contains(&format!("{}-{i}", s.key)).hash(&mut h);
            if let Some(it) = s.items.get(*i) {
                item_stamp(s, *i, it, streaming, telling, resuming_task, &mut h);
                if let Item::Tool(t) = it {
                    let tk = super::tool_key(s.key, t);
                    expanded.contains(&tk).hash(&mut h);
                    expanded.contains(&format!("{tk}-all")).hash(&mut h);
                }
            }
        }
        Line::Since => {
            4u8.hash(&mut h);
            s.seen.hash(&mut h);
            s.items.len().hash(&mut h);
        }
        Line::State => {
            5u8.hash(&mut h);
            s.items.is_empty().hash(&mut h);
            state_stamp(&s.state, &mut h);
        }
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_stamps_reports_only_surviving_rows_whose_content_mutated() {
        assert_eq!(
            changed_stamps(&[10, 20, 30], &[10, 20, 30], 3),
            Vec::<usize>::new()
        );
        assert_eq!(changed_stamps(&[10, 20, 30], &[10, 21, 99], 2), vec![1]);
    }

    #[test]
    fn line_stamp_changes_when_streamed_agent_text_or_view_or_fold_mutates() {
        let mut s = Session::new(1, "claude-code", "/tmp".into());
        s.items.push(Item::You("hi".into()));
        s.items.push(Item::Agent("first line".into()));
        s.items.push(Item::Compacted {
            before: Some(1200),
            after: Some(400),
            summary: Some("short summary".into()),
        });
        let mut expanded = HashSet::new();
        let line = Line::Item(1);
        let before = line_stamp(&s, &line, &expanded, View::Thinking, true, None, None);
        s.items[1] = Item::Agent("first line\nsecond line\nthird line".into());
        let after = line_stamp(&s, &line, &expanded, View::Thinking, true, None, None);
        assert_ne!(before, after);
        assert_eq!(
            after,
            line_stamp(&s, &line, &expanded, View::Thinking, true, None, None)
        );
        // View::Thinking -> View::Verbose must invalidate surviving rows.
        assert_ne!(
            after,
            line_stamp(&s, &line, &expanded, View::Verbose, true, None, None)
        );
        // Expanding a Compacted divider summary must invalidate Line::Item(2).
        let compact = Line::Item(2);
        let c_closed = line_stamp(&s, &compact, &expanded, View::Normal, true, None, None);
        expanded.insert("1-2".into());
        assert_ne!(
            c_closed,
            line_stamp(&s, &compact, &expanded, View::Normal, true, None, None)
        );
    }
}
