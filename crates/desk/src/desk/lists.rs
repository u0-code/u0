//! Where sessions stand in your lists, as t3code keeps them: a name you
//! give one, pinned on top, unread, done for now (settled), out of the way
//! until later (snoozed), archived, deleted after a moment to take it back.

use std::time::{Duration, Instant, SystemTime};

use gpui::{Context, Focusable as _, Window};

use agent_client_protocol::v1::schema::MessageId;

use super::{Desk, mention};
use crate::{
    hub,
    proto::Call,
    session::{Item, Session, State},
    store, when,
};

/// What is being renamed, in the desk's line for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Renaming {
    /// A session: in the sidebar, or (`here`) where its title is in the
    /// top bar.
    Session { key: u64, here: bool },
    /// A project, in the sidebar.
    Project(super::Place),
    /// A project's mark: its letters, or an emoji.
    Mark(super::Place),
}

/// How long what was done to sessions can be taken back.
pub const UNDO_FOR: Duration = Duration::from_secs(5);

/// When a snoozed session comes back, or what you wrote is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Later {
    /// In so many minutes.
    In(u64),
    /// Tomorrow at nine.
    Tomorrow,
    /// At the next nine o'clock, and each day after.
    Daily,
    /// At a time said: when a limit the agent hit resets.
    At(SystemTime),
}

impl Later {
    /// The time it says, from `now`.
    pub fn at(self, now: SystemTime) -> SystemTime {
        match self {
            Self::In(minutes) => now + Duration::from_secs(minutes * 60),
            Self::Tomorrow => when::at_hour(now, 1, 9),
            Self::At(at) => at,
            Self::Daily => match when::at_hour(now, 0, 9) {
                today if today > now => today,
                _ => when::at_hour(now, 1, 9),
            },
        }
    }
}

/// Something asked of an agent that is not running: done once it starts.
pub enum Waiting {
    /// Branch the session off, whole or before an item of its thread.
    Branch(u64, Option<(usize, MessageId)>),
    /// Delete the session from the agent too.
    Delete(u64),
    /// Have it write something for the session.
    Write(u64, crate::writer::Ask),
}

/// What can still be taken back, and since when: one action, done to
/// one session or several, each with where it stood before.
pub struct Undo {
    pub what: Undone,
    pub before: Vec<(u64, store::Flags)>,
    pub at: Instant,
}

/// The actions that can be taken back, as t3code's notice names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undone {
    Unpin,
    Settle,
    Snooze,
    Archive,
    /// Deleted once the moment passes; until then only hidden.
    Delete,
}

impl Undone {
    /// What was done to one session, `%{title}`.
    fn one(self) -> &'static str {
        match self {
            Self::Unpin => "Unpinned “%{title}”",
            Self::Settle => "Settled “%{title}”",
            Self::Snooze => "Snoozed “%{title}”",
            Self::Archive => "Archived “%{title}”",
            Self::Delete => "Deleted “%{title}”",
        }
    }

    /// What was done to `%{n}` sessions.
    fn many(self) -> &'static str {
        match self {
            Self::Unpin => "Unpinned %{n} threads",
            Self::Settle => "Settled %{n} threads",
            Self::Snooze => "Snoozed %{n} threads",
            Self::Archive => "Archived %{n} threads",
            Self::Delete => "Deleted %{n} threads",
        }
    }
}

impl Desk {
    /// Whether `s` is a standalone sent thread whose index flags, tags, and
    /// links can be modified.
    pub(crate) fn can_organize_session(&self, s: &Session) -> bool {
        !self.is_read_only_host(s.host) && s.parent.is_none() && s.beside.is_none() && !s.is_draft()
    }

    fn flags_mut(&mut self, key: u64) -> Option<&mut store::Flags> {
        self.sessions.at_mut(key).map(|s| &mut s.meta.flags)
    }

