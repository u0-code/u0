//! Context menus for sidebar rows (sessions, multi-selected sessions,
//! projects, paired servers, and snooze presets) plus the shared thread
//! context menu used by both the sidebar and the top bar.

use std::time::SystemTime;

use gpui::component::{
    ActiveTheme as _, Icon, Sizable as _, Size,
    menu::{PopupMenu, PopupMenuItem},
};
use gpui::{App, Context, Entity, SharedString, Window, div, prelude::*, px};
use u0ui::{
    icons::{CarbonIcon, Icon as CarbonGlyph},
    tokens::ColorRole,
};

use super::list::Row;
use crate::{
    desk::{Desk, Place, Renaming, lists},
    hub::Host,
    session::{Session, State},
    store, theme, ui,
};

enum Plan {
    Session(Facts),
    Chosen(Vec<u64>),
    Project(Place, bool),
    Server(Host),
}

#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about the thread, not a state among several"
)]
struct Facts {
    key: u64,
    pinned: bool,
    settled: bool,
    snoozed: bool,
    busy: bool,
    fork: bool,
    is_beside: bool,
    repo: bool,
    id: Option<String>,
    link: Option<String>,
}

impl Desk {
    pub(crate) fn side_menu(
        desk: &Entity<Self>,
        id: &str,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let plan = {
            let d = desk.read(cx);
            match Row::of(id) {
                Some(Row::Session(key)) if d.chosen.len() > 1 && d.chosen.contains(&key) => {
                    Plan::Chosen(d.chosen.iter().copied().collect())
                }
                Some(Row::Session(key)) => match d.sessions.at(key) {
                    Some(s) => Plan::Session(d.facts(s)),
                    None => return menu,
                },
                Some(Row::Project(folder)) => {
                    let pinned = d.prefs(&folder).pinned;
                    Plan::Project(folder, pinned)
                }
                Some(Row::Server(host)) => Plan::Server(host),
                _ => return menu,
            }
        };
        match plan {
            Plan::Session(f) => thread_menu(menu, &f, false, desk, cx),
            Plan::Chosen(keys) => chosen_menu(menu, &keys, desk, window, cx),
            Plan::Project(folder, pinned) => project_menu(menu, &folder, pinned, desk),
            Plan::Server(host) => server_menu(menu, host, desk),
        }
    }

    /// Unified thread context menu (`Dialogs.dc.html:275-280`), shared by both
    /// the top bar's thread header and the sidebar's right-click menu.
    pub(crate) fn thread_menu(
        &self,
        key: u64,
        here: bool,
        menu: PopupMenu,
        desk: &Entity<Self>,
        cx: &App,
    ) -> PopupMenu {
        let Some(s) = self.sessions.at(key) else {
            return menu;
        };
        let facts = self.facts(s);
        thread_menu(menu, &facts, here, desk, cx)
    }

    fn facts(&self, s: &Session) -> Facts {
        let now = store::secs(SystemTime::now());
        let busy = matches!(s.state, State::Working | State::Opening);
        Facts {
            key: s.key,
            pinned: s.meta.flags.pinned.is_some(),
            settled: s.meta.flags.settled.is_some(),
            snoozed: s.meta.flags.snoozed.is_some_and(|t| t > now),
            busy,
            fork: self.can_fork(s),
            is_beside: s.beside.is_some(),
            repo: s.repo,
            id: s.meta.id.as_ref().map(|id| id.0.to_string()),
            link: (s.meta.id.as_ref())
                .map(|id| crate::desk::links::Link::to_session(&s.meta.agent, &id.0)),
        }
    }
}

fn carbon_menu_icon(glyph: CarbonIcon) -> Icon {
    Icon::empty()
        .path(CarbonGlyph::carbon(glyph).asset_path())
        .with_size(Size::Medium)
}

fn item(
    label: impl Into<SharedString>,
    icon: &str,
    f: impl Fn(&mut Window, &mut App) + 'static,
) -> PopupMenuItem {
    PopupMenuItem::new(label)
        .icon(ui::menu_glyph(icon))
        .on_click(move |_, window, cx| f(window, cx))
}

fn shortcut_item(
    label: SharedString,
    glyph: CarbonIcon,
    shortcut: String,
    disabled: bool,
    f: impl Fn(&mut Window, &mut App) + 'static,
) -> PopupMenuItem {
    let fg = if disabled {
        theme::role(ColorRole::TextDisabled)
    } else {
        theme::role(ColorRole::TextPrimary)
    };
    let icon_color = if disabled {
        theme::role(ColorRole::IconDisabled)
    } else {
        theme::muted()
    };
    let a11y = label.clone();
    PopupMenuItem::element(move |_, cx| {
        let mono = cx.theme().mono_font_family.clone();
        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .gap(px(12.))
            .text_color(fg)
            .child(div().min_w(px(0.)).truncate().child(label.clone()))
            .when(!shortcut.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .font_family(mono)
                        .text_size(px(crate::style::CAPTION))
                        .text_color(if disabled {
                            theme::role(ColorRole::TextDisabled)
                        } else {
                            theme::role(ColorRole::TextSecondary)
                        })
                        .child(shortcut.clone()),
                )
            })
    })
    .icon(carbon_menu_icon(glyph).text_color(icon_color))
    .disabled(disabled)
    .accessibility_label(a11y)
    .on_click(move |_, window, cx| f(window, cx))
}

