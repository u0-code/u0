//! What git says where a session works, read for the column beside it as
//! t3code reads it: the branch against where it left the main one, one
//! commit, the recent commits, the local branches (one can be checked out,
//! never under another session at work), the branch's pull request and its
//! checks. And a commit message the writer writes, when asked to.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashSet},
    fmt::Write as _,
    path::PathBuf,
    time::SystemTime,
};

use gpui::{AppContext as _, Context, Entity, Window};

use gpui::component::input::{InputEvent, InputState, TextareaState};

use super::Desk;
use crate::{git::Scope, proto::Call, session::State};

/// The changes in the column beside: which it shows; the commit message
/// being written and whether its form is open; what you say of a file's
/// lines (the line being commented on, the line to write it in, and those
/// said, waiting to go to the agent, with when each was written); fold and
/// selection state, stash drop confirmation, and PR sync timestamps.
pub struct Review {
    pub scope: Scope,
    pub message: Entity<TextareaState>,
    pub committing: bool,
    pub commenting: Option<(PathBuf, usize)>,
    pub comment: Entity<InputState>,
    pub comments: Vec<(PathBuf, usize, String)>,
    /// Timestamp recorded when each draft comment was written.
    pub comment_times: BTreeMap<(PathBuf, usize), SystemTime>,
    /// File fold overrides keyed by relative path for `folded_scope`.
    pub folded_scope: Option<(u64, Scope)>,
    pub folded_files: BTreeMap<String, bool>,
    /// A file to bring into view once the view holds it.
    pub reveal: Option<String>,
    /// The file currently selected in `ReviewCommit`'s `DiffFileTree`.
    pub selected_file: Option<String>,
    /// Stash index awaiting Carbon `AlertDialog` confirmation before dropping.
    pub confirm_drop_stash: Option<usize>,
    /// Deferred clear of `message` when `clean_split` runs without `Window`.
    pub pending_clear_message: bool,
    /// Last time `Call::ReadPr` was requested for each session key.
    pub pr_checked_at: RefCell<BTreeMap<u64, SystemTime>>,
    /// Sessions whose usage has already been requested when `Details` opened.
    pub used_asked: RefCell<HashSet<u64>>,
}

impl Review {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let message = cx.new(|cx| TextareaState::new(window, cx));
        cx.subscribe(&message, |_, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let comment =
            cx.new(|cx| InputState::new(window, cx).placeholder(crate::tr("What of this line?")));
        cx.subscribe_in(
            &comment,
            window,
            |this, input, e: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = e {
                    let text = input.read(cx).value().trim().to_owned();
                    if !text.is_empty() {
                        input.update(cx, |i, cx| i.set_value("", window, cx));
                        this.add_comment(&text, cx);
                    }
                }
            },
        )
        .detach();
        Self {
            scope: Scope::All,
            message,
            committing: false,
            commenting: None,
            comment,
            comments: Vec::new(),
            comment_times: BTreeMap::new(),
            folded_scope: None,
            folded_files: BTreeMap::new(),
            reveal: None,
            selected_file: None,
            confirm_drop_stash: None,
            pending_clear_message: false,
            pr_checked_at: RefCell::new(BTreeMap::new()),
            used_asked: RefCell::new(HashSet::new()),
        }
    }
}

