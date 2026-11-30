//! The command palette (⌘K), as t3code's: gpui-kit's Command in a dialog
//! over the window. With nothing typed, what can be done now and the
//! sessions used last; typed, what answers best (`rank`) in t3code's
//! groups. ⌘P looks through the project's files and ⇧⌘F through the words
//! in them, in the same dialog. And the sessions in the sidebar's order,
//! gone to by number (⌘1 to ⌘9) or one after another.

use std::{cell::Cell, collections::HashMap, ops::Range, path::PathBuf, rc::Rc, time::SystemTime};

use gpui::{
    AnyElement, AppContext as _, BoxShadow, Context, Entity, Focusable as _, FontWeight,
    HighlightStyle, InteractiveElement as _, IntoElement as _, Keystroke, MouseButton,
    ParentElement as _, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledText, Window, div, point, prelude::FluentBuilder as _, px,
};

use gpui::component::input::{Input, InputEvent, InputState, Position};
use u0ui::{
    components::{Button as CarbonButton, ButtonSize, ButtonVariant, Kbd as CarbonKbd, KbdGroup},
    icons::{CarbonIcon, Icon as CarbonUiIcon, IconSize},
    theme::color,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::palette::{FileResultRow, PaletteItem},
};

use super::{Desk, lists, rank};
use crate::{fonts::Faces, theme, ui, when};

mod pages;
mod said;
use pages::Sub;

/// What the palette looks through with nothing else open, as its line and
/// the command box in the bar over the thread say.
pub(crate) const SEARCHES: &str = "Search threads, projects, commands and settings";

/// What a row of the palette does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Act {
    /// One of the window's actions, by its name in `keys::ACTIONS`.
    Key(&'static str),
    /// One of the palette's pages, opened over it.
    Sub(Sub),
    /// The server a project is added, cloned or made on, chosen.
    On(crate::hub::Host),
    /// A folder to make a project, and begin a session in.
    Adopt(super::Place),
    /// The system's folder picker, for a project.
    Choose,
    /// Where new and cloned projects go, chosen.
    ChooseParent,
    Clone(String),
    CancelClone,
    Make(String, bool),

    CopyThread,
    CopyPromptLink,
    CopyVersion,
    Restart,
    Retitle,
    NewInWorktree,
    Beside,
    Unread,
    Restore,
    Delete,
    PinProject(super::Place),
    ProjectSettings(super::Place),
    BringIn(super::Place),
    Look(crate::settings::Look),
    Tab(crate::pages::Tab),
    Go(u64),
    /// A project: its latest session not done, else a new one.
    Open(super::Place),
    NewIn(super::Place),
    /// A file to open, by its name in the project (with ":line").
    File(String),
    /// A new session in a project on a pull request's own branch, in a
    /// worktree.
    FromPr(super::Place, u64, String),
    /// A new session in a project about an issue: its number and title
    /// begin what you write.
    FromIssue(super::Place, u64, String),
    /// A pull request or issue linked to the session on screen, or
    /// unlinked where it was.
    Link(crate::store::Link),
    /// A tag put on the session `key`, or taken off where it was.
    Tag(u64, String),
    /// Switch or hand off the thread to another agent (`Switch agent`).
    SwitchAgent(String),
    /// The thread's item `n` (a waiting request) brought into view.
    Reveal(usize),
    /// A thread opened at its item where what was found was said.
    Said(u64, usize),
    /// Approve a waiting permission request right from the palette.
    Approve(
        u64,
        u64,
        agent_client_protocol::v1::schema::PermissionOption,
    ),
    /// Send pending diff review comments to the thread's agent.
    SendComments,
    /// Open the commit form in the Diff column.
    Commit,
}

/// What the palette looks through: everything, the project's files
/// (⌘P), or the words in them (⇧⌘F).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Through {
    #[default]
    Everything,
    Files,
    Words,
}

/// The palette: whether it is open, what is typed and chosen in it, what
/// it looks through and the words it found there.
pub struct Palette {
    pub open: bool,
    pub input: Entity<InputState>,
    pub selected: usize,
    pub scroll: ScrollHandle,
    pub box_center: Rc<Cell<Option<f32>>>,
    pub through: Through,
    pub grep: Vec<(String, String)>,
    /// What was said in the threads that answers what is typed.
    heard: said::Heard,
    /// The pages open over its root, each with what was typed under it.
    pub pages: Vec<(Sub, String)>,
    /// The folders in each folder a path typed to add a project is in.
    pub folders: HashMap<super::Place, Vec<String>>,
    /// The repositories `gh` listed on each server, for `Clone a repository`.
    pub repos: HashMap<crate::hub::Host, Vec<crate::github::Repo>>,
    /// The server a project is added on, cloned on or made on.
    pub on: crate::hub::Host,
    /// How words are looked for (⇧⌘F): case, whole words, a pattern.
    pub how: crate::git::Match,
    /// What had the keys before it opened, to have them again.
    pub back_to: Option<gpui::FocusHandle>,
    /// What it looked through before it was turned to this, while open:
    /// where Escape goes back to.
    pub from: Option<Through>,
    /// Line/column target waiting for an opened file viewer tab to finish loading.
    pub pending_jump: Option<(PathBuf, Position)>,
}

impl Palette {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(&input, window, |this, inp, e: &InputEvent, _, cx| {
            if matches!(e, InputEvent::Change) {
                let query = inp.read(cx).value().to_string();
                this.palette.selected = 0;
                this.palette.scroll.scroll_to_item(0);
                this.palette_typed(&query, cx);
                cx.notify();
            }
        })
        .detach();
        Self {
            open: false,
            input,
            selected: 0,
            scroll: ScrollHandle::new(),
            box_center: Rc::new(Cell::new(None)),
            through: Through::Everything,
            grep: Vec::new(),
            heard: said::Heard::default(),
            pages: Vec::new(),
            folders: HashMap::new(),
            repos: HashMap::new(),
            on: crate::hub::Host::HERE,
            how: crate::git::Match::default(),
            back_to: None,
            from: None,
            pending_jump: None,
        }
    }
}

impl Desk {
    /// The sessions as the sidebar lists them, by project or by status;
    /// none done or put away.
    pub(crate) fn ordered(&self) -> Vec<u64> {
        self.side_order.clone()
    }

    /// Go to the `n`th session in the sidebar's order; while a menu of
    /// choices is open, choose its `n`th instead.
    pub fn nth_session(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.choose_nth(n, window, cx) {
            return;
        }
        // In the palette's New session in…, the nth project.
        if self.palette.open && self.palette.pages.last().is_some_and(|p| p.0 == Sub::NewIn) {
            return self.run_flat(n, false, window, cx);
        }
        if let Some(key) = self.ordered().get(n).copied() {
            self.show(key, window, cx);
        }
    }

    /// Go to the next session in the sidebar's order (or, `by` below zero,
    /// the one before).
    pub fn step_session(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.ordered();
        if order.is_empty() {
            return;
        }
        let at = self
            .current
            .and_then(|k| order.iter().position(|o| *o == k))
            .map_or(0, |i| i.cast_signed() + by);
        let at = at.rem_euclid(order.len().cast_signed()).cast_unsigned();
        self.show(order[at], window, cx);
    }

    /// Copy what `of` reads from the session on screen, if it has it.
    pub fn copy_of_session(
        &mut self,
        of: impl Fn(&crate::session::Session) -> Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(text) = self.session().and_then(of) {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            self.done(crate::tr("Copied"), None);
            cx.notify();
        }
    }

    /// Back to the session shown before (or ahead again), as a browser
    /// goes back.
    pub fn step_trail(&mut self, ahead: bool, window: &mut Window, cx: &mut Context<Self>) {
        let to = if ahead {
            self.trail.forward()
        } else {
            self.trail.back()
        };
        let Some(key) = to else { return };
        self.trailing = true;
        self.show(key, window, cx);
        self.trailing = false;
    }

