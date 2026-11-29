//! What u0 tells you outside the thread, at the window's top right
//! (`u0ui` Carbon `Toast` / `ActionableToast`, 3px status bar): a thing you
//! asked for that did not happen, and why; a thing done, with the way on from
//! it (a pull request, a session); what can still be taken back. While u0 is
//! behind other windows, what a session did goes to macOS's notification
//! centre instead, and a click there brings the window up on that session.
//!
//! Notices may be queued off the window's thread (from server answers) and are
//! flushed in `show_notices` on the next render.

use std::time::Duration;

use gpui::component::{
    WindowExt as _,
    notification::{Notification, NotificationDelivery, NotificationType},
};
use gpui::{
    AnyElement, ClipboardItem, Context, SharedString, Window, anchored, deferred, div, point,
    prelude::*, px,
};
use u0ui::{
    components::{
        alert::NotificationKind,
        toast::{DEFAULT_DURATION_MS, TOASTER_PRIORITY, Toast},
    },
    patterns::ActionableToast,
};

use super::Desk;
use crate::settings::Notify;

/// Visual kind of an in-app notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Info,
    Success,
    Error,
}

/// A notice: what happened, why, and the way on; told by macOS when
/// `system`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub kind: Kind,
    pub text: String,
    pub why: Option<String>,
    pub way: Option<Way>,
    pub system: bool,
}

/// Active in-app Carbon toast stack, newest first.
#[derive(Debug, Default)]
pub struct Toasts {
    items: Vec<ToastEntry>,
    next: u64,
}

#[derive(Debug, Clone)]
struct ToastEntry {
    id: u64,
    notice: Notice,
}

impl Toasts {
    fn push(&mut self, notice: Notice) -> u64 {
        if notice.way == Some(Way::Undo) {
            self.items.retain(|e| e.notice.way != Some(Way::Undo));
        } else if let Some(Way::Asks(key)) = notice.way {
            self.items.retain(|e| e.notice.way != Some(Way::Asks(key)));
        }
        self.next += 1;
        let id = self.next;
        self.items.insert(0, ToastEntry { id, notice });
        id
    }

    pub(crate) fn dismiss(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|e| e.id != id);
        self.items.len() != before
    }
}

/// The one way on from a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    /// An address to open: a pull request.
    Open(String),
    /// An agent's page, on a server: to sign in to it, or see why it
    /// stopped.
    Agent(crate::hub::Host, String),
    /// A session, to put it on screen.
    Show(u64),
    /// A session that asks before it goes on, to put it on screen: the
    /// notice goes once nothing there asks any more.
    Asks(u64),
    /// What was just done to sessions, to take it back.
    Undo,
    /// An update of u0's own, to see and install.
    Update,
    /// A clone that failed, of the address into the folder, to try again.
    Clone(String, super::Place),
}

impl Desk {
    /// Say that something you asked for did not happen, and `why`.
    pub(crate) fn trouble(
        &mut self,
        text: impl Into<String>,
        why: Option<String>,
        way: Option<Way>,
    ) {
        let why = why.map(|w| w.trim().to_owned()).filter(|w| !w.is_empty());
        self.notice(Kind::Error, text.into(), why, way, false);
    }

    /// Say an informational notice (`MacChrome`: ⌘Q hold/press-twice).
    pub(crate) fn info(&mut self, text: impl Into<String>, why: Option<String>) {
        let why = why.map(|w| w.trim().to_owned()).filter(|w| !w.is_empty());
        self.notice(Kind::Info, text.into(), why, None, false);
    }

    /// Say that something was done, with the way on from it.
    pub(crate) fn done(&mut self, text: impl Into<String>, way: Option<Way>) {
        self.notice(Kind::Success, text.into(), None, way, false);
    }

    /// Say through macOS what the session `key` did, as you asked it to:
    /// a click on it brings the session up.
    pub(crate) fn tell(&mut self, key: u64, title: String, body: &str) {
        if self.settings.notify == Notify::Off {
            return;
        }
        if self.settings.notify == Notify::BannerAndSound {
            crate::macos::chime();
        }
        self.notice(
            Kind::Success,
            title,
            Some(body.to_owned()),
            Some(Way::Show(key)),
            true,
        );
    }

