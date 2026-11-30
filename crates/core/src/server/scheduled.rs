//! The scheduled tasks (`tasks`), run by the server: each due one is said
//! to its agent, started here if it is not running, in a session of its
//! own or the next turn of the one it keeps. What it says is recorded as
//! any session's is, and the desk is told as each turn begins and ends.

use std::{sync::Arc, time::Duration};

use agent_client_protocol::v1::schema::{
    NewSessionRequest, PromptRequest, ResumeSessionRequest, SessionId, SessionModeId,
    SetSessionModeRequest, StopReason,
};

use super::{
    Server, Shared, choose_model,
    happened::{Happened, Milestone},
};
use crate::{
    acp::{self, Agent},
    git,
    proto::Event,
    registry,
    session::Session,
    settings::Settings,
    store::{self, Job, Meta},
    tasks::{self, Run, Task, Tasks},
};

/// How often the server looks for tasks due.
const TICK: Duration = Duration::from_secs(20);

/// How often it looks at the pull requests watched.
const PRS: Duration = Duration::from_secs(120);

/// How often it tidies archived sessions' worktrees.
const TIDY: Duration = Duration::from_secs(3600);

impl Server {
    pub(super) fn drop_task(&self, id: u64) {
        self.shared.drop_task(id);
    }

    /// Run the webhook task of `token` as `call` asks: what came of it.
    pub(crate) fn hook(&self, token: &str, call: &tasks::Call) -> tasks::Hooked {
        self.shared.hook(token, call)
    }

    /// Give the webhook task `id` a new address: the old one runs it no
    /// more, and its secret goes with it.
    pub(super) fn rotate_hook(&self, id: u64) {
        let mut moved = None;
        self.shared.change_tasks(|all| {
            if let Some(t) = all.tasks.iter_mut().find(|t| t.id == id)
                && let tasks::Schedule::Hook(hook) = &mut t.schedule
            {
                let new = tasks::Hook::new().token;
                moved = Some((std::mem::replace(&mut hook.token, new.clone()), new));
            }
        });
        if let Some((old, new)) = moved {
            let secret = crate::secrets::get(&tasks::Hook::secret(&old));
            if let Ok(Some(secret)) = secret
                && let Err(why) = crate::secrets::set(&tasks::Hook::secret(&new), Some(&secret))
            {
                tracing::warn!("a webhook's secret was not kept: {why}");
            }
            let _ = crate::secrets::set(&tasks::Hook::secret(&old), None);
        }
    }

    /// Run the task `id` now, unless a run of it goes on.
    pub(super) fn run_task(&self, id: u64) {
        self.shared.run_with(id, None, str::to_owned);
    }

    /// The tasks as they are, to the desk.
    pub(crate) fn say_tasks(&self) {
        self.shared.say_tasks();
    }
}

impl Shared {
    /// Take the task `id` away, and any webhook secret kept for it.
    pub(super) fn drop_task(&self, id: u64) {
        let mut forgotten = Vec::new();
        self.change_tasks(|all| {
            all.tasks.retain(|t| {
                if t.id == id {
                    if let tasks::Schedule::Hook(h) = &t.schedule {
                        forgotten.push(h.token.clone());
                    }
                    false
                } else {
                    true
                }
            });
        });
        for old in forgotten {
            let _ = crate::secrets::set(&tasks::Hook::secret(&old), None);
        }
    }

    /// Keep `task` as it is now: a new one (id 0) is given the next id. Its
    /// next run is worked out again from its schedule.
    pub(super) fn set_task(&self, mut task: Task) {
        let now = store::secs(std::time::SystemTime::now());
        task.next = task.schedule.next(now);
        let mut forgotten = None;
        self.change_tasks(|all| {
            if let Some(t) = (all.tasks.iter_mut()).find(|t| t.id == task.id && task.id != 0) {
                if let tasks::Schedule::Hook(old) = &t.schedule {
                    let stays = matches!(
                        &task.schedule,
                        tasks::Schedule::Hook(cur) if cur.signed && cur.token == old.token
                    );
                    if !stays {
                        forgotten = Some(old.token.clone());
                    }
                }
                // What only its runs know is the server's.
                (task.last, task.runs) = (t.last.take(), t.runs);
                if task.session.is_none() {
                    task.session.clone_from(&t.session);
                }
                *t = task;
            } else {
                task.id = all.tasks.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                all.tasks.push(task);
            }
        });
        if let Some(old) = forgotten {
            let _ = crate::secrets::set(&tasks::Hook::secret(&old), None);
        }
    }

