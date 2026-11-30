//! The column's tabs, as Carbon's `RightPanelTabs` draws them: each thread
//! keeps its own row of surfaces (its diff, its details, its files, one file,
//! your terminals, its pull request, devices, preview, a side chat). One is
//! opened from the + after the tabs (⌘T) or, while that menu is open, by its
//! letter; a tab closes from its close button, ⌘W or the menu; the last one
//! closed opens again with ⇧⌘T.

use gpui::{Context, Keystroke};
use u0ui::{
    components::{
        Button, ButtonSize, ButtonVariant, DropdownMenu, DropdownMenuKind, DropdownMenuSize,
        MenuItem,
    },
    icons::CarbonIcon,
    t3::shell::{RightPanelTabs, SurfaceKind, SurfaceTab},
};

use crate::{
    desk::{Desk, Popup},
    session::Session,
};

/// What a tab of the column shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Surface {
    /// What the session has come to: its context, its plan, what runs
    /// beside it.
    Details,
    /// Its changes as git reads them, and the commits.
    Diff,
    /// The project's files.
    Files,
    /// One file, read.
    File(std::path::PathBuf),
    /// Your terminals beside it.
    Terminal,
    /// Its branch's pull request.
    PullRequest,
    /// A side chat of it, by key.
    Side(u64),
    /// The simulators and emulators of its server.
    Devices,
    /// Dev servers printed by its terminals, opened in your browser.
    Preview,
    /// Full output of a tool call, by its ACP id.
    Output(agent_client_protocol::v1::schema::ToolCallId),
}

/// A session's tabs in order, the one shown, and those closed, the last
/// closed last.
#[derive(Debug, Clone)]
pub struct Column {
    pub tabs: Vec<Surface>,
    pub on: usize,
    pub closed: Vec<Surface>,
}

impl Default for Column {
    /// A session's changes, and beside them its details.
    fn default() -> Self {
        Self {
            tabs: vec![Surface::Diff, Surface::Details],
            on: 0,
            closed: Vec::new(),
        }
    }
}

impl Column {
    pub fn shown(&self) -> Option<&Surface> {
        self.tabs.get(self.on)
    }

    /// Active tab index filtered by `allow`, falling back to `Diff` (when
    /// allowed) or the first allowed tab.
    pub fn shown_index(&self, allow: impl Fn(&Surface) -> bool) -> Option<usize> {
        if let Some(s) = self.tabs.get(self.on)
            && allow(s)
        {
            return Some(self.on);
        }
        self.tabs
            .iter()
            .position(|s| *s == Surface::Diff && allow(s))
            .or_else(|| self.tabs.iter().position(allow))
    }

    /// Show `surface`, opened after the others if it is not open yet.
    pub fn open(&mut self, surface: Surface) {
        self.on = self
            .tabs
            .iter()
            .position(|t| *t == surface)
            .unwrap_or_else(|| {
                self.tabs.push(surface);
                self.tabs.len() - 1
            });
    }

    /// Close the tabs at the places `which` picks; the one shown stays
    /// shown, or the one after it takes its place.
    pub fn close(&mut self, which: impl Fn(usize) -> bool) {
        let shown = self.shown().cloned();
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.tabs)
            .into_iter()
            .enumerate()
            .partition(|(n, _)| which(*n));
        self.closed.extend(gone.into_iter().map(|(_, t)| t));
        self.tabs = kept.into_iter().map(|(_, t)| t).collect();
        self.on = shown
            .and_then(|s| self.tabs.iter().position(|t| *t == s))
            .unwrap_or_else(|| self.on.min(self.tabs.len().saturating_sub(1)));
    }

    /// Open the last closed tab permitted by `allow` again.
    pub fn reopen(&mut self, allow: impl Fn(&Surface) -> bool) {
        while let Some(s) = self.closed.pop() {
            if allow(&s) {
                self.open(s);
                break;
            }
        }
    }
}

