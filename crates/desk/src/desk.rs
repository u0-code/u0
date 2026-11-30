//! The desk: the whole window, and everything it knows.
//!
//! Down the left, the projects, each with its sessions under it, then the
//! agents switched on, and the desk's settings at the foot. In the middle, the session on
//! screen: its thread, and the line you type into, with the agent's own
//! choices (its mode, its model) under your hand. Down the right, what the
//! session has come to: its plan, the files it changed, how full its
//! context is. An agent that cannot run yet shows, in the middle, what it
//! needs and the button that gets it.
//!
//! This file holds the desk's state, what you do, and how the window is
//! laid out. The agents switched on are in `desk/agents.rs`; what you say
//! in a session, and stopping it, in `desk/send.rs`. A turn's checkpoints,
//! undo, worktrees and commits are in `desk/turns.rs`; what comes back
//! from agents and from work off the window's thread in `desk/replies.rs`. The columns are drawn in
//! `sidebar.rs`, `thread.rs`, `aside.rs`, and the pages for an agent and
//! for the settings in `pages.rs`.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::component::input::{InputEvent, InputState, TextareaState};
use gpui::component::menu::{PopupMenu, PopupMenuItem};
use gpui::component::popover::Popover;
use gpui::component::{Selectable, WindowExt as _};
use gpui::{
    App, Context, DismissEvent, Entity, Focusable as _, MouseButton, PathPromptOptions,
    SharedString, Window, div, prelude::*, px,
};
use tokio::sync::mpsc;

mod agents;
pub(crate) mod banners;
pub(crate) mod bring;
pub(crate) mod dictation;
pub(crate) mod forge;
mod gitview;
mod kept;
pub(crate) mod links;
pub(crate) mod lists;
mod looks;
pub(crate) mod mention;
pub(crate) mod notices;
pub(crate) mod palette;
pub(crate) mod projects;
pub(crate) mod rank;
pub(crate) mod runs;
pub(crate) mod updates;

pub use lists::{Later, Renaming};
pub mod flows;
pub(crate) mod pr;
mod replies;
mod send;
pub mod tasks;
mod turns;
mod writing;

use crate::{
    fonts,
    hub::{self, Slot, Stage},
    proto::Call,
    registry::{self, Registry},
    session::{Session, State},
    settings::{self, Settings},
    theme,
};

/// What a thread begun about something is given once it is on screen
/// (`Desk::begin_about`): its prompt, its links.
pub(crate) type Fill = std::rc::Rc<dyn Fn(&mut Desk, &mut Window, &mut Context<Desk>)>;

/// How narrow the sidebar can be dragged, and how wide the middle stays
/// beside it (`tokens.json` `"layout"`).
const LEFT_LEAST: f32 = crate::style::SIDEBAR_MIN_WIDTH;
const MIDDLE_LEAST: f32 = crate::style::THREAD_MIN_WIDTH;
/// How narrow the session column may get, at any size or zoom: under it
/// the columns beside it stop taking room and lie over it instead, the
/// right one first.
const THREAD_LEAST: f32 = crate::style::THREAD_MIN_WIDTH;
/// How narrow the right column can be dragged.
const RIGHT_LEAST: f32 = crate::style::RIGHT_COLUMN_MIN_WIDTH;
pub const TOPBAR: f32 = crate::style::TITLEBAR_HEIGHT;
/// Room the window's lights take at the left of the top row.
const LIGHTS: f32 = crate::style::TRAFFIC_LIGHT_INSET;
/// What a menu leaves of the window's height: the title bar, and a margin.
const MENU_ROOM: f32 = TOPBAR + 16.;

/// What the middle shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    /// The session on screen, by its key; or, with none, the empty start.
    Thread,
    /// A project's pull requests, or its issues.
    Forge(crate::github::Kind),
    /// The workflows workspace view (`Workflows` board).
    Workflows,
    /// The usage workspace view (`Usage` board).
    Usage,
}

pub use crate::aside::{Column, Surface, Viewer};

/// A small menu open over the desk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Popup {
    Closed,
    /// The session's modes.
    Mode,
    /// The model picker: the agents, their models, the session's options.
    Model,
    /// The session's modes, from the model picker's foot.
    ModelMode,
    /// What can go with what you write: the composer's +.
    Add,
    /// The choices of one of the session's options, by id, beside it in
    /// the model picker.
    Option(String),
    /// What you put aside from the composer, to take back.
    Stash,
    /// What is to be said later in the session, and when to say it.
    Later,
    /// The branch the session's branch is compared with.
    Compare,
    Repository,
    /// How the sidebar sorts threads and projects.
    SidebarSort,
    /// What the right column can open as a tab.
    Surfaces,
    /// What a session's details show.
    Details,
    /// What can be done with the pull request or issue read.
    ForgeActions,
}

/// Which side columns show; whether the sidebar does is a setting
/// (`sidebar_hidden`), kept from one launch to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panes {
    /// Sidebar opened over the thread (⌘B) while the window has no room
    /// beside it (`WindowSizes`).
    pub left_over: bool,
    pub right: bool,
    /// The right column takes the thread's place too.
    pub whole: bool,
}

#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about the window, not a state among several"
)]
pub struct Desk {
    pub home: PathBuf,
    pub settings: Settings,
    /// Why the settings could not be read, while that is so: nothing is
    /// saved over them.
    pub settings_refused: Option<String>,
    /// Whether the top thread banner for unreadable `settings.json` was
    /// dismissed for this session (`settings_refused` stays active so
    /// Settings pages and write-protection remain enforced).
    pub bad_settings_dismissed: bool,
    /// Why `keybindings.json` could not be read, while that is so: u0 uses
    /// its own keys and leaves the file untouched.
    pub keys_refused: Option<String>,
    /// Your bindings in `keybindings.json`, as they last read.
    pub keys_yours: Vec<crate::keys::Binding>,
    /// What is being renamed, and the line for it.
    pub renaming: Option<lists::Renaming>,
    pub rename: Entity<InputState>,
    /// A permission card's inline reply (`(session, request, is_revise)`),
    /// and the text area typed in on that card.
    pub telling: Option<(u64, u64, bool)>,
    pub tell_input: Entity<TextareaState>,
    /// What is typed to narrow a long menu of choices (a model's).
    pub menu_search: Entity<InputState>,
    /// Moved when what the menu open lists changed while it is open (one
    /// let go from it, pull requests come): it is built again.
    pub menu_changed: u64,
    /// The session asked to stop, and when: past a while, it can be
    /// stopped by force.
    pub stopping: Option<(u64, std::time::Instant)>,
    /// Whether the window was last set blurred behind, for glass, and the
    /// title last given macOS for the Window menu (`MacChrome`).
    glassed: bool,
    window_title: String,
    /// What you dictate, while you do.
    pub dictation: Option<dictation::Dictation>,
    /// The speech recognition it goes through, as your settings say.
    pub speech: Option<dictation::Speech>,
    /// Where an update of u0's own stands.
    pub updates: updates::Updates,
    /// What sessions used, by key, as their records say: read for the
    /// usage page.
    pub used: std::collections::HashMap<u64, Vec<crate::usage::Used>>,
    /// When the projects were last fetched from their remotes.
    pub fetched: Option<std::time::Instant>,
    /// When ⌘Q was last pressed, not held.
    pub quit_asked: Option<std::time::Instant>,
    /// The programs the desk offers that are on the PATH (`hub::on_path`).
    pub on_path: Vec<&'static str>,
    /// The browsers on this Mac, as the settings dialog last opened
    /// (`macos::browsers`).
    pub browsers: Vec<crate::macos::Browser>,
    /// How many sessions need you, as the Dock last said.
    pub badge: usize,
    /// The sessions shown, to go back and ahead through as a browser
    /// does; going back or ahead is under way.
    pub trail: gpui::base::History<u64>,
    pub trailing: bool,
    /// The sessions chosen with ⌘-click in the sidebar.
    pub chosen: std::collections::BTreeSet<u64>,
    /// The sessions a Settle pressed and dragged down the sidebar has
    /// passed over, to settle as it is let go.
    pub sweep: Vec<u64>,
    /// The projects the sidebar shows; none chosen, all.
    pub filter: Vec<Place>,
    /// The `#tag`s the sidebar shows; none chosen, all.
    pub tag_filter: Vec<String>,
    /// Sessions deleted whose worktree you kept.
    pub keep_worktree: HashSet<u64>,
    /// The image looked at large: the session's key and its item.
    pub zoom: Option<(u64, usize)>,
    /// What was just done to sessions, while it can be taken back.
    pub undo: Option<lists::Undo>,
    /// What waits to be asked before it is done: the question, the
    /// action and its sessions.
    pub confirming: Option<(String, lists::Undone, Vec<u64>)>,
    /// Message waiting for Queue vs Steer choice when `ask_follow_up` is on.
    pub pending_follow_up: Option<(u64, String)>,
    /// Git push/PR action waiting for confirmation when `ask_before_push` is on.
    pub pending_push: Option<(u64, crate::repo::GitAction)>,
    /// Window metadata waiting for an in-flight snapshot capture (`include_text`).
    pub pending_snapshot_text: Option<String>,
    /// Whether the in-flight snapshot should flash the window on completion.
    pub pending_snapshot_flash: bool,
    /// Brief white flash overlay after a desktop snapshot completes.
    pub snapshot_flash: bool,
    /// The session being taken back to one of your messages: the fork
    /// made for it takes its place.
    pub rewinding: Option<u64>,
    /// The session a side question is being branched off.
    pub asking_beside: Option<u64>,
    /// The subagents' tabs over the thread you opened (true) or closed
    /// (false; hidden, still at work). One you have done neither to has a
    /// tab while it works or waits on you.
    pub tabs: HashMap<u64, bool>,
    /// What waits for an agent to start, by its server and id: a fork, a
    /// delete.
    pub waiting: Vec<(hub::Host, String, lists::Waiting)>,
    /// Each session's meta as its server keeps it, by server, agent and
    /// id: what is sent is what differs.
    pub kept: HashMap<
        (
            hub::Host,
            String,
            agent_client_protocol::v1::schema::SessionId,
        ),
        crate::store::Meta,
    >,
    /// What u0 tells you at the top right of the window, queued until drawn.
    pub notices: Vec<notices::Notice>,
    /// Active in-app Carbon toast stack (`Toast` / `ActionableToast`).
    pub toasts: notices::Toasts,
    pub pages: crate::pages::Pages,
    pub adding: projects::Adding,
    /// No window of u0's is in front.
    pub behind: bool,
    /// Sessions visible in the active foreground window on the last frame.
    pub last_visible_sessions: Vec<u64>,
    /// Whole-session forks / side chats `(origin_key, child_key)` awaiting `origin_key`'s record.
    pub pending_origin_backfill: HashSet<(u64, u64)>,
    /// What keeps the Mac awake while an agent works, when it is kept so.
    pub awake: Option<std::process::Child>,
    pub drawer: runs::Drawer,
    /// Minutes counted, for what is read every other one, or checked every
    /// five.
    pub pr_tick: u32,
    pub health_tick: u32,
    pub review: gitview::Review,
    pub sims: crate::aside::Sims,
    pub palette: palette::Palette,
    /// What `@` can name: each folder's files, each project's open pull
    /// requests, read once when first wanted.
    pub files: HashMap<Place, Vec<String>>,
    pub prs: HashMap<Place, Vec<(u64, String)>>,
    pub issues: HashMap<Place, Vec<(u64, String)>>,
    pub registry: Registry,
    /// The last registry read failed: why.
    pub registry_trouble: Option<String>,
    /// The agents switched on, in the order listed.
    pub slots: Vec<Slot>,
    pub sessions: crate::sessions::Sessions,
    /// The session on screen, by key.
    pub current: Option<u64>,
    /// A second thread open beside `current` (`SplitSideChat`).
    pub split: Option<crate::thread::Split>,
    /// Modal dialog state for thread actions (`Dialogs`).
    pub dialogs: crate::thread::ThreadDialogs,
    /// Threads offered to be brought in, as a project is added and later.
    pub bringing: bring::Bringing,
    /// First-run setup and empty-projects state (`Welcome`, `NoProjects`).
    pub onboarding: crate::thread::Onboarding,
    pub page: Page,
    pub popup: Popup,
    /// The scheduled tasks, and the one being written.
    pub tasks: tasks::Tasks,
    /// The workflows and their runs.
    pub flows: flows::Flows,
    pub picker: crate::thread::Picker,
    pub panes: Panes,
    pub composer: mention::Composer,
    /// Cards and lines opened in the thread, by key.
    pub expanded: HashSet<String>,
    /// Projects folded shut down the left, and servers.
    pub closed: HashSet<Place>,
    /// The sidebar's list: its tree, the shape it was last given, the
    /// session open in it then, the sessions in the order it lists them,
    /// and how many settled sessions it shows.
    pub side: Entity<gpui::component::tree::TreeState>,
    pub sidebar_nav: gpui::FocusHandle,
    pub side_shape: String,
    pub side_current: Option<u64>,
    pub side_order: Vec<u64>,
    pub settled_shown: usize,
    /// Where the session's column was laid out last, in the window: what
    /// opens from the composer stays in it.
    pub column: gpui::Bounds<gpui::Pixels>,
    /// Whether the sidebar was drawn last, beside the thread or over it:
    /// the layout controls light for it.
    pub left_shown: bool,
    /// Whether the right column was drawn last over the thread, for want of
    /// room beside it: its tab row shows fewer tabs (`WindowSizes`).
    pub right_over: bool,
    /// When ⌘ went down alone, and whether it has been held long enough
    /// for the sessions' numbers to show.
    pub command_down: Option<std::time::Instant>,
    pub numbers_shown: bool,
    /// What each project's folder holds, once read (see `read_projects`).
    pub held: HashMap<Place, crate::repo::Held>,
    /// The thread as a list drawn where it is seen, its lines, and the
    /// session they are of; an item to bring into view once it is drawn.
    pub list: Entity<gpui::component::message_scroller::MessageScrollerState>,
    pub lines: Vec<crate::thread::Line>,
    pub line_stamps: Vec<u64>,
    pub lines_of: Option<u64>,
    pub reveal: Option<usize>,
    pub find: crate::thread::Find,
    /// The agent being signed in to, while it is.
    pub signing: Option<(hub::Host, String)>,
    /// The right column's tabs, by session.
    pub columns: HashMap<u64, Column>,
    /// The pages the Preview tabs show, in the system's webview.
    #[cfg(target_os = "macos")]
    pub web: crate::aside::Web,
    /// The line a side chat in the column is asked in.
    /// The Files tab and the file read in the column.
    pub viewer: Viewer,
    /// The PRs and Issues pages.
    pub forge: forge::Forge,
    pub output_scroll: gpui::UniformListScrollHandle,
    /// When the registry was last read.
    pub registry_read: Option<std::time::SystemTime>,
    pub(crate) tx: hub::Sender,
    /// The servers the window holds, which run the agents: this Mac's
    /// own first.
    pub machines: Vec<hub::Machine>,
    /// The last number given a server held (`hub::Host`).
    pub last_host: u16,
}

/// A folder on one of the servers the window holds: a project's, a
/// worktree's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub host: hub::Host,
    pub folder: PathBuf,
}

impl Place {
    pub fn new(host: hub::Host, folder: impl Into<PathBuf>) -> Self {
        Self {
            host,
            folder: folder.into(),
        }
    }

