//! How a thread's items project into timeline rows: adjacent `Thought`,
//! `Tool`, and `Child` items within a turn collapse into one `WorkGroup`
//! rendered by `WorkLog`, while `Item::File` context chips fold inside the
//! turn's `UserMessage`. A live turn's work group stays open; finished turns
//! stay collapsed in `View::Normal` unless opened under `turn_key`, and
//! `ToolCallStatus::Pending` rows paired with an unanswered `Item::Asked`
//! permission request are hidden until decided.
//!
//! Data in, rows out: what is drawn is decided here, without a window.

use std::collections::HashSet;

use agent_client_protocol::v1::schema::ToolCallStatus;

use crate::{
    session::{Item, Session, State},
    settings::View,
};

/// A turn's work log projected for rendering: leading `Thought`s, `Tool`
/// calls, and `SubagentBar` summary inside one left-ruled container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkGroup {
    pub from: usize,
    pub steps: Vec<usize>,
    pub children: Vec<usize>,
    pub secs: Option<u64>,
    pub live: bool,
    pub open: bool,
}

/// One line of the thread list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Who, with what, where: over the first turn.
    Head,
    /// A standalone session item at this index.
    Item(usize),
    /// A turn's `WorkLog` (`Thought`s + `Tool` calls + `SubagentBar`).
    Work(WorkGroup),
    /// Who answered what you said at this item, with what, how long it
    /// took and when, over its answer.
    Said(usize),
    /// Starting, signing in, or stopped: under the last turn.
    State,
    /// Where you stopped reading when you last left it.
    Since,
}

/// The key a turn's work log fold is opened under.
pub fn turn_key(session: u64, from: usize) -> String {
    format!("{session}-turn-{from}")
}

fn is_rich_result(t: &crate::session::Tool) -> bool {
    !t.images().is_empty() || (t.external_url().is_some() && !t.output_facts().is_empty())
}

fn work_item(item: &Item) -> bool {
    match item {
        Item::Thought { .. } | Item::Child { .. } => true,
        Item::Tool(t) => !is_rich_result(t),
        _ => false,
    }
}