    /// Change where the session `key` stands, and keep it.
    pub(crate) fn mark(
        &mut self,
        key: u64,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut store::Flags),
    ) {
        if !self
            .sessions
            .at(key)
            .is_some_and(|s| self.can_organize_session(s))
        {
            return;
        }
        if let Some(flags) = self.flags_mut(key) {
            f(flags);
        }
        self.popup = super::Popup::Closed;
        self.save_index();
        cx.notify();
    }

    /// What one of u0's tools changed of a session on `host` (its pin,
    /// archive, title and tags), taken as if you changed it here.
    pub(crate) fn organized(
        &mut self,
        host: crate::hub::Host,
        meta: &store::Meta,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = &meta.id else { return };
        let Some(s) = self.sessions.by_id(host, &meta.agent, id) else {
            return;
        };
        let key = s.key;
        s.meta.flags.pinned = meta.flags.pinned;
        s.meta.flags.archive(meta.flags.archived);
        (s.meta.title, s.meta.renamed) = (meta.title.clone(), meta.renamed);
        s.meta.tags.clone_from(&meta.tags);
        if meta.flags.archived {
            self.clean_split(key);
        }
        self.save_index();
        cx.notify();
    }

    /// Pin the session `key` on top, or take the pin off.
    pub fn toggle_pin(&mut self, key: u64, cx: &mut Context<Self>) {
        if !self
            .sessions
            .at(key)
            .is_some_and(|s| self.can_organize_session(s))
        {
            return;
        }
        if self.flags_mut(key).is_some_and(|f| f.pinned.is_some()) {
            self.unpin(vec![key], cx);
            return;
        }
        let last = self
            .sessions
            .all
            .iter()
            .filter_map(|s| s.meta.flags.pinned)
            .max()
            .unwrap_or(0);
        self.mark(key, cx, |f| f.pinned = Some(last + 1));
    }

    /// Take the pin off the sessions `keys`, asking first if you said to.
    pub fn unpin(&mut self, mut keys: Vec<u64>, cx: &mut Context<Self>) {
        keys.retain(|&k| {
            self.sessions
                .at(k)
                .is_some_and(|s| self.can_organize_session(s))
        });
        if keys.is_empty() {
            return;
        }
        self.ask_first(self.settings.confirm.unpin, Undone::Unpin, keys, cx);
    }

    /// Put the session `moved` just before `before` in the list: among the
    /// pinned (of every project) if that one is pinned, else among the
    /// rest of its project.
    pub fn move_session(&mut self, moved: u64, before: u64, cx: &mut Context<Self>) {
        if moved == before
            || self
                .sessions
                .at(moved)
                .is_some_and(|s| self.is_read_only_host(s.host))
            || self
                .sessions
                .at(before)
                .is_some_and(|s| self.is_read_only_host(s.host))
        {
            return;
        }
        let Some(target) = self.sessions.at(before) else {
            return;
        };
        let pinned = target.meta.flags.pinned.is_some();
        let project = target.meta.project.clone();
        let mut group: Vec<&Session> = self
            .sessions
            .all
            .iter()
            .filter(|s| {
                s.key != moved
                    && s.meta.flags.pinned.is_some() == pinned
                    && (!pinned || s.meta.flags.settled.is_none())
                    && (pinned || s.meta.project == project)
                    && s.parent.is_none()
            })
            .collect();
        group.sort_by_key(|s| (s.meta.flags.pinned, s.meta.flags.order, s.key));
        let mut keys: Vec<u64> = group.iter().map(|s| s.key).collect();
        let mut orders: Vec<i64> = group.iter().map(|s| s.meta.flags.order).collect();
        if let Some(m) = self.sessions.at(moved) {
            orders.push(m.meta.flags.order);
        }
        orders.sort_unstable();
        let at = keys.iter().position(|k| *k == before).unwrap_or(keys.len());
        keys.insert(at, moved);
        for (n, key) in keys.into_iter().enumerate() {
            if let Some(s) = self.sessions.at_mut(key) {
                if pinned {
                    s.meta.flags.pinned = Some(i64::try_from(n).unwrap_or(0) + 1);
                } else {
                    s.meta.flags.pinned = None;
                    s.meta.flags.order = orders.get(n).copied().unwrap_or(s.meta.flags.order);
                }
            }
        }
        self.save_index();
        cx.notify();
    }

    /// Do `what` to the sessions `keys`, to be taken back for a moment: an
    /// action like the last one, still to be taken back, joins it.
    pub(crate) fn undoable(&mut self, what: Undone, keys: &[u64], cx: &mut Context<Self>) {
        let keys: Vec<u64> = keys
            .iter()
            .copied()
            .filter(|&k| {
                self.sessions
                    .at(k)
                    .is_some_and(|s| self.can_organize_session(s))
            })
            .collect();
        if keys.is_empty() {
            return;
        }
        if self
            .undo
            .as_ref()
            .is_some_and(|u| u.what != what || u.at.elapsed() >= UNDO_FOR)
        {
            self.finish_undo(cx);
        }
        let now = store::secs(SystemTime::now());
        let mut before = self.undo.take().map(|u| u.before).unwrap_or_default();
        for &key in &keys {
            let Some(flags) = self.flags_mut(key) else {
                continue;
            };
            let was = flags.clone();
            match what {
                Undone::Unpin => flags.pinned = None,
                Undone::Settle => {
                    flags.settled = Some(now);
                    flags.snoozed = None;
                }
                Undone::Archive => flags.archived = true,
                Undone::Snooze | Undone::Delete => {}
            }
            if !before.iter().any(|(k, _)| *k == key) {
                before.push((key, was));
            }
            if matches!(what, Undone::Archive | Undone::Delete) {
                self.clean_split(key);
            }
        }
        if what == Undone::Settle {
            self.on_settle(&keys, cx);
        }
        self.chosen.clear();
        self.undo = Some(Undo {
            what,
            before,
            at: Instant::now(),
        });
        self.popup = super::Popup::Closed;
        self.save_index();
        self.say_undo();
        Self::after_undo(cx);
        cx.notify();
    }

    /// Do `what` to the sessions `keys`; with `ask`, once you say so.
    fn ask_first(&mut self, ask: bool, what: Undone, keys: Vec<u64>, cx: &mut Context<Self>) {
        if !ask {
            self.undoable(what, &keys, cx);
            return;
        }
        let title = match keys.as_slice() {
            [key] => crate::tr_with(
                match what {
                    Undone::Unpin => "Unpin “%{title}”?",
                    Undone::Archive => "Archive “%{title}”?",
                    _ => "Delete thread “%{title}”?",
                },
                &[(
                    "title",
                    &self
                        .sessions
                        .at(*key)
                        .map(|s| s.meta.title.as_str())
                        .unwrap_or_default(),
                )],
            ),
            _ => crate::tr_with(
                match what {
                    Undone::Unpin => "Unpin %{n} threads?",
                    Undone::Archive => "Archive %{n} threads?",
                    _ => "Delete %{n} threads?",
                },
                &[("n", &keys.len())],
            ),
        };
        self.confirming = Some((title.to_string(), what, keys));
        self.popup = super::Popup::Closed;
        cx.notify();
    }

    pub fn mark_unread(&mut self, key: u64, cx: &mut Context<Self>) {
        self.mark(key, cx, |f| f.unread = true);
    }

    /// The pointer, Settle held, passed over the session `key`'s row.
    pub fn sweep_over(&mut self, key: u64, cx: &mut Context<Self>) {
        if !self
            .sessions
            .at(key)
            .is_some_and(|s| self.can_organize_session(s))
        {
            return;
        }
        if !self.sweep.is_empty() && !self.sweep.contains(&key) {
            self.sweep.push(key);
            cx.notify();
        }
    }

    /// Settle let go: the rows it passed over are settled, as one undo.
    pub fn sweep_end(&mut self, cx: &mut Context<Self>) {
        let keys = std::mem::take(&mut self.sweep);
        if !keys.is_empty() {
            self.undoable(Undone::Settle, &keys, cx);
            self.save_index();
            cx.notify();
        }
    }

    /// Done for now, or back among the rest.
    pub fn toggle_settled(&mut self, key: u64, cx: &mut Context<Self>) {
        if !self
            .sessions
            .at(key)
            .is_some_and(|s| self.can_organize_session(s))
        {
            return;
        }
        if self.flags_mut(key).is_some_and(|f| f.settled.is_some()) {
            self.mark(key, cx, |f| f.settled = None);
        } else {
            self.undoable(Undone::Settle, &[key], cx);
        }
    }

    /// Your snooze presets, each with the time it says now, as it reads:
    /// those that say none are left out.
    pub fn snoozes(&self) -> Vec<(String, Later)> {
        let now = SystemTime::now();
        (self.settings.snoozes.iter())
            .filter_map(|said| {
                let at = when::ahead(said, now)?;
                let shown = when::said_at(at, now, self.settings.twelve);
                Some((format!("{said} · {shown}"), Later::At(at)))
            })
            .collect()
    }

    /// Put the sessions `keys` out of the way until `until`.
    pub fn snooze(&mut self, keys: &[u64], until: Later, cx: &mut Context<Self>) {
        let keys: Vec<u64> = keys
            .iter()
            .copied()
            .filter(|&k| {
                self.sessions
                    .at(k)
                    .is_some_and(|s| self.can_organize_session(s))
            })
            .collect();
        if keys.is_empty() {
            return;
        }
        let at = store::secs(until.at(SystemTime::now()));
        self.undoable(Undone::Snooze, &keys, cx);
        for &key in &keys {
            if let Some(f) = self.flags_mut(key) {
                f.snoozed = Some(at);
            }
        }
        self.save_index();
    }

    /// Bring the session `key` back from being snoozed.
    pub fn wake(&mut self, key: u64, cx: &mut Context<Self>) {
        self.mark(key, cx, |f| f.snoozed = None);
    }

    /// Archive the session `key`: hidden and read only until restored;
    /// asking first if you said to.
    pub fn archive(&mut self, key: u64, cx: &mut Context<Self>) {
        self.archive_many(vec![key], cx);
    }

    /// Archive `keys` together, asking first when `settings.confirm.archive` is on.
    pub fn archive_many(&mut self, mut keys: Vec<u64>, cx: &mut Context<Self>) {
        keys.retain(|&k| {
            self.sessions.at(k).is_some_and(|s| {
                self.can_organize_session(s) && !s.meta.flags.archived && !self.session_tree_busy(k)
            })
        });
        if keys.is_empty() {
            return;
        }
        self.ask_first(self.settings.confirm.archive, Undone::Archive, keys, cx);
    }

    pub fn restore(&mut self, key: u64, cx: &mut Context<Self>) {
        if self.sessions.at(key).is_some_and(|s| {
            !self.is_read_only_host(s.host) && s.parent.is_none() && s.beside.is_none()
        }) && let Some(flags) = self.flags_mut(key)
        {
            flags.archive(false);
            self.popup = super::Popup::Closed;
            self.save_index();
            cx.notify();
        }
    }

    fn goes_with_keys(&self, mut cur: u64, keys: &[u64], include_undo: bool) -> bool {
        let mut depth = 0usize;
        loop {
            if keys.contains(&cur) || (include_undo && self.deleting(cur)) {
                return true;
            }
            depth += 1;
            if depth > self.sessions.all.len() {
                return false;
            }
            let Some(s) = self.sessions.at(cur) else {
                return false;
            };
            let Some(up) = s.parent.or_else(|| s.beside.map(|(up, _)| up)) else {
                return false;
            };
            cur = up;
        }
    }

    fn goes_with_deleted(&self, cur: u64, deleting: &[u64]) -> bool {
        self.goes_with_keys(cur, deleting, true)
    }

    /// Whether `key` or any of its descendant subagents / side chats currently has
    /// an active turn (`State::Working | State::Opening`).
    pub(crate) fn session_tree_busy(&self, key: u64) -> bool {
        let target = [key];
        self.sessions.all.iter().any(|o| {
            matches!(o.state, State::Working | State::Opening)
                && self.goes_with_keys(o.key, &target, false)
        })
    }

    /// Whether any session or active workflow run on `host` is currently running
    /// inside `wt_path`.
    pub(crate) fn worktree_busy(&self, host: hub::Host, wt_path: &std::path::Path) -> bool {
        let session_busy = self.sessions.all.iter().any(|o| {
            o.host == host
                && matches!(o.state, State::Working | State::Opening)
                && (o.meta.folder.starts_with(wt_path)
                    || o.meta.worktree.as_ref().is_some_and(|w| w.path == wt_path))
        });
        let flow_busy = host == self.flows_host()
            && self
                .flows
                .runs
                .iter()
                .flatten()
                .any(|r| !r.over() && r.worktree.as_ref().is_some_and(|w| w.path == wt_path));
        session_busy || flow_busy
    }

    /// Whether `wt_path` on `host` has no other non-deleting session or active
    /// workflow run working inside it once `deleting` (and their subagents /
    /// side chats) are removed.
    pub(crate) fn worktree_removable_on_delete(
        &self,
        host: hub::Host,
        wt_path: &std::path::Path,
        deleting: &[u64],
    ) -> bool {
        let used_by_session = self.sessions.all.iter().any(|o| {
            o.host == host
                && !self.goes_with_deleted(o.key, deleting)
                && (o.meta.folder.starts_with(wt_path)
                    || o.meta.worktree.as_ref().is_some_and(|w| w.path == wt_path))
        });
        let used_by_flow = host == self.flows_host()
            && self
                .flows
                .runs
                .iter()
                .flatten()
                .any(|r| !r.over() && r.worktree.as_ref().is_some_and(|w| w.path == wt_path));
        !(used_by_session || used_by_flow)
    }

    /// Worktrees owned solely by `keys` (deduplicated by `(host, path)`).
    pub(crate) fn sole_worktrees_on_delete(
        &self,
        keys: &[u64],
    ) -> Vec<(u64, crate::git::Worktree)> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for &key in keys {
            if let Some(s) = self.sessions.at(key).filter(|s| !self.worktree_removed(s))
                && let Some(wt) = &s.meta.worktree
                && self.worktree_removable_on_delete(s.host, &wt.path, keys)
                && seen.insert((s.host, wt.path.clone()))
            {
                out.push((key, wt.clone()));
            }
        }
        out
    }

    /// Ask before deleting the sessions `keys`, in t3code's words, if you
    /// said to; and for one that alone works in its worktree, whether that
    /// goes too. Each is deleted after a moment in which it can be taken
    /// back; until then it is only hidden.
    pub fn ask_delete(&mut self, mut keys: Vec<u64>, window: &mut Window, cx: &mut Context<Self>) {
        keys.retain(|&k| {
            self.sessions
                .at(k)
                .is_some_and(|s| self.can_organize_session(s) && !self.session_tree_busy(k))
        });
        if keys.is_empty() {
            return;
        }
        let has_sole_wt = !self.sole_worktrees_on_delete(&keys).is_empty();
        if has_sole_wt || self.settings.confirm.delete {
            self.open_delete_dialog(keys, window, cx);
        } else {
            self.undoable(Undone::Delete, &keys, cx);
        }
    }

    /// Say what was just done, with Undo, for as long as it can be taken
    /// back: one notice, said again as more joins it.
    fn say_undo(&mut self) {
        let Some(u) = &self.undo else { return };
        let what = match u.before.as_slice() {
            [(key, _)] => crate::tr_with(
                u.what.one(),
                &[(
                    "title",
                    &(self.sessions.at(*key))
                        .map(|s| crate::ui::fit(s.shown_title(), 32))
                        .unwrap_or_default(),
                )],
            ),
            all => crate::tr_with(u.what.many(), &[("n", &all.len())]),
        };
        self.done(what, Some(super::notices::Way::Undo));
    }

    /// Take back what was just done: each session as it stood before.
    pub fn take_back(&mut self, cx: &mut Context<Self>) {
        let Some(u) = self.undo.take() else { return };
        for (key, flags) in u.before {
            self.keep_worktree.remove(&key);
            if let Some(f) = self.flags_mut(key) {
                *f = flags;
            }
        }
        self.save_index();
        cx.notify();
    }

    /// Whether the session `key` waits to be deleted.
    pub fn deleting(&self, key: u64) -> bool {
        self.undo
            .as_ref()
            .is_some_and(|u| u.what == Undone::Delete && u.before.iter().any(|(k, _)| *k == key))
    }

    /// Once the moment to take it back is over, do what waits.
    fn after_undo(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(UNDO_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .undo
                    .as_ref()
                    .is_some_and(|u| u.at.elapsed() >= UNDO_FOR)
                {
                    this.finish_undo(cx);
                }
            });
        })
        .detach();
    }

    /// Do now what waits to be taken back.
    fn finish_undo(&mut self, cx: &mut Context<Self>) {
        let Some(u) = self.undo.take() else { return };
        if u.what == Undone::Delete {
            for (key, _) in u.before {
                self.delete_now(key, cx);
            }
        }
        cx.notify();
    }

    /// Delete the session `key` now: from its agent too, where it can
    /// (started for it if need be); where it cannot, the agent keeps it and
    /// u0 leaves it out of the list from now on.
    fn delete_now(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        let (host, agent, id) = (s.host, s.meta.agent.clone(), s.meta.id.clone());
        let Some(id) = id else {
            self.forget_session(key, false, cx);
            return;
        };
        if !self.can_delete(host, &agent) {
            if let Some(m) = self.machine_mut(host) {
                m.gone.push((agent, id.0.to_string()));
            }
            self.forget_session(key, true, cx);
            return;
        }
        if self.slot(host, &agent).is_some_and(hub::Slot::running) {
            let call = Call::Delete {
                agent,
                key,
                session: id,
            };
            self.call(host, call);
        } else if self.start_for(host, &agent) {
            self.waiting.push((host, agent, Waiting::Delete(key)));
        } else {
            if let Some(m) = self.machine_mut(host) {
                m.gone.push((agent, id.0.to_string()));
            }
            self.forget_session(key, true, cx);
        }
    }

    /// The server the session `key` is on, while its agent runs there.
    fn running_host(&self, key: u64) -> Option<crate::hub::Host> {
        let s = self.sessions.at(key)?;
        self.slot(s.host, &s.meta.agent)
            .is_some_and(hub::Slot::running)
            .then_some(s.host)
    }

    /// Do what waited for an agent on `host` to start.
    pub(crate) fn do_waiting(&mut self, host: crate::hub::Host, waiting: Waiting) {
        match waiting {
            Waiting::Branch(key, upto) => {
                if let Some(host) = self.running_host(key)
                    && let Some(s) = self.sessions.at(key)
                    && let Some(id) = s.meta.id.clone()
                {
                    let call = Call::Fork {
                        agent: s.meta.agent.clone(),
                        from: key,
                        session: id,
                        folder: s.meta.folder.clone(),
                        upto,
                    };
                    self.call(host, call);
                }
            }
            Waiting::Delete(key) => {
                if let Some(host) = self.running_host(key)
                    && let Some(s) = self.sessions.at(key)
                    && let Some(id) = s.meta.id.clone()
                {
                    let call = Call::Delete {
                        agent: s.meta.agent.clone(),
                        key,
                        session: id,
                    };
                    self.call(host, call);
                }
            }
            Waiting::Write(key, ask) => self.ask_writer_on(Some(host), key, ask),
        }
    }

    /// Begin renaming `what`, its name as it is in the line for it.
    pub fn begin_rename(&mut self, what: Renaming, window: &mut Window, cx: &mut Context<Self>) {
        let read_only = match &what {
            Renaming::Session { key, .. } => !self
                .sessions
                .at(*key)
                .is_some_and(|s| self.can_organize_session(s)),
            Renaming::Project(p) | Renaming::Mark(p) => {
                self.is_read_only_host(p.host) || self.setting_locked_on(p.host, &["prefs"])
            }
        };
        if read_only {
            return;
        }
        let name = match &what {
            Renaming::Session { key, .. } => self
                .sessions
                .at(*key)
                .map(|s| s.meta.title.clone())
                .unwrap_or_default(),
            Renaming::Project(p) => self.project_name(p),
            Renaming::Mark(p) => match self.prefs(p).icon {
                Some(crate::settings::Icon::Mark { text, .. }) => text,
                _ => super::projects::monogram(&self.project_name(p)),
            },
        };
        self.popup = super::Popup::Closed;
        self.renaming = Some(what);
        self.rename.update(cx, |i, cx| {
            i.set_value(&name, window, cx);
            i.select_all(window, cx);
        });
        window.focus(&self.rename.focus_handle(cx), cx);
        cx.notify();
    }

    /// The name typed for what is being renamed: it sticks. An empty one
    /// leaves a session's as it was, and gives a project back its
    /// folder's.
    pub fn finish_rename(
        &mut self,
        text: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let text = text.trim().to_owned();
        let Some(was) = self.renaming.take() else {
            return;
        };
        match &was {
            Renaming::Session { key, .. } => {
                if !text.is_empty()
                    && let Some(s) = self.sessions.at_mut(*key)
                {
                    s.meta.title = text;
                    s.meta.renamed = true;
                }
                self.save_index();
            }
            Renaming::Project(folder) => {
                self.set_prefs(folder, cx, |p| p.name = (!text.is_empty()).then_some(text));
            }
            // Two letters at most, or one emoji however it is made.
            Renaming::Mark(folder) => {
                let text: String =
                    unicode_segmentation::UnicodeSegmentation::graphemes(text.as_str(), true)
                        .take(2)
                        .collect();
                let colour = match self.prefs(folder).icon {
                    Some(crate::settings::Icon::Mark { colour, .. }) => colour,
                    _ => 5,
                };
                self.set_prefs(folder, cx, |p| {
                    p.icon =
                        (!text.is_empty()).then_some(crate::settings::Icon::Mark { text, colour });
                });
            }
        }
        if let Some(w) = window {
            self.restore_after_rename(&was, w, cx);
        }
        cx.notify();
    }

    pub fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(was) = self.renaming.take() {
            self.restore_after_rename(&was, window, cx);
            cx.notify();
        }
    }

    fn restore_after_rename(&self, was: &Renaming, window: &mut Window, cx: &mut Context<Self>) {
        let from_topbar = matches!(was, Renaming::Session { here: true, .. });
        if from_topbar && self.has_writable_composer() {
            window.focus(
                &gpui::Focusable::focus_handle(self.composer.input.read(cx), cx),
                cx,
            );
        } else if self.left_shown {
            let fh = self.side.read(cx).focus_handle(cx);
            window.focus(&fh, cx);
        } else if self.has_writable_composer() {
            window.focus(
                &gpui::Focusable::focus_handle(self.composer.input.read(cx), cx),
                cx,
            );
        }
    }

    /// Whether `host` is a paired remote server whose access is read-only
    /// (`Scope::Read`).
    pub(crate) fn is_read_only_host(&self, host: hub::Host) -> bool {
        self.machine(host)
            .is_some_and(|m| is_read_only_scope(m.host, m.scope))
    }

    /// Whether the agent of `s` can branch a session off, as it said when
    /// it last started.
    pub fn can_fork(&self, s: &Session) -> bool {
        !self.session_shut(s)
            && s.meta.id.is_some()
            && self
                .slot(s.host, &s.meta.agent)
                .and_then(crate::hub::Slot::caps)
                .is_some_and(|k| k.session_capabilities.fork.is_some())
    }

    /// Branch the session `key` off into a new one with all that was said
    /// in it, to go another way from there.
    pub fn fork(&mut self, key: u64, cx: &mut Context<Self>) {
        self.popup = super::Popup::Closed;
        self.branch(key, None, cx);
    }

    /// The other agents on `host` a session of `agent` there could go on
    /// with: each that can run, by id and name.
    pub(crate) fn others(&self, host: crate::hub::Host, agent: &str) -> Vec<(String, String)> {
        (self.slots.iter())
            .filter(|s| s.host == host && s.entry.id != agent && s.usable())
            .map(|s| (s.entry.id.clone(), s.entry.name.clone()))
            .collect()
    }

    /// Go on with the session `key` with another agent, `agent`: a new
    /// session of it where `key` works (its folder, its worktree), the
    /// conversation named in the line (`@`, as a session is) to go with
    /// what you say first. Nothing is sent until you send it.
    pub fn hand_off(&mut self, key: u64, agent: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.popup = super::Popup::Closed;
        let Some(origin) = self.sessions.at(key) else {
            return;
        };
        if self.is_read_only_host(origin.host)
            || origin.meta.agent == agent
            || !self
                .slot(origin.host, agent)
                .is_some_and(crate::hub::Slot::usable)
        {
            return;
        }
        let wt_gone = self.worktree_removed(origin);
        let (title, folder, project, from) = (
            origin.meta.title.clone(),
            origin.meta.folder.clone(),
            super::Place::project_of(origin),
            origin
                .meta
                .id
                .as_ref()
                .map(|id| format!("{}:{}", origin.meta.agent, id.0))
                .or_else(|| Some(format!("{}:", origin.meta.agent))),
        );
        let host = project.host;
        let new = self.sessions.take_key();
        let mut s = self.begun_in(new, agent, project);
        s.meta.from = from;
        s.wants_worktree = false;
        if !wt_gone && s.meta.folder != folder {
            s.meta.folder.clone_from(&folder);
            self.call(host, Call::Look { folder, key: new });
        }
        let token = mention::token_of(&title);
        s.meta.unsent = format!("Go on with the work in {token} ");
        self.sessions.all.push(s);
        self.ensure_session_read(key);
        self.show(new, window, cx);
        self.composer.draft.mentions.push(mention::Mention {
            token,
            what: mention::Offer::Session { key, title },
            text: None,
        });
    }

    /// Bring what was done in the branch `key` back to the session it was
    /// branched off: that one on screen, the branch named in its line.
    pub fn bring_back(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        let Some(origin) = self.origin_of(s) else {
            return;
        };
        if self
            .sessions
            .at(origin)
            .is_none_or(|o| self.session_shut(o))
        {
            return;
        }
        let title = s.meta.title.clone();
        let token = mention::token_of(&title);
        self.ensure_session_read(key);
        self.show(origin, window, cx);
        let typed = self.typed(cx);
        let line = format!("{typed}What was done in a branch of this thread, {token}: ");
        self.put_line(line.trim_start(), window, cx);
        self.composer.draft.mentions.push(mention::Mention {
            token,
            what: mention::Offer::Session { key, title },
            text: None,
        });
        cx.notify();
    }

    /// The session `s` was branched off (or handed off from), when it was
    /// and that is here.
    pub(crate) fn origin_of(&self, s: &Session) -> Option<u64> {
        let from = s.meta.from.as_deref()?;
        if let Some((agent, id)) = from.split_once(':')
            && !id.is_empty()
            && let Some(found) = (self.sessions.all.iter()).find(|o| {
                o.host == s.host
                    && o.meta.agent == agent
                    && o.meta.id.as_ref().is_some_and(|i| *i.0 == *id)
            })
        {
            return Some(found.key);
        }
        (self.sessions.all.iter())
            .find(|o| {
                o.host == s.host
                    && o.meta.agent == s.meta.agent
                    && o.meta.id.as_ref().is_some_and(|i| *i.0 == *from)
            })
            .map(|o| o.key)
    }

    /// Ask a side question of the session `key`: a branch of it whole, on
    /// screen, not listed, so that what is asked there does not go in it.
    pub fn ask_beside(&mut self, key: u64, cx: &mut Context<Self>) {
        self.popup = super::Popup::Closed;
        self.asking_beside = Some(key);
        self.branch(key, None, cx);
    }

    /// Take the last answer of the side question `key` back to the session
    /// it was asked of, quoted in what you are writing there.
    pub fn answer_back(&mut self, key: u64, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        let Some((to, at)) = s.beside else { return };
        if self.sessions.at(to).is_none_or(|o| self.session_shut(o)) {
            return;
        }
        let answer = s
            .items
            .iter()
            .enumerate()
            .skip(at.min(s.items.len()))
            .rev()
            .find_map(|(n, i)| match i {
                Item::Agent(t) => Some((n, t.clone())),
                _ => None,
            });
        self.show(to, window, cx);
        if let Some((n, answer)) = answer {
            self.quote(&answer, Some((key, n)), window, cx);
        }
    }

    /// Branch the session `key` off after the agent's message at `item`:
    /// a new session with what was said through it.
    pub fn fork_after(&mut self, key: u64, item: usize, cx: &mut Context<Self>) {
        let last = self.sessions.at(key).and_then(|s| s.through(item));
        if let Some(last) = last {
            self.branch(key, Some((item + 1, last)), cx);
        }
    }

    /// Take the session `key` back to your message at `item`, to say it
    /// again: what came after is left behind (the session is branched off
    /// before it, and the branch takes its place), and with `files`, the
    /// files go back to how they were before that turn.
    pub fn rewind(
        &mut self,
        key: u64,
        item: usize,
        files: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup = super::Popup::Closed;
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        if self.session_shut(s) {
            return;
        }
        let point = s.fork_point(item);
        let first = s.items.iter().position(|i| matches!(i, Item::You(_))) == Some(item);
        if point.is_none() && !first {
            return;
        }
        if files
            && let Some(turn) = s.turn_of(item)
            && let Some(before) = s.turns.get(turn).and_then(|t| t.before.clone())
        {
            let call = Call::Restore {
                dir: s.meta.folder.clone(),
                target: before,
                name: format!("{}/{turn}-rewind", s.uid()),
                first: s.first().map(str::to_owned),
                key,
                turn,
                undo: true,
                no_spacing: self.settings.no_spacing,
            };
            self.call(s.host, call);
        }
        match point {
            Some(point) => {
                self.rewinding = Some(key);
                self.branch(key, Some((item, point)), cx);
            }
            // The first message has nothing before it to branch off: the
            // session begins again, its words in the composer, in its
            // place; the old one is archived.
            None => self.start_over(key, item, window, cx),
        }
    }

    fn start_over(&mut self, key: u64, item: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut s) = self.beside(key) else {
            return;
        };
        if let Some(Item::You(text)) = self.sessions.at(key).and_then(|o| o.items.get(item)) {
            s.meta.unsent.clone_from(text);
        }
        self.replace(key, &mut s);
        let new = s.key;
        self.sessions.all.push(s);
        self.save_index();
        self.bring(new, window, cx);
    }

    fn branch(&mut self, key: u64, upto: Option<(usize, MessageId)>, cx: &mut Context<Self>) {
        self.ensure_session_read(key);
        let Some((host, agent)) = (self.sessions.at(key)).map(|s| (s.host, s.meta.agent.clone()))
        else {
            return;
        };
        if self.slot(host, &agent).is_some_and(hub::Slot::running) {
            self.do_waiting(host, Waiting::Branch(key, upto));
        } else if self.start_for(host, &agent) {
            self.waiting.push((host, agent, Waiting::Branch(key, upto)));
        } else {
            if self.rewinding == Some(key) {
                self.rewinding = None;
            }
            if self.asking_beside == Some(key) {
                self.asking_beside = None;
            }
            let title = self
                .sessions
                .at(key)
                .map(|s| crate::ui::fit(&s.meta.title, 40))
                .unwrap_or_default();
            self.trouble(
                crate::tr_with("Couldn't branch off “%{title}”", &[("title", &title)]),
                None,
                None,
            );
        }
        cx.notify();
    }

    /// The session branched off `from`, whole or before the item `at` of
    /// its thread: on screen, with its thread and its record up to there.
    pub(crate) fn forked(
        &mut self,
        from: u64,
        at: Option<usize>,
        result: Result<
            Box<agent_client_protocol::v1::schema::ForkSessionResponse>,
            crate::acp::Error,
        >,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(origin) = self.sessions.at(from).cloned() else {
            return;
        };
        let r = match result {
            Ok(r) => r,
            Err(f) => {
                self.rewinding = None;
                self.asking_beside = None;
                self.trouble(
                    crate::tr_with(
                        "Couldn't branch off “%{title}”",
                        &[("title", &crate::ui::fit(&origin.meta.title, 40))],
                    ),
                    Some(f.message),
                    None,
                );
                cx.notify();
                return;
            }
        };
        let end = at.unwrap_or(origin.items.len());
        let pending_origin = at.is_none() && origin.items.is_empty() && origin.meta.id.is_some();
        let yours = if at.is_none() {
            usize::MAX
        } else {
            origin.items[..end]
                .iter()
                .filter(|i| matches!(i, Item::You(_)))
                .count()
        };
        // Taken back to a message: the branch is the session now, in its
        // place; the old one is archived.
        let rewound = self.rewinding.take_if(|k| *k == from).is_some();
        let side = self.asking_beside.take_if(|k| *k == from).is_some();
        let Some(mut s) = self.beside(from) else {
            return;
        };
        let key = s.key;
        s.items = origin.items[..end].to_vec();
        s.marks = origin
            .marks
            .iter()
            .filter(|(i, _)| *i < end)
            .cloned()
            .collect();
        if at.is_none() {
            s.plan = origin.plan;
        }
        if let Some(Item::You(text)) = at.and_then(|i| origin.items.get(i)) {
            s.meta.unsent.clone_from(text);
        }
        if rewound {
            s.meta.renamed = origin.meta.renamed;
            s.meta.from.clone_from(&origin.meta.from);
            self.replace(from, &mut s);
        } else {
            s.meta.title = if side {
                crate::tr_with("Beside “%{title}”", &[("title", &origin.meta.title)])
            } else {
                crate::tr_with("%{title} (fork)", &[("title", &origin.meta.title)])
            }
            .to_string();
            s.meta.renamed = true;
            s.meta.from = origin.meta.id.as_ref().map(|id| id.0.to_string());
            s.beside = side.then_some((from, end));
        }
        s.meta.id = Some(r.session_id.clone());
        s.modes = r.modes;
        s.options = r.config_options.unwrap_or_default();
        s.state = State::Idle;
        s.cancel_pending();
        if pending_origin {
            self.pending_origin_backfill.insert((from, key));
            self.ensure_session_read(from);
        }
        // Its record: the origin's, with what is not yet written, up to
        // where it was branched off (side chats are ephemeral, not recorded).
        if !side && let Some(id) = origin.meta.id {
            self.flush(from);
            let call = Call::CopyRecord {
                agent: origin.meta.agent,
                from: id,
                to: r.session_id.clone(),
                yours,
            };
            self.call(origin.host, call);
            s.recorded = true;
        }
        self.sessions.all.push(s);
        self.save_index();
        // A side chat opens as a tab beside the session it was asked of.
        if side {
            self.focus_session(from, window, cx);
            self.columns
                .entry(from)
                .or_default()
                .open(super::Surface::Side(key));
            self.panes.right = true;
            cx.notify();
        } else {
            self.bring(key, window, cx);
        }
    }

    /// Carry out the plan the session `key` made: out of the mode that only
    /// plans (`out_of_planning`), then on.
    pub fn run_plan(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        if self.session_shut(s) {
            return;
        }
        let out = out_of_planning(s);
        self.focus_session(key, window, cx);
        match out {
            Some(Out::Mode(m, _)) => self.set_mode(m, cx),
            Some(Out::Option(config, value, _)) => self.set_option(config, value, cx),
            None => {}
        }
        self.send_in(key, "Carry out the plan.", cx);
    }

    /// Toggle `#tag` in the sidebar's tag filter; with none chosen, all
    /// threads are shown.
    pub fn toggle_tag_filter(&mut self, tag: &str, cx: &mut Context<Self>) {
        if let Some(at) = self.tag_filter.iter().position(|t| t == tag) {
            self.tag_filter.remove(at);
        } else {
            self.tag_filter.push(tag.to_owned());
        }
        cx.notify();
    }

    /// Replace the sidebar's active `#tag` filter values.
    pub fn set_tag_filter(&mut self, tags: Vec<String>, cx: &mut Context<Self>) {
        self.tag_filter = tags;
        cx.notify();
    }

    /// Every `#tag` across non-archived threads, ordered most-used first, then
    /// alphabetically.
    pub fn all_tags(&self) -> Vec<(String, usize)> {
        tag_counts(
            self.sessions
                .all
                .iter()
                .filter(|s| self.listed_now(s))
                .map(|s| s.meta.tags.as_slice()),
        )
    }

    /// Settle what has been left as many days as its server's settings
    /// say, unless it is pinned or settled, or has a pull request open and
    /// they say to keep those; and archive what has been settled as many
    /// days as they say after (`archive_after`, `archive_due`), unless it
    /// is pinned or shown, in either pane of a split. The sessions settled
    /// so come back, for what runs as they settle.
    pub(crate) fn settle_idle(&mut self) -> Vec<u64> {
        let rules: Vec<(crate::hub::Host, crate::settings::Settings)> = (self.machines.iter())
            .filter(|m| !self.is_read_only_host(m.host))
            .map(|m| (m.host, self.settings_on(m.host).clone()))
            .collect();
        let now = SystemTime::now();
        let mut settled = Vec::new();
        let mut archived = Vec::new();
        let shown = [self.current, self.split.map(|s| s.other)];
        for s in &mut self.sessions.all {
            if s.parent.is_some() || s.beside.is_some() || s.is_draft() {
                continue;
            }
            let Some((_, ms)) = rules.iter().find(|(h, _)| *h == s.host) else {
                continue;
            };
            let (keep_with_pr, archive_after) = (ms.keep_with_pr, ms.archive_after);
            let settle_days = if s.meta.project.as_os_str().is_empty() {
                ms.settle_days
            } else {
                ms.of_at(&s.meta.project).settle_days
            };
            let resting = matches!(s.state, State::Closed | State::Idle);
            if resting
                && !shown.contains(&Some(s.key))
                && !s.meta.flags.archived
                && s.meta.flags.pinned.is_none()
                && archive_due(s.meta.flags.settled, archive_after, store::secs(now))
            {
                s.meta.flags.archived = true;
                archived.push(s.key);
                continue;
            }
            let Some(days) = settle_days else {
                continue;
            };
            let after = Duration::from_secs(u64::from(days) * 24 * 3600);
            let idle = now.duration_since(s.meta.updated).unwrap_or_default() >= after;
            let open_pr = s.git.pr.as_ref().is_some_and(|p| p.state == "open");
            if idle
                && !s.meta.flags.kept
                && !(keep_with_pr && open_pr)
                && s.meta.flags.pinned.is_none()
                && s.meta.flags.settled.is_none()
                && matches!(s.state, State::Closed | State::Idle)
            {
                s.meta.flags.settled = Some(store::secs(s.meta.updated + after));
                settled.push(s.key);
            }
        }
        for &key in &archived {
            self.clean_split(key);
        }
        if !settled.is_empty() || !archived.is_empty() {
            self.save_index();
        }
        settled
    }

    /// Whether `s` is a standalone sent thread eligible for sidebar shelves:
    /// not archived, not pending deletion, and not in an archived project.
    pub fn can_list_base(&self, s: &Session) -> bool {
        s.parent.is_none()
            && s.beside.is_none()
            && !s.is_draft()
            && !s.meta.flags.archived
            && !self.deleting(s.key)
            && !self.prefs(&super::Place::project_of(s)).archived
    }

    /// Whether the session shows in the lists now: sent, not archived,
    /// not deleted, not snoozed until later.
    pub fn listed_now(&self, s: &Session) -> bool {
        let now = store::secs(SystemTime::now());
        self.can_list_base(s) && s.meta.flags.snoozed.is_none_or(|t| t <= now)
    }
}

