//! The Carbon sidebar thread and project list (`AppSidebar` and
//! `SidebarStates` boards): `Pinned`, `Needs you` (oldest wait first),
//! `ServerHeader` + `ProjectFolderHeader` groups, `Other Macs`, `Snoozed`
//! and `Settled` shelves, keyboard navigation, and drag-and-drop.

use std::{cell::Cell, rc::Rc, time::SystemTime};

use gpui::component::{
    kbd::Kbd,
    menu::{ContextMenuExt as _, PopupMenu},
    tree::{TreeItem, TreeState},
};
use gpui::{
    Anchor, AnyElement, BoxShadow, Context, DismissEvent, Div, Entity, Focusable as _, Point,
    SharedString, Stateful, Window, anchored, deferred, div, point, prelude::*, px, radians,
};
use u0ui::{
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::{
        Spin, Status, fmt_elapsed,
        shell::{
            BadgeSize, ConnectionStatus, ConnectionStatusDot, EnvironmentBadge, FolderCounts,
            MachineKind, ProjectFolderHeader, SidebarShelfHeader,
        },
    },
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::{
        fields,
        shell::{ServerHeader, ServerState},
    },
};

use super::{Dragged, gist};
use crate::{
    desk::{Desk, Place, Renaming, lists},
    fonts::{Faces, Weighted as _},
    hub::{Host, Up},
    session::{Item, Session, State},
    settings::{Icon as ProjectIcon, ProjectGrouping, ProjectOrder, Sort},
    store, theme, ui, when,
};

const PROJECT_CAP: usize = 10;
const SETTLED: usize = 10;
const SETTLED_MORE: usize = 25;

type KbdMenu = (String, Point<gpui::Pixels>, Entity<PopupMenu>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Server(Host),
    ReachAgain(Host),
    Project(Place),
    ProjectNote(Place),
    ProjectMore(Place),
    HiddenTags(Place),
    HiddenProjects,
    Session(u64),
    Shelf(Shelf),
    More,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    Pinned,
    NeedsYou,
    Snoozed,
    Settled,
}

impl Row {
    pub(super) fn id(&self) -> SharedString {
        match self {
            Self::Server(h) => format!("m:{}", h.0).into(),
            Self::ReachAgain(h) => format!("mreach:{}", h.0).into(),
            Self::Project(p) => format!("p:{}:{}", p.host.0, p.folder.display()).into(),
            Self::ProjectNote(p) => format!("pnote:{}:{}", p.host.0, p.folder.display()).into(),
            Self::ProjectMore(p) => format!("pmore:{}:{}", p.host.0, p.folder.display()).into(),
            Self::HiddenTags(p) => format!("htags:{}:{}", p.host.0, p.folder.display()).into(),
            Self::HiddenProjects => "hproj".into(),
            Self::Session(key) => format!("s:{key}").into(),
            Self::Shelf(Shelf::Pinned) => "h:pinned".into(),
            Self::Shelf(Shelf::NeedsYou) => "h:needs".into(),
            Self::Shelf(Shelf::Snoozed) => "h:snoozed".into(),
            Self::Shelf(Shelf::Settled) => "h:settled".into(),
            Self::More => "more".into(),
        }
    }

    pub fn of(id: &str) -> Option<Self> {
        Some(match id.split_once(':') {
            Some(("m", n)) => Self::Server(Host(n.parse().ok()?)),
            Some(("mreach", n)) => Self::ReachAgain(Host(n.parse().ok()?)),
            Some(("p", place)) => {
                let (n, path) = place.split_once(':')?;
                Self::Project(Place::new(Host(n.parse().ok()?), path))
            }
            Some(("pnote", place)) => {
                let (n, path) = place.split_once(':')?;
                Self::ProjectNote(Place::new(Host(n.parse().ok()?), path))
            }
            Some(("pmore", place)) => {
                let (n, path) = place.split_once(':')?;
                Self::ProjectMore(Place::new(Host(n.parse().ok()?), path))
            }
            Some(("htags", place)) => {
                let (n, path) = place.split_once(':')?;
                Self::HiddenTags(Place::new(Host(n.parse().ok()?), path))
            }
            Some(("s", key)) => Self::Session(key.parse().ok()?),
            Some(("h", "pinned")) => Self::Shelf(Shelf::Pinned),
            Some(("h", "needs")) => Self::Shelf(Shelf::NeedsYou),
            Some(("h", "snoozed")) => Self::Shelf(Shelf::Snoozed),
            Some(("h", "settled")) => Self::Shelf(Shelf::Settled),
            _ if id == "hproj" => Self::HiddenProjects,
            _ if id == "more" => Self::More,
            _ => return None,
        })
    }
}

fn shelf_default_open(shelf: Shelf) -> bool {
    matches!(shelf, Shelf::Pinned | Shelf::NeedsYou)
}

fn shelf_key(shelf: Shelf) -> String {
    if shelf_default_open(shelf) {
        format!("shelf-folded-{shelf:?}")
    } else {
        format!("shelf-{shelf:?}")
    }
}

fn shelf_is_open(expanded: &std::collections::HashSet<String>, shelf: Shelf) -> bool {
    let toggled = expanded.contains(&shelf_key(shelf));
    if shelf_default_open(shelf) {
        !toggled
    } else {
        toggled
    }
}

fn folded_key(host: Host) -> String {
    format!("server-folded-{}", host.0)
}

fn proj_all_key(p: &Place) -> String {
    format!("proj-all-{}:{}", p.host.0, p.folder.display())
}

fn shape(items: &[TreeItem], out: &mut String) {
    for item in items {
        out.push_str(&item.id);
        out.push(if item.is_expanded() { '+' } else { '-' });
        shape(&item.children, out);
        out.push('\n');
    }
}

pub fn compact(t: SystemTime, now: SystemTime) -> String {
    let secs = now.duration_since(t).map_or(0, |d| d.as_secs());
    match secs {
        0..60 => "now".into(),
        60..3600 => format!("{}m", secs / 60),
        3600..86_400 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

impl Desk {
    pub(crate) fn sync_side(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (items, order) = self.side_items();
        let mut drawn = String::new();
        shape(&items, &mut drawn);
        let current = self.current;
        let away = {
            let tree = self.side.read(cx);
            let open = current.and_then(|k| tree.index_of(&Row::Session(k).id()));
            !tree.focus_handle(cx).contains_focused(window, cx) && tree.selected_index() != open
        };
        if drawn != self.side_shape || current != self.side_current || away {
            let reshaped = drawn != self.side_shape;
            self.side_shape = drawn;
            self.side_current = current;
            self.side.update(cx, |tree, cx| {
                if reshaped {
                    tree.set_items(items, cx);
                }
                let at = current.and_then(|k| tree.index_of(&Row::Session(k).id()));
                tree.set_selected_index(at, cx);
            });
        }
        self.side_order = order;
    }

    pub(crate) fn side_folded(&mut self, id: &str, open: bool, cx: &mut Context<Self>) {
        match Row::of(id) {
            Some(Row::Project(p)) if open => {
                self.closed.remove(&p);
            }
            Some(Row::Project(p)) => {
                self.closed.insert(p);
            }
            Some(Row::Shelf(kind)) => {
                let key = shelf_key(kind);
                if open == shelf_default_open(kind) {
                    self.expanded.remove(&key);
                } else {
                    self.expanded.insert(key);
                }
            }
            Some(Row::Server(host)) if open => {
                self.expanded.remove(&folded_key(host));
            }
            Some(Row::Server(host)) => {
                self.expanded.insert(folded_key(host));
            }
            _ => return,
        }
        self.side_current = None;
        cx.notify();
    }

    fn toggle_shelf(&mut self, kind: Shelf, cx: &mut Context<Self>) {
        let now_open = shelf_is_open(&self.expanded, kind);
        self.side_folded(&Row::Shelf(kind).id(), !now_open, cx);
    }

    fn toggle_project_open(&mut self, folder: &Place, cx: &mut Context<Self>) {
        let now_open = !self.closed.contains(folder);
        self.side_folded(&Row::Project(folder.clone()).id(), !now_open, cx);
    }

    fn toggle_server_open(&mut self, host: Host, cx: &mut Context<Self>) {
        let now_open = !self.expanded.contains(&folded_key(host));
        self.side_folded(&Row::Server(host).id(), !now_open, cx);
    }

    fn before(&self, a: &Session, b: &Session) -> std::cmp::Ordering {
        match self.settings.sort {
            Sort::Name => a
                .meta
                .title
                .to_lowercase()
                .cmp(&b.meta.title.to_lowercase()),
            _ => self.sorted_at(b).cmp(&self.sorted_at(a)),
        }
    }

    fn sorted_at(&self, s: &Session) -> SystemTime {
        match self.settings.sort {
            Sort::Used | Sort::Name => lists::used(s),
            Sort::Updated => s.meta.updated,
            Sort::Begun => s.meta.begun,
        }
    }

    /// Whether the session `s` shows under Needs you, above the projects,
    /// rather than in its own.
    fn on_top(&self, s: &Session) -> bool {
        self.settings.working_section && lists::needs_you_why(s).is_some()
    }

    fn ordered_projects(&self) -> Vec<Place> {
        let mut folders: Vec<Place> = Vec::new();
        for p in self.projects() {
            let p = self.listed_under(&p);
            if !folders.contains(&p) {
                folders.push(p);
            }
        }
        let mut projects: Vec<(Place, SystemTime)> = folders
            .into_iter()
            .filter(|p| self.filter.is_empty() || self.filter.contains(p))
            .map(|p| {
                let last = self
                    .sessions
                    .all
                    .iter()
                    .filter(|s| self.listed_under(&Place::project_of(s)) == p)
                    .map(|s| self.sorted_at(s))
                    .max()
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                (p, last)
            })
            .collect();
        // Pinned ones first on each server; then by hand (as its
        // settings list them), by activity, or by name.
        let order = self.settings.project_order;
        projects.sort_by_cached_key(|(p, at)| {
            let placed = (order == ProjectOrder::Manual).then(|| {
                let folders = &self.settings_on(p.host).folders;
                folders.iter().position(|f| *f == p.folder)
            });
            let when = (order == ProjectOrder::Activity).then_some(std::cmp::Reverse(*at));
            (
                p.host,
                !self.prefs(p).pinned,
                placed,
                when,
                self.project_name(p).to_lowercase(),
            )
        });
        projects.into_iter().map(|(p, _)| p).collect()
    }
}

struct ShelfGroup<'a> {
    shelf: Shelf,
    open: bool,
    total: usize,
    shown: Vec<&'a Session>,
}

struct ProjectGroup<'a> {
    folder: Place,
    name: String,
    open: bool,
    counts: FolderCounts,
    total: usize,
    sessions: Vec<&'a Session>,
    hidden_by_tag: usize,
    has_note_act: bool,
}

struct MachineGroup<'a> {
    host: Host,
    name: &'a str,
    up: &'a Up,
    version: Option<&'a str>,
    open: bool,
    projects: Vec<ProjectGroup<'a>>,
}