/// Project `s` into rendered `Line`s for `view` and `expanded` folds.
/// Returns empty for drafts.
pub fn project(s: &Session, expanded: &HashSet<String>, view: View) -> Vec<Line> {
    if s.is_draft() {
        return Vec::new();
    }
    let going = matches!(s.state, State::Working | State::Opening);
    let pending_asked: HashSet<&str> = s
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Asked(a) if a.chosen.is_none() => Some(a.call.0.as_ref()),
            _ => None,
        })
        .collect();

    let mut raw = Vec::new();
    let mut i = 0;
    while i < s.items.len() {
        if !matches!(s.items[i], Item::You(_) | Item::Told(_)) {
            raw.push((i, Line::Item(i)));
            i += 1;
            continue;
        }
        let turn_start = i;
        let is_you = matches!(s.items[i], Item::You(_));
        raw.push((i, Line::Item(i)));
        i += 1;
        // Attached `Item::File` chips fold inside `UserMessage::contexts`;
        // user-attached images remain visible right below `UserMessage`.
        while matches!(
            s.items.get(i),
            Some(Item::Image { yours: true, .. } | Item::File { .. })
        ) {
            if matches!(s.items[i], Item::Image { yours: true, .. }) {
                raw.push((i, Line::Item(i)));
            }
            i += 1;
        }
        let turn_end = s.items[i..]
            .iter()
            .position(|x| matches!(x, Item::You(_) | Item::Told(_)))
            .map_or(s.items.len(), |p| i + p);
        if is_you {
            raw.push((turn_start, Line::Said(turn_start)));
        }
        let turn_secs = s.items[i..turn_end].iter().rev().find_map(|x| match x {
            Item::Ended { secs, .. } => Some(*secs),
            _ => None,
        });
        let mut k = i;
        while k < turn_end {
            if work_item(&s.items[k]) {
                let run_start = k;
                while k < turn_end && work_item(&s.items[k]) {
                    k += 1;
                }
                if view == View::Zen {
                    continue;
                }
                let mut steps = Vec::new();
                let mut children = Vec::new();
                for (idx, item) in s.items[run_start..k].iter().enumerate() {
                    let abs = run_start + idx;
                    match item {
                        Item::Thought { .. } if view != View::Quiet => steps.push(abs),
                        Item::Tool(t) => {
                            let hidden_pending = t.call.status == ToolCallStatus::Pending
                                && pending_asked.contains(t.call.tool_call_id.0.as_ref());
                            if hidden_pending {
                                continue;
                            }
                            if view != View::Quiet || t.call.status == ToolCallStatus::Failed {
                                steps.push(abs);
                            }
                        }
                        Item::Child { .. } if view != View::Quiet => children.push(abs),
                        _ => {}
                    }
                }
                if !steps.is_empty() || !children.is_empty() {
                    let live =
                        going && turn_end == s.items.len() && k == turn_end && turn_secs.is_none();
                    let open = live
                        || matches!(view, View::Thinking | View::Quiet | View::Verbose)
                        || expanded.contains(&turn_key(s.key, run_start));
                    raw.push((
                        run_start,
                        Line::Work(WorkGroup {
                            from: run_start,
                            steps,
                            children,
                            secs: turn_secs,
                            live,
                            open,
                        }),
                    ));
                }
            } else {
                if view != View::Zen
                    || matches!(
                        s.items[k],
                        Item::Agent(_)
                            | Item::Asked(_)
                            | Item::Elicited(_)
                            | Item::Plan(_)
                            | Item::Note { .. }
                            | Item::Compacted { .. }
                            | Item::Image { .. }
                            | Item::Ended { .. }
                    )
                {
                    raw.push((k, Line::Item(k)));
                }
                k += 1;
            }
        }
        i = turn_end;
    }

    let mut out = vec![Line::Head];
    let since = s.seen.filter(|n| *n > 0 && *n < s.items.len());
    let mut marked = false;
    for (at, line) in raw {
        if let (Some(n), false) = (since, marked)
            && at >= n
        {
            out.push(Line::Since);
            marked = true;
        }
        out.push(line);
    }
    if matches!(s.state, State::Opening | State::SignIn | State::Broken(_)) {
        out.push(Line::State);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        acp::Asker,
        session::{Asked, Session, State},
    };
    use agent_client_protocol::v1::schema::{
        PermissionOption, PermissionOptionId, PermissionOptionKind, StopReason, ToolCallId,
        ToolKind,
    };

    fn session() -> Session {
        let mut s = Session::new(7, "x", "/r".into());
        s.said("go");
        for (id, kind) in [
            ("a", "read"),
            ("b", "read"),
            ("c", "search"),
            ("d", "execute"),
        ] {
            s.apply(
                serde_json::from_str(&format!(
                    r#"{{"sessionUpdate":"tool_call","toolCallId":"{id}","title":"t","kind":"{kind}","status":"completed"}}"#
                ))
                .unwrap(),
            );
        }
        s.apply(
            serde_json::from_str(
                r#"{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Done."}}"#,
            )
            .unwrap(),
        );
        s
    }

    #[test]
    fn attached_files_fold_into_user_message_while_work_folds_in_normal_view() {
        let mut s = Session::new(7, "x", "/r".into());
        s.attached.push(
            serde_json::from_str(
                r#"{"type":"resource_link","name":"a.pdf","uri":"file:///a.pdf"}"#,
            )
            .unwrap(),
        );
        s.said("read it");
        s.apply(
            serde_json::from_str(
                r#"{"sessionUpdate":"tool_call","toolCallId":"a","title":"t","kind":"read","status":"completed"}"#,
            )
            .unwrap(),
        );
        s.ended(Ok(StopReason::EndTurn), Vec::new());
        let lines = project(&s, &HashSet::new(), View::Normal);
        assert_eq!(
            lines,
            vec![
                Line::Head,
                Line::Item(0),
                Line::Said(0),
                Line::Work(WorkGroup {
                    from: 2,
                    steps: vec![2],
                    children: vec![],
                    secs: Some(0),
                    live: false,
                    open: false,
                }),
                Line::Item(3),
            ]
        );
    }

    #[test]
    fn verbose_opens_work_groups_and_zen_hides_them() {
        let mut s = session();
        s.ended(Ok(StopReason::EndTurn), Vec::new());

        let normal = project(&s, &HashSet::new(), View::Normal);
        assert!(matches!(
            normal[3],
            Line::Work(WorkGroup { open: false, .. })
        ));

        let verbose = project(&s, &HashSet::new(), View::Verbose);
        assert!(matches!(
            verbose[3],
            Line::Work(WorkGroup { open: true, .. })
        ));

        let thinking = project(&s, &HashSet::new(), View::Thinking);
        assert!(matches!(
            thinking[3],
            Line::Work(WorkGroup { open: true, .. })
        ));

        let zen = project(&s, &HashSet::new(), View::Zen);
        assert!(!zen.iter().any(|l| matches!(l, Line::Work(_))));
        assert!(zen.iter().any(|l| matches!(l, Line::Item(5))));
    }

    #[test]
    fn live_work_group_stays_open_while_working() {
        let mut s = session();
        s.items.pop();
        s.state = State::Working;
        let lines = project(&s, &HashSet::new(), View::Normal);
        let work = lines.iter().find_map(|l| match l {
            Line::Work(w) => Some(w),
            _ => None,
        });
        assert!(matches!(
            work,
            Some(WorkGroup {
                live: true,
                open: true,
                ..
            })
        ));
    }

    #[test]
    fn pending_tool_call_is_hidden_while_unanswered_permission_references_it() {
        let mut s = Session::new(7, "x", "/r".into());
        s.said("run");
        s.apply(
            serde_json::from_str(
                r#"{"sessionUpdate":"tool_call","toolCallId":"cmd-1","title":"Run rm","kind":"execute","status":"pending"}"#,
            )
            .unwrap(),
        );
        s.items.push(Item::Asked(Asked {
            id: 1,
            call: ToolCallId::new("cmd-1"),
            title: "Run rm".into(),
            kind: Some(ToolKind::Execute),
            asker: Asker::Agent,
            input: None,
            asked_at: std::time::SystemTime::now(),
            options: vec![PermissionOption::new(
                PermissionOptionId::new("allow"),
                "Allow",
                PermissionOptionKind::AllowOnce,
            )],
            chosen: None,
            answered_at: None,
            noted: false,
        }));
        let lines = project(&s, &HashSet::new(), View::Normal);
        assert!(!lines.iter().any(|l| matches!(l, Line::Work(_))));

        if let Item::Asked(a) = &mut s.items[2] {
            a.chosen = Some(("allow".into(), PermissionOptionKind::AllowOnce));
        }
        let lines_after = project(&s, &HashSet::new(), View::Normal);
        assert!(matches!(
            lines_after.as_slice(),
            [
                Line::Head,
                Line::Item(0),
                Line::Said(0),
                Line::Work(WorkGroup { steps, .. }),
                Line::Item(2)
            ] if steps == &[1]
        ));
    }

    #[test]
    fn expanding_turn_key_opens_finished_work_group() {
        let mut s = session();
        s.ended(Ok(StopReason::EndTurn), Vec::new());
        let open: HashSet<String> = [turn_key(7, 1)].into_iter().collect();
        let lines = project(&s, &open, View::Normal);
        assert!(matches!(
            lines.iter().find_map(|l| match l {
                Line::Work(w) => Some(w),
                _ => None,
            }),
            Some(WorkGroup { open: true, steps, .. }) if steps.len() == 4
        ));
    }
}
