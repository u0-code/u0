//! A subagent's status, mark, and parent-assigned prompt.

use gpui::{AnyElement, SharedString, div, prelude::*, px};
use u0ui::t3::timeline::{SubagentStatus, UserMessage};

use crate::session::{End, Session};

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
        .child(u0ui::t3::timeline::SubagentStatusDot::new(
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
