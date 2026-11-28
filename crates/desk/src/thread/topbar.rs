//! The bar over the middle: the session's title and its menu, the terminal
//! and the right column.

use gpui::component::{
    Selectable as _, Sizable as _,
    input::Input,
    menu::{ContextMenuExt as _, PopupMenu},
};
use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, MouseButton, SharedString, div, prelude::*, px,
};
use u0ui::{
    components::{
        button::{Button, ButtonSize, ButtonVariant},
        menu::MenuItem,
    },
    icons::{CarbonIcon, Icon},
    t3::shell::IconMenu,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
};

use crate::{
    desk::{Desk, Page, Renaming},
    fonts::Faces,
    session::{Session, State},
    settings::View,
    theme, ui,
};

/// The command box's widest (`flex: 0 1 400px`).
const COMMAND_BOX_MOST: f32 = 400.;
/// The command box's least: its magnifier alone.
const COMMAND_BOX_LEAST: f32 = 32.;
/// Below this visible bar width, secondary chips, Commit, Share and Scripts collapse.
const NARROW_BAR_WIDTH: f32 = 640.;

impl Desk {
    /// The bar over the middle (`TitleBar` + thread/page header).
    pub(crate) fn topbar(
        &self,
        faces: &Faces,
        lights: f32,
        left_shown: bool,
        left_over_w: f32,
        bar_width: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let no_projects = self.settings.folders.is_empty() && self.session().is_none();
        let narrow =
            bar_width < NARROW_BAR_WIDTH || (self.settings.scale >= 200 && bar_width < 740.);
        let mut bar = ui::title_bar(!left_shown);
        if left_over_w > 0. {
            bar = bar.pl(px(left_over_w + 24.));
        } else if !left_shown {
            bar = bar.pl(px(lights));
        } else if no_projects {
            bar = bar.pl(px(40.));
        }
        let mut left = div();
        let mut right = div();
        // Folded away, the sidebar leaves New thread at the bar's start,
        // where its head stood, and its toggle where the bar has no layout
        // buttons to show it.
        if !left_shown {
            let laid_out =
                self.page == Page::Thread && self.guest_machine().is_none() && !no_projects;
            left = left.child(Self::sidebar_folded(!laid_out, cx));
        }
        match &self.page {
            Page::Thread => {
                if let Some(m) = self.guest_machine() {
                    let now = std::time::SystemTime::now();
                    let left_label = match m.guest_until {
                        Some(ts) => {
                            let w = crate::when::short_at(
                                crate::store::time(ts),
                                now,
                                self.settings.twelve,
                            );
                            crate::tr_with(
                                "u0 · %{host} · read only, until %{when}",
                                &[("host", &m.name), ("when", &w)],
                            )
                        }
                        None => crate::tr_with("u0 · %{host} · read only", &[("host", &m.name)]),
                    };
                    let on_mac = m
                        .guest_label
                        .clone()
                        .unwrap_or_else(|| crate::tr("This Mac").to_string());
                    return bar
                        .bg(theme::role(ColorRole::Layer01))
                        .child(
                            left.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .text_size(px(12.))
                                    .text_color(theme::role(ColorRole::TextSecondary))
                                    .child(
                                        Icon::named("dns")
                                            .size_length(px(16.))
                                            .color(theme::role(ColorRole::IconSecondary))
                                            .flex_none(),
                                    )
                                    .child(left_label),
                            ),
                        )
                        .child(
                            ui::text(faces, crate::tr_with("u0 on %{name}", &[("name", &on_mac)]))
                                .text_size(px(12.))
                                .text_color(theme::role(ColorRole::TextHelper)),
                        )
                        .child(
                            ui::icon_button(
                                "toggle-aside",
                                "panel-right",
                                crate::keys::hint(
                                    cx,
                                    &crate::tr("Show or hide the right column"),
                                    "right_column",
                                ),
                            )
                            .selected(self.panes.right && self.session().is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_aside(cx))),
                        );
                }
                if no_projects {
                    left = left.child(
                        div()
                            .type_style(TypeStyle::HeadingCompact01)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .whitespace_nowrap()
                            .child(crate::tr("Projects")),
                    );
                } else if let Some(s) = self.session() {
                    if s.items.is_empty() {
                        left = left.child(
                            div()
                                .type_style(TypeStyle::HeadingCompact01)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::role(ColorRole::TextPrimary))
                                .whitespace_nowrap()
                                .child(crate::tr("New thread")),
                        );
                    } else {
                        left = left.child(self.chat_header(s, narrow, cx));
                        if !narrow {
                            right = right
                                .children(self.script_split_button(s, cx))
                                .children(Self::commit_button(s, cx))
                                // A device paired to read reads every project of this
                                // Mac, so the button says so; a thread on another
                                // server is not this Mac's to share.
                                .when(s.host == crate::hub::Host::HERE, |r| {
                                    r.child(
                                        Button::new("share-mac", crate::tr("Share thread"))
                                            .variant(ButtonVariant::Ghost)
                                            .size(ButtonSize::Sm)
                                            .icon(CarbonIcon::Share)
                                            .icon_only(true)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.open_pairing_dialog(true, window, cx);
                                            })),
                                    )
                                });
                        }
                    }
                    right = right.child(self.layout_controls(cx));
                } else {
                    left = left.child(
                        div()
                            .type_style(TypeStyle::HeadingCompact01)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .whitespace_nowrap()
                            .child(crate::tr("New thread")),
                    );
                    right = right.child(self.layout_controls(cx));
                }
            }
            Page::Forge(_) => (left, right) = self.forge_topbar(left, right, cx),
            Page::Workflows => (left, right) = self.workflows_topbar(left, right, cx),
            Page::Usage => (left, right) = self.usage_topbar(left, right, cx),
        }
        self.around_box_inner(bar, left, right, narrow, cx)
    }

    /// `bar` with its title side and its buttons' side, the command box
    /// between them (`CommandBox`): centred while there is room, else
    /// narrowed first down to its magnifier before `left` gives way.
    pub(crate) fn around_box(
        &self,
        bar: Div,
        left: Div,
        right: Div,
        cx: &mut Context<Self>,
    ) -> Div {
        self.around_box_inner(bar, left, right, false, cx)
    }

    fn around_box_inner(
        &self,
        bar: Div,
        left: Div,
        right: Div,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let center = div().flex().items_center().map(|d| {
            if narrow {
                d.flex_none().w(px(COMMAND_BOX_LEAST))
            } else {
                d.flex_shrink(1000.)
                    .flex_basis(px(COMMAND_BOX_MOST))
                    .min_w(px(COMMAND_BOX_LEAST))
            }
        });
        bar.child(
            left.flex()
                .flex_grow(1.)
                .flex_shrink(1.)
                .min_w(px(0.))
                .overflow_hidden()
                .items_center()
                .gap(px(8.)),
        )
        .child(center.child(self.command_box(cx)))
        .child(
            right
                .flex()
                .flex_grow(1.)
                .flex_shrink_0()
                .justify_end()
                .items_center()
                .gap(px(8.)),
        )
    }

    /// The thread's title, where it is (its project, branch and server)
    /// and its status, as one row (`ChatHeader`, inline); a click on the
    /// title renames it there, and right-clicking opens its menu.
    fn chat_header(&self, s: &Session, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        use u0ui::t3::review::{ChatHeader, HeaderEnvironment};
        use u0ui::t3::shell::{ConnectionStatus, MachineKind};
        let key = s.key;
        let here = Renaming::Session { key, here: true };
        if self.renaming.as_ref() == Some(&here) {
            return div()
                .w(px(320.))
                .child(Input::new(&self.rename).small())
                .into_any_element();
        }
        let mut head = ChatHeader::new("chat-head", s.shown_title().to_owned())
            .inline(true)
            .layout(None)
            .rename_label(crate::tr("Rename thread"))
            .on_rename({
                let desk = cx.entity();
                move |window, cx| {
                    desk.update(cx, |this, cx| {
                        this.begin_rename(Renaming::Session { key, here: true }, window, cx);
                    });
                }
            });
        if let Some(b) = &s.branch {
            head = head.branch(b.clone());
        }
        if !narrow {
            head = head.project(self.project_name(&crate::desk::Place::project_of(s)));
            if let Some(m) = self.machine(s.host) {
                let status = match m.up {
                    crate::hub::Up::On => ConnectionStatus::Connected,
                    crate::hub::Up::Reaching => ConnectionStatus::Connecting,
                    crate::hub::Up::Lost(_) => ConnectionStatus::Offline,
                    crate::hub::Up::Refused(_) => ConnectionStatus::Error,
                };
                let kind = if s.host == crate::hub::Host::HERE {
                    MachineKind::Laptop
                } else {
                    MachineKind::Server
                };
                head = head.environment(HeaderEnvironment::new(m.name.clone(), kind, status));
            }
            if crate::desk::lists::needs_you_why(s).is_some() {
                head = head
                    .status(u0ui::t3::base::Status::NeedsYou)
                    .status_label(crate::tr("Needs you"));
            } else if matches!(s.state, State::Working | State::Opening) {
                head = head
                    .status(u0ui::t3::base::Status::Working)
                    .status_label(crate::tr("Working"));
            } else if matches!(s.state, State::Broken(_))
                || matches!(
                    crate::desk::lists::status(s),
                    Some(crate::desk::lists::Status::Failed | crate::desk::lists::Status::Limited)
                )
            {
                head = head
                    .status(u0ui::t3::base::Status::Failed)
                    .status_label(crate::tr("Failed"));
            } else if s.meta.flags.settled.is_some()
                || crate::desk::lists::status(s) == Some(crate::desk::lists::Status::Done)
            {
                head = head
                    .status(u0ui::t3::base::Status::Done)
                    .status_label(crate::tr("Done"));
            }
        }
        let desk = cx.entity();
        div()
            .id("chat-head-wrap")
            .flex()
            .flex_grow(1.)
            .flex_shrink(1.)
            .min_w(px(0.))
            .items_center()
            // Not the bar's: a click here renames, it does not move the
            // window.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .context_menu(move |menu, _, cx| desk.read(cx).title_menu(menu, &desk, cx))
            .child(head)
            .into_any_element()
    }

    /// `.tb-run`: repository script / running dev server `SplitButton` on the
    /// right side of the top bar (`TerminalBrowser.dc.html:30-37, 114, 186`).
    fn script_split_button(&self, s: &Session, cx: &mut Context<Self>) -> Option<Div> {
        let dev_servers = self.dev_servers();
        let running_terms: Vec<_> = self
            .session_terminals()
            .into_iter()
            .filter(|t| t.ended.is_none() && t.script.is_some())
            .collect();
        if s.scripts.is_empty() && dev_servers.is_empty() && running_terms.is_empty() {
            return None;
        }
        let desk = cx.entity();
        let running_dev = dev_servers.first();
        let running_term = running_terms.first().copied();
        let running_name = running_dev
            .map(|d| d.title.clone())
            .or_else(|| running_term.and_then(|t| t.script.clone()));
        let running_id = running_term.map(|t| t.id);

        let main_label: SharedString = if let Some(srv) = running_dev {
            match srv.port() {
                Some(port) => format!("{} :{port}", srv.title).into(),
                None => srv.title.clone().into(),
            }
        } else if let Some(name) = &running_name {
            name.clone().into()
        } else {
            s.scripts
                .first()
                .map(|x| x.name.clone().into())
                .unwrap_or_default()
        };

        let is_running = running_name.is_some();
        let main_action_desk = desk.clone();
        let main_target_url = running_dev.map(|d| (d.host, d.url.clone()));
        let main_script_name = running_name
            .clone()
            .or_else(|| s.scripts.first().map(|x| x.name.clone()));

        let main_btn = div()
            .id("tb-run-main")
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(32.))
            .px(px(12.))
            .font_family(faces_mono(cx))
            .text_size(px(12.))
            .text_color(theme::role(ColorRole::TextPrimary))
            .cursor_pointer()
            .hover(|st| st.bg(theme::role(ColorRole::LayerHover01)))
            .when(is_running, |d| {
                d.child(
                    div()
                        .size(px(8.))
                        .rounded_full()
                        .flex_none()
                        .bg(theme::role(ColorRole::SupportSuccess)),
                )
            })
            .when(!is_running, |d| {
                d.child(
                    Icon::carbon(CarbonIcon::Play)
                        .size_length(px(14.))
                        .color(theme::role(ColorRole::IconSecondary))
                        .flex_none(),
                )
            })
            .child(main_label)
            .on_click(move |_, window, cx| {
                main_action_desk.update(cx, |this, cx| {
                    if let Some((host, url)) = &main_target_url {
                        #[cfg(target_os = "macos")]
                        {
                            let to = this.pages_to();
                            this.open_address(*host, url.clone(), to, cx);
                        }
                        #[cfg(not(target_os = "macos"))]
                        {
                            let _ = (host, url);
                            if let Some(id) = running_id {
                                this.drawer.on = Some(id);
                                this.drawer.open = true;
                                cx.notify();
                            }
                        }
                    } else if let Some(id) = running_id {
                        this.drawer.on = Some(id);
                        this.drawer.open = true;
                        window.focus(&this.drawer.focus, cx);
                        cx.notify();
                    } else if let Some(name) = &main_script_name {
                        this.run_script(name, window, cx);
                    }
                });
            });

        let mut items: Vec<MenuItem> = Vec::new();
        if let Some(name) = &running_name {
            let d_restart = desk.clone();
            let restart_name = name.clone();
            items.push(
                MenuItem::item(crate::tr_with("Restart %{name}", &[("name", name)]))
                    .icon(Icon::carbon(CarbonIcon::Restart))
                    .on_select(move |window, cx| {
                        let name = restart_name.clone();
                        d_restart.update(cx, |this, cx| {
                            if let Some(id) = running_id {
                                this.drawer.closing = Some(id);
                                this.close_terminal(id, cx);
                            }
                            this.run_script(&name, window, cx);
                        });
                    }),
            );
            let d_stop = desk.clone();
            items.push(
                MenuItem::item(crate::tr_with("Stop %{name}", &[("name", name)]))
                    .icon(Icon::carbon(CarbonIcon::StopFilled))
                    .on_select(move |_, cx| {
                        d_stop.update(cx, |this, cx| {
                            if let Some(id) = running_id {
                                this.drawer.closing = Some(id);
                                this.close_terminal(id, cx);
                            }
                        });
                    }),
            );
        }
        let other_scripts: Vec<_> = s
            .scripts
            .iter()
            .filter(|x| running_name.as_deref() != Some(x.name.as_str()))
            .collect();
        if !items.is_empty() && !other_scripts.is_empty() {
            items.push(MenuItem::divider());
        }
        for script in other_scripts {
            let d_run = desk.clone();
            let s_name = script.name.clone();
            items.push(
                MenuItem::item(crate::tr_with("Run %{name}", &[("name", &script.name)]))
                    .icon(Icon::carbon(CarbonIcon::Play))
                    .on_select(move |window, cx| {
                        d_run.update(cx, |this, cx| this.run_script(&s_name, window, cx));
                    }),
            );
        }
        if s.repo {
            if !items.is_empty() {
                items.push(MenuItem::divider());
            }
            let d_add = desk;
            items.push(
                MenuItem::item(crate::tr("Add a script to u0.json…"))
                    .icon(Icon::carbon(CarbonIcon::DocumentAdd))
                    .on_select(move |window, cx| {
                        d_add.update(cx, |this, cx| {
                            this.drawer.open = true;
                            this.write_script(None, window, cx);
                        });
                    }),
            );
        }

        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(1.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(main_btn)
                .child(
                    IconMenu::new("tb-run-menu", crate::tr("Scripts"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .items(items),
                ),
        )
    }

    /// Commit the files the thread's folder changed, as many as there are,
    /// in the right column's Diff tab; none while nothing changed.
    fn commit_button(s: &Session, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let n = s.total().filter(|f| !f.is_empty())?.len();
        let label = if n == 1 {
            crate::tr("Commit 1 file")
        } else {
            crate::tr_with("Commit %{n} files", &[("n", &n)])
        };
        let desk = cx.entity();
        Some(
            Button::new("commit-files", label)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon(Icon::carbon(CarbonIcon::Commit))
                .on_click(move |_, window, cx| {
                    desk.update(cx, |this, cx| this.commit_all(window, cx));
                }),
        )
    }

    /// The sidebar, the terminal and the right column, each lit while it
    /// shows (`PanelLayoutControls`): the top bar's, and the side chat's
    /// Inspecting bar's.
    pub(crate) fn layout_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use u0ui::t3::shell::{LayoutPanel, PanelLayoutControls};
        let desk = cx.entity();
        PanelLayoutControls::new("layout")
            .sidebar(self.left_shown)
            .terminal(self.drawer.open)
            .right_panel(self.panes.right && self.session().is_some())
            .on_toggle(move |panel, window, cx| {
                desk.update(cx, |this, cx| match panel {
                    LayoutPanel::Sidebar => this.toggle_sidebar(window, cx),
                    LayoutPanel::Terminal => this.toggle_drawer(window, cx),
                    LayoutPanel::Right => this.toggle_aside(cx),
                });
            })
    }

    /// The command box: what the palette (⌘K) looks through, and its key;
    /// a press opens the palette (⌘K).
    fn command_box(&self, cx: &mut Context<Self>) -> gpui::Div {
        let desk = cx.entity();
        div()
            .flex()
            .w_full()
            // Not the bar's: a press here opens the palette, it does not
            // move the window.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                u0ui::u0::shell::CommandBox::new(
                    "command-box",
                    crate::tr(crate::desk::palette::SEARCHES),
                )
                .shortcut(crate::keys::written(&crate::keys::keys_of(cx, "palette")))
                .open(self.palette.open)
                .on_click(move |window, cx| {
                    desk.update(cx, |d, cx| d.toggle_palette(window, cx));
                }),
            )
    }

    /// Thread menu under the title's context menu (`Dialogs` board): Rename, Pin,
    /// Settle, Snooze, Open beside, Branch, New side chat, Copy thread link,
    /// Share read only, Link PR, Tags, Transcript view, Switch/Continue agent,
    /// Archive and Delete.
    fn title_menu(&self, mut menu: PopupMenu, desk: &Entity<Self>, cx: &gpui::App) -> PopupMenu {
        let Some(s) = self.session() else {
            return menu;
        };
        let key = s.key;
        let pinned = s.meta.flags.pinned.is_some();
        let settled = s.meta.flags.settled.is_some();
        let can_fork = self.can_fork(s);
        let repo = s.repo;
        let pr = s.git.pr.is_some();
        let link_str = s
            .meta
            .id
            .as_ref()
            .map(|id| crate::desk::links::Link::to_session(&s.meta.agent, &id.0));
        let pin_keys = crate::keys::written(&crate::keys::keys_of(cx, "pin"));
        let settle_keys = crate::keys::written(&crate::keys::keys_of(cx, "settle"));
        let with_key = |label: SharedString, shortcut: &str| {
            if shortcut.is_empty() {
                label.to_string()
            } else {
                format!("{label}    {shortcut}")
            }
        };

        menu = menu
            .min_w(px(272.))
            .item(
                Self::menu_item(
                    desk,
                    with_key(crate::tr("Rename"), "F2"),
                    move |this, window, cx| {
                        this.begin_rename(Renaming::Session { key, here: true }, window, cx);
                    },
                )
                .icon(ui::menu_glyph("pencil")),
            )
            .item(
                Self::menu_item(
                    desk,
                    with_key(crate::tr(if pinned { "Unpin" } else { "Pin" }), &pin_keys),
                    move |this, _, cx| this.toggle_pin(key, cx),
                )
                .icon(ui::menu_glyph("pin")),
            )
            .item(
                Self::menu_item(
                    desk,
                    with_key(
                        crate::tr(if settled { "Un-settle" } else { "Settle" }),
                        &settle_keys,
                    ),
                    move |this, _, cx| this.toggle_settled(key, cx),
                )
                .icon(ui::menu_glyph("check")),
            )
            .item(
                Self::menu_item(desk, crate::tr("Snooze…"), move |this, window, cx| {
                    this.open_snooze_dialog(vec![key], window, cx);
                })
                .icon(ui::menu_glyph("clock")),
            )
            .separator()
            .item(
                Self::menu_item(desk, crate::tr("Open beside"), move |this, window, cx| {
                    this.open_beside(key, window, cx);
                })
                .icon(ui::menu_glyph("panel-right")),
            );
        if can_fork {
            menu = menu.item(
                Self::menu_item(
                    desk,
                    crate::tr("Branch a new thread from here"),
                    move |this, _, cx| this.fork(key, cx),
                )
                .icon(ui::menu_glyph("branch")),
            );
            if s.beside.is_none() {
                menu = menu.item(
                    Self::menu_item(desk, crate::tr("New side chat"), move |this, _, cx| {
                        this.ask_beside(key, cx);
                    })
                    .icon(ui::menu_glyph("bulb")),
                );
            }
        }
        menu = menu
            .separator()
            .item(
                Self::menu_item(desk, crate::tr("Copy thread link"), move |this, _, cx| {
                    if let Some(url) = &link_str {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(url.clone()));
                        this.done(crate::tr("Copied"), None);
                        cx.notify();
                    } else {
                        this.copy_of_session(|s| s.meta.id.as_ref().map(|i| i.0.to_string()), cx);
                    }
                })
                .icon(ui::menu_glyph("copy")),
            )
            .item(
                Self::menu_item(
                    desk,
                    crate::tr("Share read only with a device…"),
                    |this, window, cx| {
                        this.pages.grant.scope = crate::access::Scope::Read;
                        this.share(crate::share::Share::Serve(true));
                        this.new_link();
                        this.open_tab(crate::pages::Tab::Devices, window, cx);
                    },
                )
                .icon(ui::menu_glyph("laptop")),
            );
        if repo {
            menu = menu.item(
                Self::menu_item(
                    desk,
                    crate::tr("Link a pull request…"),
                    move |this, window, cx| {
                        this.open_link_pr_dialog(key, window, cx);
                    },
                )
                .icon(ui::menu_glyph("pull-request")),
            );
        }
        menu = menu.item(
            Self::menu_item(desk, crate::tr("Tags…"), |this, window, cx| {
                this.open_tag_page(window, cx);
            })
            .icon(ui::menu_glyph("list")),
        );

        let others = if s.meta.id.is_some() {
            self.others(s.host, &s.meta.agent)
        } else {
            Vec::new()
        };
        if !others.is_empty() {
            menu = menu.separator();
            for (id, name) in others {
                menu = menu.item(Self::menu_item(
                    desk,
                    crate::tr_with("Continue with %{name}", &[("name", &name)]),
                    move |this, window, cx| this.hand_off(key, &id, window, cx),
                ));
            }
        }

        menu = menu.separator().label(crate::tr("Transcript view"));
        for (says, view) in [
            ("Answers only", View::Zen),
            ("Calls that went wrong", View::Quiet),
            ("Normal", View::Normal),
            ("Thinking", View::Thinking),
            ("Verbose", View::Verbose),
        ] {
            let on = self.settings.view == view;
            menu = menu.item(
                Self::menu_item(desk, crate::tr(says), move |this, _, cx| {
                    this.set_view(view, cx);
                })
                .checked(on),
            );
        }
        menu = menu.separator().item(
            Self::menu_item(desk, crate::tr("Open in your editor"), |this, _, _| {
                if let Some(s) = this.session() {
                    this.edit(s.meta.folder.clone(), None);
                }
            })
            .icon(ui::menu_glyph("folder")),
        );
        if pr {
            menu = menu.item(
                Self::menu_item(
                    desk,
                    crate::tr("Copy the pull request's address"),
                    |this, _, cx| {
                        this.copy_of_session(|s| s.git.pr.as_ref().map(|p| p.url.clone()), cx);
                    },
                )
                .icon(ui::menu_glyph("copy")),
            );
        }
        menu.item(Self::menu_item(
            desk,
            crate::tr("Share read-only link…"),
            |this, window, cx| {
                this.open_pairing_dialog(true, window, cx);
            },
        ))
        .separator()
        .item(
            Self::menu_item(desk, crate::tr("Archive"), move |this, _, cx| {
                this.archive(key, cx);
            })
            .icon(ui::menu_glyph("archive")),
        )
        .item(
            ui::danger_item(crate::tr("Delete…"), "trash").on_click(Self::does(
                desk,
                move |this, window, cx| {
                    this.ask_delete(vec![key], window, cx);
                },
            )),
        )
    }

    /// Show the transcript as `view` says, and keep it so.
    pub fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.settings.view = view;
        self.save_settings();
        cx.notify();
    }
}

fn faces_mono(cx: &gpui::App) -> SharedString {
    crate::fonts::faces(cx).mono.clone()
}
