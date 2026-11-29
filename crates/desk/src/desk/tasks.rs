//! Scheduled tasks on the desk: the list the server keeps and runs
//! (`tasks`), the one being written or changed, and each task's turn in
//! its session as the server says it.

use std::time::SystemTime;

use gpui::component::input::{InputState, TextareaState};
use gpui::{AppContext as _, Context, Entity, Window};

use super::Desk;
use crate::{
    proto::Call,
    session::{Session, State},
    store::{self, Meta},
    tasks::{Only, Schedule, Task},
    when,
};

/// The scheduled tasks as the desk writes them.
#[derive(Default)]
pub struct Tasks {
    /// The one being written or changed.
    pub draft: Option<Draft>,
}

/// A task being written: what is chosen, and the fields as typed.
pub struct Draft {
    pub task: Task,
    pub title: Entity<InputState>,
    pub prompt: Entity<TextareaState>,
    /// Optional input passed as `{{input}}` when `task.workflow.is_some()`.
    pub flow_input: Entity<InputState>,
    /// How often, in minutes or as a while ("2h"), for one run every so
    /// often.
    pub every: Entity<InputState>,
    /// For one run, when ("tomorrow", "5pm", "in 3h").
    pub at: Entity<InputState>,
    /// A webhook task's secret, as typed: kept on its server once saved.
    pub secret: String,
    /// What a webhook call must be to run it: `at = a, b; at = c`.
    pub only: Entity<InputState>,
    /// Why it was not kept.
    pub wrong: Option<String>,
}

/// A webhook task's `only` as written: `body.action = opened, closed;
/// header.x-github-event = push`.
pub fn only_said(only: &[Only]) -> String {
    (only.iter())
        .map(|o| format!("{} = {}", o.at, o.is.join(", ")))
        .collect::<Vec<_>>()
        .join("; ")
}

/// A webhook task's `only` read from how it is written; or why not.
pub fn only_read(text: &str) -> Result<Vec<Only>, String> {
    (text.split(';').map(str::trim).filter(|o| !o.is_empty()))
        .map(|o| {
            let (at, is) = o
                .split_once('=')
                .ok_or_else(|| format!("“{o}” says no value: at = a, b"))?;
            let at = at.trim();
            if !(at.starts_with("body.") || at.starts_with("header.")) {
                return Err(format!("“{at}” is not body.… or header.…"));
            }
            Ok(Only {
                at: at.to_owned(),
                is: is
                    .split(',')
                    .map(|v| v.trim().to_owned())
                    .filter(|v| !v.is_empty())
                    .collect(),
            })
        })
        .collect()
}