    /// Keys to the next part of the window (F6), or the one before (⇧F6),
    /// round the sidebar, the composer and the terminals, as t3code cycles
    /// its areas; those hidden are passed over.
    pub fn next_area(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        #[derive(PartialEq)]
        enum Area {
            Sidebar,
            Composer,
            Terminals,
        }
        let side = gpui::Focusable::focus_handle(self.side.read(cx), cx);
        let line = gpui::Focusable::focus_handle(self.composer.input.read(cx), cx);
        let mut areas = Vec::new();
        if self.sidebar_shown(window) && !self.projects().is_empty() {
            areas.push(Area::Sidebar);
        }
        let thread_visible =
            self.page == super::Page::Thread && !(self.panes.whole && self.session().is_some());
        let active_composer = self
            .session()
            .cloned()
            .or_else(|| self.unbegun())
            .is_some_and(|s| {
                !self.is_read_only_host(s.host)
                    && !self.worktree_removed(&s)
                    && !s.meta.flags.archived
                    && s.parent.is_none()
            });
        if thread_visible && active_composer {
            areas.push(Area::Composer);
        }
        if self.terminal_shown()
            && self
                .session()
                .is_some_and(|s| !self.is_read_only_host(s.host))
        {
            areas.push(Area::Terminals);
        }
        if areas.is_empty() {
            return;
        }
        let now = if side.contains_focused(window, cx) {
            Some(Area::Sidebar)
        } else if line.contains_focused(window, cx) {
            Some(Area::Composer)
        } else if self.drawer.focus.contains_focused(window, cx) {
            Some(Area::Terminals)
        } else {
            None
        };
        let n = areas.len();
        let next = match now.and_then(|a| areas.iter().position(|x| *x == a)) {
            Some(at) if back => (at + n - 1) % n,
            Some(at) => (at + 1) % n,
            None if back => n - 1,
            None => 0,
        };
        let active_id = self.current.map(|k| format!("s:{k}"));
        match &areas[next] {
            Area::Sidebar => self.side.update(cx, |tree, cx| {
                if tree.selected_index().is_none() {
                    let found = active_id.as_deref().and_then(|want| {
                        (0..usize::MAX)
                            .take_while(|i| tree.entry(*i).is_some())
                            .find(|i| tree.entry(*i).is_some_and(|e| e.item().id.as_ref() == want))
                    });
                    let first_session = (0..usize::MAX)
                        .take_while(|i| tree.entry(*i).is_some())
                        .find(|i| {
                            tree.entry(*i)
                                .is_some_and(|e| e.item().id.starts_with("s:"))
                        });
                    if let Some(ix) = found.or(first_session).or(Some(0))
                        && tree.entry(ix).is_some()
                    {
                        tree.set_selected_index(Some(ix), cx);
                    }
                }
                tree.focus(window, cx);
            }),
            Area::Composer => window.focus(&line, cx),
            Area::Terminals => window.focus(&self.drawer.focus, cx),
        }
        cx.notify();
    }

    /// Look for `words` in the project's files (git grep), for the palette.
    pub(crate) fn search_words(&mut self, words: &str) {
        let Some(at) = self.palette_folder() else {
            return;
        };
        if words.trim().len() < 2 {
            self.palette.grep.clear();
            return;
        }
        let call = crate::proto::Call::Grep {
            folder: at.folder,
            words: words.trim().to_owned(),
            how: self.palette.how,
        };
        self.call(at.host, call);
    }
}

/// What leads a row.
#[derive(Debug, Clone)]
enum Lead {
    Icon(&'static str),
    /// A thread: where it stands, as the sidebar shows it; its key.
    Thread(crate::sidebar::list::Glyph, u64),
    Mark(ui::Mark),
    /// A project: its own icon, if it has one.
    Project(Option<crate::settings::Icon>),
}

/// A row of the palette: what leads it, its title (the characters in
/// `bold` set heavier), optional relative path (for `u0ui`'s `FileResultRow`),
/// what is said under it and at its end, its keys, and what it does.
#[derive(Debug, Clone)]
struct Row {
    lead: Lead,
    title: String,
    bold: Vec<Range<usize>>,
    file_path: Option<String>,
    sub: Option<String>,
    end: Option<(String, gpui::Hsla)>,
    keys: Vec<Keystroke>,
    act: Act,
    active: bool,
    dim: bool,
    /// The words it is found by beside its title.
    words: Vec<String>,
    /// The session it is, found as sessions are.
    session: Option<u64>,
}

impl Row {
    fn new(icon: &'static str, title: impl Into<String>, act: Act) -> Self {
        Self {
            lead: Lead::Icon(icon),
            title: title.into(),
            bold: Vec::new(),
            file_path: None,
            sub: None,
            end: None,
            keys: Vec::new(),
            act,
            active: false,
            dim: false,
            words: Vec::new(),
            session: None,
        }
    }

    fn sub(mut self, sub: impl Into<String>) -> Self {
        self.sub = Some(sub.into());
        self
    }
}

/// The rows of a group past which it shows no more, and its fewer beside
/// matching sessions.
const SESSIONS: usize = 20;
const BESIDE_SESSIONS: usize = 3;
const RECENT: usize = 12;
const SUGGESTED: usize = 3;
const FILES: usize = 200;
/// How tall the palette's list stands at most: the board's 468.
const LIST: f32 = 468.;

/// An action's icon, by its name in `keys::ACTIONS`.
fn icon_of(name: &str) -> &'static str {
    match name {
        "new_session" | "new_here" => "square-pen",
        "new_scratch" => "square-dashed",
        "find" | "use_selection_for_find" => "search",
        "find_next" => "arrow-down",
        "find_previous" => "arrow-up",
        "drawer" => "terminal",
        "model" | "mode" | "effort" => "sliders",
        "stop" => "square",
        "next_session" => "arrow-down",
        "previous_session" => "arrow-up",
        "toggle_sidebar" => "sidebar",
        "settings" => "settings",
        "review" => "list",
        "right_column" => "panel-right",
        "whole_right" => "expand",
        "usage" => "gauge",
        "pull_requests" => "pull-request",
        "issues" => "circle-dot",
        "light_or_dark" => "sun",
        "copy_pr" | "copy_id" => "copy",
        "settle" => "check",
        "pin" => "pin",
        "archive" => "archive",
        "take_back" => "undo-2",
        "open_folder" => "folder",
        "dictate" => "mic",
        "snapshot_window" => "camera",
        "workflows" => "play",
        "transcript_view" => "list",
        "actual_size" => "expand",
        "back" => "arrow-left",
        "ahead" | "next_area" | "next_terminal" => "arrow-right",
        "previous_area" | "previous_terminal" => "arrow-left",
        "go_to_file" => "file",
        "search_words" => "text-search",
        "pair_device" | "show_pairing_code" => "laptop",
        "palette" => "search",
        "open_surface" => "panel-right",
        "reopen_surface" => "undo-2",
        "close_surface" => "x",
        "clear_terminal" => "terminal",
        "previous_turn" => "arrow-up",
        "next_turn" => "arrow-down",
        "full_screen" => "expand",
        "zoom_in" => "plus",
        "zoom_out" | "minimize" => "minus",
        "check_for_updates" => "retry",
        "quit" => "power",
        // A chevron leads a row into a page of its own, at its end; an
        // action with no mark of its own has the plain one.
        _ => "dots",
    }
}

impl Desk {
    /// Set the palette query in the Carbon search input.
    pub(super) fn set_palette_query(
        &mut self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette.selected = 0;
        self.palette.scroll.scroll_to_item(0);
        self.palette
            .input
            .update(cx, |s, cx| s.set_value(query.to_owned(), window, cx));
    }

    /// Open the palette to look through `through` (⌘K everything, ⌘P
    /// files, ⇧⌘F words); its own key again closes it, another's changes
    /// what it looks through.
    pub fn open_palette(&mut self, through: Through, window: &mut Window, cx: &mut Context<Self>) {
        if self.welcome_shown() {
            return;
        }
        if self.palette.open && self.palette.through == through {
            self.close_palette(window, cx);
            return;
        }
        if through != Through::Everything
            && let Some(folder) = self.palette_folder()
            && !self.files.contains_key(&folder)
        {
            self.files.insert(folder.clone(), Vec::new());
            self.list_files(&folder);
        }
        self.palette.from = self.palette.open.then_some(self.palette.through);
        self.palette.through = through;
        self.palette.grep.clear();
        self.palette.heard.ask("");
        self.palette.pages.clear();
        self.palette.folders.clear();
        self.set_palette_query("", window, cx);
        self.sync_palette_placeholder(window, cx);
        if !self.palette.open {
            self.palette.open = true;
            self.palette.back_to = window.focused(cx);
            self.want_offers();
            self.close_settings(window, cx);
        }
        // Focus the search field once the overlay has mounted.
        let input = self.palette.input.clone();
        window.defer(cx, move |window, cx| {
            gpui::Focusable::focus_handle(input.read(cx), cx).focus(window, cx);
        });
        cx.notify();
    }