struct SidebarProjection<'a> {
    needs_you: Option<ShelfGroup<'a>>,
    pinned: Option<ShelfGroup<'a>>,
    grouping: ProjectGrouping,
    machines: Vec<MachineGroup<'a>>,
    flat_sessions: Vec<&'a Session>,
    multi_machine: bool,
    hidden_projects: usize,
    snoozed: Option<ShelfGroup<'a>>,
    settled: Option<ShelfGroup<'a>>,
}

struct MachineSlot<'a> {
    host: Host,
    name: &'a str,
    up: &'a Up,
    version: Option<&'a str>,
}

struct SidebarSource<'a, 'b> {
    sessions: &'a [Session],
    machines: Vec<MachineSlot<'a>>,
    ordered_projects: Vec<(Place, String)>,
    grouping: ProjectGrouping,
    filter: &'b [Place],
    tag_filter: &'b [String],
    expanded: &'b std::collections::HashSet<String>,
    closed: &'b std::collections::HashSet<Place>,
    settled_shown: usize,
    secs: u64,
    listed_under: &'b dyn Fn(&Place) -> Place,
    listed_base: &'b dyn Fn(&Session) -> bool,
    on_top: &'b dyn Fn(&Session) -> bool,
    before: &'b dyn Fn(&Session, &Session) -> std::cmp::Ordering,
    has_note_act: &'b dyn Fn(&Place, usize) -> bool,
}

fn project_sidebar<'a>(src: &SidebarSource<'a, '_>) -> SidebarProjection<'a> {
    let listed_now =
        |s: &Session| (src.listed_base)(s) && s.meta.flags.snoozed.is_none_or(|t| t <= src.secs);
    let matches_tags = |s: &Session| {
        src.tag_filter.is_empty()
            || src
                .tag_filter
                .iter()
                .all(|wanted| s.meta.tags.iter().any(|t| t == wanted))
    };
    let visible_host = |host: Host| src.machines.iter().any(|m| m.host == host);
    let shown_project = |s: &Session| {
        visible_host(s.host)
            && (src.filter.is_empty()
                || src
                    .filter
                    .contains(&(src.listed_under)(&Place::project_of(s))))
    };
    let shown = |s: &&Session| shown_project(s) && matches_tags(s);

    let mut needs: Vec<&Session> = src
        .sessions
        .iter()
        .filter(|s| {
            s.meta.flags.pinned.is_none()
                && s.meta.flags.settled.is_none()
                && listed_now(s)
                && (src.on_top)(s)
        })
        .filter(shown)
        .collect();
    needs.sort_by_key(|s| lists::used(s));
    let needs_you = (!needs.is_empty()).then(|| ShelfGroup {
        shelf: Shelf::NeedsYou,
        open: shelf_is_open(src.expanded, Shelf::NeedsYou),
        total: needs.len(),
        shown: needs,
    });

    let mut pinned: Vec<&Session> = src
        .sessions
        .iter()
        .filter(|s| s.meta.flags.pinned.is_some() && s.meta.flags.settled.is_none())
        .filter(|s| listed_now(s))
        .filter(shown)
        .collect();
    pinned.sort_by_key(|s| s.meta.flags.pinned);
    let pinned = (!pinned.is_empty()).then(|| ShelfGroup {
        shelf: Shelf::Pinned,
        open: shelf_is_open(src.expanded, Shelf::Pinned),
        total: pinned.len(),
        shown: pinned,
    });

    let multi_machine = src.machines.len() > 1;
    let mut machines = Vec::new();
    for m in &src.machines {
        let host_projects: Vec<&(Place, String)> = src
            .ordered_projects
            .iter()
            .filter(|(p, _)| p.host == m.host)
            .collect();
        // Skip Host::HERE when it has no visible projects (e.g. filtered to a
        // remote server), while keeping paired remote servers even at 0 projects.
        if host_projects.is_empty() && (!multi_machine || m.host == Host::HERE) {
            continue;
        }
        let server_open = !src.expanded.contains(&folded_key(m.host));
        let mut projects = Vec::with_capacity(host_projects.len());
        for (folder, name) in host_projects {
            let mut all_active: Vec<&Session> = src
                .sessions
                .iter()
                .filter(|s| {
                    (src.listed_under)(&Place::project_of(s)) == *folder
                        && listed_now(s)
                        && s.meta.flags.settled.is_none()
                        && s.meta.flags.pinned.is_none()
                })
                .collect();
            all_active.sort_by(|a, b| (src.before)(a, b));
            let counts = folder_counts(&all_active);
            let unfiltered_len = all_active.iter().filter(|s| !(src.on_top)(s)).count();
            let filtered: Vec<&Session> = all_active
                .into_iter()
                .filter(|s| !(src.on_top)(s) && matches_tags(s))
                .collect();
            let hidden_by_tag = unfiltered_len.saturating_sub(filtered.len());
            let total = filtered.len();
            let sessions = if src.expanded.contains(&proj_all_key(folder)) {
                filtered
            } else {
                filtered.into_iter().take(PROJECT_CAP).collect()
            };
            let has_note_act = (src.has_note_act)(folder, sessions.len());
            projects.push(ProjectGroup {
                folder: folder.clone(),
                name: name.clone(),
                open: !src.closed.contains(folder),
                counts,
                total,
                sessions,
                hidden_by_tag,
                has_note_act,
            });
        }
        machines.push(MachineGroup {
            host: m.host,
            name: m.name,
            up: m.up,
            version: m.version,
            open: server_open && (m.host == Host::HERE || !projects.is_empty()),
            projects,
        });
    }

    let mut flat_sessions: Vec<&Session> = if src.grouping == ProjectGrouping::Flat {
        src.sessions
            .iter()
            .filter(|s| {
                s.meta.flags.pinned.is_none()
                    && s.meta.flags.settled.is_none()
                    && listed_now(s)
                    && !(src.on_top)(s)
            })
            .filter(shown)
            .collect()
    } else {
        Vec::new()
    };
    flat_sessions.sort_by(|a, b| (src.before)(a, b));

    let hidden_projects = src
        .sessions
        .iter()
        .filter(|s| listed_now(s) && !shown_project(s))
        .count();

    let mut snoozed_list: Vec<&Session> = src
        .sessions
        .iter()
        .filter(|s| (src.listed_base)(s))
        .filter(|s| s.meta.flags.snoozed.is_some_and(|t| t > src.secs) && matches_tags(s))
        .filter(|s| shown_project(s))
        .collect();
    snoozed_list.sort_by_key(|s| s.meta.flags.snoozed);
    let snoozed = (!snoozed_list.is_empty()).then(|| ShelfGroup {
        shelf: Shelf::Snoozed,
        open: shelf_is_open(src.expanded, Shelf::Snoozed),
        total: snoozed_list.len(),
        shown: snoozed_list,
    });

    let mut settled_list: Vec<&Session> = src
        .sessions
        .iter()
        .filter(|s| s.meta.flags.settled.is_some() && listed_now(s) && matches_tags(s))
        .filter(|s| shown_project(s))
        .collect();
    settled_list.sort_by_key(|s| std::cmp::Reverse(s.meta.flags.settled));
    let most = src.settled_shown.max(SETTLED);
    let settled = (!settled_list.is_empty()).then(|| ShelfGroup {
        shelf: Shelf::Settled,
        open: shelf_is_open(src.expanded, Shelf::Settled),
        total: settled_list.len(),
        shown: settled_list.into_iter().take(most).collect(),
    });

    SidebarProjection {
        needs_you,
        pinned,
        grouping: src.grouping,
        machines,
        flat_sessions,
        multi_machine,
        hidden_projects,
        snoozed,
        settled,
    }
}

impl SidebarProjection<'_> {
    fn tree_items(&self) -> (Vec<TreeItem>, Vec<u64>) {
        let leaf = |s: &Session| TreeItem::new(Row::Session(s.key).id(), s.meta.title.clone());
        let project_item = |p: &ProjectGroup<'_>| {
            let mut children: Vec<TreeItem> = p.sessions.iter().map(|s| leaf(s)).collect();
            if p.has_note_act {
                children.push(TreeItem::new(
                    Row::ProjectNote(p.folder.clone()).id(),
                    "Project action",
                ));
            }
            if p.total > p.sessions.len() {
                children.push(TreeItem::new(
                    Row::ProjectMore(p.folder.clone()).id(),
                    "Show more",
                ));
            }
            if p.hidden_by_tag > 0 {
                children.push(TreeItem::new(
                    Row::HiddenTags(p.folder.clone()).id(),
                    "Hidden by tags",
                ));
            }
            TreeItem::new(Row::Project(p.folder.clone()).id(), p.name.clone())
                .expanded(p.open)
                .children(children)
        };
        let mut order = Vec::new();
        let mut items = Vec::new();

        for (shelf_opt, title) in [(&self.pinned, "Pinned"), (&self.needs_you, "Needs you")] {
            if let Some(g) = shelf_opt {
                if g.open {
                    order.extend(g.shown.iter().map(|s| s.key));
                }
                items.push(
                    TreeItem::new(Row::Shelf(g.shelf).id(), title)
                        .expanded(g.open)
                        .children(g.shown.iter().map(|s| leaf(s))),
                );
            }
        }

        match self.grouping {
            ProjectGrouping::ByMachine => {
                for m in &self.machines {
                    let refused = matches!(m.up, Up::Refused(_));
                    let mut under = Vec::with_capacity(m.projects.len() + usize::from(refused));
                    if refused && m.open {
                        under.push(TreeItem::new(
                            Row::ReachAgain(m.host).id(),
                            format!("Reach {} again", m.name),
                        ));
                    }
                    for p in &m.projects {
                        if p.open && m.open {
                            order.extend(p.sessions.iter().map(|s| s.key));
                        }
                        under.push(project_item(p));
                    }
                    items.push(
                        TreeItem::new(Row::Server(m.host).id(), m.name.to_owned())
                            .expanded(m.open)
                            .children(under),
                    );
                    if refused && !m.open {
                        items.push(TreeItem::new(
                            Row::ReachAgain(m.host).id(),
                            format!("Reach {} again", m.name),
                        ));
                    }
                }
            }
            ProjectGrouping::ByProject => {
                for m in &self.machines {
                    for p in &m.projects {
                        if p.open {
                            order.extend(p.sessions.iter().map(|s| s.key));
                        }
                        items.push(project_item(p));
                    }
                }
                for m in &self.machines {
                    if m.host != Host::HERE {
                        items.push(
                            TreeItem::new(Row::Server(m.host).id(), m.name.to_owned())
                                .expanded(false),
                        );
                        if matches!(m.up, Up::Refused(_)) {
                            items.push(TreeItem::new(
                                Row::ReachAgain(m.host).id(),
                                format!("Reach {} again", m.name),
                            ));
                        }
                    }
                }
            }
            ProjectGrouping::Flat => {
                order.extend(self.flat_sessions.iter().map(|s| s.key));
                items.extend(self.flat_sessions.iter().map(|s| leaf(s)));
                for m in &self.machines {
                    if m.host != Host::HERE {
                        items.push(
                            TreeItem::new(Row::Server(m.host).id(), m.name.to_owned())
                                .expanded(false),
                        );
                        if matches!(m.up, Up::Refused(_)) {
                            items.push(TreeItem::new(
                                Row::ReachAgain(m.host).id(),
                                format!("Reach {} again", m.name),
                            ));
                        }
                    }
                }
            }
        }

        if self.hidden_projects > 0 {
            items.push(TreeItem::new(Row::HiddenProjects.id(), "Hidden projects"));
        }

        for g in [&self.snoozed, &self.settled].into_iter().flatten() {
            let mut children: Vec<TreeItem> = g.shown.iter().map(|s| leaf(s)).collect();
            if g.total > g.shown.len() {
                children.push(TreeItem::new(Row::More.id(), "More"));
            }
            if g.open {
                order.extend(g.shown.iter().map(|s| s.key));
            }
            items.push(
                TreeItem::new(Row::Shelf(g.shelf).id(), format!("{:?}", g.shelf))
                    .expanded(g.open)
                    .children(children),
            );
        }

        (items, order)
    }
}