    /// Look for tasks due every [`TICK`], at the pull requests watched
    /// every [`PRS`], and tidy every [`TIDY`] (first a tick from now); and
    /// run the tasks on what happens in sessions as it does, from now on.
    pub(super) fn schedule(&self) {
        let this = self.clone();
        // What happens from now on, even before the task below begins.
        let mut kept = this.happened.subscribe();
        let mut last = kept.borrow().back().map_or(0, |m| m.n);
        acp::runtime().spawn(async move {
            while kept.changed().await.is_ok() {
                let new: Vec<Milestone> = (kept.borrow_and_update().iter())
                    .filter(|m| m.n > last)
                    .cloned()
                    .collect();
                last = new.last().map_or(last, |m| m.n);
                for m in &new {
                    this.on(m);
                }
            }
        });
        let this = self.clone();
        acp::runtime().spawn(async move {
            let every = |first: Duration, period| {
                let start = tokio::time::Instant::now() + first;
                let mut interval = tokio::time::interval_at(start, period);
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                interval
            };
            let mut due = every(TICK, TICK);
            let mut prs = every(PRS, PRS);
            let mut tidy = every(TICK, TIDY);
            let mut minute = every(Duration::from_secs(60), Duration::from_secs(60));
            let mut mins: u64 = 0;
            let mut pr_ticks: u64 = 0;
            loop {
                tokio::select! {
                    _ = due.tick() => this.run_due(),
                    _ = prs.tick() => {
                        pr_ticks += 1;
                        let pace = match Settings::load(&this.home).0.background_activity {
                            crate::settings::BackgroundActivity::BatterySaver => 3,
                            crate::settings::BackgroundActivity::Balanced
                            | crate::settings::BackgroundActivity::FullSpeed => 1,
                        };
                        if pr_ticks.is_multiple_of(pace) {
                            this.watch_prs();
                        }
                    }
                    _ = tidy.tick() => this.tidy_worktrees(),
                    _ = minute.tick() => {
                        mins += 1;
                        if Settings::load(&this.home).0.background_activity
                            == crate::settings::BackgroundActivity::FullSpeed
                        {
                            this.watch_prs();
                        }
                        this.periodic_maintenance(mins);
                    }
                }
            }
        });
    }

    /// Background git fetches (`fetch_every` + `auto_pull` + `background_activity`).
    fn periodic_maintenance(&self, mins: u64) {
        let settings = Settings::load(&self.home).0;
        let factor: u64 = match settings.background_activity {
            crate::settings::BackgroundActivity::BatterySaver => 3,
            crate::settings::BackgroundActivity::Balanced => 1,
            crate::settings::BackgroundActivity::FullSpeed => 1,
        };
        if let Some(every_mins) = settings.fetch_every.filter(|&m| m > 0) {
            let cadence = (u64::from(every_mins) * factor).max(1);
            if mins.is_multiple_of(cadence) {
                let projects: Vec<(std::path::PathBuf, bool)> = settings
                    .folders
                    .iter()
                    .map(|dir| {
                        let pull =
                            settings.auto_pull || settings.prefs_of(dir).is_some_and(|p| p.pull);
                        (dir.clone(), pull)
                    })
                    .collect();
                if !projects.is_empty() {
                    acp::runtime().spawn_blocking(move || {
                        for (dir, pull) in projects {
                            if let Err(e) = git::refresh(&dir, pull) {
                                tracing::debug!("{}: {e}", dir.display());
                            }
                        }
                    });
                }
            }
        }
    }

    /// Take away the worktree of each session due according to its project's
    /// `worktree_cleanup`, `tidy_after`, and `keep_dirty_worktrees` settings.
    fn tidy_worktrees(&self) {
        use crate::settings::WorktreeCleanup;
        let settings = crate::settings::Settings::load(&self.home).0;
        let now = std::time::SystemTime::now();
        let active_run_wts: std::collections::HashSet<std::path::PathBuf> =
            match &*self.runs.lock().expect("runs") {
                Ok(runs) => runs
                    .runs
                    .iter()
                    .filter(|r| !r.over())
                    .flat_map(|r| {
                        r.worktree.iter().flat_map(|w| {
                            std::iter::once(w.path.clone())
                                .chain(w.repos.iter().map(|s| s.path.clone()))
                        })
                    })
                    .collect(),
                Err(_) => std::collections::HashSet::new(),
            };
        let mut seen_paths = std::collections::HashSet::new();
        let candidates: Vec<(git::Worktree, WorktreeCleanup, bool)> = match &*self
            .index
            .lock()
            .expect("index")
        {
            Ok(index) => (index.sessions.iter())
                .filter_map(|m| {
                    let own = settings.of(&m.project);
                    if own.worktree_cleanup == WorktreeCleanup::Never {
                        return None;
                    }
                    let wt = m.worktree.clone()?;
                    if !wt.path.exists()
                        || active_run_wts.contains(&wt.path)
                        || wt.repos.iter().any(|s| active_run_wts.contains(&s.path))
                    {
                        return None;
                    }
                    let shares_wt = |other: &crate::store::Meta| {
                        other.folder.starts_with(&wt.path)
                            || other.worktree.as_ref().is_some_and(|w| w.path == wt.path)
                    };
                    if index.sessions.iter().any(|other| {
                        shares_wt(other)
                            && other
                                .id
                                .as_ref()
                                .is_some_and(|id| self.happened.busy(&other.agent, id))
                    }) {
                        return None;
                    }
                    let latest = index
                        .sessions
                        .iter()
                        .filter(|other| shares_wt(other))
                        .map(|other| other.updated)
                        .max()
                        .unwrap_or(m.updated);
                    match own.worktree_cleanup {
                        WorktreeCleanup::WhenArchived => {
                            if index
                                .sessions
                                .iter()
                                .any(|other| !other.flags.archived && shares_wt(other))
                            {
                                return None;
                            }
                            let days = own.tidy_after.unwrap_or(0);
                            let left = now.duration_since(latest).unwrap_or_default();
                            (left.as_secs() >= u64::from(days) * 86_400
                                && seen_paths.insert(wt.path.clone()))
                            .then_some((
                                wt,
                                WorktreeCleanup::WhenArchived,
                                own.keep_dirty_worktrees,
                            ))
                        }
                        WorktreeCleanup::WhenMerged => {
                            let days = own.tidy_after.unwrap_or(0);
                            let left = now.duration_since(latest).unwrap_or_default();
                            (left.as_secs() >= u64::from(days) * 86_400
                                && seen_paths.insert(wt.path.clone()))
                            .then_some((wt, WorktreeCleanup::WhenMerged, own.keep_dirty_worktrees))
                        }
                        WorktreeCleanup::Never => None,
                    }
                })
                .collect(),
            Err(_) => return,
        };
        if candidates.is_empty() {
            return;
        }
        acp::runtime().spawn_blocking(move || {
            for (wt, mode, keep_dirty) in candidates {
                if mode == WorktreeCleanup::WhenMerged && !git::worktree_merged(&wt) {
                    continue;
                }
                match git::remove_worktree_with(&wt, keep_dirty) {
                    Ok(()) => tracing::info!("tidied away {}", wt.path.display()),
                    Err(why) => tracing::info!("{} was kept: {why}", wt.path.display()),
                }
            }
        });
    }

