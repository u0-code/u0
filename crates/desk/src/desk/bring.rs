//! Threads brought in (issue #243). A session an agent lists that u0 has
//! not seen is archived as found (`Session::listed`); as a project is
//! added, the threads its agents keep there are offered, and those you
//! tick come into the sidebar. Later, its menu offers those found since
//! and those left out.

#[path = "../thread/bring.rs"]
mod view;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

use gpui::component::input::{InputEvent, InputState};
use gpui::{AppContext as _, Context, Entity, Window};

use super::{Desk, Place};
use crate::{
    hub::{Host, Stage},
    session::Session,
    store::Found,
};

/// Threads older than this fold under one line per agent.
pub const OLDER: Duration = Duration::from_hours(24 * 30);
/// What **Last 7 days** ticks.
pub const WEEK: Duration = Duration::from_hours(24 * 7);

/// What the desk holds of threads being brought in.
pub struct Bringing {
    /// Projects just added, each with the agents not yet heard from.
    pub added: Vec<(Place, Vec<String>)>,
    /// The project the dialog is open on, and whether as it was added.
    pub open: Option<(Place, bool)>,
    /// The dialog shows those left out before, rather than those found.
    pub left: bool,
    /// What you ticked or unticked, by session; the rest as they start.
    pub ticks: HashMap<u64, bool>,
    /// The agents whose threads older than `OLDER` are shown.
    pub older: HashSet<String>,
    pub search: Entity<InputState>,
    /// Why an agent could not list its threads, by server and agent.
    pub failed: HashMap<(Host, String), String>,
    /// The projects added while this window runs, whose sidebar says how
    /// many of their threads stay archived.
    pub told: HashSet<Place>,
}

impl Bringing {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&search, |_, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            added: Vec::new(),
            open: None,
            left: false,
            ticks: HashMap::new(),
            older: HashSet::new(),
            search,
            failed: HashMap::new(),
            told: HashSet::new(),
        }
    }
}

/// What the link on a project's quiet footer line does (`SidebarStates` cells 9–11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteAct {
    Review,
    NewThread,
}

/// Whether `s` was found in `p` and is as `found` says.
fn found_as(s: &Session, p: &Place, found: Found) -> bool {
    s.parent.is_none() && Place::project_of(s) == *p && s.meta.flags.found == Some(found)
}

/// Whether `s` is older than `span` at `now`.
pub fn older_than(s: &Session, span: Duration, now: SystemTime) -> bool {
    now.duration_since(s.meta.updated).unwrap_or_default() > span
}

impl Desk {
    /// The threads found in `p` and not brought in, `found` (new, or left
    /// out before), newest first.
    pub fn found_in(&self, p: &Place, found: Found) -> Vec<&Session> {
        let mut all: Vec<&Session> = (self.sessions.all.iter())
            .filter(|s| found_as(s, p, found) && !self.deleting(s.key))
            .collect();
        all.sort_by_key(|s| std::cmp::Reverse(s.meta.updated));
        all
    }

    /// Whether `s` is ticked to be brought in: as you said, or, until
    /// you say, one found that runs now in a terminal.
    pub fn ticked(&self, s: &Session) -> bool {
        (self.bringing.ticks.get(&s.key).copied())
            .unwrap_or(s.elsewhere && s.meta.flags.found == Some(Found::New))
    }

    /// `p` was added just now: its agents are asked for the threads they
    /// keep there, those not running started to be asked, and what they
    /// find is offered.
    pub(crate) fn bring_from(&mut self, p: &Place, agents: Vec<String>) {
        let mut asked = Vec::new();
        for agent in agents {
            let ready = (self.slot(p.host, &agent))
                .is_some_and(|s| matches!(s.stage, Stage::Ready | Stage::Starting));
            if self.list_sessions(p.host, &agent) {
                asked.push(agent);
            } else if ready {
                // It lists as it starts.
                self.start_for(p.host, &agent);
                asked.push(agent);
            }
        }
        self.bringing.added.push((p.clone(), asked));
    }

    /// `agent` on `host` listed its threads, or could not (`why`).
    pub(crate) fn answered(&mut self, host: Host, agent: &str, why: Option<String>) {
        let at = (host, agent.to_owned());
        match why {
            Some(why) => self.bringing.failed.insert(at, why),
            None => self.bringing.failed.remove(&at),
        };
        for (p, waiting) in &mut self.bringing.added {
            if p.host == host {
                waiting.retain(|a| a != agent);
            }
        }
    }

    /// Whether the dialog's agents of `p` are still being asked.
    pub fn still_listing(&self, p: &Place) -> bool {
        (self.bringing.added.iter()).any(|(q, waiting)| q == p && !waiting.is_empty())
    }

