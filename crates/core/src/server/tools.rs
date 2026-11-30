//! u0's tools: the one MCP server u0 gives agents (rmcp's), over
//! what the server already does for the desk, reached as `door` says.
//!
//! What only reads (the sessions, what was said in one, a diff, what
//! happened; your projects and what is found in them, their pull
//! requests, checks and issues, the workflows, tasks and worktrees) any caller
//! may call, a folder only where `Tools::folder` lets it. What acts, or
//! asks you, is for an agent in a session of u0's, asked of you first
//! in its thread; one that
//! acts on a session it names (says something in it, stops its turn) or
//! starts a delegated thread (`delegate_task`) is
//! also for an agent outside u0 where your settings let it, or on a
//! device paired of full scope, asked of you first in that session. Each
//! is asked on the same card an agent's own question is, unless you
//! allowed it always.

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use agent_client_protocol::v1::schema::{
    CancelNotification, CreateElicitationRequest, ElicitationAction, ElicitationContentValue,
    ElicitationFormMode, ElicitationSchema, ElicitationSessionScope, PermissionOption,
    PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest, SessionId,
    StringPropertySchema, ToolCallUpdate, ToolCallUpdateFields,
};
use rmcp::{
    ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    schemars, tool, tool_handler, tool_router,
};
use serde::{Deserialize, Serialize};

mod devices;
mod events;
mod flows;
mod forge;
mod issues;
mod projects;
mod sessions;
mod worktrees;

use super::{Shared, door::Caller};
use crate::{
    access::Scope,
    acp::{self, Answer},
    git,
    proto::Event,
    repo::{self, GitAction},
    settings::Settings,
    store::Meta,
    tasks::{Schedule, Task},
};

impl Shared {
    /// The thread `id` of `agent`, as the index keeps it.
    pub(super) fn meta(&self, agent: &str, id: &SessionId) -> Option<Meta> {
        (self.index.lock().expect("index").as_ref().ok())?
            .sessions
            .iter()
            .find(|m| m.agent == agent && m.id.as_ref() == Some(id))
            .cloned()
    }

    /// Ask you `ask` (made with the number it is asked under) in the
    /// thread of `agent` it names, as the agent's own questions are; your
    /// answer, or none where the agent stopped first.
    async fn ask_you(&self, agent: &str, ask: impl FnOnce(u64) -> acp::Event) -> Option<Answer> {
        let (n, answer) = self.running(agent)?.question();
        (self.send)(Event::Said {
            agent: agent.to_owned(),
            event: Box::new(ask(n)),
        });
        answer.await.ok()
    }
}

/// One agent's connection to u0's tools.
#[derive(Clone)]
pub(super) struct Tools {
    shared: Shared,
    /// The key it came in with.
    key: String,
    /// The tools you allowed always to it.
    always: Arc<Mutex<HashSet<&'static str>>>,
    /// What happens, as heard since it came in: a subscriber is told of
    /// all that happened after that, even before its subscription is
    /// acknowledged and listened to.
    heard: tokio::sync::watch::Receiver<std::collections::VecDeque<super::happened::Milestone>>,
}

/// Why a tool that acts, or asks you, is not for an agent outside u0.
const OUTSIDE: &str =
    "Only an agent in a thread of u0's can do this: u0 asks you first there. Start one in u0.";

/// What u0's MCP server says it is, to an agent that connects.
const INSTRUCTIONS: &str = "u0, the app this agent may be running in: the threads it keeps of your agents, your projects and what is found in them, their diffs, worktrees, pull requests, checks and issues, its workflows and scheduled tasks, the simulators and emulators where it runs; and the user, asked in this thread. Subscribe to u0://events to be told when something happens in the threads, then call events.";

/// Why a call is not made: the key it came in with lets no one in now.
const LET_GO: &str =
    "The key this agent came in with lets no one in now: start it again with the key in mcp.json";

/// Why a folder is not read for this caller.
const NOT_HERE: &str = "Only a project of yours, or a worktree of one, is read here";

/// Why a tool that acts is not for this caller: it may only read.
const READS: &str = "This agent may only read here: let agents outside u0 act on a thread in Settings › Agents, or start one in u0.";

impl Tools {
    /// The tools for the caller `key` lets in; none where it lets no one.
    pub(super) fn of(shared: &Shared, key: &str) -> Option<Self> {
        let always = (shared.callers.lock().expect("callers"))
            .get(key)?
            .always
            .clone();
        Some(Self {
            shared: shared.clone(),
            key: key.to_owned(),
            always,
            heard: shared.happened.subscribe(),
        })
    }

    /// The thread it calls from, and how the index keeps it; none for an
    /// agent outside u0.
    fn session(&self) -> Option<(SessionId, Meta)> {
        let caller = self.caller()?;
        let Caller::Session(agent, Some(id)) = caller else {
            return None;
        };
        let meta = self.shared.meta(&agent, &id)?;
        Some((id, meta))
    }