    fn say_tasks(&self) {
        let tasks = self.tasks.lock().expect("tasks").clone();
        (self.send)(Event::Tasks(tasks.map(|t| t.tasks)));
    }

    /// Change the tasks by `change`, write them, and say them to the desk;
    /// unless they did not read.
    fn change_tasks(&self, change: impl FnOnce(&mut Tasks)) {
        {
            let mut tasks = self.tasks.lock().expect("tasks");
            let Ok(tasks) = &mut *tasks else { return };
            change(tasks);
            store::queue(Job::Write(tasks::path(&self.home), tasks::bytes(tasks)));
        }
        self.say_tasks();
    }

    /// Run each task due that is not paused, nor going, nor waiting on a
    /// turn of its session.
    fn run_due(&self) {
        let now = store::secs(std::time::SystemTime::now());
        let due: Vec<u64> = match &*self.tasks.lock().expect("tasks") {
            Ok(all) => (all.tasks.iter())
                .filter(|t| !t.paused && t.next.is_some_and(|at| at <= now))
                .map(|t| t.id)
                .collect(),
            Err(_) => Vec::new(),
        };
        for id in due {
            self.run_with(id, None, str::to_owned);
        }
    }

    /// Run the webhook task of `token`, not paused, as `call` asks: unless
    /// the policy lets no webhook run, it is not signed as the task wants,
    /// one of its `only` does not hold, or it is a delivery heard before.
    fn hook(&self, token: &str, call: &tasks::Call) -> tasks::Hooked {
        use tasks::Hooked;
        if let Err(why) = crate::policy::allows(crate::policy::Limit::Webhooks) {
            tracing::info!("a webhook was not run: {why}");
            return Hooked::Nowhere;
        }
        let found = match &*self.tasks.lock().expect("tasks") {
            Ok(all) => all.tasks.iter().find_map(|t| match &t.schedule {
                tasks::Schedule::Hook(h) if h.is(token) && !t.paused => Some((t.id, h.clone())),
                _ => None,
            }),
            Err(_) => None,
        };
        let Some((id, hook)) = found else {
            return Hooked::Nowhere;
        };
        if hook.signed {
            let secret = crate::secrets::get(&tasks::Hook::secret(token));
            if !secret.is_ok_and(|s| s.is_some_and(|s| tasks::Hook::signed_by(call, &s))) {
                return Hooked::Unsigned;
            }
        }
        if !hook.lets(call) {
            return Hooked::Skipped;
        }
        // A delivery its sender names, and a signed body, runs once.
        let now = store::secs(std::time::SystemTime::now());
        match tasks::Heard::hear(&self.home, id, &call.marks(hook.signed), now) {
            Ok(true) => {}
            Ok(false) => return Hooked::Again,
            Err(why) => {
                tracing::warn!("a webhook was not run: {why}");
                return Hooked::Again;
            }
        }
        let filled = {
            let body = call.body.to_vec();
            let headers = call.headers.clone();
            move |prompt: &str| {
                (tasks::Call {
                    headers,
                    body: &body,
                })
                .fill(prompt)
            }
        };
        self.run_with(id, Some("Webhook".into()), filled);
        Hooked::Ran
    }

