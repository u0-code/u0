//! The settings dialog (`SettingsSidebar` board + Carbon dialog shell): a
//! `1080×820` modal over the window with the `232px` `layer-01` page list down
//! the left (`This app`, the `layer-02` per-machine box headed by the inline
//! `Machine` picker, and `u0`) and the `720px`-centered Carbon page on the
//! right.

use gpui::{
    AnyElement, Bounds, Context, Div, KeyDownEvent, Pixels, ScrollHandle, SharedString, Window,
    canvas, div, linear_color_stop, linear_gradient, point, prelude::*, px,
};
use u0ui::{
    components::{
        badge::{Badge, BadgeSize},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        empty::{Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle},
        form::FieldSize,
        input_group::{AddonAlign, InputGroup, InputGroupAddon, InputGroupInput},
        list_box::ListItem,
        scroll_area::{ScrollArea, ScrollAxes},
        select::{Select, SelectType},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::workspace::settings::SettingsBadgeTone,
    theme::LayerLevel,
    tokens::ColorRole,
};

use crate::fonts::Weighted as _;
use crate::{
    desk::Desk,
    fonts::Faces,
    hub::{Auth, Host, Stage, Up},
    theme, ui,
};

/// How tall the settings dialog stands in `window`.
pub fn height(window: &Window) -> Pixels {
    (window.viewport_size().height - px(80.)).min(px(crate::style::SETTINGS_DIALOG_MAX_HEIGHT))
}

#[derive(Clone, PartialEq, Eq)]
enum NavTarget {
    Tab(Tab),
    Agent(Host, String),
}

fn reveal_active_nav(
    scroll: ScrollHandle,
    flag: std::rc::Rc<std::cell::Cell<bool>>,
) -> impl IntoElement {
    canvas(
        move |bounds: Bounds<Pixels>, window, _| {
            if !flag.get() {
                return;
            }
            let vp = scroll.bounds();
            if vp.size.height <= px(0.) {
                return;
            }
            flag.set(false);
            let off = scroll.offset().y;
            let top_edge = vp.origin.y + px(16.);
            let bot_edge = vp.origin.y + vp.size.height - px(20.);
            let next_y = if bounds.origin.y < top_edge {
                Some((off + (top_edge - bounds.origin.y)).min(px(0.)))
            } else if bounds.origin.y + bounds.size.height > bot_edge {
                let max_off = scroll.max_offset().y.max(px(0.));
                Some((off - ((bounds.origin.y + bounds.size.height) - bot_edge)).max(-max_off))
            } else {
                None
            };
            if let Some(y) = next_y {
                scroll.set_offset(point(px(0.), y));
                window.on_next_frame(|w, _| w.refresh());
            }
        },
        |_, (), _, _| {},
    )
    .size_0()
    .absolute()
}

/// A tab of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    General,
    Appearance,
    Chat,
    Browser,
    Voice,
    Snapshots,
    NewThreads,
    Writing,
    Agents,
    Archive,
    Keybindings,
    Usage,
    Labs,
    About,
    Projects,
    SourceControl,
    Diagnostics,
    Devices,
    Tasks,
    Workflows,
    Telemetry,
    Worktrees,
    Threads,
    Diffs,
    Simulators,
    Secrets,
}

impl Tab {
    /// Each tab, in canonical index order.
    pub const ALL: [Self; 26] = [
        Self::General,
        Self::Devices,
        Self::Appearance,
        Self::Chat,
        Self::Diffs,
        Self::Keybindings,
        Self::Browser,
        Self::Voice,
        Self::Snapshots,
        Self::Projects,
        Self::SourceControl,
        Self::Worktrees,
        Self::Simulators,
        Self::Secrets,
        Self::Agents,
        Self::NewThreads,
        Self::Writing,
        Self::Tasks,
        Self::Workflows,
        Self::Threads,
        Self::Archive,
        Self::Usage,
        Self::Diagnostics,
        Self::Telemetry,
        Self::Labs,
        Self::About,
    ];

    /// Every tab in sidebar display order (for cross-page search auto-advance).
    pub(crate) const NAV_ORDER: [Self; 26] = [
        Self::General,
        Self::Appearance,
        Self::Chat,
        Self::Diffs,
        Self::Keybindings,
        Self::Browser,
        Self::Voice,
        Self::Snapshots,
        Self::Agents,
        Self::NewThreads,
        Self::Writing,
        Self::Tasks,
        Self::Workflows,
        Self::Threads,
        Self::Archive,
        Self::Usage,
        Self::Projects,
        Self::SourceControl,
        Self::Worktrees,
        Self::Simulators,
        Self::Devices,
        Self::Secrets,
        Self::Diagnostics,
        Self::Telemetry,
        Self::Labs,
        Self::About,
    ];

    const APP_TABS: [Self; 8] = [
        Self::General,
        Self::Appearance,
        Self::Chat,
        Self::Diffs,
        Self::Keybindings,
        Self::Browser,
        Self::Voice,
        Self::Snapshots,
    ];

    const MACHINE_GROUPS: [(&'static str, &'static [Self]); 4] = [
        (
            "Agents",
            &[
                Self::Agents,
                Self::NewThreads,
                Self::Writing,
                Self::Tasks,
                Self::Workflows,
                Self::Threads,
                Self::Archive,
                Self::Usage,
            ],
        ),
        (
            "Code",
            &[
                Self::Projects,
                Self::SourceControl,
                Self::Worktrees,
                Self::Simulators,
            ],
        ),
        ("Access", &[Self::Devices, Self::Secrets]),
        ("Upkeep", &[Self::Diagnostics]),
    ];