impl Desk {
    fn sidebar_projection(&self, secs: u64) -> SidebarProjection<'_> {
        let hidden: Vec<&String> = self.settings.hidden_servers.iter().collect();
        let machines: Vec<MachineSlot<'_>> = self
            .machines
            .iter()
            .filter(|m| m.host == Host::HERE || !hidden.contains(&&m.name))
            .map(|m| MachineSlot {
                host: m.host,
                name: &m.name,
                up: &m.up,
                version: m
                    .version
                    .as_deref()
                    .or_else(|| (m.host == Host::HERE).then_some(env!("CARGO_PKG_VERSION"))),
            })
            .collect();
        let ordered_projects = self
            .ordered_projects()
            .into_iter()
            .filter(|p| machines.iter().any(|m| m.host == p.host))
            .map(|p| {
                let name = self.project_name(&p);
                (p, name)
            })
            .collect();
        let listed_under = |p: &Place| self.listed_under(p);
        let listed_base = |s: &Session| self.can_list_base(s);
        let on_top = |s: &Session| self.on_top(s);
        let before = |a: &Session, b: &Session| self.before(a, b);
        let has_note_act = |p: &Place, shown: usize| {
            !self.is_read_only_host(p.host)
                && self
                    .bring_note(p, shown)
                    .is_some_and(|(_, act)| act.is_some())
        };
        project_sidebar(&SidebarSource {
            sessions: &self.sessions.all,
            machines,
            ordered_projects,
            grouping: self.settings.project_grouping,
            filter: &self.filter,
            tag_filter: &self.tag_filter,
            expanded: &self.expanded,
            closed: &self.closed,
            settled_shown: self.settled_shown,
            secs,
            listed_under: &listed_under,
            listed_base: &listed_base,
            on_top: &on_top,
            before: &before,
            has_note_act: &has_note_act,
        })
    }

    fn side_items(&self) -> (Vec<TreeItem>, Vec<u64>) {
        self.sidebar_projection(store::secs(SystemTime::now()))
            .tree_items()
    }

    pub(crate) fn side_list(
        &self,
        faces: &Faces,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let focus = self.side.read(cx).focus_handle(cx);
        let selected_id = focus
            .contains_focused(window, cx)
            .then(|| {
                self.side
                    .read(cx)
                    .selected_entry()
                    .map(|e| e.item().id.clone())
            })
            .flatten();
        let kbd_menu_state: Entity<Option<KbdMenu>> =
            window.use_keyed_state("sb-kbd-menu", cx, |_, _| None);
        let kbd_menu = kbd_menu_state.read(cx).clone();
        let selected_origin: Rc<Cell<Point<gpui::Pixels>>> = window
            .use_keyed_state("sb-sel-origin", cx, |_, _| {
                Rc::new(Cell::new(Point::default()))
            })
            .read(cx)
            .clone();
        let content = self.render_grouped_list(
            faces,
            selected_id.as_deref(),
            kbd_menu.as_ref(),
            &selected_origin,
            window,
            cx,
        );
        let desk = cx.entity();
        let side_entity = self.side.clone();
        let origin_for_menu = selected_origin;

        div()
            .id("sb-list")
            .track_focus(&focus)
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .on_key_down(
                cx.listener(move |this, e: &gpui::KeyDownEvent, window, cx| {
                    if e.keystroke.modifiers.shift && e.keystroke.key == "f10" {
                        let row_id = this
                            .side
                            .read(cx)
                            .selected_entry()
                            .map(|entry| entry.item().id.to_string());
                        if let Some(row_id) = row_id
                            && matches!(
                                Row::of(&row_id),
                                Some(Row::Session(_) | Row::Project(_) | Row::Server(_))
                            )
                        {
                            let pos = origin_for_menu.get();
                            let menu_desk = desk.clone();
                            let id_for_menu = row_id.clone();
                            let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                                Desk::side_menu(&menu_desk, &id_for_menu, menu, window, cx)
                            });
                            let clear = kbd_menu_state.clone();
                            let tree = side_entity.clone();
                            window
                                .subscribe(&menu, cx, move |_, _: &DismissEvent, window, cx| {
                                    clear.update(cx, |m, cx| {
                                        *m = None;
                                        cx.notify();
                                    });
                                    tree.read(cx).focus_handle(cx).focus(window, cx);
                                })
                                .detach();
                            menu.focus_handle(cx).focus(window, cx);
                            kbd_menu_state.update(cx, |m, cx| {
                                *m = Some((row_id, pos, menu));
                                cx.notify();
                            });
                            cx.stop_propagation();
                            return;
                        }
                    }
                    if this.side_key(&e.keystroke, window, cx) {
                        cx.stop_propagation();
                    }
                }),
            )
            .children(content)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "each argument carries one distinct piece of sidebar focus or menu state"
    )]
    fn render_grouped_list(
        &self,
        faces: &Faces,
        selected_id: Option<&str>,
        kbd_menu: Option<&KbdMenu>,
        selected_origin: &Rc<Cell<Point<gpui::Pixels>>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let desk = cx.entity();
        let now = SystemTime::now();
        let proj = self.sidebar_projection(store::secs(now));
        let dragging = cx.has_active_drag();
        let mut groups: Vec<AnyElement> = Vec::new();
        let push_group = |groups: &mut Vec<AnyElement>, tight: bool, group: Div| {
            let mt = if groups.is_empty() {
                0.
            } else if tight {
                4.
            } else {
                20.
            };
            groups.push(group.mt(px(mt)).flex_none().into_any_element());
        };
        let env_badge_for = |host: Host, name: &str, up: &Up| {
            EnvironmentBadge::new(name.to_owned())
                .kind(machine_kind(host, name))
                .status(connection_status(up))
                .size(BadgeSize::Sm)
                .id(SharedString::from(format!("env-badge-{}", host.0)))
        };

        if let Some(g) = &proj.pinned {
            let d = desk.clone();
            let drop_desk = desk.clone();
            let kbd_head = selected_id == Some(Row::Shelf(Shelf::Pinned).id().as_ref());
            let mut grp = div()
                .id("shelf-wrap-Pinned")
                .flex()
                .flex_col()
                .drag_over::<Dragged>(|st, _, _, _| {
                    st.bg(theme::role(ColorRole::LayerHover01))
                        .shadow(drop_frame())
                })
                .on_drop(move |d: &Dragged, _, cx| {
                    drop_desk.update(cx, |this, cx| {
                        this.dropped(d.key, &Row::Shelf(Shelf::Pinned), cx);
                    });
                })
                .child(
                    div()
                        .relative()
                        .child(
                            SidebarShelfHeader::new("sb-shelf-pinned", crate::tr("Pinned"))
                                .count(g.total)
                                .expanded(g.open)
                                .on_toggle(move |_, cx| {
                                    d.update(cx, |this, cx| this.toggle_shelf(Shelf::Pinned, cx));
                                }),
                        )
                        .children(kbd_ring(kbd_head)),
                );
            if g.open {
                for s in &g.shown {
                    let kbd = selected_id == Some(Row::Session(s.key).id().as_ref());
                    let meta = Some(self.pinned_meta_line(s));
                    grp = grp.child(self.thread_item(
                        faces,
                        s,
                        meta,
                        true,
                        kbd,
                        kbd_menu,
                        selected_origin,
                        &desk,
                        window,
                        cx,
                    ));
                }
            }
            push_group(&mut groups, false, div().child(grp));
        }

        if let Some(g) = &proj.needs_you {
            let d = desk.clone();
            let kbd_head = selected_id == Some(Row::Shelf(Shelf::NeedsYou).id().as_ref());
            let mut grp = div().flex().flex_col().child(
                div()
                    .relative()
                    .child(
                        SidebarShelfHeader::new("sb-shelf-needs", crate::tr("Needs you"))
                            .count(g.total)
                            .count_status(Status::NeedsYou)
                            .expanded(g.open)
                            .on_toggle(move |_, cx| {
                                d.update(cx, |this, cx| this.toggle_shelf(Shelf::NeedsYou, cx));
                            }),
                    )
                    .children(kbd_ring(kbd_head)),
            );
            if g.open {
                for s in &g.shown {
                    let place = Place::project_of(s);
                    let where_name = if s.host == Host::HERE {
                        self.project_name(&place)
                    } else {
                        self.project_on(&place)
                    };
                    let why = lists::needs_you_why(s).unwrap_or_default();
                    let meta = format!("{where_name} · {why}");
                    let kbd = selected_id == Some(Row::Session(s.key).id().as_ref());
                    grp = grp.child(self.thread_item(
                        faces,
                        s,
                        Some(meta),
                        false,
                        kbd,
                        kbd_menu,
                        selected_origin,
                        &desk,
                        window,
                        cx,
                    ));
                }
            }
            push_group(&mut groups, false, div().child(grp));
        }

        let mut render_project =
            |groups: &mut Vec<AnyElement>,
             tight: bool,
             p: &ProjectGroup<'_>,
             badge: Option<EnvironmentBadge>| {
                let drop_group = SharedString::from(format!(
                    "pgrp-{}-{}",
                    p.folder.host.0,
                    p.folder.folder.display()
                ));
                let onto = Row::Project(p.folder.clone());
                let drop_desk = desk.clone();
                let kbd_proj = selected_id == Some(onto.id().as_ref());
                let can_drop_proj = !self.is_read_only_host(p.folder.host)
                    && p.folder.folder != self.scratch_dir(p.folder.host);
                let mut grp = div()
                    .id(drop_group.clone())
                    .group(drop_group.clone())
                    .flex()
                    .flex_col()
                    .when(can_drop_proj, |g| {
                        g.drag_over::<Dragged>(|st, _, _, _| {
                            st.bg(theme::role(ColorRole::LayerHover01))
                                .shadow(drop_frame())
                        })
                        .on_drop(move |d: &Dragged, _, cx| {
                            drop_desk.update(cx, |this, cx| this.dropped(d.key, &onto, cx));
                        })
                    })
                    .child(self.project_header(
                        faces,
                        &p.folder,
                        p.counts,
                        p.open,
                        badge,
                        kbd_proj,
                        kbd_menu,
                        selected_origin,
                        &desk,
                        window,
                        cx,
                    ))
                    .when(dragging && can_drop_proj, |g| {
                        g.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .pl(px(36.))
                                .pr(px(12.))
                                .h(px(0.))
                                .overflow_hidden()
                                .invisible()
                                .group_drag_over::<Dragged>(drop_group.clone(), |st| {
                                    st.h(px(28.)).visible()
                                })
                                .child(
                                    CarbonGlyph::carbon(CarbonIcon::ArrowDown)
                                        .size_length(px(16.))
                                        .color(theme::role(ColorRole::IconPrimary))
                                        .flex_none(),
                                )
                                .child(
                                    ui::text(
                                        faces,
                                        crate::tr_with(
                                            "Drop to move it to %{project}",
                                            &[("project", &p.name)],
                                        ),
                                    )
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_size(px(crate::style::CAPTION))
                                    .text_color(theme::text()),
                                ),
                        )
                    });
                if p.open {
                    if p.total > PROJECT_CAP {
                        let working = p.counts.working;
                        let failed = p.counts.failed;
                        let mut summary =
                            crate::tr_with("%{n} threads", &[("n", &p.total)]).to_string();
                        if working > 0 {
                            summary.push_str(" · ");
                            summary.push_str(&crate::tr_with("%{n} working", &[("n", &working)]));
                        }
                        if failed > 0 {
                            summary.push_str(" · ");
                            summary.push_str(&crate::tr_with("%{n} failed", &[("n", &failed)]));
                        }
                        grp = grp.child(
                            div()
                                .flex()
                                .items_center()
                                .h(px(24.))
                                .pl(px(36.))
                                .pr(px(12.))
                                .child(
                                    ui::text(faces, summary)
                                        .min_w(px(0.))
                                        .truncate()
                                        .text_size(px(crate::style::CAPTION))
                                        .text_color(theme::text2()),
                                ),
                        );
                    }
                    for s in &p.sessions {
                        let kbd = selected_id == Some(Row::Session(s.key).id().as_ref());
                        grp = grp.child(self.thread_item(
                            faces,
                            s,
                            None,
                            can_drop_proj,
                            kbd,
                            kbd_menu,
                            selected_origin,
                            &desk,
                            window,
                            cx,
                        ));
                    }
                    let kbd_pnote =
                        selected_id == Some(Row::ProjectNote(p.folder.clone()).id().as_ref());
                    grp = grp.children(self.project_note(
                        faces,
                        &p.folder,
                        p.sessions.len(),
                        kbd_pnote,
                        &desk,
                    ));
                    if p.total > p.sessions.len() {
                        let rest = p.total - p.sessions.len();
                        let expand_desk = desk.clone();
                        let expand_key = proj_all_key(&p.folder);
                        let kbd_more =
                            selected_id == Some(Row::ProjectMore(p.folder.clone()).id().as_ref());
                        grp = grp.child(
                            div()
                                .id(SharedString::from(format!(
                                    "proj-more-{}-{}",
                                    p.folder.host.0,
                                    p.folder.folder.display()
                                )))
                                .relative()
                                .flex()
                                .items_center()
                                .h(px(32.))
                                .pl(px(36.))
                                .pr(px(12.))
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                                .on_click(move |_, _, cx| {
                                    expand_desk.update(cx, |d, cx| {
                                        d.expanded.insert(expand_key.clone());
                                        cx.notify();
                                    });
                                })
                                .child(
                                    ui::text(
                                        faces,
                                        crate::tr_with("Show %{n} more", &[("n", &rest)]),
                                    )
                                    .text_size(px(crate::style::CAPTION))
                                    .text_color(theme::role(ColorRole::LinkPrimary)),
                                )
                                .children(kbd_ring(kbd_more)),
                        );
                    }
                    if !self.tag_filter.is_empty() && p.hidden_by_tag > 0 {
                        let tags_str = self
                            .tag_filter
                            .iter()
                            .map(|t| format!("#{t}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let clear_desk = desk.clone();
                        let kbd_htags =
                            selected_id == Some(Row::HiddenTags(p.folder.clone()).id().as_ref());
                        grp = grp.child(
                            div()
                                .id(SharedString::from(format!(
                                    "hidden-tags-{}-{}",
                                    p.folder.host.0,
                                    p.folder.folder.display()
                                )))
                                .relative()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .h(px(32.))
                                .pl(px(36.))
                                .pr(px(12.))
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                                .on_click(move |_, _, cx| {
                                    clear_desk.update(cx, |d, cx| d.set_tag_filter(Vec::new(), cx));
                                })
                                .child(
                                    ui::text(
                                        faces,
                                        format!(
                                            "{} · ",
                                            crate::tr_with(
                                                "%{n} more hidden by %{tags}",
                                                &[("n", &p.hidden_by_tag), ("tags", &tags_str)],
                                            )
                                        ),
                                    )
                                    .text_size(px(crate::style::CAPTION))
                                    .text_color(theme::text2()),
                                )
                                .child(
                                    ui::text(faces, crate::tr("Clear"))
                                        .text_size(px(crate::style::CAPTION))
                                        .text_color(theme::role(ColorRole::LinkPrimary)),
                                )
                                .children(kbd_ring(kbd_htags)),
                        );
                    }
                }
                push_group(groups, tight, div().child(grp));
            };

        match proj.grouping {
            ProjectGrouping::ByMachine => {
                let mut prev_collapsed_remote = false;
                for m in &proj.machines {
                    let kbd_srv = selected_id == Some(Row::Server(m.host).id().as_ref());
                    let kbd_reach = selected_id == Some(Row::ReachAgain(m.host).id().as_ref());
                    let server_head = self.render_server_header(
                        faces,
                        m.host,
                        m.name,
                        m.up,
                        m.version,
                        m.open,
                        kbd_srv,
                        kbd_reach,
                        kbd_menu,
                        selected_origin,
                        &desk,
                    );
                    let tight = m.host != Host::HERE && prev_collapsed_remote;
                    push_group(&mut groups, tight, server_head);
                    if !m.open {
                        prev_collapsed_remote = m.host != Host::HERE;
                        continue;
                    }
                    prev_collapsed_remote = m.host != Host::HERE && m.projects.is_empty();
                    for (ix, p) in m.projects.iter().enumerate() {
                        render_project(&mut groups, ix == 0, p, None);
                    }
                }
            }
            ProjectGrouping::ByProject => {
                for m in &proj.machines {
                    for p in &m.projects {
                        let badge = (proj.multi_machine && m.host != Host::HERE)
                            .then(|| env_badge_for(m.host, m.name, m.up));
                        render_project(&mut groups, false, p, badge);
                    }
                }
                if proj.multi_machine {
                    let remotes: Vec<&MachineGroup<'_>> = proj
                        .machines
                        .iter()
                        .filter(|m| m.host != Host::HERE)
                        .collect();
                    for (ix, m) in remotes.into_iter().enumerate() {
                        let kbd_srv = selected_id == Some(Row::Server(m.host).id().as_ref());
                        let kbd_reach = selected_id == Some(Row::ReachAgain(m.host).id().as_ref());
                        let server_head = self.render_server_header(
                            faces,
                            m.host,
                            m.name,
                            m.up,
                            m.version,
                            false,
                            kbd_srv,
                            kbd_reach,
                            kbd_menu,
                            selected_origin,
                            &desk,
                        );
                        push_group(&mut groups, ix > 0, server_head);
                    }
                }
            }
            ProjectGrouping::Flat => {
                if !proj.flat_sessions.is_empty() {
                    let mut grp = div().flex().flex_col();
                    for s in &proj.flat_sessions {
                        let kbd = selected_id == Some(Row::Session(s.key).id().as_ref());
                        let meta = Some(self.pinned_meta_line(s));
                        grp = grp.child(self.thread_item(
                            faces,
                            s,
                            meta,
                            false,
                            kbd,
                            kbd_menu,
                            selected_origin,
                            &desk,
                            window,
                            cx,
                        ));
                    }
                    push_group(&mut groups, false, div().child(grp));
                }
                if proj.multi_machine {
                    let remotes: Vec<&MachineGroup<'_>> = proj
                        .machines
                        .iter()
                        .filter(|m| m.host != Host::HERE)
                        .collect();
                    for (ix, m) in remotes.into_iter().enumerate() {
                        let kbd_srv = selected_id == Some(Row::Server(m.host).id().as_ref());
                        let kbd_reach = selected_id == Some(Row::ReachAgain(m.host).id().as_ref());
                        let server_head = self.render_server_header(
                            faces,
                            m.host,
                            m.name,
                            m.up,
                            m.version,
                            false,
                            kbd_srv,
                            kbd_reach,
                            kbd_menu,
                            selected_origin,
                            &desk,
                        );
                        push_group(&mut groups, ix > 0, server_head);
                    }
                }
            }
        }

        // What the Projects filter keeps out is said, with the way to see it.
        if proj.hidden_projects > 0 {
            let clear = desk.clone();
            let kbd_hproj = selected_id == Some(Row::HiddenProjects.id().as_ref());
            push_group(
                &mut groups,
                true,
                div().child(
                    div()
                        .id("hidden-projects")
                        .relative()
                        .flex()
                        .items_center()
                        .h(px(32.))
                        .pl(px(36.))
                        .pr(px(12.))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                        .on_click(move |_, _, cx| {
                            clear.update(cx, |d, cx| {
                                d.filter.clear();
                                cx.notify();
                            });
                        })
                        .child(
                            ui::text(
                                faces,
                                format!(
                                    "{} · ",
                                    crate::tr_with(
                                        "%{n} in other projects hidden",
                                        &[("n", &proj.hidden_projects)]
                                    )
                                ),
                            )
                            .text_size(px(crate::style::CAPTION))
                            .text_color(theme::text2()),
                        )
                        .child(
                            ui::text(faces, crate::tr("Clear"))
                                .text_size(px(crate::style::CAPTION))
                                .text_color(theme::role(ColorRole::LinkPrimary)),
                        )
                        .children(kbd_ring(kbd_hproj)),
                ),
            );
        }

        let mut prev_shelf = false;
        for g in [&proj.snoozed, &proj.settled].into_iter().flatten() {
            let kind = g.shelf;
            let label = crate::tr(match kind {
                Shelf::Snoozed => "Snoozed",
                _ => "Settled",
            });
            let toggle_desk = desk.clone();
            let drop_desk = desk.clone();
            let kbd_shelf = selected_id == Some(Row::Shelf(kind).id().as_ref());
            let mut grp = div()
                .id(SharedString::from(format!("shelf-wrap-{kind:?}")))
                .flex()
                .flex_col()
                .when(kind == Shelf::Settled, |g| {
                    g.drag_over::<Dragged>(|st, _, _, _| {
                        st.bg(theme::role(ColorRole::LayerHover01))
                            .shadow(drop_frame())
                    })
                    .on_drop(move |d: &Dragged, _, cx| {
                        drop_desk.update(cx, |this, cx| this.dropped(d.key, &Row::Shelf(kind), cx));
                    })
                })
                .child(
                    div()
                        .relative()
                        .child(
                            SidebarShelfHeader::new(
                                SharedString::from(format!("sb-shelf-{kind:?}")),
                                label,
                            )
                            .count(g.total)
                            .expanded(g.open)
                            .on_toggle(move |_, cx| {
                                toggle_desk.update(cx, |this, cx| this.toggle_shelf(kind, cx));
                            }),
                        )
                        .children(kbd_ring(kbd_shelf)),
                );
            if g.open {
                for s in &g.shown {
                    let meta = (kind == Shelf::Snoozed)
                        .then(|| {
                            s.meta
                                .flags
                                .snoozed
                                .map(|t| when::said_at(store::time(t), now, self.settings.twelve))
                        })
                        .flatten();
                    let kbd = selected_id == Some(Row::Session(s.key).id().as_ref());
                    grp = grp.child(self.thread_item(
                        faces,
                        s,
                        meta,
                        kind == Shelf::Settled,
                        kbd,
                        kbd_menu,
                        selected_origin,
                        &desk,
                        window,
                        cx,
                    ));
                }
                if g.total > g.shown.len() {
                    let rest = (g.total - g.shown.len()).min(SETTLED_MORE);
                    let more_desk = desk.clone();
                    let kbd_more = selected_id == Some(Row::More.id().as_ref());
                    grp = grp.child(
                        div()
                            .id("sb-settled-more")
                            .relative()
                            .flex()
                            .items_center()
                            .h(px(32.))
                            .pl(px(36.))
                            .pr(px(12.))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                            .on_click(move |_, _, cx| {
                                more_desk.update(cx, |d, cx| {
                                    d.settled_shown = d.settled_shown.max(SETTLED) + SETTLED_MORE;
                                    cx.notify();
                                });
                            })
                            .child(
                                ui::text(faces, crate::tr_with("Show %{n} more", &[("n", &rest)]))
                                    .text_size(px(crate::style::CAPTION))
                                    .text_color(theme::role(ColorRole::LinkPrimary)),
                            )
                            .children(kbd_ring(kbd_more)),
                    );
                }
            }
            push_group(&mut groups, prev_shelf, div().child(grp));
            prev_shelf = true;
        }

        groups
    }

    /// One quiet `.sb-pnote` line under a project's threads (`SidebarStates`
    /// cells 9–11): what was archived as it was added, or found since, with
    /// **Review** to bring them in; a moved folder; or, with none, **New thread**.
    fn project_note(
        &self,
        faces: &Faces,
        folder: &Place,
        shown: usize,
        kbd_selected: bool,
        desk: &Entity<Self>,
    ) -> Option<gpui::Stateful<Div>> {
        let (words, act) = self.bring_note(folder, shown)?;
        let act = act.filter(|_| !self.is_read_only_host(folder.host));
        let has_act = act.is_some();
        let note_id = SharedString::from(format!(
            "pnote-{}-{}",
            folder.host.0,
            folder.folder.display()
        ));
        let link = act.map(|act| {
            let (d, p) = (desk.clone(), folder.clone());
            div()
                .id(SharedString::from(format!(
                    "pnote-act-{}-{}",
                    folder.host.0,
                    folder.folder.display()
                )))
                .flex_none()
                .cursor_pointer()
                .text_color(theme::role(ColorRole::LinkPrimary))
                .hover(gpui::Styled::underline)
                .on_click(move |_, window, cx| {
                    d.update(cx, |d, cx| match act {
                        crate::desk::bring::NoteAct::Review => d.bring_threads(&p, window, cx),
                        crate::desk::bring::NoteAct::NewThread => d.new_in(p.clone(), window, cx),
                    });
                })
                .child(crate::tr(match act {
                    crate::desk::bring::NoteAct::Review => "Review",
                    crate::desk::bring::NoteAct::NewThread => "New thread",
                }))
        });
        let text = if link.is_some() {
            format!("{words} ·")
        } else {
            words
        };
        Some(
            div()
                .id(note_id)
                .relative()
                .flex()
                .items_center()
                .gap(px(4.))
                .h(px(28.))
                .pl(px(38.))
                .pr(px(12.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(crate::style::CAPTION))
                .line_height(px(crate::style::caption_line()))
                .font_family(faces.ui.clone())
                .text_color(theme::role(ColorRole::TextHelper))
                .hover(|s| s.text_color(theme::role(ColorRole::TextSecondary)))
                .child(div().min_w(px(0.)).truncate().child(text))
                .children(link)
                .children(kbd_ring(kbd_selected && has_act)),
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "each argument names one distinct fact of the server header row"
    )]
    fn render_server_header(
        &self,
        faces: &Faces,
        host: Host,
        name: &str,
        up: &Up,
        version: Option<&str>,
        open: bool,
        kbd_selected: bool,
        kbd_reach: bool,
        kbd_menu: Option<&KbdMenu>,
        selected_origin: &Rc<Cell<Point<gpui::Pixels>>>,
        desk: &Entity<Self>,
    ) -> Div {
        let _ = self;
        let (state, label, why) = match up {
            Up::On => (ServerState::Online, crate::tr("Online"), None),
            Up::Reaching => (ServerState::Reaching, crate::tr("Reaching"), None),
            Up::Lost(w) => (ServerState::Offline, crate::tr("Offline"), Some(w.clone())),
            Up::Refused(w) => (
                ServerState::TurnedAway,
                crate::tr("Turned away"),
                Some(w.clone()),
            ),
        };
        let show_reach_again = matches!(up, Up::Refused(_));
        let (toggle_desk, reach_desk, menu_desk) = (desk.clone(), desk.clone(), desk.clone());
        let id_str = Row::Server(host).id();
        let menu_open = kbd_menu
            .filter(|(id, _, _)| id == id_str.as_ref())
            .map(|(_, pos, m)| (*pos, m.clone()));

        let body: AnyElement = if let Some(reason) = why {
            // `AppSidebar.dc.html`: offline and turned-away servers keep a
            // single-line `.sb-mrow` header (full detail in tooltip); turned-away
            // (`Up::Refused`) also renders `"Reach %{name} again"` below at 60px.
            let kind = machine_kind(host, name);
            let tip = if reason.trim().is_empty() {
                format!("{name} · {label}")
            } else {
                format!("{name} · {label} · {reason}")
            };
            div()
                .id(SharedString::from(format!("sb-server-{}", host.0)))
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(32.))
                .px(px(12.))
                .cursor_pointer()
                .hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                .tooltip(ui::tip(tip))
                .on_click(move |_, _, cx| {
                    toggle_desk.update(cx, |d, cx| d.toggle_server_open(host, cx));
                })
                .child(
                    CarbonGlyph::carbon(CarbonIcon::ChevronDown)
                        .size_length(px(14.))
                        .color(theme::role(ColorRole::IconSecondary))
                        .rotate(radians(if open {
                            0.
                        } else {
                            -std::f32::consts::FRAC_PI_2
                        }))
                        .flex_none(),
                )
                .child(
                    kind.icon()
                        .size_length(px(16.))
                        .color(theme::role(ColorRole::IconSecondary))
                        .flex_none(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .type_style(TypeStyle::Label01)
                        .weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(name.to_uppercase()),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.))
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(
                            ConnectionStatusDot::new(state.connection())
                                .id(SharedString::from(format!("sb-sdot-{}", host.0)))
                                .label(label.clone()),
                        )
                        .child(label),
                )
                .into_any_element()
        } else {
            let mut header = ServerHeader::new(
                SharedString::from(format!("sb-server-{}", host.0)),
                name.to_uppercase(),
            )
            .kind(machine_kind(host, name))
            .state(state)
            .state_label(label)
            .expanded(open)
            .on_toggle(move |_, cx| {
                toggle_desk.update(cx, |d, cx| d.toggle_server_open(host, cx));
            });
            if let Some(v) = version {
                header = header.version(v.to_owned());
            }
            header.into_any_element()
        };

        let reach_row = show_reach_again.then(|| {
            let reach_text = crate::tr_with("Reach %{name} again", &[("name", &name)]);
            div()
                .id(SharedString::from(format!("sb-reach-{}", host.0)))
                .relative()
                .flex()
                .items_center()
                .h(px(24.))
                .pl(px(60.))
                .pr(px(12.))
                .cursor_pointer()
                .hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                .on_click(move |_, _, cx| {
                    reach_desk.update(cx, |d, cx| d.reach_again(host, cx));
                })
                .child(
                    ui::text(faces, reach_text)
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(crate::style::CAPTION))
                        .line_height(px(crate::style::caption_line()))
                        .text_color(theme::role(ColorRole::LinkPrimary))
                        .hover(gpui::Styled::underline),
                )
                .children(kbd_ring(kbd_reach))
        });

        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .child(body)
                    .children(kbd_anchor(kbd_selected, selected_origin))
                    .children(kbd_ring(kbd_selected))
                    .children(menu_open.map(|(pos, m)| {
                        deferred(anchored().position(pos).anchor(Anchor::TopLeft).child(m))
                            .with_priority(1)
                    }))
                    .context_menu(move |menu, window, cx| {
                        Desk::side_menu(&menu_desk, &id_str, menu, window, cx)
                    }),
            )
            .children(reach_row)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "each argument names one distinct fact of the project header row"
    )]
    fn project_header(
        &self,
        faces: &Faces,
        folder: &Place,
        counts: FolderCounts,
        open: bool,
        badge: Option<EnvironmentBadge>,
        kbd_selected: bool,
        kbd_menu: Option<&KbdMenu>,
        selected_origin: &Rc<Cell<Point<gpui::Pixels>>>,
        desk: &Entity<Self>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if matches!(&self.renaming, Some(Renaming::Project(f)) if f == folder) {
            return div()
                .flex()
                .items_center()
                .h(px(32.))
                .pl(px(36.))
                .pr(px(8.))
                .child(self.rename_field(window, cx));
        }

        let project_name = self.project_name(folder);
        let group = SharedString::from(format!(
            "prow-{}-{}",
            folder.host.0,
            folder.folder.display()
        ));
        let row_id = Row::Project(folder.clone()).id();
        let menu_open = kbd_menu
            .filter(|(id, _, _)| id == row_id.as_ref())
            .map(|(_, pos, m)| (*pos, m.clone()));
        let (toggle_desk, add_desk, menu_desk) = (desk.clone(), desk.clone(), desk.clone());
        let (toggle_folder, add_folder) = (folder.clone(), folder.clone());
        let new_tip = crate::tr_with("New thread in %{name}", &[("name", &project_name)]);

        let mut header = ProjectFolderHeader::new(group, project_name)
            .counts(counts)
            .pinned(self.prefs(folder).pinned)
            .expanded(open)
            .on_toggle(move |_, cx| {
                toggle_desk.update(cx, |d, cx| d.toggle_project_open(&toggle_folder, cx));
            });
        if !self.is_read_only_host(folder.host) {
            header = header
                .new_thread_label(new_tip)
                .on_new_thread(move |window, cx| {
                    add_desk.update(cx, |d, cx| d.new_in(add_folder.clone(), window, cx));
                });
        }
        if let Some(ProjectIcon::Picture(path)) = self.icon_of(folder) {
            header = header.favicon(path);
        }
        if let Some(env) = badge {
            header = header.environment(env);
        }

        let branch_line = self
            .settings
            .two_line_projects
            .then(|| {
                self.sessions
                    .all
                    .iter()
                    .filter(|s| {
                        self.listed_under(&Place::project_of(s)) == *folder && self.listed_now(s)
                    })
                    .max_by_key(|s| self.sorted_at(s))
                    .and_then(|s| s.branch.clone())
            })
            .flatten();

        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .child(header)
                    .children(kbd_anchor(kbd_selected, selected_origin))
                    .children(kbd_ring(kbd_selected))
                    .children(menu_open.map(|(pos, m)| {
                        deferred(anchored().position(pos).anchor(Anchor::TopLeft).child(m))
                            .with_priority(1)
                    }))
                    .context_menu(move |menu, window, cx| {
                        Desk::side_menu(&menu_desk, &row_id, menu, window, cx)
                    }),
            )
            .when_some(branch_line, |d, branch| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .h(px(18.))
                        .pl(px(36.))
                        .pr(px(12.))
                        .child(
                            CarbonGlyph::carbon(CarbonIcon::Branch)
                                .size_length(px(12.))
                                .color(theme::faint())
                                .flex_none(),
                        )
                        .child(
                            ui::mono(faces, branch)
                                .min_w(px(0.))
                                .truncate()
                                .text_size(px(crate::style::CAPTION))
                                .text_color(theme::faint()),
                        ),
                )
            })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "each argument names one distinct fact of the thread row"
    )]
    fn thread_item(
        &self,
        faces: &Faces,
        s: &Session,
        meta_override: Option<String>,
        accept_drop: bool,
        kbd_selected: bool,
        kbd_menu: Option<&KbdMenu>,
        selected_origin: &Rc<Cell<Point<gpui::Pixels>>>,
        desk: &Entity<Self>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let key = s.key;
        let row_id = Row::Session(key).id();
        if self.renaming == Some(Renaming::Session { key, here: false }) {
            return div()
                .flex()
                .items_center()
                .h(px(32.))
                .pl(px(36.))
                .pr(px(8.))
                .child(self.rename_field(window, cx));
        }

        let active = self.current == Some(key);
        let selected = self.chosen.contains(&key) || self.sweep.contains(&key);
        let highlighted = active || selected;
        let unread = s.meta.flags.unread;
        let now = SystemTime::now();

        let status_glyph = glyph(Glyph::of(s), key);

        let meta_color = if highlighted {
            theme::text2()
        } else {
            theme::faint()
        };
        // `AppSidebar.dc.html:33-38`: the agent is its 12px logo at the head
        // of the meta line, never its name.
        let meta_text = meta_override.unwrap_or_else(|| self.thread_meta_line(s));

        let title_str = s.shown_title().to_owned();
        let title_color = if highlighted || unread {
            theme::text()
        } else {
            theme::text2()
        };
        let title_el = ui::text(faces, title_str.clone())
            .min_w(px(0.))
            .truncate()
            .text_size(px(crate::style::BODY))
            .line_height(px(crate::style::prose_line()))
            .weight(if unread {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .text_color(title_color);

        let jump = self
            .side_order
            .iter()
            .position(|k| *k == key)
            .filter(|n| self.numbers_shown && *n < 9);
        let working_elapsed = (lists::status(s) == Some(lists::Status::Working))
            .then(|| {
                now.duration_since(s.meta.updated)
                    .ok()
                    .map(|d| fmt_elapsed(d.as_secs()))
            })
            .flatten();
        let right_text: AnyElement = if let Some(n) = jump {
            Kbd::new(crate::keys::numbered(n + 1)).into_any_element()
        } else {
            let t = working_elapsed.unwrap_or_else(|| compact(lists::used(s), now));
            ui::text(faces, t)
                .text_size(px(crate::style::CAPTION))
                .text_color(meta_color)
                .into_any_element()
        };

        let pinned = s.meta.flags.pinned.is_some();

        let mut tip = format!(
            "{}\n{} · {}",
            s.meta.title,
            self.name_of(&s.meta.agent),
            Desk::shown(&s.meta.folder)
        );
        if let Some(b) = &s.branch {
            tip.push_str(" · ");
            tip.push_str(b);
        }
        if s.elsewhere {
            tip.push('\n');
            tip.push_str(&crate::tr(
                "Open in another process too, such as a terminal",
            ));
        }
        if let Some(said) = s.items.iter().rev().find_map(|i| match i {
            Item::Agent(t) => Some(gist(t)).filter(|g| !g.is_empty()),
            _ => None,
        }) {
            tip.push_str("\n\n");
            tip.push_str(&said);
        }

        let read_only = self.is_read_only_host(s.host);
        let can_drag = !read_only && self.can_organize_session(s);
        let can_drop = !read_only && accept_drop;
        let shut = self.session_shut(s);
        let group = SharedString::from(format!("srow-{key}"));
        let dragged = Dragged {
            key,
            title: SharedString::from(ui::fit(&title_str, 40)),
        };
        let (click, drop, files, menu_desk) =
            (desk.clone(), desk.clone(), desk.clone(), desk.clone());
        let (over, up, up_out) = (desk.clone(), desk.clone(), desk.clone());
        let menu_open = kbd_menu
            .filter(|(id, _, _)| id == row_id.as_ref())
            .map(|(_, pos, m)| (*pos, m.clone()));

        div().child(
            div()
                .id(group.clone())
                .group(group)
                .relative()
                .flex()
                .w_full()
                .items_start()
                .gap(px(8.))
                .min_h(px(36.))
                .px(px(12.))
                .py(px(2.))
                .cursor_pointer()
                .when(highlighted, |d| {
                    d.bg(theme::role(ColorRole::LayerSelected01)).child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(3.))
                            .bg(theme::role(ColorRole::BorderInteractive)),
                    )
                })
                .when(!highlighted, |d| {
                    d.hover(|st| st.bg(theme::role(ColorRole::LayerHover01)))
                })
                .children(kbd_anchor(kbd_selected, selected_origin))
                .children(kbd_ring(kbd_selected))
                .children(menu_open.map(|(pos, m)| {
                    deferred(anchored().position(pos).anchor(Anchor::TopLeft).child(m))
                        .with_priority(1)
                }))
                .tooltip(ui::tip(tip))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .w(px(16.))
                        .h(px(crate::style::prose_line()))
                        .child(status_glyph),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(title_el)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .min_w(px(0.))
                                .min_h(px(crate::style::caption_line()))
                                .child(ui::mark(faces, &self.mark_of(&s.meta.agent), 12.))
                                .when(!meta_text.is_empty(), |d| {
                                    d.child(
                                        ui::text(faces, meta_text)
                                            .min_w(px(0.))
                                            .truncate()
                                            .text_size(px(crate::style::CAPTION))
                                            .line_height(px(crate::style::caption_line()))
                                            .text_color(meta_color),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.))
                        .h(px(crate::style::prose_line()))
                        .when(pinned, |d| {
                            d.child(
                                CarbonGlyph::carbon(CarbonIcon::PinFilled)
                                    .size_length(px(12.))
                                    .color(theme::muted()),
                            )
                        })
                        .when(s.elsewhere, |d| {
                            d.child(
                                CarbonGlyph::carbon(CarbonIcon::Terminal)
                                    .size_length(px(12.))
                                    .color(theme::muted()),
                            )
                        })
                        .child(right_text),
                )
                .on_click(move |e, window, cx| {
                    click.update(cx, |this, cx| this.side_click(key, e, window, cx));
                })
                .when(!read_only, move |row| {
                    row.on_mouse_move(move |e: &gpui::MouseMoveEvent, _, cx| {
                        if e.pressed_button == Some(gpui::MouseButton::Left) {
                            over.update(cx, |d, cx| d.sweep_over(key, cx));
                        }
                    })
                    .on_mouse_up(gpui::MouseButton::Left, move |_, _, cx| {
                        up.update(cx, Desk::sweep_end);
                    })
                    .on_mouse_up_out(gpui::MouseButton::Left, move |_, _, cx| {
                        up_out.update(cx, Desk::sweep_end);
                    })
                    .when(can_drag, move |r| {
                        r.on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
                    })
                    .when(can_drop, move |r| {
                        r.drag_over::<Dragged>(|st, _, _, _| {
                            st.bg(theme::role(ColorRole::LayerHover01))
                                .shadow(drop_frame())
                        })
                        .on_drop(move |d: &Dragged, _, cx| {
                            drop.update(cx, |this, cx| this.dropped(d.key, &Row::Session(key), cx));
                        })
                    })
                })
                .when(!shut, move |row| {
                    row.drag_over::<gpui::ExternalPaths>(|st, _, _, _| {
                        st.bg(theme::role(ColorRole::LayerHover01))
                    })
                    .on_drop(move |p: &gpui::ExternalPaths, window, cx| {
                        files.update(cx, |this, cx| {
                            this.show(key, window, cx);
                            this.drop_files(p.paths(), window, cx);
                        });
                    })
                })
                .context_menu(move |menu, window, cx| {
                    Desk::side_menu(&menu_desk, &row_id, menu, window, cx)
                }),
        )
    }

    fn pinned_meta_line(&self, s: &Session) -> String {
        let mut parts = vec![self.project_name(&Place::project_of(s))];
        let rest = self.thread_meta_line(s);
        if !rest.is_empty() {
            parts.push(rest);
        }
        parts.join(" · ")
    }

    fn thread_meta_line(&self, s: &Session) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(server) = self.server_chip(s.host).filter(|_| s.host != Host::HERE) {
            parts.push(server.to_owned());
        }
        if matches!(
            lists::status(s),
            Some(lists::Status::Failed | lists::Status::Limited)
        ) {
            let reason = match &s.state {
                State::Broken(why) if !why.trim().is_empty() => ui::fit(why.trim(), 24),
                _ => crate::tr(lists::status(s).map_or("Failed", lists::Status::word)).to_string(),
            };
            parts.push(reason);
        } else if let Some(pr) = &s.git.pr {
            parts.push(format!("PR #{} {}", pr.number, pr.state));
        } else if let Some(link) = (s.meta.links.iter()).find(|l| l.kind == crate::github::Kind::Pr)
        {
            parts.push(format!("PR #{}", link.number));
        }
        if !s.meta.tags.is_empty() {
            parts.push(
                s.meta
                    .tags
                    .iter()
                    .map(|t| format!("#{t}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        parts.join(" · ")
    }

    pub(crate) fn dropped(&mut self, moved: u64, on: &Row, cx: &mut Context<Self>) {
        if !self
            .sessions
            .at(moved)
            .is_some_and(|s| !self.is_read_only_host(s.host) && self.can_organize_session(s))
        {
            return;
        }
        if matches!(on, Row::Session(k) if *k == moved) {
            return;
        }
        if match on {
            Row::Session(key) => self
                .sessions
                .at(*key)
                .is_some_and(|s| self.is_read_only_host(s.host)),
            Row::Project(place) => self.is_read_only_host(place.host),
            _ => false,
        } {
            return;
        }
        let flags = |key: u64| self.sessions.at(key).map(|s| s.meta.flags.clone());
        match on {
            Row::Shelf(Shelf::Settled) => self.undoable(lists::Undone::Settle, &[moved], cx),
            Row::Session(key) if flags(*key).is_some_and(|f| f.settled.is_some()) => {
                self.undoable(lists::Undone::Settle, &[moved], cx);
            }
            Row::Session(key) if flags(*key).is_some_and(|f| f.pinned.is_some()) => {
                if let Some(s) = self.sessions.at_mut(moved) {
                    s.meta.flags.settled = None;
                    s.meta.flags.snoozed = None;
                }
                self.move_session(moved, *key, cx);
            }
            Row::Shelf(Shelf::Pinned) => {
                let next_pin = self
                    .sessions
                    .all
                    .iter()
                    .filter(|s| s.meta.flags.settled.is_none())
                    .filter_map(|s| s.meta.flags.pinned)
                    .max()
                    .unwrap_or(0)
                    + 1;
                self.mark(moved, cx, |f| {
                    if f.pinned.is_none() || f.settled.is_some() {
                        f.pinned = Some(next_pin);
                    }
                    f.settled = None;
                    f.snoozed = None;
                });
            }
            Row::Project(place) => {
                let can_move = place.folder != self.scratch_dir(place.host)
                    && !self.is_read_only_host(place.host)
                    && self
                        .sessions
                        .at(moved)
                        .is_some_and(|s| s.host == place.host && self.can_organize_session(s));
                if can_move {
                    self.move_session_to_project(moved, &place.folder);
                    self.mark(moved, cx, |f| {
                        f.pinned = None;
                        f.settled = None;
                        f.snoozed = None;
                    });
                }
            }
            Row::Session(key) => {
                let target = self
                    .sessions
                    .at(*key)
                    .map(|t| (t.host, t.meta.project.clone(), t.meta.flags.snoozed));
                let Some((thost, tproj, tsnoozed)) = target else {
                    return;
                };
                if tsnoozed.is_some()
                    || tproj == self.scratch_dir(thost)
                    || self.is_read_only_host(thost)
                    || self.sessions.at(moved).is_none_or(|s| s.host != thost)
                {
                    return;
                }
                self.move_session_to_project(moved, &tproj);
                if let Some(s) = self.sessions.at_mut(moved) {
                    s.meta.flags.settled = None;
                    s.meta.flags.snoozed = None;
                }
                self.move_session(moved, *key, cx);
            }
            Row::Server(_)
            | Row::ReachAgain(_)
            | Row::ProjectNote(_)
            | Row::ProjectMore(_)
            | Row::HiddenTags(_)
            | Row::HiddenProjects
            | Row::Shelf(Shelf::Snoozed | Shelf::NeedsYou)
            | Row::More => {}
        }
    }

    fn move_session_to_project(&mut self, key: u64, folder: &std::path::PathBuf) {
        let mut changed_folder = false;
        if let Some(s) = self.sessions.at_mut(key)
            && s.meta.project != *folder
        {
            s.meta.project.clone_from(folder);
            if s.meta.worktree.is_none() {
                s.meta.folder.clone_from(folder);
                s.meta.git_repo = None;
                s.branch = None;
                s.ran_on = None;
                s.repo = false;
                s.git = crate::git::View::default();
                s.set_total(None);
                s.scripts.clear();
                changed_folder = true;
            }
        }
        if changed_folder {
            self.look(key);
            if self.current == Some(key) {
                self.want_offers_for(key);
            }
        }
    }

    pub(crate) fn side_key(
        &mut self,
        k: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if k.modifiers.modified() {
            return false;
        }
        let (ix, row, is_folder, is_open, len) = {
            let tree = self.side.read(cx);
            let len = tree_len(tree);
            let ix = tree.selected_index();
            let entry = tree.selected_entry();
            let row = entry.and_then(|e| Row::of(&e.item().id));
            let is_folder = entry.is_some_and(gpui::base::TreeEntry::is_folder);
            let is_open = entry.is_some_and(gpui::base::TreeEntry::is_expanded);
            (ix, row, is_folder, is_open, len)
        };
        match k.key.as_str() {
            "up" if len > 0 => {
                let next = ix.unwrap_or(0).checked_sub(1).unwrap_or(len - 1);
                self.side
                    .update(cx, |tree, cx| tree.set_selected_index(Some(next), cx));
            }
            "down" if len > 0 => {
                let next = match ix {
                    Some(i) if i + 1 < len => i + 1,
                    _ => 0,
                };
                self.side
                    .update(cx, |tree, cx| tree.set_selected_index(Some(next), cx));
            }
            "left" if is_folder && is_open => {
                if let Some(r) = row {
                    self.side_folded(&r.id(), false, cx);
                }
            }
            "right" if is_folder && !is_open => {
                if let Some(r) = row {
                    self.side_folded(&r.id(), true, cx);
                }
            }
            "enter" | "space" => match row {
                Some(Row::Session(key)) => self.show(key, window, cx),
                Some(Row::ReachAgain(host)) => self.reach_again(host, cx),
                Some(Row::ProjectNote(folder)) => {
                    if self.is_read_only_host(folder.host) {
                        return false;
                    }
                    let shown = self
                        .sidebar_projection(store::secs(SystemTime::now()))
                        .machines
                        .iter()
                        .flat_map(|m| &m.projects)
                        .find(|p| p.folder == folder)
                        .map_or(0, |p| p.sessions.len());
                    if let Some((_, Some(act))) = self.bring_note(&folder, shown) {
                        match act {
                            crate::desk::bring::NoteAct::Review => {
                                self.bring_threads(&folder, window, cx);
                            }
                            crate::desk::bring::NoteAct::NewThread => {
                                self.new_in(folder, window, cx);
                            }
                        }
                    }
                }
                Some(Row::ProjectMore(folder)) => {
                    self.expanded.insert(proj_all_key(&folder));
                }
                Some(Row::HiddenTags(_)) => self.set_tag_filter(Vec::new(), cx),
                Some(Row::HiddenProjects) => self.filter.clear(),
                Some(Row::More) => {
                    self.settled_shown = self.settled_shown.max(SETTLED) + SETTLED_MORE;
                }
                Some(r) if is_folder => self.side_folded(&r.id(), !is_open, cx),
                _ => return false,
            },
            "f2" => match row {
                Some(Row::Session(key)) => {
                    if self
                        .sessions
                        .at(key)
                        .is_some_and(|s| self.is_read_only_host(s.host))
                    {
                        return false;
                    }
                    self.begin_rename(Renaming::Session { key, here: false }, window, cx);
                }
                Some(Row::Project(folder)) => {
                    if self.is_read_only_host(folder.host) {
                        return false;
                    }
                    self.begin_rename(Renaming::Project(folder), window, cx);
                }
                _ => return false,
            },
            "home" | "end" if len > 0 => {
                let to = if k.key == "home" { 0 } else { len - 1 };
                self.side
                    .update(cx, |tree, cx| tree.set_selected_index(Some(to), cx));
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(crate) fn command_held(&mut self, held: bool, cx: &mut Context<Self>) {
        if !held {
            if self.numbers_shown {
                self.numbers_shown = false;
                cx.notify();
            }
            self.command_down = None;
            return;
        }
        if self.command_down.is_some() {
            return;
        }
        let at = std::time::Instant::now();
        self.command_down = Some(at);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(200))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.command_down == Some(at) {
                    this.numbers_shown = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn side_click(
        &mut self,
        key: u64,
        e: &gpui::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = e.modifiers();
        if m.platform {
            if !self.chosen.remove(&key) {
                self.chosen.insert(key);
            }
        } else if m.shift
            && let Some(&from) = self.chosen.last().or(self.current.as_ref())
        {
            let at = |k: u64| self.side_order.iter().position(|o| *o == k);
            if let (Some(a), Some(b)) = (at(from), at(key)) {
                let run = self.side_order[a.min(b)..=a.max(b)].to_vec();
                self.chosen.extend(run);
            }
        } else {
            self.chosen.clear();
            self.show(key, window, cx);
        }
        cx.notify();
    }

    pub(crate) fn rename_field(&self, window: &Window, cx: &gpui::App) -> gpui::Div {
        fields::line_input(
            &self.rename,
            false,
            fields::field_fill(false),
            Some(crate::tr("Name")),
            window,
            cx,
        )
    }
}

fn kbd_anchor(on: bool, origin: &Rc<Cell<Point<gpui::Pixels>>>) -> Option<AnyElement> {
    on.then(|| {
        let cell = origin.clone();
        gpui::canvas(
            move |bounds, _, _| {
                cell.set(point(bounds.origin.x + px(12.), bounds.bottom_left().y));
            },
            |_, (), _, _| (),
        )
        .absolute()
        .inset_0()
        .into_any_element()
    })
}

fn tree_len(tree: &TreeState) -> usize {
    if tree.entry(0).is_none() {
        return 0;
    }
    let mut hi = 1usize;
    while hi < usize::MAX && tree.entry(hi).is_some() {
        hi = hi.saturating_mul(2);
    }
    let mut lo = hi / 2;
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if tree.entry(mid).is_some() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo + 1
}

fn folder_counts(sessions: &[&Session]) -> FolderCounts {
    let mut c = FolderCounts::default();
    for s in sessions {
        match lists::status(s) {
            Some(lists::Status::Failed | lists::Status::Limited) => c.failed += 1,
            Some(lists::Status::Working) => c.working += 1,
            Some(lists::Status::Done | lists::Status::Woke) | None => c.done += 1,
            // What needs you is counted on its own shelf, not again here.
            Some(lists::Status::Approval | lists::Status::SignIn | lists::Status::Plan) => {}
        }
    }
    c
}

fn kbd_ring(on: bool) -> Option<Div> {
    on.then(|| {
        div()
            .absolute()
            .inset_0()
            .border_2()
            .border_color(theme::role(ColorRole::Focus))
    })
}

fn machine_kind(host: Host, name: &str) -> MachineKind {
    if host == Host::HERE {
        return MachineKind::Laptop;
    }
    let low = name.to_lowercase();
    if low.contains("book") || low.contains("laptop") {
        MachineKind::Laptop
    } else if low.contains("studio") || low.contains("imac") || low.contains("mac") {
        MachineKind::Desktop
    } else {
        MachineKind::Server
    }
}

fn connection_status(up: &Up) -> ConnectionStatus {
    match up {
        Up::On => ConnectionStatus::Connected,
        Up::Reaching => ConnectionStatus::Connecting,
        Up::Lost(_) => ConnectionStatus::Offline,
        Up::Refused(_) => ConnectionStatus::Error,
    }
}

fn drop_frame() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: theme::role(ColorRole::BorderInteractive),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(2.),
        inset: true,
    }]
}

pub(crate) fn side_tree(window: &mut Window, cx: &mut Context<Desk>) -> Entity<TreeState> {
    let _ = window;
    let tree = cx.new(|cx| TreeState::new(cx));
    cx.subscribe(
        &tree,
        |this, _, e: &gpui::component::tree::TreeEvent, cx| match e {
            gpui::component::tree::TreeEvent::Expanded(id) => this.side_folded(id, true, cx),
            gpui::component::tree::TreeEvent::Collapsed(id) => this.side_folded(id, false, cx),
        },
    )
    .detach();
    tree
}

/// What leads a thread in a list (the sidebar, ⌘K): where it stands,
/// else whether it is a draft, unread, or idle read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Glyph {
    Working,
    NeedsYou,
    Failed,
    Draft,
    Unread,
    Done,
    New,
}

impl Glyph {
    pub(crate) fn of(s: &Session) -> Self {
        match lists::status(s) {
            Some(lists::Status::Working) => Self::Working,
            Some(lists::Status::Approval | lists::Status::SignIn | lists::Status::Plan) => {
                Self::NeedsYou
            }
            Some(lists::Status::Failed | lists::Status::Limited) => Self::Failed,
            Some(lists::Status::Done) => Self::Done,
            _ if s.is_draft() => Self::Draft,
            _ if s.meta.flags.unread => Self::Unread,
            _ => Self::New,
        }
    }
}

/// The glyph `g` drawn, 16px; `key` keeps a spinner turning across frames.
pub(crate) fn glyph(g: Glyph, key: u64) -> AnyElement {
    let carbon = |icon, color| {
        CarbonGlyph::carbon(icon)
            .size_length(px(16.))
            .color(color)
            .into_any_element()
    };
    match g {
        Glyph::Working => Spin::new(SharedString::from(format!("spin-{key}"))).into_any_element(),
        Glyph::NeedsYou => carbon(
            CarbonIcon::WarningFilled,
            theme::role(ColorRole::SupportWarning),
        ),
        Glyph::Failed => carbon(
            CarbonIcon::ErrorFilled,
            theme::role(ColorRole::SupportError),
        ),
        Glyph::Draft => carbon(CarbonIcon::Edit, theme::muted()),
        Glyph::Unread => div()
            .size(px(8.))
            .rounded_full()
            .bg(theme::role(ColorRole::Interactive))
            .into_any_element(),
        Glyph::Done => carbon(
            CarbonIcon::CheckmarkFilled,
            theme::role(ColorRole::IconSecondary),
        ),
        Glyph::New => carbon(CarbonIcon::Chat, theme::role(ColorRole::IconSecondary)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_leads_with_where_it_stands_before_anything_else() {
        let mut s = Session::new(1, "codex", "/p".into());
        assert_eq!(Glyph::of(&s), Glyph::Draft);
        s.state = State::Working;
        assert_eq!(Glyph::of(&s), Glyph::Working);
        s.state = State::Broken("exit 1".into());
        s.meta.flags.unread = true;
        assert_eq!(Glyph::of(&s), Glyph::Failed);
        s.state = State::Idle;
        s.items.push(Item::You("hi".into()));
        assert_eq!(Glyph::of(&s), Glyph::Done);
        s.meta.flags.unread = false;
        assert_eq!(Glyph::of(&s), Glyph::New);
    }

    #[test]
    fn a_project_does_not_count_again_what_needs_you_counts() {
        let mut asks = Session::new(1, "codex", "/p".into());
        asks.state = State::SignIn;
        let mut broke = Session::new(2, "codex", "/p".into());
        broke.state = State::Broken("exit 1".into());
        let c = folder_counts(&[&asks, &broke]);
        assert_eq!((c.needs_you, c.failed), (0, 1));
    }

    #[test]
    fn a_thread_not_opened_yet_shows_how_its_last_turn_ended() {
        let meta = Session::new(1, "codex", "/p".into()).meta;
        let s = Session::stored(1, Host::HERE, meta.clone());
        assert_eq!(Glyph::of(&s), Glyph::New);
        let mut failed = meta;
        failed.flags.failed = true;
        let s = Session::stored(2, Host::HERE, failed);
        assert_eq!(Glyph::of(&s), Glyph::Failed);
    }

    #[test]
    fn each_row_reads_back_from_its_id() {
        for row in [
            Row::Server(Host(3)),
            Row::ReachAgain(Host(3)),
            Row::Project(Place::new(Host(2), "/a/b: c")),
            Row::ProjectNote(Place::new(Host(2), "/a/b: c")),
            Row::ProjectMore(Place::new(Host(2), "/a/b: c")),
            Row::HiddenTags(Place::new(Host(2), "/a/b: c")),
            Row::HiddenProjects,
            Row::Session(42),
            Row::Shelf(Shelf::Pinned),
            Row::Shelf(Shelf::NeedsYou),
            Row::Shelf(Shelf::Snoozed),
            Row::Shelf(Shelf::Settled),
            Row::More,
        ] {
            assert_eq!(Row::of(&row.id()), Some(row));
        }
    }

    #[test]
    fn shelf_defaults_keep_pinned_and_needs_you_open_and_others_folded() {
        let mut expanded = std::collections::HashSet::new();
        assert!(shelf_is_open(&expanded, Shelf::Pinned));
        assert!(shelf_is_open(&expanded, Shelf::NeedsYou));
        assert!(!shelf_is_open(&expanded, Shelf::Snoozed));
        assert!(!shelf_is_open(&expanded, Shelf::Settled));
        expanded.insert(shelf_key(Shelf::NeedsYou));
        expanded.insert(shelf_key(Shelf::Settled));
        assert!(!shelf_is_open(&expanded, Shelf::NeedsYou));
        assert!(shelf_is_open(&expanded, Shelf::Settled));
    }

    #[test]
    fn a_time_is_said_in_its_largest_whole_unit() {
        let now = SystemTime::now();
        let ago = |s: u64| compact(now - std::time::Duration::from_secs(s), now);
        assert_eq!(ago(30), "now");
        assert_eq!(ago(300), "5m");
        assert_eq!(ago(3 * 3600), "3h");
        assert_eq!(ago(2 * 86_400), "2d");
    }

    #[test]
    fn side_items_and_grouped_projection_agree_across_shelves_machines_and_tags() {
        use std::collections::HashSet;

        let local = Place::new(Host::HERE, "/local/app");
        let remote = Place::new(Host(1), "/remote/api");

        let mut pinned = Session::new(1, "codex", "/local/app".into());
        pinned.items.push(Item::You("hi".into()));
        pinned.meta.flags.pinned = Some(1);
        pinned.meta.tags = vec!["rust".into()];

        let mut needs = Session::new(2, "codex", "/local/app".into());
        needs.items.push(Item::You("hi".into()));
        needs.state = State::SignIn;
        needs.meta.tags = vec!["rust".into()];

        let mut local_kept = Session::new(3, "codex", "/local/app".into());
        local_kept.items.push(Item::You("hi".into()));
        local_kept.meta.tags = vec!["rust".into()];

        let mut local_filtered = Session::new(4, "codex", "/local/app".into());
        local_filtered.items.push(Item::You("hi".into()));

        let mut remote_kept = Session::new(5, "codex", "/remote/api".into());
        remote_kept.host = Host(1);
        remote_kept.items.push(Item::You("hi".into()));
        remote_kept.meta.tags = vec!["rust".into()];

        let sessions = vec![pinned, needs, local_kept, local_filtered, remote_kept];
        let tag_filter = vec!["rust".to_owned()];
        let expanded = HashSet::new();
        let closed = HashSet::new();
        let listed_under = |p: &Place| p.clone();
        let listed_base = |s: &Session| !s.is_draft();
        let on_top = |s: &Session| lists::needs_you_why(s).is_some();
        let before = |a: &Session, b: &Session| a.key.cmp(&b.key);
        let no_note = |_: &Place, _: usize| false;

        let lost = Up::Lost("sleeping".into());
        let refused = Up::Refused("token expired".into());
        let proj = project_sidebar(&SidebarSource {
            sessions: &sessions,
            machines: vec![
                MachineSlot {
                    host: Host::HERE,
                    name: "This Mac",
                    up: &Up::On,
                    version: Some("0.1.0"),
                },
                MachineSlot {
                    host: Host(1),
                    name: "build-box",
                    up: &Up::On,
                    version: Some("0.1.0"),
                },
                MachineSlot {
                    host: Host(2),
                    name: "empty-mac",
                    up: &lost,
                    version: None,
                },
                MachineSlot {
                    host: Host(3),
                    name: "turned-away-mac",
                    up: &refused,
                    version: None,
                },
            ],
            ordered_projects: vec![(local.clone(), "app".into()), (remote, "api".into())],
            grouping: ProjectGrouping::ByMachine,
            filter: &[],
            tag_filter: &tag_filter,
            expanded: &expanded,
            closed: &closed,
            settled_shown: SETTLED,
            secs: 0,
            listed_under: &listed_under,
            listed_base: &listed_base,
            on_top: &on_top,
            before: &before,
            has_note_act: &no_note,
        });

        // Each paired remote machine appears once: with projects AND at 0 projects.
        let hosts: Vec<Host> = proj.machines.iter().map(|m| m.host).collect();
        assert_eq!(hosts, vec![Host::HERE, Host(1), Host(2), Host(3)]);
        assert_eq!(proj.machines[1].projects.len(), 1);
        assert_eq!(proj.machines[2].projects.len(), 0);
        // Remote server with 0 visible projects stays collapsed (`open == false`).
        assert!(!proj.machines[2].open);
        // Tag filter hides `local_filtered` (key 4) while counting it as hidden_by_tag.
        assert_eq!(proj.machines[0].projects[0].hidden_by_tag, 1);

        let (tree, order) = proj.tree_items();
        // Pinned shelf (`1`) precedes Needs you (`2`), and `mreach:3` is registered
        // only for `Up::Refused` (`Host(3)`), never for `Up::Lost` (`Host(2)`).
        assert_eq!(order, vec![1, 2, 3, 5]);
        let tree_ids: Vec<&str> = tree.iter().map(|i| i.id.as_ref()).collect();
        assert_eq!(
            tree_ids,
            vec![
                "h:pinned", "h:needs", "m:0", "m:1", "m:2", "m:3", "mreach:3"
            ]
        );
        // Local project has session 3 + HiddenTags row in tree.
        assert_eq!(tree[2].children[0].children.len(), 2);
        // Server m:1 has project /remote/api once with session 5; m:2 has 0 projects and is collapsed.
        assert_eq!(tree[3].children.len(), 1);
        assert_eq!(tree[3].children[0].children.len(), 1);
        assert_eq!(tree[4].children.len(), 0);
        assert!(!tree[4].is_expanded());

        // Single-machine ByMachine still renders `THIS MAC` (`m:0`), with `.sb-pnote` action in tree.
        let with_note = |_: &Place, _: usize| true;
        let single = project_sidebar(&SidebarSource {
            sessions: &sessions[..3],
            machines: vec![MachineSlot {
                host: Host::HERE,
                name: "This Mac",
                up: &Up::On,
                version: Some("0.1.0"),
            }],
            ordered_projects: vec![(local, "app".into())],
            grouping: ProjectGrouping::ByMachine,
            filter: &[],
            tag_filter: &[],
            expanded: &expanded,
            closed: &closed,
            settled_shown: SETTLED,
            secs: 0,
            listed_under: &listed_under,
            listed_base: &listed_base,
            on_top: &on_top,
            before: &before,
            has_note_act: &with_note,
        });
        let (single_tree, _) = single.tree_items();
        let single_ids: Vec<&str> = single_tree.iter().map(|i| i.id.as_ref()).collect();
        assert_eq!(single_ids, vec!["h:pinned", "h:needs", "m:0"]);
        let proj_children: Vec<&str> = single_tree[2].children[0]
            .children
            .iter()
            .map(|c| c.id.as_ref())
            .collect();
        assert_eq!(proj_children, vec!["s:3", "pnote:0:/local/app"]);
    }
}