    /// Run each task, not paused, that runs on what `m` says happened: in
    /// a turn u0 did not begin on its own, and in the task's project
    /// where it says so. Its prompt is told what happened where it says
    /// `{{event}}`, marked as data from outside.
    fn on(&self, m: &Milestone) {
        if m.by_u0 {
            return;
        }
        let meta = self.meta(&m.agent, &m.session);
        let title = meta.as_ref().map_or("", |m| m.title.as_str());
        let (moment, said, note) = match &m.what {
            Happened::TurnEnded(how) => (
                tasks::Moment::TurnEnded,
                format!("its turn ended ({how})"),
                format!("after a turn in “{title}”"),
            ),
            Happened::Asks {
                title: question, ..
            } => (
                tasks::Moment::Asks,
                format!("its agent asks: {question}"),
                format!("after a question in “{title}”"),
            ),
        };
        let said = format!("In “{title}” ({} thread {}): {said}", m.agent, m.session.0);
        let event = tasks::untrusted("event", &said);
        let due: Vec<u64> = match &*self.tasks.lock().expect("tasks") {
            Ok(all) => (all.tasks.iter())
                .filter(|t| !t.paused)
                .filter(|t| match &t.schedule {
                    tasks::Schedule::On { moment: on, here } => {
                        if *on != moment {
                            return false;
                        }
                        if !*here {
                            return true;
                        }
                        let task_project = t
                            .workflow
                            .as_deref()
                            .and_then(|wf| crate::workflows::find(&self.home, wf).ok())
                            .and_then(|w| w.project)
                            .unwrap_or_else(|| t.project.clone());
                        meta.as_ref().is_some_and(|m| m.project == task_project)
                    }
                    _ => false,
                })
                .map(|t| t.id)
                .collect(),
            Err(_) => Vec::new(),
        };
        for id in due {
            let ev = event.clone();
            self.run_with(id, Some(note.clone()), move |prompt| {
                prompt.replace("{{event}}", &ev)
            });
        }
    }

    /// Run the task `id`: its run marked going, its next one set, and its
    /// prompt (filled by `fill`, for what ran it) said, or its workflow
    /// begun with it; then how it went kept.
    pub(super) fn run_with(
        &self,
        id: u64,
        triggered_by: Option<String>,
        fill: impl FnOnce(&str) -> String + Send + 'static,
    ) {
        let now = store::secs(std::time::SystemTime::now());
        let mut action = None;
        self.change_tasks(|all| {
            let Some(t) = all.tasks.iter_mut().find(|t| t.id == id) else {
                return;
            };
            let going = t.last.as_ref().is_some_and(|r| r.going);
            let busy = t
                .session
                .as_ref()
                .is_some_and(|s| t.same && self.happened.busy(&t.agent, s));
            if going || busy {
                match t.if_running {
                    tasks::Overlap::Skip => return,
                    tasks::Overlap::Queue => {
                        t.next = t.schedule.next(now);
                        action = Some((true, t.clone()));
                        return;
                    }
                    tasks::Overlap::Parallel if t.same && busy => {
                        t.next = t.schedule.next(now);
                        action = Some((true, t.clone()));
                        return;
                    }
                    tasks::Overlap::Parallel => {}
                }
            }
            t.next = t.schedule.next(now);
            t.runs += 1;
            t.last = Some(Run {
                at: now,
                session: None,
                going: true,
                error: None,
                triggered_by: triggered_by.clone(),
            });
            action = Some((false, t.clone()));
        });
        let Some((wait_first, mut task)) = action else {
            return;
        };
        let this = self.clone();
        acp::runtime().spawn(async move {
            if wait_first {
                for _ in 0..720 {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    let still_busy = match &*this.tasks.lock().expect("tasks") {
                        Ok(all) => all.tasks.iter().find(|t| t.id == id).is_some_and(|t| {
                            t.last.as_ref().is_some_and(|r| r.going)
                                || t.session
                                    .as_ref()
                                    .is_some_and(|s| t.same && this.happened.busy(&t.agent, s))
                        }),
                        Err(_) => true,
                    };
                    if !still_busy {
                        break;
                    }
                }
                let started_now = store::secs(std::time::SystemTime::now());
                let mut ready = None;
                this.change_tasks(|all| {
                    if let Some(t) = all.tasks.iter_mut().find(|t| t.id == id && !t.paused) {
                        t.runs += 1;
                        t.last = Some(Run {
                            at: started_now,
                            session: None,
                            going: true,
                            error: None,
                            triggered_by: triggered_by.clone(),
                        });
                        ready = Some(t.clone());
                    }
                });
                let Some(t) = ready else { return };
                task = t;
            }
            task.prompt = fill(&task.prompt);
            let trigger_label = triggered_by
                .clone()
                .unwrap_or_else(|| "Schedule".to_owned());
            let result = match &task.workflow {
                Some(flow) => {
                    (this.start_flow_by(flow.clone(), task.prompt.clone(), trigger_label))
                        .map(|_| None)
                        .map_err(|why| (None, why))
                }
                None => this.turn_with(&task, |_| {}).await.map(Some),
            };
            let finished_at = store::secs(std::time::SystemTime::now());
            this.change_tasks(|all| {
                let Some(t) = all.tasks.iter_mut().find(|t| t.id == task.id) else {
                    return;
                };
                let (session, error) = match result {
                    Ok(id) => (id, None),
                    Err((id, why)) => (id, Some(why)),
                };
                if t.same && t.session.is_none() {
                    t.session.clone_from(&session);
                }
                let done = error.is_none() && matches!(t.schedule, tasks::Schedule::Once(_));
                t.last = Some(Run {
                    at: finished_at,
                    session,
                    going: false,
                    error,
                    triggered_by,
                });
                // One said once is done with once it was said.
                if done {
                    all.tasks.retain(|t| t.id != task.id);
                }
            });
        });
    }