    /// The project of the session `s`.
    pub fn project_of(s: &Session) -> Self {
        Self::new(s.host, s.meta.project.clone())
    }

    /// Where the session `s` works.
    pub fn folder_of(s: &Session) -> Self {
        Self::new(s.host, s.meta.folder.clone())
    }
}

/// A dialog's view of the desk, drawn by `draw`. gpui-kit's dialog layer
/// is the window root's, drawn apart from the desk, so this view is drawn
/// again whenever the desk is.
pub struct Over {
    desk: Entity<Desk>,
    draw: fn(&mut Desk, &mut Window, &mut Context<Desk>) -> gpui::AnyElement,
}

impl Over {
    pub fn new(
        desk: Entity<Desk>,
        draw: fn(&mut Desk, &mut Window, &mut Context<Desk>) -> gpui::AnyElement,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&desk, |_, _, cx| cx.notify()).detach();
        Self { desk, draw }
    }
}

impl Render for Over {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let draw = self.draw;
        self.desk.update(cx, |d, cx| draw(d, window, cx))
    }
}

/// A strip dragging which moves the window; a double click zooms it.
pub fn draggable() -> gpui::Div {
    div().on_mouse_down(MouseButton::Left, |event, window, _| {
        if event.click_count == 2 {
            window.titlebar_double_click();
        } else {
            window.start_window_move();
        }
    })
}

/// The room to leave for the window's lights in logical px (keeping the
/// 76px inset in physical points when zoomed); none in full screen.
pub fn lights_room(window: &Window) -> f32 {
    if window.is_fullscreen() {
        12. / window.zoom()
    } else {
        LIGHTS / window.zoom()
    }
}