    const U0_TABS: [Self; 3] = [Self::Telemetry, Self::Labs, Self::About];

    /// Its page heading, in your language.
    pub fn title(self) -> SharedString {
        crate::tr(match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Chat => "Chat",
            Self::Browser => "Browser",
            Self::Voice => "Voice",
            Self::Snapshots => "Snapshots",
            Self::NewThreads => "New threads",
            Self::Writing => "Writing",
            Self::Agents => "Agents",
            Self::Archive => "Archive",
            Self::Keybindings => "Keybindings",
            Self::Projects => "Projects",
            Self::Usage => "Usage",
            Self::Labs => "Labs",
            Self::About => "About",
            Self::SourceControl => "Source control & issues",
            Self::Diagnostics => "Maintenance & diagnostics",
            Self::Devices => "Devices",
            Self::Tasks => "Scheduled tasks",
            Self::Workflows => "Workflows",
            Self::Telemetry => "Telemetry",
            Self::Worktrees => "Worktrees",
            Self::Threads => "Threads",
            Self::Diffs => "Diffs & pull requests",
            Self::Simulators => "Simulators & devices",
            Self::Secrets => "Secrets",
        })
    }

    /// Material Symbols Sharp (`CarbonIcon`) glyph for the sidebar list.
    pub fn carbon_icon(self) -> CarbonIcon {
        match self {
            Self::General => CarbonIcon::Settings,
            Self::Appearance => CarbonIcon::ColorPalette,
            Self::Chat => CarbonIcon::Chat,
            Self::Browser => CarbonIcon::Globe,
            Self::Voice => CarbonIcon::Microphone,
            Self::Snapshots => CarbonIcon::Camera,
            Self::Keybindings => CarbonIcon::Keyboard,
            Self::Agents => CarbonIcon::Bot,
            Self::NewThreads => CarbonIcon::Add,
            Self::Writing => CarbonIcon::Edit,
            Self::Tasks => CarbonIcon::Calendar,
            Self::Workflows => CarbonIcon::Tree,
            Self::Archive => CarbonIcon::Archive,
            Self::Usage => CarbonIcon::ChartBar,
            Self::Projects => CarbonIcon::Folder,
            Self::SourceControl => CarbonIcon::Branch,
            Self::Devices => CarbonIcon::Laptop,
            Self::Diagnostics => CarbonIcon::Activity,
            Self::Telemetry => CarbonIcon::View,
            Self::Worktrees => CarbonIcon::Fork,
            Self::Threads => CarbonIcon::ListBulleted,
            Self::Diffs => CarbonIcon::PullRequest,
            Self::Simulators => CarbonIcon::Mobile,
            Self::Secrets => CarbonIcon::Password,
            Self::Labs => CarbonIcon::Idea,
            Self::About => CarbonIcon::Information,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::General => "sliders",
            Self::Appearance => "sun",
            Self::Chat => "reply",
            Self::Browser => "globe",
            Self::Voice => "mic",
            Self::Snapshots => "camera",
            Self::NewThreads => "plus",
            Self::Writing => "pencil",
            Self::Agents => "plug",
            Self::Archive => "archive",
            Self::Keybindings => "keyboard",
            Self::Projects => "folder",
            Self::Usage => "gauge",
            Self::Labs => "bulb",
            Self::About => "u0",
            Self::SourceControl => "branch",
            Self::Diagnostics => "text-search",
            Self::Devices => "laptop",
            Self::Tasks => "clock",
            Self::Workflows => "list",
            Self::Telemetry => "gauge",
            Self::Worktrees => "fork",
            Self::Threads => "list",
            Self::Diffs => "pull-request",
            Self::Simulators => "mobile",
            Self::Secrets => "password",
        }
    }

    /// Whether this page sits inside the per-machine box (`u0-setbox`).
    pub fn is_per_machine(self) -> bool {
        !matches!(
            self,
            Self::General
                | Self::Appearance
                | Self::Chat
                | Self::Diffs
                | Self::Browser
                | Self::Voice
                | Self::Snapshots
                | Self::Keybindings
                | Self::Telemetry
                | Self::Labs
                | Self::About
        )
    }

    /// Searchable keywords for cross-page search in the Settings sidebar.
    fn search_terms(self) -> &'static [&'static str] {
        match self {
            Self::General => &[
                "Sidebar",
                "Project grouping",
                "By project",
                "By machine",
                "Flat",
                "Project order",
                "Thread order",
                "Working section",
                "Notifications",
                "Thread notifications",
                "In-app notifications",
                "Files",
                "Files open in",
                "Reveal in",
                "Finder",
                "Language and time",
                "Language",
                "Time format",
                "Confirmations",
                "Unpin confirmation",
                "Archive confirmation",
                "Delete confirmation",
                "Terminal close confirmation",
                "Quit shortcut",
            ],
            Self::Appearance => &[
                "Mode",
                "Color scheme",
                "Light theme",
                "Dark theme",
                "Contrast",
                "Fonts",
                "Interface font",
                "Text size",
                "Window zoom",
                "Code font",
                "Code size",
                "Separate fonts",
                "Prompt font",
                "Terminal font",
                "Terminal text",
                "Word wrap",
                "Layout",
                "Density",
                "Compact",
                "Comfortable",
                "Chat width",
                "Diagram and table width",
                "Thread details",
                "Effort display",
                "Composer context",
                "Render math",
                "Motion and effects",
                "Reduce motion",
                "Panel animations",
                "Glass",
                "Glass opacity",
                "Background image",
                "Themes",
                "Open VSX",
                "Carbon",
            ],
            Self::Chat => &[
                "Composer",
                "Rich text composer",
                "Send shortcut",
                "What you send waits, or steers",
                "Steer",
                "Check spelling as you type",
                "Show skills in slash menu",
                "Transcript",
                "Transcript view",
                "Open subagents and side chats in",
                "Screen reader",
                "Screen reader announcements",
                "Screen reader window title",
            ],
            Self::Diffs => &[
                "Diffs",
                "Diff colors",
                "Diff layout",
                "Context lines",
                "Highlight changed words",
                "Default diff file state",
                "Hide whitespace changes",
                "Hide test files",
                "Pull request view",
                "Open pull requests in u0",
                "Open pull requests and changes panels proactively",
            ],
            Self::Keybindings => &[
                "Shortcuts",
                "Command",
                "Keys",
                "When",
                "keybindings.json",
                "Keyboard focus and iPad",
                "Hardware keyboard",
                "F6",
            ],
            Self::Browser => &[
                "Pages",
                "Open pages in",
                "Preview",
                "Web engine",
                "WebKit",
                "⌘-click",
                "Your browser",
                "Safari",
                "Dev servers",
                "When a dev server starts",
                "Dev servers on another Mac",
                "First port for forwarding",
                "Preview's data",
                "Website data",
                "Agents' browser tools",
            ],
            Self::Voice => &[
                "Permissions",
                "Speech Recognition",
                "Preview",
                "Dictation",
                "Recognizer",
                "Language",
                "Microphone",
                "Test microphone",
                "Dictation key",
                "How the key works",
                "Show words while you speak",
                "Cleanup",
                "Remove filler words",
                "Fillers",
                "Tidy with the Writer",
                "Writer",
                "Correction cue",
                "Dictionary",
            ],
            Self::Snapshots => &[
                "Screen recording",
                "Accessibility",
                "Capture",
                "Snapshot shortcut",
                "Take a snapshot",
                "Include app text",
                "Never capture",
                "Feedback",
                "Capture sound",
                "Capture flash",
                "Capture animations",
            ],
            Self::Agents => &[
                "Enabled",
                "Instances",
                "Custom agent",
                "ACP registry",
                "Models",
                "Health and threads",
                "Health check",
                "Compact idle threads",
                "Agents outside u0 may act",
                "Key for agents outside u0",
                "Add u0 to an agent",
            ],
            Self::NewThreads => &[
                "Everywhere",
                "Default agent",
                "Default model",
                "Default mode",
                "A new thread works",
                "A worktree starts from",
                "Per project",
            ],
            Self::Writing => &[
                "The writer",
                "Writer",
                "Model",
                "Suggest what to say next",
                "Your instructions",
                "Titles",
                "Worktree branches",
                "Commit messages",
                "Pull requests",
                "Review guides",
                "Dictation, cleaned up",
            ],
            Self::Tasks => &["Scheduled tasks", "Schedule", "Cron", "Webhook", "Prompt"],
            Self::Workflows => &["Workflows", "Steps", "Skipped runs", "Agent", "Shell"],
            Self::Threads => &[
                "Settling and archiving",
                "Archive settled threads",
                "Usage limits",
                "Snooze options",
                "Snooze until limits reset",
                "Stream replies",
                "Ask before git push",
            ],
            Self::Archive => &["Archived threads", "Archived projects", "Restore", "Delete"],
            Self::Usage => &["Usage", "Tokens", "Spend", "Cost", "Activity"],
            Self::Projects => &[
                "New and cloned projects",
                "Projects folder",
                "Host folders",
                "Project actions",
                "u0.json",
                "Linear",
                "Environment variables",
            ],
            Self::SourceControl => &[
                "Hosts",
                "GitHub",
                "GitLab",
                "Bitbucket",
                "Azure DevOps",
                "Linear",
                "Token",
                "Pulling and merging",
                "Fetch",
                "Auto pull",
                "Commit style",
                "Draft pull request",
                "Merge method",
                "Sign commits",
                "Git hooks",
            ],
            Self::Worktrees => &[
                "Branch names",
                "Branch prefix",
                "Branch template",
                "Copy untracked files",
                "Submodules",
                "Worktrees folder",
                "Cleanup",
                "Excluded submodules",
            ],
            Self::Simulators => &[
                "Simulators",
                "Emulators",
                "iOS",
                "Android",
                "AXe",
                "Device tools",
                "Simlock",
                "Max simulators",
            ],
            Self::Devices => &[
                "This Mac",
                "Share this Mac",
                "Listening",
                "Tunnel",
                "Cloudflare",
                "Tailscale",
                "Paired devices",
                "Pairing link",
                "Other Macs",
            ],
            Self::Secrets => &["Keychain", "1Password", "Secrets", "Tokens"],
            Self::Diagnostics => &[
                "Maintenance",
                "Build",
                "Power",
                "Keep the Mac awake",
                "Background service",
                "Background activity",
                "Continue after restart",
                "Processes",
                "What u0 keeps",
                "Storage",
                "Logs",
                "OpenTelemetry export",
            ],
            Self::Telemetry => &[
                "Telemetry",
                "What u0 tells",
                "Off",
                "Basic",
                "Usage",
                "Detailed",
                "OTLP",
                "Install id",
                "Show what is sent",
            ],
            Self::Labs => &[
                "Preview",
                "Two-line project rows",
                "Agent feedback",
                "Fast worktree checkout",
                "Simlock device pools",
                "Share pull request state",
            ],
            Self::About => &[
                "Updates",
                "Version",
                "Update track",
                "Release notes",
                "Agent CLIs",
                "Get u0 elsewhere",
                "u0 command",
                "Mobile app",
                "Welcome page",
                "Files and logs",
                "Keep logs",
                "Support and privacy",
                "Privacy policy",
                "Open source licenses",
            ],
        }
    }
}

