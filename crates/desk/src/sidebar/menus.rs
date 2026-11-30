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
    components::{Badge, BadgeSize, BadgeVariant},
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
    Chosen {
        keys: Vec<u64>,
        writable_keys: Vec<u64>,
        all_pinned: bool,
        all_busy: bool,
    },
    /// A project: its display name, whether it is pinned, how many
    /// threads were found in it since, and server/policy lock flags.
    #[allow(
        clippy::struct_excessive_bools,
        reason = "independent pinned, read-only, prefs-locked, and remove-locked flags for the menu"
    )]
    Project {
        folder: Place,
        name: String,
        pinned: bool,
        new: usize,
        read_only: bool,
        prefs_locked: bool,
        remove_locked: bool,
    },
    Server(Host, bool),
}

#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about the thread, not a state among several"
)]
struct Facts {
    key: u64,
    local: bool,
    read_only: bool,
    standalone: bool,
    archived: bool,
    pinned: bool,
    settled: bool,
    snoozed: bool,
    busy: bool,
    fork: bool,
    is_beside: bool,
    has_other: bool,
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
                    let keys: Vec<u64> = d.chosen.iter().copied().collect();
                    let writable_keys: Vec<u64> = keys
                        .iter()
                        .copied()
                        .filter(|&k| d.sessions.at(k).is_some_and(|s| d.can_organize_session(s)))
                        .collect();
                    let all_pinned = !writable_keys.is_empty()
                        && writable_keys.iter().all(|&k| {
                            d.sessions
                                .at(k)
                                .is_some_and(|s| s.meta.flags.pinned.is_some())
                        });
                    let all_busy = writable_keys.is_empty()
                        || writable_keys.iter().all(|&k| {
                            d.sessions
                                .at(k)
                                .is_none_or(|s| matches!(s.state, State::Working | State::Opening))
                        });
                    Plan::Chosen {
                        keys,
                        writable_keys,
                        all_pinned,
                        all_busy,
                    }
                }
                Some(Row::Session(key)) => match d.sessions.at(key) {
                    Some(s) => Plan::Session(d.facts(s)),
                    None => return menu,
                },
                Some(Row::Project(folder)) => {
                    let name = d.project_name(&folder);
                    let pinned = d.prefs(&folder).pinned;
                    let new = d.found_in(&folder, store::Found::New).len();
                    let read_only = d.is_read_only_host(folder.host);
                    let prefs_locked = d.setting_locked_on(folder.host, &["prefs"]);
                    let remove_locked = d.setting_locked_on(folder.host, &["folders", "prefs"]);
                    Plan::Project {
                        folder,
                        name,
                        pinned,
                        new,
                        read_only,
                        prefs_locked,
                        remove_locked,
                    }
                }
                Some(Row::Server(host)) => Plan::Server(host, d.is_read_only_host(host)),
                _ => return menu,
            }
        };
        match plan {
            Plan::Session(f) => thread_menu(menu, &f, false, desk, cx),
            Plan::Chosen {
                keys,
                writable_keys,
                all_pinned,
                all_busy,
            } => chosen_menu(
                menu,
                keys.len(),
                &writable_keys,
                all_pinned,
                all_busy,
                desk,
                window,
                cx,
            ),
            Plan::Project {
                folder,
                name,
                pinned,
                new,
                read_only,
                prefs_locked,
                remove_locked,
            } => project_menu(
                menu,
                &folder,
                &name,
                pinned,
                new,
                read_only,
                prefs_locked,
                remove_locked,
                desk,
            ),
            Plan::Server(host, read_only) => server_menu(menu, host, read_only, desk),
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
            local: s.host == Host::HERE,
            read_only: self.is_read_only_host(s.host),
            standalone: self.can_organize_session(s),
            archived: s.meta.flags.archived,
            pinned: s.meta.flags.pinned.is_some(),
            settled: s.meta.flags.settled.is_some(),
            snoozed: s.meta.flags.snoozed.is_some_and(|t| t > now),
            busy,
            fork: self.can_fork(s),
            is_beside: s.beside.is_some(),
            has_other: self.ordered().into_iter().any(|k| k != s.key),
            repo: s.git_dir().is_some(),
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
    let link_url = f.link.clone();
    let id_desk = desk.clone();
    let id_val = f.id.clone();
    let rename_desk = desk.clone();
    let pin_keys = crate::keys::written(&crate::keys::keys_of(cx, "pin"));
    let settle_keys = crate::keys::written(&crate::keys::keys_of(cx, "settle"));
    let copy_id_keys = crate::keys::written(&crate::keys::keys_of(cx, "copy_id"));
    let archive_keys = crate::keys::written(&crate::keys::keys_of(cx, "archive"));

    let mut menu = menu
        .min_w(px(272.))
        .item(shortcut_item(
            crate::tr("Rename"),
            CarbonIcon::Edit,
            "F2".into(),
            !f.standalone,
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
            !f.standalone,
            on(|d, key, _, cx| d.toggle_pin(key, cx)),
        ))
        .item(shortcut_item(
            crate::tr(if f.settled { "Un-settle" } else { "Settle" }),
            CarbonIcon::CheckmarkFilled,
            settle_keys,
            !f.standalone,
            on(|d, key, _, cx| d.toggle_settled(key, cx)),
        ));
    menu = if f.snoozed {
        menu.item(shortcut_item(
            crate::tr("Wake"),
            CarbonIcon::Time,
            String::new(),
            !f.standalone,
            on(|d, key, _, cx| d.wake(key, cx)),
        ))
    } else {
        menu.item(shortcut_item(
            crate::tr("Snooze…"),
            CarbonIcon::Time,
            String::new(),
            !f.standalone,
            on(|d, key, window, cx| d.open_snooze_dialog(vec![key], window, cx)),
        ))
    };
    menu.separator()
        .item(shortcut_item(
            crate::tr("Open beside"),
            CarbonIcon::RightPanelOpen,
            String::new(),
            !f.has_other,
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
            link_url.is_none(),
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
            id_val.is_none(),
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
            f.read_only || !f.local || crate::policy::allows(crate::policy::Limit::Remote).is_err(),
            on(|d, _, window, cx| d.open_pairing_dialog(true, window, cx)),
        ))
        .item(shortcut_item(
            crate::tr("Link a pull request…"),
            CarbonIcon::Merge,
            String::new(),
            !f.standalone || !f.repo,
            on(Desk::open_link_pr_dialog),
        ))
        .item(shortcut_item(
            crate::tr("Tags…"),
            CarbonIcon::Tag,
            String::new(),
            !f.standalone,
            on(Desk::open_tag_page),
        ))
        .separator()
        .item(if f.archived {
            shortcut_item(
                crate::tr("Restore"),
                CarbonIcon::Undo,
                String::new(),
                !f.standalone,
                on(|d, key, _, cx| d.restore(key, cx)),
            )
        } else {
            shortcut_item(
                crate::tr("Archive"),
                CarbonIcon::Archive,
                archive_keys,
                !f.standalone || f.busy,
                on(|d, key, _, cx| d.archive(key, cx)),
            )
        })
        .item({
            let del = on(|d, key, window, cx| d.ask_delete(vec![key], window, cx));
            ui::danger_item(crate::tr("Delete…"), "trash", !f.standalone || f.busy)
                .on_click(move |_, window, cx| del(window, cx))
        })
}