impl Desk {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = settings::home();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let (machines, local_port) = hub::Machine::open(&home, &tx);
        let (mut settings, settings_refused) = Settings::load(&home);
        // Broken settings must open into the workspace so the unreadable
        // alert banner is shown immediately, never onboarding or auto-installs.
        if settings_refused.is_some() {
            settings.welcomed = true;
            settings.enabled.clear();
        }
        // The system's look changed: re-project the theme outside `render`.
        cx.observe_window_appearance(window, |this, window, cx| {
            this.sync_appearance(window, cx);
            cx.notify();
        })
        .detach();
        // Keys pressed while one is being recorded are its, not done.
        let me = cx.entity().downgrade();
        cx.intercept_keystrokes(move |e, window, cx| {
            let took = me
                .update(cx, |d, cx| {
                    d.escape_closes(&e.keystroke, &e.context_stack, window, cx)
                        || d.palette_keys(&e.keystroke, window, cx)
                        || d.offer_keys(&e.keystroke, window, cx)
                        || d.picker_keys(&e.keystroke, window, cx)
                        || d.surface_key(&e.keystroke, cx)
                        || d.usage_keys(&e.keystroke, cx)
                })
                .unwrap_or(false);
            if took {
                cx.stop_propagation();
            }
        })
        .detach();
        for refused in crate::themes::load(&home, cx) {
            tracing::warn!("a theme did not read: {refused}");
        }
        theme::set_light(
            match settings.look {
                settings::Look::Dark => false,
                settings::Look::Light => true,
                settings::Look::System => matches!(
                    window.appearance(),
                    gpui::WindowAppearance::Light | gpui::WindowAppearance::VibrantLight
                ),
            },
            cx,
        );
        mirror(&settings, cx);
        let composer = mention::Composer::new(
            settings.send.return_sends(""),
            settings.spell_check,
            window,
            cx,
        );
        let tell_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .submit_on_enter(settings.send.return_sends(""))
        });
        cx.subscribe_in(
            &tell_input,
            window,
            |this, _, e: &InputEvent, window, cx| {
                if let InputEvent::PressEnter {
                    secondary,
                    shift: false,
                } = e
                    && (this.settings.send.return_sends("") || *secondary)
                    && let Some((key, request, revise)) = this.telling
                {
                    this.reject_and_tell(key, request, revise, window, cx);
                }
            },
        )
        .detach();
        let menu_search = cx.new(|cx| InputState::new(window, cx).placeholder(crate::tr("Search")));
        cx.subscribe_in(&menu_search, window, |_, _, e: &InputEvent, _, cx| {
            if !matches!(e, InputEvent::PressEnter { .. }) {
                cx.notify();
            }
        })
        .detach();
        let rename = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(
            &rename,
            window,
            |this, input, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur)
                    && this.renaming.is_some()
                {
                    let text = input.read(cx).value().trim().to_owned();
                    let restore = matches!(e, InputEvent::PressEnter { .. }).then_some(window);
                    this.finish_rename(&text, restore, cx);
                }
            },
        )
        .detach();

        cx.observe_window_activation(window, |this, window, cx| {
            this.behind = !window.is_window_active();
            this.sync_seen_sessions();
            cx.notify();
        })
        .detach();

        // In the window, for what comes back to change what is typed there.
        cx.spawn_in(window, async move |this, cx| {
            while let Some(msg) = rx.recv().await {
                if this
                    .update_in(cx, |this, window, cx| {
                        this.take(msg, window, cx);
                        this.stay_awake();
                        this.show_badge();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        // While something goes on, draw again each second, so that the
        // time beside a turn counts.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(()) = this.update(cx, |this, cx| {
                    this.watch_device();
                    if this.busy() {
                        cx.notify();
                    }
                }) else {
                    break;
                };
            }
        })
        .detach();

        // Each minute, let go of agents idle long enough and list again
        // the sessions of those running; at once and as often as you said,
        // fetch the projects.
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |this, _| this.refresh_projects());
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(60))
                    .await;
                if this
                    .update(cx, |this, cx| {
                        this.relist();
                        this.refresh_projects();
                        this.update_due();
                        this.poll_prs();
                        this.check_agents(cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let mut pages = crate::pages::Pages::new(&settings, window, cx);
        pages.local_port = local_port;
        let dialogs = crate::thread::ThreadDialogs::new(window, cx);
        let bringing = bring::Bringing::new(window, cx);
        let onboarding = crate::thread::Onboarding::new(window, cx);
        let registry = registry::kept(&home).unwrap_or_default();
        let (keys_yours, keys_refused) = crate::keys::yours(&home);
        hub::on_path(tx.clone());
        let mut desk = Self {
            home,
            settings,
            settings_refused,
            bad_settings_dismissed: false,
            keys_refused,
            keys_yours,
            renaming: None,
            zoom: None,
            filter: Vec::new(),
            tag_filter: Vec::new(),
            keep_worktree: HashSet::new(),
            chosen: std::collections::BTreeSet::new(),
            sweep: Vec::new(),
            trail: gpui::base::History::new(),
            trailing: false,
            stopping: None,
            glassed: false,
            window_title: String::from("u0"),
            dictation: None,
            speech: None,
            updates: updates::Updates::default(),
            used: std::collections::HashMap::new(),
            quit_asked: None,
            tasks: tasks::Tasks::default(),
            flows: flows::Flows::default(),
            fetched: None,
            badge: 0,
            on_path: Vec::new(),
            browsers: Vec::new(),
            menu_search,
            menu_changed: 0,
            telling: None,
            tell_input,
            rename,
            undo: None,
            confirming: None,
            pending_follow_up: None,
            pending_push: None,
            pending_snapshot_text: None,
            pending_snapshot_flash: false,
            snapshot_flash: false,
            waiting: Vec::new(),
            rewinding: None,
            asking_beside: None,
            tabs: HashMap::new(),
            kept: HashMap::new(),
            notices: Vec::new(),
            toasts: notices::Toasts::default(),
            pages,
            adding: projects::Adding::default(),
            behind: false,
            last_visible_sessions: Vec::new(),
            pending_origin_backfill: HashSet::new(),
            awake: None,
            files: HashMap::new(),
            drawer: runs::Drawer::new(window, cx),
            palette: palette::Palette::new(window, cx),
            pr_tick: 0,
            health_tick: 0,
            review: gitview::Review::new(window, cx),
            sims: crate::aside::Sims::new(window, cx),
            prs: HashMap::new(),
            issues: HashMap::new(),
            registry,
            registry_trouble: None,
            slots: Vec::new(),
            sessions: crate::sessions::Sessions::new(),
            current: None,
            split: None,
            dialogs,
            bringing,
            onboarding,
            page: Page::Thread,
            popup: Popup::Closed,
            picker: crate::thread::Picker::default(),
            panes: Panes {
                left_over: false,
                right: false,
                whole: false,
            },
            composer,
            expanded: HashSet::new(),
            closed: HashSet::new(),
            side: crate::sidebar::side_tree(window, cx),
            sidebar_nav: cx.focus_handle(),
            side_shape: String::new(),
            side_current: None,
            side_order: Vec::new(),
            settled_shown: 0,
            column: gpui::Bounds::default(),
            left_shown: false,
            right_over: false,
            command_down: None,
            numbers_shown: false,
            held: HashMap::new(),
            list: cx.new(|cx| gpui::component::message_scroller::MessageScrollerState::new(0, cx)),
            lines: Vec::new(),
            line_stamps: Vec::new(),
            lines_of: None,
            reveal: None,
            find: crate::thread::Find::new(window, cx),
            signing: None,
            columns: HashMap::new(),
            #[cfg(target_os = "macos")]
            web: crate::aside::Web::default(),
            viewer: Viewer::new(window, cx),
            forge: forge::Forge::new(&settings::home(), window, cx),
            output_scroll: gpui::UniformListScrollHandle::new(),
            registry_read: None,
            tx,
            last_host: machines.iter().map(|m| m.host.0).max().unwrap_or(0),
            machines,
        };
        desk.update_due();
        desk.check_worktrees_dir();
        // A servers.json that does not read is said on Devices from the start.
        desk.read_servers();
        // Where the window is, kept as u0 quits to open it there again.
        cx.observe_window_bounds(window, |this, window, _| {
            let b = window.bounds();
            this.settings.frame = Some(
                [b.origin.x, b.origin.y, b.size.width, b.size.height]
                    .map(|p| f32::from(p).round() as i32),
            );
        })
        .detach();
        // Once the window is up: count how it opened.
        cx.defer_in(window, |this, window, _| {
            let size = window.bounds().size;
            let shown = crate::telemetry::Window {
                width: f32::from(size.width).round() as u32,
                height: f32::from(size.height).round() as u32,
                zoom: u32::from(this.settings.scale),
                look: serde_json::to_value(this.settings.look)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default(),
                language: sys_locale::get_locale().unwrap_or_default(),
                startup_ms: crate::LAUNCHED.elapsed().as_millis() as u64,
            };
            this.call(
                hub::Host::HERE,
                Call::Telemetry(crate::telemetry::Ask::Window(shown)),
            );
        });
        Self::keep_on_quit(cx);
        // This Mac's server in this process is read now; one reached over
        // a link (its service, another Mac), once it is reached.
        if desk.machines[0].local().is_some() {
            desk.afresh(hub::Host::HERE);
        }
        desk
    }

    /// Ask the server `host` something; one not held, or out of reach
    /// with no way to it, is not asked.
    pub fn call(&self, host: hub::Host, call: Call) {
        if self.is_read_only_host(host)
            && !lists::may_call_read_only(&call, self.settings_on(host).pr_sharing)
        {
            return;
        }
        if let Some(m) = self.machine(host) {
            m.send(call);
        }
    }

    /// The server the window holds as `host`.
    pub fn machine(&self, host: hub::Host) -> Option<&hub::Machine> {
        hub::Machine::of(&self.machines, host)
    }

    pub(crate) fn machine_mut(&mut self, host: hub::Host) -> Option<&mut hub::Machine> {
        self.machines.iter_mut().find(|m| m.host == host)
    }

    /// The settings of the server `host`: this Mac's are the desk's own.
    pub fn settings_on(&self, host: hub::Host) -> &Settings {
        match self.machine(host) {
            Some(m) if host != hub::Host::HERE => &m.settings,
            _ => &self.settings,
        }
    }

    pub fn settings_on_mut(&mut self, host: hub::Host) -> &mut Settings {
        match self.machines.iter_mut().find(|m| m.host == host) {
            Some(m) if host != hub::Host::HERE => &mut m.settings,
            _ => &mut self.settings,
        }
    }

    /// The settings the dialog's pages of a server's own show and change:
    /// those of the server it is on.
    pub fn edited(&self) -> &Settings {
        self.settings_on(self.pages.on)
    }

    pub fn edited_mut(&mut self) -> &mut Settings {
        self.settings_on_mut(self.pages.on)
    }

    /// Save the settings of the server the dialog is on, there.
    pub(crate) fn save_edited(&mut self) {
        self.save_settings_on(self.pages.on);
    }

    /// u0's home on the server `host`: where its worktrees and scratch
    /// folders are.
    pub fn home_on(&self, host: hub::Host) -> &Path {
        self.machine(host).map_or(&self.home, |m| &m.home)
    }

    /// Where u0 makes worktrees on the server `host`, as its settings
    /// say.
    pub fn worktree_folders(&self, host: hub::Host) -> Vec<PathBuf> {
        self.settings_on(host).worktree_folders(self.home_on(host))
    }

    /// What a branch made for the session `s` begins with: its project's
    /// prefix, as its server's settings hold it.
    pub fn branch_prefix(&self, s: &Session) -> String {
        (self.settings_on(s.host).of_at(&s.meta.project)).branch_prefix
    }

    /// What of each agent the registry lists is on the server `host`.
    pub fn here_on(&self, host: hub::Host, agent: &str) -> Option<&crate::proto::Here> {
        self.machine(host)?.here.get(agent)
    }

    /// The scheduled tasks of the server `host`, once it has said them.
    pub fn tasks_on(&self, host: hub::Host) -> Option<&Result<Vec<crate::tasks::Task>, String>> {
        self.machine(host)?.tasks.as_ref()
    }

    /// Whether anything is going on that is drawn as it goes.
    fn busy(&self) -> bool {
        self.sessions
            .all
            .iter()
            .any(|s| matches!(s.state, State::Working | State::Opening))
            || self
                .slots
                .iter()
                .any(|s| matches!(s.stage, Stage::Installing(_) | Stage::Starting))
            || self.machines.iter().any(|m| m.retry_in().is_some())
    }

    pub fn session(&self) -> Option<&Session> {
        let key = self.current?;
        self.sessions.at(key)
    }

    /// Save this Mac's settings.
    pub(crate) fn save_settings(&mut self) {
        self.save_settings_on(hub::Host::HERE);
    }

    /// Save the settings of the server `host`, there: unless they did not
    /// read, when nothing is saved over them.
    pub(crate) fn save_settings_on(&mut self, host: hub::Host) {
        // Dictation listens as the settings now say, from the next on.
        if self.dictation.is_none() {
            self.speech = None;
        }
        if !self.settings_readonly(host) {
            let settings = Box::new(self.settings_on(host).clone());
            self.call(host, Call::SaveSettings(settings));
        }
    }

    /// The project a new session starts in: that of the session on
    /// screen, else the first listed that is not a scratch session's.
    pub fn chosen_project(&self) -> Option<Place> {
        self.session()
            .filter(|s| !self.is_read_only_host(s.host))
            .map(Place::project_of)
            .or_else(|| {
                self.projects()
                    .into_iter()
                    .find(|p| !self.is_read_only_host(p.host) && !self.is_scratch(p))
            })
    }

    /// The project a new session starts in; with none yet, a scratch
    /// folder of its own on this Mac, never your home. None when that
    /// cannot be made.
    pub fn project(&mut self) -> Option<Place> {
        self.chosen_project()
            .or_else(|| self.scratch(hub::Host::HERE))
    }

    /// The projects down the left, server by server, this Mac's first:
    /// those kept, then the folder of any session in none of them.
    pub fn projects(&self) -> Vec<Place> {
        let mut out: Vec<Place> = (self.machines.iter())
            .flat_map(|m| {
                let folders = &self.settings_on(m.host).folders;
                folders.iter().map(|f| Place::new(m.host, f.clone()))
            })
            .collect();
        for s in &self.sessions.all {
            let p = Place::project_of(s);
            if !out.contains(&p) {
                out.push(p);
            }
        }
        // Archived ones are out of the list; pinned ones lead their
        // server's.
        out.retain(|p| !self.prefs(p).archived);
        out.sort_by_key(|p| (p.host, !self.prefs(p).pinned));
        out
    }

    /// Ask what the folder of each project holds, once.
    fn read_projects(&mut self) {
        for p in self.projects() {
            if !self.held.contains_key(&p) {
                self.held.insert(p.clone(), crate::repo::Held::default());
                self.call(p.host, Call::ReadProject { folder: p.folder });
            }
        }
    }

    /// What you set for the project `p`, as its server keeps it.
    pub fn prefs(&self, p: &Place) -> settings::Prefs {
        (self.settings_on(p.host).prefs_at(&p.folder))
            .cloned()
            .unwrap_or_default()
    }

    /// The settings as they hold in `project` (`Settings::of_at`); none,
    /// everywhere's on this Mac.
    pub fn settings_in(&self, project: Option<&Place>) -> settings::Settings {
        project.map_or_else(
            || self.settings.clone(),
            |p| self.settings_on(p.host).of_at(&p.folder),
        )
    }

    /// The name the project `p` shows by.
    pub fn project_name(&self, p: &Place) -> String {
        self.prefs(p).name.unwrap_or_else(|| {
            let folder = &p.folder;
            if *folder == self.scratch_dir(p.host) {
                return crate::tr("Scratch").into();
            }
            if self.is_scratch(p) {
                let n = folder.file_name().unwrap_or_default().display();
                return crate::tr_with("Scratch %{n}", &[("n", &n)]).into();
            }
            folder
                .file_name()
                .map_or_else(|| Desk::shown(folder), |n| n.to_string_lossy().into_owned())
        })
    }

    /// The name of the server `host`, where something of it is shown beside
    /// another server's: none while the window holds this Mac's alone.
    pub fn server_chip(&self, host: hub::Host) -> Option<&str> {
        (self.machines.len() > 1)
            .then(|| self.machine(host).map(|m| m.name.as_str()))
            .flatten()
    }

    /// The name the project `p` shows by, with its server's after it where
    /// the window holds more than one: "app · studio".
    pub fn project_on(&self, p: &Place) -> String {
        match self.server_chip(p.host) {
            Some(on) => format!("{} · {on}", self.project_name(p)),
            None => self.project_name(p),
        }
    }

    // What you do.

    fn resolve_project_repo(&self, p: Place) -> (Place, Option<PathBuf>) {
        if self.is_scratch(&p) {
            return (p, None);
        }
        let project = self.listed_under(&p);
        let sub_repo = (project != p).then_some(p.folder);
        (project, sub_repo)
    }

    fn select_sub_repo(&mut self, key: u64, sub_repo: Option<PathBuf>) {
        let Some(repo) = sub_repo else {
            return;
        };
        let changed = self
            .sessions
            .at(key)
            .is_some_and(|s| s.git.repo.as_ref() != Some(&repo));
        let mut save = false;
        if let Some(s) = self.sessions.at_mut(key) {
            s.meta.git_repo = Some(repo.clone());
            s.git.repo = Some(repo);
            s.sync_branch();
            save = s.kept().is_some();
        }
        if save {
            self.save_index();
        }
        if changed {
            self.refresh_diffs(key);
            self.refresh_git(key);
            self.want_offers_for(key);
        }
    }

    /// Begin a session with `agent` in the project `p`, on its server.
    /// Nothing is asked of the agent until you say something.
    pub fn new_session(
        &mut self,
        agent: &str,
        p: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_read_only_host(p.host) {
            return;
        }
        let (p, sub_repo) = self.resolve_project_repo(p);
        if !self.slot(p.host, agent).is_some_and(Slot::usable) {
            self.open_agent(p.host, agent, window, cx);
            return;
        }
        // A project keeps one draft, brought back as it was left, not
        // doubled; begun with another agent, it is switched to this one.
        let Some(key) = self.draft_in(&p) else {
            let p = if p.folder == self.scratch_dir(p.host) {
                let Some(s) = self.scratch(p.host) else {
                    return;
                };
                s
            } else {
                p
            };
            let key = self.sessions.take_key();
            let s = self.begun_in(key, agent, p);
            self.sessions.all.push(s);
            self.show(key, window, cx);
            self.select_sub_repo(key, sub_repo);
            return;
        };
        self.show(key, window, cx);
        self.select_sub_repo(key, sub_repo);
        if self.sessions.at(key).is_some_and(|s| !s.of(p.host, agent)) {
            self.switch_agent(agent, cx);
        }
    }

    /// Begin a thread in `p`, with `agent` (else the project's), that
    /// comes with something of its own, which `fill` puts in it: in the
    /// project's draft where that holds nothing yet; else, asked first, in
    /// its place. A draft no row shows is never written over unasked;
    /// cancelled, it stays on screen as it was.
    pub(crate) fn begin_about(
        &mut self,
        p: Place,
        agent: Option<String>,
        fill: Fill,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let held = (self.draft_in(&p)).filter(|&key| self.draft_holds(key, cx));
        let Some(key) = held else {
            self.open_draft(&p, agent.as_deref(), window, cx);
            if self.current.is_some_and(|k| self.draft_in(&p) == Some(k)) {
                fill(self, window, cx);
            }
            return;
        };
        self.show(key, window, cx);
        self.pages.pending_about = Some((key, p, agent, fill));
        cx.notify();
    }

    /// The project's draft on screen, begun where there is none: with
    /// `agent`, else the project's.
    fn open_draft(
        &mut self,
        p: &Place,
        agent: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match agent {
            Some(agent) => self.new_session(agent, p.clone(), window, cx),
            None => self.new_in(p.clone(), window, cx),
        }
    }

    /// Whether the draft `key` holds anything of yours: what was typed or
    /// attached in it, or what it was begun about.
    fn draft_holds(&self, key: u64, cx: &gpui::App) -> bool {
        let Some(s) = self.sessions.at(key) else {
            return false;
        };
        if self.current == Some(key) {
            mention::holds(s, &self.typed(cx), Some(&self.composer.draft))
        } else {
            mention::holds(s, &s.meta.unsent, self.composer.drafts.get(&key))
        }
    }

    /// Empty the draft `key`, on screen: what was typed and attached in
    /// it, and what it was begun about.
    fn clear_draft(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.put_line("", window, cx);
        self.composer.draft.attached.clear();
        self.composer.draft.mentions.clear();
        self.composer.draft.from_link = false;
        self.composer.dismissed_offers = None;
        if let Some(s) = self.sessions.at_mut(key) {
            s.meta.links.clear();
            s.begin = None;
            s.attached.clear();
        }
    }

    /// The draft kept in the project `p`, on its server; Scratch's for a
    /// scratch folder. A draft is not listed: it is found again here.
    pub(crate) fn draft_in(&self, p: &Place) -> Option<u64> {
        let under = self.listed_under(p);
        (self.sessions).draft(|s| self.listed_under(&Place::project_of(s)) == under)
    }

    /// A new session of `agent` in the project `p`, its folder looked at.
    fn begun_in(&self, key: u64, agent: &str, p: Place) -> Session {
        let s = self.fresh(key, agent, &p);
        self.call(
            p.host,
            Call::Look {
                folder: p.folder,
                key,
            },
        );
        s
    }

    /// A new session of `agent` in the project `p`, as the start's
    /// composer draws it and as it is begun: its worktree as the project
    /// or the settings say, the repositories its folder was found to hold
    /// (till its own look answers, which may come after it is sent), the
    /// model and mode the settings begin with, and what was last chosen.
    fn fresh(&self, key: u64, agent: &str, p: &Place) -> Session {
        let set = self.settings_on(p.host);
        let worktree = self.settings_in(Some(p)).worktree;
        let last = self.prefs(p).last.get(agent).cloned();
        let mut s = Session::new(key, agent, p.folder.clone());
        s.host = p.host;
        s.wants_worktree = worktree;
        if let Some(held) = self.held.get(p) {
            s.holds(held.repo, held.repos.clone());
        }
        if let Some(slot) = self.slot(p.host, agent) {
            slot.seed(&mut s);
        }
        s.begin_with(
            (set.default_agent.as_deref() == Some(agent))
                .then_some(set.default_model.as_deref())
                .flatten(),
            set.default_modes.get(agent).map(String::as_str),
        );
        // As t3code: what was last chosen in a session of this agent in
        // this project, its model, effort and mode.
        if let Some(last) = last {
            for (config, value) in &last.options {
                s.choose(config, value);
            }
            if let Some(mode) = &last.mode {
                s.choose_mode(mode);
            }
        }
        s
    }

    /// Read what each session kept on each server used, from its record.
    pub(crate) fn read_used(&self) {
        for m in &self.machines {
            let records = (self.sessions.all.iter())
                .filter(|s| s.host == m.host)
                .filter_map(|s| Some((s.key, s.meta.agent.clone(), s.meta.id.clone()?)))
                .collect();
            self.call(m.host, Call::Used { records });
        }
    }

    /// Put the session `key` on screen.
    pub fn show(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.bring(key, window, cx);
        if self.has_writable_composer() {
            window.focus(&self.composer.input.focus_handle(cx), cx);
        }
    }

    /// Whether the session `key` is currently visible in a thread or side-chat
    /// pane (not covered by Settings, another page, a widened right column, or
    /// collapsed into the split rail).
    pub(crate) fn session_on_screen(&self, key: u64) -> bool {
        if self.pages.open || self.page != Page::Thread {
            return false;
        }
        if self.panes.right && self.surface() == Some(Surface::Side(key)) {
            return true;
        }
        if self.panes.whole && self.panes.right {
            return false;
        }
        self.current == Some(key)
            || (!self.panes.right && self.split.is_some_and(|sp| sp.other == key))
    }

    /// Whether interactive permission / elicitation cards of `key` are visible
    /// (`Surface::Side` renders messages only, not approval cards).
    pub(crate) fn session_prompts_on_screen(&self, key: u64) -> bool {
        if self.pages.open || self.page != Page::Thread || (self.panes.whole && self.panes.right) {
            return false;
        }
        self.current == Some(key)
            || (!self.panes.right && self.split.is_some_and(|sp| sp.other == key))
    }

    /// Clear `unread` and any expired `snoozed` timestamp when `key` is shown.
    pub(crate) fn mark_session_seen(&mut self, key: u64) {
        if let Some(s) = self.sessions.at_mut(key)
            && (s.meta.flags.unread || lists::woke(s))
        {
            let host = s.host;
            s.meta.flags.unread = false;
            s.meta.flags.snoozed = None;
            if !self.is_read_only_host(host) {
                self.save_index();
            }
            self.show_badge();
        }
    }

    /// Mark any session that just transitioned onto the active foreground
    /// screen as seen without disturbing an already-visible thread marked unread.
    pub(crate) fn sync_seen_sessions(&mut self) {
        let mut now_visible = Vec::with_capacity(3);
        if !self.behind {
            let side_key = self
                .panes
                .right
                .then(|| self.surface())
                .flatten()
                .and_then(|surf| match surf {
                    Surface::Side(k) => Some(k),
                    _ => None,
                });
            for k in [self.current, self.split.map(|sp| sp.other), side_key]
                .into_iter()
                .flatten()
            {
                if self.session_on_screen(k) && !now_visible.contains(&k) {
                    now_visible.push(k);
                }
            }
        }
        for &k in &now_visible {
            if !self.last_visible_sessions.contains(&k) {
                self.mark_session_seen(k);
            }
        }
        self.last_visible_sessions = now_visible;
    }

    /// Focus `key` without breaking an active split pane when `key` is
    /// `split.other`.
    pub(crate) fn focus_session(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.sessions.at(key).is_none() {
            return;
        }
        if self.pages.open {
            self.close_settings(window, cx);
        }
        if self.current == Some(key) {
            self.page = Page::Thread;
            self.popup = Popup::Closed;
            self.panes.whole = false;
            self.mark_session_seen(key);
            cx.notify();
        } else if self.split.is_some_and(|sp| sp.other == key) {
            self.focus_split_other(window, cx);
        } else {
            self.bring(key, window, cx);
        }
    }

    /// Put the session `key` on screen, opening it if it is closed.
    pub(crate) fn bring(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sp) = self.split
            && sp.other == key
            && let Some(old) = self.current
        {
            self.split = Some(sp.swapped(old));
        }
        if self.current != Some(key) {
            // Words chosen in the session left are not copied from this one.
            gpui::base::TextSelection::clear(window, cx);
            // Where you were, to go back to; going back keeps the way ahead.
            if !self.trailing {
                if let Some(old) = self.current
                    && self.trail.current() != Some(&old)
                {
                    self.trail.push(old);
                }
                self.trail.push(key);
            }
            // What was being written stays with its session, and the
            // session shown brings back what was being written in it.
            if let Some((session, dictated)) = self.composer.pending_dictated.take() {
                self.deliver_dictated(session, &dictated, window, cx);
            }
            let typed = self.typed(cx);
            if let Some(old) = self.current
                && let Some(s) = self.sessions.at_mut(old)
            {
                s.meta.unsent = typed;
                s.seen = Some(s.items.len());
            }
            let unsent = self
                .sessions
                .at(key)
                .map(|s| s.meta.unsent.clone())
                .unwrap_or_default();
            self.put_line(&unsent, window, cx);
            self.drop_queue_edit(cx);
            self.swap_drafts(self.current, key);
            self.reset_review_draft();
            self.drawer.writing = None;
            self.review.pending_clear_message = false;
            self.review
                .message
                .update(cx, |m, cx| m.set_value("", window, cx));
        }
        self.current = Some(key);
        // A subagent shown keeps its tab till you close it.
        if self.sessions.at(key).is_some_and(|s| s.parent.is_some()) {
            self.tabs.insert(key, true);
        }
        self.panes.whole = false;
        self.page = Page::Thread;
        self.popup = Popup::Closed;
        self.close_settings(window, cx);
        // Looked at: read, and no longer just woken.
        self.mark_session_seen(key);
        self.refresh_git(key);
        // Its branch read again: it may have changed since it ran.
        self.look(key);
        let needs_record = self.sessions.at(key).is_some_and(|s| {
            !s.recorded
                && (s.state == State::Closed
                    || (s.items.is_empty() && matches!(s.state, State::Broken(_))))
        });
        if needs_record {
            self.read_record(key);
        }
        self.to_bottom(cx);
        cx.notify();
    }

    /// ⌘N, as t3code's: with more than one project and the sidebar not
    /// narrowed to one, the palette's New session in…; else a session in
    /// the one project.
    pub fn new_anywhere(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.welcome_shown() {
            return;
        }
        match self.filter.as_slice() {
            [only] if !self.is_read_only_host(only.host) => self.new_in(only.clone(), window, cx),
            _ if self
                .projects()
                .into_iter()
                .filter(|p| !self.is_read_only_host(p.host))
                .count()
                > 1 =>
            {
                if !self.palette.open || self.palette.through != palette::Through::Everything {
                    self.open_palette(palette::Through::Everything, window, cx);
                }
                self.new_in_page(window, cx);
            }
            _ => self.new_default(window, cx),
        }
    }

    /// Begin a session in the project on screen (⇧⌘N): that of the session
    /// open, else the one chosen last, else the first.
    pub fn new_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(project) = self.project() {
            self.new_in(project, window, cx);
        }
    }

    /// Begin a session in the project `p`, with the agent of the session on
    /// screen if it runs on its server and can run, else the first there
    /// that can.
    pub fn new_in(&mut self, p: Place, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_read_only_host(p.host) {
            return;
        }
        let (p, sub_repo) = self.resolve_project_repo(p);
        if let Some(key) = self.draft_in(&p) {
            self.show(key, window, cx);
            self.select_sub_repo(key, sub_repo);
            return;
        }
        // Scratch, the sidebar's folder of scratch sessions: one more.
        if p.folder == self.scratch_dir(p.host) {
            self.new_scratch_on(p.host, window, cx);
            return;
        }
        if let Some(agent) = self.agent_for(&p) {
            self.new_session(&agent, p, window, cx);
            if let Some(key) = self.current {
                self.select_sub_repo(key, sub_repo);
            }
        } else {
            self.set_settings_host(p.host);
            self.open_tab(crate::pages::Tab::Agents, window, cx);
        }
    }

    /// The agent a new session in the project `p` begins with, on its
    /// server: the project's own, else the one its settings begin new
    /// threads with, else that of the session on screen, else the first
    /// there that can run.
    fn agent_for(&self, p: &Place) -> Option<String> {
        let on = |s: &&Slot| s.host == p.host;
        let chosen =
            |a: Option<String>| a.and_then(|a| self.slot(p.host, &a)).filter(|s| s.usable());
        chosen(self.prefs(p).agent)
            .or_else(|| chosen(self.settings_on(p.host).default_agent.clone()))
            .or_else(|| (self.session()).and_then(|s| self.slot(p.host, &s.meta.agent)))
            .filter(|s| s.usable())
            .or_else(|| self.slots.iter().filter(on).find(|s| s.usable()))
            .or_else(|| self.slots.iter().find(on))
            .map(|s| s.entry.id.clone())
    }

    /// With no session on screen and no draft in the chosen project, the
    /// one the composer writes in: a new session there with its agent,
    /// drawn but not begun, as Claude's home offers its composer. None
    /// where one cannot begin here (no project, no agent that can run),
    /// and where the project has a draft: that is the composer then
    /// (`onto_draft`).
    pub(crate) fn unbegun(&self) -> Option<Session> {
        if self.page != Page::Thread || self.current.is_some() {
            return None;
        }
        let p = self.chosen_project()?;
        if self.draft_in(&p).is_some() {
            return None;
        }
        let agent = self.agent_for(&p)?;
        self.slot(p.host, &agent).filter(|s| s.usable())?;
        Some(self.fresh(0, &agent, &p))
    }

    /// The chosen project's draft, where there is no thread on screen:
    /// the start page's composer is that draft, never a second text beside
    /// it.
    fn draft_due(&self) -> Option<u64> {
        if self.page != Page::Thread || self.current.is_some() {
            return None;
        }
        self.draft_in(&self.chosen_project()?)
    }

    /// Put the draft `draft_due` names on screen, as the start page: shown
    /// as any session is, to be written in at once, gone back to, its git
    /// read again. What was typed in the thread that just left the screen
    /// (archived, deleted) goes into the draft after what it holds.
    fn onto_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.draft_due() else { return };
        let typed = self.typed(cx);
        self.show(key, window, cx);
        if !typed.is_empty() {
            let joined = mention::joined(&self.typed(cx), &typed);
            self.put_line(&joined, window, cx);
        }
    }

    /// Begin the session the composer was drawn for with none on screen,
    /// as it is first written in, clicked or sent: what was typed and
    /// attached in it goes with it. It is then the project's draft.
    pub(crate) fn begin_unbegun(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drawn) = self.unbegun() else { return };
        let mut p = Place::project_of(&drawn);
        if p.folder == self.scratch_dir(p.host) {
            let Some(folder) = self.scratch(p.host) else {
                return;
            };
            p = folder;
        }
        // What was typed as it was, a first space or line kept.
        let typed = self.composer.input.read(cx).value().to_string();
        let key = self.sessions.take_key();
        let s = self.begun_in(key, &drawn.meta.agent, p);
        self.sessions.all.push(s);
        self.show(key, window, cx);
        if !typed.is_empty() {
            self.put_line(&typed, window, cx);
        }
        // What went with it is the new session's: it was kept as session 0.
        if let Some(draft) = self.composer.drafts.remove(&0) {
            self.composer.draft = draft;
        }
    }

    /// Begin the draft on screen with another agent.
    pub fn switch_agent(&mut self, agent: &str, cx: &mut Context<Self>) {
        self.popup = Popup::Closed;
        if let Some(key) = self.current
            && let Some(s) = self.sessions.at_mut(key)
            && s.state == State::Draft
        {
            s.switch_to(agent);
            self.composer.draft.leads(agent);
        }
        if let Some(key) = self.current {
            let host = self.sessions.at(key).map(|s| s.host);
            let slot = (self.slots.iter()).find(|x| Some(x.host) == host && x.entry.id == agent);
            if let (Some(slot), Some(s)) = (slot, self.sessions.at_mut(key)) {
                slot.seed(s);
            }
        }
        cx.notify();
    }

    /// Ask for a folder of this Mac's to add as a project, and begin a
    /// session in it.
    pub fn add_project(window: &mut Window, cx: &mut Context<Self>) {
        if Self::policy_locked_on(hub::Host::HERE, "folders") {
            return;
        }
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::tr("Add project")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(folder) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    if !this.setting_locked_on(hub::Host::HERE, &["folders"]) {
                        this.add_and_begin(&Place::new(hub::Host::HERE, folder), window, cx);
                    }
                });
            }
        })
        .detach();
    }

    /// Take the session `key` off the desk, and the worktree made for it;
    /// `keep_out`: its agent keeps it, and its list is not to bring it back.
    pub(crate) fn forget_session(&mut self, key: u64, keep_out: bool, cx: &mut Context<Self>) {
        // Its subagents, side chats, and their records, go with it.
        let kids: Vec<u64> = self
            .sessions
            .all
            .iter()
            .filter(|c| c.parent == Some(key) || c.beside.is_some_and(|(up, _)| up == key))
            .map(|c| c.key)
            .collect();
        for kid in kids {
            self.forget_session(kid, false, cx);
        }
        let Some(at) = self.sessions.all.iter().position(|s| s.key == key) else {
            return;
        };
        let s = self.sessions.all.remove(at);
        self.pending_origin_backfill
            .retain(|&(from_k, child_k)| from_k != key && child_k != key);
        let prefix = self.branch_prefix(&s);
        if let Some(id) = s.meta.id.clone() {
            if matches!(s.state, State::Working | State::Opening) {
                self.call(
                    s.host,
                    Call::Cancel {
                        agent: s.meta.agent.clone(),
                        session: id.clone(),
                    },
                );
            }
            self.unkeep(s.host, s.meta.agent.clone(), id, keep_out);
        }
        // Its checkpoints go with it, even if unopened in this launch.
        let ck_dir = s.meta.worktree.as_ref().map_or_else(
            || {
                s.meta
                    .git_repo
                    .clone()
                    .unwrap_or_else(|| s.meta.project.clone())
            },
            |w| w.repo.clone(),
        );
        if (s.meta.id.is_some() || s.checkpoints()) && !ck_dir.as_os_str().is_empty() {
            self.call(
                s.host,
                Call::DropCheckpoints {
                    dir: ck_dir,
                    uid: s.uid(),
                },
            );
        }
        // Its worktree goes too, unless another session or workflow run works
        // in it, or you kept it.
        if let Some(wt) = s.meta.worktree
            && !self.keep_worktree.remove(&key)
            && self.worktree_removable_on_delete(s.host, &wt.path, &[key])
        {
            self.remove_checkout_on(s.host, prefix, wt, true, key);
        }
        self.clean_split(key);
        cx.notify();
    }

    /// Begin again where the session on screen left off: a draft with the
    /// same agent, in the same project.
    pub fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.current else { return };
        self.restart_in(key, window, cx);
    }

    pub fn restart_in(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.sessions.at(key) else {
            return;
        };
        let (agent, project) = (s.meta.agent.clone(), Place::project_of(s));
        self.new_session(&agent, project, window, cx);
    }

    /// Ask for a folder the draft on screen works in too, beside its own:
    /// one of this Mac's, where it is.
    pub fn add_folder(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.here_draft() else { return };
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some(crate::tr("Work here too")),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await {
                let _ = this.update(cx, |this, cx| {
                    if let Some(s) = this.sessions.at_mut(key)
                        && s.state == State::Draft
                    {
                        for p in paths {
                            if p != s.meta.folder && !s.meta.also.contains(&p) {
                                s.meta.also.push(p);
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// The draft on screen, where it is on this Mac: the folders macOS
    /// offers are this Mac's.
    fn here_draft(&self) -> Option<u64> {
        let s = self.session()?;
        (s.host == hub::Host::HERE && s.state == State::Draft).then_some(s.key)
    }

    /// Ask for the folder the draft on screen works in: one of this
    /// Mac's, where it is.
    pub fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.here_draft() else { return };
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::tr("Work here")),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(folder) = paths.into_iter().next()
            {
                let at = Place::new(hub::Host::HERE, folder);
                let _ = this.update(cx, |this, cx| this.work_in(key, &at, cx));
            }
        })
        .detach();
    }

    /// The draft `key` works in `p`, on its server, which becomes a project
    /// there; its agent is the same there, where it is switched on, else
    /// the first there that can run.
    pub fn work_in(&mut self, key: u64, p: &Place, cx: &mut Context<Self>) {
        if self.is_read_only_host(p.host) {
            return;
        }
        let Some(agent) = self.sessions.at(key).map(|s| s.meta.agent.clone()) else {
            return;
        };
        let agent = (self.slot(p.host, &agent).map(|s| s.entry.id.clone()))
            .or_else(|| {
                (self.slots.iter())
                    .find(|s| s.host == p.host && s.usable())
                    .map(|s| s.entry.id.clone())
            })
            .unwrap_or(agent);
        if let Some(s) = self.sessions.at_mut(key)
            && s.state == State::Draft
        {
            let wants = s.wants_worktree;
            *s = Session::new(key, &agent, p.folder.clone());
            s.host = p.host;
            s.wants_worktree = wants;
            let slot = (self.slots.iter()).find(|x| x.host == p.host && x.entry.id == agent);
            if let Some(slot) = slot {
                slot.seed(s);
            }
            self.look(key);
        }
        if !self.setting_locked_on(p.host, &["folders"]) {
            self.settings_on_mut(p.host).used(&p.folder);
            self.save_settings_on(p.host);
        }
        cx.notify();
    }

    /// Ask for files to go with what is written: pictures go as pictures,
    /// the others are named as `@` names them.
    pub fn attach_files(window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(crate::tr("Add")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.drop_files(&paths, window, cx);
                });
            }
        })
        .detach();
    }

    /// Whether u0 may quit now, as `confirm.quit` says of ⌘Q: `held`
    /// says whether this press is the key held down, and is none for Quit
    /// chosen in the menu, which quits at once.
    pub fn may_quit(&mut self, held: Option<bool>, cx: &gpui::App) -> bool {
        use crate::settings::Quit;
        use std::time::{Duration, Instant};
        let mode = self.settings.confirm.quit;
        let Some(held) = held.filter(|_| mode != Quit::Direct) else {
            return true;
        };
        let since = self.quit_asked.map(|t| t.elapsed());
        if held {
            return mode == Quit::Hold && since.is_some_and(|t| t >= Duration::from_millis(1200));
        }
        if since.is_some_and(|t| t <= Duration::from_millis(500)) {
            return true;
        }
        self.quit_asked = Some(Instant::now());
        let working = (self.sessions.all.iter()).any(|s| matches!(s.state, State::Working));
        let key = crate::keys::written(&crate::keys::keys_of(cx, "quit"));
        let how = match mode {
            Quit::Hold => {
                crate::tr_with("Hold %{key}, or press it twice, to quit", &[("key", &key)])
            }
            _ => crate::tr_with("Press %{key} twice to quit", &[("key", &key)]),
        };
        self.info(
            how,
            working.then(|| crate::tr("Agents are at work: quitting stops their turns.").into()),
        );
        false
    }

    /// The menu `popup` opens from `trigger`: gpui-kit's `PopupMenu`, in a
    /// Popover open while the desk says so. Its items are built by `items`
    /// from the desk as it opens, and again when `menu_changed` moves.
    pub fn menu(
        &self,
        popup: Popup,
        trigger: impl Selectable + IntoElement + 'static,
        items: impl Fn(&Self, PopupMenu, &Entity<Self>, &App) -> PopupMenu + 'static,
        cx: &mut Context<Self>,
    ) -> Popover {
        let desk = cx.entity();
        let items = std::rc::Rc::new(items);
        let id = SharedString::from(format!("menu:{popup:?}"));
        self.held_open(popup.clone(), trigger, cx)
            .appearance(false)
            .content(move |_, window, cx| {
                let changed = desk.read(cx).menu_changed;
                let held =
                    window.use_keyed_state(id.clone(), cx, |_, _| None::<(u64, Entity<PopupMenu>)>);
                let build = {
                    let (desk, items) = (desk.clone(), items.clone());
                    move |menu: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
                        items(desk.read(cx), menu, &desk, cx)
                    }
                };
                let menu = match held.read(cx).clone() {
                    Some((drawn, menu)) if drawn == changed => return menu,
                    Some((_, menu)) => {
                        menu.update(cx, |m: &mut PopupMenu, cx| m.rebuild(window, cx, build));
                        menu
                    }
                    None => {
                        let before = window.focused(cx);
                        let menu = PopupMenu::build(window, cx, move |m, window, cx| {
                            // As tall as the window lets it, below the
                            // title bar; it scrolls only past that.
                            let most = window.viewport_size().height - px(MENU_ROOM);
                            let m = build(m, window, cx).max_h(most).scrollable(true);
                            match before {
                                Some(f) => m.action_context(f),
                                None => m,
                            }
                        });
                        menu.focus_handle(cx).focus(window, cx);
                        let (desk, popup) = (desk.clone(), popup.clone());
                        window
                            .subscribe(&menu, cx, move |_, _: &DismissEvent, window, cx| {
                                desk.update(cx, |d, cx| d.menu_opened(&popup, false, window, cx));
                            })
                            .detach();
                        menu
                    }
                };
                held.update(cx, |h, _| *h = Some((changed, menu.clone())));
                menu
            })
    }

    /// What `popup` opens from `trigger` that is more than a menu (a line
    /// to search or name in): gpui-kit's Popover, open while the desk says
    /// so, its body drawn by `body` from the desk each time it is drawn.
    pub fn popover<E: IntoElement>(
        &self,
        popup: Popup,
        trigger: impl Selectable + IntoElement + 'static,
        body: impl Fn(&mut Self, &mut Window, &mut Context<Self>) -> E + 'static,
        cx: &mut Context<Self>,
    ) -> Popover {
        let drawn = cx.entity();
        self.held_open(popup, trigger, cx)
            .p(px(6.))
            .content(move |_, window, cx| drawn.update(cx, |d, cx| body(d, window, cx)))
    }

    /// gpui-kit's Popover for `popup` from `trigger`, open while the desk
    /// says so, the desk told as it opens or closes itself.
    fn held_open(
        &self,
        popup: Popup,
        trigger: impl Selectable + IntoElement + 'static,
        cx: &mut Context<Self>,
    ) -> Popover {
        let desk = cx.entity();
        Popover::new(SharedString::from(format!("{popup:?}")))
            .open(self.popup == popup)
            .trigger(trigger)
            .on_open_change(move |open, window, cx| {
                desk.update(cx, |d, cx| d.menu_opened(&popup, *open, window, cx));
            })
    }

    /// An item of a menu, `label`, which does `f` to the desk.
    pub fn menu_item(
        desk: &Entity<Self>,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> PopupMenuItem {
        PopupMenuItem::new(label).on_click(Self::does(desk, f))
    }

    /// What a menu's item does when chosen: `f`, to the desk.
    pub fn does(
        desk: &Entity<Self>,
        f: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
        let desk = desk.clone();
        move |_, window, cx| desk.update(cx, |d, cx| f(d, window, cx))
    }

    /// The popover of `popup` opened or closed itself (its trigger, a
    /// click outside it): the desk follows.
    fn menu_opened(
        &mut self,
        popup: &Popup,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !open {
            match popup {
                // The picker's mode menu gives the picker back.
                Popup::ModelMode if self.popup == *popup => {
                    self.popup = Popup::Model;
                    cx.notify();
                }
                _ if self.popup == *popup => self.close_popup(window, cx),
                _ => {}
            }
            return;
        }
        if matches!(popup, Popup::Mode | Popup::Model | Popup::ModelMode) {
            self.ensure_thread_session(window, cx);
        }
        if *popup == Popup::Later {
            self.composer
                .later_when
                .update(cx, |i, cx| i.set_value("", window, cx));
        }
        // The menu's line says what it takes there; the picker's mode menu
        // leaves the picker's search as it is.
        let says = match popup {
            Popup::ModelMode => None,
            _ => Some(crate::tr("Search")),
        };
        if let Some(says) = says {
            self.menu_search.update(cx, |i, cx| {
                i.set_value("", window, cx);
                i.set_placeholder(says, window, cx);
            });
        }
        self.popup = popup.clone();
        cx.notify();
    }

    /// Open or close the card, line or list under `key`.
    pub fn toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.expanded.remove(key) {
            self.expanded.insert(key.to_owned());
        }
        cx.notify();
    }

    /// Show or hide the sidebar (⌘B): beside the thread, kept so for the
    /// next launch; over it, while the window has no room beside it.
    pub fn toggle_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) {
        let width = f32::from(window.viewport_size().width);
        if width - self.left_width() >= THREAD_LEAST {
            if self.setting_locked_on(hub::Host::HERE, &["sidebar_hidden"]) {
                return;
            }
            self.settings.sidebar_hidden = !self.settings.sidebar_hidden;
            self.panes.left_over = false;
            self.save_settings();
        } else {
            self.panes.left_over = !self.panes.left_over;
        }
        cx.notify();
    }

    /// Which side columns stand beside vs over the thread at `width`.
    pub(crate) fn layout_columns(&self, width: f32) -> (f32, bool, bool, bool, bool) {
        let left = self.left_width();
        let thread_page = self.page == Page::Thread && self.session().is_some();
        // The split's rail stands beside the right column; the whole
        // review keeps the sidebar away.
        let rail = if self.split.is_some() { 40. } else { 0. };
        let (left_beside, left_over, right_shown, right_beside) = columns_for(
            width,
            left,
            self.right_width() + rail,
            !self.settings.sidebar_hidden,
            self.panes,
            thread_page,
        );
        let review_whole = self.panes.whole && thread_page && self.surface() == Some(Surface::Diff);
        (
            left,
            left_beside && !review_whole,
            left_over && !review_whole,
            right_shown,
            right_beside,
        )
    }

    /// Whether the sidebar is currently visible (docked or overlaying).
    pub(crate) fn sidebar_shown(&self, window: &Window) -> bool {
        let (_, beside, over, _, _) = self.layout_columns(f32::from(window.viewport_size().width));
        beside || over
    }

    /// Whether the full-window `Welcome` setup is currently shown.
    pub(crate) fn welcome_shown(&self) -> bool {
        (self.settings.needs_welcome() || self.onboarding.reopened)
            && self.settings_refused.is_none()
    }

    /// Materialize an unbegun `NewThread` draft before opening a session-scoped
    /// panel (terminal drawer or right column).
    pub(crate) fn ensure_thread_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Thread && self.current.is_none() && self.unbegun().is_some() {
            self.begin_unbegun(window, cx);
        }
    }

    pub fn toggle_aside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_shown = self.panes.right && self.session().is_some();
        if !was_shown {
            self.ensure_thread_session(window, cx);
        }
        if self.session().is_none() {
            return;
        }
        self.panes.right = !was_shown;
        self.panes.whole = false;
        cx.notify();
    }

    /// The commit form opened on all the session's changes (the top bar's
    /// `Commit N files`, the palette's Commit).
    pub fn commit_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_changes(crate::git::Scope::All, cx);
        if !self.review.committing {
            self.toggle_commit(window, cx);
        }
    }

    /// Widen the right column over the thread, or give the thread back.
    pub fn toggle_whole(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_thread_session(window, cx);
        if self.session().is_none() {
            return;
        }
        self.panes.whole = !self.panes.whole;
        if self.panes.whole {
            self.popup = Popup::Closed;
        }
        self.panes.right = true;
        cx.notify();
    }

    /// Sync light/dark mode from `settings.look` and `window.appearance()`.
    pub(crate) fn sync_appearance(&self, window: &Window, cx: &mut Context<Self>) {
        theme::set_light(
            match self.settings.look {
                settings::Look::Dark => false,
                settings::Look::Light => true,
                settings::Look::System => matches!(
                    window.appearance(),
                    gpui::WindowAppearance::Light | gpui::WindowAppearance::VibrantLight
                ),
            },
            cx,
        );
    }

    /// What a setting changes now, not only when next read: the keys the
    /// composer sends with.
    pub(crate) fn settings_took(&mut self, cx: &mut Context<Self>) {
        self.sync_send_key(cx);
        self.sync_spelling(cx);
        self.update_due();
        if self.settings.look != settings::Look::System {
            theme::set_light(self.settings.look == settings::Look::Light, cx);
        }
        mirror(&self.settings, cx);
        cx.clear_key_bindings();
        crate::keys::bind(cx, &self.keys_yours, &self.settings.snapshots);
        // Diffs read again, spacing in or out.
        if let Some(key) = self.current {
            self.refresh_diffs(key);
        }
    }

    /// Escape closes the menu open, else the palette, the name being
    /// written or find, else the settings, else leaves
    /// the page open for the thread, wherever the keys go: true when it did.
    fn escape_closes(
        &mut self,
        k: &gpui::Keystroke,
        contexts: &[gpui::KeyContext],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if k.key != "escape" || k.modifiers.modified() {
            return false;
        }
        let typing_in = |input: &Entity<InputState>, cx: &Context<Self>| {
            input.focus_handle(cx).is_focused(window)
        };
        if self.popup != Popup::Closed {
            self.close_popup(window, cx);
        } else if escape_yields_to_inner_surface(contexts) {
            return false;
        } else if self.pending_push.take().is_some()
            || self.dialogs.active.take().is_some()
            || self.confirming.take().is_some()
            || self.pages.pending_about.take().is_some()
            || self.pages.pending_link_prompt.take().is_some()
            || self.pages.confirm_remove_project.take().is_some()
            || std::mem::take(&mut self.pages.confirm_reset_keys)
            || std::mem::take(&mut self.pages.confirm_clear_website_data)
            || std::mem::take(&mut self.pages.confirm_delete_task)
            || self.forge.confirm_close_issue.take().is_some()
            || self.review.confirm_drop_stash.take().is_some()
            || std::mem::take(&mut self.web.confirm_clear_data)
            || self.zoom.take().is_some()
            || self.composer.viewing_attached.take().is_some()
            || std::mem::take(&mut self.pages.telemetry_consent_open)
        {
            cx.notify();
        } else if let Some((key, text)) = self.pending_follow_up.take() {
            self.restore_follow_up(key, &text, window, cx);
            cx.notify();
        } else if escape_has_nested_dialog(contexts, self.pages.open) {
            return false;
        } else if self.palette.open {
            self.palette_back(window, cx);
        } else if self.renaming.is_some() {
            self.cancel_rename(window, cx);
        } else if self.telling.is_some() {
            self.cancel_tell(window, cx);
        } else if self.find.open && typing_in(&self.find.input, cx) {
            self.toggle_find(window, cx);
        } else if self.composer_has_escape_target(contexts, window, cx) {
            return false;
        } else if self.chosen.len() > 1 {
            self.chosen.clear();
            cx.notify();
        } else if typing_in(&self.pages.settings_search, cx)
            && !self.pages.settings_search.read(cx).value().is_empty()
        {
            self.pages
                .settings_search
                .update(cx, |i, cx| i.set_value("", window, cx));
            cx.notify();
        } else if self.pages.pairing_modal.is_some() {
            self.close_pairing_dialog(window, cx);
        } else if self.pages.open && self.pages.editing_keys.is_some() {
            self.pages.editing_keys = None;
            cx.notify();
        } else if self.pages.open && self.pages.editing_theme.is_some() {
            self.close_theme_editor(cx);
        } else if self.pages.open && self.tasks.draft.is_some() {
            self.tasks.draft = None;
            cx.notify();
        } else if self.pages.open {
            self.close_settings(window, cx);
        } else if self.terminal_shown() && self.drawer.writing.is_some() {
            self.close_script_form(window, cx);
        } else if self.find.open && self.page == Page::Thread {
            self.toggle_find(window, cx);
        } else if self.panes.whole && self.page == Page::Thread {
            self.panes.whole = false;
            cx.notify();
        } else if matches!(self.page, Page::Forge(_))
            && (self.forge.chosen.is_some() || self.forge.creating)
        {
            self.close_forge_item(cx);
        } else if self.page != Page::Thread {
            self.page = Page::Thread;
            cx.notify();
        } else if self.panes.left_over {
            self.panes.left_over = false;
            cx.notify();
        } else {
            let width = f32::from(window.viewport_size().width);
            let (_, _, _, right_shown, right_beside) = self.layout_columns(width);
            if right_shown && !right_beside {
                self.panes.right = false;
                cx.notify();
            } else if self.composer.noting.take().is_some()
                || self.composer.previewing_chip.take().is_some()
            {
                if self.has_writable_composer() {
                    window.focus(&self.composer.input.focus_handle(cx), cx);
                }
                cx.notify();
            } else if !contexts
                .iter()
                .any(|c| c.contains(crate::desk::runs::CONTEXT) || c.contains("Input"))
                && self.can_interrupt_current()
            {
                self.stop(cx);
            } else {
                return false;
            }
        }
        true
    }

    pub(crate) fn can_interrupt_current(&self) -> bool {
        self.session().is_some_and(|s| {
            !self.session_shut(s)
                && matches!(s.state, State::Working | State::Opening)
                && s.waiting().is_none()
                && s.eliciting().is_none()
        })
    }

    fn composer_has_escape_target(
        &self,
        contexts: &[gpui::KeyContext],
        window: &Window,
        cx: &gpui::App,
    ) -> bool {
        let editing_cur = self
            .composer
            .editing_queued
            .as_ref()
            .is_some_and(|(k, _)| Some(*k) == self.current);
        if editing_cur && contexts.iter().any(|c| c.contains("Input")) {
            return true;
        }
        if self.composer.noting.is_some() && self.composer.note.focus_handle(cx).is_focused(window)
        {
            return true;
        }
        self.composer.input.focus_handle(cx).is_focused(window)
            && (self.current_dictation().is_some()
                || self.active_offers(cx).is_some()
                || editing_cur
                || self.composer.noting.is_some()
                || self.composer.previewing_chip.is_some()
                || self.composer.held.is_some()
                || self.current.and_then(|k| self.suggestion(k, cx)).is_some()
                || self.can_interrupt_current())
    }

    /// Close the menu open; the keys its search had go back to the
    /// composer.
    pub(crate) fn close_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_popup_focus = self.menu_search.focus_handle(cx).is_focused(window)
            || self.composer.later_when.focus_handle(cx).is_focused(window);
        self.popup = Popup::Closed;
        self.menu_search
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.composer
            .later_when
            .update(cx, |i, cx| i.set_value("", window, cx));
        if had_popup_focus && self.has_writable_composer() {
            window.focus(&self.composer.input.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// While the composer offers something for the word being typed, ↑
    /// and ↓ choose among the offers and Return or Tab takes the one
    /// chosen: true when the key went to them.
    fn offer_keys(
        &mut self,
        k: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if k.modifiers.modified() || !self.composer.input.focus_handle(cx).is_focused(window) {
            return false;
        }
        let Some(count) = self
            .active_offers(cx)
            .map(|(_, o)| o.len())
            .filter(|n| *n > 0)
        else {
            return false;
        };
        match k.key.as_str() {
            "up" => self.composer.offer = (self.composer.offer + count - 1) % count,
            "down" => self.composer.offer = (self.composer.offer + 1) % count,
            "enter" | "tab" => self.take_offer(self.composer.offer.min(count - 1), window, cx),
            "escape" => self.composer.dismissed_offers = Some(self.offer_line(cx)),
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Open `tab` (redirecting `Usage` and `Workflows` shortcuts to their
    /// workspace pages; use `open_settings_tab` for the Settings modal itself).
    pub fn open_tab(
        &mut self,
        tab: crate::pages::Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if tab == crate::pages::Tab::Usage {
            self.open_page(Page::Usage, window, cx);
            return;
        }
        if tab == crate::pages::Tab::Workflows {
            self.open_page(Page::Workflows, window, cx);
            return;
        }
        self.open_settings_tab(tab, window, cx);
    }

    /// The settings open over the window at the tab `tab`, with nothing
    /// searched for and the keys in their search; what Sessions and Usage
    /// show is measured afresh.
    pub fn open_settings_tab(
        &mut self,
        tab: crate::pages::Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_settings_host(self.pages.on);
        self.pages.tab = tab;
        self.pages.agent = None;
        self.pages.scroll_gen = self.pages.scroll_gen.wrapping_add(1);
        self.pages.nav_scroll_to_active.set(true);
        self.pages
            .settings_search
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.tab_shown(tab, window, cx);
        if !self.pages.open {
            // Asked of the system as the dialog opens, not as it is drawn.
            self.browsers = crate::macos::browsers();
            // One dialog at a time: Escape closes the pairing dialog by
            // closing the topmost, which the settings would be.
            self.close_pairing_dialog(window, cx);
            self.pages.open = true;
            let desk = cx.entity();
            let shown = cx.new(|cx| Over::new(desk.clone(), Desk::settings_dialog, cx));
            window.open_dialog(cx, move |dialog, window, _| {
                let tall = crate::pages::settings_height(window);
                let desk = desk.clone();
                dialog
                    .w(px(crate::style::SETTINGS_DIALOG_WIDTH))
                    .h(tall)
                    .centered()
                    .p_0()
                    .border_0()
                    .rounded(px(0.))
                    .close_button(false)
                    .on_close(move |_, window, cx| {
                        desk.update(cx, |d, cx| d.settings_closed(window, cx));
                    })
                    // Its content, not its children: children go in the
                    // dialog's own scroll area, which, once they stand a
                    // pixel taller than it (its border), takes every wheel
                    // before the sidebar or the page inside can scroll.
                    .content({
                        let shown = shown.clone();
                        move |content, _, _| content.min_h_0().px_0().child(shown.clone())
                    })
            });
        }
        self.popup = Popup::Closed;
        window.focus(&self.pages.settings_search.focus_handle(cx), cx);
        cx.notify();
    }

    /// The settings open at the page of the agent `id` on `host`, its
    /// command of yours in its field and the CLI it drives asked its
    /// version.
    pub fn open_agent(
        &mut self,
        host: hub::Host,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = if self.is_read_only_host(host) {
            hub::Host::HERE
        } else {
            host
        };
        let set = self.settings_on(host);
        let c = set
            .commands
            .get(id)
            .or_else(|| set.custom_agents.get(id).map(|ca| &ca.command))
            .cloned()
            .unwrap_or_default();
        self.pages
            .command
            .update(cx, |i, cx| i.set_value(&c, window, cx));
        self.pages
            .model
            .update(cx, |i, cx| i.set_value("", window, cx));
        if let Some(cli) = self.here_on(host, id).and_then(|h| h.cli.clone()) {
            self.call(host, Call::CliVersion { cli });
        }
        self.settings_of(host, window, cx);
        self.pages.agent = Some(id.to_owned());
        self.pages.scroll_gen = self.pages.scroll_gen.wrapping_add(1);
        self.pages.nav_scroll_to_active.set(true);
    }

    /// What a tab shows, measured afresh as it is shown: Sessions and
    /// Usage, the themes, the hosts, sharing and the servers paired.
    pub(crate) fn tab_shown(
        &mut self,
        tab: crate::pages::Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on = self.pages.on;
        let page = format!("settings/{tab:?}").to_lowercase();
        self.call(
            hub::Host::HERE,
            Call::Telemetry(crate::telemetry::Ask::Opened(page)),
        );
        match tab {
            crate::pages::Tab::Telemetry => {
                let level = self
                    .settings_on(hub::Host::HERE)
                    .telemetry
                    .unwrap_or(crate::telemetry::Level::Off);
                self.pages.telemetry_level = level;
                self.pages.sent = Default::default();
            }
            crate::pages::Tab::Writing => {
                let w = self.settings_on(on).writer.clone();
                (self.pages.changes).update(cx, |i, cx| i.set_value(w.changes, window, cx));
                (self.pages.titles).update(cx, |i, cx| i.set_value(w.titles, window, cx));
                (self.pages.branches).update(cx, |i, cx| i.set_value(w.branches, window, cx));
                (self.pages.transcripts).update(cx, |i, cx| i.set_value(w.transcripts, window, cx));
                (self.pages.guides).update(cx, |i, cx| i.set_value(w.guides, window, cx));
            }
            crate::pages::Tab::Appearance => self.read_themes(cx),
            crate::pages::Tab::SourceControl => {
                self.pages.forges.clear();
                self.pages.hosts_editing = None;
                self.call(on, Call::Forges);
            }
            // Its fields hold what the machine (and project scope) shown has.
            crate::pages::Tab::Worktrees => self.sync_worktree_inputs(window, cx),
            crate::pages::Tab::Simulators => {
                self.pages.device_tools.clear();
                self.pages.device_list.clear();
                self.call(on, Call::Devices);
            }
            crate::pages::Tab::Projects => {
                self.pages.secret_providers.clear();
                self.pages.secret_refs.clear();
                self.pages.secrets_error = None;
                self.pages.proj_sent_secrets.clear();
                self.call(on, Call::Secrets);
            }
            crate::pages::Tab::Secrets => {
                self.pages.secret_providers.clear();
                self.pages.secret_refs.clear();
                self.pages.secrets_error = None;
                self.pages.secrets_adding = false;
                self.pages.secret_new_op = false;
                (self.pages.secret_new_name).update(cx, |i, cx| i.set_value("", window, cx));
                (self.pages.secret_new_val).update(cx, |i, cx| {
                    i.set_value("", window, cx);
                    i.set_masked(true, window, cx);
                });
                self.call(on, Call::Secrets);
            }
            crate::pages::Tab::Usage => {
                self.read_used();
            }
            crate::pages::Tab::Diagnostics => {
                self.pages.processes = Default::default();
                self.pages.troubles.clear();
                self.pages.tidied = None;
                self.diagnose(on);
                let otlp = self
                    .settings_on(on)
                    .otlp_endpoint
                    .clone()
                    .unwrap_or_default();
                (self.pages.otlp_input).update(cx, |i, cx| i.set_value(otlp, window, cx));
                // Whether its background service is installed.
                self.call(on, Call::Share(crate::share::Share::Look));
                // What u0 keeps, measured afresh on the server shown: what
                // another one kept is not shown meanwhile.
                self.pages.sizes = crate::tidy::StorageReport::default();
                self.measure();
            }
            crate::pages::Tab::Devices => {
                if self.edited_offline() {
                    self.pages.shared = None;
                }
                self.call(on, Call::Share(crate::share::Share::Look));
                self.read_servers();
            }
            crate::pages::Tab::Workflows => self.read_flows(window, cx),
            // Where a webhook task is called from, and the workflows it can start.
            crate::pages::Tab::Tasks => {
                if self.edited_offline() {
                    self.pages.shared = None;
                }
                self.call(on, Call::Share(crate::share::Share::Look));
                self.read_flows(window, cx);
            }
            crate::pages::Tab::Keybindings => self.reload_keys(cx),
            _ => {}
        }
    }

    /// Read `keybindings.json` again and rebind keys when it reads.
    pub(crate) fn reload_keys(&mut self, cx: &mut Context<Self>) {
        let (yours, refused) = crate::keys::yours(&self.home);
        if refused.is_none() {
            cx.clear_key_bindings();
            crate::keys::bind(cx, &yours, &self.settings.snapshots);
            self.keys_yours = yours;
        }
        self.keys_refused = refused;
    }

    /// Switch the server the settings dialog's per-machine pages act on,
    /// clamping read-only servers to `Host::HERE` and clearing per-server
    /// snapshots whenever `self.pages.on` changes.
    pub(crate) fn set_settings_host(&mut self, host: hub::Host) {
        let host = if self.is_read_only_host(host) {
            hub::Host::HERE
        } else {
            host
        };
        if self.pages.on == host {
            return;
        }
        self.pages.on = host;
        self.pages.agent = None;
        self.pages.project = None;
        self.pages.scope = None;
        self.pages.shared = None;
        self.pages.offered = None;
        self.pages.route = None;
        self.pages.recently_approved = None;
        self.pages.forges.clear();
        self.pages.hosts_editing = None;
        self.pages.secret_providers.clear();
        self.pages.secret_refs.clear();
        self.pages.secrets_error = None;
        self.pages.secrets_adding = false;
        self.pages.proj_sent_secrets.clear();
        self.pages.sizes = crate::tidy::StorageReport::default();
        self.pages.tidied = None;
        self.pages.processes = Default::default();
        self.pages.troubles.clear();
        self.pages.device_tools.clear();
        self.pages.device_list.clear();
        self.pages.worktrees_missing = None;
        self.pages.confirm_remove_project = None;
        self.pages.proj_adding_action = false;
        self.pages.show_add_custom_agent = false;
        self.pages.show_add_instance = false;
        self.pages.agent_show_add_account = false;
        self.pages.agent_signing_in = None;
        self.pages.workflows_expanded.clear();
        self.flows.host = None;
        self.flows.list.clear();
        self.flows.runs = Ok(Vec::new());
        self.flows.row_inputs.clear();
        self.flows.selected = None;
        self.flows.selected_run = None;
        self.flows.full_log = None;
        self.tasks.draft = None;
        self.pages.confirm_delete_task = false;
    }

    /// Reload any open settings tab or standalone `Workflows` page after an
    /// indirect `set_settings_host(Host::HERE)` reset.
    pub(crate) fn reload_after_host_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pages.open {
            self.tab_shown(self.pages.tab, window, cx);
        }
        if self.welcome_shown() {
            self.set_settings_host(hub::Host::HERE);
            if self.pages.shared.is_none() {
                self.call(hub::Host::HERE, Call::Share(crate::share::Share::Look));
            }
        }
        if self.page == Page::Workflows && self.flows.host != Some(self.flows_host()) {
            self.read_flows(window, cx);
        }
    }

    /// Sync the text inputs on `Settings › Worktrees` for `self.pages.on`
    /// and `self.pages.scope`.
    pub(crate) fn sync_worktree_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = self.pages.on;
        let shown = self.pages.scope.as_ref().map_or_else(
            || self.settings_on(on).clone(),
            |p| self.settings_on(on).of_at(p),
        );
        let (copy, tpl) = (shown.copy_untracked, shown.branch_template);
        let wt_loc = Desk::shown(&self.worktree_folders(on)[0]);
        (self.pages.copy_untracked).update(cx, |i, cx| i.set_value(copy, window, cx));
        (self.pages.branch_template_input).update(cx, |i, cx| i.set_value(tpl, window, cx));
        (self.pages.worktree_dir_input).update(cx, |i, cx| i.set_value(wt_loc, window, cx));
        self.check_worktrees_dir();
    }

    /// Check off the render thread whether a custom `worktrees` path on
    /// `Host::HERE` exists on disk.
    pub(crate) fn check_worktrees_dir(&mut self) {
        self.pages.worktrees_missing = None;
        if self.pages.on == hub::Host::HERE
            && let Some(path) = self.edited().worktrees.clone()
        {
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let exists = path.exists();
                let _ = tx.send(hub::Msg::FolderChecked(path, exists));
            });
        }
    }

    /// Open the settings on the server `host`'s own: its agents first.
    pub fn settings_of(&mut self, host: hub::Host, window: &mut Window, cx: &mut Context<Self>) {
        self.set_settings_host(host);
        self.open_tab(crate::pages::Tab::Agents, window, cx);
    }

    /// Close the settings; the keys go back to the composer.
    pub(crate) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pages.open {
            window.close_dialog(cx);
        }
        self.settings_closed(window, cx);
    }

    /// The settings' dialog has gone, closed here or by a click beside it.
    fn settings_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pages.open = false;
        self.pages.editing_keys = None;
        self.pages.editing_theme = None;
        self.tasks.draft = None;
        self.pages.confirm_reset_keys = false;
        self.pages.confirm_clear_website_data = false;
        self.pages.confirm_delete_task = false;
        if self.welcome_shown() {
            self.set_settings_host(hub::Host::HERE);
            if self.pages.shared.is_none() {
                self.call(hub::Host::HERE, Call::Share(crate::share::Share::Look));
            }
        }
        if self.page == Page::Workflows && self.flows.host != Some(self.flows_host()) {
            self.read_flows(window, cx);
        }
        if self.has_writable_composer() {
            window.focus(&self.composer.input.focus_handle(cx), cx);
        }
        cx.notify();
    }

    pub fn open_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        match &page {
            Page::Usage => {
                self.pages.usage_host = None;
                self.call(
                    hub::Host::HERE,
                    Call::Telemetry(crate::telemetry::Ask::Opened("usage".into())),
                );
                self.read_used();
            }
            Page::Workflows => {
                self.call(
                    hub::Host::HERE,
                    Call::Telemetry(crate::telemetry::Ask::Opened("workflows".into())),
                );
                self.read_flows(window, cx);
            }
            _ => {}
        }
        self.page = page;
        self.popup = Popup::Closed;
        self.close_settings(window, cx);
        cx.notify();
    }

    /// How wide the sidebar is now.
    pub fn left_width(&self) -> f32 {
        (self.settings.left as f32).max(LEFT_LEAST)
    }

    /// The sidebar's edge dragged to `x`: its width, leaving the middle
    /// t3code's least; dragged to under a quarter of its least, hidden.
    fn drag_left(&mut self, x: f32, window: &Window, cx: &mut Context<Self>) {
        if x < LEFT_LEAST / 4. {
            if !self.setting_locked_on(hub::Host::HERE, &["sidebar_hidden"]) {
                self.settings.sidebar_hidden = true;
            }
        } else {
            if !self.setting_locked_on(hub::Host::HERE, &["left"]) {
                let most = f32::from(window.viewport_size().width) - MIDDLE_LEAST;
                self.settings.left = x.clamp(LEFT_LEAST, most.max(LEFT_LEAST)) as u32;
            }
            if !self.setting_locked_on(hub::Host::HERE, &["sidebar_hidden"]) {
                self.settings.sidebar_hidden = false;
            }
        }
        cx.notify();
    }

    /// How wide the right column stands: as you dragged it, whatever its
    /// tab shows.
    pub fn right_width(&self) -> f32 {
        (self.settings.right as f32).max(RIGHT_LEAST)
    }

    /// The right column's edge dragged to `x`: its width, leaving the
    /// session column its least.
    fn drag_right(&mut self, x: f32, window: &Window, cx: &mut Context<Self>) {
        if self.setting_locked_on(hub::Host::HERE, &["right"]) {
            return;
        }
        let width = f32::from(window.viewport_size().width);
        let most = (width - THREAD_LEAST).max(RIGHT_LEAST);
        self.settings.right = (width - x).clamp(RIGHT_LEAST, most) as u32;
        cx.notify();
    }

    pub fn home_path() -> Option<PathBuf> {
        std::env::var_os("HOME").map(PathBuf::from)
    }

    /// A path as a person writes it.
    pub fn shown(path: &Path) -> String {
        crate::ui::short_path(path, Self::home_path().as_deref())
    }
}