    /// Open the palette over everything (⌘K), or close it.
    pub fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette(Through::Everything, window, cx);
    }

    /// Escape in the palette: from the files or their words back to
    /// everything, else closed.
    pub(crate) fn palette_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match back_from(self.palette.through, self.palette.from) {
            Some(to) => self.open_palette(to, window, cx),
            None => self.close_palette(window, cx),
        }
    }

    pub(crate) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_closed(window, cx);
    }

    /// The palette's overlay has gone: return focus where it was, else to the
    /// composer.
    fn palette_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette.open {
            return;
        }
        self.palette.open = false;
        // A search not yet made is not made, and what was found goes.
        self.palette.heard.ask("");
        if let Some(back) = self.palette.back_to.take() {
            window.focus(&back, cx);
        } else if self.has_writable_composer() {
            window.focus(
                &gpui::Focusable::focus_handle(self.composer.input.read(cx), cx),
                cx,
            );
        }
        cx.notify();
    }

    /// The folder the files are looked through in: the forge page's when on
    /// `Page::Forge`, else the session's, else the project a new session
    /// would begin in.
    fn palette_folder(&self) -> Option<super::Place> {
        if matches!(self.page, super::Page::Forge(_))
            && let Some(place) = &self.forge.folder
        {
            return Some(place.clone());
        }
        self.session()
            .map(super::Place::folder_of)
            .or_else(|| self.chosen_project())
    }

    /// Open a file found in its tab in the column beside the session, as
    /// t3code opens it (and jump to `:line` when given); with no session, in
    /// your editor.
    pub(crate) fn open_file(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.page, super::Page::Forge(_))
            && let Some(place) = self.forge.folder.clone()
        {
            if self
                .session()
                .is_some_and(|s| s.host == place.host && s.meta.folder == place.folder)
            {
                self.page = super::Page::Thread;
            } else if let Some(sk) = self
                .sessions
                .all
                .iter()
                .filter(|s| {
                    s.host == place.host
                        && self.listed_now(s)
                        && (s.meta.folder == place.folder || s.meta.project == place.folder)
                })
                .max_by_key(|s| (s.meta.folder == place.folder, super::lists::used(s)))
                .map(|s| s.key)
            {
                self.page = super::Page::Thread;
                self.focus_session(sk, window, cx);
            } else if !self.is_read_only_host(place.host) {
                self.new_in(place.clone(), window, cx);
                if self.session().is_none() {
                    if place.host == crate::hub::Host::HERE {
                        self.open_named_in(None, name);
                    }
                    return;
                }
            } else {
                if place.host == crate::hub::Host::HERE {
                    self.open_named_in(None, name);
                }
                return;
            }
        } else if self.session().is_none() && self.chosen_project().is_some() {
            self.page = super::Page::Thread;
            self.onto_draft(window, cx);
            if self.session().is_none() {
                self.begin_unbegun(window, cx);
            }
        }
        if self.session().is_some() {
            self.page = super::Page::Thread;
            let (path_str, line_suffix) = split_file_query(name);
            let pos = line_suffix.and_then(parse_jump_position);
            let full = self.full_path(path_str);
            self.palette.pending_jump = pos.map(|p| (full.clone(), p));
            self.open_surface(super::Surface::File(PathBuf::from(path_str)), cx);
            if self.viewer.path.as_ref() == Some(&full) && self.viewer.shown.is_some() {
                self.apply_pending_jump(&full, window, cx);
            }
        } else if self
            .chosen_project()
            .is_none_or(|p| p.host == crate::hub::Host::HERE)
        {
            self.open_named(name);
        }
    }

    /// Open `name` in the file viewer of `session` (focusing an unfocused
    /// split pane first if needed), or in the local editor when no session holds it.
    pub(crate) fn open_file_in(
        &mut self,
        session: Option<u64>,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(sk) = session {
            self.page = super::Page::Thread;
            self.focus_session(sk, window, cx);
            self.open_file(name, window, cx);
            return;
        }
        if matches!(self.page, super::Page::Forge(_))
            && let Some(place) = self.forge.folder.clone()
            && place.host == crate::hub::Host::HERE
        {
            self.open_named_in(None, name);
            return;
        }
        self.open_file(name, window, cx);
    }

    /// Move the file viewer's cursor to any pending `:line[:col]` target once
    /// `path` is loaded in the viewer.
    pub(crate) fn apply_pending_jump(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .palette
            .pending_jump
            .as_ref()
            .is_some_and(|(p, _)| p == path)
            && let Some((_, pos)) = self.palette.pending_jump.take()
        {
            self.viewer.editor.update(cx, |ed, cx| {
                ed.set_cursor_position(pos, window, cx);
            });
        }
    }

    /// What can be done now, in t3code's order, then u0's own.
    fn actions(&self, cx: &gpui::App) -> Vec<Row> {
        let key = |name: &'static str, title: &str| Row {
            keys: crate::keys::keys_of(cx, name),
            ..Row::new(icon_of(name), crate::tr(title), Act::Key(name))
        };
        let mut rows = Vec::new();
        if let Some(project) = self.chosen_project() {
            let name = self.project_on(&project);
            let title = crate::tr_with("New thread in %{name}", &[("name", &name)]);
            let from = title
                .find(&name)
                .map_or(0, |at| title[..at].chars().count());
            rows.push(Row {
                bold: std::iter::once(from..from + name.chars().count()).collect(),
                keys: crate::keys::keys_of(cx, "new_here"),
                ..Row::new("square-pen", title, Act::NewIn(project))
            });
        }
        rows.push(Row {
            keys: crate::keys::keys_of(cx, "new_session"),
            ..Row::new(
                "square-pen",
                crate::tr("New thread in…"),
                Act::Sub(Sub::NewIn),
            )
        });
        rows.push(key("new_scratch", "New thread without a project"));
        let s = self.session();
        let s_ro = s.is_some_and(|s| self.is_read_only_host(s.host));
        if let Some(s) = s {
            rows.push(key("find", "Find in the thread"));
            rows.push(Row::new(
                "copy",
                crate::tr("Copy the conversation"),
                Act::CopyThread,
            ));
            if !s_ro && !self.session_shut(s) {
                rows.push(Row::new(
                    "copy",
                    crate::tr("Copy a link to what you are writing"),
                    Act::CopyPromptLink,
                ));
            }
            if s.git.pr.is_some() {
                rows.push(key("copy_pr", "Copy the pull request's address"));
            }
            if !s_ro {
                let shut = self.session_shut(s);
                let can_organize = self.can_organize_session(s);
                if !s.is_draft() {
                    rows.push(Row::new(
                        "retry",
                        crate::tr("Restart the thread"),
                        Act::Restart,
                    ));
                }
                if s.meta.id.is_some() && !shut && can_organize {
                    rows.push(Row::new(
                        "retry",
                        crate::tr("Regenerate title"),
                        Act::Retitle,
                    ));
                }
                if s.meta.worktree.is_some() && !shut {
                    let branch = s
                        .branch
                        .clone()
                        .unwrap_or_else(|| crate::tr("its worktree").to_string());
                    rows.push(Row::new(
                        "square-pen",
                        crate::tr_with(
                            "New thread on %{branch}",
                            &[("branch", &ui::fit(&branch, 22))],
                        ),
                        Act::NewInWorktree,
                    ));
                }
                if can_organize {
                    let pinned = s.meta.flags.pinned.is_some();
                    rows.push(key("pin", if pinned { "Unpin" } else { "Pin" }));
                    let settled = s.meta.flags.settled.is_some();
                    rows.push(key("settle", if settled { "Un-settle" } else { "Settle" }));
                    if !s.meta.flags.unread {
                        rows.push(Row::new("bell", crate::tr("Mark unread"), Act::Unread));
                    }
                }
                if self.can_fork(s) && s.beside.is_none() {
                    rows.push(Row::new(
                        "bulb",
                        crate::tr("Ask a side question"),
                        Act::Beside,
                    ));
                }
                if !s.meta.flags.archived && s.parent.is_none() && s.beside.is_none() {
                    rows.push(Row::new(
                        "sliders",
                        crate::tr("Switch agent"),
                        Act::Sub(Sub::Agent),
                    ));
                }
                if can_organize {
                    rows.push(Row::new(
                        "list",
                        crate::tr("Tag the thread"),
                        Act::Sub(Sub::Tag(None)),
                    ));
                    if s.git_dir().is_some() {
                        rows.push(Row::new(
                            "pull-request",
                            crate::tr("Link a pull request or issue"),
                            Act::Sub(Sub::Link),
                        ));
                    }
                    if !self.session_tree_busy(s.key) {
                        if s.meta.flags.archived {
                            rows.push(Row::new("undo-2", crate::tr("Restore"), Act::Restore));
                        } else {
                            rows.push(key("archive", "Archive the thread"));
                        }
                        rows.push(Row::new(
                            "trash",
                            crate::tr("Delete the thread"),
                            Act::Delete,
                        ));
                    }
                }
            }
        }
        rows.push(key("go_to_file", "Go to file"));
        rows.push(key("search_words", "Search project contents"));
        let any_folders_writable = self
            .machines
            .iter()
            .any(|m| !self.setting_locked_on(m.host, &["folders"]));
        if any_folders_writable {
            rows.push(Row::new(
                "folder-plus",
                crate::tr("New project"),
                Act::Sub(Sub::Make),
            ));
            rows.push(Row::new(
                "folder",
                crate::tr("Add project"),
                Act::Sub(Sub::Add),
            ));
        }
        if !self.setting_locked_on(crate::hub::Host::HERE, &["look"]) {
            rows.push(Row::new(
                "sun",
                crate::tr("Change appearance"),
                Act::Sub(Sub::Look),
            ));
        }
        rows.push(key("next_area", "Focus next area"));
        rows.push(key("settings", "Open settings"));
        rows.push(Row::new(
            "copy",
            crate::tr("Copy version"),
            Act::CopyVersion,
        ));
        if let Some(project) = self.chosen_project().or_else(|| {
            self.projects()
                .into_iter()
                .find(|p| !self.is_read_only_host(p.host) && !self.prefs(p).archived)
        }) {
            let name = self.project_name(&project);
            let new = self.found_in(&project, crate::store::Found::New).len();
            rows.push(
                Row::new(
                    "download",
                    crate::tr("Bring in threads…"),
                    Act::BringIn(project),
                )
                .sub(if new > 0 {
                    crate::tr_with(
                        "%{name} · %{n} new from a terminal",
                        &[("name", &name), ("n", &new)],
                    )
                    .to_string()
                } else {
                    name
                }),
            );
        }
        if let Some(project) = self.chosen_project() {
            let pinned = self.prefs(&project).pinned;
            let name = self.project_name(&project);
            if !self.setting_locked_on(project.host, &["prefs"]) {
                rows.push(
                    Row::new(
                        "pin",
                        crate::tr(if pinned {
                            "Unpin project"
                        } else {
                            "Pin project"
                        }),
                        Act::PinProject(project.clone()),
                    )
                    .sub(name.clone()),
                );
            }
            rows.push(
                Row::new(
                    "settings",
                    crate::tr("Project settings"),
                    Act::ProjectSettings(project),
                )
                .sub(name),
            );
        }
        // u0's own, which t3code has no row for.
        let listed = [
            "palette",
            "minimize",
            "quit",
            "new_session",
            "new_scratch",
            "find",
            "copy_pr",
            "pin",
            "settle",
            "archive",
            "go_to_file",
            "search_words",
            "next_area",
            "settings",
        ];
        let remote = s.is_some_and(|s| s.host != crate::hub::Host::HERE);
        let look_locked = self.setting_locked_on(crate::hub::Host::HERE, &["look"]);
        let sb_locked = self.setting_locked_on(crate::hub::Host::HERE, &["sidebar_hidden"]);
        let view_locked = self.setting_locked_on(crate::hub::Host::HERE, &["view"]);
        let scale_locked = self.setting_locked_on(crate::hub::Host::HERE, &["scale"]);
        let can_snap = self.has_writable_composer();
        for (name, does, _) in crate::keys::ACTIONS {
            if listed.contains(&name) || (s.is_none() && needs_session(name)) {
                continue;
            }
            if remote && name == "open_folder" {
                continue;
            }
            if (look_locked && name == "light_or_dark")
                || (sb_locked && name == "toggle_sidebar")
                || (view_locked && name == "transcript_view")
                || (scale_locked && matches!(name, "zoom_in" | "zoom_out" | "actual_size"))
                || (!can_snap
                    && matches!(
                        name,
                        "snapshot_window" | "model" | "mode" | "effort" | "dictate"
                    ))
            {
                continue;
            }
            if s_ro
                && matches!(
                    name,
                    "new_here"
                        | "drawer"
                        | "model"
                        | "mode"
                        | "effort"
                        | "stop"
                        | "clear_terminal"
                        | "next_terminal"
                        | "previous_terminal"
                        | "dictate"
                )
            {
                continue;
            }
            rows.push(key(name, does));
        }
        rows
    }

    /// A session as the palette lists it: its project, branch, agent, status
    /// and age inline under its title (`Palette` board).
    fn found_row(&self, s: &crate::session::Session, now: SystemTime) -> Row {
        let mut under = vec![self.project_on(&super::Place::project_of(s))];
        under.extend(s.branch.clone());
        under.push(self.name_of(&s.meta.agent));
        if let Some(st) = lists::status(s) {
            under.push(crate::tr(st.word()).to_string());
        } else {
            under.push(said_ago(lists::used(s), now));
        }
        if let Some(pr) = &s.git.pr {
            under.push(format!("PR #{}", pr.number));
        }
        let end = (self.current == Some(s.key))
            .then(|| (crate::tr("Current thread").to_string(), theme::faint()));
        Row {
            lead: Lead::Thread(crate::sidebar::list::Glyph::of(s), s.key),
            sub: Some(under.join(" · ")),
            end,
            session: Some(s.key),
            ..Row::new("", s.meta.title.clone(), Act::Go(s.key))
        }
    }

    /// Git status label for a file path in the active session's changes.
    fn file_git_status(&self, path: &str) -> Option<(String, gpui::Hsla)> {
        let diff = self
            .session()
            .and_then(|s| s.total())
            .and_then(|files| files.iter().find(|f| f.path == path))?;
        let (word, role) = if diff.patch.contains("--- /dev/null") {
            ("new", ColorRole::SupportSuccess)
        } else if diff.patch.contains("+++ /dev/null") {
            ("deleted", ColorRole::TextError)
        } else {
            ("modified", ColorRole::TextSecondary)
        };
        Some((crate::tr(word).to_string(), color(role)))
    }

    /// The palette's groups for what is typed, each a heading and its
    /// rows, in order.
    fn palette_groups(&self, cx: &gpui::App) -> Vec<(String, Vec<Row>)> {
        let typed = self.palette.input.read(cx).value().trim().to_owned();
        let now = SystemTime::now();
        match self.palette.through {
            Through::Files => {
                let folder = self.palette_folder();
                let files = folder.as_ref().and_then(|f| self.files.get(f));
                let (query_raw, line_suffix) = split_file_query(&typed);
                let query = query_raw.trim_start_matches('@').trim_start_matches("./");
                let rows = crate::repo::paths(files.into_iter().flatten(), query)
                    .into_iter()
                    .take(FILES)
                    .map(|(f, _at)| {
                        let (_dir_part, file) = f.rsplit_once('/').unwrap_or(("", f.as_str()));
                        let target = match line_suffix {
                            Some(suffix) => format!("{f}:{suffix}"),
                            None => f.clone(),
                        };
                        Row {
                            file_path: Some(f.clone()),
                            end: self.file_git_status(f),
                            ..Row::new("file", file, Act::File(target))
                        }
                    })
                    .collect();
                let heading = if folder.is_some() {
                    String::new()
                } else {
                    crate::tr("Files").to_string()
                };
                return vec![(heading, rows)];
            }
            Through::Words => {
                let rows = self
                    .palette
                    .grep
                    .iter()
                    .map(|(at, text)| {
                        Row::new("file", at.clone(), Act::File(at.clone())).sub(text.trim())
                    })
                    .collect();
                return vec![(crate::tr("Found").to_string(), rows)];
            }
            Through::Everything => {}
        }
        if let Some(&(sub, _)) = self.palette.pages.last()
            && let Some(groups) = self.page_groups(sub, &typed)
        {
            return groups;
        }
        let sessions = self.sessions.all.iter().filter(|s| {
            s.parent.is_none()
                && s.beside.is_none()
                && !s.is_draft()
                && self.listed_now(s)
                && !self.deleting(s.key)
        });
        // Only commands, after ">".
        let (only_commands, typed) = match typed.strip_prefix('>') {
            Some(rest) => (true, rest.trim().to_owned()),
            None => (false, typed),
        };
        if typed.is_empty() {
            let mut groups = Vec::new();
            if !only_commands && let Some(this_thread) = self.this_thread_group(cx) {
                groups.push(this_thread);
            }
            if !only_commands {
                let mut recent: Vec<&crate::session::Session> =
                    sessions.filter(|s| Some(s.key) != self.current).collect();
                recent.sort_by_key(|s| std::cmp::Reverse(lists::used(s)));
                let rows: Vec<Row> = recent
                    .into_iter()
                    .take(RECENT)
                    .map(|s| self.found_row(s, now))
                    .collect();
                if !rows.is_empty() {
                    groups.push((crate::tr("Threads").to_string(), rows));
                }
            }
            groups.push((crate::tr("Commands").to_string(), self.actions(cx)));
            return groups;
        }
        let query = rank::Query::new(&typed);
        let mut groups: Vec<(&str, Vec<Row>)> = vec![("Commands", self.actions(cx))];
        if !only_commands {
            let mut suggested: Vec<Row> = self
                .projects()
                .into_iter()
                .filter(|p| !self.is_read_only_host(p.host))
                .map(|p| {
                    let name = self.project_on(&p);
                    let title = crate::tr_with("New thread in %{name}", &[("name", &name)]);
                    Row::new("square-pen", title, Act::NewIn(p))
                })
                .collect();
            if !self.setting_locked_on(crate::hub::Host::HERE, &["look"]) {
                for (look, word) in [
                    (crate::settings::Look::System, "System"),
                    (crate::settings::Look::Light, "Light"),
                    (crate::settings::Look::Dark, "Dark"),
                ] {
                    suggested.push(Row::new(
                        "sun",
                        crate::tr_with("Change appearance: %{word}", &[("word", &crate::tr(word))]),
                        Act::Look(look),
                    ));
                }
            }
            groups.push(("Suggestions", suggested));
            groups.push((
                "Threads",
                sessions.clone().map(|s| self.found_row(s, now)).collect(),
            ));
            let projects = self
                .projects()
                .into_iter()
                .map(|p| {
                    let shown = match self.server_chip(p.host) {
                        Some(on) => format!("{} · {on}", Desk::shown(&p.folder)),
                        None => Desk::shown(&p.folder),
                    };
                    Row {
                        lead: Lead::Project(self.icon_of(&p)),
                        words: vec![p.folder.display().to_string()],
                        ..Row::new("", self.project_name(&p), Act::Open(p.clone())).sub(shown)
                    }
                })
                .collect();
            groups.push(("Projects", projects));
            let settings: Vec<Row> = crate::pages::Tab::ALL
                .map(|tab| Row {
                    words: vec!["settings".to_owned()],
                    ..Row::new(tab.icon(), tab.title(), Act::Tab(tab)).sub(crate::tr("Settings"))
                })
                .into_iter()
                .collect();
            groups.push(("Settings", settings));
            groups.extend(self.github_rows());
        }
        let ranked = rank::rank(groups, |row, typos| {
            let Some(key) = row.session else {
                let words: Vec<&str> = row.words.iter().map(String::as_str).collect();
                return rank::terms(&query, &row.title, &words, typos);
            };
            let s = self.sessions.at(key)?;
            rank::session(
                &query,
                &tagged(&s.meta.title, &s.meta.tags),
                s.git.pr.as_ref().map(|p| p.number),
                s.branch.as_deref(),
                &self.project_on(&super::Place::project_of(s)),
                lists::used(s),
                now,
                typos,
            )
        });
        let any_session = ranked.iter().any(|(g, _)| *g == "Threads");
        let strong: Vec<bool> = (ranked.iter())
            .map(|(_, rows)| (rows.iter()).any(|(_, f)| f.strong))
            .collect();
        let mut listed: Vec<u64> = Vec::new();
        let mut out: Vec<(String, Vec<Row>)> = ranked
            .into_iter()
            .map(|(group, rows)| {
                let most = match group {
                    "Threads" => SESSIONS,
                    "Suggestions" | "Pull requests" | "Issues" => SUGGESTED,
                    _ if any_session => BESIDE_SESSIONS,
                    _ => usize::MAX,
                };
                let mut rows: Vec<Row> = rows.into_iter().take(most).map(|(r, _)| r).collect();
                // The session open sinks to the foot of its group.
                rows.sort_by_key(|r| r.session.is_some() && r.session == self.current);
                listed.extend(rows.iter().filter_map(|r| r.session));
                (crate::tr(group).to_string(), rows)
            })
            .collect();
        // What was said in the threads not listed, after what was found
        // for sure.
        let said = self.said_rows(&listed, now);
        if !only_commands && !said.is_empty() {
            let at = said::place(&strong);
            out.insert(at, (crate::tr("What was said").to_string(), said));
        }
        out
    }

    /// Contextual `"This thread · <title>"` top group (`Palette` board) when a
    /// thread is open and nothing is typed yet.
    fn this_thread_group(&self, cx: &gpui::App) -> Option<(String, Vec<Row>)> {
        let s = self.session()?;
        if s.is_draft() {
            return None;
        }
        let read_only = self.is_read_only_host(s.host);
        let mut rows = Vec::new();
        if let Some((n, asked)) = s.items.iter().enumerate().rev().find_map(|(n, i)| match i {
            crate::session::Item::Asked(a) if a.chosen.is_none() => Some((n, a)),
            _ => None,
        }) {
            let row = match once_for(&asked.options, read_only) {
                Some(opt) => {
                    let title = if opt.name.eq_ignore_ascii_case("allow once") {
                        crate::tr("Allow once: the waiting command")
                    } else {
                        crate::tr_with("%{option}: the waiting command", &[("option", &opt.name)])
                    };
                    Row::new("alert", title, Act::Approve(s.key, asked.id, opt.clone()))
                }
                None => Row::new(
                    "alert",
                    crate::tr("Review the waiting command"),
                    Act::Reveal(n),
                ),
            };
            // What it asks to run, as a command reads: no Markdown's ticks.
            let asks = asked.title.replace('`', "");
            rows.push(Row {
                lead: Lead::Thread(crate::sidebar::list::Glyph::NeedsYou, s.key),
                ..row.sub(asks)
            });
        }
        let review_files = crate::aside::diff::files_of(s, &crate::git::Scope::All);
        if let Some(files) = review_files.filter(|f| !f.is_empty()) {
            let added: usize = files.iter().map(|f| f.added).sum();
            let gone: usize = files.iter().map(|f| f.gone).sum();
            let stat = if files.len() == 1 {
                crate::tr_with(
                    "1 uncommitted file, +%{added} −%{gone}",
                    &[("added", &added), ("gone", &gone)],
                )
            } else {
                crate::tr_with(
                    "%{n} uncommitted files, +%{added} −%{gone}",
                    &[("n", &files.len()), ("added", &added), ("gone", &gone)],
                )
            };
            rows.push(Row {
                keys: crate::keys::keys_of(cx, "review"),
                ..Row::new("code", crate::tr("Review changes"), Act::Key("review")).sub(stat)
            });
        }
        let shut = self.session_shut(s);
        if !shut && !self.review.comments.is_empty() {
            let n = self.review.comments.len();
            let agent = self.name_of(&s.meta.agent);
            let locs = self
                .review
                .comments
                .iter()
                .take(2)
                .map(|(p, line, _)| {
                    format!(
                        "{}:{line}",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let label = if n == 1 {
                crate::tr_with("Send 1 pending comment to %{name}", &[("name", &agent)])
            } else {
                crate::tr_with(
                    "Send %{n} pending comments to %{name}",
                    &[("n", &n), ("name", &agent)],
                )
            };
            rows.push(Row::new("chat", label, Act::SendComments).sub(locs));
        }
        if !shut && let Some(files) = s.repo_total().filter(|f| !f.is_empty()) {
            let commit_label = if files.len() == 1 {
                crate::tr("Commit 1 file…")
            } else {
                crate::tr_with("Commit %{n} files…", &[("n", &files.len())])
            };
            let mut row = Row::new("commit", commit_label, Act::Commit);
            if let Some(branch) = &s.branch {
                row = row.sub(branch.clone());
            }
            rows.push(row);
        }
        (!rows.is_empty()).then(|| {
            (
                crate::tr_with("This thread · %{title}", &[("title", &s.shown_title())])
                    .to_string(),
                rows,
            )
        })
    }

    /// The open pull requests and issues of the project on screen, to
    /// begin a session from.
    fn github_rows(&self) -> Vec<(&'static str, Vec<Row>)> {
        let Some(repo) = self
            .session()
            .filter(|s| !self.is_read_only_host(s.host))
            .map(|s| {
                self.session_forge_place(s)
                    .unwrap_or_else(|| super::Place::project_of(s))
            })
        else {
            return Vec::new();
        };
        let of = |map: &HashMap<super::Place, Vec<(u64, String)>>| {
            map.get(&repo).cloned().unwrap_or_default()
        };
        let prs = of(&self.prs)
            .into_iter()
            .map(|(n, title)| {
                Row::new(
                    "branch",
                    format!("#{n} {title}"),
                    Act::FromPr(repo.clone(), n, title),
                )
                .sub(crate::tr("A thread on its branch"))
            })
            .collect();
        let issues = of(&self.issues)
            .into_iter()
            .map(|(n, title)| {
                Row::new(
                    "alert",
                    format!("#{n} {title}"),
                    Act::FromIssue(repo.clone(), n, title),
                )
                .sub(crate::tr("A thread about it"))
            })
            .collect();
        vec![("Pull requests", prs), ("Issues", issues)]
    }

    /// Do the selected row by flat index across `palette_groups`.
    pub(super) fn run_flat(
        &mut self,
        flat: usize,
        beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self
            .palette_groups(cx)
            .into_iter()
            .flat_map(|(_, rows)| rows)
            .nth(flat)
        else {
            return;
        };
        if beside {
            match row.act {
                Act::Go(key) => {
                    self.close_palette(window, cx);
                    self.open_beside(key, window, cx);
                    return;
                }
                Act::File(name) => {
                    self.close_palette(window, cx);
                    self.open_file(&name, window, cx);
                    return;
                }
                _ => {}
            }
        }
        self.run_parsed_row(row, window, cx);
    }

    fn run_parsed_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        // What leaves the palette open: a page, what is typed, a clone
        // going on.
        match &row.act {
            Act::Sub(sub) => return self.palette_page(*sub, window, cx),
            Act::On(host) => {
                self.palette.on = *host;
                if self.palette.pages.last().is_some_and(|p| p.0 == Sub::Clone) {
                    self.ask_repos(*host);
                }
                return cx.notify();
            }

            Act::ChooseParent => return Self::choose_parent(window, cx),
            Act::Clone(url) => return self.start_clone(self.palette.on, url, cx),
            Act::CancelClone => return self.cancel_clone(cx),
            _ => {}
        }
        self.close_palette(window, cx);
        match row.act {
            Act::Sub(_) | Act::On(_) | Act::ChooseParent | Act::Clone(_) | Act::CancelClone => {}
            Act::Adopt(folder) => self.add_and_begin(&folder, window, cx),
            Act::Choose => Self::add_project(window, cx),
            Act::Make(name, publish) => self.create_project(self.palette.on, &name, publish, cx),

            Act::Key("dictate") => {
                if self.current_dictation().is_some() {
                    self.finish_dictation(cx);
                } else {
                    self.start_composer_dictation(false, window, cx);
                }
            }
            Act::Key(name) => {
                if let Some(action) = crate::keys::action(name) {
                    window.dispatch_action(action, cx);
                }
            }
            Act::CopyThread => {
                if let Some(key) = self.current {
                    self.copy_thread(key, cx);
                }
            }
            Act::CopyPromptLink => self.copy_prompt_link(cx),
            Act::CopyVersion => Self::copy_version(cx),
            Act::Restart => self.restart(window, cx),
            Act::Retitle => {
                if let Some(key) = self.current {
                    self.retitle(key, cx);
                }
            }
            Act::NewInWorktree => {
                if let Some(key) = self.current {
                    self.new_in_worktree(key, window, cx);
                }
            }
            Act::Beside => {
                if let Some(key) = self.current {
                    self.ask_beside(key, cx);
                }
            }
            Act::Unread | Act::Restore | Act::Delete => {
                if let Some(key) = self.current {
                    match row.act {
                        Act::Unread => self.mark_unread(key, cx),
                        Act::Restore => self.restore(key, cx),
                        _ => self.ask_delete(vec![key], window, cx),
                    }
                }
            }
            Act::PinProject(folder) => self.toggle_project_pin(&folder, cx),
            Act::ProjectSettings(folder) => self.project_settings(&folder, window, cx),
            Act::BringIn(folder) => self.bring_threads(&folder, window, cx),
            Act::Look(look) => {
                if !self.setting_locked_on(crate::hub::Host::HERE, &["look"]) {
                    self.settings.look = look;
                    self.sync_appearance(window, cx);
                    self.save_settings();
                }
            }
            Act::Tab(tab) => self.open_settings_tab(tab, window, cx),
            Act::File(name) => self.open_file(&name, window, cx),
            Act::Go(key) => self.show(key, window, cx),
            Act::Open(folder) => self.open_project(&folder, window, cx),
            Act::NewIn(folder) => self.new_in(folder, window, cx),
            Act::FromPr(folder, n, title) => {
                self.start_from_pr(folder, n, title, false, window, cx);
            }
            Act::FromIssue(folder, n, title) => {
                self.start_from_issue(folder, n, &title, false, None, window, cx);
            }
            Act::Link(link) => {
                if let Some(key) = self.current
                    && self
                        .sessions
                        .at(key)
                        .is_some_and(|s| self.can_organize_session(s))
                {
                    self.link(key, link);
                }
            }
            Act::Tag(key, tag) => {
                let can_tag = self
                    .sessions
                    .at(key)
                    .is_some_and(|s| self.can_organize_session(s));
                if can_tag && let Some(s) = self.sessions.at_mut(key) {
                    if let Some(at) = s.meta.tags.iter().position(|t| *t == tag) {
                        s.meta.tags.remove(at);
                    } else {
                        s.meta.tags.push(tag);
                    }
                    self.save_index();
                }
            }
            Act::SwitchAgent(agent) => {
                if let Some(s) = self.session().filter(|s| !self.is_read_only_host(s.host)) {
                    let (host, key, draft, same) =
                        (s.host, s.key, s.is_draft(), s.meta.agent == agent);
                    if same
                        || !self
                            .slot(host, &agent)
                            .is_some_and(crate::hub::Slot::usable)
                    {
                        return;
                    }
                    if draft {
                        self.switch_agent(&agent, cx);
                    } else {
                        self.hand_off(key, &agent, window, cx);
                    }
                }
            }
            Act::Reveal(n) => self.reveal_item(n, cx),
            Act::Said(key, at) => self.show_at(key, at, window, cx),
            Act::Approve(key, req_id, option) => {
                self.choose(key, req_id, &option, cx);
            }
            Act::SendComments => {
                self.send_comments(window, cx);
            }
            Act::Commit => self.commit_all(window, cx),
        }
        cx.notify();
    }

    pub(super) fn sync_palette_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ph = self.palette_placeholder_and_empty().0;
        self.palette
            .input
            .update(cx, |i, cx| i.set_placeholder(ph, window, cx));
    }

    fn palette_placeholder_and_empty(&self) -> (SharedString, SharedString) {
        let page = self.palette.pages.last().map(|p| p.0);
        match self.palette.through {
            Through::Everything if let Some(sub) = page => {
                (crate::tr(sub.placeholder()), crate::tr("Nothing here."))
            }
            Through::Everything => (
                crate::tr(SEARCHES),
                crate::tr("No matching commands, projects, or threads."),
            ),
            Through::Files => {
                let ph = match self.palette_folder() {
                    Some(p) => {
                        crate::tr_with("Go to file in %{name}…", &[("name", &self.project_on(&p))])
                    }
                    None => crate::tr("Search files…"),
                };
                (ph, crate::tr("No matching files."))
            }
            Through::Words => (
                crate::tr("Search the project's files…"),
                crate::tr("No matching words."),
            ),
        }
    }

    /// Render the Carbon `CommandPalette` overlay below the top bar (`y = 38`),
    /// horizontally aligned under `CommandBox` so traffic lights and `CommandBox`
    /// stay unobstructed above the scrim (`Palette` board).
    pub(crate) fn palette_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.palette.open {
            return None;
        }
        let faces = crate::fonts::faces(cx).clone();
        let page = self.palette.pages.last().map(|p| p.0);
        let (_, empty) = self.palette_placeholder_and_empty();

        let groups = self.palette_groups(cx);
        let total: usize = groups.iter().map(|(_, rows)| rows.len()).sum();
        let selected = self.palette.selected.min(total.saturating_sub(1));
        let desk = cx.entity();

        let focused = self.palette.input.focus_handle(cx).is_focused(window);
        let mut bar = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(44.))
            .px(px(16.))
            .border_b_1()
            .border_color(color(ColorRole::BorderSubtle01))
            .when(focused, |b| {
                b.shadow(vec![BoxShadow {
                    color: color(ColorRole::Focus),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                    inset: true,
                }])
            });
        if let Some(sub) = page {
            let desk_back = desk.clone();
            bar = bar
                .child(
                    div()
                        .id("palette-back")
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(24.))
                        .cursor_pointer()
                        .hover(|s| s.bg(color(ColorRole::LayerHover01)))
                        .on_click(move |_, window, cx| {
                            desk_back.update(cx, |d, cx| d.palette_pop(window, cx));
                        })
                        .child(
                            CarbonUiIcon::carbon(CarbonIcon::ArrowLeft)
                                .size(IconSize::S16)
                                .color(color(ColorRole::IconSecondary)),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .h(px(20.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .bg(color(ColorRole::LayerAccent01))
                        .type_style(TypeStyle::Label01)
                        .text_color(color(ColorRole::TextSecondary))
                        .child(crate::tr(sub.title())),
                );
        } else {
            bar = bar.child(
                CarbonUiIcon::carbon(CarbonIcon::Search)
                    .size(IconSize::S16)
                    .color(color(ColorRole::IconSecondary)),
            );
        }
        bar = bar
            .child(
                div().flex_1().min_w(px(0.)).child(
                    Input::new(&self.palette.input)
                        .appearance(false)
                        .p_0()
                        .text_size(px(16.))
                        .line_height(px(24.)),
                ),
            )
            .child(CarbonKbd::new("Esc"));

        let file_query = if self.palette.through == Through::Files {
            let typed = self.palette.input.read(cx).value();
            let (q, _) = split_file_query(typed.trim());
            q.trim_start_matches('@')
                .trim_start_matches("./")
                .to_owned()
        } else {
            String::new()
        };
        let mut list_children: Vec<AnyElement> = Vec::new();
        let mut flat = 0usize;
        for (heading, rows) in groups {
            if !heading.is_empty() {
                list_children.push(
                    div()
                        .w_full()
                        .h(px(24.))
                        .px(u0ui::tokens::SPACING_04)
                        .flex()
                        .items_center()
                        .type_style(TypeStyle::Label01)
                        .text_color(color(ColorRole::TextSecondary))
                        .child(heading)
                        .into_any_element(),
                );
            }
            for row in rows {
                let ix = flat;
                flat += 1;
                let is_sel = ix == selected;
                let desk_click = desk.clone();
                if let Some(path) = row.file_path {
                    let mut item = FileResultRow::new(("pal-row", ix), path, file_query.clone())
                        .active(is_sel)
                        .bar_width(3.)
                        .on_select(move |window, cx| {
                            desk_click.update(cx, |d, cx| d.run_flat(ix, false, window, cx));
                        });
                    if let Some((kind, _)) = row.end {
                        item = item.kind(kind);
                    }
                    list_children.push(item.into_any_element());
                } else if row.sub.is_none()
                    && row.bold.is_empty()
                    && !row.dim
                    && let Lead::Icon(icon_name) = row.lead
                    && let Some(carbon) = carbon_icon(icon_name)
                {
                    let mut item = PaletteItem::new(("pal-row", ix), row.title)
                        .icon(carbon)
                        .active(is_sel)
                        .bar_width(3.)
                        .chevron(matches!(row.act, Act::Sub(_)) || row.active)
                        .on_select(move |window, cx| {
                            desk_click.update(cx, |d, cx| d.run_flat(ix, false, window, cx));
                        });
                    if let Some((detail, _)) = row.end {
                        item = item.detail(detail);
                    }
                    if !row.keys.is_empty() {
                        item = item.shortcut(crate::keys::written(&row.keys));
                    }
                    list_children.push(item.into_any_element());
                } else {
                    let rendered = row_view(&faces, &row, is_sel);
                    list_children.push(
                        div()
                            .id(("pal-row", ix))
                            .relative()
                            .w_full()
                            .cursor_pointer()
                            .when(is_sel, |d| {
                                d.bg(color(ColorRole::LayerSelected01)).child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left_0()
                                        .w(px(3.))
                                        .bg(color(ColorRole::BorderInteractive)),
                                )
                            })
                            .when(!is_sel, |d| {
                                d.hover(|s| s.bg(color(ColorRole::LayerHover01)))
                            })
                            .on_click(move |_, window, cx| {
                                desk_click.update(cx, |d, cx| d.run_flat(ix, false, window, cx));
                            })
                            .child(rendered)
                            .into_any_element(),
                    );
                }
            }
        }

        let body = if list_children.is_empty() {
            div()
                .py(px(40.))
                .w_full()
                .text_center()
                .type_style(TypeStyle::BodyCompact01)
                .text_color(color(ColorRole::TextSecondary))
                .child(empty)
                .into_any_element()
        } else {
            div()
                .id("palette-list")
                .flex()
                .flex_col()
                .w_full()
                .max_h(px(LIST))
                .py(px(4.))
                .overflow_y_scroll()
                .track_scroll(&self.palette.scroll)
                .children(list_children)
                .into_any_element()
        };

        let mut panel = div()
            .flex()
            .flex_col()
            .w_full()
            .bg(color(ColorRole::Layer01))
            .border_1()
            .border_color(color(ColorRole::BorderSubtle01))
            .shadow(vec![BoxShadow {
                color: color(ColorRole::Shadow),
                offset: point(px(0.), px(2.)),
                blur_radius: px(6.),
                spread_radius: px(0.),
                inset: false,
            }])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(bar);
        if self.palette.through == Through::Words && page.is_none() {
            panel = panel.child(match_toggles(&desk, self.palette.how));
        }
        panel = panel
            .child(body)
            .child(foot(self.palette.through == Through::Files, page.is_some()));

        let win_w = f32::from(window.viewport_size().width);
        let w = WIDTH_PX.min((win_w - 32.).max(320.));
        let x = self
            .palette
            .box_center
            .get()
            .map_or((win_w - w) * 0.5, |cx_box| {
                (cx_box - w * 0.5).clamp(16., (win_w - w - 16.).max(16.))
            });

        Some(
            div()
                .id("palette-scrim")
                .absolute()
                .top(px(super::TOPBAR))
                .left_0()
                .right_0()
                .bottom_0()
                .occlude()
                .bg(gpui::rgba(0x1616_1640))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_palette(window, cx)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .left(px(x))
                        .w(px(w))
                        .child(panel),
                )
                .into_any_element(),
        )
    }
}

