//! A subagent's status, mark, inline `SubagentBar` / `SubagentRow` cards, and
//! parent-assigned prompt.

use std::rc::Rc;

use gpui::{AnyElement, Context, Div, SharedString, Window, div, prelude::*, px};
use u0ui::t3::timeline::{
    SubagentBar, SubagentRow, SubagentStatus, SubagentStatusDot, SubagentTexts, UserMessage,
};

use crate::{
    desk::Desk,
    fonts::Faces,
    session::{End, Item, Session},
    settings::{SubagentPlace, View},
    ui,
};

/// How the subagent `c` stands, in the design's words for it.
pub(crate) fn status(c: &Session) -> SubagentStatus {
    if c.sub.needs_you {
        SubagentStatus::Waiting
    } else if c.sub.working() {
        SubagentStatus::Running
    } else if matches!(c.state, crate::session::State::Broken(_)) {
        SubagentStatus::Failed
    } else {
        match c.sub.end {
            Some(End::Failed) => SubagentStatus::Failed,
            Some(End::Stopped) => SubagentStatus::Stopped,
            // One kept from before, whose end nothing said, was done.
            Some(End::Done) | None => SubagentStatus::Completed,
        }
    }
}

/// A subagent's mark where it is one line of a list (a tab, the column's
/// rows): its status dot in the 16 a mark takes.
pub(crate) fn mark(c: &Session) -> gpui::Div {
    div()
        .size(px(16.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .child(SubagentStatusDot::new(
            SharedString::from(format!("sub-dot-{}", c.key)),
            status(c),
        ))
}

/// What another session told this one: in a subagent, the task its
/// parent gave it, as a message of yours is drawn, said to be its.
pub(super) fn told(key: &str, text: &str) -> AnyElement {
    UserMessage::new(SharedString::from(format!("{key}-told")), text.to_owned())
        .author(crate::tr("From the agent that set it to work"))
        .into_any_element()
}

impl Desk {
    /// Open subagent `child_key` according to `Settings::open_subagents`.
    pub(crate) fn open_subagent_from(
        &mut self,
        parent_key: Option<u64>,
        child_key: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.settings.open_subagents {
            SubagentPlace::Split => self.open_beside(child_key, window, cx),
            SubagentPlace::RightPanel if self.details_in_aside() => {
                if let Some(pk) = parent_key {
                    self.focus_session(pk, window, cx);
                }
                if self.panes.right && self.surface() == Some(crate::aside::Surface::Details) {
                    self.show(child_key, window, cx);
                } else {
                    self.open_surface(crate::aside::Surface::Details, cx);
                }
            }
            SubagentPlace::RightPanel | SubagentPlace::NewWindow => {
                self.show(child_key, window, cx);
            }
        }
    }

    /// Summary `SubagentBar` and expandable `SubagentRow` cards inside a turn's
    /// `WorkLog`, using `ui::mark` (ACP registry SVG -> Simple Icons -> initial
    /// tile) and respecting `Settings::open_subagents`.
    pub(super) fn work_subagents(
        &self,
        faces: &Faces,
        s: &Session,
        children: &[usize],
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let entries: Vec<(Option<&Session>, SubagentStatus)> = children
            .iter()
            .filter_map(|&idx| match s.items.get(idx) {
                Some(Item::Child { id, .. }) => {
                    let child = self
                        .sessions
                        .all
                        .iter()
                        .find(|c| c.parent == Some(s.key) && c.meta.id.as_ref() == Some(id));
                    Some((child, child.map_or(SubagentStatus::Completed, status)))
                }
                _ => None,
            })
            .collect();
        if entries.is_empty() {
            return None;
        }
        let statuses: Vec<SubagentStatus> = entries.iter().map(|(_, st)| *st).collect();
        let fold_key = format!("subbar-open-{}-{}", s.key, children[0]);
        let default_open = self.settings.view == View::Verbose
            || self.settings.open_subagents != SubagentPlace::RightPanel
            || !self.details_in_aside();
        let open = default_open != self.expanded.contains(&fold_key);
        let toggle_key = fold_key.clone();
        let desk = cx.entity();
        let parent_key = s.key;
        let bar = SubagentBar::new(
            SharedString::from(format!("subbar-{}-{}", s.key, children[0])),
            statuses,
        )
        .texts(
            |n| {
                if n == 1 {
                    crate::tr("1 subagent")
                } else {
                    crate::tr_with("%{n} subagents", &[("n", &n)])
                }
            },
            |n| {
                if n == 0 {
                    SharedString::default()
                } else {
                    crate::tr_with("%{n} running", &[("n", &n)])
                }
            },
            crate::tr("View all"),
        )
        .on_view_all(move |window, cx| {
            desk.update(cx, |this, cx| {
                this.toggle(&toggle_key, cx);
                if this.settings.open_subagents == SubagentPlace::RightPanel
                    && this.details_in_aside()
                {
                    this.focus_session(parent_key, window, cx);
                    this.open_surface(crate::aside::Surface::Details, cx);
                }
            });
        });

        let sub_texts = SubagentTexts {
            open: crate::tr("Open chat"),
            stop: crate::tr("Stop"),
            label: Rc::new(|st| {
                crate::tr(match st {
                    SubagentStatus::Running => "Running",
                    SubagentStatus::Queued => "Queued",
                    SubagentStatus::Waiting => "Needs you",
                    SubagentStatus::Idle => "Idle",
                    SubagentStatus::Completed => "Done",
                    SubagentStatus::Failed => "Failed",
                    SubagentStatus::Stopped => "Stopped",
                })
            }),
        };

        let is_guest = self.is_read_only_host(s.host);
        let mut col = div().my(px(4.)).flex().flex_col().gap(px(4.)).child(bar);
        if open {
            for (child_opt, st) in entries {
                let Some(c) = child_opt else {
                    continue;
                };
                let child_key = c.key;
                let d_open = cx.entity();
                let d_stop = cx.entity();
                let agent_mark = ui::mark(faces, &self.mark_of(&c.meta.agent), 16.);
                let parent_key = s.key;
                let mut row = SubagentRow::new(
                    SharedString::from(format!("work-sub-{}-{child_key}", s.key)),
                    self.short_name_of(&c.meta.agent),
                    c.meta.title.clone(),
                )
                .mark(agent_mark)
                .status(st)
                .texts(sub_texts.clone())
                .on_open(move |window, cx| {
                    d_open.update(cx, |this, cx| {
                        this.open_subagent_from(Some(parent_key), child_key, window, cx);
                    });
                });
                if let Some(took) = c.sub.took() {
                    row = row.elapsed(took.as_secs());
                }
                if !is_guest && c.sub.working() && c.sub.stoppable {
                    row = row.on_stop(move |_, cx| {
                        d_stop.update(cx, |this, cx| this.stop_sub(child_key, cx));
                    });
                }
                col = col.child(row);
            }
        }
        Some(col)
    }
}
