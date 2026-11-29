//! Carbon workspace sidebar (`AppSidebar` and `SidebarStates` boards): the
//! 38px unified brand/navigation header clearing the traffic lights,
//! the 5-section bar (`Threads`, `Pull requests`, `Issues`, `Workflows`,
//! `Usage`), searchable `Projects` and `Tags` filter menus (`u0ui`), the
//! thread and project list (`list`), multi-select toolbar, and the 40px
//! `Settings` / `Update` footer.

pub(crate) mod list;
mod menus;

pub(crate) use list::side_tree;

use std::rc::Rc;

use gpui::component::{
    InteractiveElementExt as _,
    resizable::{HandleEdge, resize_handle},
};
use gpui::{Context, Div, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        empty::{
            Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant,
            EmptyTitle,
        },
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::Spin,
    tokens::ColorRole,
    u0::shell::{FilterItem, FilterMenu, FilterMenuTexts},
};

use crate::{
    desk::{Desk, Page, Place, Popup, TOPBAR, draggable, lists, updates::Updating},
    fonts::{Faces, Weighted as _},
    hub::Host,
    pages::Tab,
    settings::{ProjectGrouping, Sort},
    theme, ui,
};

impl Desk {
    pub(crate) fn sidebar(
        &self,
        faces: &Faces,
        lights: f32,
        width: f32,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let projects = self.projects();
        let can_add_project = self.machines.iter().any(|m| {
            !self.is_read_only_host(m.host) && !self.setting_locked_on(m.host, &["folders"])
        });
        let head = self.sidebar_head(lights, cx);
        let nav = self.sidebar_nav(projects.is_empty(), window, cx);
        let filter_bar =
            (!projects.is_empty()).then(|| self.sidebar_filter_bar(&projects, can_add_project, cx));
        let tag_bar = (!self.tag_filter.is_empty()).then(|| self.sidebar_tag_bar(cx));
        let store_banner = self.sidebar_banner(faces);

        let body = if projects.is_empty() {
            let add_desk = cx.entity();
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .p(px(20.))
                .child(
                    Empty::new()
                        .child(
                            EmptyHeader::new()
                                .child(
                                    EmptyMedia::new().variant(EmptyMediaVariant::Default).child(
                                        CarbonGlyph::carbon(CarbonIcon::FolderAdd)
                                            .size_length(px(24.))
                                            .color(EmptyMediaVariant::Default.icon_color()),
                                    ),
                                )
                                .child(EmptyTitle::new(crate::tr("No projects yet")))
                                .child(EmptyDescription::new(crate::tr(
                                    "Projects you add show up here, with their threads.",
                                ))),
                        )
                        .child(
                            EmptyContent::new().child(
                                CarbonButton::new("sb-empty-add", crate::tr("Add project"))
                                    .variant(ButtonVariant::Secondary)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::FolderAdd)
                                    .disabled(!can_add_project)
                                    .on_click(move |_, window, cx| {
                                        add_desk.update(cx, |d, cx| d.add_project_page(window, cx));
                                    }),
                            ),
                        ),
                )
                .into_any_element()
        } else {
            self.side_list(faces, window, cx).into_any_element()
        };

        let sel_bar = (self.chosen.len() > 1).then(|| self.sidebar_selection_bar(faces, cx));
        let foot = self.sidebar_foot(faces, cx);