/// Where a session stands, as its row says at its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Working,
    /// A permission it asks for.
    Approval,
    SignIn,
    Failed,
    /// It stopped at a limit of the agent's: usage, or a turn's.
    Limited,
    /// A plan ready for you.
    Plan,
    /// Finished, and not read since.
    Done,
    /// Back from being snoozed, and not looked at since.
    Woke,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Self::Working => "Working",
            Self::Approval => "Approval",
            Self::SignIn => "Sign in",
            Self::Failed => "Failed",
            Self::Limited => "Limited",
            Self::Plan => "Plan",
            Self::Done => "Done",
            Self::Woke => "Woke",
        }
    }
}

/// Count `#tag` occurrences across thread tag slices, ordered by descending
/// count then name.
pub fn tag_counts<'a>(threads: impl IntoIterator<Item = &'a [String]>) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for tags in threads {
        for tag in tags {
            if !tag.is_empty() {
                *counts.entry(tag.clone()).or_default() += 1;
            }
        }
    }
    let mut out: Vec<(String, usize)> = counts.into_iter().collect();
    out.sort_by(|(a, ac), (b, bc)| bc.cmp(ac).then_with(|| a.cmp(b)));
    out
}

/// What a thread in the sidebar's `Needs you` shelf is waiting on, when it
/// belongs on that shelf (`Approval`, `SignIn`, or `Plan`).
pub fn needs_you_why(s: &Session) -> Option<gpui::SharedString> {
    match status(s)? {
        Status::Approval => {
            if let Some(elicit) = s.eliciting() {
                let n = elicit
                    .form
                    .as_ref()
                    .map_or(1, |f| f.properties.len().max(1));
                Some(if n > 1 {
                    crate::tr_with("Answer %{n} questions", &[("n", &n)])
                } else {
                    crate::tr("Answer a question")
                })
            } else {
                Some(crate::tr("Answer a permission"))
            }
        }
        Status::SignIn => Some(crate::tr("Sign in")),
        Status::Plan => Some(crate::tr("Review plan")),
        _ => None,
    }
}