    /// Say `prompt` to `agent` in its session `session`, once the turn
    /// going on there ends, or in a new one in `project`; and tell, under
    /// `tag`, the session as it is known and what it answered.
    pub(super) fn say_in(
        &self,
        tag: u64,
        agent: String,
        session: Option<SessionId>,
        project: std::path::PathBuf,
        prompt: String,
    ) {
        let this = self.clone();
        acp::runtime().spawn(async move {
            if let Some(id) = &session {
                (this.happened)
                    .idle(&agent, id, Duration::from_hours(1))
                    .await;
            }
            let title = prompt
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(40)
                .collect();
            let task = Task {
                same: session.is_some(),
                session,
                ..Task::turn(agent, project, title, prompt)
            };
            let send = this.send.clone();
            let told = move |id: &SessionId| {
                send(Event::Turned {
                    tag,
                    session: Ok(id.clone()),
                    answer: None,
                });
            };
            let turned = match this.turn_with(&task, told).await {
                Ok(id) => {
                    let answer = this.said_in(&task.agent, &id, true).await;
                    Event::Turned {
                        tag,
                        session: Ok(id),
                        answer: Some(answer),
                    }
                }
                Err((_, why)) => Event::Turned {
                    tag,
                    session: Err(why),
                    answer: None,
                },
            };
            (this.send)(turned);
        });
    }

    /// Look at each pull request a session watches: where its checks
    /// finished, or a review came in, since it was last looked at, say so
    /// in the session, as a turn; one merged or closed is watched no more.
    fn watch_prs(&self) {
        let watching: Vec<Meta> = match &*self.index.lock().expect("index") {
            Ok(index) => (index.sessions.iter())
                .filter(|m| m.watch.is_some())
                .cloned()
                .collect(),
            Err(_) => return,
        };
        for meta in watching {
            let this = self.clone();
            acp::runtime().spawn(async move {
                let folder = meta.folder.clone();
                let Ok(Some(pr)) = tokio::task::spawn_blocking(move || git::read_pr(&folder)).await
                else {
                    return;
                };
                let Some(id) = meta.id.clone() else { return };
                let at = (meta.agent.clone(), id.clone());
                let turning = this.happened.busy(&at.0, &at.1);
                let ours = Some(pr.number) == meta.watch;
                if !ours || pr.state != "open" {
                    // One merged or closed is said once the turn going on
                    // is over, and the watch ends with it.
                    if ours && turning {
                        return;
                    }
                    this.change_index(|index| {
                        if let Some(m) = index.sessions.iter_mut().find(|m| super::same(m, &meta)) {
                            m.watch = None;
                        }
                    });
                    if ours {
                        let _ = this.turn_with(&wake(&meta, id, settled(&pr)), |_| {}).await;
                    }
                    return;
                }
                let now = watched(&pr);
                let was = this
                    .watched
                    .lock()
                    .expect("watched")
                    .insert(at.clone(), now.clone());
                let Some(said) = was.and_then(|was| woken(&was, &now, &pr)) else {
                    return;
                };
                if turning {
                    // Said once the turn going on is over: looked at again.
                    this.watched
                        .lock()
                        .expect("watched")
                        .insert(at, was_of(&now));
                    return;
                }
                let _ = this.turn_with(&wake(&meta, id, said), |_| {}).await;
            });
        }
    }

    /// The agent `id`, started here if it is not running: as the desk
    /// starts it, by the registry kept and your settings.
    async fn agent(&self, id: &str) -> Result<Arc<Agent>, String> {
        if let Some(agent) = self.running(id) {
            return Ok(agent);
        }
        let settings = Settings::load(&self.home).0;
        let (entry, cmd) =
            registry::resolve_agent(registry::kept(&self.home).as_ref(), &settings, id)
                .ok_or_else(|| format!("{id} is not in the registry here"))?;
        let launch =
            registry::launch_with(&entry, &self.home, cmd).map_err(|m| m.say(&entry.name))?;
        let env = settings.env.get(id).cloned().unwrap_or_default();
        let started = self.launch(id, launch, env).await;
        let (agent, result) = match started {
            Ok((agent, said)) => (Ok(agent), Ok(said)),
            Err(f) => (Err(f.message.clone()), Err(f)),
        };
        (self.send)(Event::Started {
            agent: id.to_owned(),
            result,
        });
        agent
    }

    /// Say the task's prompt: in the session it keeps, opened again if it
    /// is not open, or in a new one. The session it was said in, or why it
    /// was not (with the session, where it got that far).
    /// `opened` is told the session as soon as it has one.
    pub(super) async fn turn_with(
        &self,
        task: &Task,
        opened: impl FnOnce(&SessionId),
    ) -> Result<SessionId, (Option<SessionId>, String)> {
        self.turn_in(task, None, opened).await
    }