/// The palette's width in logical pixels.
const WIDTH_PX: f32 = 640.;

/// How words are looked for (⇧⌘F): in their case, whole, as a pattern;
/// each a toggle that looks again.
fn match_toggles(desk: &Entity<Desk>, how: crate::git::Match) -> gpui::Div {
    let toggle = |id: &'static str,
                  label: &'static str,
                  tip: &'static str,
                  on: bool,
                  flip: fn(&mut crate::git::Match)| {
        let desk = desk.clone();
        div()
            .id((id, 0usize))
            .tooltip(ui::tip(crate::tr(tip)))
            .child(
                CarbonButton::new(id, label)
                    .variant(if on {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .size(ButtonSize::Sm)
                    .on_click(move |_, _, cx| {
                        desk.update(cx, |d, cx| {
                            flip(&mut d.palette.how);
                            let words = d.palette.input.read(cx).value().to_string();
                            d.search_words(&words);
                            cx.notify();
                        });
                    }),
            )
    };
    div()
        .flex()
        .justify_end()
        .gap(px(2.))
        .px(px(12.))
        .pt(px(8.))
        .child(toggle("match-case", "Aa", "Match case", how.case, |h| {
            h.case = !h.case;
        }))
        .child(toggle("match-word", "ab", "Whole words", how.word, |h| {
            h.word = !h.word;
        }))
        .child(toggle(
            "match-regex",
            ".*",
            "A regular expression",
            how.regex,
            |h| h.regex = !h.regex,
        ))
}

/// Whether the action named `name` needs a session on screen to do
/// anything.
fn needs_session(name: &str) -> bool {
    matches!(
        name,
        "model" | "mode" | "effort" | "stop" | "review" | "copy_id" | "open_folder"
    )
}

/// A thread's title with its tags, `#` before each, for it to be found by
/// either.
fn tagged(title: &str, tags: &[String]) -> String {
    tags.iter()
        .fold(title.to_owned(), |t, tag| format!("{t} #{tag}"))
}

/// "just now", "5m ago", "3h ago", as t3code dates a row.
fn said_ago(t: SystemTime, now: SystemTime) -> String {
    match when::ago(t, now).as_str() {
        "now" => crate::tr("just now").to_string(),
        ago if ago.ends_with(['m', 'h']) => {
            crate::tr_with("%{ago} ago", &[("ago", &ago)]).to_string()
        }
        ago => ago.to_owned(),
    }
}

/// Parse a validated `split_file_query` suffix (`"42"`, `"42-60"`, `"12:5"`)
/// into a 0-based LSP [`Position`].
fn parse_jump_position(suffix: &str) -> Option<Position> {
    let first = suffix.split('-').next().unwrap_or(suffix);
    let mut parts = first.split(':');
    let line = parts.next()?.parse::<u32>().ok()?.saturating_sub(1);
    let col = parts
        .next()
        .and_then(|c| c.parse::<u32>().ok())
        .map_or(0, |c| c.saturating_sub(1));
    Some(Position::new(line, col))
}

/// Split an optional `:line[-end]` / `:line:col` suffix off a quick-open query.
fn split_file_query(typed: &str) -> (&str, Option<&str>) {
    let Some((path, at)) = typed.split_once(':') else {
        return (typed, None);
    };
    let clean = at.trim_end_matches(':');
    let valid = if let Some((start, end)) = clean.split_once('-') {
        start.parse::<u32>().is_ok() && (end.is_empty() || end.parse::<u32>().is_ok())
    } else {
        !clean.is_empty() && clean.split(':').all(|n| n.parse::<u32>().is_ok())
    };
    if valid {
        (path, Some(clean))
    } else {
        (typed, None)
    }
}

/// Map a desk icon name to a `u0ui` [`CarbonIcon`] when one matches directly
/// so single-line command rows reuse [`PaletteItem`].
fn carbon_icon(name: &str) -> Option<CarbonIcon> {
    Some(match name {
        "dots" => CarbonIcon::OverflowMenuHorizontal,
        "pin" => CarbonIcon::Pin,
        "archive" => CarbonIcon::Archive,
        "clock" => CarbonIcon::Time,
        "branch" => CarbonIcon::Branch,
        "mic" => CarbonIcon::Microphone,
        "reply" => CarbonIcon::Reply,
        "arrow-down" => CarbonIcon::ArrowDown,
        "expand" => CarbonIcon::Maximize,
        "camera" => CarbonIcon::Camera,
        "sidebar" => CarbonIcon::SidePanelOpen,
        "chevron-left" => CarbonIcon::ChevronLeft,
        "chevron-right" => CarbonIcon::ChevronRight,
        "chevron-down" => CarbonIcon::ChevronDown,
        "chevron-up" => CarbonIcon::ChevronUp,
        "plus" => CarbonIcon::Add,
        "search" => CarbonIcon::Search,
        "laptop" => CarbonIcon::Laptop,
        "plug" => CarbonIcon::Plug,
        "file" => CarbonIcon::Document,
        "folder" => CarbonIcon::Folder,
        "alert" => CarbonIcon::Warning,
        "minus" => CarbonIcon::Subtract,
        "check" => CarbonIcon::Checkmark,
        "pencil" => CarbonIcon::Edit,
        "x" => CarbonIcon::Close,
        "retry" => CarbonIcon::Renew,
        "bell" => CarbonIcon::Notification,
        "terminal" => CarbonIcon::Terminal,
        "book" => CarbonIcon::Book,
        "user" => CarbonIcon::User,
        "panel-right" => CarbonIcon::RightPanelOpen,
        "copy" => CarbonIcon::Copy,
        "arrow-right" => CarbonIcon::ArrowRight,
        "settings" => CarbonIcon::Settings,
        "list" => CarbonIcon::List,
        "file-plus" => CarbonIcon::DocumentAdd,
        "trash" => CarbonIcon::TrashCan,
        "globe" => CarbonIcon::Globe,
        "bulb" => CarbonIcon::Idea,
        "square" => CarbonIcon::StopFilled,
        "arrow-up" => CarbonIcon::ArrowUp,
        "keyboard" => CarbonIcon::Keyboard,
        "sun" => CarbonIcon::Sun,
        "square-dashed" => CarbonIcon::CircleDash,
        "folder-plus" => CarbonIcon::FolderAdd,
        "undo-2" => CarbonIcon::Undo,
        "arrow-left" => CarbonIcon::ArrowLeft,
        "pull-request" => CarbonIcon::PullRequest,
        "corner-up-right" => CarbonIcon::Redo,
        "circle-dot" => CarbonIcon::RadioButtonChecked,
        "gauge" => CarbonIcon::Analytics,
        "play" => CarbonIcon::Play,
        "code" => CarbonIcon::Code,
        "chat" => CarbonIcon::Chat,
        "commit" => CarbonIcon::Commit,
        _ => return None,
    })
}

/// Custom palette row layout for multi-line subtitles, match highlights,
/// thread glyphs, agent brand marks, and project icons.
fn row_view(faces: &Faces, row: &Row, _selected: bool) -> gpui::Div {
    let lead = match &row.lead {
        Lead::Icon(icon) => carbon_icon(icon).map_or_else(
            || {
                ui::icon(icon, 14.)
                    .text_color(color(ColorRole::IconSecondary))
                    .into_any_element()
            },
            |c| {
                CarbonUiIcon::carbon(c)
                    .size_length(gpui::rems(1.))
                    .color(color(ColorRole::IconSecondary))
                    .into_any_element()
            },
        ),
        Lead::Thread(g, key) => crate::sidebar::list::glyph(*g, *key),
        Lead::Mark(mark) => ui::mark(faces, mark, 14.),
        Lead::Project(icon) => super::projects::project_icon(icon.clone(), 14.),
    };
    let title = row.title.clone();
    let title_color = if row.dim {
        color(ColorRole::TextSecondary)
    } else {
        color(ColorRole::TextPrimary)
    };
    let bold: Vec<(Range<usize>, HighlightStyle)> = row
        .bold
        .iter()
        .map(|r| {
            let byte = |c: usize| title.char_indices().nth(c).map_or(title.len(), |(b, _)| b);
            (
                byte(r.start)..byte(r.end),
                HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    color: Some(color(ColorRole::TextPrimary)),
                    ..HighlightStyle::default()
                },
            )
        })
        .collect();
    let single_line = row.sub.is_none();
    let row_h = u0ui::density::current().row();
    div()
        .flex()
        .items_center()
        .gap(u0ui::tokens::SPACING_03)
        .w_full()
        .min_w(px(0.))
        .px(u0ui::tokens::SPACING_04)
        .when(single_line, |d| d.h(row_h))
        .when(!single_line, |d| {
            d.min_h(row_h).py(u0ui::tokens::SPACING_02)
        })
        .font_family(faces.ui.clone())
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(gpui::rems(1.))
                .h(gpui::rems(1.))
                .child(lead),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .type_style(TypeStyle::BodyCompact01)
                        .text_color(title_color)
                        .truncate()
                        .child(StyledText::new(title).with_highlights(bold)),
                )
                .children(row.sub.clone().map(|sub| {
                    div()
                        .type_style(if matches!(row.act, Act::Approve(..) | Act::Reveal(_)) {
                            TypeStyle::Code01
                        } else {
                            TypeStyle::Label01
                        })
                        .text_color(color(ColorRole::TextSecondary))
                        .truncate()
                        .child(sub)
                })),
        )
        .children(row.end.clone().map(|(end, c)| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_end()
                .type_style(TypeStyle::Label01)
                .text_color(c)
                .child(end)
        }))
        .when(!row.keys.is_empty(), |d| {
            let mut group = KbdGroup::new();
            for chord in crate::keys::written(&row.keys).split_whitespace() {
                group = group.child(CarbonKbd::new(chord.to_owned()));
            }
            d.child(group)
        })
        .when(matches!(row.act, Act::Sub(_)) || row.active, |d| {
            d.child(
                CarbonUiIcon::carbon(CarbonIcon::ChevronRight)
                    .size_length(gpui::rems(1.))
                    .color(color(ColorRole::IconSecondary))
                    .flex_none(),
            )
        })
}