impl Render for Desk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(line) = self.composer.pending_line.take() {
            self.put_line(&line, window, cx);
        }
        if let Some((session, dictated)) = self.composer.pending_dictated.take() {
            self.deliver_dictated(session, &dictated, window, cx);
        }
        self.behind = !window.is_window_active();
        self.sync_seen_sessions();
        if std::mem::take(&mut self.review.pending_clear_message) {
            self.review
                .message
                .update(cx, |m, cx| m.set_value("", window, cx));
        }
        // Speech recognition ready for the composer's speech button.
        self.speech(window, cx);
        if self.draft_due().is_some() {
            let desk = cx.entity();
            window.defer(cx, move |window, cx| {
                desk.update(cx, |d, cx| d.onto_draft(window, cx));
            });
        }
        let want_light = match self.settings.look {
            settings::Look::Dark => false,
            settings::Look::Light => true,
            settings::Look::System => matches!(
                window.appearance(),
                gpui::WindowAppearance::Light | gpui::WindowAppearance::VibrantLight
            ),
        };
        if theme::is_light() != want_light {
            window.defer(cx, move |_, cx| theme::set_light(want_light, cx));
        }
        // The whole window as large as it is set, once this frame is drawn:
        // a zoom changes the size everything is laid out in.
        let zoom = f32::from(self.settings.scale.clamp(
            settings::SCALES[0],
            settings::SCALES[settings::SCALES.len() - 1],
        )) / 100.;
        if (window.zoom() - zoom).abs() > f32::EPSILON {
            // Outside the desk's update: a zoom tells the window's bounds
            // observers, the desk among them.
            window.defer(cx, move |window, cx| {
                window.set_zoom(zoom, cx);
                // macOS draws the lights at their own size in physical points:
                // center them vertically in the zoomed 38*zoom top bar.
                #[cfg(target_os = "macos")]
                window.set_traffic_light_position(gpui::point(
                    gpui::px(crate::style::TRAFFIC_LIGHT_START),
                    gpui::px(crate::style::TRAFFIC_LIGHT_OFFSET_Y * zoom - 6.),
                ));
            });
        }
        // The window behind the grounds: blurred where glass is on.
        if self.glassed != theme::glass() {
            self.glassed = theme::glass();
            window.set_background_appearance(if self.glassed {
                gpui::WindowBackgroundAppearance::Blurred
            } else {
                gpui::WindowBackgroundAppearance::Opaque
            });
        }
        let wanted_title = match (&self.page, self.session()) {
            (Page::Thread, Some(s)) if !s.items.is_empty() || s.meta.renamed => {
                let status_suffix = if self.settings.title_status {
                    if lists::needs_you_why(s).is_some() {
                        Some(crate::tr("Needs you"))
                    } else if matches!(
                        s.state,
                        crate::session::State::Working | crate::session::State::Opening
                    ) {
                        Some(crate::tr("Working"))
                    } else if matches!(s.state, crate::session::State::Broken(_))
                        || matches!(
                            lists::status(s),
                            Some(lists::Status::Failed | lists::Status::Limited)
                        )
                    {
                        Some(crate::tr("Failed"))
                    } else if s.meta.flags.settled.is_some()
                        || lists::status(s) == Some(lists::Status::Done)
                    {
                        Some(crate::tr("Done"))
                    } else {
                        None
                    }
                } else {
                    None
                };
                match status_suffix {
                    Some(st) => format!("u0 — {} · {st}", s.shown_title()),
                    None => format!("u0 — {}", s.shown_title()),
                }
            }
            _ => String::from("u0"),
        };
        if self.window_title != wanted_title {
            self.window_title.clone_from(&wanted_title);
            window.set_window_title(&wanted_title);
        }
        self.sync_lines(cx);
        self.sync_diff(cx);
        self.sync_files(cx);
        if self.viewer.shown.is_some()
            && let Some((jump_path, _)) = self.palette.pending_jump.clone()
            && self.viewer.path.as_ref() == Some(&jump_path)
        {
            let desk_jump = cx.entity();
            window.defer(cx, move |window, cx| {
                desk_jump.update(cx, |d, cx| d.apply_pending_jump(&jump_path, window, cx));
            });
        }
        self.read_projects();
        self.sync_side(window, cx);
        // ⌘ let go where the desk did not hear it (over a dialog): the
        // sessions' numbers go.
        if self.numbers_shown && !window.modifiers().platform {
            self.numbers_shown = false;
            self.command_down = None;
        }
        self.show_notices(window, cx);
        let faces = fonts::faces(cx).clone();
        let lights = lights_room(window);
        if self.welcome_shown() {
            #[cfg(target_os = "macos")]
            self.sync_web(false, window, cx);
            return fonts::with_fallbacks(div())
                .relative()
                .flex()
                .size_full()
                .bg(theme::bg())
                .font_family(faces.ui.clone())
                .text_size(px(crate::style::text_size()))
                .text_color(theme::text())
                .child(self.welcome_view(&faces, lights, cx))
                .children(self.telemetry_consent_overlay(window, cx))
                .children(self.pairing_dialog_overlay(window, cx))
                .children(self.notices_overlay(window, cx));
        }
        let width = f32::from(window.viewport_size().width);
        let thread_page = self.page == Page::Thread && self.session().is_some();
        let whole = self.panes.whole && thread_page;
        let review_whole = whole && self.surface() == Some(Surface::Diff);
        // The session column keeps its least (480), at any size or zoom: a
        // column beside it that would leave it less lies over it instead, the
        // right one first (`WindowSizes`).
        let (left, left_beside, left_over, right_shown, right_beside) = self.layout_columns(width);
        // The webview of a Preview tab is shown only while the column it is
        // in is drawn, before anything is laid out over it.
        #[cfg(target_os = "macos")]
        self.sync_web(thread_page && (whole || right_shown), window, cx);
        if left_beside && self.panes.left_over {
            self.panes.left_over = false;
        }
        let left_shown = left_beside || left_over;
        self.left_shown = left_shown;
        self.right_over = right_shown && !right_beside && !whole;
        let rail_room = if right_shown && self.split.is_some() {
            40.
        } else {
            0.
        };
        let pane = width
            - if left_beside { left } else { 0. }
            - if right_beside {
                self.right_width() + rail_room
            } else {
                0.
            };
        self.column = gpui::Bounds::new(
            gpui::point(px(if left_beside { left } else { 0. }), px(0.)),
            gpui::size(px(pane), window.viewport_size().height),
        );
        let cell = crate::thread::drawer::grid(window, &faces, self.settings.terminal_size);
        let split_middle = (self.page == Page::Thread && !whole)
            .then(|| {
                self.split_middle(
                    &faces,
                    lights,
                    left_beside,
                    pane,
                    right_beside,
                    right_shown,
                    cell,
                    window,
                    cx,
                )
            })
            .flatten();
        let mut right = match &self.page {
            Page::Thread if whole => Some(self.aside(&faces, cell, cx).flex_1()),
            Page::Thread if right_beside => {
                Some(self.aside(&faces, cell, cx).w(px(self.right_width())))
            }
            Page::Thread if right_shown => Some(over_right(
                self.aside(&faces, cell, cx)
                    .w(px(self.right_width().min(width - 48.))),
            )),
            _ => None,
        };
        let mut split_rail = (self.page == Page::Thread && right_beside)
            .then(|| self.split_rail(cx))
            .flatten();
        let over_left_w = if left_over { left.min(width - 48.) } else { 0. };
        let middle = match split_middle {
            // A split's panes keep bars of their own: the column beside
            // them runs the window's height (`SplitSideChat`).
            Some(split_div) => (!whole).then_some(split_div),
            // The review has its own bar (`ReviewCommit`).
            None if review_whole => None,
            // The top bar spans the thread and the column, both under it
            // (`Main`).
            None => {
                let thread = (!whole).then(|| {
                    let middle = div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        // Nothing in it paints over the columns beside it.
                        .overflow_hidden()
                        .children(self.thread_banners(&faces, cx));
                    match self.page.clone() {
                        Page::Thread => {
                            let column = self.settings.width.column(pane);
                            middle
                                .children(self.guest_thread_header(&faces, column))
                                .child(self.thread(&faces, column, window, cx))
                                .child(self.composer(&faces, column, window, cx))
                                .children(self.drawer(&faces, cell, window, cx))
                        }
                        Page::Forge(_) => middle.child(self.forge_page(&faces, cx)),
                        Page::Workflows => middle.child(self.workflows_page(window, cx)),
                        Page::Usage => middle.child(self.usage_page(false, "", cx)),
                    }
                });
                Some(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .overflow_hidden()
                        // Your picture, faint under the thread and what is
                        // beside it.
                        .children(self.settings.backdrop.clone().map(|path| {
                            gpui::img(path)
                                .absolute()
                                .size_full()
                                .object_fit(gpui::ObjectFit::Cover)
                                .opacity(0.16)
                        }))
                        .child(self.topbar(
                            &faces,
                            lights,
                            left_shown,
                            over_left_w,
                            pane - over_left_w,
                            window,
                            cx,
                        ))
                        .child(
                            div()
                                .relative()
                                .flex()
                                .flex_1()
                                .min_h(px(0.))
                                .children(thread)
                                .children(right.take())
                                .children(split_rail.take()),
                        ),
                )
            }
        };
        fonts::with_fallbacks(div())
            .relative()
            .flex()
            .size_full()
            // A column's edge dragged: its width follows, and is kept once
            // let go.
            .on_drag_move(cx.listener(
                |this, e: &gpui::DragMoveEvent<crate::sidebar::LeftEdge>, window, cx| {
                    this.drag_left(f32::from(e.event.position.x), window, cx);
                },
            ))
            .on_drop(cx.listener(|this, _: &crate::sidebar::LeftEdge, _, _| {
                this.save_settings();
            }))
            .on_drag_move(cx.listener(
                |this, e: &gpui::DragMoveEvent<crate::aside::RightEdge>, window, cx| {
                    this.drag_right(f32::from(e.event.position.x), window, cx);
                },
            ))
            .on_drop(cx.listener(|this, _: &crate::aside::RightEdge, _, _| {
                this.save_settings();
            }))
            // The dictation key let go, which ends talking while it is held.
            .on_key_up(cx.listener(|this, e: &gpui::KeyUpEvent, _, cx| {
                let key = crate::keys::keys_of(cx, "dictate");
                if key.last().is_some_and(|k| k.key == e.keystroke.key) {
                    this.dictate_key_up(cx);
                }
            }))
            .on_modifiers_changed(cx.listener(|this, e: &gpui::ModifiersChangedEvent, _, cx| {
                let m = e.modifiers;
                this.command_held(m.platform && !m.shift && !m.alt && !m.control, cx);
            }))
            // A swipe between pages, or a mouse's back and forward
            // buttons: back and ahead through the sessions seen.
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.step_trail(false, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(gpui::NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| this.step_trail(true, window, cx)),
            )
            .bg(theme::bg())
            .font_family(faces.ui.clone())
            .text_size(px(crate::style::text_size()))
            .text_color(theme::text())
            .when(left_beside, |d| {
                d.child(self.sidebar(&faces, lights, left, window, cx))
            })
            .children(middle)
            .children(right)
            .children(split_rail)
            .when(left_over, |d| {
                d.child(over_left(self.sidebar(
                    &faces,
                    lights,
                    left.min(width - 48.),
                    window,
                    cx,
                )))
            })
            // Hidden, the sidebar is dragged back out from the left edge.
            .when(!left_shown && !review_whole, |d| {
                use gpui::component::resizable::{HandleEdge, resize_handle};
                d.child(
                    resize_handle::<crate::sidebar::LeftEdge, crate::sidebar::LeftEdge>(
                        "left-show",
                        gpui::Axis::Horizontal,
                    )
                    .inside(HandleEdge::Leading)
                    .on_drag(crate::sidebar::LeftEdge, |edge, _, _, cx| {
                        cx.new(|_| edge.clone())
                    }),
                )
            })
            .children(self.zoomed(&faces, window, cx))
            .children(self.attached_image_dialog(cx))
            .when(!self.pages.open, |d| {
                d.children(self.thread_dialog_overlay(window, cx))
                    .children(self.remove_project_dialog_overlay(cx))
            })
            .children(self.pairing_dialog_overlay(window, cx))
            .children(self.telemetry_consent_overlay(window, cx))
            .children(self.follow_up_dialog_overlay(cx))
            .children(self.push_confirm_dialog_overlay(cx))
            .when(!self.pages.open, |d| {
                d.children(self.confirming_dialog_overlay(cx))
            })
            .children(self.about_replace_dialog_overlay(cx))
            .children(self.link_prompt_dialog_overlay(cx))
            .children(self.palette_overlay(window, cx))
            .children(self.notices_overlay(window, cx))
            .when(self.snapshot_flash, |d| {
                d.child(div().absolute().inset_0().bg(gpui::white().opacity(0.32)))
            })
    }
}