    pub(super) async fn turn_in(
        &self,
        task: &Task,
        given_wt: Option<crate::git::Worktree>,
        opened: impl FnOnce(&SessionId),
    ) -> Result<SessionId, (Option<SessionId>, String)> {
        let agent = self.agent(&task.agent).await.map_err(|e| (None, e))?;
        let kept = task.session.clone().filter(|_| task.same);
        let (meta, fresh) = match kept {
            Some(id) => (self.reopen(&agent, task, id).await?, false),
            None => (
                self.open(&agent, task, given_wt)
                    .await
                    .map_err(|e| (None, e))?,
                true,
            ),
        };
        let id = meta.id.clone().expect("a thread opened has an id");
        opened(&id);
        let failed = |why: String| (Some(id.clone()), why);
        // The desk is told, with what was said in it so far, read after all
        // that is being written to it; then what you said is recorded.
        let record = if fresh {
            None
        } else {
            let path = self.records.path(&task.agent, &id);
            let (tx, rx) = tokio::sync::oneshot::channel();
            store::queue(Job::Then(Box::new(move || {
                let _ = tx.send(store::read(&path));
            })));
            rx.await.ok().flatten()
        };
        (self.send)(Event::TaskTurn {
            meta: Box::new(meta.clone()),
            record,
            ended: None,
        });
        let now = std::time::SystemTime::now();
        self.append(
            &task.agent,
            &id,
            vec![
                store::Event::At(store::secs(now)),
                store::Event::You(task.prompt.clone()),
            ],
        );
        let on = (task.agent.clone(), id.clone());
        self.happened.begin(&on.0, &on.1, true);
        let ask = PromptRequest::new(id.clone(), vec![task.prompt.clone().into()]);
        let said = match task.timeout_mins.filter(|m| *m > 0) {
            Some(mins) => {
                if let Ok(res) = tokio::time::timeout(
                    Duration::from_secs(u64::from(mins) * 60),
                    agent.request(ask),
                )
                .await
                {
                    res
                } else {
                    agent.cancel(agent_client_protocol::v1::schema::CancelNotification::new(
                        id.clone(),
                    ));
                    Err(crate::acp::Error::new(
                        -32603,
                        format!("Stopped after {mins} min"),
                    ))
                }
            }
            None => agent.request(ask).await,
        };
        let secs = now.elapsed().map_or(0, |d| d.as_secs());
        let tokens = said
            .as_ref()
            .map(crate::usage::Tokens::of)
            .unwrap_or_default();
        let ended: Result<StopReason, String> = said.map(|r| r.stop_reason).map_err(|f| f.message);
        self.append(
            &task.agent,
            &id,
            vec![match &ended {
                Ok(reason) => store::Event::Ended {
                    reason: *reason,
                    secs,
                    tokens,
                },
                Err(why) => store::Event::Note {
                    text: why.clone(),
                    trouble: true,
                },
            }],
        );
        (self.happened).end(&on.0, &on.1, super::happened::ended(ended.clone()));
        let mut meta = meta;
        meta.updated = std::time::SystemTime::now();
        self.change_index(|index| {
            if let Some(m) = index.sessions.iter_mut().find(|m| super::same(m, &meta)) {
                m.updated = meta.updated;
            }
        });
        let error = ended.as_ref().err().cloned();
        (self.send)(Event::TaskTurn {
            meta: Box::new(meta),
            record: None,
            ended: Some(ended),
        });
        error.map_or(Ok(id.clone()), |why| Err(failed(why)))
    }

    /// `events`, what u0 says in the session `id` (what you said, where
    /// a turn ended), written in its record and sent to the desk.
    fn append(&self, agent: &str, id: &SessionId, events: Vec<store::Event>) {
        self.records.append(agent, id, events.clone());
        (self.send)(Event::Appended {
            agent: agent.to_owned(),
            id: id.clone(),
            events,
        });
    }

    /// A new idle session opened for `agent` in `project`, kept in the index
    /// and announced to the desk so a permission card can be shown in it
    /// before any prompt or worktree runs.
    pub(super) async fn open_idle(
        &self,
        agent_id: &str,
        project: &std::path::Path,
        title: &str,
    ) -> Result<Meta, String> {
        let running = self.agent(agent_id).await?;
        let task = Task::turn(
            agent_id.to_owned(),
            project.to_path_buf(),
            title.to_owned(),
            String::new(),
        );
        let meta = self.open(&running, &task, None).await?;
        (self.send)(Event::TaskTurn {
            meta: Box::new(meta.clone()),
            record: None,
            ended: Some(Ok(StopReason::EndTurn)),
        });
        Ok(meta)
    }

    /// Drop a session opened for an approval that was rejected.
    pub(super) fn forget_idle(&self, agent: &str, id: &SessionId) {
        self.change_index(|index| {
            index
                .sessions
                .retain(|m| m.agent != agent || m.id.as_ref() != Some(id));
        });
        self.records.forget(agent, id);
    }

