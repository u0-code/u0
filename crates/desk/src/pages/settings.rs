//! The settings dialog (`SettingsSidebar` board + Carbon dialog shell): a
//! `1080×820` modal over the window with the `232px` `layer-01` page list down
//! the left (`This app`, the `layer-02` per-machine box headed by the inline
//! `Machine` picker, and `u0`) and the `720px`-centered Carbon page on the
//! right.

use std::time::SystemTime;

use gpui::component::{Sizable as _, kbd::Kbd, scroll::ScrollableElement as _};
use gpui::{
    AnyElement, Context, Div, Pixels, SharedString, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use u0ui::{
    components::{
        alert::{AlertAction, AlertVariant},
        badge::{Badge, BadgeSize},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        empty::{Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle},
        form::FieldSize,
        input_group::{AddonAlign, InputGroup, InputGroupAddon, InputGroupInput},
        list_box::ListItem,
        select::{Select, SelectType},
        spinner::{Spinner, SpinnerSize},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::workspace::settings::SettingsBadgeTone,
    theme::LayerLevel,
    tokens::ColorRole,
};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::fonts::Weighted as _;
use crate::{
    desk::Desk,
    fonts::Faces,
    hub::{Auth, Host, Stage, Up},
    registry::Way,
    theme,
    ui::{self, Weight},
    when,
};

/// How tall the settings dialog stands in `window`.
pub fn height(window: &Window) -> Pixels {
    (window.viewport_size().height - px(80.)).min(px(crate::style::SETTINGS_DIALOG_MAX_HEIGHT))
}

/// State placeholder kept on `Pages` for callers across `desk` (`Tab::Agents`
/// instances now render flat directly under `Agents` in the sidebar).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Folder;

impl Folder {
    /// Kept for `Desk::tab_shown`; agents list flatly below `Agents`.
    #[allow(
        clippy::unused_self,
        reason = "no-op stub kept for Desk::tab_shown in desk.rs while agents list flatly"
    )]
    pub fn shown(&mut self, _tab: Tab) {}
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
    pub(super) const NAV_ORDER: [Self; 26] = [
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
        if self.pages.tab != tab || self.pages.agent.is_some() {
            self.pages.tab = tab;
            self.pages.agent = None;
            self.pages.scroll_gen = self.pages.scroll_gen.wrapping_add(1);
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
        let query = self
            .pages
            .settings_search
            .read(cx)
            .value()
            .trim()
            .to_owned();

        let faces = crate::fonts::faces(cx).clone();
        let nav = self.settings_sidebar(&faces, &query, cx);
        let mname = self
            .machine(self.pages.on)
            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
        let agent = (self.pages.tab == Tab::Agents)
            .then(|| self.pages.agent.clone())
            .flatten();
        let any_match = query.is_empty()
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
            self.agent_tab(&query, &faces, self.pages.on, &id, cx)
        } else {
            self.carbon_tab(self.pages.tab, &query, &faces, window, cx)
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
            .into_any_element()
    }

    /// `232px` Carbon settings sidebar (`SettingsSidebar.dc.html`).
    fn settings_sidebar(&self, faces: &Faces, query: &str, cx: &mut Context<Self>) -> Div {
        let q = query.to_lowercase();
        let agent_names: Vec<(String, String)> = self
            .slots_on(self.pages.on)
            .map(|slot| {
                let id = slot.entry.id.clone();
                let name = self.name_of(&id);
                (id, name)
            })
            .filter(|(_, name)| q.is_empty() || name.to_lowercase().contains(&q))
            .collect();
        let matched: Vec<Tab> = Tab::NAV_ORDER
            .into_iter()
            .filter(|&t| self.settings_tab_matches(t, &q, cx))
            .collect();
        let tab_matches = |tab: Tab| matched.contains(&tab);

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
                self.settings_nav_row(faces, t, false, cx)
                    .into_any_element()
            })
            .collect();

        let machine_items: Vec<ListItem> = self
            .machines
            .iter()
            .map(|m| ListItem::labeled(m.host.0.to_string(), m.name.clone()))
            .collect();
        let hosts: Vec<Host> = self.machines.iter().map(|m| m.host).collect();
        let desk_machine = cx.entity();
        let machine_select = Select::new("settings-machine")
            .label(crate::tr("Machine"))
            .kind(SelectType::Inline)
            .size(FieldSize::Sm)
            .layer(LayerLevel::Two)
            .readonly(self.machines.len() < 2)
            .items(machine_items)
            .value(Some(self.pages.on.0.to_string()))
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
                        this.pages.scroll_gen = this.pages.scroll_gen.wrapping_add(1);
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
                        self.settings_nav_row(faces, tab, true, cx)
                            .into_any_element(),
                    );
                }
                if tab == Tab::Agents {
                    for (id, name) in agent_names.iter().cloned() {
                        rows.push(self.settings_agent_nav_row(faces, self.pages.on, id, name, cx));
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
                self.settings_nav_row(faces, t, false, cx)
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
                        div()
                            .id("settings-nav-scroll")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h(px(0.))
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
                                                crate::tr("Each page here is set per machine."),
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
                            })
                            // gpui-kit's scroll area: a bare `overflow_y_scroll`
                            // here grows as tall as its pages under GPUI Fast, and
                            // the dialog clips Devices, Diagnostics and the rest.
                            .overflow_y_scrollbar(),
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

    fn settings_nav_row(
        &self,
        faces: &Faces,
        tab: Tab,
        on_layer2: bool,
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
        let label = tab.title();
        div()
            .id(SharedString::from(format!("snav-{tab:?}")))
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
                d.bg(selected_bg).child(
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
            .on_click(cx.listener(move |this, _, window, cx| {
                this.pick_settings_tab(tab, window, cx);
            }))
    }

    fn settings_agent_nav_row(
        &self,
        faces: &Faces,
        host: Host,
        id: String,
        name: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.pages.tab == Tab::Agents && self.pages.agent.as_ref() == Some(&id);
        let hover_bg = theme::role(ColorRole::LayerHover02);
        let ink = if active {
            theme::text()
        } else {
            theme::text2()
        };
        div()
            .id(SharedString::from(format!("snav-agent-{}-{id}", host.0)))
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
                d.bg(theme::role(ColorRole::LayerSelected02)).child(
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
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_agent(host, &id, window, cx);
            }))
            .into_any_element()
    }

    /// The agents of the registry: switched on and off, installed.
    pub(super) fn agents_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let search = self
            .pages
            .agent_search
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let mut agents: Vec<_> = self
            .registry
            .agents
            .iter()
            .filter(|e| self.edited().enabled.contains(&e.id) || !matches!(e.way(), Way::None))
            .filter(|e| {
                search.is_empty()
                    || e.name.to_lowercase().contains(&search)
                    || e.id.to_lowercase().contains(&search)
            })
            .collect();
        let host = self.pages.on;
        agents.sort_by_key(|e| {
            let installed = self
                .here_on(host, &e.id)
                .is_some_and(|here| here.missing.is_none());
            (
                !installed,
                self.edited()
                    .enabled
                    .iter()
                    .position(|id| id == &e.id)
                    .unwrap_or(usize::MAX),
                e.name.to_lowercase(),
            )
        });
        let mut head: Vec<(SharedString, AnyElement)> = Vec::new();
        if let Some(first) = self.slots_on(host).next() {
            let id = first.entry.id.clone();
            head.push(
                SRow::new("agents-default-row", crate::tr("Default for new threads"))
                    .description(crate::tr("The first agent switched on."))
                    .control(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(ui::mark(faces, &self.mark_of(&id), 14.))
                            .child(
                                ui::text(faces, self.name_of(&id))
                                    .text_size(px(crate::style::CAPTION))
                                    .text_color(theme::text2()),
                            )
                            .children(
                                crate::keys::keys_of(cx, "new_session")
                                    .into_iter()
                                    .map(Kbd::new),
                            ),
                    )
                    .into_search_row(),
            );
        }
        if let Some(trouble) = self.registry_trouble.clone() {
            let empty_reg = self.registry.agents.is_empty();
            let shown = if empty_reg {
                Empty::new()
                    .child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(crate::tr("Registry not read yet")))
                            .child(EmptyDescription::new(trouble)),
                    )
                    .child(
                        EmptyContent::new().child(
                            CarbonButton::new(
                                "empty-refresh-registry",
                                crate::tr("Read the registry again"),
                            )
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Renew)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_registry(cx))),
                        ),
                    )
                    .into_any_element()
            } else {
                let desk = cx.entity();
                let again = AlertAction::new(crate::tr("Read the registry again"))
                    .on_click(move |_, cx| desk.update(cx, Self::refresh_registry));
                crate::desk::banners::banner(
                    "registry-trouble",
                    AlertVariant::Error,
                    crate::tr("Registry not read yet"),
                    trouble,
                    None,
                    Some(again),
                )
            };
            head.push(whole_row("registry-trouble-row", "", shown));
        }
        if self.registry.agents.is_empty() && self.registry_trouble.is_none() {
            head.push(whole_row(
                "registry-reading-row",
                "",
                Spinner::new("registry-reading")
                    .size(SpinnerSize::Inline)
                    .description(crate::tr("Reading the registry…")),
            ));
        }
        for slot in self.slots_on(host) {
            if let crate::hub::Stage::Missing(m @ crate::registry::Missing::Runner(_)) = &slot.stage
            {
                let (agent_id, name) = (slot.entry.id.clone(), self.name_of(&slot.entry.id));
                let body = m.say(&name);
                let desk = cx.entity();
                let id = agent_id.clone();
                let again = AlertAction::new(crate::tr("Try again")).on_click(move |_, cx| {
                    let id = id.clone();
                    desk.update(cx, |this, cx| this.recheck(host, &id, cx));
                });
                head.push(whole_row(
                    SharedString::from(format!("missing-runner-row-{agent_id}")),
                    "",
                    crate::desk::banners::banner(
                        SharedString::from(format!("missing-runner-{agent_id}")),
                        AlertVariant::Error,
                        crate::tr_with("%{name} cannot start yet", &[("name", &name)]),
                        body,
                        None,
                        Some(again),
                    ),
                ));
            }
        }
        let acts = self.settings_on(host).outside_acts;
        let desk_acts = cx.entity();
        head.push(
            SRow::new("outside-acts-row", crate::tr("Agents outside u0 may act"))
                .description(crate::tr(
                    "Off, they only read. On, they may write or stop a turn, asking you first.",
                ))
                .switch(acts, move |on, _, cx| {
                    desk_acts.update(cx, |this, cx| {
                        this.settings_on_mut(host).outside_acts = on;
                        this.save_settings_on(host);
                        cx.notify();
                    });
                })
                .into_search_row(),
        );
        head.push(
            SRow::new("new-tools-key-row", crate::tr("Key for agents outside u0"))
                .description(crate::tr(
                    "The key survives restarts; a new key revokes the old one.",
                ))
                .control(
                    gpui::component::button::Button::new("new-tools-key")
                        .small()
                        .label(crate::tr("New key"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.call(host, crate::proto::Call::NewToolsKey);
                            cx.notify();
                        })),
                )
                .into_search_row(),
        );
        head.push(whole_row(
            "agent-search-row",
            "search",
            InputGroup::new("agent-search")
                .layer(LayerLevel::Two)
                .addon(
                    InputGroupAddon::new().child(
                        CarbonGlyph::carbon(CarbonIcon::Search)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::IconSecondary)),
                    ),
                )
                .input(
                    InputGroupInput::new(&self.pages.agent_search)
                        .placeholder(crate::tr("Search the ACP registry")),
                ),
        ));
        let rows: Vec<(SharedString, AnyElement)> = agents
            .into_iter()
            .map(|e| {
                whole_row(
                    SharedString::from(format!("agent-row-{}", e.id)),
                    format!("{} {}", e.name, e.id),
                    self.agent_row(faces, &e.id, cx),
                )
            })
            .collect();
        let read = self.registry_read.map_or_else(
            || crate::tr("Registry not read yet"),
            |t| match when::ago(t, SystemTime::now()).as_str() {
                "now" => crate::tr("Registry checked just now"),
                ago => crate::tr_with("Registry checked %{ago} ago", &[("ago", &ago)]),
            },
        );
        let groups = vec![
            SGroup::of("", head),
            SGroup::of(crate::tr("Agents"), rows).description(crate::tr_with(
                "u0 keeps its settings and the agents it installs in %{home}.",
                &[("home", &Desk::shown(self.home_on(self.pages.on)))],
            )),
            SGroup::new(
                "",
                vec![
                    SRow::new("registry-refresh-row", read).control(
                        super::srow::button(
                            "refresh",
                            crate::tr("Read the registry again"),
                            Weight::Secondary,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_registry(cx))),
                    ),
                ],
            ),
            SGroup::of(
                crate::tr("Add u0 to an agent"),
                vec![whole_row(
                    "agents-mcp-row",
                    "mcp tools",
                    super::pairing::add_u0_to_agent_card("agents-mcp"),
                )],
            ),
        ];
        carbon_page(
            "settings-agents",
            Tab::Agents.title(),
            crate::tr("Turn on the agents you use."),
            self.carbon_settings_banner(Tab::Agents, cx),
            groups,
            query,
            faces,
        )
    }

    fn agent_row(&self, faces: &Faces, id: &str, cx: &mut Context<Self>) -> Div {
        let Some(e) = self.registry.agents.iter().find(|e| e.id == id) else {
            return div();
        };
        let host = self.pages.on;
        let on = self.edited().enabled.contains(&e.id);
        let here = self.here_on(host, &e.id).cloned().unwrap_or_default();
        let installed = self.here_on(host, &e.id).is_some() && here.missing.is_none();
        let name = self.name_of(&e.id);
        let how = match e.way() {
            Way::Archive => crate::tr("binary"),
            Way::Runner { runner, .. } => runner.into(),
            Way::None => crate::tr("unavailable"),
        };
        let version = here.installed.unwrap_or_else(|| e.version.clone());
        let line = match (
            installed,
            on,
            e.way(),
            self.slot(host, &e.id).map(|s| &s.auth),
        ) {
            (true, true, _, Some(Auth::Ready)) => crate::tr_with(
                "%{version} · %{how} · signed in",
                &[("version", &version), ("how", &how)],
            ),
            (true, true, _, Some(Auth::Needed(_))) => crate::tr_with(
                "%{version} · %{how} · needs sign-in",
                &[("version", &version), ("how", &how)],
            ),
            (true, true, _, _) => format!("{version} · {how}").into(),
            (true, false, Way::Archive, _) => {
                crate::tr_with("%{version} installed · off", &[("version", &version)])
            }
            (true, false, _, _) => crate::tr_with("runs with %{how} · off", &[("how", &how)]),
            (false, _, _, _) => crate::tr("not installed"),
        };
        let (id, page_id) = (e.id.clone(), e.id.clone());
        let control = if installed || on {
            super::srow::flip(
                SharedString::from(format!("toggle-{id}")),
                e.name.clone(),
                on,
                cx,
                move |this, _, cx| this.toggle_agent(host, &id, cx),
            )
            .into_any_element()
        } else {
            super::srow::button(
                SharedString::from(format!("get-{id}")),
                crate::tr("Install"),
                Weight::Secondary,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_agent(host, &id, window, cx);
            }))
            .into_any_element()
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .w_full()
            .child(div().when(!on, |d| d.opacity(0.45)).child(ui::mark(
                faces,
                &self.mark_of(&e.id),
                24.,
            )))
            .child(
                div()
                    .id(SharedString::from(format!("aname-{page_id}")))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .cursor_pointer()
                    .child(ui::text(faces, name).weight(gpui::FontWeight::MEDIUM))
                    .child(ui::fine(faces, line))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_agent(host, &page_id, window, cx);
                    })),
            )
            .child(control)
    }

    pub(super) fn storage(&self, cx: &mut Context<Self>) -> SGroup {
        use crate::tidy::Tidy;
        use u0ui::u0::diagnostics::{StorageBreakdown, StorageItem, StorageTexts};
        let free = self.pages.sizes.free_bytes;
        let can_tidy = self.store_refused(self.pages.on).is_none();
        let storage_items: Vec<StorageItem> = (self.pages.sizes.buckets.iter())
            .map(|b| {
                let mut detail = if free > 0 && b.label == "Worktrees" {
                    crate::tr_with(
                        "%{detail} · %{free} free",
                        &[("detail", &b.detail), ("free", &crate::tidy::shown(free))],
                    )
                    .to_string()
                } else {
                    b.detail.clone()
                };
                if let Some(c) = b.cleanable.filter(|&c| c > 0) {
                    detail = format!(
                        "{detail} · {}",
                        crate::tr_with(
                            "%{size} · %{freed} can be freed",
                            &[
                                ("size", &crate::tidy::shown(b.bytes)),
                                ("freed", &crate::tidy::shown(c)),
                            ],
                        )
                    );
                }
                let mut item = StorageItem::new(b.label.clone(), detail, b.bytes as f64);
                let tidy_label = match b.label.as_str() {
                    "Worktrees"
                    | "Thread database"
                    | "Checkpoints"
                    | "Snapshots and attachments"
                        if can_tidy && b.cleanable.is_some_and(|c| c > 0) =>
                    {
                        Some(crate::tr("Remove"))
                    }
                    _ => None,
                };
                if let Some(t) = tidy_label {
                    item = item.tidy(t);
                }
                item
            })
            .collect();
        let desk = cx.entity();
        let mut breakdown = StorageBreakdown::new("storage-breakdown", storage_items)
            .texts(StorageTexts {
                kept: crate::tr("Kept"),
                ..StorageTexts::default()
            })
            .on_tidy(move |label, _, cx| {
                let what = match label.as_ref() {
                    "Worktrees" => Some(Tidy::Worktrees),
                    "Thread database" => Some(Tidy::Records),
                    "Checkpoints" => Some(Tidy::Checkpoints),
                    "Snapshots and attachments" => Some(Tidy::Snapshots),
                    _ => None,
                };
                if let Some(what) = what {
                    desk.update(cx, |this, cx| this.tidy(what, cx));
                }
            });
        if free > 0 {
            breakdown = breakdown.total(free as f64);
        }
        let mut items = vec![whole_row(
            "storage-breakdown-row",
            "storage worktrees records checkpoints snapshots tidy",
            breakdown,
        )];
        if let Some(tidied) = self.pages.tidied.clone() {
            items.push(
                SRow::new("storage-tidied", crate::tr("Tidy"))
                    .description(tidied)
                    .into_search_row(),
            );
        }
        if let Some(refused) = self.store_refused(self.pages.on).cloned() {
            items.push(whole_row(
                "store-refused-row",
                "",
                ui::trouble("store-refused", refused),
            ));
        }
        SGroup::of(crate::tr("What u0 keeps"), items).description(crate::tr_with(
            "In %{home}. Uncommitted worktrees are kept; undo covers this run only.",
            &[("home", &Desk::shown(self.home_on(self.pages.on)))],
        ))
    }

    fn archived_projects(&self, cx: &mut Context<Self>) -> Option<SGroup> {
        let items: Vec<SRow> = (self.edited().prefs.iter())
            .filter(|(_, p)| p.archived)
            .enumerate()
            .map(|(n, (folder, _))| {
                let f = crate::desk::Place::new(self.pages.on, folder.clone());
                SRow::new(
                    SharedString::from(format!("archived-project-{n}")),
                    self.project_name(&f),
                )
                .description(Desk::shown(folder))
                .control(
                    super::srow::button(
                        SharedString::from(format!("restore-p-{n}")),
                        crate::tr("Restore"),
                        Weight::Secondary,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.restore_project(&f, cx))),
                )
            })
            .collect();
        (!items.is_empty()).then(|| SGroup::new(crate::tr("Archived projects"), items))
    }

    pub(super) fn archive_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut list: Vec<(SharedString, AnyElement)> = (self.sessions.all.iter())
            .filter(|s| s.meta.flags.archived && !self.deleting(s.key))
            .map(|s| {
                whole_row(
                    SharedString::from(format!("archived-row-{}", s.key)),
                    s.meta.title.clone(),
                    self.archived_row(faces, s.key, cx),
                )
            })
            .collect();
        if list.is_empty() {
            list.push(
                SRow::new("archive-empty", crate::tr("Nothing archived"))
                    .description(crate::tr(
                        "Threads you archive from their menu show here, read only.",
                    ))
                    .into_search_row(),
            );
        }
        let mut groups = vec![SGroup::of(crate::tr("Archived threads"), list)];
        groups.extend(self.archived_projects(cx));
        carbon_page(
            "settings-archive",
            Tab::Archive.title(),
            crate::tr("Threads and projects put away. Restore one to put it back in the sidebar."),
            self.carbon_settings_banner(Tab::Archive, cx),
            groups,
            query,
            faces,
        )
    }

    fn archived_row(&self, faces: &Faces, key: u64, cx: &mut Context<Self>) -> Div {
        let Some(s) = self.sessions.at(key) else {
            return div();
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .w_full()
            .child(ui::mark(faces, &self.mark_of(&s.meta.agent), 16.))
            .child(
                div()
                    .id(SharedString::from(format!("read-{key}")))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show(key, window, cx);
                    }))
                    .child(ui::one_line(
                        ui::text(faces, s.meta.title.clone()).text_size(px(crate::style::LABEL)),
                    ))
                    .child(ui::fine(
                        faces,
                        format!(
                            "{} · {}",
                            Desk::shown(&s.meta.project),
                            when::ago(s.meta.updated, SystemTime::now())
                        ),
                    )),
            )
            .child(
                super::srow::button(
                    SharedString::from(format!("restore-{key}")),
                    crate::tr("Restore"),
                    Weight::Secondary,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.restore(key, cx))),
            )
            .child(
                super::srow::button(
                    SharedString::from(format!("delete-{key}")),
                    crate::tr("Delete"),
                    Weight::Quiet,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask_delete(vec![key], window, cx);
                })),
            )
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
}