impl Desk {
    fn restore_follow_up(
        &mut self,
        key: u64,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.current == Some(key) {
            self.put_line(text, window, cx);
        } else if let Some(s) = self.sessions.at_mut(key) {
            text.clone_into(&mut s.meta.unsent);
            self.save_index();
        }
    }

    fn follow_up_dialog_overlay(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use u0ui::components::{Dialog, DialogSize};
        let (key, text) = self.pending_follow_up.clone()?;
        let (desk_open, desk_steer, desk_queue) = (cx.entity(), cx.entity(), cx.entity());
        let cancel_text = text.clone();
        let steer_text = text.clone();
        let queue_text = text;
        Some(
            Dialog::new("ask-follow-up-dialog")
                .open(true)
                .size(DialogSize::Sm)
                .title(crate::tr("Send while this turn is running?"))
                .close_label(crate::tr("Close"))
                .secondary_text(crate::tr("Queue after turn"))
                .primary_text(crate::tr("Steer now"))
                .on_open_change(move |open, window, cx| {
                    if !open {
                        let restore = cancel_text.clone();
                        desk_open.update(cx, |this, cx| {
                            if let Some((k, _)) = this.pending_follow_up.take() {
                                this.restore_follow_up(k, &restore, window, cx);
                            }
                            cx.notify();
                        });
                    }
                })
                .on_secondary(move |_, cx| {
                    let msg = queue_text.clone();
                    desk_queue.update(cx, |this, cx| {
                        this.pending_follow_up = None;
                        this.follow_up_with(key, &msg, false, true, cx);
                    });
                })
                .on_primary(move |_, cx| {
                    let msg = steer_text.clone();
                    desk_steer.update(cx, |this, cx| {
                        this.pending_follow_up = None;
                        this.follow_up_with(key, &msg, true, true, cx);
                    });
                })
                .child(
                    div()
                        .text_color(theme::text2())
                        .child(crate::tr(
                            "Choose whether to steer the running turn now or queue this message for when it finishes.",
                        )),
                )
                .into_any_element(),
        )
    }