/// Where the session `s` stands, when that is anything to say.
pub fn status(s: &Session) -> Option<Status> {
    match &s.state {
        State::Working | State::Opening if s.asks() => Some(Status::Approval),
        State::Working | State::Opening => Some(Status::Working),
        State::SignIn => Some(Status::SignIn),
        State::Broken(_) => Some(Status::Failed),
        State::Idle | State::Closed => match s.outcome() {
            Some("failed") if limited(s) => Some(Status::Limited),
            Some("failed") => Some(Status::Failed),
            Some(_) => Some(Status::Plan),
            None if s.meta.flags.unread => Some(Status::Done),
            None => woke(s).then_some(Status::Woke),
        },
        State::Draft => None,
    }
}

/// Whether the last turn of `s` ended at a limit the agent said it hit.
fn limited(s: &Session) -> bool {
    let start = s.items.iter().rposition(|i| matches!(i, Item::You(_)));
    s.items[start.unwrap_or(0)..].iter().any(|i| {
        matches!(i, Item::Note { text, trouble: true } if text.to_lowercase().contains("limit"))
    })
}

/// Whether `s` was snoozed until a time now past, and not looked at since.
pub fn woke(s: &Session) -> bool {
    s.meta
        .flags
        .snoozed
        .is_some_and(|t| t <= store::secs(SystemTime::now()))
}

