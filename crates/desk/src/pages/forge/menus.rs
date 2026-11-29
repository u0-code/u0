//! What can be done with a pull request or an issue, under its "⋯" and on
//! its row.

use std::rc::Rc;

use gpui::component::menu::PopupMenu;
use gpui::{Context, Entity, SharedString, px};
use u0ui::{
    components::{DropdownMenu, DropdownMenuKind, DropdownMenuSize, MenuItem},
    icons::CarbonIcon,
};

use crate::{
    desk::{Desk, Place, Popup},
    github::{Act, Item, Kind},
};

/// What a line of a menu does.
type Act3 = Rc<dyn Fn(&mut Desk, &mut gpui::Window, &mut Context<Desk>)>;

impl Desk {
    /// Build the list of `(label, handler)` entries for `item` in `folder`.
    fn forge_action_entries(&self, item: &Item, folder: Place) -> Vec<(SharedString, Act3)> {
        let readonly = self.is_read_only_host(folder.host);
        let (open, pr) = (item.state == "open", self.forge.kind == Kind::Pr);
        let n = item.number;
        let item_key = item.key.clone().unwrap_or_else(|| format!("#{n}"));
        let item_title = item.title.clone();
        let mut entries: Vec<(SharedString, Act3)> = Vec::new();
        let mut entry = |label: &str, act: Act3| {
            entries.push((crate::tr(label), act));
        };
        if !readonly {
            let at = folder.clone();
            let act = |a: Act| -> Act3 {
                let at = at.clone();
                Rc::new(move |d, _, cx| {
                    d.forge.folder = Some(at.clone());
                    d.act_on(n, a.clone(), cx);
                })
            };
            let merge = |how: &'static str, auto: bool| -> Act3 {
                let at = at.clone();
                Rc::new(move |d, _, cx| {
                    d.forge.folder = Some(at.clone());
                    d.act_on(
                        n,
                        Act::Merge {
                            how: how.into(),
                            auto,
                            delete: true,
                            uncredit: d.settings_in(d.forge.folder.as_ref()).uncredit,
                        },
                        cx,
                    );
                })
            };
            if pr && open {
                entry("Squash and merge", merge("squash", false));
                entry("Merge", merge("merge", false));
                entry("Rebase and merge", merge("rebase", false));
                entry(
                    "Merge when its checks pass",
                    merge(
                        self.settings_in(self.forge.folder.as_ref()).merge.gh(),
                        true,
                    ),
                );
                entry(
                    if item.draft {
                        "Ready for review"
                    } else {
                        "Convert to draft"
                    },
                    act(if item.draft { Act::Ready } else { Act::Draft }),
                );
            }
            if open {
                if pr {
                    entry("Close", act(Act::Close));
                } else {
                    let (at_close, k_close, t_close) =
                        (folder.clone(), item_key.clone(), item_title.clone());
                    entry(
                        "Close",
                        Rc::new(move |d, _, cx| {
                            d.forge.confirm_close_issue =
                                Some((at_close.clone(), n, k_close.clone(), t_close.clone()));
                            cx.notify();
                        }),
                    );
                }
            } else if item.state == "closed" {
                entry("Reopen", act(Act::Reopen));
            }
            if self.forge.chosen == Some(n) && self.forge.folder.as_ref() == Some(&folder) {
                entry(
                    "Edit title and description",
                    Rc::new(|d, window, cx| d.edit_forge(false, window, cx)),
                );
            }
        }
        let url = item.url.clone();
        entry(
            "Open on its host",
            Rc::new({
                let url = url.clone();
                move |d, _, cx| d.browse(&url, cx)
            }),
        );
        entry(
            "Copy its link",
            Rc::new(move |_, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(url.clone()));
            }),
        );
        if pr {
            if !readonly {
                let (f2, t2) = (folder.clone(), item_title.clone());
                entry(
                    "A thread on it, in a worktree",
                    Rc::new(move |d, window, cx| {
                        d.start_from_pr(f2.clone(), n, t2.clone(), false, window, cx);
                    }),
                );
                let (f3, t3) = (folder.clone(), item_title);
                entry(
                    "A thread on it, checked out here",
                    Rc::new(move |d, window, cx| {
                        d.start_from_pr(f3.clone(), n, t3.clone(), true, window, cx);
                    }),
                );
            }
            entry(
                "Copy the checkout command",
                Rc::new(move |_, _, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(format!(
                        "gh pr checkout {n}"
                    )));
                }),
            );
            entry(
                "Load new commits",
                Rc::new({
                    let at = folder;
                    move |d, _, cx| {
                        d.forge.folder = Some(at.clone());
                        d.read_forge(n, cx);
                    }
                }),
            );
        } else if !readonly {
            let (f2, t2) = (folder.clone(), item_title.clone());
            entry(
                "A thread about it",
                Rc::new(move |d, window, cx| {
                    d.start_from_issue(f2.clone(), n, &t2, false, None, window, cx);
                }),
            );
            entry(
                "Triage it",
                Rc::new(move |d, window, cx| {
                    d.start_from_issue(folder.clone(), n, &item_title, true, None, window, cx);
                }),
            );
        }
        entries
    }

    /// Overflow "⋯" `DropdownMenu` for the currently inspected item.
    pub(in crate::pages) fn forge_actions(
        &self,
        item: &Item,
        cx: &mut Context<Self>,
    ) -> DropdownMenu {
        let folder = self.forge.folder.clone().unwrap_or_default();
        let desk = cx.entity();
        let d_open = desk.clone();
        let items: Vec<MenuItem> = self
            .forge_action_entries(item, folder)
            .into_iter()
            .map(|(label, act)| {
                let d_act = desk.clone();
                MenuItem::item(label).on_select(move |window, cx| {
                    let act = act.clone();
                    d_act.update(cx, |this, cx| act(this, window, cx));
                })
            })
            .collect();
        DropdownMenu::new("forge-actions")
            .kind(DropdownMenuKind::Ghost)
            .size(DropdownMenuSize::Sm)
            .overflow_label(crate::tr("What can be done with it"))
            .overflow_icon(CarbonIcon::OverflowMenuHorizontal)
            .open(self.popup == Popup::ForgeActions)
            .on_open_change(move |open, _, cx| {
                d_open.update(cx, |this, cx| {
                    if open {
                        this.popup = Popup::ForgeActions;
                    } else if this.popup == Popup::ForgeActions {
                        this.popup = Popup::Closed;
                    }
                    cx.notify();
                });
            })
            .items(items)
    }

    /// Context-menu items on a pull request or issue row.
    pub(super) fn forge_menu(
        &self,
        item: &Item,
        folder: Place,
        menu: PopupMenu,
        desk: &Entity<Self>,
    ) -> PopupMenu {
        self.forge_action_entries(item, folder)
            .into_iter()
            .map(|(label, act)| {
                Self::menu_item(desk, label, move |this, window, cx| {
                    act(this, window, cx);
                })
            })
            .fold(menu.min_w(px(240.)), PopupMenu::item)
    }
}