fn copy_item(label: &str, text: String) -> PopupMenuItem {
    item(crate::tr(label), "copy", move |_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
    })
}

fn thread_menu(menu: PopupMenu, f: &Facts, here: bool, desk: &Entity<Desk>, cx: &App) -> PopupMenu {
    let key = f.key;
    let on = |g: fn(&mut Desk, u64, &mut Window, &mut Context<Desk>)| {
        let desk = desk.clone();
        move |window: &mut Window, cx: &mut App| desk.update(cx, |d, cx| g(d, key, window, cx))
    };
    let link_desk = desk.clone();
    let link_url = link_str.clone();
    let id_desk = desk.clone();
    let id_val = id_str.clone();
    let rename_desk = desk.clone();
    let pin_keys = crate::keys::written(&crate::keys::keys_of(cx, "pin"));
    let settle_keys = crate::keys::written(&crate::keys::keys_of(cx, "settle"));
    let copy_id_keys = crate::keys::written(&crate::keys::keys_of(cx, "copy_id"));
    let link_str = f.link.clone();
    let id_str = f.id.clone();

    let mut menu = menu
        .min_w(px(272.))
        .item(shortcut_item(
            crate::tr("Rename"),
            CarbonIcon::Edit,
            "F2".into(),
            false,
            move |window, cx| {
                rename_desk.update(cx, |d, cx| {
                    d.begin_rename(Renaming::Session { key, here }, window, cx);
                });
            },
        ))
        .item(shortcut_item(
            crate::tr(if f.pinned { "Unpin" } else { "Pin" }),
            CarbonIcon::Pin,
            pin_keys,
            false,
            on(|d, key, _, cx| d.toggle_pin(key, cx)),
        ))
        .item(shortcut_item(
            crate::tr(if f.settled { "Un-settle" } else { "Settle" }),
            CarbonIcon::CheckmarkFilled,
            settle_keys,
            false,
            on(|d, key, _, cx| d.toggle_settled(key, cx)),
        ));
    menu = if f.snoozed {
        menu.item(shortcut_item(
            crate::tr("Wake"),
            CarbonIcon::Time,
            String::new(),
            false,
            on(|d, key, _, cx| d.wake(key, cx)),
        ))
    } else {
        menu.item(shortcut_item(
            crate::tr("Snooze…"),
            CarbonIcon::Time,
            String::new(),
            false,
            on(|d, key, window, cx| d.open_snooze_dialog(vec![key], window, cx)),
        ))
    };
    menu.separator()
        .item(shortcut_item(
            crate::tr("Open beside"),
            CarbonIcon::RightPanelOpen,
            String::new(),
            false,
            on(Desk::open_beside),
        ))
        .item(shortcut_item(
            crate::tr("Branch a new thread from here"),
            CarbonIcon::Fork,
            String::new(),
            !f.fork,
            on(|d, key, _, cx| d.fork(key, cx)),
        ))
        .item(shortcut_item(
            crate::tr("New side chat"),
            CarbonIcon::Chat,
            String::new(),
            !f.fork || f.is_beside,
            on(|d, key, _, cx| d.ask_beside(key, cx)),
        ))
        .separator()
        .item(shortcut_item(
            crate::tr("Copy thread link"),
            CarbonIcon::Link,
            String::new(),
            link_str.is_none(),
            move |_, cx| {
                if let Some(url) = &link_url {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(url.clone()));
                    link_desk.update(cx, |d, cx| {
                        d.done(crate::tr("Copied"), None);
                        cx.notify();
                    });
                }
            },
        ))
        .item(shortcut_item(
            crate::tr("Copy the thread's id"),
            CarbonIcon::Copy,
            copy_id_keys,
            id_str.is_none(),
            move |_, cx| {
                if let Some(id) = &id_val {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.clone()));
                    id_desk.update(cx, |d, cx| {
                        d.done(crate::tr("Copied"), None);
                        cx.notify();
                    });
                }
            },
        ))
        .item(shortcut_item(
            crate::tr("Share read only with a device…"),
            CarbonIcon::Share,
            String::new(),
            false,
            on(|d, _, window, cx| {
                d.pages.grant.scope = crate::access::Scope::Read;
                d.share(crate::share::Share::Serve(true));
                d.new_link();
                d.open_tab(crate::pages::Tab::Devices, window, cx);
            }),
        ))
        .item(shortcut_item(
            crate::tr("Link a pull request…"),
            CarbonIcon::Merge,
            String::new(),
            !f.repo,
            on(Desk::open_link_pr_dialog),
        ))
        .item(shortcut_item(
            crate::tr("Tags…"),
            CarbonIcon::Tag,
            String::new(),
            false,
            on(|d, _, window, cx| d.open_tag_page(window, cx)),
        ))
        .separator()
        .item(shortcut_item(
            crate::tr("Archive"),
            CarbonIcon::Archive,
            "⌃⌘A".into(),
            f.busy,
            on(|d, key, _, cx| d.archive(key, cx)),
        ))
        .item({
            let del = on(|d, key, window, cx| d.ask_delete(vec![key], window, cx));
            ui::danger_item(crate::tr("Delete…"), "trash")
                .disabled(f.busy)
                .on_click(move |_, window, cx| del(window, cx))
        })
}