/// When you last used the session `s`: your last message in it, where its
/// thread is here; else when anything last happened in it.
pub fn used(s: &Session) -> SystemTime {
    s.items
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, i)| matches!(i, Item::You(_)))
        .find_map(|(n, _)| s.time_of(n))
        .unwrap_or(s.meta.updated)
}

/// Where carrying out a plan takes a session, among what its agent lists:
/// out of the mode that only plans, to its default or the first that does
/// not plan; or an option that plans (a way of working) back to its first
/// value that does not. Each with the name the agent gives it.
pub enum Out {
    Mode(String, String),
    Option(String, String, String),
}

impl Out {
    /// The name the agent gives where it goes.
    pub fn name(&self) -> &str {
        match self {
            Self::Mode(_, n) | Self::Option(_, _, n) => n,
        }
    }
}

/// Where carrying out the plan of `s` takes it (`Out`); none while it is
/// in no mode or option that plans.
pub fn out_of_planning(s: &Session) -> Option<Out> {
    use agent_client_protocol::v1::schema::{SessionConfigKind, SessionConfigSelectOptions};
    let plan = |s: &str| s.to_lowercase().contains("plan");
    let mode = s
        .modes
        .as_ref()
        .filter(|m| plan(&m.current_mode_id.0))
        .and_then(|m| {
            m.available_modes
                .iter()
                .find(|x| &*x.id.0 == "default")
                .or_else(|| m.available_modes.iter().find(|x| !plan(&x.id.0)))
                .map(|x| Out::Mode(x.id.0.to_string(), x.name.clone()))
        });
    mode.or_else(|| {
        s.options.iter().find_map(|o| match &o.kind {
            SessionConfigKind::Select(sel) if plan(&sel.current_value.0) => match &sel.options {
                SessionConfigSelectOptions::Ungrouped(v) => {
                    v.iter().find(|x| !plan(&x.value.0)).map(|x| {
                        Out::Option(o.id.0.to_string(), x.value.0.to_string(), x.name.clone())
                    })
                }
                _ => None,
            },
            _ => None,
        })
    })
}

