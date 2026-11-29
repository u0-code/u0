//! What u0 has an agent write for you (`writer`): asked, on the server
//! the session is on, of the writer chosen in that server's settings, or
//! else of the session's own agent, and put where it was asked for when it
//! comes back: a session's title, its worktree's branch, a commit message,
//! a pull request, what you might say next.

use gpui::{Context, Window};

use super::{Desk, lists::Waiting};
use crate::{
    proto::Call,
    repo::GitAction,
    session::Item,
    writer::{Ask, Order},
};

impl Desk {
    /// Have the writer write what `ask` asks for the session `key`: now,
    /// or once its agent runs.
    /// A guide to a pull request is written for the PRs page's project,
    /// not a session's.
    pub(crate) fn ask_writer(&mut self, key: u64, ask: Ask) {
        self.ask_writer_on(None, key, ask);
    }

    pub(crate) fn ask_writer_on(
        &mut self,
        host_hint: Option<crate::hub::Host>,
        key: u64,
        ask: Ask,
    ) {
        let (host, own) = match (&ask, self.sessions.at(key)) {
            (Ask::Guide { dir, .. }, _) => {
                let Some(host) = host_hint.or_else(|| self.forge.folder.as_ref().map(|p| p.host))
                else {
                    return;
                };
                let p = super::Place::new(host, dir.clone());
                if !self.settings_on(p.host).of_at(&p.folder).review_guides {
                    self.abort_writer(p.host, key, ask, None);
                    return;
                }
                let Some(agent) = self.agent_for(&p) else {
                    self.abort_writer(
                        p.host,
                        key,
                        ask,
                        Some(crate::tr("No agent is on to write it").into()),
                    );
                    return;
                };
                (p.host, agent)
            }
            // A theme is the window's own, written by the writer here.
            (Ask::Theme { .. }, _) => {
                let agent = self
                    .slots
                    .iter()
                    .find(|s| {
                        s.host == crate::hub::Host::HERE
                            && (s.usable() || matches!(s.stage, crate::hub::Stage::Failed(_)))
                    })
                    .map(|s| s.entry.id.clone());
                let Some(agent) = agent else {
                    self.abort_writer(
                        crate::hub::Host::HERE,
                        key,
                        ask,
                        Some(crate::tr("No agent is on to write it").into()),
                    );
                    return;
                };
                (crate::hub::Host::HERE, agent)
            }
            (_, Some(s)) => (s.host, s.meta.agent.clone()),
            (_, None) => {
                self.abort_writer(host_hint.unwrap_or(crate::hub::Host::HERE), key, ask, None);
                return;
            }
        };
        if self.is_read_only_host(host) {
            self.abort_writer(host, key, ask, None);
            return;
        }
        let agent = self.writer_on(host, own);
        let w = &self.settings_on(host).writer;
        let model = (w.agent.as_ref() == Some(&agent))
            .then(|| w.model.clone())
            .flatten();
        let yours = match &ask {
            Ask::Title { .. } => w.titles.clone(),
            Ask::Branch { .. } => w.branches.clone(),
            Ask::Commit { .. } | Ask::Pr { .. } => w.changes.clone(),
            Ask::Guide { .. } => w.guides.clone(),
            Ask::Next { .. } | Ask::Theme { .. } => String::new(),
            Ask::Transcript { .. } => w.transcripts.clone(),
        };
        let Some((dir, delete, close)) = self.aside_place(host, &agent) else {
            if self.start_for(host, &agent) {
                self.waiting.push((host, agent, Waiting::Write(key, ask)));
            } else {
                self.abort_writer(
                    host,
                    key,
                    ask,
                    Some(crate::tr("No agent is on to write it").into()),
                );
            }
            return;
        };
        let order = Order {
            agent,
            model,
            key,
            ask,
            yours,
            dir,
            delete,
            close,
        };
        self.call(host, Call::Write(order));
    }