    fn notice(
        &mut self,
        kind: Kind,
        text: String,
        why: Option<String>,
        way: Option<Way>,
        system: bool,
    ) {
        self.notices.push(Notice {
            kind,
            text,
            why,
            way,
            system,
        });
    }

    /// Flush queued notices: system ones to Notification Centre, in-app ones
    /// (when `settings.in_app_notify` is on) into the Carbon toast stack.
    pub(crate) fn show_notices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for n in std::mem::take(&mut self.notices) {
            if self.settings.announcements != crate::settings::Announcements::Off
                && (n.kind == Kind::Error || matches!(n.way, Some(Way::Asks(_))))
            {
                crate::macos::announce(&n.text);
            }
            if n.system {
                let note = Self::system_notification(&n, cx);
                window.push_notification(note, cx);
                continue;
            }
            if !self.settings.in_app_notify {
                continue;
            }
            let auto_dismiss = !stays(n.way.as_ref()) && n.kind != Kind::Error;
            let id = self.toasts.push(n);
            if auto_dismiss {
                let delay = Duration::from_millis(DEFAULT_DURATION_MS);
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay).await;
                    let _ = this.update(cx, |d, cx| {
                        if d.toasts.dismiss(id) {
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        // Any session whose prompt was answered or cancelled clears its toast.
        self.toasts.items.retain(|e| match e.notice.way {
            Some(Way::Asks(key)) => self.sessions.asks(key),
            _ => true,
        });
    }

    /// Render the top-right Carbon `Toast` / `ActionableToast` stack under the
    /// 38px title bar (`MacChrome.dc.html` `.mcb-stack`).
    pub(crate) fn notices_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.settings.in_app_notify || self.toasts.items.is_empty() {
            return None;
        }
        let viewport = window.viewport_size();
        let desk = cx.entity().downgrade();
        let mut stack = div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(8.))
            .pt(px(50.))
            .pr(px(16.));

        for entry in &self.toasts.items {
            let id = entry.id;
            let n = &entry.notice;
            let kind = match n.kind {
                Kind::Info => NotificationKind::Info,
                Kind::Success => NotificationKind::Success,
                Kind::Error => NotificationKind::Error,
            };
            let trouble = n.kind == Kind::Error;
            let details = match &n.why {
                Some(why) => format!("{}\n{why}", n.text),
                None => n.text.clone(),
            };
            let action_label: Option<SharedString> = match &n.way {
                Some(Way::Open(_)) => Some(crate::tr("Open")),
                Some(Way::Agent(..)) => Some(crate::tr("Open the agent")),
                Some(Way::Show(_) | Way::Asks(_)) => Some(crate::tr("Show")),
                Some(Way::Undo) => Some(crate::keys::hint(cx, "Undo", "take_back").into()),
                Some(Way::Update) => Some(crate::tr("See")),
                Some(Way::Clone(..)) => Some(crate::tr("Retry")),
                None if trouble => Some(crate::tr("Copy details")),
                None => None,
            };
            let card: AnyElement = if let Some(label) = action_label {
                let way = n.way.clone();
                let desk_act = desk.clone();
                let desk_close = desk.clone();
                ActionableToast::new(("u0-toast", id), n.text.clone(), label)
                    .kind(kind)
                    .close_label(crate::tr("Close"))
                    .when_some(n.why.as_deref(), |t, why| {
                        t.subtitle(crate::ui::fit(why, 160))
                    })
                    .on_action(move |window, cx| {
                        run_way(&desk_act, way.as_ref(), &details, window, cx);
                        let _ = desk_act.update(cx, |d, cx| {
                            if d.toasts.dismiss(id) {
                                cx.notify();
                            }
                        });
                    })
                    .on_close(move |_, cx| {
                        let _ = desk_close.update(cx, |d, cx| {
                            if d.toasts.dismiss(id) {
                                cx.notify();
                            }
                        });
                    })
                    .into_any_element()
            } else {
                let desk_close = desk.clone();
                Toast::new(("u0-toast", id), n.text.clone())
                    .variant(kind)
                    .close_label(crate::tr("Close"))
                    .when_some(n.why.as_deref(), |t, why| {
                        t.description(crate::ui::fit(why, 160))
                    })
                    .on_close(move |cx| {
                        let _ = desk_close.update(cx, |d, cx| {
                            if d.toasts.dismiss(id) {
                                cx.notify();
                            }
                        });
                        true
                    })
                    .into_any_element()
            };
            stack = stack.child(card);
        }

        Some(
            deferred(
                anchored().position(point(px(0.), px(0.))).child(
                    div()
                        .w(viewport.width)
                        .h(viewport.height)
                        .flex()
                        .flex_col()
                        .items_end()
                        .justify_start()
                        .child(stack),
                ),
            )
            .with_priority(TOASTER_PRIORITY)
            .into_any_element(),
        )
    }

    fn system_notification(n: &Notice, cx: &mut Context<Self>) -> Notification {
        let desk = cx.entity().downgrade();
        let kind = match n.kind {
            Kind::Info => NotificationType::Info,
            Kind::Success => NotificationType::Success,
            Kind::Error => NotificationType::Error,
        };
        let details = match &n.why {
            Some(why) => format!("{}\n{why}", n.text),
            None => n.text.clone(),
        };
        let mut note = Notification::new()
            .with_type(kind)
            .title(n.text.clone())
            .when_some(n.why.as_deref(), |note, why| {
                note.message(crate::ui::fit(why, 160))
            })
            .delivery(NotificationDelivery::System);
        if n.way.is_none() {
            return note.autohide(true);
        }
        let way = n.way.clone();
        if let Some(way_target) = way.clone() {
            note = note.on_click(move |_, window, cx| {
                run_way(&desk, Some(&way_target), &details, window, cx);
            });
        }
        note.autohide(!stays(way.as_ref()))
    }
}

fn run_way(
    desk: &gpui::WeakEntity<Desk>,
    way: Option<&Way>,
    details: &str,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    let details = details.to_owned();
    let way = way.cloned();
    let _ = desk.update(cx, |d, cx| match way {
        Some(Way::Open(url)) => d.browse(&url, cx),
        Some(Way::Agent(host, agent)) => d.open_agent(host, &agent, window, cx),
        Some(Way::Show(key)) => {
            if let Some((up, _)) = d.sessions.at(key).and_then(|s| s.beside)
                && d.sessions.at(up).is_some()
            {
                d.show(up, window, cx);
                d.columns
                    .entry(up)
                    .or_default()
                    .open(crate::aside::Surface::Side(key));
                d.panes.right = true;
                cx.notify();
            } else {
                d.show(key, window, cx);
            }
        }
        Some(Way::Asks(key)) => d.show(key, window, cx),
        Some(Way::Undo) => d.take_back(cx),
        Some(Way::Update) => d.open_tab(crate::pages::Tab::About, window, cx),
        Some(Way::Clone(url, to)) => d.clone_into(to, url, cx),
        None => cx.write_to_clipboard(ClipboardItem::new_string(details)),
    });
}

/// Whether a notice with the way on `way` stays until it is answered or
/// closed, rather than going by itself.
fn stays(way: Option<&Way>) -> bool {
    matches!(way, Some(Way::Asks(_) | Way::Update))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_turn_notice_goes_by_itself_and_one_that_asks_stays() {
        assert!(!stays(Some(&Way::Show(1))));
        assert!(!stays(Some(&Way::Undo)));
        assert!(!stays(None));
        assert!(stays(Some(&Way::Asks(1))));
        assert!(stays(Some(&Way::Update)));
    }

    #[test]
    fn toasts_keep_newest_first_and_replace_undo_or_same_session_ask() {
        let mut toasts = Toasts::default();
        let first = toasts.push(Notice {
            kind: Kind::Success,
            text: "Archived one".into(),
            why: None,
            way: Some(Way::Undo),
            system: false,
        });
        let second = toasts.push(Notice {
            kind: Kind::Success,
            text: "Archived two".into(),
            why: None,
            way: Some(Way::Undo),
            system: false,
        });
        assert_ne!(first, second);
        assert_eq!(toasts.items.len(), 1);
        assert_eq!(toasts.items[0].notice.text, "Archived two");

        toasts.push(Notice {
            kind: Kind::Info,
            text: "Hold ⌘Q".into(),
            why: None,
            way: None,
            system: false,
        });
        assert_eq!(toasts.items.len(), 2);
        assert_eq!(toasts.items[0].notice.text, "Hold ⌘Q");
        assert!(toasts.dismiss(second));
        assert_eq!(toasts.items.len(), 1);
    }
}