/// Where Escape takes the palette looking through `through`, turned to it
/// from `from`: back to everything when it came from there, else nowhere
/// (it closes). ⌘P opened by itself has no ⌘K to go back to.
fn back_from(through: Through, from: Option<Through>) -> Option<Through> {
    (through != Through::Everything && from == Some(Through::Everything))
        .then_some(Through::Everything)
}

/// The palette's foot: the keys that move, open, go back, and close (`CarbonUI`).
fn foot(files: bool, page: bool) -> gpui::Div {
    let hint = |keys: &[&'static str], what: &str| {
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .children(keys.iter().map(|k| CarbonKbd::new(*k)))
            .child(div().ml(px(2.)).child(crate::tr(what)))
    };
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(16.))
        .py(px(8.))
        .border_t_1()
        .border_color(color(ColorRole::BorderSubtle01))
        .bg(color(ColorRole::Layer01))
        .type_style(TypeStyle::Label01)
        .text_color(color(ColorRole::TextSecondary))
        .child(hint(&["↑", "↓"], "Navigate"))
        .child(hint(&["↵"], "Open"))
        .when(files, |d| d.child(hint(&["⇧↵"], "Open beside")))
        .when(page, |d| d.child(hint(&["⌫"], "Back")))
        .child(hint(&["Esc"], "Close"))
}