impl Desk {
    /// Scroll-resetting page id for settings pages.
    pub(super) fn page_id(&self, base: &str) -> SharedString {
        format!("{base}-{}", self.pages.scroll_gen).into()
    }

    /// Whether `tab` (or any of its indexed settings/agents/commands) matches `query`.
    pub(super) fn settings_tab_matches(&self, tab: Tab, query: &str, cx: &gpui::App) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        if tab.title().to_lowercase().contains(&q)
            || tab.search_terms().iter().any(|term| {
                term.to_lowercase().contains(&q) || crate::tr(term).to_lowercase().contains(&q)
            })
        {
            return true;
        }
        if tab == Tab::Agents {
            return self
                .slots_on(self.pages.on)
                .any(|slot| self.name_of(&slot.entry.id).to_lowercase().contains(&q))
                || self.registry.agents.iter().any(|a| {
                    a.name.to_lowercase().contains(&q) || a.id.to_lowercase().contains(&q)
                });
        }
        if tab == Tab::Keybindings {
            return crate::keys::bound(cx, &self.keys_yours).iter().any(|b| {
                crate::tr(b.does).to_lowercase().contains(&q)
                    || b.name.to_lowercase().contains(&q)
                    || b.keys.to_lowercase().contains(&q)
            });
        }
        false
    }

    /// Select `tab` inside the open settings dialog.
    pub(crate) fn pick_settings_tab(
        &mut self,
        tab: Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(tab, Tab::Threads | Tab::Worktrees) {
            self.pages.scope = None;
        }
        if self.pages.tab != tab || self.pages.agent.is_some() {
            self.pages.tab = tab;
            self.pages.agent = None;
            self.pages.scroll_gen = self.pages.scroll_gen.wrapping_add(1);
            self.pages.nav_scroll_to_active.set(true);
            self.tab_shown(tab, window, cx);
            cx.notify();
        }
    }

    /// Severity-only badge for `tab` (`SettingsSidebar.dc.html`: yellow = needs
    /// sign-in / setup, red = failed task or security / turned away; plain
    /// counts are never shown).
    fn tab_badge(&self, tab: Tab) -> Option<(usize, SettingsBadgeTone)> {
        match tab {
            Tab::Agents => {
                let n = self
                    .slots_on(self.pages.on)
                    .filter(|s| {
                        matches!(s.auth, Auth::Needed(_))
                            || matches!(s.stage, Stage::Missing(_) | Stage::Failed(_))
                    })
                    .count();
                (n > 0).then_some((n, SettingsBadgeTone::Warning))
            }
            Tab::Tasks => {
                let n = match self.tasks_on(self.pages.on) {
                    Some(Ok(list)) => list
                        .iter()
                        .filter(|t| t.last.as_ref().is_some_and(|r| r.error.is_some()))
                        .count(),
                    Some(Err(_)) => 1,
                    None => 0,
                };
                (n > 0).then_some((n, SettingsBadgeTone::Error))
            }
            Tab::Devices => {
                let refused = self
                    .machines
                    .iter()
                    .skip(1)
                    .filter(|m| matches!(m.up, Up::Refused(_)))
                    .count();
                let waiting = self
                    .pages
                    .shared
                    .as_ref()
                    .and_then(|s| s.devices.as_ref().ok())
                    .map_or(0, |devs| devs.iter().filter(|d| d.waiting).count());
                let unread = usize::from(self.pages.servers_refused.is_some());
                let n = refused + waiting + unread;
                (n > 0).then_some((n, SettingsBadgeTone::Error))
            }
            _ => None,
        }
    }

    /// Carbon `1080×820` settings dialog shell (`SettingsSidebar` + right pane).
    pub(crate) fn settings_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.is_read_only_host(self.pages.on) {
            self.pages.on = Host::HERE;
            self.pages.agent = None;
            self.pages.project = None;
            self.pages.scope = None;
        }
        let query = self
            .pages
            .settings_search
            .read(cx)
            .value()
            .trim()
            .to_owned();

        let faces = crate::fonts::faces(cx).clone();
        let nav = self.settings_sidebar(&faces, &query, window, cx);
        let mname = self
            .machine(self.pages.on)
            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
        let agent = (self.pages.tab == Tab::Agents)
            .then(|| self.pages.agent.clone())
            .flatten();
        let any_match = query.is_empty()
            || agent
                .as_deref()
                .is_some_and(|id| self.agent_page_matches(self.pages.on, id, &query))
            || Tab::NAV_ORDER
                .into_iter()
                .any(|t| self.settings_tab_matches(t, &query, cx));
        let desk_close = cx.entity();
        let header_left: AnyElement = if let Some(id) = &agent {
            let desk = cx.entity();
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .items_center()
                .gap(px(4.))
                .text_size(px(crate::style::CAPTION))
                .line_height(px(16.))
                .text_color(theme::text2())
                .child(
                    div()
                        .id("settings-crumb-agents")
                        .cursor_pointer()
                        .hover(gpui::Styled::underline)
                        .on_click(move |_, window, cx| {
                            desk.update(cx, |this, cx| {
                                this.pick_settings_tab(Tab::Agents, window, cx);
                            });
                        })
                        .child(Tab::Agents.title()),
                )
                .child("›")
                .child(
                    ui::text(&faces, self.name_of(id))
                        .weight(gpui::FontWeight::SEMIBOLD)
                        .text_size(px(crate::style::CAPTION))
                        .line_height(px(16.))
                        .text_color(theme::text()),
                )
                .child(format!(
                    "· {}",
                    crate::tr_with("on %{machine}", &[("machine", &mname)])
                ))
                .into_any_element()
        } else if self.pages.tab == Tab::Archive {
            ui::text(
                &faces,
                crate::tr("Every machine · archived threads and projects"),
            )
            .flex_1()
            .min_w(px(0.))
            .truncate()
            .text_size(px(crate::style::CAPTION))
            .line_height(px(16.))
            .text_color(theme::text2())
            .into_any_element()
        } else if matches!(self.pages.tab, Tab::Telemetry | Tab::Labs | Tab::About) {
            ui::text(&faces, crate::tr("u0 · the same on every machine"))
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(crate::style::CAPTION))
                .line_height(px(16.))
                .text_color(theme::text2())
                .into_any_element()
        } else if self.pages.tab.is_per_machine() {
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .items_center()
                .gap(px(4.))
                .text_size(px(crate::style::CAPTION))
                .line_height(px(16.))
                .text_color(theme::text2())
                .child(crate::tr("Applies to"))
                .child(
                    ui::text(&faces, mname.clone())
                        .weight(gpui::FontWeight::SEMIBOLD)
                        .text_size(px(crate::style::CAPTION))
                        .line_height(px(16.))
                        .text_color(theme::text()),
                )
                .into_any_element()
        } else {
            ui::text(
                &faces,
                crate::tr("This app · ⌘, opens settings, Esc closes them"),
            )
            .flex_1()
            .min_w(px(0.))
            .truncate()
            .text_size(px(crate::style::CAPTION))
            .line_height(px(16.))
            .text_color(theme::text2())
            .into_any_element()
        };
        let top_bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(48.))
            .pl(px(32.))
            .pr(px(8.))
            .border_b_1()
            .border_color(theme::border())
            .bg(theme::bg())
            .child(header_left)
            .child(
                CarbonButton::new("close-settings", crate::tr("Close settings (Esc)"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Close)
                    .icon_only(true)
                    .on_click(move |_, window, cx| {
                        desk_close.update(cx, |this, cx| this.close_settings(window, cx));
                    }),
            );

        let body: AnyElement = if !any_match {
            let desk_clear = cx.entity();
            let media = EmptyMedia::new();
            let icon_color = media.icon_color();
            div()
                .flex_1()
                .min_h(px(0.))
                .pt(px(24.))
                .px(px(32.))
                .child(
                    div().w_full().max_w(px(720.)).mx_auto().child(
                        Empty::new()
                            .child(
                                EmptyHeader::new()
                                    .child(
                                        media.child(
                                            CarbonGlyph::carbon(CarbonIcon::Search)
                                                .size_length(px(32.))
                                                .color(icon_color),
                                        ),
                                    )
                                    .child(EmptyTitle::new(crate::tr("No matching settings")))
                                    .child(EmptyDescription::new(crate::tr(
                                        "Try another word, or clear the search.",
                                    ))),
                            )
                            .child(
                                EmptyContent::new().child(
                                    CarbonButton::new(
                                        "settings-clear-search",
                                        crate::tr("Clear search"),
                                    )
                                    .variant(ButtonVariant::Tertiary)
                                    .size(ButtonSize::Sm)
                                    .on_click(
                                        move |_, window, cx| {
                                            desk_clear.update(cx, |this, cx| {
                                                this.pages.settings_search.update(cx, |i, cx| {
                                                    i.set_value("", window, cx);
                                                });
                                                cx.notify();
                                            });
                                        },
                                    ),
                                ),
                            ),
                    ),
                )
                .into_any_element()
        } else if let Some(id) = agent {
            let host = if self.is_read_only_host(self.pages.on) {
                Host::HERE
            } else {
                self.pages.on
            };
            self.agent_tab(&query, &faces, host, &id, window, cx)
        } else {
            self.carbon_tab(self.pages.tab, &query, &faces, cx)
        };

        div()
            .relative()
            .flex()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .bg(theme::bg())
            .overflow_hidden()
            .child(nav)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .child(top_bar)
                    .child(body),
            )
            .children(self.theme_editor_drawer(cx))
            .children(self.remove_project_dialog_overlay(cx))
            .children(self.thread_dialog_overlay(window, cx))
            .children(self.confirming_dialog_overlay(cx))
            .into_any_element()
    }

    /// `232px` Carbon settings sidebar (`SettingsSidebar.dc.html`).
    fn settings_sidebar(
        &self,
        faces: &Faces,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let q = query.to_lowercase();
        let editable_machines: Vec<&crate::hub::Machine> = self
            .machines
            .iter()
            .filter(|m| m.host == Host::HERE || m.scope != crate::access::Scope::Read)
            .collect();
        let hosts: Vec<Host> = editable_machines.iter().map(|m| m.host).collect();
        let shown_host = if hosts.contains(&self.pages.on) {
            self.pages.on
        } else {
            Host::HERE
        };
        let agent_names: Vec<(String, String)> = self
            .slots_on(shown_host)
            .map(|slot| {
                let id = slot.entry.id.clone();
                let name = self.name_of(&id);
                (id, name)
            })
            .filter(|(id, name)| {
                q.is_empty()
                    || name.to_lowercase().contains(&q)
                    || self.agent_page_matches(shown_host, id, &q)
            })
            .collect();
        let matched: Vec<Tab> = Tab::NAV_ORDER
            .into_iter()
            .filter(|&t| self.settings_tab_matches(t, &q, cx))
            .collect();
        let tab_matches = |tab: Tab| matched.contains(&tab);

        let mut visible_targets: Vec<NavTarget> = Vec::new();
        for &t in &Tab::APP_TABS {
            if tab_matches(t) {
                visible_targets.push(NavTarget::Tab(t));
            }
        }
        for (_, tabs) in Tab::MACHINE_GROUPS {
            for &tab in tabs {
                if tab_matches(tab) {
                    visible_targets.push(NavTarget::Tab(tab));
                }
                if tab == Tab::Agents {
                    for (id, _) in &agent_names {
                        visible_targets.push(NavTarget::Agent(shown_host, id.clone()));
                    }
                }
            }
        }
        for &t in &Tab::U0_TABS {
            if tab_matches(t) {
                visible_targets.push(NavTarget::Tab(t));
            }
        }

        let group_head = |label: SharedString| {
            ui::text(faces, label)
                .px(px(16.))
                .pb(px(8.))
                .text_size(px(crate::style::CAPTION))
                .line_height(px(16.))
                .weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::text2())
        };

        let app_items: Vec<AnyElement> = Tab::APP_TABS
            .into_iter()
            .filter(|&t| tab_matches(t))
            .map(|t| {
                self.settings_nav_row(faces, t, false, &visible_targets, window, cx)
                    .into_any_element()
            })
            .collect();

        let machine_items: Vec<ListItem> = editable_machines
            .iter()
            .map(|m| ListItem::labeled(m.host.0.to_string(), m.name.clone()))
            .collect();
        let desk_machine = cx.entity();
        let machine_select = Select::new("settings-machine")
            .label(crate::tr("Machine"))
            .kind(SelectType::Inline)
            .size(FieldSize::Sm)
            .layer(LayerLevel::Two)
            .readonly(hosts.len() < 2)
            .items(machine_items)
            .value(Some(shown_host.0.to_string()))
            .on_value_change(move |val, window, cx| {
                if let Some(raw) = val
                    && let Ok(h) = raw.parse::<u16>()
                    && hosts.contains(&Host(h))
                {
                    desk_machine.update(cx, |this, cx| {
                        this.pages.on = Host(h);
                        this.pages.agent = None;
                        this.pages.project = None;
                        this.pages.scope = None;
                        this.tasks.draft = None;
                        this.pages.confirm_delete_task = false;
                        this.pages.scroll_gen = this.pages.scroll_gen.wrapping_add(1);
                        this.pages.nav_scroll_to_active.set(true);
                        this.tab_shown(this.pages.tab, window, cx);
                        cx.notify();
                    });
                }
            });

        let mut machine_groups: Vec<AnyElement> = Vec::new();
        for (g_ix, (heading, tabs)) in Tab::MACHINE_GROUPS.into_iter().enumerate() {
            let mut rows: Vec<AnyElement> = Vec::new();
            for &tab in tabs {
                if tab_matches(tab) {
                    rows.push(
                        self.settings_nav_row(faces, tab, true, &visible_targets, window, cx)
                            .into_any_element(),
                    );
                }
                if tab == Tab::Agents {
                    for (id, name) in agent_names.iter().cloned() {
                        rows.push(self.settings_agent_nav_row(
                            faces,
                            shown_host,
                            id,
                            name,
                            &visible_targets,
                            window,
                            cx,
                        ));
                    }
                }
            }
            if !rows.is_empty() {
                machine_groups.push(
                    div()
                        .flex()
                        .flex_col()
                        .when(g_ix > 0, |d| d.mt(px(20.)))
                        .child(group_head(crate::tr(heading)))
                        .children(rows)
                        .into_any_element(),
                );
            }
        }

        let u0_items: Vec<AnyElement> = Tab::U0_TABS
            .into_iter()
            .filter(|&t| tab_matches(t))
            .map(|t| {
                self.settings_nav_row(faces, t, false, &visible_targets, window, cx)
                    .into_any_element()
            })
            .collect();

        let desk_clear_nav = cx.entity();
        let search_input = InputGroup::new("settings-search")
            .layer(LayerLevel::Two)
            .addon(
                InputGroupAddon::new().child(
                    CarbonGlyph::carbon(CarbonIcon::Search)
                        .size_length(px(16.))
                        .color(theme::role(ColorRole::IconSecondary)),
                ),
            )
            .input(
                InputGroupInput::new(&self.pages.settings_search)
                    .placeholder(crate::tr("Search settings")),
            )
            .when(!q.is_empty(), |g| {
                g.addon(
                    InputGroupAddon::new().align(AddonAlign::InlineEnd).child(
                        CarbonButton::new("settings-search-clear", crate::tr("Clear search"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Close)
                            .icon_only(true)
                            .on_click(move |_, window, cx| {
                                desk_clear_nav.update(cx, |this, cx| {
                                    this.pages
                                        .settings_search
                                        .update(cx, |i, cx| i.set_value("", window, cx));
                                    cx.notify();
                                });
                            }),
                    ),
                )
            });

        let nav_bg = theme::role(ColorRole::Layer01);
        let nav_clear = nav_bg.opacity(0.);
        let empty_nav = app_items.is_empty() && machine_groups.is_empty() && u0_items.is_empty();

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(crate::style::SETTINGS_NAV_WIDTH))
            .h_full()
            .bg(nav_bg)
            .border_r_1()
            .border_color(theme::border())
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(48.))
                    .px(px(16.))
                    .child(
                        ui::text(faces, crate::tr("Settings"))
                            .text_size(px(16.))
                            .line_height(px(22.))
                            .weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::text()),
                    ),
            )
            .child(div().flex_none().px(px(8.)).pb(px(16.)).child(search_input))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        ScrollArea::new("settings-nav-scroll")
                            .axes(ScrollAxes::Vertical)
                            .focusable(false)
                            .track_scroll(&self.pages.nav_scroll)
                            .flex_1()
                            .min_h(px(0.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .pt(px(4.))
                                    .pb(px(24.))
                                    .when(empty_nav, |d| {
                                        d.child(
                                            ui::text(faces, crate::tr("No matching pages"))
                                                .px(px(16.))
                                                .py(px(12.))
                                                .text_size(px(crate::style::CAPTION))
                                                .text_color(theme::text2()),
                                        )
                                    })
                                    .when(!app_items.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .child(group_head(crate::tr("This app")))
                                                .children(app_items),
                                        )
                                    })
                                    .when(!machine_groups.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .my(px(20.))
                                                .pt(px(12.))
                                                .pb(px(16.))
                                                .bg(theme::role(ColorRole::Layer02))
                                                .border_t_1()
                                                .border_b_1()
                                                .border_color(theme::border())
                                                .child(
                                                    div().px(px(16.)).pb(px(4.)).child(
                                                        div()
                                                            .w(px(148.))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .child(machine_select),
                                                    ),
                                                )
                                                .child(
                                                    ui::text(
                                                        faces,
                                                        crate::tr(
                                                            "Each page here is set per machine.",
                                                        ),
                                                    )
                                                    .px(px(16.))
                                                    .pb(px(16.))
                                                    .text_size(px(crate::style::CAPTION))
                                                    .line_height(px(16.))
                                                    .text_color(theme::text2()),
                                                )
                                                .children(machine_groups),
                                        )
                                    })
                                    .when(!u0_items.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .child(group_head(crate::tr("u0")))
                                                .children(u0_items),
                                        )
                                    }),
                            ),
                    )
                    .child(div().absolute().top_0().left_0().right_0().h(px(12.)).bg(
                        linear_gradient(
                            180.,
                            linear_color_stop(nav_bg, 0.),
                            linear_color_stop(nav_clear, 1.),
                        ),
                    ))
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(px(16.))
                            .bg(linear_gradient(
                                0.,
                                linear_color_stop(nav_bg, 0.),
                                linear_color_stop(nav_clear, 1.),
                            )),
                    ),
            )
    }

    fn step_settings_nav(
        &mut self,
        target: &NavTarget,
        targets: &[NavTarget],
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if targets.is_empty() {
            return false;
        }
        let cur = targets.iter().position(|t| t == target).unwrap_or(0);
        let next = match key {
            "down" => Some((cur + 1).min(targets.len() - 1)),
            "up" => Some(cur.saturating_sub(1)),
            "home" => Some(0),
            "end" => Some(targets.len() - 1),
            _ => None,
        };
        let Some(ix) = next.filter(|&ix| ix != cur) else {
            return false;
        };
        match &targets[ix] {
            NavTarget::Tab(t) => self.pick_settings_tab(*t, window, cx),
            NavTarget::Agent(host, id) => self.open_agent(*host, id, window, cx),
        }
        true
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "a sidebar item binds its tab, layer styling, keyboard targets and window focus"
    )]
    fn settings_nav_row(
        &self,
        faces: &Faces,
        tab: Tab,
        on_layer2: bool,
        targets: &[NavTarget],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let active = self.pages.tab == tab && self.pages.agent.is_none();
        let selected_bg = theme::role(if on_layer2 {
            ColorRole::LayerSelected02
        } else {
            ColorRole::LayerSelected01
        });
        let hover_bg = theme::role(if on_layer2 {
            ColorRole::LayerHover02
        } else {
            ColorRole::LayerHover01
        });
        let badge = self.tab_badge(tab).map(|(n, tone)| {
            let (bg, fg) = tone.colors();
            Badge::new(n.to_string()).size(BadgeSize::Sm).colors(bg, fg)
        });
        let row_id = SharedString::from(format!("snav-{tab:?}"));
        let focus = window
            .use_keyed_state(
                (gpui::ElementId::from(row_id.clone()), "focus"),
                cx,
                |_, cx| cx.focus_handle().tab_index(0).tab_stop(true),
            )
            .read(cx)
            .clone();
        let targets_owned = targets.to_vec();
        let label = tab.title();
        div()
            .id(row_id)
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .w_full()
            .min_h(px(32.))
            .py(px(6.))
            .px(px(16.))
            .cursor_pointer()
            .when(active, |d| {
                d.bg(selected_bg)
                    .child(reveal_active_nav(
                        self.pages.nav_scroll.clone(),
                        self.pages.nav_scroll_to_active.clone(),
                    ))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(3.))
                            .bg(theme::role(ColorRole::BorderInteractive)),
                    )
            })
            .when(!active, |d| d.hover(move |s| s.bg(hover_bg)))
            .child(
                CarbonGlyph::carbon(tab.carbon_icon())
                    .size_length(px(16.))
                    .color(if active {
                        theme::text()
                    } else {
                        theme::text2()
                    })
                    .flex_none(),
            )
            .child(
                ui::text(faces, label)
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(px(crate::style::BODY))
                    .line_height(px(18.))
                    .weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if active {
                        theme::text()
                    } else {
                        theme::text2()
                    }),
            )
            .children(badge)
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, window, cx| {
                let k = e.keystroke.key.as_str();
                if matches!(k, "enter" | "space") {
                    this.pick_settings_tab(tab, window, cx);
                    cx.stop_propagation();
                } else if this.step_settings_nav(
                    &NavTarget::Tab(tab),
                    &targets_owned,
                    k,
                    window,
                    cx,
                ) {
                    cx.stop_propagation();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.pick_settings_tab(tab, window, cx);
            }))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "an agent sidebar item binds its host, id, name, keyboard targets and window focus"
    )]
    fn settings_agent_nav_row(
        &self,
        faces: &Faces,
        host: Host,
        id: String,
        name: String,
        targets: &[NavTarget],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.pages.tab == Tab::Agents && self.pages.agent.as_ref() == Some(&id);
        let hover_bg = theme::role(ColorRole::LayerHover02);
        let ink = if active {
            theme::text()
        } else {
            theme::text2()
        };
        let row_id = SharedString::from(format!("snav-agent-{}-{id}", host.0));
        let focus = window
            .use_keyed_state(
                (gpui::ElementId::from(row_id.clone()), "focus"),
                cx,
                |_, cx| cx.focus_handle().tab_index(0).tab_stop(true),
            )
            .read(cx)
            .clone();
        let targets_owned = targets.to_vec();
        let id_key = id.clone();
        div()
            .id(row_id)
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .w_full()
            .min_h(px(32.))
            .py(px(6.))
            .px(px(16.))
            .cursor_pointer()
            .when(active, |d| {
                d.bg(theme::role(ColorRole::LayerSelected02))
                    .child(reveal_active_nav(
                        self.pages.nav_scroll.clone(),
                        self.pages.nav_scroll_to_active.clone(),
                    ))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(3.))
                            .bg(theme::role(ColorRole::BorderInteractive)),
                    )
            })
            .when(!active, |d| d.hover(move |s| s.bg(hover_bg)))
            .child(
                CarbonGlyph::carbon(CarbonIcon::Chip)
                    .size_length(px(16.))
                    .color(ink)
                    .flex_none(),
            )
            .child(
                ui::text(faces, name)
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(px(crate::style::BODY))
                    .line_height(px(18.))
                    .weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(ink),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, window, cx| {
                let k = e.keystroke.key.as_str();
                if matches!(k, "enter" | "space") {
                    this.open_agent(host, &id_key, window, cx);
                    cx.stop_propagation();
                } else if this.step_settings_nav(
                    &NavTarget::Agent(host, id_key.clone()),
                    &targets_owned,
                    k,
                    window,
                    cx,
                ) {
                    cx.stop_propagation();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_agent(host, &id, window, cx);
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    /// Under GPUI Fast a bare `overflow_y_scroll` column in the dialog's row
    /// is laid out as tall as what it holds, so it never scrolls: the dialog
    /// clipped the page list below Source control, and Devices, where a
    /// device is paired, could not be opened. gpui-kit's scroll area
    /// (`overflow_y_scrollbar`) is held to the dialog.
    #[test]
    fn the_settings_page_list_and_pages_scroll_in_gpui_kits_scroll_area() {
        fn check(dir: &std::path::Path) {
            for entry in std::fs::read_dir(dir).expect("pages dir reads") {
                let path = entry.expect("entry reads").path();
                if path.is_dir() {
                    check(&path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let source = std::fs::read_to_string(&path).expect("page file reads");
                    let code = source.split("#[cfg(test)]").next().unwrap_or(&source);
                    assert!(
                        !code.contains(".overflow_y_scroll()"),
                        "{} scrolls a settings column outside gpui-kit's scroll area",
                        path.display()
                    );
                }
            }
        }
        let pages_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pages");
        check(&pages_dir);
    }

    #[test]
    fn every_settings_page_resets_scroll_with_page_id() {
        let pages_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pages");
        for entry in std::fs::read_dir(&pages_dir).expect("pages dir reads") {
            let path = entry.expect("entry reads").path();
            if path.extension().is_none_or(|ext| ext != "rs")
                || path.file_name().is_some_and(|n| n == "srow.rs")
            {
                continue;
            }
            let source = std::fs::read_to_string(&path).expect("page file reads");
            let code = source.split("#[cfg(test)]").next().unwrap_or(&source);
            for call in ["carbon_page(", "carbon_page_with_tail("] {
                for (idx, _) in code.match_indices(call) {
                    let arg = code[idx + call.len()..].trim_start();
                    assert!(
                        arg.starts_with("self.page_id("),
                        "{} calls {call} without self.page_id(...): {:?}",
                        path.display(),
                        &arg[..arg.len().min(40)]
                    );
                }
            }
        }
    }
}