    /// A new session for a run of `task`: in its project, or a worktree
    /// of it made for this run; its model and mode chosen; kept in the
    /// index, above the rest.
    async fn open(
        &self,
        agent: &Agent,
        task: &Task,
        given_wt: Option<crate::git::Worktree>,
    ) -> Result<Meta, String> {
        let mut session = Session::new(0, &task.agent, task.project.clone());
        if let Some(wt) = given_wt {
            session.meta.folder.clone_from(&wt.path);
            session.meta.worktree = Some(wt);
        } else if task.worktree {
            let (project, about, home) =
                (task.project.clone(), task.title.clone(), self.home.clone());
            let made = tokio::task::spawn_blocking(move || {
                crate::repo::new_worktree(&project, &about, None, &home)
            })
            .await
            .map_err(|e| e.to_string())??;
            session.meta.folder.clone_from(&made.path);
            session.meta.worktree = Some(made);
        }
        let (tools, given) = self.tools(&task.agent, None);
        let request = NewSessionRequest::new(session.meta.folder.clone()).mcp_servers(given);
        let opened = agent.request(request).await.map_err(|f| f.message)?;
        let id = opened.session_id.clone();
        self.bind(&tools, id.clone());
        self.records.open(&task.agent, id.clone());
        if let Some(opts) = &opened.config_options {
            self.records.set_options(&task.agent, &id, opts.clone());
        }
        choose_model(agent, &id, opened.config_options, task.model.clone())
            .await
            .map_err(|f| f.message)?;
        if let Some(mode) = &task.mode {
            agent
                .request(SetSessionModeRequest::new(
                    id.clone(),
                    SessionModeId::new(mode.clone()),
                ))
                .await
                .map_err(|f| f.message)?;
        }
        let mut meta = session.meta;
        meta.id = Some(id);
        meta.title.clone_from(&task.title);
        meta.renamed = true;
        let kept = meta.clone();
        self.change_index(|index| index.sessions.push(kept));
        Ok(meta)
    }

    /// The session `id` a task keeps, as the index has it: opened again
    /// with its agent (resumed, as it has a record) unless it is open.
    async fn reopen(
        &self,
        agent: &Agent,
        task: &Task,
        id: SessionId,
    ) -> Result<Meta, (Option<SessionId>, String)> {
        let failed = |why: String| (Some(id.clone()), why);
        let meta = (self.index.lock().expect("index").as_ref().ok())
            .and_then(|i| {
                (i.sessions.iter())
                    .find(|m| m.agent == task.agent && m.id.as_ref() == Some(&id))
                    .cloned()
            })
            .ok_or_else(|| failed("Its thread is no longer kept".into()))?;
        if !self.records.is_open(&task.agent, &id) {
            self.records.open(&task.agent, id.clone());
            let (_, given) = self.tools(&task.agent, Some(id.clone()));
            let request = ResumeSessionRequest::new(id.clone(), meta.folder.clone())
                .additional_directories(meta.also.clone())
                .mcp_servers(given);
            let resumed = agent
                .request(request)
                .await
                .map_err(|f| failed(f.message))?;
            if let Some(opts) = &resumed.config_options {
                self.records.set_options(&task.agent, &id, opts.clone());
            }
        }
        choose_model(
            agent,
            &id,
            self.records.options(&task.agent, &id),
            task.model.clone(),
        )
        .await
        .map_err(|f| failed(f.message))?;
        if let Some(mode) = &task.mode {
            agent
                .request(SetSessionModeRequest::new(
                    id.clone(),
                    SessionModeId::new(mode.clone()),
                ))
                .await
                .map_err(|f| failed(f.message))?;
        }
        Ok(meta)
    }
}

/// Where a pull request stands, as its watch compares it: its checks
/// (going, or how many passed and failed) and the review decided.
fn watched(pr: &git::Pr) -> String {
    let checks = if pr.going > 0 {
        "going".to_owned()
    } else {
        format!("{}/{}", pr.passed, pr.failed)
    };
    format!("{checks}|{}", pr.review)
}

/// A standing that will be woken on again: its checks taken as going.
fn was_of(now: &str) -> String {
    format!("going|{}", now.split_once('|').map_or("", |(_, r)| r))
}

/// What to say in a session that watches `pr`, which stood at `was` and
/// stands at `now`: its checks finished, or a review came in; nothing
/// where neither happened.
/// A turn said in the watching session `meta`, `id`, saying `said`.
fn wake(meta: &Meta, id: SessionId, said: String) -> Task {
    Task {
        same: true,
        session: Some(id),
        ..Task::turn(
            meta.agent.clone(),
            meta.project.clone(),
            meta.title.clone(),
            said,
        )
    }
}

/// What a watched pull request merged or closed says to its session.
fn settled(pr: &git::Pr) -> String {
    let how = if pr.state == "merged" {
        "was merged"
    } else {
        "was closed without merging"
    };
    format!(
        "Pull request #{n} {how}. Look at where that leaves the work (gh pr view {n}) and tidy up or carry on from there.",
        n = pr.number
    )
}