    /// `work`, unless its key stops letting it in first (New key): then
    /// why not. What waits long (`events`, `wait_for_turn`) waits so,
    /// and tells nothing that happened after the key was replaced.
    async fn while_let_in<T>(
        &self,
        work: impl std::future::Future<Output = T>,
    ) -> Result<T, String> {
        let let_go = async {
            while self.caller().is_some() {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
        };
        tokio::select! {
            done = work => Ok(done),
            () = let_go => Err(LET_GO.into()),
        }
    }

    /// Who it is, while its key lets it in.
    fn caller(&self) -> Option<Caller> {
        (self.shared.callers.lock().expect("callers"))
            .get(&self.key)
            .map(|c| c.who.clone())
    }

    /// Whether it may only read, as a device of read scope does: an agent
    /// outside u0, or on such a device. It is told what would let it
    /// act as such a device is (`Event::for_reader`).
    fn reads_only(&self) -> bool {
        !matches!(
            self.caller(),
            Some(Caller::Session(..) | Caller::Device(Scope::Full))
        )
    }

    /// The sessions kept that it may read: each, but for one that may
    /// only read, which reads those of a project or worktree alone
    /// (`access::Roots`), as such a device does.
    fn readable(&self) -> Result<Vec<Meta>, String> {
        let mut sessions = self.shared.index.lock().expect("index").clone()?.sessions;
        if self.reads_only() {
            let roots = self.shared.roots();
            sessions.retain(|m| roots.hold(&m.project));
        }
        Ok(sessions)
    }

    /// The session `id` of `agent`, where it may read it (`readable`).
    fn may_read(&self, agent: &str, id: &SessionId) -> Result<(), String> {
        let may = !self.reads_only() || self.shared.roots().hold_session(agent, id);
        if may { Ok(()) } else { Err(NOT_HERE.into()) }
    }

    /// Ask you whether `tool` may do what `title` says, with `input`, in
    /// the thread it calls from: yes where you allowed it always there.
    async fn allowed(
        &self,
        tool: &'static str,
        title: String,
        input: &impl Serialize,
    ) -> Result<Meta, String> {
        let (id, meta) = self.session().ok_or(OUTSIDE)?;
        self.ask(tool, title, input, &meta.agent, id, false).await?;
        Ok(meta)
    }

    /// Ask you whether `tool` may do what `title` says to the thread
    /// `on` of `agent`, `title` given how that thread is named on the
    /// card: in the thread it calls from, for one in a thread of
    /// u0's, which names the other by its title, agent and project and
    /// is asked each time (a yes for always there would be a yes to any
    /// thread); for one outside u0 where your settings let it act, or
    /// on another device, in the thread it acts on ("this thread").
    /// That thread, as kept.
    async fn allowed_on(
        &self,
        tool: &'static str,
        title: impl FnOnce(&str) -> String,
        input: &impl Serialize,
        agent: &str,
        on: &SessionId,
    ) -> Result<Meta, String> {
        let meta = (self.shared.meta(agent, on)).ok_or("u0 keeps no such thread")?;
        let (card, title) = match self.caller() {
            Some(Caller::Session(from, Some(own))) if from == agent && own == *on => {
                (None, title("this thread"))
            }
            Some(Caller::Session(from, Some(own))) => {
                let project = meta.project.file_name().unwrap_or_default();
                let named = format!(
                    "the thread “{}” ({agent}, in {})",
                    meta.title,
                    project.to_string_lossy()
                );
                (Some((from, own)), title(&named))
            }
            Some(Caller::Outside) if Settings::load(&self.shared.home).0.outside_acts => {
                (None, title("this thread"))
            }
            Some(Caller::Device(Scope::Full)) => (None, title("this thread")),
            Some(Caller::Session(_, None)) => return Err(OUTSIDE.into()),
            _ => return Err(READS.into()),
        };
        self.may_read(agent, on)?;
        let (from, own, once) = match card {
            Some((from, own)) => (from, own, true),
            None => (agent.to_owned(), on.clone(), false),
        };
        self.ask(tool, title, input, &from, own, once).await?;
        Ok(meta)
    }

    /// Ask you, on a permission card in the thread `id` of `agent`,
    /// whether `tool` may do what `title` says with `input`; `once`, with
    /// no yes for always, whatever was allowed always before.
    async fn ask(
        &self,
        tool: &'static str,
        title: String,
        input: &impl Serialize,
        agent: &str,
        id: SessionId,
        once: bool,
    ) -> Result<(), String> {
        if !once && self.always.lock().expect("always").contains(tool) {
            return Ok(());
        }
        // Every agent outside u0 comes in by the one key `mcp.json`
        // holds: a yes for always would be a yes to each of them; and
        // some tools are asked each time whoever calls (`acp::EACH_TIME`).
        let caller = self.caller();
        let each_time = once || caller == Some(Caller::Outside) || acp::EACH_TIME.contains(&tool);
        // Who asks is said by the server, from the key it came in with:
        // the card never reads it from the request an agent could forge.
        let asker = match caller {
            Some(Caller::Outside) => acp::Asker::Outside(tool.into()),
            Some(Caller::Device(_)) => acp::Asker::Device(tool.into()),
            _ => acp::Asker::Tool(tool.into()),
        };
        let options = [
            Some(PermissionOption::new(
                "once",
                "Allow",
                PermissionOptionKind::AllowOnce,
            )),
            (!each_time).then(|| {
                PermissionOption::new("always", "Always allow", PermissionOptionKind::AllowAlways)
            }),
            Some(PermissionOption::new(
                "no",
                "Reject",
                PermissionOptionKind::RejectOnce,
            )),
        ]
        .into_iter()
        .flatten()
        .collect();
        let call = ToolCallUpdate::new(
            format!("u0-{tool}-{}", crate::access::number()),
            ToolCallUpdateFields::new()
                .title(title)
                .raw_input(serde_json::to_value(input).ok()),
        );
        let answer = self
            .shared
            .ask_you(agent, |n| acp::Event::Permission {
                id: n,
                request: RequestPermissionRequest::new(id, call, options),
                asker,
            })
            .await;
        let Some(Answer::Permission(RequestPermissionOutcome::Selected(chosen))) = answer else {
            return Err("You did not allow it".into());
        };
        match &*chosen.option_id.0 {
            "always" if !each_time => {
                self.always.lock().expect("always").insert(tool);
                Ok(())
            }
            "once" => Ok(()),
            _ => Err("You did not allow it".into()),
        }
    }

    /// Refuse a thread's own: it would wait on the turn it calls from.
    fn not_mine(&self, agent: &str, id: &SessionId) -> Result<(), String> {
        match self.caller() {
            Some(Caller::Session(a, Some(own))) if a == agent && own == *id => {
                Err("That is this thread: name another".into())
            }
            _ => Ok(()),
        }
    }

    /// `folder`, or where the thread it calls from works.
    /// One not in a thread of u0's (outside u0, on a device) reads
    /// only in a project of yours or a worktree, as a device that may only
    /// read does (`access::Roots`).
    fn folder(&self, folder: Option<PathBuf>) -> Result<PathBuf, String> {
        let folder = folder
            .or_else(|| self.session().map(|(_, m)| m.folder))
            .ok_or("Name the folder")?;
        match self.caller() {
            Some(Caller::Session(..)) => Ok(folder),
            _ if self.shared.roots().hold(&folder) => Ok(folder),
            _ => Err(NOT_HERE.into()),
        }
    }

    /// `folder` for a tool that reads pull requests: refused for a paired
    /// read-only device when `pr_sharing` is off (`access::Roots::narrow`).
    fn pr_folder(&self, folder: Option<PathBuf>) -> Result<PathBuf, String> {
        let folder = self.folder(folder)?;
        if matches!(self.caller(), Some(Caller::Device(Scope::Read)))
            && !self.shared.roots().pr_sharing
        {
            return Err("Pull requests are not shared with read-only devices".into());
        }
        Ok(folder)
    }
}

/// What `work` gives, done on a thread of its own: it waits on git, a
/// forge or the disk.
async fn off<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())
}

/// `what` as the tools give it back: JSON, laid out.
fn said(what: &impl Serialize) -> Result<String, String> {
    serde_json::to_string_pretty(what).map_err(|e| e.to_string())
}