/// What one ↵ in the palette may answer a waiting request with: the
/// agent's option to allow it once, and only that (never on a read-only
/// guest host, which reveals the card instead). Anything that stands past
/// this request is chosen on its card, with what it says.
fn once_for(
    options: &[agent_client_protocol::v1::schema::PermissionOption],
    read_only: bool,
) -> Option<&agent_client_protocol::v1::schema::PermissionOption> {
    use agent_client_protocol::v1::schema::PermissionOptionKind;
    (!read_only)
        .then(|| {
            options
                .iter()
                .find(|o| o.kind == PermissionOptionKind::AllowOnce)
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_goes_back_to_the_palette_only_when_it_was_turned_from_there() {
        // ⌘P opened by itself: closed.
        assert_eq!(back_from(Through::Files, None), None);
        // ⌘K, then files: back to ⌘K.
        assert_eq!(
            back_from(Through::Files, Some(Through::Everything)),
            Some(Through::Everything)
        );
        // ⌘K itself: closed.
        assert_eq!(back_from(Through::Everything, Some(Through::Files)), None);
    }

    #[test]
    fn the_palette_never_allows_a_request_for_good() {
        use agent_client_protocol::v1::schema::{PermissionOption, PermissionOptionKind as K};
        let opt = |id: &str, kind| PermissionOption::new(id.to_owned(), id.to_owned(), kind);
        let standing = [opt("always", K::AllowAlways), opt("no", K::RejectOnce)];
        assert!(once_for(&standing, false).is_none());
        let both = [opt("always", K::AllowAlways), opt("yes", K::AllowOnce)];
        assert_eq!(once_for(&both, false).map(|o| o.kind), Some(K::AllowOnce));
        assert!(once_for(&both, true).is_none());
    }

    #[test]
    fn a_thread_is_found_by_its_tags() {
        let now = SystemTime::now();
        let title = tagged("Fix the build", &["ci".into(), "urgent".into()]);
        assert_eq!(title, "Fix the build #ci #urgent");
        let found = |typed: &str| {
            let query = rank::Query::new(typed);
            rank::session(&query, &title, None, None, "p", now, now, false).is_some()
        };
        assert!(found("#urgent"));
        assert!(!found("#later"));
    }

    #[test]
    fn split_file_query_parses_line_and_range_suffixes() {
        assert_eq!(split_file_query("themes.ts"), ("themes.ts", None));
        assert_eq!(split_file_query("themes.ts:42"), ("themes.ts", Some("42")));
        assert_eq!(
            split_file_query("themes.ts:42-60"),
            ("themes.ts", Some("42-60"))
        );
        assert_eq!(
            split_file_query("themes.ts:12:5:"),
            ("themes.ts", Some("12:5"))
        );
        assert_eq!(split_file_query("themes.ts:abc"), ("themes.ts:abc", None));
        assert_eq!(parse_jump_position("42"), Some(Position::new(41, 0)));
        assert_eq!(parse_jump_position("42-60"), Some(Position::new(41, 0)));
        assert_eq!(parse_jump_position("12:5"), Some(Position::new(11, 4)));
    }
}