    /// The agent that writes on `host`: the writer chosen there, while it
    /// can be started, or else `own`.
    fn writer_on(&self, host: crate::hub::Host, own: String) -> String {
        (self.settings_on(host).writer.agent.clone())
            .filter(|a| {
                self.slot(host, a)
                    .is_some_and(|s| s.usable() || matches!(s.stage, crate::hub::Stage::Failed(_)))
            })
            .unwrap_or(own)
    }

    /// Have the writer title the session `key` again, from what you said
    /// in it; from its title, while what was said is not read yet.
    pub fn retitle(&mut self, key: u64, cx: &mut Context<Self>) {
        self.popup = super::Popup::Closed;
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        let said: Vec<&str> = (s.items.iter())
            .filter_map(|i| match i {
                Item::You(t) => Some(t.as_str()),
                _ => None,
            })
            .take(3)
            .collect();
        let said = if said.is_empty() {
            s.meta.title.clone()
        } else {
            said.join("\n\n")
        };
        self.ask_writer(key, Ask::Title { said });
        cx.notify();
    }

    /// After a turn of the session `key` that ended well, what you might
    /// say next, when you asked for it.
    pub(crate) fn suggest_next(&mut self, key: u64) {
        let Some(s) = self.sessions.at(key).filter(|s| s.parent.is_none()) else {
            return;
        };
        if !self.settings_on(s.host).writer.suggest {
            return;
        }
        let last = |you: bool| {
            s.items.iter().rev().find_map(|i| match i {
                Item::You(t) if you => Some(t.clone()),
                Item::Agent(t) if !you => Some(t.clone()),
                _ => None,
            })
        };
        if let (Some(said), Some(answer)) = (last(true), last(false)) {
            self.ask_writer(key, Ask::Next { said, answer });
        }
    }

    pub(crate) fn abort_writer(
        &mut self,
        host: crate::hub::Host,
        key: u64,
        ask: Ask,
        why: Option<String>,
    ) {
        if let Some(s) = self.sessions.at_mut(key) {
            s.git.writing_message &= !matches!(ask, Ask::Commit { .. });
            if matches!(ask, Ask::Pr { .. }) {
                s.git.step = None;
            }
        }
        if matches!(ask, Ask::Theme { .. }) {
            self.pages.theme_asked = false;
        }
        match ask {
            Ask::Guide { dir, n, head } => {
                let place = super::Place::new(host, dir);
                self.forge.pr.guide = why.map(|e| (place, n, head, Some(Err(e))));
            }
            Ask::Transcript { heard } => {
                if self.dictation.as_ref().is_some_and(|d| {
                    d.cleaning.as_deref() == Some(&heard) && d.session.unwrap_or(key) == key
                }) {
                    let session = self.dictation.take().and_then(|d| d.session).or(Some(key));
                    self.queue_dictated(session, &heard);
                    if let Some(why) = why {
                        self.trouble(
                            crate::tr("The writer couldn't write what you dictated, cleaned up"),
                            Some(why),
                            None,
                        );
                    }
                }
            }
            Ask::Next { .. } => {}
            other => {
                if let Some(why) = why {
                    let what = match other {
                        Ask::Title { .. } => "The writer couldn't write a title",
                        Ask::Branch { .. } => "The writer couldn't write the branch's name",
                        Ask::Commit { .. } => "The writer couldn't write the commit message",
                        Ask::Pr { .. } => "The writer couldn't write the pull request",
                        Ask::Theme { .. } => "The writer couldn't write the theme",
                        Ask::Guide { .. } | Ask::Transcript { .. } | Ask::Next { .. } => {
                            unreachable!()
                        }
                    };
                    self.trouble(crate::tr(what), Some(why), None);
                }
            }
        }
    }