        div()
            .track_focus(&self.sidebar_nav)
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .h_full()
            .bg(theme::rail())
            .border_r_1()
            .border_color(theme::border())
            .overflow_hidden()
            // Folders dropped from Finder become projects on this Mac.
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                if this.setting_locked_on(Host::HERE, &["folders"]) {
                    return;
                }
                for dir in paths.paths().iter().filter(|p| p.is_dir()) {
                    this.adopt(&Place::new(Host::HERE, dir.clone()));
                }
                cx.notify();
            }))
            .child(head)
            .child(nav)
            .children(filter_bar)
            .children(tag_bar)
            .children(store_banner)
            .child(body)
            .children(sel_bar)
            .child(foot)
            .child(
                resize_handle::<LeftEdge, LeftEdge>("left-edge", gpui::Axis::Horizontal)
                    .inside(HandleEdge::Trailing)
                    .on_drag(LeftEdge, |edge, _, _, cx| cx.new(|_| edge.clone()))
                    .on_double_click(cx.listener(|this, _, _, cx| {
                        if this.setting_locked_on(Host::HERE, &["left"]) {
                            return;
                        }
                        this.settings.left = crate::settings::LEFT;
                        this.save_settings();
                        cx.notify();
                    })),
            )
    }

    /// Unified 38px sidebar header (`sb-top`): clears the macOS traffic
    /// lights, places the sidebar toggle on the left, and right-aligns
    /// `Back`, `Forward`, and `New thread`.
    fn sidebar_head(&self, lights: f32, cx: &mut Context<Self>) -> Div {
        let desk_back = cx.entity();
        let desk_fwd = cx.entity();
        draggable()
            .flex()
            .flex_none()
            .items_center()
            .h(px(TOPBAR))
            .pl(px(lights))
            .pr(px(4.))
            .child(Self::sidebar_toggle_button(true, cx))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(
                        CarbonButton::new("sb-back", crate::keys::hint(cx, "Back", "back"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::ArrowLeft)
                            .icon_only(true)
                            .disabled(!self.trail.can_back())
                            .on_click(move |_, window, cx| {
                                desk_back.update(cx, |d, cx| d.step_trail(false, window, cx));
                            }),
                    )
                    .child(
                        CarbonButton::new("sb-ahead", crate::keys::hint(cx, "Forward", "ahead"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::ArrowRight)
                            .icon_only(true)
                            .disabled(!self.trail.can_forward())
                            .on_click(move |_, window, cx| {
                                desk_fwd.update(cx, |d, cx| d.step_trail(true, window, cx));
                            }),
                    )
                    .child(Self::new_thread_button(cx)),
            )
    }

    /// Show or hide the sidebar (⌘B): at the start of the sidebar's head
    /// while open, and at the same spot on the top bar while hidden.
    fn sidebar_toggle_button(open: bool, cx: &mut Context<Self>) -> CarbonButton {
        let desk = cx.entity();
        CarbonButton::new(
            if open { "sb-hide" } else { "sb-show" },
            crate::keys::hint(cx, "Show or hide the sidebar", "toggle_sidebar"),
        )
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Sm)
        .icon(if open {
            CarbonIcon::SidePanelClose
        } else {
            CarbonIcon::SidePanelOpen
        })
        .icon_only(true)
        .on_click(move |_, window, cx| {
            desk.update(cx, |d, cx| d.toggle_sidebar(window, cx));
        })
    }

    /// What stands at the start of a bar while the sidebar is hidden:
    /// Show the sidebar and New thread.
    pub(crate) fn sidebar_folded(cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .child(Self::sidebar_toggle_button(false, cx))
            .child(Self::new_thread_button(cx))
    }

    /// New thread (⌘N; with ⇧, in the last project at once): in the
    /// sidebar's head, and at the start of the bar while it is hidden.
    pub(crate) fn new_thread_button(cx: &mut Context<Self>) -> CarbonButton {
        let desk = cx.entity();
        CarbonButton::new("sb-new", crate::keys::hint(cx, "New thread", "new_session"))
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .icon(CarbonIcon::Add)
            .icon_only(true)
            .on_click(move |e, window, cx| {
                desk.update(cx, |d, cx| {
                    if e.modifiers().shift {
                        d.new_default(window, cx);
                    } else {
                        d.new_anywhere(window, cx);
                    }
                });
            })
    }

    /// Five-item section navigation bar (`sb-nav`): `Threads`, `Pull requests`,
    /// `Issues`, `Workflows`, `Usage`.
    fn sidebar_nav(&self, empty: bool, window: &mut gpui::Window, cx: &mut Context<Self>) -> Div {
        type NavAction = fn(&mut Desk, &mut gpui::Window, &mut Context<Desk>);

        let usage = !self.pages.open && self.page == Page::Usage;
        let flows = !self.pages.open && self.page == Page::Workflows;
        let prs = !self.pages.open && self.page == Page::Forge(crate::github::Kind::Pr);
        let issues = !self.pages.open && self.page == Page::Forge(crate::github::Kind::Issue);
        let threads = !self.pages.open && self.page == Page::Thread;

        let mut row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .px(px(12.))
            .pt(px(0.))
            .pb(px(8.))
            .when(empty, |d| d.border_b_1().border_color(theme::border()));

        let tabs: [(&'static str, CarbonIcon, SharedString, bool, NavAction); 5] = [
            (
                "nav-threads",
                CarbonIcon::Chat,
                crate::tr("Threads"),
                threads,
                |this, window, cx| {
                    this.close_settings(window, cx);
                    this.page = Page::Thread;
                    cx.notify();
                },
            ),
            (
                "nav-prs",
                CarbonIcon::PullRequest,
                crate::keys::hint(cx, "Pull requests", "pull_requests").into(),
                prs,
                |this, window, cx| {
                    this.close_settings(window, cx);
                    this.open_forge(crate::github::Kind::Pr, window, cx);
                },
            ),
            (
                "nav-issues",
                CarbonIcon::RadioButtonChecked,
                crate::keys::hint(cx, "Issues", "issues").into(),
                issues,
                |this, window, cx| {
                    this.close_settings(window, cx);
                    this.open_forge(crate::github::Kind::Issue, window, cx);
                },
            ),
            (
                "nav-workflows",
                CarbonIcon::Flow,
                crate::tr("Workflows"),
                flows,
                |this, window, cx| {
                    this.open_page(Page::Workflows, window, cx);
                },
            ),
            (
                "nav-usage",
                CarbonIcon::ChartBar,
                crate::keys::hint(cx, "Usage", "usage").into(),
                usage,
                |this, window, cx| {
                    this.open_page(Page::Usage, window, cx);
                },
            ),
        ];

        for (id, icon, tip, current, on_click) in tabs {
            let fh = window
                .use_keyed_state((id, 0usize), cx, |_, cx| cx.focus_handle().tab_stop(true))
                .read(cx)
                .clone();
            let focused = fh.is_focused(window) && u0ui::focus::focus_visible_mode(window);
            row = row.child(
                div()
                    .id(id)
                    .track_focus(&fh)
                    .relative()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .h(px(32.))
                    .cursor_pointer()
                    .when(current, |d| d.bg(theme::role(ColorRole::LayerSelected01)))
                    .hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                    .when(current, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(px(2.))
                                .bg(theme::role(ColorRole::BorderInteractive)),
                        )
                    })
                    .when(focused, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .border_2()
                                .border_color(theme::role(ColorRole::Focus)),
                        )
                    })
                    .tooltip(ui::tip(tip))
                    .child(
                        CarbonGlyph::carbon(icon)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::IconPrimary)),
                    )
                    .on_key_down(
                        cx.listener(move |this, e: &gpui::KeyDownEvent, window, cx| {
                            if !e.keystroke.modifiers.modified()
                                && matches!(e.keystroke.key.as_str(), "enter" | "space")
                            {
                                on_click(this, window, cx);
                                cx.stop_propagation();
                            }
                        }),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx))),
            );
        }
        row
    }

    /// 36px `sb-filter` bar: `Projects` and `Tags` `FilterMenu`s (`u0ui`), plus
    /// `Sort and group` and `Add project`.
    fn sidebar_filter_bar(
        &self,
        projects: &[Place],
        can_add_project: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut folders: Vec<Place> = Vec::new();
        for p in projects {
            let p = self.listed_under(p);
            if !folders.contains(&p) {
                folders.push(p);
            }
        }
        let project_items: Vec<FilterItem> = folders
            .iter()
            .map(|p| {
                let key = place_key(p);
                let count = self
                    .sessions
                    .all
                    .iter()
                    .filter(|s| {
                        self.listed_under(&Place::project_of(s)) == *p
                            && self.listed_now(s)
                            && s.meta.flags.settled.is_none()
                    })
                    .count();
                FilterItem::new(key, self.project_name(p)).count(count)
            })
            .collect();
        let selected_projects: Vec<SharedString> =
            self.filter.iter().map(|p| place_key(p).into()).collect();
        let desk_proj = cx.entity();
        let folders_for_pick = folders;

        let tag_items: Vec<FilterItem> = self
            .all_tags()
            .into_iter()
            .map(|(tag, count)| FilterItem::new(tag.clone(), format!("#{tag}")).count(count))
            .collect();
        let selected_tags: Vec<SharedString> =
            self.tag_filter.iter().cloned().map(Into::into).collect();
        let desk_tags = cx.entity();
        let desk_add = cx.entity();

        let sort_trigger = CarbonButton::new("sb-sort", crate::tr("Sort and group"))
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .icon(CarbonIcon::Filter)
            .icon_only(true);

        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(36.))
            .pl(px(8.))
            .pr(px(4.))
            .border_t_1()
            .border_color(theme::border())
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w(px(0.))
                    .items_center()
                    .child(
                        FilterMenu::new("sb-filter-projects", crate::tr("Projects"), project_items)
                            .value(selected_projects)
                            .search_placeholder(crate::tr("Filter projects"))
                            .texts(FilterMenuTexts {
                                dialog: Rc::new(|_| crate::tr("Filter projects")),
                                empty: crate::tr("No matching projects"),
                                select_all: crate::tr("Select all"),
                                clear: crate::tr("Clear"),
                            })
                            .on_value_change(move |vals, _, cx| {
                                let chosen: Vec<Place> = folders_for_pick
                                    .iter()
                                    .filter(|p| {
                                        let k = place_key(p);
                                        vals.iter().any(|v| v.as_ref() == k)
                                    })
                                    .cloned()
                                    .collect();
                                desk_proj.update(cx, |d, cx| {
                                    d.filter = chosen;
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        FilterMenu::new("sb-filter-tags", crate::tr("Tags"), tag_items)
                            .value(selected_tags)
                            .search_placeholder(crate::tr("Filter tags"))
                            .texts(FilterMenuTexts {
                                dialog: Rc::new(|_| crate::tr("Filter tags")),
                                empty: crate::tr("No matching tags"),
                                select_all: crate::tr("Select all"),
                                clear: crate::tr("Clear"),
                            })
                            .on_value_change(move |vals, _, cx| {
                                let tags = vals.into_iter().map(|v| v.to_string()).collect();
                                desk_tags.update(cx, |d, cx| d.set_tag_filter(tags, cx));
                            }),
                    ),
            )
            .child(
                self.menu(
                    Popup::SidebarSort,
                    sort_trigger,
                    |d, mut menu, desk, _| {
                        menu = menu.check_side(gpui::component::Side::Right);
                        let sort_locked = d.setting_locked_on(Host::HERE, &["sort"]);
                        let group_locked = d.setting_locked_on(Host::HERE, &["project_grouping"]);
                        for (label, sort) in [
                            ("Your message", Sort::Used),
                            ("Activity", Sort::Updated),
                            ("Begun", Sort::Begun),
                            ("Name", Sort::Name),
                        ] {
                            let on = d.settings.sort == sort;
                            menu = menu.item(
                                Self::menu_item(desk, crate::tr(label), move |this, _, cx| {
                                    if this.setting_locked_on(Host::HERE, &["sort"]) {
                                        return;
                                    }
                                    this.settings.sort = sort;
                                    this.save_settings();
                                    cx.notify();
                                })
                                .disabled(sort_locked)
                                .checked(on),
                            );
                        }
                        menu = menu.separator().label(crate::tr("Group by"));
                        for (label, grouping) in [
                            ("By project", ProjectGrouping::ByProject),
                            ("By machine", ProjectGrouping::ByMachine),
                            ("Flat", ProjectGrouping::Flat),
                        ] {
                            let on = d.settings.project_grouping == grouping;
                            menu = menu.item(
                                Self::menu_item(desk, crate::tr(label), move |this, _, cx| {
                                    if this.setting_locked_on(Host::HERE, &["project_grouping"]) {
                                        return;
                                    }
                                    this.settings.project_grouping = grouping;
                                    this.save_settings();
                                    cx.notify();
                                })
                                .disabled(group_locked)
                                .checked(on),
                            );
                        }
                        menu
                    },
                    cx,
                )
                .anchor(gpui::Anchor::TopRight),
            )
            .child(
                CarbonButton::new("sb-add-project", crate::tr("Add project"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::FolderAdd)
                    .icon_only(true)
                    .disabled(!can_add_project)
                    .on_click(move |_, window, cx| {
                        desk_add.update(cx, |d, cx| d.add_project_page(window, cx));
                    }),
            )
    }

    /// Dismissible purple `#tag` badges (`ss-tagbar` in `SidebarStates`).
    fn sidebar_tag_bar(&self, cx: &mut Context<Self>) -> Div {
        let mut bar = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .gap(px(4.))
            .px(px(12.))
            .pt(px(4.))
            .pb(px(8.));
        for tag in &self.tag_filter {
            let desk = cx.entity();
            let t = tag.clone();
            bar = bar.child(
                Badge::new(format!("#{tag}"))
                    .id(SharedString::from(format!("sb-tag-{tag}")))
                    .variant(BadgeVariant::Purple)
                    .size(BadgeSize::Sm)
                    .dismiss_label(crate::tr("Remove tag filter"))
                    .on_dismiss(move |_, _, cx| {
                        desk.update(cx, |d, cx| d.toggle_tag_filter(&t, cx));
                    }),
            );
        }
        bar
    }

    /// 40px multi-select toolbar (`sb-selbar`): count, Settle, Archive, Clear.
    fn sidebar_selection_bar(&self, faces: &Faces, cx: &mut Context<Self>) -> Div {
        let settle_keys: Vec<u64> = self
            .chosen
            .iter()
            .copied()
            .filter(|&k| {
                self.sessions
                    .at(k)
                    .is_some_and(|s| self.can_organize_session(s))
            })
            .collect();
        let archive_keys: Vec<u64> = settle_keys
            .iter()
            .copied()
            .filter(|&k| {
                self.sessions.at(k).is_some_and(|s| {
                    !s.meta.flags.archived
                        && !matches!(
                            s.state,
                            crate::session::State::Working | crate::session::State::Opening
                        )
                })
            })
            .collect();
        let can_settle = !settle_keys.is_empty();
        let all_busy = archive_keys.is_empty();
        let (desk_settle, desk_archive, desk_clear) = (cx.entity(), cx.entity(), cx.entity());
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(px(40.))
            .pl(px(12.))
            .pr(px(8.))
            .border_t_1()
            .border_color(theme::border())
            .bg(theme::panel2())
            .child(
                ui::text(
                    faces,
                    crate::tr_with("%{n} selected", &[("n", &self.chosen.len())]),
                )
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(crate::style::BODY))
                .weight(gpui::FontWeight::SEMIBOLD),
            )
            .child(
                CarbonButton::new("sb-sel-settle", crate::tr("Settle selected"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Checkmark)
                    .icon_only(true)
                    .disabled(!can_settle)
                    .on_click(move |_, _, cx| {
                        desk_settle.update(cx, |d, cx| {
                            d.undoable(lists::Undone::Settle, &settle_keys, cx);
                        });
                    }),
            )
            .child(
                CarbonButton::new("sb-sel-archive", crate::tr("Archive selected"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Archive)
                    .icon_only(true)
                    .disabled(all_busy)
                    .on_click(move |_, _, cx| {
                        desk_archive.update(cx, |d, cx| {
                            let idle: Vec<u64> = archive_keys
                                .iter()
                                .copied()
                                .filter(|&k| {
                                    d.sessions.at(k).is_some_and(|s| {
                                        !matches!(
                                            s.state,
                                            crate::session::State::Working
                                                | crate::session::State::Opening
                                        )
                                    })
                                })
                                .collect();
                            if !idle.is_empty() {
                                d.archive_many(idle, cx);
                            }
                        });
                    }),
            )
            .child(
                CarbonButton::new("sb-sel-clear", crate::tr("Clear selection"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Close)
                    .icon_only(true)
                    .on_click(move |_, _, cx| {
                        desk_clear.update(cx, |d, cx| {
                            d.chosen.clear();
                            cx.notify();
                        });
                    }),
            )
    }

    /// 40px sidebar footer (`sb-foot`): `Settings` and compact inline update
    /// prompt (`Update to …`, spinner while downloading, `Restart to update`
    /// in `LinkPrimary` on transparent ground when ready).
    fn sidebar_foot(&self, faces: &Faces, cx: &mut Context<Self>) -> Div {
        let update_btn = match &self.updates.now {
            Updating::Found(found) => Some((
                CarbonGlyph::carbon(CarbonIcon::Upgrade)
                    .size_length(px(14.))
                    .color(theme::role(ColorRole::IconSecondary))
                    .into_any_element(),
                crate::tr_with("Update to %{version}", &[("version", &found.name)]),
                theme::text2(),
            )),
            Updating::Installing(what) => Some((
                Spin::new("sb-upd-spin").size(14.).into_any_element(),
                SharedString::from(what.clone()),
                theme::text2(),
            )),
            Updating::Ready => Some((
                CarbonGlyph::carbon(CarbonIcon::Restart)
                    .size_length(px(14.))
                    .color(theme::role(ColorRole::LinkPrimary))
                    .into_any_element(),
                crate::tr("Restart to update"),
                theme::role(ColorRole::LinkPrimary),
            )),
            Updating::Failed(_) => Some((
                CarbonGlyph::carbon(CarbonIcon::WarningFilled)
                    .size_length(px(14.))
                    .color(theme::role(ColorRole::SupportWarning))
                    .into_any_element(),
                crate::tr("Could not download update"),
                theme::text2(),
            )),
            Updating::Idle | Updating::Checking | Updating::Newest => None,
        }
        .map(|(lead, label, fg)| {
            let desk_upd = cx.entity();
            div()
                .id("sb-update")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(px(28.))
                .max_w(px(144.))
                .px(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                .child(lead)
                .child(
                    ui::text(faces, label)
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(crate::style::CAPTION))
                        .text_color(fg),
                )
                .on_click(move |_, window, cx| {
                    desk_upd.update(cx, |this, cx| match &this.updates.now {
                        Updating::Found(_) => this.install_update(cx),
                        Updating::Ready => this.reopen(window, cx),
                        _ => this.open_tab(Tab::About, window, cx),
                    });
                })
        });

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(40.))
            .pl(px(8.))
            .pr(px(12.))
            .border_t_1()
            .border_color(theme::border())
            .child(
                div()
                    .id("sb-settings-wrap")
                    .flex_1()
                    .min_w(px(0.))
                    .tooltip(ui::tip(crate::keys::hint(cx, "Settings", "settings")))
                    .child(
                        CarbonButton::new("sb-settings", crate::tr("Settings"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Settings)
                            .full_width(true)
                            .tooltip(false)
                            .on_click(|_, window, cx| {
                                if let Some(action) = crate::keys::action("settings") {
                                    window.dispatch_action(action, cx);
                                }
                            }),
                    ),
            )
            .children(update_btn)
    }
}

fn place_key(p: &Place) -> String {
    format!("{}:{}", p.host.0, p.folder.display())
}

/// The sidebar's edge, dragged.
#[derive(Clone)]
pub struct LeftEdge;

impl gpui::Render for LeftEdge {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// A session's row being dragged, as it shows under the pointer.
#[derive(Clone)]
pub(crate) struct Dragged {
    pub key: u64,
    title: SharedString,
}

impl gpui::Render for Dragged {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        dragged_label(self.title.clone())
    }
}

/// What follows the pointer while a row is dragged: its name.
pub(crate) fn dragged_label(name: SharedString) -> gpui::Div {
    div()
        .px(px(10.))
        .py(px(5.))
        .bg(theme::panel())
        .border_1()
        .border_color(theme::border2())
        .shadow_md()
        .text_size(px(crate::style::LABEL))
        .text_color(theme::text())
        .child(name)
}

/// What an agent said, as a line of plain words for a hover tooltip: prose
/// only (no code blocks, drawn trees or tables).
pub(crate) fn gist(said: &str) -> String {
    let mut words = String::new();
    let mut code = false;
    for line in said.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            code = !code;
            continue;
        }
        let drawn = line.contains(['│', '├', '└', '┌', '─']) || line.starts_with('|');
        if code || drawn || line.is_empty() {
            continue;
        }
        let line = line
            .trim_start_matches(['#', '>', '-', '*', ' '])
            .replace(['`', '*'], "");
        if !words.is_empty() {
            words.push(' ');
        }
        words.push_str(line.trim());
        if words.chars().count() > 120 {
            break;
        }
    }
    ui::fit(&words, 110)
}

#[cfg(test)]
mod tests {
    use super::gist;

    #[test]
    fn a_cards_words_are_the_prose_without_code_trees_or_marks() {
        let said = "这次调研生成的文件都在 `/Users/x/jepa` 下：\n```\n/Users/x/jepa/\n├── README.md\n└── reports/\n```\n## 结论\n- **核心思想**：JEPA 在表征空间里预测。";
        assert_eq!(
            gist(said),
            "这次调研生成的文件都在 /Users/x/jepa 下： 结论 核心思想：JEPA 在表征空间里预测。"
        );
    }
}