/// What the Open… menu offers, each with its Carbon icon and the letter that
/// opens it while the menu is open.
const OFFERS: [(&str, CarbonIcon, char); 8] = [
    ("Terminal", CarbonIcon::Terminal, 'T'),
    ("Preview", CarbonIcon::Earth, 'B'),
    ("Files", CarbonIcon::Folder, 'F'),
    ("Diff", CarbonIcon::Code, 'D'),
    ("Pull request", CarbonIcon::PullRequest, 'P'),
    ("Side chat", CarbonIcon::Chat, 'S'),
    ("Devices", CarbonIcon::Mobile, 'V'),
    ("Details", CarbonIcon::Information, 'I'),
];

/// Whether `surface` is permitted on a read-only (`Scope::Read`) guest Mac
/// (`Guest.dc.html:140, 153`).
fn surface_allowed_for_guest(surface: &Surface, pr_sharing: bool) -> bool {
    match surface {
        Surface::Diff
        | Surface::Details
        | Surface::Files
        | Surface::File(_)
        | Surface::Output(_) => true,
        Surface::PullRequest => pr_sharing,
        Surface::Terminal | Surface::Side(_) | Surface::Devices | Surface::Preview => false,
    }
}

impl Desk {
    pub(crate) fn details_in_aside(&self) -> bool {
        self.settings.thread_details == crate::settings::ThreadDetails::RightPanel
    }

    fn surface_visible(&self, s: Option<&Session>, surface: &Surface) -> bool {
        if *surface == Surface::Details && !self.details_in_aside() {
            return false;
        }
        if *surface == Surface::Devices && s.is_some_and(|s| !self.settings_on(s.host).use_devices)
        {
            return false;
        }
        if let Some(s) = s
            && self.is_read_only_host(s.host)
        {
            return surface_allowed_for_guest(surface, self.settings_on(s.host).pr_sharing);
        }
        true
    }

    /// The tabs of the session on screen.
    pub fn column(&self) -> Option<&Column> {
        self.current.and_then(|k| self.columns.get(&k))
    }

    fn column_mut(&mut self) -> Option<&mut Column> {
        let key = self.current?;
        Some(self.columns.entry(key).or_default())
    }

    /// What the column shows now.
    pub fn surface(&self) -> Option<Surface> {
        let sess = self.session();
        let fallback;
        let c = if let Some(c) = self.column() {
            c
        } else {
            fallback = Column::default();
            &fallback
        };
        c.shown_index(|surf| self.surface_visible(sess, surf))
            .and_then(|i| c.tabs.get(i).cloned())
    }

    /// Show `surface` in the column, opening it if it is not open.
    pub fn open_surface(&mut self, surface: Surface, cx: &mut Context<Self>) {
        let was_diff = self.surface() == Some(Surface::Diff);
        let surface = if self.surface_visible(self.session(), &surface) {
            surface
        } else {
            Surface::Diff
        };
        if surface == Surface::Terminal
            && self.session_terminals().is_empty()
            && let Some((key, dir)) = self
                .session()
                .filter(|s| !self.is_read_only_host(s.host))
                .map(|s| {
                    let dir = if self.worktree_removed(s) {
                        s.meta.project.clone()
                    } else {
                        s.meta.folder.clone()
                    };
                    (s.key, dir)
                })
        {
            self.open_terminal_in(key, &dir, None, cx);
        }
        if let Some(c) = self.column_mut() {
            c.open(surface);
        }
        if !was_diff || self.surface() != Some(Surface::Diff) {
            self.panes.whole = false;
        }
        self.panes.right = true;
        cx.notify();
    }

    /// Show the `n`th tab.
    fn show_tab(&mut self, n: usize, cx: &mut Context<Self>) {
        let was_diff = self.surface() == Some(Surface::Diff);
        if let Some(c) = self.column_mut() {
            c.on = n.min(c.tabs.len().saturating_sub(1));
        }
        if !was_diff || self.surface() != Some(Surface::Diff) {
            self.panes.whole = false;
        }
        cx.notify();
    }

