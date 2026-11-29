//! The bar over the middle: the session's title and its menu, the terminal
//! and the right column.

use gpui::component::menu::ContextMenuExt as _;
use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, SharedString, Window, div, prelude::*, px,
};
use u0ui::{
    components::{
        button::{Button, ButtonSize, ButtonVariant},
        menu::MenuItem,
    },
    icons::{CarbonIcon, Icon},
    patterns::{ComboButton, ComboButtonSize},
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::fields,
};

use crate::{
    desk::{Desk, Page, Renaming},
    fonts::Faces,
    session::{Session, State},
    theme, ui,
};

/// The command box's widest (`flex: 0 1 400px`).
const COMMAND_BOX_MOST: f32 = 400.;
/// The command box's least: its magnifier alone.
pub(crate) const COMMAND_BOX_LEAST: f32 = 32.;
/// Below this visible bar width, secondary chips, Commit, Share and Scripts collapse.
const NARROW_BAR_WIDTH: f32 = 640.;

impl Desk {
    /// The bar over the middle (`TitleBar` + thread/page header).
    #[allow(
        clippy::too_many_arguments,
        reason = "each argument names one distinct layout dimension of the window's top bar"
    )]
    pub(crate) fn topbar(
        &self,
        faces: &Faces,
        lights: f32,
        left_shown: bool,
        left_over_w: f32,
        bar_width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let no_projects = self.projects().is_empty() && self.session().is_none();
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
        // Folded away, the sidebar leaves its toggle and New thread at the
        // bar's start, where its head stood.
        if !left_shown {
            left = left.child(Self::sidebar_folded(cx));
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
                    let aside_open = self.panes.right && self.session().is_some();
                    left = left.child(
                        div()
                            .flex()
                            .min_w(px(0.))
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
                            .child(div().min_w(px(0.)).truncate().child(left_label)),
                    );
                    right = right
                        .when(!narrow, |r| {
                            r.child(
                                ui::text(
                                    faces,
                                    crate::tr_with("u0 on %{name}", &[("name", &on_mac)]),
                                )
                                .text_size(px(12.))
                                .text_color(theme::role(ColorRole::TextHelper))
                                .whitespace_nowrap(),
                            )
                        })
                        .child(
                            Button::new(
                                "toggle-aside",
                                crate::keys::hint(
                                    cx,
                                    &crate::tr("Show or hide the right column"),
                                    "right_column",
                                ),
                            )
                            .variant(if aside_open {
                                ButtonVariant::Secondary
                            } else {
                                ButtonVariant::Ghost
                            })
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::RightPanelOpen)
                            .icon_only(true)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.toggle_aside(window, cx)),
                            ),
                        );
                    return self.around_box_inner(
                        bar.bg(theme::role(ColorRole::Layer01)),
                        left,
                        right,
                        narrow,
                        cx,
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
                        left = left.child(self.chat_header(s, narrow, window, cx));
                        let live_wt = !self.worktree_removed(s)
                            && !s.meta.flags.archived
                            && !self.is_read_only_host(s.host);
                        let can_commit = !self.session_shut(s);
                        if !narrow {
                            right = right
                                .when(live_wt, |r| r.children(self.script_split_button(s, cx)))
                                .when(can_commit, |r| r.children(Self::commit_button(s, cx)))
                                // A device paired to read reads every project of this
                                // Mac, so the button says so; a thread on another
                                // server is not this Mac's to share.
                                .when(
                                    s.host == crate::hub::Host::HERE
                                        && crate::policy::allows(crate::policy::Limit::Remote)
                                            .is_ok(),
                                    |r| {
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
                                    },
                                );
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
        let bar_width = f32::from(self.column.size.width);
        let narrow = bar_width > 0.
            && (bar_width < NARROW_BAR_WIDTH || (self.settings.scale >= 200 && bar_width < 740.));
        self.around_box_inner(bar, left, right, narrow, cx)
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
    fn chat_header(
        &self,
        s: &Session,
        narrow: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.chat_header_for("chat-head", s, narrow, true, window, cx)
    }

    /// Reusable `ChatHeader` row for the main top bar and each split pane bar.
    pub(crate) fn chat_header_for(
        &self,
        id_prefix: &str,
        s: &Session,
        narrow: bool,
        can_rename: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use u0ui::t3::review::{ChatHeader, HeaderEnvironment};
        use u0ui::t3::shell::{ConnectionStatus, MachineKind};
        let key = s.key;
        let here = Renaming::Session { key, here: true };
        if can_rename && self.renaming.as_ref() == Some(&here) {
            return div()
                .w(px(320.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(fields::line_input(
                    &self.rename,
                    false,
                    fields::field_fill(false),
                    Some(crate::tr("Name")),
                    window,
                    cx,
                ))
                .into_any_element();
        }
        let mut head = ChatHeader::new(
            SharedString::from(format!("{id_prefix}-{key}")),
            s.shown_title().to_owned(),
        )
        .inline(true)
        .layout(None)
        .rename_label(crate::tr("Rename thread"));
        if can_rename && self.can_organize_session(s) {
            let desk = cx.entity();
            head = head.on_rename(move |window, cx| {
                desk.update(cx, |this, cx| {
                    this.begin_rename(Renaming::Session { key, here: true }, window, cx);
                });
            });
        }
        let details_mode = self.settings.thread_details;
        let show_meta = details_mode != crate::settings::ThreadDetails::Hidden;
        if show_meta && let Some(b) = &s.branch {
            head = head.branch(middle_truncate_branch(b, 28));
        }
        if !narrow {
            if show_meta {
                head = head.project(self.project_name(&crate::desk::Place::project_of(s)));
                if let Some(m) = self.machine(s.host)
                    && self.settings.machine_id != crate::settings::MachineId::Off
                {
                    let status = match m.up {
                        crate::hub::Up::On
                            if self.settings.machine_id == crate::settings::MachineId::NameOnly =>
                        {
                            ConnectionStatus::Sleeping
                        }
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
        let hover_tip = (details_mode == crate::settings::ThreadDetails::OnHover).then(|| {
            let proj = self.project_name(&crate::desk::Place::project_of(s));
            let agent = self.name_of(&s.meta.agent);
            match &s.branch {
                Some(b) => SharedString::from(format!(
                    "{proj} · {b} · {agent} ({})",
                    Desk::shown(&s.meta.folder)
                )),
                None => SharedString::from(format!(
                    "{proj} · {agent} ({})",
                    Desk::shown(&s.meta.folder)
                )),
            }
        });
        let desk = cx.entity();
        div()
            .id(SharedString::from(format!("{id_prefix}-wrap-{key}")))
            .flex()
            .flex_grow(1.)
            .flex_shrink(1.)
            .min_w(px(0.))
            .items_center()
            // Not the bar's: a click here renames (or focuses a split pane),
            // it does not move the window.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(!can_rename, |d| {
                d.cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.focus_split_other(window, cx);
                    }))
            })
            .when_some(hover_tip, |d, tip| d.tooltip(ui::tip(tip)))
            .context_menu(move |menu, _, cx| desk.read(cx).thread_menu(key, true, menu, &desk, cx))
            .child(head)
            .into_any_element()
    }

    /// `.tb-run`: repository script / running dev server `ComboButton` on the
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
        let (running_id, running_name, running_script) = if let Some(d) = running_dev {
            (Some(d.id), Some(d.title.clone()), d.script.clone())
        } else if let Some(t) = running_term {
            (Some(t.id), t.script.clone(), t.script.clone())
        } else {
            (None, None, None)
        };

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

        let main_action_desk = desk.clone();
        let main_target_url = running_dev.map(|d| (d.host, d.url.clone()));
        let main_script_name = running_script
            .clone()
            .or_else(|| s.scripts.first().map(|x| x.name.clone()));

        let mut combo = ComboButton::new("tb-run", main_label)
            .size(ComboButtonSize::Sm)
            .menu_label(crate::tr("Scripts"))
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

        let mut has_items = false;
        if let Some(name) = &running_name {
            if let Some(sc_name) = running_script
                .as_ref()
                .filter(|sc| s.scripts.iter().any(|x| &x.name == *sc))
            {
                let d_restart = desk.clone();
                let restart_name = sc_name.clone();
                combo = combo.item(
                    MenuItem::item(crate::tr_with("Restart %{name}", &[("name", sc_name)]))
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
            }
            if let Some(stop_id) = running_id {
                let d_stop = desk.clone();
                combo = combo.item(
                    MenuItem::item(crate::tr_with("Stop %{name}", &[("name", name)]))
                        .icon(Icon::carbon(CarbonIcon::StopFilled))
                        .on_select(move |_, cx| {
                            d_stop.update(cx, |this, cx| {
                                this.drawer.closing = Some(stop_id);
                                this.close_terminal(stop_id, cx);
                            });
                        }),
                );
                has_items = true;
            }
        }
        let other_scripts: Vec<_> = s
            .scripts
            .iter()
            .filter(|x| running_script.as_deref() != Some(x.name.as_str()))
            .collect();
        if has_items && !other_scripts.is_empty() {
            combo = combo.item(MenuItem::divider());
        }
        for script in other_scripts {
            let d_run = desk.clone();
            let s_name = script.name.clone();
            combo = combo.item(
                MenuItem::item(crate::tr_with("Run %{name}", &[("name", &script.name)]))
                    .icon(Icon::carbon(CarbonIcon::Play))
                    .on_select(move |window, cx| {
                        d_run.update(cx, |this, cx| this.run_script(&s_name, window, cx));
                    }),
            );
            has_items = true;
        }
        if !s.meta.folder.as_os_str().is_empty()
            && !self.is_scratch(&crate::desk::Place::project_of(s))
        {
            if has_items {
                combo = combo.item(MenuItem::divider());
            }
            let d_add = desk;
            combo = combo.item(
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
                .flex_none()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(combo),
        )
    }

    /// Commit the files the thread's folder changed, as many as there are,
    /// in the right column's Diff tab; none while nothing changed.
    fn commit_button(s: &Session, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let n = s.repo_total().filter(|f| !f.is_empty())?.len();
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

    /// The terminal and the right column, each lit while it shows: the top
    /// bar's, and the side chat's Inspecting bar's.
    pub(crate) fn layout_controls(&self, cx: &mut Context<Self>) -> Div {
        let terminal_open =
            self.drawer.open && self.session().is_some() && self.guest_machine().is_none();
        let right_open = self.panes.right && self.session().is_some();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .child(
                Button::new(
                    "layout-terminal",
                    crate::keys::hint(cx, "Terminal", "drawer"),
                )
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon(CarbonIcon::Terminal)
                .icon_only(true)
                .selected(terminal_open)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_drawer(window, cx))),
            )
            .child(
                Button::new(
                    "layout-right",
                    crate::keys::hint(cx, "Show or hide the right column", "right_column"),
                )
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon(CarbonIcon::RightPanelOpen)
                .icon_only(true)
                .selected(right_open)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_aside(window, cx))),
            )
    }

    /// The command box: what the palette (⌘K) looks through, and its key;
    /// a press opens the palette (⌘K).
    pub(crate) fn command_box(&self, cx: &mut Context<Self>) -> gpui::Div {
        let desk = cx.entity();
        let center_cell = self.palette.box_center.clone();
        div()
            .relative()
            .flex()
            .w_full()
            // Not the bar's: a press here opens the palette, it does not
            // move the window.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                gpui::canvas(
                    move |bounds, _, _| {
                        center_cell.set(Some(f32::from(bounds.center().x)));
                    },
                    |_, (), _, _| (),
                )
                .absolute()
                .inset_0(),
            )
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

    /// Show the transcript as `view` says, and keep it so.
    pub fn set_view(&mut self, view: crate::settings::View, cx: &mut Context<Self>) {
        if self.setting_locked_on(crate::hub::Host::HERE, &["view"]) {
            return;
        }
        self.settings.view = view;
        self.save_settings();
        cx.notify();
    }
}

