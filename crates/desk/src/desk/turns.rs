//! A turn's life around the agent: the checkpoints before and after it,
//! undoing it, the worktree a session works in, and committing.

use agent_client_protocol::v1::schema::{ContentBlock, TextContent};
use gpui::{Context, Focusable as _, Window};

use super::{Desk, Surface};
use crate::git::Scope;
use crate::{
    hub::Slot,
    proto::Call,
    session::{Item, State},
};

impl Desk {
    /// Whether the draft on screen works in a worktree of its own; the
    /// choice is remembered for the next on its server.
    pub fn set_worktree(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set_worktree_in(self.current, on, cx);
    }

    pub fn set_worktree_in(&mut self, session: Option<u64>, on: bool, cx: &mut Context<Self>) {
        let mut host = crate::hub::Host::HERE;
        if let Some(key) = session
            && let Some(s) = self.sessions.at(key)
        {
            host = s.host;
            if self.is_read_only_host(host) {
                return;
            }
            if let Some(s) = self.sessions.at_mut(key)
                && s.state == State::Draft
            {
                s.wants_worktree = on && s.git_dir().is_some();
                if self.current == Some(key) {
                    self.composer.draft.keep_apart(s.wants_worktree);
                }
            }
        } else if let Some(s) = self.unbegun() {
            host = s.host;
            if self.is_read_only_host(host) {
                return;
            }
        }
        if !self.settings_readonly(host) && !Self::policy_locked_on(host, "worktree") {
            self.settings_on_mut(host).worktree = on;
            self.save_settings_on(host);
        }
        cx.notify();
    }

    /// Show `scope`'s changes in the right column, and its first file.
    pub fn show_changes(&mut self, scope: Scope, cx: &mut Context<Self>) {
        self.ask_scope(&scope);
        self.review.scope = scope;
        self.open_surface(Surface::Diff, cx);
    }