    fn push_confirm_dialog_overlay(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use u0ui::components::alert_dialog::AlertDialog;
        let (key, action) = self.pending_push.clone()?;
        let branch = self
            .sessions
            .at(key)
            .and_then(|s| s.branch.as_deref())
            .unwrap_or("HEAD");
        let desc = crate::tr_with("Pushes %{branch} to origin.", &[("branch", &branch)]);
        let (desk_open, desk_act) = (cx.entity(), cx.entity());
        Some(
            AlertDialog::new("ask-before-push-dialog")
                .open(true)
                .danger(false)
                .title(crate::tr("Push branch to origin?"))
                .description(desc)
                .action_text(crate::tr("Push"))
                .cancel_text(crate::tr("Cancel"))
                .close_label(crate::tr("Close"))
                .on_open_change(move |open, _, cx| {
                    if !open {
                        desk_open.update(cx, |this, cx| {
                            this.pending_push = None;
                            cx.notify();
                        });
                    }
                })
                .on_action(move |window, cx| {
                    let next = action.clone();
                    desk_act.update(cx, |this, cx| {
                        this.pending_push = None;
                        this.run_git_in(key, next, Some(window), cx);
                    });
                })
                .into_any_element(),
        )
    }

    pub(crate) fn confirming_dialog_overlay(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        use u0ui::components::alert_dialog::AlertDialog;
        let (title, what, keys) = self.confirming.clone()?;
        let (label, about, danger) = match what {
            lists::Undone::Unpin => ("Unpin", "It goes back among its project's threads.", false),
            lists::Undone::Archive => ("Archive", "It is hidden until you restore it.", false),
            _ => (
                "Delete",
                "This permanently clears conversation history for this thread.",
                true,
            ),
        };
        let (desk_open, desk_act) = (cx.entity(), cx.entity());
        Some(
            AlertDialog::new("confirm-thread-action-dialog")
                .open(true)
                .danger(danger)
                .title(title)
                .description(crate::tr(about))
                .action_text(crate::tr(label))
                .cancel_text(crate::tr("Cancel"))
                .close_label(crate::tr("Close"))
                .on_open_change(move |open, _, cx| {
                    if !open {
                        desk_open.update(cx, |this, cx| {
                            this.confirming = None;
                            cx.notify();
                        });
                    }
                })
                .on_action(move |_, cx| {
                    let keys = keys.clone();
                    desk_act.update(cx, |this, cx| {
                        this.confirming = None;
                        this.undoable(what, &keys, cx);
                    });
                })
                .into_any_element(),
        )
    }

