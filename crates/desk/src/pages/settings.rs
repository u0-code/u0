//! The settings dialog (`SettingsSidebar` board + Carbon dialog shell): a
//! `1080×820` modal over the window with the `232px` `layer-01` page list down
//! the left (`This app`, the `layer-02` per-machine box headed by the inline
//! `Machine` picker, and `u0`) and the `720px`-centered Carbon page on the
//! right.

use std::time::SystemTime;

use gpui::component::{Sizable as _, input::Input, kbd::Kbd, scroll::ScrollableElement as _};
use gpui::{
    AnyElement, App, Context, Div, Pixels, SharedString, WeakEntity, Window, div, prelude::*, px,
    rgb,
};
use u0ui::{
    components::{
        badge::{Badge, BadgeSize},
        breadcrumb::{Breadcrumb, BreadcrumbItem, BreadcrumbSize},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        form::FieldSize,
        list_box::ListItem,
        select::{Select, SelectType},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::workspace::settings::SettingsBadgeTone,
    theme::LayerLevel,
    tokens::ColorRole,
};

use super::srow::{Group, Item, Page, group, item, whole};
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

/// The settings sidebar's Agents folder: the agents under the Agents row.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Folder {
    open: bool,
}

impl Folder {
    /// The settings show `tab`, by whatever route: the Agents page opens
    /// the folder on the agents it is the page of.
    pub fn shown(&mut self, tab: Tab) {
        self.open |= tab == Tab::Agents;
    }

    /// Opened or closed by its chevron.
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Whether the agents show: the folder open, or a search typed, which
    /// shows the agents it matches.
    pub fn shows(self, searching: bool) -> bool {
        self.open || searching
    }
}

/// A tab of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    General,
    Appearance,
    Chat,
    Browser,
    Voice,
    NewThreads,
    Writing,
    Agents,
    Archive,
    Keybindings,
    Usage,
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
    pub const ALL: [Self; 24] = [
        Self::General,
        Self::Devices,
        Self::Appearance,
        Self::Chat,
        Self::Diffs,
        Self::Keybindings,
        Self::Browser,
        Self::Voice,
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
        Self::About,
    ];

    const APP_TABS: [Self; 7] = [
        Self::General,
        Self::Appearance,
        Self::Chat,
        Self::Diffs,
        Self::Keybindings,
        Self::Browser,
        Self::Voice,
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

    const U0_TABS: [Self; 2] = [Self::Telemetry, Self::About];

    /// Its page heading, in your language.
    pub fn title(self) -> SharedString {
        crate::tr(match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Chat => "Chat",
            Self::Browser => "Browser",
            Self::Voice => "Voice",
            Self::NewThreads => "New threads",
            Self::Writing => "Writing",
            Self::Agents => "Agents",
            Self::Archive => "Archive",
            Self::Keybindings => "Keybindings",
            Self::Projects => "Projects",
            Self::Usage => "Usage",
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
            Self::Keybindings => CarbonIcon::Keyboard,
            Self::Agents => CarbonIcon::Bot,
            Self::NewThreads => CarbonIcon::Add,
            Self::Writing => CarbonIcon::Edit,
            Self::Tasks => CarbonIcon::Calendar,
            Self::Workflows => CarbonIcon::Flow,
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
            Self::NewThreads => "plus",
            Self::Writing => "pencil",
            Self::Agents => "plug",
            Self::Archive => "archive",
            Self::Keybindings => "keyboard",
            Self::Projects => "folder",
            Self::Usage => "gauge",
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
                | Self::Keybindings
                | Self::Telemetry
                | Self::About
        )
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|&t| t == self).unwrap_or(0)
    }
}