    /// Open or close the commit form.
    pub fn toggle_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review.committing = !self.review.committing;
        if self.review.committing {
            let title = self
                .session()
                .map(|s| s.meta.title.clone())
                .unwrap_or_default();
            self.review
                .message
                .update(cx, |m, cx| m.set_value(&title, window, cx));
            window.focus(&self.review.message.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// The commit message typed, or the session's title.
    pub fn commit_message(&self, cx: &gpui::App) -> String {
        let typed = self.review.message.read(cx).value().trim().to_owned();
        if typed.is_empty() {
            self.session()
                .map(|s| s.meta.title.clone())
                .unwrap_or_default()
        } else {
            typed
        }
    }

    /// Begin a turn in the session `key` with `text`: in a repository the
    /// files are checkpointed first, so the turn can be undone, and `text`
    /// goes once that is done.
    pub(super) fn begin_turn(&mut self, key: u64, text: String) {
        // What it thought you would say next is said, or not, now.
        self.composer.suggested.take_if(|(k, _)| *k == key);
        let Some(s) = self.sessions.at_mut(key) else {
            return;
        };
        if s.checkpoints() {
            let turn = s.turn_count().saturating_sub(1);
            let call = Call::Checkpoint {
                dir: s.meta.folder.clone(),
                name: format!("{}/{turn}-before", s.uid()),
                key,
                turn,
                after: false,
                before: None,
                first: None,
                then: Some(text),
                no_spacing: self.settings.no_spacing,
            };
            let host = s.host;
            self.call(host, call);
        } else {
            self.prompt(key, text);
        }
    }

    /// Say `text` to the agent of the session `key`.
    pub(super) fn prompt(&mut self, key: u64, text: String) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        let (host, agent, id) = (s.host, s.meta.agent.clone(), s.meta.id.clone());
        let attached = self
            .sessions
            .at_mut(key)
            .map(|s| std::mem::take(&mut s.attached))
            .unwrap_or_default();
        if let (true, Some(id)) = (self.slot(host, &agent).is_some_and(Slot::running), id) {
            let mut content = vec![ContentBlock::Text(TextContent::new(text))];
            content.extend(attached);
            let call = Call::Prompt {
                agent,
                key,
                session: id,
                content,
            };
            self.call(host, call);
        } else {
            if let Some(s) = self.sessions.at_mut(key) {
                s.ended(
                    Err(crate::tr("The agent is not running; start a new thread with it.").into()),
                    Vec::new(),
                );
            }
            self.flush(key);
        }
    }

    /// A turn ended: in a repository the files are checkpointed again, and
    /// what the turn changed is read.
    pub(super) fn end_turn(&mut self, key: u64) {
        if self
            .sessions
            .at(key)
            .is_some_and(|s| self.is_read_only_host(s.host))
        {
            return;
        }
        self.flush(key);
        self.save_index();
        let Some(s) = self.sessions.at_mut(key) else {
            return;
        };
        if !s.checkpoints() || s.turns.is_empty() {
            return;
        }
        let turn = s.turns.len() - 1;
        let call = Call::Checkpoint {
            dir: s.meta.folder.clone(),
            name: format!("{}/{turn}-after", s.uid()),
            key,
            turn,
            after: true,
            before: s.turns[turn].before.clone(),
            first: s.first().map(str::to_owned),
            then: None,
            no_spacing: self.settings.no_spacing,
        };
        let host = s.host;
        self.call(host, call);
    }

    pub(super) fn worktree_made(
        &mut self,
        key: u64,
        result: Result<(crate::git::Worktree, Vec<crate::scripts::Script>), String>,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some(s) = self.sessions.at_mut(key) else {
            return;
        };
        match result {
            Ok((wt, scripts)) => {
                // The branch is named by the writer for what was asked.
                let said = s.pending.clone().unwrap_or_default();
                let path = wt.path.clone();
                s.into_worktree(wt, scripts);
                let (host, agent, project) = (s.host, s.meta.agent.clone(), s.meta.project.clone());
                let semantic = self.settings_on(host).of_at(&project).branch_kind;
                // What the repository runs in each new worktree runs now;
                // what it says to wait for, first.
                if !self.run_worktree_scripts(key, &path, cx) {
                    self.open_when_running(host, &agent, key);
                }
                self.ask_writer(key, crate::writer::Ask::Branch { said, semantic });
            }
            Err(why) => {
                s.pending = None;
                s.since = None;
                s.state = State::Broken(
                    crate::tr_with("A worktree could not be made: %{why}", &[("why", &why)]).into(),
                );
            }
        }
    }

    pub(super) fn checkpointed(
        &mut self,
        key: u64,
        turn: usize,
        after: bool,
        result: Result<crate::repo::Snapshot, String>,
        then: Option<String>,
    ) {
        let Some(s) = self.sessions.at_mut(key) else {
            return;
        };
        while s.turns.len() <= turn {
            s.turns.push(crate::session::Turn::default());
        }
        match result {
            Ok(snap) => {
                let t = &mut s.turns[turn];
                if after {
                    t.after = Some(snap.commit);
                    t.diff = snap.turn;
                    if snap.total.is_some() {
                        s.set_total(snap.total);
                    }
                } else {
                    t.before = Some(snap.commit);
                }
            }
            Err(why) => {
                s.turns[turn].checkpoint_error = Some(why.clone());
                self.trouble(
                    crate::tr("This turn can't be undone"),
                    Some(
                        crate::tr_with(
                            "Its files could not be checkpointed: %{why}",
                            &[("why", &why)],
                        )
                        .into(),
                    ),
                    None,
                );
            }
        }
        if let Some(text) = then {
            self.prompt(key, text);
        }
    }

    /// Put the files back as they were before turn `turn`, or, after that,
    /// as they were again.
    pub fn undo_in(&mut self, key: u64, turn: usize, cx: &mut Context<Self>) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        let target = match &s.redo {
            Some((t, back)) if *t == turn => Some((back.clone(), false)),
            _ => s
                .turns
                .get(turn)
                .and_then(|t| t.before.clone())
                .map(|b| (b, true)),
        };
        let Some((target, undo)) = target else { return };
        let name = format!("{}/{turn}-{}", s.uid(), if undo { "undo" } else { "redo" });
        let call = Call::Restore {
            dir: s.meta.folder.clone(),
            target,
            name,
            first: s.first().map(str::to_owned),
            key: s.key,
            turn,
            undo,
            no_spacing: self.settings.no_spacing,
        };
        self.call(s.host, call);
        cx.notify();
    }