impl Tools {
    /// Every tool: these, and those of each subject.
    pub(super) fn every() -> ToolRouter<Self> {
        Self::tool_router()
            + Self::device_router()
            + Self::project_router()
            + Self::forge_router()
            + Self::issue_router()
            + Self::session_router()
            + Self::event_router()
            + Self::flow_router()
            + Self::worktree_router()
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ListSessions {
    /// Only the threads of this project (its folder).
    project: Option<PathBuf>,
}

/// A thread kept, as the tools list it.
#[derive(Serialize)]
struct Listed {
    agent: String,
    id: Option<SessionId>,
    title: String,
    project: PathBuf,
    folder: PathBuf,
    archived: bool,
}

impl Listed {
    /// The first hundred of `sessions`, the latest first.
    fn latest<'a>(sessions: impl Iterator<Item = &'a Meta>) -> Vec<Self> {
        let mut sessions: Vec<&Meta> = sessions.collect();
        sessions.sort_by_key(|m| std::cmp::Reverse(m.updated));
        (sessions.into_iter().take(100))
            .map(|m| Self {
                agent: m.agent.clone(),
                id: m.id.clone(),
                title: m.title.clone(),
                project: m.project.clone(),
                folder: m.folder.clone(),
                archived: m.flags.archived,
            })
            .collect()
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ReadSession {
    /// The thread's agent, by its registry id (as `list_sessions` says).
    agent: String,
    /// The thread's id.
    session: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ReadDiff {
    /// The folder; none, where this thread works.
    folder: Option<PathBuf>,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct Delegate {
    /// What to ask of it: all it needs to know, as it starts afresh.
    prompt: String,
    /// The agent to hand it to, by its registry id; none, this one.
    agent: Option<String>,
    /// The project it works in (its folder); none, this thread's.
    project: Option<PathBuf>,
    /// It works in a worktree of its own.
    #[serde(default)]
    worktree: bool,
    /// The new thread's title.
    title: String,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct OpenPr {
    title: String,
    body: String,
    /// The message of the commit of what is not committed yet; none, the
    /// title.
    message: Option<String>,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct ScheduleTask {
    /// What is said to the agent each time.
    prompt: String,
    title: String,
    /// Once, this many minutes from now.
    in_minutes: Option<u64>,
    /// Every this many minutes, from now on.
    every_minutes: Option<u32>,
    /// The agent it is said to, by its registry id; none, this one.
    agent: Option<String>,
    /// The project it works in (its folder); none, this thread's.
    project: Option<PathBuf>,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct SendTo {
    /// The thread's agent, by its registry id (as `list_sessions` says).
    agent: String,
    /// The thread's id.
    session: String,
    /// What to say in it, as its next turn: one going on is let end
    /// first, never stopped.
    prompt: String,
    /// Wait for its answer, and give it back.
    #[serde(default)]
    wait: bool,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct Which {
    /// The thread's agent, by its registry id.
    agent: String,
    /// The thread's id.
    session: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct WaitFor {
    agent: String,
    session: String,
    /// The most to wait, in seconds (an hour at most); none, ten minutes.
    seconds: Option<u64>,
}

/// The longest a tool waits.
const MOST: std::time::Duration = std::time::Duration::from_hours(1);

/// `seconds`, or ten minutes, within [`MOST`].
fn waited(seconds: Option<u64>) -> std::time::Duration {
    std::time::Duration::from_secs(seconds.unwrap_or(600)).min(MOST)
}

#[derive(Deserialize, schemars::JsonSchema)]
struct AskUser {
    question: String,
    /// The answers to choose from; none, the user writes one.
    #[serde(default)]
    choices: Vec<String>,
}

#[tool_router]
impl Tools {
    /// The threads u0 keeps, the latest first: each one's agent, id,
    /// title, project and the folder it works in.
    #[tool]
    async fn list_sessions(
        &self,
        Parameters(ask): Parameters<ListSessions>,
    ) -> Result<String, String> {
        let sessions = self.readable()?;
        let sessions =
            (sessions.iter()).filter(|m| ask.project.as_ref().is_none_or(|p| &m.project == p));
        said(&Listed::latest(sessions))
    }

    /// What was said in a thread: what the user said (led by "You:")
    /// and what its agent answered.
    #[tool]
    async fn read_session(
        &self,
        Parameters(ask): Parameters<ReadSession>,
    ) -> Result<String, String> {
        let id = SessionId::new(ask.session);
        self.may_read(&ask.agent, &id)?;
        let said = self.shared.said_in(&ask.agent, &id, false).await;
        Ok(if said.is_empty() {
            "Nothing was said in it, or u0 does not keep it.".into()
        } else {
            said
        })
    }

    /// What is not committed in a folder, as a unified diff.
    #[tool]
    async fn read_diff(&self, Parameters(ask): Parameters<ReadDiff>) -> Result<String, String> {
        let folder = self.folder(ask.folder)?;
        let diffs = off(move || git::uncommitted(&folder, None, false)).await??;
        Ok(if diffs.is_empty() {
            "Nothing is uncommitted.".into()
        } else {
            diffs.into_iter().map(|d| d.patch).collect()
        })
    }

    /// Hand a task to an agent in a new thread of u0's, which you can
    /// watch there, and wait for its answer: its thread's id and what it
    /// said at the end.
    #[tool]
    async fn delegate_task(&self, Parameters(ask): Parameters<Delegate>) -> Result<String, String> {
        let (agent, project, session, same) = if let Some((id, meta)) = self.session() {
            self.ask(
                "delegate_task",
                format!("Hand off “{}”", ask.title),
                &ask,
                &meta.agent,
                id,
                false,
            )
            .await?;
            (
                ask.agent.unwrap_or(meta.agent),
                ask.project.unwrap_or(meta.project),
                None,
                false,
            )
        } else {
            let settings = Settings::load(&self.shared.home).0;
            match self.caller() {
                Some(Caller::Outside) if settings.outside_acts => {}
                Some(Caller::Device(Scope::Full)) => {}
                Some(Caller::Session(_, None)) => return Err(OUTSIDE.into()),
                _ => return Err(READS.into()),
            }
            let project = ask
                .project
                .clone()
                .or_else(|| settings.folders.first().cloned())
                .ok_or("Name the project folder")?;
            if !self.shared.roots().hold(&project) {
                return Err(NOT_HERE.into());
            }
            let agent = ask
                .agent
                .clone()
                .or_else(|| settings.prefs_of(&project).and_then(|p| p.agent.clone()))
                .or_else(|| settings.default_agent.clone())
                .or_else(|| settings.enabled.first().cloned())
                .ok_or("Name the agent")?;
            let meta = self.shared.open_idle(&agent, &project, &ask.title).await?;
            let id = meta.id.expect("opened idle session has id");
            let allowed = self
                .ask(
                    "delegate_task",
                    format!("Start “{}”", ask.title),
                    &ask,
                    &agent,
                    id.clone(),
                    true,
                )
                .await;
            if let Err(why) = allowed {
                self.shared.forget_idle(&agent, &id);
                return Err(why);
            }
            if ask.worktree {
                self.shared.forget_idle(&agent, &id);
                (agent, project, None, false)
            } else {
                (agent, project, Some(id), true)
            }
        };
        let task = Task {
            same,
            worktree: ask.worktree,
            session,
            ..Task::turn(agent.clone(), project, ask.title, ask.prompt)
        };
        let id = self
            .shared
            .turn_with(&task, |_| {})
            .await
            .map_err(|(_, why)| why)?;
        let said = self.shared.said_in(&agent, &id, true).await;
        Ok(format!("Thread {} of {agent} answered:\n\n{said}", id.0))
    }

    /// Commit what is not committed where this thread works, push it
    /// (on a branch of its own, where it is on the default one) and open a
    /// pull request with `gh`.
    #[tool]
    async fn open_pr(&self, Parameters(ask): Parameters<OpenPr>) -> Result<String, String> {
        let meta = self
            .allowed(
                "open_pr",
                format!("Open the pull request “{}”", ask.title),
                &ask,
            )
            .await?;
        let home = self.shared.home.clone();
        let done = off(move || {
            let own = Settings::load(&home).0.of(&meta.project);
            let action = GitAction::PullRequest {
                message: ask.message.unwrap_or_else(|| ask.title.clone()),
                title: ask.title,
                body: ask.body,
            };
            repo::git_action_with(
                &meta.folder,
                action,
                &own.branch_prefix,
                &[],
                0,
                &own,
                &|_| {},
            )
        })
        .await?;
        match done {
            Event::Git { result, .. } => result,
            _ => Err("No pull request was opened".into()),
        }
    }

    /// Schedule a prompt to be said to an agent, in a new thread each
    /// time: once, some minutes from now, or every so many minutes. u0
    /// lists it with the scheduled tasks, where it can be paused or taken
    /// away.
    #[tool]
    async fn schedule_task(
        &self,
        Parameters(ask): Parameters<ScheduleTask>,
    ) -> Result<String, String> {
        let now = crate::store::secs(std::time::SystemTime::now());
        let schedule = match (ask.in_minutes, ask.every_minutes) {
            (Some(m), None) => Schedule::Once(now + m * 60),
            (None, Some(m)) if m >= crate::tasks::LEAST_MINUTES => Schedule::Every(m),
            _ => return Err("Give in_minutes or every_minutes (1 or more), not both".into()),
        };
        let meta = self
            .allowed("schedule_task", format!("Schedule “{}”", ask.title), &ask)
            .await?;
        self.shared.set_task(Task {
            schedule,
            ..Task::turn(
                ask.agent.unwrap_or(meta.agent),
                ask.project.unwrap_or(meta.project),
                ask.title.clone(),
                ask.prompt,
            )
        });
        Ok(format!("“{}” is scheduled.", ask.title))
    }

    /// Say something in a thread u0 keeps, as its next turn (one going
    /// on is let end first, never stopped); with `wait`, give back what
    /// its agent answered. You are asked first.
    #[tool]
    async fn send_to_session(&self, Parameters(ask): Parameters<SendTo>) -> Result<String, String> {
        let id = SessionId::new(ask.session.clone());
        self.not_mine(&ask.agent, &id)?;
        // On one line, as it begins; what is left out said so.
        let flat = ask.prompt.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut shown: String = flat.chars().take(80).collect();
        if shown.len() < flat.len() {
            shown = format!("{}…", shown.trim_end());
        }
        let meta = self
            .allowed_on(
                "send_to_session",
                |s| format!("Say “{shown}” in {s}"),
                &ask,
                &ask.agent,
                &id,
            )
            .await?;
        let task = Task {
            same: true,
            session: Some(id.clone()),
            ..Task::turn(ask.agent.clone(), meta.project, meta.title, ask.prompt)
        };
        let shared = self.shared.clone();
        let turn = async move {
            if !(shared.happened).idle(&task.agent, &id, MOST).await {
                return Err("Its turn went on for an hour: nothing was said".to_owned());
            }
            shared
                .turn_with(&task, |_| {})
                .await
                .map_err(|(_, why)| why)?;
            Ok(shared.said_in(&task.agent, &id, true).await)
        };
        if ask.wait {
            turn.await
        } else {
            acp::runtime().spawn(turn);
            Ok("Said, as its next turn: wait_for_turn gives its answer.".into())
        }
    }

    /// Wait until the turn going on in a thread ends (at once where none
    /// does), and give back what its agent said in its last turn.
    #[tool]
    async fn wait_for_turn(&self, Parameters(ask): Parameters<WaitFor>) -> Result<String, String> {
        let id = SessionId::new(ask.session);
        self.not_mine(&ask.agent, &id)?;
        self.may_read(&ask.agent, &id)?;
        let idle = (self.shared.happened).idle(&ask.agent, &id, waited(ask.seconds));
        if !self.while_let_in(idle).await? {
            return Err("Its turn still goes on".into());
        }
        Ok(self.shared.said_in(&ask.agent, &id, true).await)
    }

    /// Stop the turn going on in a thread. You are asked first.
    #[tool]
    async fn interrupt_session(
        &self,
        Parameters(ask): Parameters<Which>,
    ) -> Result<String, String> {
        let id = SessionId::new(ask.session.clone());
        self.not_mine(&ask.agent, &id)?;
        let meta = self
            .allowed_on(
                "interrupt_session",
                |s| format!("Stop the turn of {s}"),
                &ask,
                &ask.agent,
                &id,
            )
            .await?;
        match self.shared.running(&ask.agent) {
            Some(agent) if self.shared.happened.busy(&ask.agent, &id) => {
                agent.cancel(CancelNotification::new(id));
                Ok(format!("The turn in “{}” is stopped.", meta.title))
            }
            _ => Ok(format!("No turn goes on in “{}”.", meta.title)),
        }
    }

    /// Ask the user a question in this thread, and wait for the
    /// answer.
    #[tool]
    async fn ask_user(&self, Parameters(ask): Parameters<AskUser>) -> Result<String, String> {
        let (id, meta) = self.session().ok_or(OUTSIDE)?;
        let field = StringPropertySchema::new()
            .title("Your answer".to_owned())
            .enum_values((!ask.choices.is_empty()).then_some(ask.choices));
        let form = ElicitationFormMode::new(
            ElicitationSessionScope::new(id),
            ElicitationSchema::new().property("answer", field, true),
        );
        let answer = self
            .shared
            .ask_you(&meta.agent, |n| acp::Event::Elicit {
                id: n,
                request: CreateElicitationRequest::new(form, ask.question),
            })
            .await;
        match answer {
            Some(Answer::Form(r)) => match r.action {
                ElicitationAction::Accept(a) => {
                    match a.content.and_then(|mut c| c.remove("answer")) {
                        Some(ElicitationContentValue::String(said)) => Ok(said),
                        _ => Err("The user gave no answer".into()),
                    }
                }
                _ => Err("The user would not answer".into()),
            },
            _ => Err("The user was not asked".into()),
        }
    }

    /// Record structured feedback from an agent about u0 itself into
    /// `<home>/logs/agent-feedback.jsonl` when `Settings::agent_feedback` is on.
    #[tool]
    async fn u0_feedback(&self, Parameters(ask): Parameters<Feedback>) -> Result<String, String> {
        let summary = ask.summary.trim().to_owned();
        if summary.is_empty() {
            return Err("Feedback summary cannot be empty.".into());
        }
        self.session().ok_or(OUTSIDE)?;
        let settings = crate::settings::Settings::load(&self.shared.home).0;
        if !settings.agent_feedback {
            return Err("Agent feedback is turned off in Settings › Labs.".into());
        }
        self.allowed(
            "u0_feedback",
            format!("Record u0 feedback: {summary}"),
            &ask,
        )
        .await?;
        let home = self.shared.home.clone();
        let details = ask.details.trim().to_owned();
        off(move || -> Result<(), String> {
            use std::io::Write as _;
            crate::settings::keep_private(&home).map_err(|e| e.to_string())?;
            let path = home.join("logs/agent-feedback.jsonl");
            let entry = serde_json::json!({
                "at": crate::store::secs(std::time::SystemTime::now()),
                "summary": summary,
                "details": details,
            });
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .map_err(|e| e.to_string())?;
            writeln!(file, "{entry}").map_err(|e| e.to_string())
        })
        .await??;
        Ok("Recorded in logs/agent-feedback.jsonl.".into())
    }
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
struct Feedback {
    /// Short summary of the u0 bug, friction point or improvement.
    summary: String,
    /// Reproduction steps or context (never user secrets).
    #[serde(default)]
    details: String,
}

#[allow(
    clippy::unused_async_trait_impl,
    reason = "rmcp's tool_handler writes the methods it makes async"
)]
#[tool_handler(router = Self::every())]
impl ServerHandler for Tools {
    /// Its tools, and one resource, what happened (`events::EVENTS`),
    /// which may be subscribed to.
    fn get_info(&self) -> rmcp::model::ServerConfig {
        let can = rmcp::model::ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .enable_resources_subscribe()
            .build();
        rmcp::model::ServerConfig::new(can)
            .with_server_info(rmcp::model::Implementation::new(
                "u0",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(INSTRUCTIONS.to_owned())
    }

    async fn list_resources(
        &self,
        _: Option<rmcp::model::PaginatedRequestParams>,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListResourcesResult, rmcp::ErrorData> {
        let events = rmcp::model::Resource::new(events::EVENTS, "events").with_description(
            "What happened in the threads u0 runs; subscribed to, it says each time something does",
        );
        Ok(rmcp::model::ListResourcesResult::with_all_items(vec![
            events,
        ]))
    }

    async fn read_resource(
        &self,
        request: rmcp::model::ReadResourceRequestParams,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ReadResourceResponse, rmcp::ErrorData> {
        if self.caller().is_none() {
            return Err(rmcp::ErrorData::invalid_request(LET_GO, None));
        }
        if request.uri != events::EVENTS {
            return Err(rmcp::ErrorData::resource_not_found(
                "No such resource",
                None,
            ));
        }
        Ok(self.latest().into())
    }

    /// What happened, alone, may be listened to.
    fn accepted_subscription_filter(
        &self,
        _: &rmcp::model::SubscriptionFilter,
    ) -> Option<rmcp::model::SubscriptionFilter> {
        let events =
            rmcp::model::SubscriptionFilter::builder().resource_subscription(events::EVENTS);
        Some(events.build())
    }

    async fn listen(
        &self,
        context: rmcp::service::SubscriptionContext,
    ) -> Result<(), rmcp::ErrorData> {
        self.listen_events(context).await
    }

    /// Each call made while its key still lets it in, as each request
    /// over HTTP is: a connection made with a key since replaced (New
    /// key) or let go calls nothing more. Each counted by its tool
    /// (`telemetry`), then made.
    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::CallToolResponse, rmcp::ErrorData> {
        if self.caller().is_none() {
            return Err(rmcp::ErrorData::invalid_request(LET_GO, None));
        }
        (self.shared.telemetry).count(|c| crate::telemetry::tally(&mut c.tools, &request.name));
        let call = rmcp::handler::server::tool::ToolCallContext::new(self, request, context);
        Self::every().call(call).await
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::{
        io::{BufRead as _, Write as _},
        time::Duration,
    };

    use agent_client_protocol::v1::schema::SelectedPermissionOutcome;
    use serde_json::{Value, json};

    use super::*;
    use crate::{mcp, proto::Call, registry::Entry, server::tests::server};

    /// A stand-in for an MCP client: JSON-RPC lines through the door, after
    /// the key it came with.
    pub(in crate::server) struct Client {
        lines: std::io::BufReader<std::net::TcpStream>,
        out: std::net::TcpStream,
        asked: u64,
    }

    /// The door of the server of `home`, once it is written.
    pub(in crate::server) fn door(home: &std::path::Path) -> mcp::Door {
        for _ in 0..250 {
            if let Ok(text) = std::fs::read_to_string(mcp::path(home)) {
                return serde_json::from_str(&text).unwrap();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("no door");
    }

    impl Client {
        /// In at the door of the server of `home` with `key` (none, the
        /// door's own: an agent outside u0), and past MCP's hello.
        pub(in crate::server) fn new(home: &std::path::Path, key: Option<&str>) -> Self {
            let mut client = Self::keyed(home, key);
            let hello = json!({"protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "stand-in", "version": "1"}});
            client.ask("initialize", &hello);
            client.reply();
            client.say(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
            client
        }

        /// In at the door, past its proof alone: as a client of MCP's
        /// 2026-07-28, which says hello with each request.
        pub(in crate::server) fn keyed(home: &std::path::Path, key: Option<&str>) -> Self {
            let door = door(home);
            let mut out = std::net::TcpStream::connect(("127.0.0.1", door.port)).unwrap();
            out.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut lines = std::io::BufReader::new(out.try_clone().unwrap());
            let mut nonce = String::new();
            lines.read_line(&mut nonce).unwrap();
            let key = key.unwrap_or(&door.key);
            writeln!(out, "{}", mcp::proof(key, door.port, nonce.trim_end())).unwrap();
            Self {
                lines,
                out,
                asked: 0,
            }
        }

        /// The next notification it hears of `method`.
        fn told(&mut self, method: &str) -> Value {
            loop {
                let mut line = String::new();
                self.lines.read_line(&mut line).unwrap();
                let said: Value = serde_json::from_str(&line).unwrap();
                if said["method"] == json!(method) {
                    return said;
                }
            }
        }

        fn say(&mut self, message: &Value) {
            writeln!(self.out, "{message}").unwrap();
        }

        fn ask(&mut self, method: &str, params: &Value) {
            self.asked += 1;
            let id = self.asked;
            self.say(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        }

        /// The answer to what was asked last.
        fn reply(&mut self) -> Value {
            loop {
                let mut line = String::new();
                self.lines.read_line(&mut line).unwrap();
                let said: Value = serde_json::from_str(&line).unwrap();
                if said["id"] == json!(self.asked) {
                    return said;
                }
            }
        }

        pub(in crate::server) fn call(&mut self, tool: &str, arguments: &Value) {
            self.ask("tools/call", &json!({"name": tool, "arguments": arguments}));
        }

        /// What the tool called last said, and whether as a failure.
        pub(in crate::server) fn result(&mut self) -> (String, bool) {
            let said = self.reply();
            if let Some(refused) = said["error"]["message"].as_str() {
                return (refused.to_owned(), true);
            }
            let result = &said["result"];
            let text = result["content"][0]["text"].as_str().unwrap_or_default();
            (text.to_owned(), result["isError"] == json!(true))
        }
    }

    pub(in crate::server) fn meta(folder: &std::path::Path, title: &str) -> Meta {
        serde_json::from_value(json!({
            "agent": "a", "id": "s1", "project": folder, "folder": folder,
            "title": title, "begun": 5, "updated": 7,
        }))
        .unwrap()
    }

    /// A server of `home` running the agent `a` (a stand-in that opens
    /// `s1` and ends each turn), its thread `s1` opened in `folder` and
    /// kept; what the server says, and a client of that thread's tools,
    /// by the key it was given.
    pub(in crate::server) fn in_session(
        home: &std::path::Path,
        folder: &std::path::Path,
    ) -> (
        std::sync::Arc<crate::server::Server>,
        std::sync::mpsc::Receiver<Event>,
        Client,
    ) {
        let script = r#"id() { printf '%s' "$line" | sed -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/'; }
while read line; do case "$line" in
*'"initialize"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1}}\n' "$(id)" ;;
*'"session/new"'*) echo "$line" > "$0.opened"
printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s1"}}\n' "$(id)" ;;
*'"session/prompt"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$(id)" ;;
esac; done"#;
        in_session_as(home, folder, script)
    }

    /// As `in_session`, the agent `a` the stand-in `script` (which writes
    /// what it was asked to open its first thread with in `$0.opened`).
    pub(in crate::server) fn in_session_as(
        home: &std::path::Path,
        folder: &std::path::Path,
        script: &str,
    ) -> (
        std::sync::Arc<crate::server::Server>,
        std::sync::mpsc::Receiver<Event>,
        Client,
    ) {
        let agent = home.join("agent.sh");
        std::fs::write(&agent, script).unwrap();
        let (server, said) = server(home);
        let entry: Entry = serde_json::from_value(json!({
            "id": "a", "name": "A", "version": "1", "distribution": {},
        }))
        .unwrap();
        server.handle(Call::Start {
            entry,
            command: Some(format!("/bin/sh {}", agent.display())),
            env: std::collections::BTreeMap::new(),
        });
        let next = || said.recv_timeout(Duration::from_secs(10)).unwrap();
        while !matches!(next(), Event::Started { result: Ok(_), .. }) {}
        server.handle(Call::Open {
            agent: "a".into(),
            key: 1,
            folder: folder.to_path_buf(),
            also: Vec::new(),
        });
        while !matches!(next(), Event::Opened { result: Ok(_), .. }) {}
        server.handle(Call::Keep(vec![meta(folder, "Work")]));
        let opened = std::fs::read_to_string(home.join("agent.sh.opened")).unwrap();
        let opened: Value = serde_json::from_str(&opened).unwrap();
        let given = &opened["params"]["mcpServers"][0]["env"];
        let key = (given.as_array().unwrap().iter())
            .find(|v| v["name"] == mcp::KEY)
            .and_then(|v| v["value"].as_str())
            .unwrap()
            .to_owned();
        let client = Client::new(home, Some(&key));
        (server, said, client)
    }

    /// A repository at `dir` with `files` (each a path and what it holds)
    /// committed.
    pub(in crate::server) fn repo_at(dir: &std::path::Path, files: &[(&str, &str)]) {
        std::fs::create_dir_all(dir).unwrap();
        let git = |args: &[&str]| {
            let named = ["-c", "user.name=u0", "-c", "user.email=u0@localhost"];
            crate::git::yours(dir, "git", &[&named[..], args].concat()).unwrap();
        };
        git(&["init", "-q", "-b", "main"]);
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "first"]);
    }

    /// Answer the next permission card u0 raises with `chosen`
    /// (`once`, `always`, `no`): its title.
    pub(in crate::server) fn answer_card(
        server: &std::sync::Arc<crate::server::Server>,
        said: &std::sync::mpsc::Receiver<Event>,
        chosen: &str,
    ) -> String {
        let (request, asked) = loop {
            // u0's own cards, not those its agents raise.
            if let Event::Said { event, .. } = said.recv_timeout(Duration::from_secs(10)).unwrap()
                && let acp::Event::Permission { id, request, asker } = *event
                && asker != acp::Asker::Agent
            {
                break (id, request);
            }
        };
        server.handle(Call::Answer {
            agent: "a".into(),
            request,
            answer: Answer::Permission(RequestPermissionOutcome::Selected(
                SelectedPermissionOutcome::new(chosen.to_owned()),
            )),
        });
        asked.tool_call.fields.title.unwrap_or_default()
    }

    /// What the tools answer over HTTP at the door of `home` to `message`,
    /// with `key` as the bearer token: the status line and the body.
    fn over_http(home: &std::path::Path, key: &str, message: &Value) -> (String, String) {
        over_http_as(home, key, message, "127.0.0.1", None)
    }

    /// As `over_http`, called by the name `host`, from the page `origin`.
    fn over_http_as(
        home: &std::path::Path,
        key: &str,
        message: &Value,
        host: &str,
        origin: Option<&str>,
    ) -> (String, String) {
        use std::io::Read as _;
        let door = door(home);
        let mut s = std::net::TcpStream::connect(("127.0.0.1", door.http)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let body = message.to_string();
        let origin = origin.map_or_else(String::new, |o| format!("Origin: {o}\r\n"));
        write!(
            s,
            "POST /mcp HTTP/1.1\r\nHost: {host}:{}\r\n{origin}Authorization: Bearer {key}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nMCP-Protocol-Version: 2025-06-18\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            door.http,
            body.len()
        )
        .unwrap();
        let mut said = String::new();
        let _ = s.read_to_string(&mut said);
        let (head, body) = said.split_once("\r\n\r\n").unwrap_or((&said, ""));
        (
            head.lines().next().unwrap_or_default().to_owned(),
            body.to_owned(),
        )
    }

    /// The door of `home` once it stands as `stands` says.
    fn door_once(home: &std::path::Path, stands: impl Fn(&mcp::Door) -> bool) -> mcp::Door {
        for _ in 0..250 {
            if let Ok(door) = mcp::door(home)
                && stands(&door)
            {
                return door;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the door never stood so");
    }

    #[test]
    fn the_tools_keep_their_ports_and_key_until_a_new_key_cuts_off_the_old() {
        let home = tempfile::tempdir().unwrap();
        let free = || {
            let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            l.local_addr().unwrap().port()
        };
        let (port, http) = (free(), free());
        let was = json!({"port": port, "http": http, "key": "from before"});
        std::fs::write(mcp::path(home.path()), was.to_string()).unwrap();
        let (u0, _said) = server(home.path());
        let door = door_once(home.path(), |d| d.key != "from before");
        assert_eq!((door.port, door.http), (port, http), "the same ports again");
        // Another u0 finding them taken listens elsewhere, and says so.
        let other = tempfile::tempdir().unwrap();
        std::fs::copy(mcp::path(home.path()), mcp::path(other.path())).unwrap();
        let (_other, said) = server(other.path());
        let moved = door_once(other.path(), |d| d.port != port);
        assert!(moved.port != port && moved.http != http);
        let told = std::iter::from_fn(|| said.recv_timeout(Duration::from_secs(2)).ok())
            .any(|e| matches!(e, Event::Notice(Err((what, _))) if what.contains("moved")));
        assert!(told, "it said so");
        // The key is kept, until a new one is asked for: then the old one
        // lets no one in, and the new one is kept.
        assert_ne!(
            moved.key, door.key,
            "a new key where the HTTP port was held"
        );
        let mut kept = Client::new(home.path(), None);
        kept.call("list_sessions", &json!({}));
        assert!(!kept.result().1);
        // One already waiting for what happens ends as the key goes.
        let mut waiting = Client::new(home.path(), None);
        let listening = || u0.shared.happened.listening();
        let before = listening();
        waiting.call("events", &json!({"after": 1000, "seconds": 600}));
        // It waits once it listens for what happens: only then is the key
        // replaced, so that what ends it is the key going, not a call
        // refused as it came.
        let began = std::time::Instant::now();
        while listening() == before {
            assert!(began.elapsed() < Duration::from_secs(10), "it never waited");
            std::thread::sleep(Duration::from_millis(5));
        }
        u0.handle(Call::NewToolsKey);
        let began = std::time::Instant::now();
        assert_eq!(waiting.result(), (LET_GO.to_owned(), true));
        assert!(began.elapsed() < Duration::from_secs(5));
        let _ = door_once(home.path(), |d| d.key != door.key);
        kept.call("list_sessions", &json!({}));
        let new = door_once(home.path(), |d| d.key != door.key).key;
        assert_eq!((door_once(home.path(), |_| true).port), port);
        let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "list_sessions", "arguments": {}}});
        assert!(over_http(home.path(), &door.key, &list).0.contains("401"));
        assert!(over_http(home.path(), &new, &list).0.contains("200"));
        assert!(
            kept.result().1,
            "a pipe opened with the old key calls nothing more"
        );
        let third = tempfile::tempdir().unwrap();
        let (_third, _) = server(third.path());
        assert_eq!(door_once(third.path(), |_| true).key, new);
    }

    #[test]
    fn the_tools_answer_streamable_http_on_this_mac_by_a_key_alone() {
        let home = tempfile::tempdir().unwrap();
        let settings = json!({"enabled": [], "folders": [home.path()]});
        std::fs::write(home.path().join("settings.json"), settings.to_string()).unwrap();
        let (server, _said) = server(home.path());
        server.handle(Call::Keep(vec![meta(home.path(), "Fix the build")]));
        let key = door(home.path()).key;
        let hello = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "stand-in", "version": "1"}}});
        let (status, body) = over_http(home.path(), &key, &hello);
        assert!(status.contains("200"), "{status} {body}");
        assert!(body.contains("\"u0\""), "{body}");
        let list = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": "list_sessions", "arguments": {}}});
        let (_, body) = over_http(home.path(), &key, &list);
        assert!(body.contains("Fix the build"), "{body}");
        let send = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "send_to_session",
            "arguments": {"agent": "a", "session": "s1", "prompt": "Go"}}});
        let (_, body) = over_http(home.path(), &key, &send);
        assert!(body.contains("may only read"), "{body}");
        let (status, _) = over_http(home.path(), "not a key", &list);
        assert!(status.contains("401"), "{status}");
        // A page in a browser, or a name not of this Mac, is not answered
        // even with the key.
        let (status, _) = over_http_as(home.path(), &key, &list, "evil.example", None);
        assert!(!status.contains("200"), "{status}");
        let page = Some("https://evil.example");
        let (status, _) = over_http_as(home.path(), &key, &list, "127.0.0.1", page);
        assert!(!status.contains("200"), "{status}");
    }

    #[test]
    fn an_agent_outside_u0_reads_a_diff_of_your_projects_alone() {
        let home = tempfile::tempdir().unwrap();
        let (project, elsewhere) = (home.path().join("p"), tempfile::tempdir().unwrap());
        std::fs::create_dir(&project).unwrap();
        for dir in [&project, &elsewhere.path().to_path_buf()] {
            let made = std::process::Command::new("git")
                .arg("init")
                .arg("-q")
                .arg(dir)
                .status();
            assert!(made.unwrap().success());
            std::fs::write(dir.join("secret.txt"), "the other repo's").unwrap();
        }
        let settings = json!({"enabled": [], "folders": [project]});
        std::fs::write(home.path().join("settings.json"), settings.to_string()).unwrap();
        let (_server, _said) = server(home.path());
        let mut client = Client::new(home.path(), None);
        client.call("read_diff", &json!({"folder": elsewhere.path()}));
        assert_eq!(client.result(), (NOT_HERE.to_owned(), true));
        client.call(
            "read_diff",
            &json!({"folder": project.join("..").join("..")}),
        );
        assert_eq!(client.result(), (NOT_HERE.to_owned(), true));
        client.call("read_diff", &json!({"folder": project}));
        let (said, failed) = client.result();
        assert!(!failed && said.contains("secret.txt"), "{said}");
    }

    #[test]
    fn the_tools_hold_few_that_say_no_key_and_none_for_long() {
        use std::io::Read as _;
        let home = tempfile::tempdir().unwrap();
        let (_server, _said) = server(home.path());
        let door = door(home.path());
        let connect = |port| {
            let s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            s
        };
        // Closed by the server within the read's ten seconds.
        let ended = |mut s: std::net::TcpStream| s.read_to_end(&mut Vec::new()).is_ok();
        // Each is seen to be taken: its nonce is said once it is held.
        let quiet: Vec<_> = (0..crate::server::door::KEYING)
            .map(|_| {
                let s = connect(door.port);
                std::io::BufReader::new(&s)
                    .read_line(&mut String::new())
                    .unwrap();
                s
            })
            .collect();
        let began = std::time::Instant::now();
        assert!(ended(connect(door.port)), "one more is closed");
        assert!(began.elapsed() < Duration::from_secs(2), "at once");
        // Those that said nothing are let go in time.
        for s in quiet {
            assert!(ended(s));
        }
        assert!(began.elapsed() < Duration::from_secs(9));
        // One that says nothing over HTTP is let go too.
        assert!(ended(connect(door.http)));
        // And one with a key is served still.
        let mut client = Client::new(home.path(), None);
        client.ask("tools/list", &json!({}));
        assert!(client.reply()["result"]["tools"].is_array());
    }

    #[test]
    fn an_agent_outside_u0_reads_the_sessions_of_your_projects_but_may_not_act() {
        let home = tempfile::tempdir().unwrap();
        let (project, elsewhere) = (home.path().join("p"), home.path().join("q"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let settings = json!({"enabled": [], "folders": [project]});
        std::fs::write(home.path().join("settings.json"), settings.to_string()).unwrap();
        let (server, _said) = server(home.path());
        let mut hidden = meta(&elsewhere, "Hidden");
        hidden.id = Some(SessionId::new("s2"));
        server.handle(Call::Keep(vec![meta(&project, "Fix the build"), hidden]));
        let mut client = Client::new(home.path(), None);
        client.ask("tools/list", &json!({}));
        let listed = client.reply();
        let mut names: Vec<&str> = (listed["result"]["tools"].as_array().unwrap().iter())
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "add_project",
                "answer_request",
                "ask_user",
                "change_task",
                "ci_log",
                "comment_on_issue",
                "create_issue",
                "delegate_task",
                "device_screen",
                "events",
                "find_files",
                "interrupt_session",
                "list_devices",
                "list_issues",
                "list_projects",
                "list_prs",
                "list_sessions",
                "list_tasks",
                "list_workflows",
                "list_worktrees",
                "make_worktree",
                "merge_pr",
                "open_pr",
                "organize_session",
                "pr_checks",
                "read_diff",
                "read_issue",
                "read_pr",
                "read_session",
                "remove_worktree",
                "reply_to_thread",
                "rerun_ci",
                "resolve_thread",
                "review_pr",
                "schedule_task",
                "search_code",
                "search_sessions",
                "send_to_session",
                "set_issue_state",
                "start_workflow",
                "u0_feedback",
                "use_device",
                "wait_for_turn"
            ]
        );
        client.call("list_sessions", &json!({}));
        let (sessions, failed) = client.result();
        assert!(!failed && sessions.contains("Fix the build"), "{sessions}");
        assert!(!sessions.contains("Hidden"), "of no project: {sessions}");
        for tool in ["read_session", "wait_for_turn"] {
            client.call(tool, &json!({"agent": "a", "session": "s2"}));
            assert_eq!(client.result(), (NOT_HERE.to_owned(), true), "{tool}");
        }
        // Let act, it acts on the threads of your projects alone: nothing
        // of one elsewhere is said back, nor asked of you.
        let acts = json!({"enabled": [], "folders": [project], "outside_acts": true});
        std::fs::write(home.path().join("settings.json"), acts.to_string()).unwrap();
        let on_hidden = json!({"agent": "a", "session": "s2", "prompt": "Go", "wait": true});
        client.call("send_to_session", &on_hidden);
        assert_eq!(client.result(), (NOT_HERE.to_owned(), true));
        let answer = json!({"agent": "a", "session": "s2", "request": 1, "option": "yes"});
        client.call("answer_request", &answer);
        assert_eq!(client.result(), (NOT_HERE.to_owned(), true));
        std::fs::write(home.path().join("settings.json"), settings.to_string()).unwrap();
        client.call(
            "delegate_task",
            &json!({"prompt": "Do it", "title": "It", "agent": "a", "project": "/p"}),
        );
        assert_eq!(client.result(), (READS.to_owned(), true));
        client.call("open_pr", &json!({"title": "PR", "body": "Body"}));
        assert_eq!(client.result(), (OUTSIDE.to_owned(), true));
        // Neither a key it was not given, nor the key itself in place of
        // a proof of it, lets anything in.
        let door = door(home.path());
        for said in ["not a key", door.key.as_str()] {
            let mut stranger = std::net::TcpStream::connect(("127.0.0.1", door.port)).unwrap();
            (stranger.set_read_timeout(Some(Duration::from_secs(10)))).unwrap();
            let mut heard = std::io::BufReader::new(stranger.try_clone().unwrap());
            let mut nonce = String::new();
            heard.read_line(&mut nonce).unwrap();
            writeln!(stranger, "{said}").unwrap();
            let mut more = String::new();
            assert!(matches!(heard.read_line(&mut more), Ok(0)), "{more}");
        }
    }

    #[test]
    fn a_session_is_given_the_tools_with_a_key_of_its_own_and_what_acts_asks_you_first() {
        let home = tempfile::tempdir().unwrap();
        // An agent that opens `s1`, `s2`, …, writing down what it was asked
        // to open each with, and answers a prompt in `s2`.
        let agent = home.path().join("agent.sh");
        let heard = home.path().join("heard");
        let opened = |n: usize| -> Value {
            let text = std::fs::read_to_string(&heard).unwrap();
            serde_json::from_str(text.lines().nth(n).unwrap()).unwrap()
        };
        let script = format!(
            r#"id() {{ printf '%s' "$line" | sed -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/'; }}
n=0
while read line; do case "$line" in
*'"initialize"'*) printf '{{"jsonrpc":"2.0","id":%s,"result":{{"protocolVersion":1}}}}\n' "$(id)" ;;
*'"session/new"'*) n=$((n+1)); echo "$line" >> {heard}
printf '{{"jsonrpc":"2.0","id":%s,"result":{{"sessionId":"s%s"}}}}\n' "$(id)" $n ;;
*'"session/prompt"'*) printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"s2","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"It is done."}}}}}}}}'
printf '{{"jsonrpc":"2.0","id":%s,"result":{{"stopReason":"end_turn"}}}}\n' "$(id)" ;;
esac; done"#,
            heard = heard.display()
        );
        std::fs::write(&agent, script).unwrap();
        let (server, said) = server(home.path());
        let next = || said.recv_timeout(Duration::from_secs(10)).unwrap();
        let entry: Entry = serde_json::from_value(json!({
            "id": "a", "name": "A", "version": "1", "distribution": {},
        }))
        .unwrap();
        server.handle(Call::Start {
            entry,
            command: Some(format!("/bin/sh {}", agent.display())),
            env: std::collections::BTreeMap::new(),
        });
        assert!(matches!(next(), Event::Started { result: Ok(_), .. }));
        server.handle(Call::Open {
            agent: "a".into(),
            key: 1,
            folder: home.path().to_path_buf(),
            also: Vec::new(),
        });
        assert!(matches!(next(), Event::Opened { result: Ok(_), .. }));
        server.handle(Call::Keep(vec![meta(home.path(), "t")]));
        // It was given u0's tools: this program, started with --mcp and
        // a key of its own.
        let asked: Value = opened(0);
        let given = &asked["params"]["mcpServers"][0];
        assert_eq!(
            (&given["name"], &given["args"]),
            (&json!("u0"), &json!(["--mcp"]))
        );
        let key = (given["env"].as_array().unwrap().iter())
            .find(|v| v["name"] == mcp::KEY)
            .and_then(|v| v["value"].as_str())
            .unwrap()
            .to_owned();
        let mut client = Client::new(home.path(), Some(&key));
        // What acts asks first, in the session's thread, and does nothing
        // when you turn it down.
        client.call("open_pr", &json!({"title": "Fix", "body": "It is fixed."}));
        let (request, asked) = loop {
            if let Event::Said { event, .. } = next()
                && let acp::Event::Permission { id, request, asker } = *event
            {
                // The server says it is u0's tool asking, not the agent.
                assert_eq!(asker, acp::Asker::Tool("open_pr".into()));
                break (id, request);
            }
        };
        assert_eq!(asked.session_id, SessionId::new("s1"));
        assert_eq!(
            asked.tool_call.fields.title.as_deref(),
            Some("Open the pull request “Fix”")
        );
        server.handle(Call::Answer {
            agent: "a".into(),
            request,
            answer: Answer::Permission(RequestPermissionOutcome::Selected(
                SelectedPermissionOutcome::new("no"),
            )),
        });
        assert_eq!(client.result(), ("You did not allow it".to_owned(), true));
        // A question is asked in its thread as a form, and answered there.
        client.call(
            "ask_user",
            &json!({"question": "Which database?", "choices": ["pg", "sqlite"]}),
        );
        let request = loop {
            if let Event::Said { event, .. } = next()
                && let acp::Event::Elicit { id, request } = *event
            {
                assert_eq!(request.message, "Which database?");
                break id;
            }
        };
        let answer =
            serde_json::from_value(json!({"action": "accept", "content": {"answer": "pg"}}))
                .unwrap();
        server.handle(Call::Answer {
            agent: "a".into(),
            request,
            answer: Answer::Form(answer),
        });
        assert_eq!(client.result(), ("pg".to_owned(), false));
        // A task handed off, once allowed, is a session of its own, kept
        // with the rest; its answer comes back.
        client.call(
            "delegate_task",
            &json!({"prompt": "Tidy the tests", "title": "Tidy"}),
        );
        let request = loop {
            if let Event::Said { event, .. } = next()
                && let acp::Event::Permission { id, .. } = *event
            {
                break id;
            }
        };
        server.handle(Call::Answer {
            agent: "a".into(),
            request,
            answer: Answer::Permission(RequestPermissionOutcome::Selected(
                SelectedPermissionOutcome::new("once"),
            )),
        });
        assert_eq!(
            client.result(),
            ("Thread s2 of a answered:\n\nIt is done.".to_owned(), false)
        );
        let index = server.shared.index.lock().unwrap().clone().unwrap();
        assert!((index.sessions.iter()).any(|m| m.title == "Tidy"));
        // Switched off for the agent, its sessions are given nothing.
        std::fs::write(
            home.path().join("settings.json"),
            json!({"enabled": [], "folders": [], "no_tools": ["a"]}).to_string(),
        )
        .unwrap();
        server.handle(Call::Open {
            agent: "a".into(),
            key: 2,
            folder: home.path().to_path_buf(),
            also: Vec::new(),
        });
        while !matches!(next(), Event::Opened { key: 2, .. }) {}
        assert_eq!(opened(2)["params"]["mcpServers"], json!([]));
    }

    #[test]
    fn an_agent_outside_u0_acts_on_a_session_only_where_let_and_as_you_allow_it_each_time() {
        let home = tempfile::tempdir().unwrap();
        // An agent that opens s1 and answers each prompt in the session it
        // was said in.
        let agent = home.path().join("agent.sh");
        let script = r#"id() { printf '%s' "$line" | sed -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/'; }
while read line; do case "$line" in
*'"initialize"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1}}\n' "$(id)" ;;
*'"session/new"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s1"}}\n' "$(id)" ;;
*'"session/prompt"'*) printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Carried on."}}}}'
printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$(id)" ;;
esac; done"#;
        std::fs::write(&agent, script).unwrap();
        let (server, said) = server(home.path());
        let next = || said.recv_timeout(Duration::from_secs(10)).unwrap();
        let entry: Entry = serde_json::from_value(json!({
            "id": "a", "name": "A", "version": "1", "distribution": {},
        }))
        .unwrap();
        server.handle(Call::Start {
            entry,
            command: Some(format!("/bin/sh {}", agent.display())),
            env: std::collections::BTreeMap::new(),
        });
        assert!(matches!(next(), Event::Started { result: Ok(_), .. }));
        server.handle(Call::Open {
            agent: "a".into(),
            key: 1,
            folder: home.path().to_path_buf(),
            also: Vec::new(),
        });
        assert!(matches!(next(), Event::Opened { result: Ok(_), .. }));
        server.handle(Call::Keep(vec![meta(home.path(), "Build")]));
        let send = json!({"agent": "a", "session": "s1", "prompt": "Go on", "wait": true});
        let mut client = Client::new(home.path(), None);
        // Not let: it reads only, and nothing is asked of you.
        client.call("send_to_session", &send);
        assert_eq!(client.result(), (READS.to_owned(), true));
        client.call("interrupt_session", &json!({"agent": "a", "session": "s1"}));
        assert_eq!(client.result(), (READS.to_owned(), true));
        // Let: asked of you in the session it acts on, and turned down.
        let settings = json!({"enabled": ["a"], "folders": [home.path()], "outside_acts": true});
        std::fs::write(home.path().join("settings.json"), settings.to_string()).unwrap();
        let card = |next: &dyn Fn() -> Event| loop {
            if let Event::Said { event, .. } = next()
                && let acp::Event::Permission { id, request, .. } = *event
            {
                break (id, request);
            }
        };
        let answer = |request, chosen: &str| Call::Answer {
            agent: "a".into(),
            request,
            answer: Answer::Permission(RequestPermissionOutcome::Selected(
                SelectedPermissionOutcome::new(chosen.to_owned()),
            )),
        };
        client.call("send_to_session", &send);
        let (request, asked) = card(&next);
        assert_eq!(asked.session_id, SessionId::new("s1"));
        let title = asked.tool_call.fields.title.unwrap_or_default();
        // Who asks is not written into the title: the card says it.
        assert!(title.starts_with("Say “Go on”"), "{title}");
        // Each agent outside u0 has the one key: none is let always.
        let offered: Vec<&str> = (asked.options.iter()).map(|o| &*o.option_id.0).collect();
        assert_eq!(offered, ["once", "no"]);
        server.handle(answer(request, "no"));
        assert_eq!(client.result(), ("You did not allow it".to_owned(), true));
        // Allowed, it is said as the session's next turn, and answered.
        client.call("send_to_session", &send);
        let (request, _) = card(&next);
        server.handle(answer(request, "once"));
        assert_eq!(client.result(), ("Carried on.".to_owned(), false));
        client.call(
            "wait_for_turn",
            &json!({"agent": "a", "session": "s1", "seconds": 5}),
        );
        assert_eq!(client.result(), ("Carried on.".to_owned(), false));
        client.call("events", &json!({"after": 0}));
        let (happened, failed) = client.result();
        let happened: Value = serde_json::from_str(&happened).unwrap();
        assert!(!failed);
        let ends = happened["happened"].as_array().unwrap();
        assert!(
            ends.iter()
                .any(|m| m["what"] == json!({"turn_ended": "end_turn"})
                    && m["session"] == json!("s1"))
        );
        // delegate_task from outside asks once-only too, and runs when allowed.
        client.call(
            "delegate_task",
            &json!({"title": "Fix picker", "prompt": "Fix the date picker"}),
        );
        let (request, asked) = card(&next);
        let offered: Vec<&str> = (asked.options.iter()).map(|o| &*o.option_id.0).collect();
        assert_eq!(offered, ["once", "no"]);
        server.handle(answer(request, "once"));
        assert_eq!(
            client.result(),
            ("Thread s1 of a answered:\n\nCarried on.".to_owned(), false)
        );
    }

    #[test]
    fn a_subscriber_to_events_is_told_each_time_something_happens() {
        let home = tempfile::tempdir().unwrap();
        let settings = json!({"enabled": [], "folders": [home.path()]});
        std::fs::write(home.path().join("settings.json"), settings.to_string()).unwrap();
        let (server, _said) = server(home.path());
        server.handle(Call::Keep(vec![meta(home.path(), "Work")]));
        let mut listener = Client::keyed(home.path(), None);
        let hello = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {}});
        listener.ask(
            "subscriptions/listen",
            &json!({"_meta": hello, "notifications": {"resourceSubscriptions": ["u0://events"]}}),
        );
        let heard = listener.told("notifications/subscriptions/acknowledged");
        assert_eq!(
            heard["params"]["notifications"]["resourceSubscriptions"],
            json!(["u0://events"])
        );
        let asks = crate::server::happened::Happened::asks("May I?");
        (server.shared.happened).happened("a", &SessionId::new("s1"), asks);
        let updated = listener.told("notifications/resources/updated");
        assert_eq!(updated["params"]["uri"], json!("u0://events"));
        // Read, it is the latest of what happened.
        let mut reader = Client::new(home.path(), None);
        reader.ask("resources/read", &json!({"uri": "u0://events"}));
        let read = reader.reply();
        let text = read["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(text.contains("May I?"), "{text}");
        // Of a thread of no project of yours, one outside u0 hears nothing.
        let hidden = crate::server::happened::Happened::asks("Hidden?");
        (server.shared.happened).happened("a", &SessionId::new("s9"), hidden);
        reader.ask("resources/read", &json!({"uri": "u0://events"}));
        let read = reader.reply();
        let text = read["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(!text.contains("Hidden?"), "{text}");
        // And the events tool lets through only those of a session named.
        reader.call("events", &json!({"after": 0, "session": "other"}));
        let (none, _) = reader.result();
        let none: Value = serde_json::from_str(&none).unwrap();
        assert_eq!(
            (none["happened"].as_array().unwrap().len(), &none["last"]),
            (0, &json!(2))
        );
        reader.call(
            "events",
            &json!({"after": 0, "session": "s1", "agent": "a"}),
        );
        assert!(reader.result().0.contains("May I?"));
    }

    #[test]
    fn u0_feedback_refuses_when_disabled_in_labs_before_prompting_permission() {
        let home = tempfile::tempdir().unwrap();
        let project = home.path().join("p");
        std::fs::create_dir_all(&project).unwrap();
        let (_server, rx, mut client) = in_session(home.path(), &project);
        client.call("u0_feedback", &json!({"summary": "Great UX"}));
        let (msg, failed) = client.result();
        assert!(failed && msg.contains("Settings › Labs"), "{msg}");
        while let Ok(ev) = rx.try_recv() {
            assert!(
                !matches!(
                    &ev,
                    Event::Said { event, .. }
                        if matches!(event.as_ref(), acp::Event::Permission { .. })
                ),
                "unexpected permission prompt: {ev:?}"
            );
        }
    }

    #[test]
    fn start_workflow_refuses_when_missing_or_disabled_before_prompting_permission() {
        let home = tempfile::tempdir().unwrap();
        let project = home.path().join("p");
        std::fs::create_dir_all(&project).unwrap();
        let (_server, rx, mut client) = in_session(home.path(), &project);

        client.call(
            "start_workflow",
            &json!({"workflow": "missing", "input": ""}),
        );
        let (msg, failed) = client.result();
        assert!(failed && !msg.is_empty(), "{msg}");

        client.call(
            "start_workflow",
            &json!({"workflow": "../settings", "input": ""}),
        );
        let (msg, failed) = client.result();
        assert!(failed && msg.contains("plain file stem"), "{msg}");

        std::fs::write(
            home.path().join("settings.json"),
            json!({"workflows_enabled": false}).to_string(),
        )
        .unwrap();
        client.call(
            "start_workflow",
            &json!({"workflow": "missing", "input": ""}),
        );
        let (msg, failed) = client.result();
        assert!(failed && msg.contains("Settings › Workflows"), "{msg}");

        while let Ok(ev) = rx.try_recv() {
            assert!(
                !matches!(
                    &ev,
                    Event::Said { event, .. }
                        if matches!(event.as_ref(), acp::Event::Permission { .. })
                ),
                "unexpected permission prompt: {ev:?}"
            );
        }
    }
}