    /// Offer the threads found in a project just added, once its agents
    /// found any; one whose agents all found none was added empty.
    pub(crate) fn offer_bringing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.bringing.open.as_ref().map(|(p, _)| p.clone());
        let found: Vec<Place> = (self.bringing.added.iter())
            .map(|(p, _)| p.clone())
            .filter(|p| !self.found_in(p, Found::New).is_empty())
            .collect();
        self.bringing.added.retain(|(p, waiting)| {
            !waiting.is_empty() || found.contains(p) || open.as_ref() == Some(p)
        });
        if open.is_none()
            && let Some(p) = found.into_iter().next()
        {
            self.open_bringing(p, true, window, cx);
        }
    }

    /// Open the dialog on the threads found in `p` (`adding`: as it was
    /// added), from its menu, the palette or its settings.
    pub fn bring_threads(&mut self, p: &Place, window: &mut Window, cx: &mut Context<Self>) {
        self.popup = super::Popup::Closed;
        self.open_bringing(p.clone(), false, window, cx);
    }

    fn open_bringing(
        &mut self,
        p: Place,
        adding: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.bringing.left = self.found_in(&p, Found::New).is_empty();
        self.bringing.open = Some((p, adding));
        self.bringing.ticks.clear();
        self.bringing.older.clear();
        (self.bringing.search).update(cx, |i, cx| i.set_value("", window, cx));
        view::open_bringing(window, cx);
    }

    /// The threads shown in the dialog now: of its tab, matching what is
    /// searched.
    pub fn bring_rows(&self, p: &Place, cx: &gpui::App) -> Vec<&Session> {
        let words = self.bringing.search.read(cx).value().trim().to_lowercase();
        let tab = if self.bringing.left {
            Found::Left
        } else {
            Found::New
        };
        (self.found_in(p, tab).into_iter())
            .filter(|s| words.is_empty() || s.meta.title.to_lowercase().contains(&words))
            .collect()
    }

    /// Tick each of `keys`, or untick it.
    pub fn tick(&mut self, keys: &[u64], on: bool, cx: &mut Context<Self>) {
        for key in keys {
            self.bringing.ticks.insert(*key, on);
        }
        cx.notify();
    }

    /// Tick those shown from the last week (`Some(WEEK)`), all (`None`
    /// with `on`), or none.
    pub fn tick_shown(&mut self, within: Option<Duration>, on: bool, cx: &mut Context<Self>) {
        let Some((p, _)) = self.bringing.open.clone() else {
            return;
        };
        let now = SystemTime::now();
        let ticks: Vec<(u64, bool)> = (self.bring_rows(&p, cx).into_iter())
            .map(|s| (s.key, within.map_or(on, |w| !older_than(s, w, now))))
            .collect();
        self.bringing.ticks.extend(ticks);
        cx.notify();
    }

    /// Bring in what is ticked, of either tab, into the sidebar. The
    /// dialog closing leaves the rest archived (`bringing_closed`).
    pub fn bring_in(&mut self, cx: &mut Context<Self>) {
        let Some((p, _)) = self.bringing.open.clone() else {
            return;
        };
        let keys: Vec<u64> = (self.sessions.all.iter())
            .filter(|s| {
                (found_as(s, &p, Found::New) || found_as(s, &p, Found::Left)) && self.ticked(s)
            })
            .map(|s| s.key)
            .collect();
        for key in keys {
            if let Some(s) = self.sessions.at_mut(key) {
                s.meta.flags.archive(false);
            }
        }
        self.save_index();
        cx.notify();
    }

    /// The dialog closed, however: those found and not brought in are
    /// left out, in the Archive; a project just added says how many.
    pub(crate) fn bringing_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((p, adding)) = self.bringing.open.take() else {
            return;
        };
        for s in &mut self.sessions.all {
            if found_as(s, &p, Found::New) {
                s.meta.flags.found = Some(Found::Left);
            }
        }
        if adding {
            self.bringing.told.insert(p.clone());
        }
        self.bringing.added.retain(|(q, _)| *q != p);
        self.bringing.ticks.clear();
        self.save_index();
        // Another project added may wait its turn, once this has gone.
        let desk = cx.entity();
        window.defer(cx, move |window, cx| {
            desk.update(cx, |d, cx| d.offer_bringing(window, cx));
        });
        cx.notify();
    }

    /// What the sidebar says under the project `p`, and what its trailing
    /// link does (`SidebarStates` cells 9–11): threads found in a terminal
    /// since it was added, older threads archived when added, a moved folder,
    /// or an empty project ready for its first thread.
    pub fn bring_note(&self, p: &Place, shown: usize) -> Option<(String, Option<NoteAct>)> {
        if self.bringing.open.as_ref().is_some_and(|(q, _)| q == p) {
            return None;
        }
        let new = self.found_in(p, Found::New).len();
        if new > 0 {
            return Some((
                crate::tr_with("%{n} new from a terminal", &[("n", &new)]).into(),
                Some(NoteAct::Review),
            ));
        }
        let left = self.found_in(p, Found::Left).len();
        if left > 0 && self.bringing.told.contains(p) {
            return Some((
                crate::tr_with("%{n} older threads archived", &[("n", &left)]).into(),
                Some(NoteAct::Review),
            ));
        }
        let none = shown == 0
            && !self.still_listing(p)
            && !(self.sessions.all.iter())
                .any(|s| self.listed_now(s) && Place::project_of(s) == *p);
        if !none {
            return None;
        }
        if self.held.get(p).is_some_and(|h| h.missing) {
            return Some((crate::tr("Nothing here — folder moved").into(), None));
        }
        Some((
            crate::tr("No threads here yet").into(),
            Some(NoteAct::NewThread),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_threads_match_their_project_without_subagents_and_age_against_windows() {
        let now = SystemTime::now();
        let p = Place::new(Host::HERE, "/p");
        let other = Place::new(Host::HERE, "/q");

        let mut s = Session::new(1, "claude-acp", "/p".into());
        s.meta.flags.archived = true;
        s.meta.flags.found = Some(Found::New);
        s.meta.updated = now - Duration::from_hours(24 * 10);

        assert!(found_as(&s, &p, Found::New));
        assert!(!found_as(&s, &p, Found::Left));
        assert!(!found_as(&s, &other, Found::New));
        assert!(older_than(&s, WEEK, now));
        assert!(!older_than(&s, OLDER, now));

        s.parent = Some(99);
        assert!(!found_as(&s, &p, Found::New));
    }
}