/// Middle-truncate long branch names (`feat/…/branch`) so both prefix and
/// leaf remain readable inside `ChatHeader`.
fn middle_truncate_branch(branch: &str, max_chars: usize) -> String {
    let chars: Vec<char> = branch.chars().collect();
    if chars.len() <= max_chars || max_chars < 5 {
        return branch.to_owned();
    }
    if let Some((first, rest)) = branch.split_once('/')
        && let Some((_, last)) = rest.rsplit_once('/')
    {
        let candidate = format!("{first}/…/{last}");
        if candidate.chars().count() <= max_chars {
            return candidate;
        }
        let budget = max_chars.saturating_sub(first.chars().count() + 3);
        if budget >= 4 {
            let tail: String = last
                .chars()
                .rev()
                .take(budget)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            return format!("{first}/…/{tail}");
        }
    }
    let head_len = (max_chars - 1) / 2;
    let tail_len = max_chars - 1 - head_len;
    let head: String = chars[..head_len].iter().collect();
    let tail: String = chars[chars.len() - tail_len..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::middle_truncate_branch;

    #[test]
    fn long_branch_names_middle_truncate_keeping_prefix_and_leaf() {
        assert_eq!(middle_truncate_branch("main", 28), "main");
        assert_eq!(
            middle_truncate_branch("feat/design-system/topbar-align", 28),
            "feat/…/topbar-align"
        );
        assert_eq!(
            middle_truncate_branch("very-long-single-segment-branch-name", 20),
            "very-long…ranch-name"
        );
    }
}