    /// What the writer on `host` wrote for the session `key`, put where it was
    /// asked for; or why it did not write it.
    pub(super) fn written(
        &mut self,
        host: crate::hub::Host,
        key: u64,
        ask: Ask,
        result: Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.sessions.at_mut(key) {
            s.git.writing_message &= !matches!(ask, Ask::Commit { .. });
            if matches!(ask, Ask::Pr { .. }) {
                s.git.step = None;
            }
        }
        if matches!(ask, Ask::Theme { .. }) {
            self.pages.theme_asked = false;
        }
        if let Ask::Guide { dir, n, head } = ask {
            self.guide_written(super::Place::new(host, dir), n, head, result);
            cx.notify();
            return;
        }
        let text = match result {
            // A suggestion that did not come is no news.
            Err(_) if matches!(ask, Ask::Next { .. }) => return,
            Err(why) => {
                // What you dictated goes in as it was heard all the same.
                if let Ask::Transcript { heard } = &ask {
                    self.cleaned(key, heard, heard, window, cx);
                }
                let what = match ask {
                    Ask::Title { .. } => "The writer couldn't write a title",
                    Ask::Branch { .. } => "The writer couldn't write the branch's name",
                    Ask::Commit { .. } => "The writer couldn't write the commit message",
                    Ask::Pr { .. } => "The writer couldn't write the pull request",
                    Ask::Next { .. } => "The writer couldn't write what to say next",
                    Ask::Transcript { .. } => {
                        "The writer couldn't write what you dictated, cleaned up"
                    }
                    Ask::Guide { .. } => "The writer couldn't write the review guide",
                    Ask::Theme { .. } => "The writer couldn't write the theme",
                };
                self.trouble(crate::tr(what), Some(why), None);
                return;
            }
            Ok(text) => text,
        };
        match ask {
            Ask::Title { .. } => {
                let Some(s) = self.sessions.at_mut(key) else {
                    return;
                };
                if text.is_empty() || s.meta.title == text {
                    self.done(crate::tr("The title already fits"), None);
                    return;
                }
                s.meta.title = text;
                s.meta.renamed = true;
                self.save_index();
            }
            Ask::Branch { semantic, .. } => {
                let Some(s) = self.sessions.at(key) else {
                    return;
                };
                let Some(wt) = s.meta.worktree.as_ref() else {
                    return;
                };
                let own = self.settings_on(s.host).of_at(&s.meta.project);
                let prefix = self.branch_prefix(s);
                let (kind, branch_slug) = if semantic {
                    text.split_once('/')
                        .map_or((None, text.as_str()), |(k, rest)| (Some(k), rest))
                } else {
                    (None, text.as_str())
                };
                let name =
                    crate::git::format_branch(&own.branch_template, &prefix, kind, branch_slug);
                if wt.branch != name {
                    let call = Call::Git {
                        dir: wt.path.clone(),
                        action: GitAction::RenameBranch(name),
                        prefix: prefix.clone(),
                        left_out: Vec::new(),
                        key,
                    };
                    self.call(s.host, call);
                }
            }
            Ask::Commit { .. } => {
                if self.current == Some(key) {
                    self.review
                        .message
                        .update(cx, |m, cx| m.set_value(&text, window, cx));
                    self.review.committing = true;
                }
            }
            Ask::Pr { message, .. } => {
                let (title, body) = text.split_once('\n').unwrap_or((&text, ""));
                let action = GitAction::PullRequest {
                    message,
                    title: title.trim().trim_start_matches("# ").to_owned(),
                    body: body.trim().to_owned(),
                };
                self.git_in(key, action, Some(window), cx);
            }
            Ask::Next { .. } => {
                if !text.is_empty() {
                    self.composer.suggested = Some((key, text));
                }
            }
            Ask::Transcript { heard } => self.cleaned(key, &heard, &text, window, cx),
            Ask::Guide { .. } => {}
            Ask::Theme { .. } => match crate::themes::from_kit_json(&text) {
                Ok(theme) => self.import(theme, window, cx),
                Err(why) => self.trouble(
                    crate::tr("The writer couldn't write the theme"),
                    Some(why),
                    None,
                ),
            },
        }
        cx.notify();
    }
}