fn chosen_menu(
    menu: PopupMenu,
    n: usize,
    writable_keys: &[u64],
    all_pinned: bool,
    all_busy: bool,
    desk: &Entity<Desk>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let no_write = writable_keys.is_empty();
    let each = |label: &str, glyph: CarbonIcon, f: fn(&mut Desk, Vec<u64>, &mut Context<Desk>)| {
        let (desk, keys) = (desk.clone(), writable_keys.to_vec());
        shortcut_item(
            crate::tr_with(label, &[("n", &n)]),
            glyph,
            String::new(),
            no_write,
            move |_, cx| {
                desk.update(cx, |d, cx| f(d, keys.clone(), cx));
            },
        )
    };
    let pin_item = if all_pinned {
        each("Unpin (%{n})", CarbonIcon::Pin, Desk::unpin)
    } else {
        each("Pin (%{n})", CarbonIcon::Pin, |d, keys, cx| {
            for key in keys {
                if d.sessions
                    .at(key)
                    .is_some_and(|s| s.meta.flags.pinned.is_none())
                {
                    d.toggle_pin(key, cx);
                }
            }
            d.chosen.clear();
        })
    };
    let (snooze, archive_desk, gone, keys) = (
        desk.clone(),
        desk.clone(),
        desk.clone(),
        writable_keys.to_vec(),
    );
    let archive_keys = keys.clone();
    let mut menu = menu
        .item(pin_item)
        .item(each(
            "Settle (%{n})",
            CarbonIcon::CheckmarkFilled,
            |d, keys, cx| {
                d.undoable(lists::Undone::Settle, &keys, cx);
            },
        ))
        .item(each(
            "Mark unread (%{n})",
            CarbonIcon::Notification,
            |d, keys, cx| {
                for key in keys {
                    d.mark_unread(key, cx);
                }
                d.chosen.clear();
            },
        ));
    menu = if no_write {
        menu.item(shortcut_item(
            crate::tr_with("Snooze (%{n})", &[("n", &n)]),
            CarbonIcon::Time,
            String::new(),
            true,
            |_, _| {},
        ))
    } else {
        menu.submenu_with_icon(
            Some(ui::menu_glyph("clock")),
            crate::tr_with("Snooze (%{n})", &[("n", &n)]),
            window,
            cx,
            move |menu, _, cx| snooze_items(menu, &snooze, &keys, cx),
        )
    };
    menu.separator()
        .item(shortcut_item(
            crate::tr_with("Archive (%{n})", &[("n", &n)]),
            CarbonIcon::Archive,
            String::new(),
            no_write || all_busy,
            move |_, cx| {
                archive_desk.update(cx, |d, cx| {
                    let idle: Vec<u64> = archive_keys
                        .iter()
                        .copied()
                        .filter(|&k| {
                            d.sessions.at(k).is_some_and(|s| {
                                !d.is_read_only_host(s.host)
                                    && !matches!(s.state, State::Working | State::Opening)
                            })
                        })
                        .collect();
                    if !idle.is_empty() {
                        d.archive_many(idle, cx);
                    }
                });
            },
        ))
        .item(
            ui::danger_item(
                crate::tr_with("Delete (%{n})", &[("n", &n)]),
                "trash",
                no_write || all_busy,
            )
            .on_click(move |_, window, cx| {
                gone.update(cx, |d, cx| {
                    let keys: Vec<u64> = std::mem::take(&mut d.chosen)
                        .into_iter()
                        .filter(|&k| {
                            d.sessions.at(k).is_some_and(|s| {
                                !d.is_read_only_host(s.host)
                                    && !matches!(s.state, State::Working | State::Opening)
                            })
                        })
                        .collect();
                    if !keys.is_empty() {
                        d.ask_delete(keys, window, cx);
                    }
                });
            }),
        )
}