    fn about_replace_dialog_overlay(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use u0ui::components::alert_dialog::AlertDialog;
        let (key, p, agent, fill) = self.pages.pending_about.clone()?;
        let (desk_open, desk_act) = (cx.entity(), cx.entity());
        Some(
            AlertDialog::new("replace-draft-about-dialog")
                .open(true)
                .danger(false)
                .title(crate::tr("Replace what you were writing?"))
                .description(crate::tr(
                    "This project's new thread already holds what you were writing.",
                ))
                .action_text(crate::tr("Replace"))
                .cancel_text(crate::tr("Cancel"))
                .close_label(crate::tr("Close"))
                .on_open_change(move |open, _, cx| {
                    if !open {
                        desk_open.update(cx, |this, cx| {
                            this.pages.pending_about = None;
                            cx.notify();
                        });
                    }
                })
                .on_action(move |window, cx| {
                    let (p, agent, fill) = (p.clone(), agent.clone(), fill.clone());
                    desk_act.update(cx, |d, cx| {
                        d.pages.pending_about = None;
                        if d.draft_in(&p) != Some(key) || d.current != Some(key) {
                            cx.notify();
                            return;
                        }
                        d.clear_draft(key, window, cx);
                        d.open_draft(&p, agent.as_deref(), window, cx);
                        if d.current == Some(key) {
                            fill(d, window, cx);
                        }
                        cx.notify();
                    });
                })
                .into_any_element(),
        )
    }