fn woken(was: &str, now: &str, pr: &git::Pr) -> Option<String> {
    let (checks_was, review_was) = was.split_once('|')?;
    let (checks, review) = now.split_once('|')?;
    let mut said = Vec::new();
    if checks_was == "going" && checks != "going" {
        said.push(format!(
            "The checks on pull request #{} finished: {} passed, {} failed.",
            pr.number, pr.passed, pr.failed
        ));
    }
    if review != review_was && !review.is_empty() {
        said.push(format!(
            "A review came in on pull request #{}: {}.",
            pr.number,
            review.to_lowercase()
        ));
    }
    (!said.is_empty()).then(|| {
        format!(
            "{} Look at it (gh pr view {n} --comments, gh pr checks {n}) and carry on from there.",
            said.join(" "),
            n = pr.number
        )
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_watched_pull_request_wakes_its_session_when_checks_finish_or_a_review_comes_in() {
        let pr = |going, passed, failed, review: &str| git::Pr {
            number: 7,
            title: "t".into(),
            state: "open".into(),
            passed,
            failed,
            going,
            review: review.into(),
            ..git::Pr::default()
        };
        let going = watched(&pr(2, 1, 0, ""));
        let done = pr(0, 2, 1, "");
        let said = woken(&going, &watched(&done), &done).unwrap();
        assert!(said.starts_with("The checks on pull request #7 finished: 2 passed, 1 failed."));
        // Nothing new, nothing said.
        assert_eq!(woken(&watched(&done), &watched(&done), &done), None);
        let reviewed = pr(0, 2, 1, "CHANGES_REQUESTED");
        let said = woken(&watched(&done), &watched(&reviewed), &reviewed).unwrap();
        assert!(said.starts_with("A review came in on pull request #7: changes_requested."));
        // One woken on while a turn went on is woken on again after.
        assert!(woken(&was_of(&watched(&done)), &watched(&done), &done).is_some());
        // Merged, or closed, it says which.
        let merged = git::Pr {
            state: "merged".into(),
            ..done.clone()
        };
        assert!(settled(&merged).starts_with("Pull request #7 was merged."));
        let closed = git::Pr {
            state: "closed".into(),
            ..done
        };
        assert!(settled(&closed).starts_with("Pull request #7 was closed without merging."));
    }

    use std::sync::mpsc;

    use super::*;
    use crate::{proto::Call, tasks::Schedule};

    #[test]
    fn a_task_run_starts_its_agent_and_says_its_prompt_in_a_session_it_keeps() {
        let home = tempfile::tempdir().unwrap();
        // An agent that opens `t1` and answers each prompt in it, writing
        // each line it is sent to a file.
        let agent = home.path().join("agent.sh");
        let heard = home.path().join("heard");
        let script = format!(
            r#"id() {{ printf '%s' "$line" | sed -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/'; }}
read line
printf '{{"jsonrpc":"2.0","id":%s,"result":{{"protocolVersion":1}}}}\n' "$(id)"
read line; echo "$line" >> {heard}
printf '{{"jsonrpc":"2.0","id":%s,"result":{{"sessionId":"t1"}}}}\n' "$(id)"
while read line; do echo "$line" >> {heard}
printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"t1","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"done"}}}}}}}}'
printf '{{"jsonrpc":"2.0","id":%s,"result":{{"stopReason":"end_turn"}}}}\n' "$(id)"
done"#,
            heard = heard.display()
        );
        std::fs::write(&agent, script).unwrap();
        std::fs::write(
            home.path().join("registry.json"),
            r#"{"agents":[{"id":"a","name":"A","version":"1","distribution":{}}]}"#,
        )
        .unwrap();
        std::fs::write(
            home.path().join("settings.json"),
            serde_json::json!({
                "enabled": [], "folders": [],
                "commands": {"a": format!("/bin/sh {}", agent.display())},
            })
            .to_string(),
        )
        .unwrap();
        let (tx, rx) = mpsc::channel();
        let server = Server::new(home.path().to_path_buf(), move |e| {
            let _ = tx.send(e);
        });
        let task = Task {
            id: 0,
            title: "Nightly".into(),
            prompt: "Look over the day".into(),
            agent: "a".into(),
            model: None,
            mode: None,
            project: home.path().to_path_buf(),
            schedule: Schedule::Every(60),
            paused: false,
            same: true,
            worktree: false,
            if_running: tasks::Overlap::Skip,
            timeout_mins: None,
            notify: true,
            workflow: None,
            session: None,
            next: None,
            last: None,
            runs: 0,
        };
        server.handle(Call::SetTask(task));
        // The task's run ended, as the list says it.
        let settled = |rx: &mpsc::Receiver<Event>| loop {
            if let Event::Tasks(Ok(t)) = rx.recv_timeout(Duration::from_secs(10)).unwrap()
                && t[0].last.as_ref().is_some_and(|r| !r.going)
            {
                break t;
            }
        };
        let Event::Tasks(Ok(set)) = rx.recv().unwrap() else {
            panic!("not the tasks");
        };
        assert_eq!(set[0].id, 1);
        let now = store::secs(std::time::SystemTime::now());
        assert!(set[0].next.is_some_and(|at| at > now));
        server.handle(Call::RunTask(1));
        let ran = settled(&rx);
        let t1 = SessionId::new("t1");
        assert_eq!(ran[0].session.as_ref(), Some(&t1));
        assert_eq!(ran[0].runs, 1);
        assert_eq!(ran[0].last.as_ref().unwrap().error, None);
        // Again, in the same session: no new one is opened.
        server.handle(Call::RunTask(1));
        assert_eq!(settled(&rx)[0].runs, 2);
        Server::settle();
        let record = store::read(&store::record_path(home.path(), "a", "t1")).unwrap();
        let yours = (record.iter())
            .filter(|e| matches!(e, store::Event::You(t) if t == "Look over the day"))
            .count();
        let ended = (record.iter())
            .filter(|e| matches!(e, store::Event::Ended { .. }))
            .count();
        assert_eq!((yours, ended), (2, 2));
        let index = store::load(home.path()).unwrap();
        assert_eq!(index.sessions[0].title, "Nightly");
        let heard = std::fs::read_to_string(&heard).unwrap();
        assert_eq!(heard.matches("session/new").count(), 1);
        assert_eq!(heard.matches("session/prompt").count(), 2);
        assert_eq!(tasks::load(home.path()).unwrap().tasks[0].runs, 2);
    }
}
