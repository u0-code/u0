//! What u0 tells you outside the thread, as gpui-kit's notifications at
//! the window's top right: a thing you asked for that did not happen, and
//! why; a thing done, with the way on from it (a pull request, a session);
//! what can still be taken back. While u0 is behind other windows, what
//! a session did goes to macOS's notification centre instead, and a click
//! there brings the window up on that session. The thread keeps only what
//! happened in its session.
//!
//! A notification is pushed through the window, which what happens off it
//! (an answer from the server) does not have: notices wait in the desk
//! and are pushed as it is drawn next.

use gpui::base::SelectableText;
use gpui::component::{
    Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    notification::{Notification, NotificationDelivery, NotificationType},
};
use gpui::{ClipboardItem, Context, Window, div, prelude::*, px};
use u0ui::{
    components::Kbd as CarbonKbd,
    icons::{CarbonIcon, Icon as CarbonUiIcon, IconSize},
    theme::color,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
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

/// The notices of sessions that ask, one each, by the session.
struct Asking;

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

    /// The notices waiting, pushed as notifications: as the window is
    /// drawn, where it is at hand.
    pub(crate) fn show_notices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for n in std::mem::take(&mut self.notices) {
            if let Some(Way::Asks(key)) = n.way
                && !n.system
            {
                self.asking.insert(key);
            }
            let note = Self::notification(&n, cx);
            window.push_notification(note, cx);
        }
        // What a session asked, answered or given up on: its notice goes.
        let over: Vec<u64> = (self.asking.iter().copied())
            .filter(|&key| !self.sessions.asks(key))
            .collect();
        for key in over {
            self.asking.remove(&key);
            window.remove_notification1::<Asking>(gpui::ElementId::Integer(key), cx);
        }
    }

    fn notification(n: &Notice, cx: &mut Context<Self>) -> Notification {
        let desk = cx.entity().downgrade();
        let trouble = n.kind == Kind::Error;
        let kind = match n.kind {
            Kind::Info => NotificationType::Info,
            Kind::Success => NotificationType::Success,
            Kind::Error => NotificationType::Error,
        };
        let details = match &n.why {
            Some(why) => format!("{}\n{why}", n.text),
            None => n.text.clone(),
        };
        let border_color = match n.kind {
            Kind::Info => color(ColorRole::SupportInfo),
            Kind::Success => color(ColorRole::SupportSuccess),
            Kind::Error => color(ColorRole::SupportError),
        };
        let mut note = Notification::new().with_type(kind);
        if n.system {
            note = (note.title(n.text.clone()))
                .when_some(n.why.as_deref(), |note, why| {
                    note.message(crate::ui::fit(why, 160))
                })
                .delivery(NotificationDelivery::System);
            // System-only notifications keep their original action handling.
            if n.way.is_none() {
                return note.autohide(true);
            }
            let (way, go) = (n.way.clone(), {
                let desk = desk.clone();
                let details = details.clone();
                move |way: &Option<Way>, window: &mut Window, cx: &mut gpui::App| {
                    let _ = desk.update(cx, |d, cx| match way.clone() {
                        Some(Way::Open(url)) => d.browse(&url, cx),
                        Some(Way::Agent(host, agent)) => {
                            d.open_agent(host, &agent, window, cx);
                        }
                        Some(Way::Show(key) | Way::Asks(key)) => d.show(key, window, cx),
                        Some(Way::Undo) => d.take_back(cx),
                        Some(Way::Update) => d.open_tab(crate::pages::Tab::About, window, cx),
                        Some(Way::Clone(url, to)) => d.clone_into(to, url, cx),
                        None => cx.write_to_clipboard(ClipboardItem::new_string(details.clone())),
                    });
                }
            });
            if matches!(n.way, Some(Way::Show(_) | Way::Asks(_))) {
                let way = n.way.clone();
                let clicked = go.clone();
                note = note.on_click(move |_, window, cx| clicked(&way, window, cx));
            }
            return note
                .action(move |_, _, cx| {
                    let (way, go) = (way.clone(), go.clone());
                    Button::new("way")
                        .label(crate::tr("Show"))
                        .small()
                        .ghost()
                        .on_click(cx.listener(move |note, _, window, cx| {
                            go(&way, window, cx);
                            note.dismiss(window, cx);
                        }))
                })
                .autohide(!stays(n.way.as_ref()));
        }

        // In-app toast: Carbon Layer02 square 0px surface, 2px status left border,
        // always-visible × close icon, and bottom LinkPrimary action row (`MacChrome`).
        note = note
            .w(px(340.))
            .rounded_none()
            .bg(color(ColorRole::Layer02))
            .border_0()
            .border_l_2()
            .border_color(border_color)
            .py(px(12.))
            .pl(px(14.))
            .pr(px(12.));

        // One undo notice, said again as more joins what it takes back.
        if n.way == Some(Way::Undo) {
            note = note.id::<super::lists::Undo>();
        }
        // One for each session that asks, taken back once it no longer does.
        if let Some(Way::Asks(key)) = n.way {
            note = note.id1::<Asking>(gpui::ElementId::Integer(key));
        }
        let label = match &n.way {
            Some(Way::Open(_)) => Some("Open"),
            Some(Way::Agent(..)) => Some("Open the agent"),
            Some(Way::Show(_) | Way::Asks(_)) => Some("Show"),
            Some(Way::Undo) => Some("Undo"),
            Some(Way::Update) => Some("See"),
            Some(Way::Clone(..)) => Some("Retry"),

            None if trouble => Some("Copy details"),
            None => None,
        };
        let undo_keys = if n.way == Some(Way::Undo) {
            crate::keys::keys_of(cx, "take_back")
        } else {
            Vec::new()
        };
        let go = move |way: &Option<Way>, window: &mut Window, cx: &mut gpui::App| {
            let _ = desk.update(cx, |d, cx| match way.clone() {
                Some(Way::Open(url)) => d.browse(&url, cx),
                Some(Way::Agent(host, agent)) => {
                    d.open_agent(host, &agent, window, cx);
                }
                Some(Way::Show(key) | Way::Asks(key)) => d.show(key, window, cx),
                Some(Way::Undo) => d.take_back(cx),
                Some(Way::Update) => d.open_tab(crate::pages::Tab::About, window, cx),
                Some(Way::Clone(url, to)) => d.clone_into(to, url, cx),
                None => cx.write_to_clipboard(ClipboardItem::new_string(details.clone())),
            });
        };
        if matches!(n.way, Some(Way::Show(_) | Way::Asks(_))) {
            let way = n.way.clone();
            let clicked = go.clone();
            note = note.on_click(move |_, window, cx| clicked(&way, window, cx));
        }

        let stays = stays(n.way.as_ref());
        let (text, why) = (n.text.clone(), n.why.clone());
        let copy = (trouble && n.way.is_some()).then(|| match &why {
            Some(w) => format!("{text}\n{w}"),
            None => text.clone(),
        });
        let way = n.way.clone();
        let key_labels: Vec<String> = undo_keys
            .into_iter()
            .map(|k| crate::keys::written(&[k]))
            .filter(|s| !s.is_empty())
            .collect();

        note.content(move |_, _, cx| {
            let way = way.clone();
            let go = go.clone();
            let key_labels = key_labels.clone();
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .type_style(TypeStyle::HeadingCompact01)
                                .text_color(color(ColorRole::TextPrimary))
                                .child(SelectableText::new("title", text.clone())),
                        )
                        .child(
                            div()
                                .id("notice-close")
                                .mt(px(-8.))
                                .mr(px(-8.))
                                .size(px(24.))
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(color(ColorRole::LayerHover02)))
                                .on_click(cx.listener(|note, _, window, cx| {
                                    cx.stop_propagation();
                                    note.dismiss(window, cx);
                                }))
                                .child(
                                    CarbonUiIcon::carbon(CarbonIcon::Close)
                                        .size(IconSize::S16)
                                        .color(color(ColorRole::IconSecondary)),
                                ),
                        ),
                )
                .when_some(why.as_deref(), |d, why| {
                    d.child(
                        div()
                            .type_style(TypeStyle::Body01)
                            .text_color(color(ColorRole::TextSecondary))
                            .child(SelectableText::new("why", crate::ui::fit(why, 160))),
                    )
                })
                .when_some(label, |d, label| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .mt(px(4.))
                            .child(
                                div()
                                    .id("notice-way")
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .cursor_pointer()
                                    .type_style(TypeStyle::BodyCompact01)
                                    .text_color(color(ColorRole::LinkPrimary))
                                    .hover(|s| s.text_color(color(ColorRole::LinkPrimaryHover)))
                                    .when(way == Some(Way::Undo), |b| {
                                        b.child(
                                            CarbonUiIcon::carbon(CarbonIcon::Undo)
                                                .size(IconSize::S16)
                                                .color(color(ColorRole::LinkPrimary)),
                                        )
                                    })
                                    .child(crate::tr(label))
                                    .on_click(cx.listener(move |note, _, window, cx| {
                                        cx.stop_propagation();
                                        go(&way, window, cx);
                                        note.dismiss(window, cx);
                                    })),
                            )
                            .children(key_labels.into_iter().map(CarbonKbd::new)),
                    )
                })
                .when_some(copy.clone(), |d, details| {
                    d.child(
                        div().mt(px(2.)).child(
                            div()
                                .id("notice-copy-details")
                                .cursor_pointer()
                                .type_style(TypeStyle::Label01)
                                .text_color(color(ColorRole::LinkPrimary))
                                .hover(|s| s.text_color(color(ColorRole::LinkPrimaryHover)))
                                .child(crate::tr("Copy details"))
                                .on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        details.clone(),
                                    ));
                                }),
                        ),
                    )
                })
                .into_any_element()
        })
        .autohide(!stays)
    }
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
}