#[allow(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    reason = "renders the project context menu from pre-collected read-only and policy lock flags"
)]
fn project_menu(
    menu: PopupMenu,
    folder: &Place,
    name: &str,
    pinned: bool,
    new: usize,
    read_only: bool,
    prefs_locked: bool,
    remove_locked: bool,
    desk: &Entity<Desk>,
) -> PopupMenu {
    let on = |f: fn(&mut Desk, &Place, &mut Window, &mut Context<Desk>)| {
        let (desk, folder) = (desk.clone(), folder.clone());
        move |window: &mut Window, cx: &mut App| desk.update(cx, |d, cx| f(d, &folder, window, cx))
    };
    let bring_label = crate::tr("Bring in threads…");
    let bring_a11y = bring_label.clone();
    let bring_badge = (!read_only && new > 0).then(|| crate::tr_with("%{n} new", &[("n", &new)]));
    let bring_click = on(Desk::bring_threads);
    let local = folder.host == Host::HERE;
    let reveal_path = folder.folder.clone();
    let remove_click = on(Desk::ask_remove_project);
    let bring_fg = if read_only {
        theme::role(ColorRole::TextDisabled)
    } else {
        theme::role(ColorRole::TextPrimary)
    };
    let bring_icon = if read_only {
        theme::role(ColorRole::IconDisabled)
    } else {
        theme::muted()
    };

    menu.min_w(px(272.))
        .item(shortcut_item(
            crate::tr_with("New thread in %{name}", &[("name", &name)]),
            CarbonIcon::Edit,
            String::new(),
            read_only,
            on(|d, f, window, cx| d.new_in(f.clone(), window, cx)),
        ))
        .item(
            PopupMenuItem::element(move |_, _| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .gap(px(12.))
                    .text_color(bring_fg)
                    .child(div().min_w(px(0.)).truncate().child(bring_label.clone()))
                    .when_some(bring_badge.clone(), |d, badge| {
                        d.child(
                            Badge::new(badge)
                                .variant(BadgeVariant::Blue)
                                .size(BadgeSize::Sm),
                        )
                    })
            })
            .icon(carbon_menu_icon(CarbonIcon::Download).text_color(bring_icon))
            .disabled(read_only)
            .accessibility_label(bring_a11y)
            .on_click(move |_, window, cx| bring_click(window, cx)),
        )
        .separator()
        .item(shortcut_item(
            crate::tr("Rename"),
            CarbonIcon::Edit,
            String::new(),
            read_only || prefs_locked,
            on(|d, f, window, cx| d.begin_rename(Renaming::Project(f.clone()), window, cx)),
        ))
        .item(shortcut_item(
            crate::tr(if pinned {
                "Unpin project"
            } else {
                "Pin project"
            }),
            CarbonIcon::Pin,
            String::new(),
            read_only || prefs_locked,
            on(|d, f, _, cx| d.toggle_project_pin(f, cx)),
        ))
        .item(shortcut_item(
            crate::tr("Show in Finder"),
            CarbonIcon::Folder,
            String::new(),
            !local,
            move |_, cx| {
                if local {
                    cx.reveal_path(&reveal_path);
                }
            },
        ))
        .item(copy_item("Copy path", folder.folder.display().to_string()))
        .item(shortcut_item(
            crate::tr("Project settings"),
            CarbonIcon::Settings,
            String::new(),
            read_only,
            on(Desk::project_settings),
        ))
        .separator()
        .item(shortcut_item(
            crate::tr("Archive project"),
            CarbonIcon::Archive,
            String::new(),
            read_only || prefs_locked,
            on(|d, f, _, cx| d.archive_project(f, cx)),
        ))
        .item(
            ui::danger_item(
                crate::tr("Remove from u0"),
                "trash",
                read_only || remove_locked,
            )
            .on_click(move |_, window, cx| remove_click(window, cx)),
        )
}

fn server_menu(menu: PopupMenu, host: Host, read_only: bool, desk: &Entity<Desk>) -> PopupMenu {
    let (again, settings) = (desk.clone(), desk.clone());
    let menu = menu.item(item(crate::tr("Reach it again"), "retry", move |_, cx| {
        again.update(cx, |d, cx| d.reach_again(host, cx));
    }));
    if read_only {
        menu
    } else {
        menu.item(item(
            crate::tr("Its settings"),
            "settings",
            move |window, cx| {
                settings.update(cx, |d, cx| d.settings_of(host, window, cx));
            },
        ))
    }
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
            desk.update(cx, |d, cx| d.open_snooze_dialog(keys.clone(), window, cx));
        }))
}
