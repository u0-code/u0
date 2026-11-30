//! A session not begun, or none on screen: `"Pick up where you left off"`
//! rendered as full-width `u0ui::u0::thread::ContinueRow` items inside the
//! top-down New Thread flow (`NewThread.dc.html`), plus any onboarding action
//! when no agents are enabled yet or an agent needs sign-in.

use gpui::{Context, Div, SharedString, div, prelude::*, px};
use u0ui::{
    components::alert::{Alert, AlertAction, AlertVariant},
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::thread::{ContinueRow, ContinueRowTexts, ContinueStatus},
};

use crate::{
    desk::{Desk, Place, lists},
    hub::Auth,
    session::{Session, State},
    theme, when,
};

/// How many idle/recent sessions to pick up are offered after waiting ones.
const RECENT: usize = 3;

/// Map an agent id to its 1–8 Carbon accent slot (`agent-accent-1..8`).
pub(crate) fn agent_accent_slot(agent_id: &str) -> usize {
    let base = crate::registry::instance(agent_id).0;
    crate::registry::KNOWN
        .iter()
        .position(|k| k.0 == base)
        .map_or(8, |i| (i % 8) + 1)
}

impl Desk {
    /// Setup notices (no agents enabled / sign-in needed) and `"Pick up where
    /// you left off"` `ContinueRow`s below the undocked New Thread composer.
    pub(crate) fn start(&self, cur_host: crate::hub::Host, cx: &mut Context<Self>) -> Div {
        let mut col = div().flex().flex_col().w_full().gap(px(12.));
        let writable = !self.is_read_only_host(cur_host);

        if writable && self.slots_on(cur_host).next().is_none() {
            let desk = cx.entity();
            col = col.child(
                Alert::new("start-no-agents")
                    .variant(AlertVariant::Info)
                    .full_width(true)
                    .title(crate::tr("No agents enabled yet"))
                    .words(crate::tr(
                        "Turn on an agent from the ACP registry to start a thread.",
                    ))
                    .action(
                        AlertAction::new(crate::tr("Add an agent from the ACP registry")).on_click(
                            move |window, cx| {
                                desk.update(cx, |this, cx| {
                                    this.set_settings_host(cur_host);
                                    this.open_tab(crate::pages::Tab::Agents, window, cx);
                                });
                            },
                        ),
                    ),
            );
        }

        if writable {
            let shown_agent = self
                .session()
                .cloned()
                .or_else(|| self.unbegun())
                .filter(|s| s.host == cur_host && s.state != crate::session::State::SignIn)
                .map(|s| s.meta.agent);
            for slot in self.slots_on(cur_host).filter(|x| {
                matches!(x.auth, Auth::Needed(_))
                    && Some(x.entry.id.as_str()) != shown_agent.as_deref()
            }) {
                let (host, id) = (slot.host, slot.entry.id.clone());
                let name = self.name_of(&id);
                let desk = cx.entity();
                let sign_id = SharedString::from(format!("start-sign-in-{}-{id}", host.0));
                col = col.child(
                    Alert::new(sign_id)
                        .variant(AlertVariant::Warning)
                        .full_width(true)
                        .title(crate::tr_with(
                            "%{name} needs you to sign in",
                            &[("name", &name)],
                        ))
                        .action(AlertAction::new(crate::tr("Sign in")).on_click(
                            move |window, cx| {
                                desk.update(cx, |this, cx| {
                                    this.ensure_thread_session(window, cx);
                                    this.sign_in_agent(host, &id, cx);
                                });
                            },
                        )),
                );
            }
        }

        let pick_up = self.to_pick_up();
        if !pick_up.is_empty() {
            let now = std::time::SystemTime::now();
            let texts = ContinueRowTexts {
                pick_up: crate::tr("Pick up"),
                needs_you: crate::tr("Needs you"),
                failed: crate::tr("Failed"),
            };
            let mut list = div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(4.))
                .mt(px(4.))
                .child(
                    div()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(crate::tr("Pick up where you left off")),
                );
            for s in pick_up {
                let key = s.key;
                let project = self.project_on(&Place::project_of(s));
                let agent = self.short_name_of(&s.meta.agent);
                let ago = when::ago(lists::used(s), now);
                let time = if ago == "now" {
                    crate::tr("now")
                } else {
                    SharedString::from(ago)
                };
                let mut row = ContinueRow::new(
                    SharedString::from(format!("step-pick-{key}")),
                    s.shown_title(),
                )
                .project(project)
                .agent(agent)
                .accent(agent_accent_slot(&s.meta.agent))
                .time(time)
                .texts(texts.clone())
                .on_pick_up({
                    let desk = cx.entity();
                    move |window, cx| {
                        desk.update(cx, |this, cx| this.show(key, window, cx));
                    }
                });
                if let Some(status) = continue_status(s) {
                    row = row.status(status);
                }
                list = list.child(row);
            }
            col = col.child(list);
        }

        col
    }

    /// The sessions that wait on you, then the others most lately touched.
    fn to_pick_up(&self) -> Vec<&Session> {
        let shown = self.sessions.all.iter().filter(|s| {
            self.listed_now(s) && Some(s.key) != self.current && s.meta.flags.settled.is_none()
        });
        let (mut needs, mut rest): (Vec<&Session>, Vec<&Session>) = shown.partition(|s| {
            continue_status(s).is_some_and(|st| st != ContinueStatus::Other(crate::tr("Draft")))
        });
        rest.sort_by_key(|s| std::cmp::Reverse(s.meta.updated));
        rest.truncate(RECENT);
        needs.extend(rest);
        needs
    }
}

/// Status badge on a `ContinueRow`, if the session has something to flag.
fn continue_status(s: &Session) -> Option<ContinueStatus> {
    if s.asks() || matches!(s.state, State::SignIn) {
        Some(ContinueStatus::NeedsYou)
    } else if matches!(s.state, State::Broken(_))
        || matches!(
            lists::status(s),
            Some(lists::Status::Failed | lists::Status::Limited)
        )
    {
        Some(ContinueStatus::Failed)
    } else if s.is_draft() {
        Some(ContinueStatus::Other(crate::tr("Draft")))
    } else if matches!(s.state, State::Working | State::Opening) {
        Some(ContinueStatus::Other(crate::tr("Working")))
    } else {
        None
    }
}