fn chosen_menu(
    menu: PopupMenu,
    keys: &[u64],
    desk: &Entity<Desk>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let n = keys.len();
    let each = |label: &str, icon: &str, f: fn(&mut Desk, Vec<u64>, &mut Context<Desk>)| {
        let (desk, keys) = (desk.clone(), keys.to_vec());
        item(crate::tr_with(label, &[("n", &n)]), icon, move |_, cx| {
            desk.update(cx, |d, cx| f(d, keys.clone(), cx));
        })
    };
    let (snooze, gone, keys) = (desk.clone(), desk.clone(), keys.to_vec());
    menu.item(each("Unpin (%{n})", "pin", Desk::unpin))
        .item(each("Settle (%{n})", "check", |d, keys, cx| {
            d.undoable(lists::Undone::Settle, &keys, cx);
        }))
        .item(each("Mark unread (%{n})", "bell", |d, keys, cx| {
            for key in keys {
                d.mark_unread(key, cx);
            }
            d.chosen.clear();
        }))
        .submenu_with_icon(
            Some(ui::menu_glyph("clock")),
            crate::tr_with("Snooze (%{n})", &[("n", &n)]),
            window,
            cx,
            move |menu, _, cx| snooze_items(menu, &snooze, &keys, cx),
        )
        .separator()
        .item(item(
            crate::tr_with("Delete (%{n})", &[("n", &n)]),
            "trash",
            move |window, cx| {
                gone.update(cx, |d, cx| {
                    let keys = std::mem::take(&mut d.chosen).into_iter().collect();
                    d.ask_delete(keys, window, cx);
                });
            },
        ))
}

fn project_menu(menu: PopupMenu, folder: &Place, pinned: bool, desk: &Entity<Desk>) -> PopupMenu {
    let on = |f: fn(&mut Desk, &Place, &mut Window, &mut Context<Desk>)| {
        let (desk, folder) = (desk.clone(), folder.clone());
        move |window: &mut Window, cx: &mut App| desk.update(cx, |d, cx| f(d, &folder, window, cx))
    };
    menu.item(item(
        crate::tr("New thread"),
        "square-pen",
        on(|d, f, window, cx| d.new_in(f.clone(), window, cx)),
    ))
    .item(copy_item("Copy path", folder.folder.display().to_string()))
    .item(item(
        crate::tr(if pinned {
            "Unpin project"
        } else {
            "Pin project"
        }),
        "pin",
        on(|d, f, _, cx| d.toggle_project_pin(f, cx)),
    ))
    .item(item(
        crate::tr("Project settings"),
        "settings",
        on(Desk::project_settings),
    ))
}

fn server_menu(menu: PopupMenu, host: Host, desk: &Entity<Desk>) -> PopupMenu {
    let (again, settings) = (desk.clone(), desk.clone());
    menu.item(item(crate::tr("Reach it again"), "retry", move |_, cx| {
        again.update(cx, |d, cx| d.reach_again(host, cx));
    }))
    .item(item(
        crate::tr("Its settings"),
        "settings",
        move |window, cx| {
            settings.update(cx, |d, cx| d.settings_of(host, window, cx));
        },
    ))
}

pub(super) fn snooze_items(
    menu: PopupMenu,
    desk: &Entity<Desk>,
    keys: &[u64],
    cx: &App,
) -> PopupMenu {
    let presets = desk.read(cx).snoozes();
    let menu = presets.into_iter().fold(menu, |menu, (label, later)| {
        let (desk, keys) = (desk.clone(), keys.to_vec());
        menu.item(item(&label, "clock", move |_, cx| {
            desk.update(cx, |d, cx| d.snooze(&keys, later, cx));
        }))
    });
    let (desk, keys) = (desk.clone(), keys.to_vec());
    menu.separator()
        .item(item(crate::tr("Custom…"), "clock", move |window, cx| {
            desk.update(cx, |d, cx| d.snooze_page(keys.clone(), window, cx));
        }))
}