    pub(super) fn restored(
        &mut self,
        key: u64,
        turn: usize,
        undo: bool,
        result: Result<(String, Option<Vec<crate::git::FileDiff>>), String>,
    ) {
        let name = self
            .sessions
            .at(key)
            .map(|s| self.name_of(&s.meta.agent))
            .unwrap_or_default();
        let Some(s) = self.sessions.at_mut(key) else {
            return;
        };
        match result {
            Ok((back, total)) => {
                s.set_total(total);
                if undo {
                    s.redo = Some((turn, back));
                    s.items.push(Item::Note {
                        text: crate::tr_with(
                            "Files restored to before turn %{turn}. Tell %{name} what changed.",
                            &[("turn", &(turn + 1)), ("name", &name)],
                        )
                        .into(),
                        trouble: false,
                    });
                } else {
                    s.redo = None;
                    s.items.push(Item::Note {
                        text: crate::tr_with(
                            "Turn %{turn} is back in the files.",
                            &[("turn", &(turn + 1))],
                        )
                        .into(),
                        trouble: false,
                    });
                }
            }
            Err(why) => self.trouble(crate::tr("Couldn't put the files back"), Some(why), None),
        }
    }

    /// Commit, push, open a pull request, or remove the worktree, in the
    /// session on screen.
    pub fn git_action(&mut self, action: crate::repo::GitAction, cx: &mut Context<Self>) {
        if let Some(key) = self.current {
            self.git_in(key, action, None, cx);
        }
    }

    /// Do `action` where the session `key` works, prompting first when
    /// `ask_before_push` is enabled and `action` pushes to `origin`.
    pub(crate) fn git_in(
        &mut self,
        key: u64,
        action: crate::repo::GitAction,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        let pushes = matches!(
            action,
            crate::repo::GitAction::CommitPush(_) | crate::repo::GitAction::PullRequest { .. }
        );
        if pushes
            && self
                .settings_in(Some(&super::Place::project_of(s)))
                .ask_before_push
        {
            self.pending_push = Some((key, action));
            cx.notify();
            return;
        }
        self.run_git_in(key, action, window, cx);
    }

    pub(crate) fn run_git_in(
        &mut self,
        key: u64,
        action: crate::repo::GitAction,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        if matches!(
            action,
            crate::repo::GitAction::Commit(_) | crate::repo::GitAction::CommitPush(_)
        ) {
            self.review.committing = false;
            if let Some(window) = window {
                self.review
                    .message
                    .update(cx, |m, cx| m.set_value("", window, cx));
            }
        }
        let (host, dir) = (s.host, s.git_dir().unwrap_or_else(|| s.meta.folder.clone()));
        if let crate::repo::GitAction::RemoveWorktree {
            worktree,
            force: false,
        } = &action
            && self.worktree_busy(host, &worktree.path)
        {
            return;
        }
        let prefix = self.branch_prefix(s);
        let sub_prefix = s.subrepo_prefix();
        let left_out: Vec<String> = s
            .git
            .left_out
            .iter()
            .filter_map(|p| match &sub_prefix {
                Some(pre) => p.strip_prefix(pre).map(str::to_owned),
                None => Some(p.clone()),
            })
            .collect();
        if let Some(s) = self.sessions.at_mut(key) {
            s.git.step = Some(crate::tr("Working").into());
            s.git.left_out.clear();
        }
        let call = Call::Git {
            dir,
            action,
            prefix,
            left_out,
            key,
        };
        self.call(host, call);
        cx.notify();
    }