impl Desk {
    /// Clear ephemeral per-session diff/commit state when leaving a session.
    pub(crate) fn reset_review_draft(&mut self) {
        self.review.scope = Scope::All;
        self.review.committing = false;
        self.review.commenting = None;
        self.review.comments.clear();
        self.review.comment_times.clear();
        self.review.confirm_drop_stash = None;
        self.review.selected_file = None;
        self.review.pending_clear_message = true;
    }
    /// Read again what git says where the session `key` works: its commits
    /// and branches, and its pull request.
    pub(crate) fn refresh_git(&self, key: u64) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        let Some(dir) = s.git_dir() else { return };
        self.call(
            s.host,
            Call::Commits {
                dir: dir.clone(),
                key,
            },
        );
        // Without gh there is no answer, and no pull request shown.
        if !self.is_read_only_host(s.host) || self.settings_on(s.host).pr_sharing {
            self.review
                .pr_checked_at
                .borrow_mut()
                .insert(key, SystemTime::now());
            self.call(s.host, Call::ReadPr { dir, key });
        }
    }

    /// Ask git about the folder the session `key` works in.
    pub(crate) fn look(&self, key: u64) {
        if let Some(s) = self.sessions.at(key) {
            let folder = s.meta.folder.clone();
            self.call(s.host, Call::Look { folder, key });
        }
    }

    /// What git said of `folder`, where the session `key` works: kept on
    /// it, and in a repository what is not committed there is read.
    #[allow(
        clippy::too_many_arguments,
        reason = "Event::Looked carries all folder git and u0.json facts in one message"
    )]
    pub(crate) fn looked(
        &mut self,
        host: crate::hub::Host,
        key: u64,
        folder: &std::path::Path,
        missing: bool,
        branch: Option<&str>,
        repo: bool,
        repos: &[PathBuf],
        summaries: &[crate::git::RepoSummary],
        scripts: &[crate::scripts::Script],
    ) {
        let place = super::Place::new(host, folder.to_path_buf());
        let entry = self.held.entry(place).or_default();
        entry.missing = missing;
        entry.repo = repo;
        entry.repos.clear();
        entry.repos.extend_from_slice(repos);
        entry.scripts.clear();
        entry.scripts.extend_from_slice(scripts);
        for s in self
            .sessions
            .all
            .iter_mut()
            .filter(|s| s.host == host && s.meta.folder == folder)
        {
            s.scripts.clear();
            s.scripts.extend_from_slice(scripts);
        }
        let visible_worktrees: Vec<u64> = [self.current, self.split.map(|sp| sp.other)]
            .into_iter()
            .flatten()
            .filter(|&wk| {
                wk != key
                    && self.sessions.at(wk).is_some_and(|s| {
                        s.host == host
                            && !s.meta.flags.archived
                            && s.parent.is_none()
                            && s.meta.project == folder
                            && s.meta.folder != folder
                    })
            })
            .collect();
        for wk in visible_worktrees {
            self.look(wk);
        }
        let under = self.worktree_folders(host);
        let removed_msg = crate::tr("Its worktree was removed. Start a new thread to go on.");
        let target_keys: Vec<u64> = if key == 0 {
            self.sessions
                .all
                .iter()
                .filter(|s| s.host == host && s.meta.folder == folder)
                .map(|s| s.key)
                .collect()
        } else {
            self.sessions
                .at(key)
                .filter(|s| s.host == host && s.meta.folder == folder)
                .map(|s| vec![s.key])
                .unwrap_or_default()
        };
        let mut need_save = false;
        let mut refresh_keys = Vec::new();
        for tk in target_keys {
            let Some(s) = self.sessions.at_mut(tk) else {
                continue;
            };
            if !missing || branch.is_some() {
                s.branch = branch.map(str::to_owned);
            }
            s.scripts.clear();
            s.scripts.extend_from_slice(scripts);
            s.holds(repo, repos.to_vec());
            s.git.summaries.clear();
            s.git.summaries.extend_from_slice(summaries);
            s.sync_branch();
            if missing
                && !s.meta.flags.archived
                && (s.meta.worktree.is_some() || s.meta.folder != s.meta.project)
                && !matches!(
                    s.state,
                    State::Working | State::Opening | State::Draft | State::Broken(_)
                )
            {
                s.set_total(None);
                s.state = State::Broken(removed_msg.clone().into());
            } else if !missing
                && matches!(
                    &s.state,
                    State::Broken(why)
                        if why.contains("worktree was removed") || why == removed_msg.as_ref()
                )
            {
                s.state = State::Closed;
            }
            let git = s.git_dir().is_some();
            if s.state != State::Draft
                && s.meta.worktree.is_none()
                && under.iter().any(|u| s.meta.folder.starts_with(u))
                && let Some(br) = s.branch.clone()
            {
                s.meta.worktree = Some(crate::git::Worktree {
                    repo: s.meta.project.clone(),
                    path: s.meta.folder.clone(),
                    branch: br,
                    repos: Vec::new(),
                });
                need_save = true;
            }
            let is_visible =
                self.current == Some(tk) || self.split.is_some_and(|sp| sp.other == tk);
            if git && (tk == key || is_visible) {
                refresh_keys.push(tk);
            }
        }
        if need_save {
            self.save_index();
        }
        for tk in refresh_keys {
            self.refresh_diffs(tk);
            if self.current == Some(tk) {
                self.refresh_git(tk);
            }
        }
    }

    /// Find where the diffs of the calls of the session `key` that have
    /// just ended start in their files.
    pub(crate) fn place(&mut self, key: u64) {
        let Some(s) = self.sessions.at_mut(key) else {
            return;
        };
        let calls = std::mem::take(&mut s.placing);
        if !calls.is_empty() {
            let (host, working) = (s.host, matches!(s.state, State::Working));
            self.call(host, Call::Place { key, calls });
            // An edit made: the Diff tab shows it now, not at the turn's end.
            self.refresh_diffs(key);
            if working
                && self.current == Some(key)
                && self.settings.proactive_panels
                && !self.panes.right
            {
                self.columns
                    .entry(key)
                    .or_default()
                    .open(super::Surface::Diff);
                self.panes.whole = false;
                self.panes.right = true;
            }
        }
    }

    /// Read again what the session `key` shows changed, as git says it now.
    pub(crate) fn refresh_diffs(&self, key: u64) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        if s.git_dir().is_none() {
            return;
        }
        let Some(dir) = s.git_dir() else { return };
        let no_spacing = self.settings.no_spacing;
        // Once a turn is checkpointed, what it shows is what changed since.
        let call = Call::Uncommitted {
            dir: s.meta.folder.clone(),
            key,
            since: s.first().map(str::to_owned),
            no_spacing,
        };
        self.call(s.host, call);
        let wanted_scope = s.git.scoped.as_ref().map(|(sc, _)| sc.clone()).or_else(|| {
            (self.current == Some(key)
                && matches!(
                    self.review.scope,
                    Scope::Branch | Scope::Commit(_) | Scope::Uncommitted
                ))
            .then(|| self.review.scope.clone())
        });
        if let Some(scope) = wanted_scope {
            let call = Call::ScopeDiff {
                dir,
                key,
                scope,
                base: s.git.compare_to.clone(),
                no_spacing,
            };
            self.call(s.host, call);
        }
    }

    /// Every other minute, read again the pull requests of the sessions on
    /// branches of their own (their worktrees') and of the one on screen,
    /// as t3code watches its threads' pull requests and their checks.
    pub(crate) fn poll_prs(&mut self) {
        self.pr_tick += 1;
        if !self.pr_tick.is_multiple_of(2) {
            return;
        }
        let now = SystemTime::now();
        for s in self.sessions.all.iter().filter(|s| {
            s.git_dir().is_some()
                && (s.meta.worktree.is_some() || Some(s.key) == self.current)
                && (!self.is_read_only_host(s.host) || self.settings_on(s.host).pr_sharing)
        }) {
            if let Some(dir) = s.git_dir() {
                self.review.pr_checked_at.borrow_mut().insert(s.key, now);
                self.call(s.host, Call::ReadPr { dir, key: s.key });
            }
        }
    }

    /// Ask for the files of the folder `at` git sees, for the column's
    /// Files tab and for `@`.
    pub(crate) fn list_files(&self, at: &super::Place) {
        let folder = at.folder.clone();
        self.call(at.host, Call::ListFiles { folder });
    }

    /// Ask the server `host` for what the file at `path` there holds, for
    /// its tab in the column.
    pub(crate) fn read_file(&self, host: crate::hub::Host, path: PathBuf) {
        self.call(host, Call::ReadFile { path, full: false });
    }

    /// Ask the server `host` for the full contents of a truncated minified file.
    pub(crate) fn read_file_full(&self, host: crate::hub::Host, path: PathBuf) {
        self.call(host, Call::ReadFile { path, full: true });
    }

    /// Show the changes of `scope`; the branch's and a commit's are read
    /// from git first.
    pub(crate) fn ask_scope(&mut self, scope: &Scope) {
        let Some(key) = self.current else { return };
        if !matches!(scope, Scope::Branch | Scope::Commit(_) | Scope::Uncommitted) {
            return;
        }
        let no_spacing = self.settings.no_spacing;
        if let Some(s) = self.sessions.at_mut(key) {
            s.git.scoped = None;
            let Some(dir) = s.git_dir() else { return };
            let (host, base) = (s.host, s.git.compare_to.clone());
            let call = Call::ScopeDiff {
                dir,
                key,
                scope: scope.clone(),
                base,
                no_spacing,
            };
            self.call(host, call);
        }
    }

    /// Make the branch `name` where the session works, and check it out.
    pub fn new_branch(&mut self, name: &str, cx: &mut Context<Self>) {
        let name = name.trim().replace(' ', "-");
        if !name.is_empty() {
            self.branch_action(crate::repo::GitAction::NewBranch(name), cx);
        }
    }

    /// Check out, or make, a branch where the session on screen works:
    /// not while a session is at work in that checkout.
    fn branch_action(&mut self, action: crate::repo::GitAction, cx: &mut Context<Self>) {
        self.popup = super::Popup::Closed;
        let Some(s) = self.session() else { return };
        let (host, key, prefix) = (s.host, s.key, self.branch_prefix(s));
        let Some(dir) = s.git_dir() else { return };
        let busy = self.sessions.all.iter().any(|o| {
            o.host == host
                && (o.meta.folder == dir || dir.starts_with(&o.meta.folder))
                && matches!(o.state, State::Working | State::Opening)
        });
        if busy {
            self.trouble(
                crate::tr("The branch is not switched"),
                Some(crate::tr("A thread is at work in this checkout.").into()),
                None,
            );
            cx.notify();
            return;
        }
        let call = Call::Git {
            dir,
            action,
            prefix,
            left_out: Vec::new(),
            key,
        };
        self.call(host, call);
        cx.notify();
    }

    /// Begin a session in the worktree the session `key` works in.
    pub fn new_in_worktree(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fresh) = self
            .sessions
            .at(key)
            .is_some_and(|s| s.meta.worktree.is_some() && !self.session_shut(s))
            .then(|| self.beside(key))
            .flatten()
        else {
            return;
        };
        let new = fresh.key;
        self.sessions.all.push(fresh);
        self.show(new, window, cx);
    }

    /// Have the writer write the commit message for the session `key`;
    /// it goes in the commit form.
    pub fn ask_message(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(dir) = self
            .sessions
            .at(key)
            .and_then(crate::session::Session::git_dir)
        else {
            return;
        };
        if let Some(s) = self.sessions.at_mut(key) {
            s.git.writing_message = true;
        }
        self.ask_writer(key, crate::writer::Ask::Commit { dir });
        cx.notify();
    }

    /// Have the writer write the pull request for the session `key`'s
    /// branch; once it has, what is left is committed with the message
    /// in the form, pushed, and the pull request opened.
    pub fn ask_pr(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(dir) = self
            .sessions
            .at(key)
            .and_then(crate::session::Session::git_dir)
        else {
            return;
        };
        let message = self.commit_message(cx);
        self.review.committing = false;
        if let Some(s) = self.sessions.at_mut(key) {
            s.git.step = Some(crate::tr("Writing the pull request").into());
        }
        self.ask_writer(key, crate::writer::Ask::Pr { dir, message });
        cx.notify();
    }

    /// Begin or edit a comment on line `line` of `path`.
    pub fn begin_comment(
        &mut self,
        path: std::path::PathBuf,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let existing = self
            .review
            .comments
            .iter()
            .find(|c| c.0 == path && c.1 == line)
            .map(|c| c.2.clone())
            .unwrap_or_default();
        self.review.commenting = Some((path, line));
        self.review
            .comment
            .update(cx, |i, cx| i.set_value(existing, window, cx));
        window.focus(
            &gpui::Focusable::focus_handle(self.review.comment.read(cx), cx),
            cx,
        );
        cx.notify();
    }

    /// The comment written, kept with its line and timestamp.
    pub(crate) fn add_comment(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some((path, line)) = self.review.commenting.take() {
            self.review
                .comments
                .retain(|c| !(c.0 == path && c.1 == line));
            self.review
                .comment_times
                .insert((path.clone(), line), SystemTime::now());
            self.review
                .comments
                .push((path, line, text.trim().to_owned()));
        }
        cx.notify();
    }

    /// Save the active draft comment from the input field, if non-empty.
    pub(crate) fn save_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.review.comment.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.review
            .comment
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.add_comment(&text, cx);
    }

    /// Cancel drafting the current inline comment.
    pub(crate) fn cancel_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review.commenting = None;
        self.review
            .comment
            .update(cx, |i, cx| i.set_value("", window, cx));
        cx.notify();
    }

    pub fn drop_comment(&mut self, path: &std::path::Path, line: usize, cx: &mut Context<Self>) {
        self.review
            .comments
            .retain(|c| !(c.0 == path && c.1 == line));
        self.review
            .comment_times
            .remove(&(path.to_path_buf(), line));
        cx.notify();
    }

    /// The comments, put in the line as a message to the agent, to be sent
    /// as you see fit.
    pub fn send_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_write_in_thread() {
            return;
        }
        let Some(folder) = self.session().map(|s| s.meta.folder.clone()) else {
            return;
        };
        self.review.comment_times.clear();
        let mut text = String::new();
        for (path, line, said) in std::mem::take(&mut self.review.comments) {
            let path = path
                .strip_prefix(&folder)
                .unwrap_or(&path)
                .display()
                .to_string();
            let _ = writeln!(text, "- {path}:{line} — {said}");
        }
        self.add_context(crate::session::Context::Review, text.trim_end(), window, cx);
    }
}