/// The days past its time a settled session may still be archived on
/// its own: one settled long before (as each was when archiving came,
/// or the setting was turned on) stays, rather than all going at once.
const ARCHIVE_WITHIN: u64 = 7;

/// Whether a session settled at `settled` (seconds since the epoch) is
/// to be archived at `now`: `after` days on, and not `ARCHIVE_WITHIN`
/// days past that; none, never.
fn archive_due(settled: Option<u64>, after: Option<u32>, now: u64) -> bool {
    settled.zip(after).is_some_and(|(at, days)| {
        let left = now.saturating_sub(at) / 86_400;
        (u64::from(days)..u64::from(days) + ARCHIVE_WITHIN).contains(&left)
    })
}

fn is_read_only_scope(host: hub::Host, scope: crate::access::Scope) -> bool {
    host != hub::Host::HERE && scope == crate::access::Scope::Read
}

/// Whether `call` may be sent to a paired server whose access is
/// `Scope::Read` (`access::Roots::narrow`): only calls that read, and PR
/// reads only when `pr_sharing` is switched on there.
pub(crate) fn may_call_read_only(call: &crate::proto::Call, pr_sharing: bool) -> bool {
    call.reads().is_some() && (pr_sharing || !call.reads_pr())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session whose agent lists `modes` (id, name), in mode `now`.
    fn in_mode(modes: &[(&str, &str)], now: &str) -> Session {
        let mut s = Session::new(1, "agent", std::path::PathBuf::from("/p"));
        let listed: Vec<_> = (modes.iter())
            .map(|(id, name)| serde_json::json!({"id": id, "name": name}))
            .collect();
        s.modes = Some(
            serde_json::from_value(
                serde_json::json!({"currentModeId": now, "availableModes": listed}),
            )
            .unwrap(),
        );
        s
    }

    fn out(s: &Session) -> Option<(String, String)> {
        out_of_planning(s).map(|o| match o {
            Out::Mode(id, name) => (id, name),
            Out::Option(id, value, name) => (format!("{id}={value}"), name),
        })
    }

    #[test]
    fn a_settled_thread_is_archived_once_it_is_left_settled_as_long_as_the_settings_say() {
        let day = 86_400;
        assert!(!super::archive_due(None, Some(30), 100 * day));
        assert!(!super::archive_due(Some(day), None, 100 * day));
        assert!(!super::archive_due(Some(day), Some(30), 30 * day));
        assert!(super::archive_due(Some(day), Some(30), 31 * day));
        // What settled long before the setting holds is left to you.
        assert!(super::archive_due(Some(day), Some(30), 37 * day));
        assert!(!super::archive_due(Some(day), Some(30), 38 * day));
    }

    #[test]
    fn implementing_a_plan_goes_to_the_mode_the_agent_lists_for_working() {
        let both = [
            ("default", "Default"),
            ("acceptEdits", "Accept edits"),
            ("plan", "Plan"),
        ];
        // Its default, where it lists one.
        assert_eq!(
            out(&in_mode(&both, "plan")),
            Some(("default".into(), "Default".into()))
        );
        // Else the first that does not plan.
        let no_default = [("plan", "Plan"), ("acceptEdits", "Accept edits")];
        assert_eq!(
            out(&in_mode(&no_default, "plan")),
            Some(("acceptEdits".into(), "Accept edits".into()))
        );
        // Nowhere, when it only plans or is not planning.
        assert_eq!(out(&in_mode(&[("plan", "Plan")], "plan")), None);
        assert_eq!(out(&in_mode(&both, "default")), None);
    }

    #[test]
    fn implementing_a_plan_set_by_an_option_takes_its_first_value_that_does_not_plan() {
        let mut s = Session::new(1, "agent", std::path::PathBuf::from("/p"));
        s.options = vec![
            serde_json::from_value(serde_json::json!({
                "id": "work", "name": "Way of working", "type": "select",
                "currentValue": "plan",
                "options": [
                    {"value": "plan", "name": "Plan"},
                    {"value": "auto", "name": "Auto"}
                ]
            }))
            .unwrap(),
        ];
        assert_eq!(out(&s), Some(("work=auto".into(), "Auto".into())));
    }

    #[test]
    fn each_later_is_ahead_and_each_day_is_within_a_day() {
        let now = SystemTime::now();
        for later in [Later::In(30), Later::Tomorrow, Later::Daily] {
            assert!(later.at(now) > now, "{later:?}");
        }
        let day = Duration::from_hours(25);
        assert!(Later::Daily.at(now) <= now + day);
        assert_eq!(Later::In(30).at(now), now + Duration::from_mins(30));
    }

    #[test]
    fn a_turn_stopped_at_a_limit_says_limited_and_a_past_snooze_says_woke() {
        let mut s = Session::new(1, "x", "/r".into());
        s.state = State::Idle;
        s.items.push(Item::You("go".into()));
        s.items.push(Item::Note {
            text: "You've hit your usage limit".into(),
            trouble: true,
        });
        assert_eq!(status(&s), Some(Status::Limited));
        s.items.push(Item::You("again".into()));
        assert_eq!(status(&s), None);
        s.meta.flags.snoozed = Some(store::secs(SystemTime::now()) - 60);
        assert_eq!(status(&s), Some(Status::Woke));
    }

    #[test]
    fn tags_count_most_used_first_and_needs_you_identifies_waiting_threads() {
        let a = vec!["release".to_owned(), "docs".to_owned()];
        let b = vec!["release".to_owned(), "bug".to_owned()];
        assert_eq!(
            tag_counts([a.as_slice(), b.as_slice()]),
            vec![("release".into(), 2), ("bug".into(), 1), ("docs".into(), 1)]
        );
        let mut s = Session::new(2, "claude-acp", "/r".into());
        s.state = State::SignIn;
        assert_eq!(needs_you_why(&s), Some("Sign in".into()));
        s.state = State::Working;
        assert_eq!(needs_you_why(&s), None);
        let req_one: agent_client_protocol::v1::schema::CreateElicitationRequest =
            serde_json::from_value(serde_json::json!({
                "sessionId": "s",
                "message": "Pick one",
                "mode": "form",
                "requestedSchema": {
                    "type": "object",
                    "properties": { "q1": { "type": "string" } }
                }
            }))
            .unwrap();
        s.elicited(1, req_one);
        assert_eq!(needs_you_why(&s), Some("Answer a question".into()));
        let req_two: agent_client_protocol::v1::schema::CreateElicitationRequest =
            serde_json::from_value(serde_json::json!({
                "sessionId": "s",
                "message": "Pick two",
                "mode": "form",
                "requestedSchema": {
                    "type": "object",
                    "properties": { "q1": { "type": "string" }, "q2": { "type": "string" } }
                }
            }))
            .unwrap();
        s.elicited(2, req_two);
        assert_eq!(needs_you_why(&s), Some("Answer 2 questions".into()));
    }

    #[test]
    fn read_only_scope_applies_only_to_paired_remote_servers() {
        use crate::access::Scope;
        assert!(!super::is_read_only_scope(hub::Host::HERE, Scope::Full));
        assert!(!super::is_read_only_scope(hub::Host::HERE, Scope::Read));
        assert!(!super::is_read_only_scope(hub::Host(1), Scope::Full));
        assert!(super::is_read_only_scope(hub::Host(1), Scope::Read));
    }

    #[test]
    fn read_only_call_gate_blocks_writes_and_unshared_pr_reads() {
        use crate::github::{Ask, Kind};
        use crate::proto::Call;
        use std::path::PathBuf;

        let dir = PathBuf::from("/repo");

        // Pure reads are allowed regardless of `pr_sharing`.
        assert!(super::may_call_read_only(&Call::Watch, false));
        assert!(super::may_call_read_only(
            &Call::Here {
                agents: Vec::new(),
                commands: std::collections::BTreeMap::new(),
            },
            false
        ));
        assert!(super::may_call_read_only(
            &Call::Commits {
                dir: dir.clone(),
                key: 1,
            },
            false
        ));
        assert!(super::may_call_read_only(
            &Call::ReadFile {
                path: dir.join("src/main.rs"),
                full: false,
            },
            false
        ));
        assert!(super::may_call_read_only(
            &Call::Forge {
                folder: dir.clone(),
                kind: Kind::Issue,
                ask: Ask::List {
                    state: "open".into(),
                    search: String::new(),
                },
                linear: None,
            },
            false
        ));

        // Write / lifecycle / terminal calls (`reads().is_none()`) are blocked even with `pr_sharing`.
        for blocked in [
            Call::Keep(Vec::new()),
            Call::Stop {
                agent: "claude-acp".into(),
            },
            Call::Probe {
                agent: "claude-acp".into(),
                dir: dir.clone(),
                delete: true,
                close: false,
            },
            Call::SaveSettings(Box::default()),
            Call::TermClose { id: 1, force: true },
        ] {
            assert!(!super::may_call_read_only(&blocked, false));
            assert!(!super::may_call_read_only(&blocked, true));
        }

        // PR reads require `pr_sharing == true` on a `Scope::Read` server.
        for pr_read in [
            Call::ReadPr {
                dir: dir.clone(),
                key: 1,
            },
            Call::PrText {
                dir: dir.clone(),
                number: 42,
            },
            Call::ListPrs {
                folder: dir.clone(),
            },
            Call::Forge {
                folder: dir.clone(),
                kind: Kind::Pr,
                ask: Ask::List {
                    state: "open".into(),
                    search: String::new(),
                },
                linear: None,
            },
        ] {
            assert!(!super::may_call_read_only(&pr_read, false));
            assert!(super::may_call_read_only(&pr_read, true));
        }

        // PR mutations remain blocked even when `pr_sharing == true`.
        assert!(!super::may_call_read_only(
            &Call::Forge {
                folder: dir,
                kind: Kind::Pr,
                ask: Ask::Create {
                    title: "T".into(),
                    body: "B".into(),
                },
                linear: None,
            },
            true
        ));
    }
}