    pub(super) fn gitted(
        &mut self,
        host: crate::hub::Host,
        key: u64,
        action: &crate::repo::GitAction,
        result: Result<String, String>,
    ) {
        if let crate::repo::GitAction::RemoveWorktree {
            worktree: target_wt,
            ..
        } = action
        {
            if let Some(s) = self.sessions.at_mut(key) {
                s.git.step = None;
            }
            if result.is_ok() {
                let mut unkept = Vec::new();
                let mut places = vec![super::Place::new(host, target_wt.path.clone())];
                let broken_msg =
                    crate::tr("Its worktree was removed. Start a new thread to go on.");
                for s in &mut self.sessions.all {
                    if s.host != host {
                        continue;
                    }
                    let shares = s.key == key
                        || s.meta.folder.starts_with(&target_wt.path)
                        || s.meta
                            .worktree
                            .as_ref()
                            .is_some_and(|w| w.path == target_wt.path);
                    if !shares {
                        continue;
                    }
                    s.git.step = None;
                    places.push(super::Place::folder_of(s));
                    if let Some(id) = s.meta.id.take() {
                        unkept.push((s.meta.agent.clone(), id));
                    }
                    if let Some(wt) = s.meta.worktree.take() {
                        s.branch = Some(wt.branch);
                    }
                    s.set_total(None);
                    s.scripts.clear();
                    s.state = State::Broken(broken_msg.clone().into());
                }
                for place in places {
                    self.held.entry(place).or_default().missing = true;
                }
                self.save_index();
                for (agent, id) in unkept {
                    self.unkeep(host, agent, id, false);
                }
            }
            match result {
                Ok(text) => self.done(text, None),
                Err(why) => {
                    let what = crate::tr(&format!("Couldn't {}", action.doing()));
                    self.trouble(what, Some(why), None);
                }
            }
            if self.sessions.at(key).is_some() {
                self.refresh_git(key);
            }
            return;
        }

        let Some(s) = self.sessions.at_mut(key) else {
            return;
        };
        s.git.step = None;
        // A branch renamed, or another checked out, is the session's now.
        match (action, &result) {
            (crate::repo::GitAction::RenameBranch(name), Ok(_)) => {
                // Renamed, it is the branch it ran on still.
                if s.ran_on == s.branch {
                    s.ran_on = Some(name.clone());
                }
                let active_dir = s.git_dir();
                s.branch = Some(name.clone());
                for r in &mut s.git.summaries {
                    if active_dir.as_ref() == Some(&r.path) || !s.repo {
                        r.branch = Some(name.clone());
                    }
                }
                if let Some(wt) = &mut s.meta.worktree {
                    wt.branch.clone_from(name);
                    for sub in &mut wt.repos {
                        sub.branch.clone_from(name);
                    }
                }
                s.sync_branch();
                self.save_index();
                return;
            }
            (crate::repo::GitAction::RenameBranch(_), Err(_)) => return,
            _ => {}
        }
        let looks = matches!(
            (action, &result),
            (
                crate::repo::GitAction::Switch(_)
                    | crate::repo::GitAction::Init
                    | crate::repo::GitAction::NewBranch(_),
                Ok(_),
            )
        );
        // With no turn of its own taken here, what it shows is what is
        // not committed: read again after a commit, and after another
        // branch is checked out once git has said which.
        if looks {
            let folder = s.meta.folder.clone();
            self.call(host, Call::Look { folder, key });
        } else {
            self.refresh_diffs(key);
        }
        let Some(s) = self.sessions.at_mut(key) else {
            return;
        };
        // A repository made here: its project is read again.
        if matches!(action, crate::repo::GitAction::Init) {
            let project = super::Place::project_of(s);
            self.held.remove(&project);
        }
        match result {
            Ok(text) if text.starts_with("https://") => {
                let opened = crate::tr("Pull request opened");
                self.done(opened, Some(super::notices::Way::Open(text)));
            }
            Ok(text) => self.done(text, None),
            // Each of `doing`'s is a key of its own.
            Err(why) => {
                let what = crate::tr(&format!("Couldn't {}", action.doing()));
                self.trouble(what, Some(why), None);
            }
        }
        self.refresh_git(key);
    }
}