    fn link_prompt_dialog_overlay(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use u0ui::components::alert_dialog::AlertDialog;
        let (key, prompt) = self.pages.pending_link_prompt.clone()?;
        let (desk_open, desk_act) = (cx.entity(), cx.entity());
        Some(
            AlertDialog::new("replace-link-prompt-dialog")
                .open(true)
                .danger(false)
                .title(crate::tr("Replace what you were writing?"))
                .description(crate::tr("A link brought a prompt for this thread."))
                .action_text(crate::tr("Replace"))
                .cancel_text(crate::tr("Cancel"))
                .close_label(crate::tr("Close"))
                .on_open_change(move |open, _, cx| {
                    if !open {
                        desk_open.update(cx, |this, cx| {
                            this.pages.pending_link_prompt = None;
                            cx.notify();
                        });
                    }
                })
                .on_action(move |window, cx| {
                    let prompt = prompt.clone();
                    desk_act.update(cx, |d, cx| {
                        d.pages.pending_link_prompt = None;
                        if d.current != Some(key)
                            || d.sessions.at(key).is_none_or(|s| d.session_shut(s))
                        {
                            cx.notify();
                            return;
                        }
                        d.composer.draft.attached.clear();
                        d.composer.draft.mentions.clear();
                        d.composer.noting = None;
                        d.composer.previewing_chip = None;
                        d.composer.viewing_attached = None;
                        d.write_prompt(Some(prompt), window, cx);
                        cx.notify();
                    });
                })
                .into_any_element(),
        )
    }

    /// Open a file the agent named (`src/a.rs`, `/x/y.rs:12`), from the
    /// folder of the session on screen, in your editor.
    pub fn open_named(&self, named: &str) {
        self.open_named_in(self.current, named);
    }

    /// Open a file named inside `session` (or the active session when `None`)
    /// in your editor.
    pub fn open_named_in(&self, session: Option<u64>, named: &str) {
        let (path, line) = (
            self.full_path_in(session, named),
            line_of(named).map(str::to_owned),
        );
        hub::edit(
            path,
            line,
            self.settings.editor.clone(),
            None,
            self.tx.clone(),
        );
    }

    /// Where the file `named` (`src/a.rs`, `a.rs:12`) is: from the folder
    /// of the session on screen, where it is not whole.
    pub fn full_path(&self, named: &str) -> PathBuf {
        self.full_path_in(self.current, named)
    }

    /// Where the file `named` is relative to `session` (or the active forge
    /// repository / active session when `None`).
    pub fn full_path_in(&self, session: Option<u64>, named: &str) -> PathBuf {
        let name = named.split(':').next().unwrap_or(named);
        let path = Path::new(name);
        if !path.is_relative() {
            return path.to_path_buf();
        }
        if let Some(sk) = session
            && let Some(s) = self.sessions.at(sk)
        {
            return s.meta.folder.join(path);
        }
        if matches!(self.page, Page::Forge(_))
            && let Some(place) = &self.forge.folder
        {
            return place.folder.join(path);
        }
        match self.session() {
            Some(s) => s.meta.folder.join(path),
            None => self
                .chosen_project()
                .filter(|p| p.host == hub::Host::HERE)
                .map_or_else(|| path.to_path_buf(), |p| p.folder.join(path)),
        }
    }

    /// Set the keys of the action `name` in your keybindings.json as
    /// `keys` says, off the window's thread.
    pub fn set_keys(&self, name: &'static str, keys: crate::keys::Keys) {
        let change = move |home: &std::path::Path| crate::keys::set_yours(home, name, keys);
        hub::set_keys(self.home.clone(), change, self.tx.clone());
    }

    /// Every action's keys u0's again, off the window's thread.
    pub fn forget_keys(&self) {
        hub::set_keys(
            self.home.clone(),
            crate::keys::forget_yours,
            self.tx.clone(),
        );
    }

    /// Write `text` to `path` whole, off the window's thread, and say so.
    pub fn write(&self, path: PathBuf, text: String) {
        hub::write(path, text, self.tx.clone());
    }

    /// Put the `u0` command where your shell finds it, off the
    /// window's thread (`hub::install_command`).
    pub fn install_command(&self) {
        hub::install_command(self.tx.clone());
    }

    /// Open `path` in your editor, off the window's thread (`hub::edit`).
    pub fn edit(&self, path: PathBuf, start: Option<&'static [u8]>) {
        hub::edit(
            path,
            None,
            self.settings.editor.clone(),
            start,
            self.tx.clone(),
        );
    }
}

/// The line (`12`, `12-20`, or `12:5` with its column) a file named as a
/// compiler or quick-open writes it (`src/a.rs:12:5:`, `src/a.rs:12-20`),
/// where it says one.
fn line_of(named: &str) -> Option<&str> {
    let (_, at) = named.split_once(':')?;
    let at = at.trim_end_matches(':');
    if at.is_empty() {
        return None;
    }
    if let Some((start, end)) = at.split_once('-') {
        return (start.parse::<u32>().is_ok() && end.parse::<u32>().is_ok()).then_some(start);
    }
    (!at.is_empty() && at.split(':').all(|n| n.parse::<u32>().is_ok())).then_some(at)
}

#[cfg(test)]
mod line_of_tests {
    use super::line_of;

    #[test]
    fn line_of_parses_line_column_and_range() {
        assert_eq!(line_of("src/a.rs:42"), Some("42"));
        assert_eq!(line_of("src/a.rs:42-60"), Some("42"));
        assert_eq!(line_of("src/a.rs:12:5:"), Some("12:5"));
        assert_eq!(line_of("src/a.rs"), None);
        assert_eq!(line_of("src/a.rs:foo"), None);
    }
}

/// Pure layout rule (`WindowSizes`): the thread never gets narrower than
/// `THREAD_LEAST` (`480`); side columns that do not fit beside it either fold
/// away (`docked`, until opened with ⌘B as `left_over`) or lie over it
/// (`right`).
fn columns_for(
    width: f32,
    left: f32,
    right: f32,
    docked: bool,
    panes: Panes,
    thread_page: bool,
) -> (bool, bool, bool, bool) {
    let fits_left = width - left >= THREAD_LEAST;
    let left_beside = docked && fits_left;
    let left_over = panes.left_over && !fits_left;
    let right_shown = panes.right && thread_page && !panes.whole;
    let right_beside =
        right_shown && width - if left_beside { left } else { 0. } - right >= THREAD_LEAST;
    (left_beside, left_over, right_shown, right_beside)
}

/// The sidebar opened over the thread when the window has no room beside it.
fn over_left(column: gpui::Div) -> gpui::Div {
    column
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .bg(u0ui::theme::color(u0ui::tokens::ColorRole::Layer01))
        .border_r_1()
        .border_color(theme::border())
        .shadow_lg()
}

/// The right column opened over the thread, under the top bar it shares
/// (`WindowSizes` `.wsb-over`: its shadow, no edge), leaving the bar's
/// layout controls free.
fn over_right(column: gpui::Div) -> gpui::Div {
    column
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .bg(u0ui::theme::color(u0ui::tokens::ColorRole::Layer01))
        .border_l_0()
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.3),
            offset: gpui::point(px(-2.), px(0.)),
            blur_radius: px(6.),
            spread_radius: px(0.),
            inset: false,
        }])
}

/// The editors u0 can open a file in, by their command, and their
/// names.
pub const EDITORS: [(&str, &str); 4] = [
    ("cursor", "Cursor"),
    ("code", "VS Code"),
    ("zed", "Zed"),
    ("subl", "Sublime Text"),
];

/// Set what the settings say where it is read as the window is drawn,
/// not from the settings: as u0 starts and as they change.
fn mirror(settings: &settings::Settings, cx: &mut gpui::App) {
    u0ui::density::set_density(
        cx,
        match settings.density {
            settings::Density::Comfortable => u0ui::density::Density::Comfortable,
            settings::Density::Compact => u0ui::density::Density::Compact,
        },
    );
    theme::set_blue_orange(settings.blue_orange);
    crate::figures::set_math(settings.math);
    crate::figures::set_diagram_width(settings.diagram_width);
    crate::style::set_sizes(settings.text_size, settings.code_size);
    crate::i18n::set(settings.language.as_deref());
    theme::set_contrast(settings.contrast);
    theme::set_glass(settings.glass);
    theme::set_glass_opacity(settings.glass_opacity);
    u0ui::motion::set_reduced_motion(
        cx,
        if !settings.panel_animations || settings.motion == settings::Motion::Reduce {
            u0ui::motion::ReducedMotion::Reduce
        } else {
            match settings.motion {
                settings::Motion::System => u0ui::motion::ReducedMotion::System,
                settings::Motion::Reduce => u0ui::motion::ReducedMotion::Reduce,
                settings::Motion::Full => u0ui::motion::ReducedMotion::Allow,
            }
        },
    );
    theme::set_themes(settings.theme_dark.clone(), settings.theme_light.clone());
    fonts::set_faces(
        cx,
        settings.ui_font,
        settings.mono,
        settings.separate_fonts,
        settings.prompt_font,
        settings.terminal_font,
    );
    theme::kit(cx);
}

#[cfg(test)]
mod tests {
    use super::{Panes, columns_for, line_of};

    #[test]
    fn a_file_named_with_its_line_opens_at_that_line() {
        assert_eq!(line_of("src/main.rs:12:5:"), Some("12:5"));
        assert_eq!(line_of("/x/a.rs:40"), Some("40"));
        assert_eq!(line_of("src/main.rs"), None);
        assert_eq!(line_of("a.rs:warning"), None);
    }

    #[test]
    fn thread_keeps_its_480_minimum_at_800x520_and_200_percent_zoom() {
        let base = Panes {
            left_over: false,
            right: false,
            whole: false,
        };
        // 800×520, right closed: 256 + 544 (>= 480) -> sidebar stays beside.
        assert_eq!(
            columns_for(800., 256., 400., true, base, true),
            (true, false, false, false)
        );
        // 800×520, right open: 256 + 400 leaves 144 (< 480) -> right overlays.
        let with_right = Panes {
            right: true,
            ..base
        };
        assert_eq!(
            columns_for(800., 256., 400., true, with_right, true),
            (true, false, true, false)
        );
        // 1440×900 at 200% zoom -> 720 logical width (< 256 + 480 = 736):
        // sidebar folds away automatically; ⌘B opens `left_over` over thread.
        assert_eq!(
            columns_for(720., 256., 400., true, base, true),
            (false, false, false, false)
        );
        let toggled = Panes {
            left_over: true,
            ..base
        };
        assert_eq!(
            columns_for(720., 256., 400., true, toggled, true),
            (false, true, false, false)
        );
    }

    #[test]
    fn a_hidden_sidebar_stays_hidden_however_wide_the_window() {
        let base = Panes {
            left_over: false,
            right: true,
            whole: false,
        };
        // 1600 wide holds 256 + 480 + 400, yet the sidebar stays away, and
        // the room it would take goes to the thread and the right column.
        assert_eq!(
            columns_for(1600., 256., 400., false, base, true),
            (false, false, true, true)
        );
    }

    #[test]
    fn escape_yields_to_inner_floating_recorders_and_nested_dialogs() {
        use super::{escape_has_nested_dialog, escape_yields_to_inner_surface};
        let ctx = |s: &str| gpui::KeyContext::parse(s).expect("valid key context");
        let dialog_only = [ctx("Dialog")];
        assert!(!escape_yields_to_inner_surface(&dialog_only));
        assert!(!escape_has_nested_dialog(&dialog_only, true));
        assert!(escape_has_nested_dialog(&dialog_only, false));

        let nested_dialog = [ctx("Dialog"), ctx("Dialog")];
        assert!(escape_has_nested_dialog(&nested_dialog, true));

        for name in [
            "U0Menu",
            "PopupMenu",
            "U0FloatingSurface",
            "PopoverContent",
            "U0DateCalendar",
            "Select",
            "KeyRecorder",
        ] {
            assert!(
                escape_yields_to_inner_surface(&[ctx("Dialog"), ctx(name)]),
                "{name} should take Escape ahead of Desk::escape_closes"
            );
        }
    }
}

fn escape_yields_to_inner_surface(contexts: &[gpui::KeyContext]) -> bool {
    const INNER_CONTEXTS: &[&str] = &[
        "U0Menu",
        "PopupMenu",
        "U0FloatingSurface",
        "U0FloatingTrigger",
        "PopoverContent",
        "U0DateCalendar",
        "U0DateField",
        "DatePicker",
        "U0FilterMenuTrigger",
        "U0FilterMenuFirst",
        "U0FilterMenuLast",
        "Select",
        "Combobox",
        "KeyRecorder",
    ];
    contexts
        .iter()
        .any(|c| INNER_CONTEXTS.iter().any(|name| c.contains(name)))
}

fn escape_has_nested_dialog(contexts: &[gpui::KeyContext], settings_open: bool) -> bool {
    contexts.iter().filter(|c| c.contains("Dialog")).count() > usize::from(settings_open)
}