impl Desk {
    /// The page of `tab` that is not drawn row by row (`carbon_tab`).
    fn tab_page(&self, tab: Tab, w: &WeakEntity<Desk>, cx: &App) -> Page {
        let paged = |lede: &str, groups: Vec<Group>| {
            Page::new(tab.title())
                .description(crate::tr(lede))
                .groups(groups)
        };
        match tab {
            Tab::Agents => paged("Turn on the agents you use.", self.agents(w, cx)),
            Tab::Archive => paged(
                "Threads and projects put away. Restore one to put it back in the sidebar.",
                self.sessions_tab(w),
            ),
            Tab::Diagnostics => paged(
                "What u0 runs on this Mac, and what went wrong.",
                self.diagnostics(w),
            ),
            Tab::Tasks => paged(
                "Prompts said to an agent on a schedule, a webhook or an event, even with the window closed.",
                self.tasks(w),
            ),
            Tab::Telemetry => paged(
                "How much this machine tells the people who make u0.",
                self.telemetry_tab(w),
            ),
            Tab::Projects => self.projects_tab(w),
            Tab::Devices => self.devices_tab(w),
            _ => self
                .own_tab(tab, w, cx)
                .unwrap_or_else(|| Page::new(tab.title())),
        }
    }

    /// Select `tab` inside the open settings dialog.
    pub(crate) fn pick_settings_tab(
        &mut self,
        tab: Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Usage and Workflows are pages of the window: picked here, the
        // settings close onto them, as their keys and the palette do.
        if matches!(tab, Tab::Usage | Tab::Workflows) {
            self.open_tab(tab, window, cx);
            return;
        }
        if self.pages.tab != tab || self.pages.agent.is_some() {
            self.pages.tab = tab;
            self.pages.agent = None;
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
    pub(crate) fn settings_dialog(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let query = self
            .pages
            .settings_search
            .read(cx)
            .value()
            .trim()
            .to_owned();

        let faces = crate::fonts::faces(cx).clone();
        let nav = self.settings_sidebar(&faces, &query, cx);
        // Telemetry is the server's, though listed under u0; About is the
        // same wherever it is read.
        let scope_hint = if self.pages.tab.is_per_machine() || self.pages.tab == Tab::Telemetry {
            let mname = self
                .machine(self.pages.on)
                .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
            crate::tr_with(
                "Machine: %{name} · ⌘, opens settings, Esc closes them",
                &[("name", &mname)],
            )
        } else if self.pages.tab == Tab::About {
            crate::tr("u0 · the same on every machine")
        } else {
            crate::tr("This app · ⌘, opens settings, Esc closes them")
        };
        let desk_close = cx.entity();
        let crumb = self.pages.agent.clone().map(|id| {
            let machine = self
                .machine(self.pages.on)
                .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
            let desk = cx.entity();
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .items_center()
                .gap(px(4.))
                .child(
                    Breadcrumb::new("agent-crumb")
                        .size(BreadcrumbSize::Sm)
                        .no_trailing_slash(true)
                        .item(BreadcrumbItem::new(Tab::Agents.title()).on_click(
                            move |window, cx| {
                                desk.update(cx, |this, cx| {
                                    this.pick_settings_tab(Tab::Agents, window, cx);
                                });
                            },
                        ))
                        .item(BreadcrumbItem::new(self.name_of(&id)).current(true)),
                )
                .child(
                    ui::text(
                        &faces,
                        format!(
                            "· {}",
                            crate::tr_with("on %{machine}", &[("machine", &machine)])
                        ),
                    )
                    .flex_none()
                    .text_size(px(crate::style::CAPTION))
                    .line_height(px(16.))
                    .text_color(theme::text2()),
                )
        });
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
            .child(crumb.unwrap_or_else(|| {
                div().flex().flex_1().min_w(px(0.)).child(
                    ui::text(&faces, scope_hint)
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(crate::style::CAPTION))
                        .line_height(px(16.))
                        .text_color(theme::text2()),
                )
            }))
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

        let agent = (self.pages.tab == Tab::Agents)
            .then(|| self.pages.agent.clone())
            .flatten();
        let body: AnyElement = if let Some(id) = agent {
            self.agent_tab(&faces, self.pages.on, &id, cx)
        } else if let Some(carbon) = self.carbon_tab(self.pages.tab, &query, &faces, cx) {
            carbon
        } else {
            let w = cx.entity().downgrade();
            let tab = self.pages.tab;
            let banner = self.carbon_settings_banner(tab, cx);
            self.tab_page(tab, &w, cx).draw(
                &format!("settings-{}", tab.index()),
                banner,
                &query,
                &faces,
            )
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
        let tab_matches = |tab: Tab| {
            q.is_empty()
                || tab.title().to_lowercase().contains(&q)
                || tab == self.pages.tab
                // The folder's head stands over the agents a search finds.
                || (tab == Tab::Agents && !agent_names.is_empty())
        };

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
                    let row = self.settings_nav_row(faces, tab, true, cx);
                    rows.push(if tab == Tab::Agents {
                        self.agents_folder(row, !q.is_empty(), cx)
                    } else {
                        row.into_any_element()
                    });
                }
                if tab == Tab::Agents && self.pages.agents.shows(!q.is_empty()) {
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

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(crate::style::SETTINGS_NAV_WIDTH))
            .h_full()
            .bg(theme::role(ColorRole::Layer01))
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
            .child(
                div().flex_none().px(px(8.)).pb(px(16.)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(32.))
                        .px(px(8.))
                        .bg(theme::role(ColorRole::Field02))
                        .border_b_1()
                        .border_color(theme::role(ColorRole::BorderStrong01))
                        .child(
                            CarbonGlyph::carbon(CarbonIcon::Search)
                                .size_length(px(16.))
                                .color(theme::role(ColorRole::IconSecondary))
                                .flex_none(),
                        )
                        .child(
                            div().flex_1().min_w(px(0.)).child(
                                Input::new(&self.pages.settings_search)
                                    .appearance(false)
                                    .cleanable(true),
                            ),
                        ),
                ),
            )
            .child(
                div()
                    .id("settings-nav-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .pt(px(4.))
                    .pb(px(24.))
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
                                .child(div().px(px(16.)).pb(px(4.)).child(machine_select))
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
            let (bg, fg) = match tone {
                SettingsBadgeTone::Warning => (
                    theme::role(ColorRole::SupportWarning),
                    rgb(0x0016_1616).into(),
                ),
                // On dark, the lighter red of error text, as the board's
                // badges: the support red is hard to read there.
                _ if theme::is_light() => (theme::role(ColorRole::SupportError), gpui::white()),
                _ => (theme::role(ColorRole::TextError), rgb(0x0016_1616).into()),
            };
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
            .h(px(32.))
            // Right, half the left: the longest label, "Maintenance &
            // diagnostics", fits when it is the page shown (semibold).
            .pl(px(16.))
            .pr(px(8.))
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
                    .truncate()
                    .text_size(px(crate::style::BODY))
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

    /// The Agents row as a folder: a chevron that opens it on its agents,
    /// and closes it again. It says what is shown: while a search shows
    /// the agents it finds, it is open, and waits for the search to end.
    fn agents_folder(
        &self,
        row: gpui::Stateful<Div>,
        searching: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.pages.agents.shows(searching);
        let desk = cx.entity();
        row.child(
            CarbonButton::new(
                "snav-agents-folder",
                crate::tr(if open {
                    "Hide the agents"
                } else {
                    "Show the agents"
                }),
            )
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .icon(if open {
                CarbonIcon::ChevronDown
            } else {
                CarbonIcon::ChevronRight
            })
            .icon_only(true)
            .disabled(searching)
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                desk.update(cx, |this, cx| {
                    this.pages.agents.toggle();
                    cx.notify();
                });
            }),
        )
        .into_any_element()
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
            .h(px(32.))
            // Inside the folder: its mark under the folder's label.
            .pl(px(44.))
            .pr(px(16.))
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
            .child(ui::mark(faces, &self.mark_of(&id), 16.))
            .child(
                ui::text(faces, name)
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(crate::style::BODY))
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
    fn agents(&self, w: &WeakEntity<Desk>, cx: &App) -> Vec<Group> {
        let query = self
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
                query.is_empty()
                    || e.name.to_lowercase().contains(&query)
                    || e.id.to_lowercase().contains(&query)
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
        let mut head: Vec<Item> = Vec::new();
        if let Some(first) = self.slots_on(host).next() {
            let id = first.entry.id.clone();
            head.push(item(
                w,
                crate::tr("Default for new threads"),
                crate::tr("The first agent switched on."),
                move |d, faces, cx| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(ui::mark(faces, &d.mark_of(&id), 14.))
                        .child(
                            ui::text(faces, d.name_of(&id))
                                .text_size(px(crate::style::CAPTION))
                                .text_color(theme::text2()),
                        )
                        .children(
                            crate::keys::keys_of(cx, "new_session")
                                .into_iter()
                                .map(Kbd::new),
                        )
                        .into_any_element()
                },
            ));
        }
        if let Some(trouble) = self.registry_trouble.clone() {
            let empty_reg = self.registry.agents.is_empty();
            head.push(whole(w, &[], move |_, _, cx| {
                use u0ui::components::alert::{AlertAction, AlertVariant};
                use u0ui::components::empty::{
                    Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle,
                };
                use u0ui::prelude::*;
                if empty_reg {
                    Empty::new()
                        .child(
                            EmptyHeader::new()
                                .child(EmptyTitle::new(crate::tr("Registry not read yet")))
                                .child(EmptyDescription::new(trouble.clone())),
                        )
                        .child(
                            EmptyContent::new().child(
                                Button::new(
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
                        trouble.clone(),
                        None,
                        Some(again),
                    )
                    .into_any_element()
                }
            }));
        }
        if self.registry.agents.is_empty() && self.registry_trouble.is_none() {
            head.push(whole(w, &[], |_, _, _| {
                use u0ui::components::spinner::{Spinner, SpinnerSize};
                Spinner::new("registry-reading")
                    .size(SpinnerSize::Inline)
                    .description(crate::tr("Reading the registry…"))
                    .into_any_element()
            }));
        }
        for slot in self.slots_on(host) {
            if let crate::hub::Stage::Missing(m @ crate::registry::Missing::Runner(_)) = &slot.stage
            {
                let (agent_id, name) = (slot.entry.id.clone(), self.name_of(&slot.entry.id));
                let body = m.say(&name);
                head.push(whole(w, &[], move |_, _, cx| {
                    use u0ui::components::alert::{AlertAction, AlertVariant};
                    let desk = cx.entity();
                    let id = agent_id.clone();
                    let again = AlertAction::new(crate::tr("Try again")).on_click(move |_, cx| {
                        let id = id.clone();
                        desk.update(cx, |this, cx| this.recheck(host, &id, cx));
                    });
                    crate::desk::banners::banner(
                        SharedString::from(format!("missing-runner-{agent_id}")),
                        AlertVariant::Error,
                        crate::tr_with("%{name} cannot start yet", &[("name", &name)]),
                        body.clone(),
                        None,
                        Some(again),
                    )
                    .into_any_element()
                }));
            }
        }
        let acts = self.settings_on(host).outside_acts;
        head.push(item(
            w,
            crate::tr("Agents outside u0 may act"),
            crate::tr("Off, they only read. On, they may write or stop a turn, asking you first."),
            move |_, _, cx| {
                super::srow::flip(
                    "outside-acts",
                    crate::tr("Agents outside u0 may act"),
                    acts,
                    cx,
                    move |this, _, cx| {
                        this.settings_on_mut(host).outside_acts = !acts;
                        this.save_settings_on(host);
                        cx.notify();
                    },
                )
                .into_any_element()
            },
        ));
        head.push(item(
            w,
            crate::tr("Key for agents outside u0"),
            crate::tr("The key survives restarts; a new key revokes the old one."),
            move |_, _, cx| {
                gpui::component::button::Button::new("new-tools-key")
                    .small()
                    .label(crate::tr("New key"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.call(host, crate::proto::Call::NewToolsKey);
                        cx.notify();
                    }))
                    .into_any_element()
            },
        ));
        head.push(whole(w, &["search"], |d, _, _| {
            Input::new(&d.pages.agent_search)
                .small()
                .prefix(ui::icon("search", 14.).text_color(theme::faint()))
                .into_any_element()
        }));
        let rows = agents
            .into_iter()
            .map(|e| {
                let id = e.id.clone();
                whole(w, &[], move |d, faces, cx| {
                    d.agent_row(faces, &id, cx).into_any_element()
                })
                .keywords([e.name.clone(), e.id.clone()])
            })
            .collect();
        let read = self.registry_read.map_or_else(
            || crate::tr("Registry not read yet"),
            |t| match when::ago(t, SystemTime::now()).as_str() {
                "now" => crate::tr("Registry checked just now"),
                ago => crate::tr_with("Registry checked %{ago} ago", &[("ago", &ago)]),
            },
        );
        vec![
            Group::new().items(head),
            group(crate::tr("Agents"), rows).description(crate::tr_with(
                "u0 keeps its settings and the agents it installs in %{home}.",
                &[("home", &Desk::shown(self.home_on(self.pages.on)))],
            )),
            Group::new().item(item(w, read, "", |_, _, cx| {
                super::srow::button(
                    "refresh",
                    crate::tr("Read the registry again"),
                    Weight::Secondary,
                )
                .on_click(cx.listener(|this, _, _, cx| this.refresh_registry(cx)))
                .into_any_element()
            })),
            group(
                crate::tr("Add u0 to an agent"),
                vec![whole(w, &["mcp", "tools"], |_, _, _| {
                    super::pairing::add_u0_to_agent_card("agents-mcp").into_any_element()
                })],
            ),
        ]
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

    pub(super) fn storage(&self, w: &WeakEntity<Desk>) -> Group {
        use crate::tidy::Tidy;
        let free = self.pages.sizes.free_bytes;
        let mut items: Vec<Item> = (self.pages.sizes.buckets.iter())
            .map(|b| {
                let size = match b.cleanable {
                    Some(c) if c > 0 => crate::tr_with(
                        "%{size} · %{freed} can be freed",
                        &[
                            ("size", &crate::tidy::shown(b.bytes)),
                            ("freed", &crate::tidy::shown(c)),
                        ],
                    )
                    .to_string(),
                    _ => crate::tidy::shown(b.bytes),
                };
                let detail = if free > 0 && b.label == "Worktrees" {
                    crate::tr_with(
                        "%{detail} · %{free} free",
                        &[("detail", &b.detail), ("free", &crate::tidy::shown(free))],
                    )
                    .to_string()
                } else {
                    b.detail.clone()
                };
                item(w, b.label.clone(), detail, move |_, faces, _| {
                    ui::fine(faces, size.clone()).into_any_element()
                })
            })
            .collect();
        if self.store_refused(self.pages.on).is_none() {
            items.push(
                item(
                    w,
                    crate::tr("Tidy"),
                    self.pages.tidied.clone().unwrap_or_default(),
                    |_, _, cx| {
                        let button = |id: &'static str, label: &'static str, what: Tidy| {
                            super::srow::button(id, crate::tr(label), Weight::Secondary)
                                .on_click(cx.listener(move |this, _, _, cx| this.tidy(what, cx)))
                        };
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(button(
                                "tidy-records",
                                "Remove records no thread keeps",
                                Tidy::Records,
                            ))
                            .child(button(
                                "tidy-worktrees",
                                "Remove worktrees no thread works in",
                                Tidy::Worktrees,
                            ))
                            .child(button(
                                "tidy-checkpoints",
                                "Remove checkpoints of earlier runs",
                                Tidy::Checkpoints,
                            ))
                            .into_any_element()
                    },
                )
                .stacked(),
            );
        }
        if let Some(refused) = self.store_refused(self.pages.on).cloned() {
            items.push(whole(w, &[], move |_, _, _| {
                ui::trouble("store-refused", refused.clone()).into_any_element()
            }));
        }
        group(crate::tr("What u0 keeps"), items).description(crate::tr_with(
            "In %{home}. Uncommitted worktrees are kept; undo covers this run only.",
            &[("home", &Desk::shown(self.home_on(self.pages.on)))],
        ))
    }

    fn archived_projects(&self, w: &WeakEntity<Desk>) -> Option<Group> {
        let items: Vec<Item> = (self.edited().prefs.iter())
            .filter(|(_, p)| p.archived)
            .enumerate()
            .map(|(n, (folder, _))| {
                let f = crate::desk::Place::new(self.pages.on, folder.clone());
                item(
                    w,
                    self.project_name(&f),
                    Desk::shown(folder),
                    move |_, _, cx| {
                        let f = f.clone();
                        super::srow::button(
                            SharedString::from(format!("restore-p-{n}")),
                            crate::tr("Restore"),
                            Weight::Secondary,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.restore_project(&f, cx)))
                        .into_any_element()
                    },
                )
            })
            .collect();
        (!items.is_empty()).then(|| group(crate::tr("Archived projects"), items))
    }

    fn sessions_tab(&self, w: &WeakEntity<Desk>) -> Vec<Group> {
        let mut list: Vec<Item> = (self.sessions.all.iter())
            .filter(|s| s.meta.flags.archived && !self.deleting(s.key))
            .map(|s| {
                let key = s.key;
                whole(w, &[], move |d, faces, cx| {
                    d.archived_row(faces, key, cx).into_any_element()
                })
                .keywords([s.meta.title.clone()])
            })
            .collect();
        if list.is_empty() {
            list.push(item(
                w,
                crate::tr("Nothing archived"),
                crate::tr("Threads you archive from their menu show here, read only."),
                |_, _, _| div().into_any_element(),
            ));
        }
        let mut groups = vec![group(crate::tr("Archived threads"), list)];
        groups.extend(self.archived_projects(w));
        groups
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
    use super::{Folder, Tab};

    #[test]
    fn the_agents_folder_opens_as_the_agents_page_shows_and_as_a_search_finds() {
        let mut folder = Folder::default();
        assert!(!folder.shows(false), "it starts closed");
        folder.shown(Tab::General);
        assert!(!folder.shows(false), "another page leaves it closed");
        assert!(folder.shows(true), "a search shows the agents it finds");
        folder.shown(Tab::Agents);
        assert!(folder.shows(false), "the Agents page opens it");
        folder.toggle();
        assert!(!folder.shows(false), "its chevron closes it");
        folder.shown(Tab::Devices);
        assert!(!folder.shows(false), "and it stays closed on another page");
        folder.shown(Tab::Agents);
        assert!(folder.shows(false), "until the Agents page shows again");
    }

    /// Under GPUI Fast a bare `overflow_y_scroll` column in the dialog's row
    /// is laid out as tall as what it holds, so it never scrolls: the dialog
    /// clipped the page list below Source control, and Devices, where a
    /// device is paired, could not be opened. gpui-kit's scroll area
    /// (`overflow_y_scrollbar`) is held to the dialog.
    #[test]
    fn the_settings_page_list_and_pages_scroll_in_gpui_kits_scroll_area() {
        for (file, source) in [
            ("settings.rs", include_str!("settings.rs")),
            ("srow.rs", include_str!("srow.rs")),
        ] {
            let code = source.split("#[cfg(test)]").next().unwrap_or(source);
            assert!(
                !code.contains(".overflow_y_scroll()"),
                "{file} scrolls a settings column outside gpui-kit's scroll area"
            );
        }
    }
}