impl Desk {
    /// Write a new task: for the project and agent on screen (when on this
    /// page's server), or the first on this page's server.
    pub(crate) fn new_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.pages.on;
        let on = self
            .session()
            .filter(|s| s.host == host)
            .map(|s| (s.meta.agent.clone(), s.meta.project.clone()));
        let agent = on
            .as_ref()
            .map(|(a, _)| a.clone())
            .or_else(|| self.slots_on(host).next().map(|s| s.entry.id.clone()))
            .unwrap_or_default();
        let project = on
            .map(|(_, p)| p)
            .or_else(|| self.edited().folders.first().cloned())
            .unwrap_or_default();
        let task = Task {
            id: 0,
            title: String::new(),
            prompt: String::new(),
            agent,
            model: None,
            mode: None,
            project,
            schedule: Schedule::Daily {
                minute: 9 * 60,
                days: vec![1, 2, 3, 4, 5],
            },
            paused: false,
            same: false,
            worktree: false,
            if_running: crate::tasks::Overlap::Skip,
            timeout_mins: Some(30),
            notify: true,
            workflow: None,
            session: None,
            next: None,
            last: None,
            runs: 0,
        };
        self.draft_task(task, window, cx);
    }

    /// Change the task `id`.
    pub(crate) fn edit_task(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let found = self
            .tasks_on(self.pages.on)
            .and_then(|r| r.as_ref().ok())
            .and_then(|l| l.iter().find(|t| t.id == id));
        if let Some(task) = found.cloned() {
            self.draft_task(task, window, cx);
        }
    }

    fn draft_task(&mut self, task: Task, window: &mut Window, cx: &mut Context<Self>) {
        let field = |text: String,
                     placeholder: gpui::SharedString,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(text)
            })
        };
        let (every, at) = match &task.schedule {
            Schedule::Every(m) => (m.to_string(), "09:00".to_owned()),
            Schedule::Once(at) => (
                "60".to_owned(),
                when::said_at(store::time(*at), SystemTime::now(), false),
            ),
            Schedule::Daily { .. } | Schedule::Hook(_) | Schedule::On { .. } => {
                ("60".to_owned(), "09:00".to_owned())
            }
        };
        let only = match &task.schedule {
            Schedule::Hook(hook) => only_said(&hook.only),
            _ => String::new(),
        };
        let flow_initial = if task.workflow.is_some() {
            task.prompt.clone()
        } else {
            String::new()
        };
        let draft = Draft {
            title: field(task.title.clone(), crate::tr("Morning triage"), window, cx),
            prompt: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(3, 10)
                    .placeholder(crate::tr("What to say to the agent each time"))
                    .default_value(task.prompt.clone())
            }),
            flow_input: field(flow_initial, crate::tr("Input (optional)"), window, cx),
            every: field(every, crate::tr("Minutes, or 2h"), window, cx),
            at: field(at, "tomorrow, 5pm, in 3h".into(), window, cx),
            secret: String::new(),
            only: field(
                only,
                "body.action = opened; header.x-github-event = pull_request".into(),
                window,
                cx,
            ),
            task,
            wrong: None,
        };
        self.tasks.draft = Some(draft);
        cx.notify();
    }

    /// The server's persisted webhook schedule for `id` on `self.pages.on`,
    /// when `id` is already saved as `Schedule::Hook`.
    pub(crate) fn saved_hook(&self, id: u64) -> Option<crate::tasks::Hook> {
        if id == 0 {
            return None;
        }
        self.tasks_on(self.pages.on)
            .and_then(|r| r.as_ref().ok())?
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| match &t.schedule {
                Schedule::Hook(h) => Some(h.clone()),
                _ => None,
            })
    }

    /// Keep the task being written, as its fields say, if they say enough.
    pub(crate) fn save_task(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.tasks.draft else {
            return;
        };
        let read = |input: &Entity<InputState>, cx: &Context<Self>| {
            input.read(cx).value().trim().to_owned()
        };
        let mut task = draft.task.clone();
        task.title = read(&draft.title, cx);
        let is_flow = task.workflow.is_some();
        if let Some(wf_name) = &task.workflow {
            task.prompt = read(&draft.flow_input, cx);
            let matched = self
                .flows
                .list
                .iter()
                .find_map(|e| e.as_ref().ok().filter(|f| &f.name == wf_name));
            task.project = matched.and_then(|f| f.project.clone()).unwrap_or_default();
            if let Some(agent) = matched.and_then(|f| {
                f.agent.clone().or_else(|| {
                    f.steps.iter().find_map(|s| match s {
                        crate::workflows::Step::Agent { agent: Some(a), .. } => Some(a.clone()),
                        _ => None,
                    })
                })
            }) {
                task.agent = agent;
            }
        } else {
            draft
                .prompt
                .read(cx)
                .value()
                .trim()
                .clone_into(&mut task.prompt);
        }
        let (every, at) = (read(&draft.every, cx), read(&draft.at, cx));
        let secret = draft.secret.trim().to_owned();
        let only = match only_read(&read(&draft.only, cx)) {
            Ok(only) => only,
            Err(why) => {
                draft.wrong = Some(why);
                cx.notify();
                return;
            }
        };
        if self.pages.on == crate::hub::Host::HERE
            && matches!(task.schedule, Schedule::Hook(_))
            && let Err(why) = crate::policy::allows(crate::policy::Limit::Webhooks)
        {
            draft.wrong = Some(why);
            cx.notify();
            return;
        }
        // Signed before on this same saved token, its secret is kept already.
        let saved_hook = self.saved_hook(task.id);
        let was_signed = match (&task.schedule, &saved_hook) {
            (Schedule::Hook(cur), Some(old)) => old.signed && old.token == cur.token,
            _ => false,
        };
        let Some(draft) = self.tasks.draft.as_mut() else {
            return;
        };
        let now = SystemTime::now();
        let mut keep = None;
        let wrong = match &mut task.schedule {
            _ if is_flow && task.workflow.as_deref().is_none_or(str::is_empty) => {
                Some("Choose a workflow.")
            }
            _ if !is_flow && task.prompt.is_empty() => Some("Say what to ask the agent."),
            _ if !is_flow && (task.agent.is_empty() || task.project.as_os_str().is_empty()) => {
                Some("Choose an agent and a project.")
            }
            Schedule::Every(minutes) => match every.parse::<u32>().ok().or_else(|| {
                when::span(&every).map(|d| u32::try_from(d.as_secs() / 60).unwrap_or(u32::MAX))
            }) {
                Some(m) if m >= crate::tasks::LEAST_MINUTES => {
                    *minutes = m;
                    None
                }
                _ => Some("Say how often: minutes, or a while such as 2h."),
            },
            Schedule::Daily { .. } | Schedule::On { .. } => None,
            Schedule::Once(secs) => match when::ahead(&at, now) {
                Some(t) => {
                    *secs = store::secs(t);
                    None
                }
                None => Some("Say when, such as tomorrow, 5pm or in 3h."),
            },
            Schedule::Hook(hook)
                if hook.signed
                    && (secret.is_empty() || secret.chars().all(|c| c == '•'))
                    && !was_signed =>
            {
                Some("Give its secret, or turn signing off.")
            }
            Schedule::Hook(hook) => {
                hook.only = only;
                keep = (hook.signed && !secret.is_empty() && !secret.chars().all(|c| c == '•'))
                    .then(|| (crate::tasks::Hook::secret(&hook.token), secret));
                None
            }
        };
        if let Some(why) = wrong {
            draft.wrong = Some(crate::tr(why).into());
            cx.notify();
            return;
        }
        if task.title.is_empty() {
            task.title = if let Some(wf) = &task.workflow {
                wf.clone()
            } else {
                crate::ui::fit(task.prompt.lines().next().unwrap_or_default(), 40)
            };
        }
        if let Some((account, value)) = keep {
            let value = Some(value);
            self.call(self.pages.on, Call::Secret { account, value });
        }
        self.call(self.pages.on, Call::SetTask(task));
        self.tasks.draft = None;
        cx.notify();
    }

    /// Pause the task `id`, or take it up again.
    pub(crate) fn pause_task(&mut self, id: u64) {
        let found = self
            .tasks_on(self.pages.on)
            .and_then(|r| r.as_ref().ok())
            .and_then(|l| l.iter().find(|t| t.id == id));
        if let Some(mut task) = found.cloned() {
            task.paused = !task.paused;
            self.call(self.pages.on, Call::SetTask(task));
        }
    }

    /// Run the task `id` now, whatever its schedule says.
    pub(crate) fn run_task(&self, id: u64) {
        self.call(self.pages.on, Call::RunTask(id));
    }

    pub(crate) fn drop_task(&self, id: u64) {
        self.drop_task_on(self.pages.on, id);
    }

    pub(crate) fn drop_task_on(&self, host: crate::hub::Host, id: u64) {
        self.call(host, Call::DropTask(id));
    }

    /// A task's turn in the session `meta` begins (with what was said in it
    /// so far, where `record`) or ends: the session is put on the desk if
    /// it is not, and works, or is idle and told of as any turn's end.
    pub(super) fn task_turn(
        &mut self,
        host: crate::hub::Host,
        meta: &Meta,
        record: Option<Vec<store::Event>>,
        ended: Option<Result<agent_client_protocol::v1::schema::StopReason, String>>,
        cx: &mut Context<Self>,
    ) {
        let id = meta.id.clone().expect("a task's thread has an id");
        if self.sessions.by_id(host, &meta.agent, &id).is_none() {
            let key = self.sessions.take_key();
            self.kept
                .insert((host, meta.agent.clone(), id.clone()), meta.clone());
            let mut s = Session::stored(key, host, meta.clone());
            s.state = State::Idle;
            s.recorded = true;
            self.sessions.all.push(s);
        }
        let Some(s) = self.sessions.by_id(host, &meta.agent, &id) else {
            return;
        };
        let key = s.key;
        match ended {
            None => {
                if let Some(events) = record.filter(|_| s.state == State::Closed) {
                    s.forget();
                    s.replay(events);
                    s.recorded = true;
                }
                s.state = State::Working;
                s.since = Some(std::time::Instant::now());
            }
            Some(result) => {
                s.state = State::Idle;
                s.since = None;
                s.meta.updated = meta.updated;
                self.turn_over(key, result.is_ok(), cx);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_webhook_call_must_be_reads_as_written_and_a_rule_unlike_one_is_refused() {
        let only = only_read("body.action = opened, closed; header.x-github-event = push").unwrap();
        assert_eq!(only.len(), 2);
        assert_eq!(only[0].is, ["opened", "closed"]);
        assert_eq!(only_read(&only_said(&only)).unwrap(), only);
        assert!(only_read("action = opened").is_err());
        assert!(only_read("body.action").is_err());
        assert!(only_read("").unwrap().is_empty());
    }
}