    /// Close the tabs `which` picks, by place.
    pub fn close_tabs(&mut self, which: impl Fn(usize) -> bool, cx: &mut Context<Self>) {
        let was_diff = self.surface() == Some(Surface::Diff);
        if let Some(c) = self.column_mut() {
            c.close(which);
        }
        if !was_diff || self.surface() != Some(Surface::Diff) {
            self.panes.whole = false;
        }
        cx.notify();
    }

    /// Close the tab shown in the right column (⌘W), returning whether a
    /// closable tab was open to close.
    pub fn close_shown(&mut self, cx: &mut Context<Self>) -> bool {
        if self.page == crate::desk::Page::Thread
            && !self.pages.open
            && !self.welcome_shown()
            && self.panes.right
            && let Some(s) = self.session()
            && let Some(c) = self.column()
            && let Some(on) = c.shown_index(|surf| self.surface_visible(Some(s), surf))
            && let Some(surface) = c.tabs.get(on)
            && self.tab_meta(s, surface, cx).2
        {
            self.close_tabs(|n| n == on, cx);
            return true;
        }
        false
    }

    /// Open the tab closed last again.
    pub fn reopen_tab(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.ensure_thread_session(window, cx);
        if self.session().is_none() {
            return;
        }
        let was_diff = self.surface() == Some(Surface::Diff);
        let allowed: Vec<Surface> = {
            let sess = self.session();
            self.column()
                .map(|c| {
                    c.closed
                        .iter()
                        .filter(|s| self.surface_visible(sess, s))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        };
        if let Some(c) = self.column_mut() {
            c.reopen(|s| allowed.contains(s));
        }
        if !was_diff || self.surface() != Some(Surface::Diff) {
            self.panes.whole = false;
        }
        self.panes.right = true;
        cx.notify();
    }

    fn can_open_surfaces_menu(&self) -> bool {
        self.page == crate::desk::Page::Thread
            && !self.pages.open
            && !self.palette.open
            && !self.welcome_shown()
            && self.session().is_some()
            && (!self.panes.whole || self.surface() != Some(Surface::Diff))
    }

    /// Open or close the Open… menu (⌘T), the column shown for it.
    pub fn toggle_surfaces(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if self.pages.open || self.palette.open || self.welcome_shown() {
            return;
        }
        if self.page != crate::desk::Page::Thread {
            self.ensure_thread_session(window, cx);
        }
        if !self.can_open_surfaces_menu() {
            if self.popup == Popup::Surfaces {
                self.popup = Popup::Closed;
                cx.notify();
            }
            return;
        }
        self.popup = if self.popup == Popup::Surfaces {
            Popup::Closed
        } else {
            Popup::Surfaces
        };
        self.panes.right = true;
        cx.notify();
    }

    /// Surfaces offered in the Open… menu and empty-tabs list, filtered to
    /// what settings and guest scope allow (`Devices` only where enabled,
    /// `Details` only when `thread_details` is `RightPanel`, and read-only
    /// surfaces only on `Scope::Read` paired Macs).
    fn surface_offers(&self) -> impl Iterator<Item = (&'static str, CarbonIcon, char)> + '_ {
        let guest_pr = self
            .session()
            .filter(|s| self.is_read_only_host(s.host))
            .map(|s| self.settings_on(s.host).pr_sharing);
        OFFERS.iter().copied().filter(move |(_, _, letter)| {
            if let Some(pr_sharing) = guest_pr {
                return match *letter {
                    'D' | 'F' => true,
                    'I' => self.details_in_aside(),
                    'P' => pr_sharing,
                    _ => false,
                };
            }
            match *letter {
                'V' => self.offered('V'),
                'I' => self.details_in_aside(),
                _ => true,
            }
        })
    }

    /// Open what the letter `key` stands for in the Open… menu, while it
    /// is open: true when it stood for one.
    pub(crate) fn surface_key(&mut self, key: &Keystroke, cx: &mut Context<Self>) -> bool {
        if self.popup != Popup::Surfaces {
            return false;
        }
        if !self.panes.right || !self.can_open_surfaces_menu() {
            self.popup = Popup::Closed;
            return false;
        }
        if key.modifiers.modified() {
            return false;
        }
        let Some((_, _, letter)) = self
            .surface_offers()
            .find(|(_, _, l)| key.key.eq_ignore_ascii_case(&l.to_string()))
        else {
            return false;
        };
        self.offer(letter, cx);
        true
    }

    /// Open what the Open… menu offers under `letter`.
    fn offer(&mut self, letter: char, cx: &mut Context<Self>) {
        self.popup = Popup::Closed;
        let surface = match letter {
            'T' => Surface::Terminal,
            'B' => Surface::Preview,
            'F' => Surface::Files,
            'D' => Surface::Diff,
            'P' => Surface::PullRequest,
            'V' => Surface::Devices,
            'S' => {
                // A new side chat, which opens here once it has begun.
                if let Some(key) = self.current.filter(|_| self.offered('S')) {
                    self.ask_beside(key, cx);
                }
                return cx.notify();
            }
            _ => Surface::Details,
        };
        self.open_surface(surface, cx);
    }

    /// Whether what `letter` stands for can be opened for this session: a
    /// pull request needs a repository, a side chat a session begun, and a
    /// read-only guest session permits only read-only surfaces.
    fn offered(&self, letter: char) -> bool {
        self.session().is_some_and(|s| {
            if self.is_read_only_host(s.host) {
                return match letter {
                    'D' | 'F' => true,
                    'I' => self.details_in_aside(),
                    'P' => self.settings_on(s.host).pr_sharing && s.git_dir().is_some(),
                    _ => false,
                };
            }
            match letter {
                'P' => s.git_dir().is_some(),
                'S' => self.can_fork(s) && s.beside.is_none(),
                'V' => self.settings_on(s.host).use_devices,
                'I' => self.details_in_aside(),
                _ => true,
            }
        })
    }

    /// The tab strip: Carbon's `RightPanelTabs`, with + for the Open… menu
    /// (`Main`: no other control in the row, + and … centred in it, ghost
    /// `sm`, 4 from its end; ⇧⌘B widens the column).
    pub(super) fn strip(&self, s: &Session, cx: &mut Context<Self>) -> RightPanelTabs {
        let column = self.column().cloned().unwrap_or_default();
        let desk = cx.entity();
        let tabs: Vec<SurfaceTab> = column
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, surface)| self.surface_visible(Some(s), surface))
            .map(|(n, surface)| {
                let (label, kind, closable) = self.tab_meta(s, surface, cx);
                SurfaceTab::new(format!("tab-{n}"), label, kind).closable(closable)
            })
            .collect();
        let active_id = column
            .shown_index(|surf| self.surface_visible(Some(s), surf))
            .map(|i| format!("tab-{i}"))
            .unwrap_or_default();
        let add_items: Vec<MenuItem> = self
            .surface_offers()
            .map(|(name, icon, letter)| {
                let desk = desk.clone();
                MenuItem::item(crate::tr(name))
                    .icon(icon)
                    .shortcut(letter.to_string())
                    .disabled(!self.offered(letter))
                    .on_select(move |_, cx| {
                        desk.update(cx, |d, cx| d.offer(letter, cx));
                    })
            })
            .collect();
        let select_desk = desk.clone();
        let close_desk = desk.clone();
        let close_over_desk = desk.clone();
        let open_desk = desk;
        let add_menu = DropdownMenu::new("column-surfaces-add")
            .kind(DropdownMenuKind::Ghost)
            .size(DropdownMenuSize::Sm)
            .overflow_icon(CarbonIcon::Add)
            .overflow_label(crate::keys::hint(cx, "Open another tab", "open_surface"))
            .open(self.popup == Popup::Surfaces)
            .on_open_change(move |open, _, cx| {
                open_desk.update(cx, |d, cx| {
                    d.popup = if open { Popup::Surfaces } else { Popup::Closed };
                    cx.notify();
                });
            })
            .items(add_items);
        let mut bar = RightPanelTabs::new("column-tab-bar", tabs)
            .center_controls(true)
            .value(active_id)
            .max_visible(match (self.panes.whole, self.right_over) {
                (true, _) => 6,
                (false, true) => 2,
                (false, false) => 3,
            })
            .labels(
                crate::keys::hint(cx, "Open another tab", "open_surface"),
                crate::tr("Close {}"),
                crate::tr("{} more surfaces"),
            )
            .on_value_change(move |id, _, cx| {
                if let Some(n) = id
                    .strip_prefix("tab-")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    select_desk.update(cx, |d, cx| d.show_tab(n, cx));
                }
            })
            .on_close(move |id, _, cx| {
                if let Some(n) = id
                    .strip_prefix("tab-")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    close_desk.update(cx, |d, cx| d.close_tabs(|at| at == n, cx));
                }
            })
            .trailing(add_menu);
        if self.right_over {
            bar = bar.trailing(
                Button::new("column-close-over", crate::tr("Close (Esc)"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Close)
                    .icon_only(true)
                    .on_click(move |_, _, cx| {
                        close_over_desk.update(cx, |d, cx| {
                            d.panes.right = false;
                            cx.notify();
                        });
                    }),
            );
        }
        bar
    }

    /// A tab's display label, `SurfaceKind`, and whether it shows a permanent
    /// close button.
    fn tab_meta(
        &self,
        s: &Session,
        surface: &Surface,
        cx: &gpui::App,
    ) -> (String, SurfaceKind, bool) {
        match surface {
            Surface::Details => (crate::tr("Details").into(), SurfaceKind::Details, false),
            Surface::Diff => (crate::tr("Diff").into(), SurfaceKind::Diff, false),
            Surface::Files => (crate::tr("Files").into(), SurfaceKind::Files, false),
            Surface::File(path) => {
                let full = if path.is_absolute() {
                    path.clone()
                } else {
                    s.meta.folder.join(path)
                };
                let base_name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                let folder = crate::desk::Place::folder_of(s);
                let unsaved = self.is_file_unsaved(&folder, &full, cx);
                let label = if unsaved {
                    format!("{base_name} \u{00b7} {}", crate::tr("unsaved"))
                } else {
                    base_name
                };
                let is_code = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    matches!(
                        e,
                        "rs" | "ts"
                            | "tsx"
                            | "js"
                            | "jsx"
                            | "json"
                            | "py"
                            | "go"
                            | "c"
                            | "cpp"
                            | "h"
                            | "css"
                            | "html"
                            | "htm"
                            | "toml"
                            | "yml"
                            | "yaml"
                    )
                });
                (
                    label,
                    if is_code {
                        SurfaceKind::Diff
                    } else {
                        SurfaceKind::Other
                    },
                    // `FilesDevices`: a file with edits not saved keeps its tab.
                    !unsaved,
                )
            }
            Surface::Terminal => (crate::tr("Terminal").into(), SurfaceKind::Terminal, true),
            Surface::Preview => (crate::tr("Preview").into(), SurfaceKind::Browser, true),
            Surface::Devices => (crate::tr("Devices").into(), SurfaceKind::Device, false),
            Surface::PullRequest => (
                s.git.pr.as_ref().map_or_else(
                    || crate::tr("Pull request").into(),
                    |p| format!("#{}", p.number),
                ),
                SurfaceKind::Pr,
                false,
            ),
            Surface::Side(_) => (crate::tr("Side chat").into(), SurfaceKind::Chat, true),
            Surface::Output(id) => (Self::output_tab_name(s, id), SurfaceKind::Terminal, true),
        }
    }

    /// Whether the column shows your terminals now, so the drawer does not.
    pub(crate) fn terminals_beside(&self) -> bool {
        self.panes.right && self.surface() == Some(Surface::Terminal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_opened_twice_is_one_tab() {
        let mut c = Column::default();
        c.open(Surface::Files);
        c.open(Surface::Diff);
        c.open(Surface::Files);
        assert_eq!(c.tabs, [Surface::Diff, Surface::Details, Surface::Files]);
        assert_eq!(c.shown(), Some(&Surface::Files));
    }

    #[test]
    fn closing_the_shown_tab_shows_the_one_after_it() {
        let mut c = Column::default();
        c.open(Surface::Files);
        c.on = 1;
        c.close(|n| n == 1);
        assert_eq!(c.shown(), Some(&Surface::Files));
        c.close(|_| true);
        assert_eq!(c.shown(), None);
    }

    #[test]
    fn the_last_tab_closed_is_the_first_reopened() {
        let mut c = Column::default();
        c.open(Surface::Terminal);
        c.close(|n| n == 0);
        c.close(|n| n == 1);
        c.reopen(|_| true);
        assert_eq!(c.shown(), Some(&Surface::Terminal));
        c.reopen(|_| true);
        assert_eq!(c.tabs, [Surface::Details, Surface::Terminal, Surface::Diff]);
    }

    #[test]
    fn closing_others_keeps_the_one_shown() {
        let mut c = Column::default();
        c.open(Surface::Files);
        c.on = 1;
        c.close(|n| n != 1);
        assert_eq!(c.tabs, [Surface::Details]);
        assert_eq!(c.on, 0);
    }

    #[test]
    fn hiding_details_falls_back_to_diff_else_first_visible_tab() {
        let mut c = Column {
            on: 1, // Details selected
            ..Column::default()
        };
        assert_eq!(c.shown_index(|_| true), Some(1));
        assert_eq!(c.shown_index(|s| *s != Surface::Details), Some(0)); // Diff

        c.open(Surface::Files);
        c.close(|n| n == 0); // Close Diff -> [Details, Files]
        c.on = 0; // Details selected
        assert_eq!(c.shown_index(|s| *s != Surface::Details), Some(1)); // Files

        c.close(|n| n == 1); // Close Files -> [Details]
        assert_eq!(c.shown_index(|s| *s != Surface::Details), None);
    }

    #[test]
    fn guest_allows_only_read_surfaces_and_pr_when_shared() {
        assert!(surface_allowed_for_guest(&Surface::Diff, false));
        assert!(surface_allowed_for_guest(&Surface::Details, false));
        assert!(surface_allowed_for_guest(&Surface::Files, false));
        assert!(surface_allowed_for_guest(
            &Surface::File("src/lib.rs".into()),
            false
        ));
        assert!(!surface_allowed_for_guest(&Surface::Terminal, true));
        assert!(!surface_allowed_for_guest(&Surface::Side(1), true));
        assert!(!surface_allowed_for_guest(&Surface::Devices, true));
        assert!(!surface_allowed_for_guest(&Surface::Preview, true));
        assert!(!surface_allowed_for_guest(&Surface::PullRequest, false));
        assert!(surface_allowed_for_guest(&Surface::PullRequest, true));

        let mut c = Column::default();
        c.open(Surface::Terminal); // selected on index 2
        assert_eq!(
            c.shown_index(|s| surface_allowed_for_guest(s, false)),
            Some(0)
        );
        c.close(|n| n == 2); // Close Terminal
        c.reopen(|s| surface_allowed_for_guest(s, false));
        assert_eq!(c.tabs, [Surface::Diff, Surface::Details]);
    }
}
