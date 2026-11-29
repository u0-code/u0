//! The Bring in threads dialog (`ImportPicker` board): the threads a
//! project's agents keep in its folder, by agent, newest first, to tick
//! and bring into the sidebar; the rest stay in the Archive.

use std::time::SystemTime;

use gpui::component::WindowExt as _;
use gpui::{
    AnyElement, Context, FontWeight, SharedString, Window, div, prelude::*, px, uniform_list,
};
use u0ui::{
    components::{
        Badge, BadgeSize, BadgeVariant, Button, ButtonSize, ButtonVariant, Checkbox,
        spinner::{Spinner, SpinnerSize},
        tabs::{Tabs, TabsTrigger},
    },
    icons::{CarbonIcon, Icon, IconSize},
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::fields,
};

use crate::{
    desk::{
        Desk, Over, Place,
        bring::{OLDER, WEEK, older_than},
    },
    fonts,
    hub::{Auth, Host, Stage},
    store::Found,
    theme, when,
};

/// One line of the list, each as tall as the next, so a long list is
/// drawn as it scrolls.
enum Line {
    /// An agent's heading: its threads shown, how many are ticked of them.
    Head {
        agent: String,
        name: String,
        count: String,
        keys: Vec<u64>,
        ticked: usize,
    },
    /// Why an agent's threads are not listed, and what would mend it.
    Trouble {
        agent: String,
        why: String,
        fix: Option<Fix>,
    },
    Row {
        key: u64,
        title: String,
        meta: String,
        ticked: bool,
        running: bool,
    },
    /// Its threads older than `OLDER`, folded.
    Older { agent: String, n: usize },
}

#[derive(Clone, Copy)]
enum Fix {
    Install,
    SignIn,
}

/// A line's height, and how many show before the list scrolls.
const LINE: f32 = 32.;
const SHOWN: usize = 11;

pub fn open_bringing(window: &mut Window, cx: &mut Context<Desk>) {
    let desk = cx.entity();
    let shown = cx.new(|cx| Over::new(desk.clone(), Desk::bringing_view, cx));
    window.open_dialog(cx, move |dialog, _, _| {
        let desk = desk.clone();
        dialog
            .on_close(move |_, window, cx| {
                desk.update(cx, |d, cx| d.bringing_closed(window, cx));
            })
            .w(px(680.))
            .centered()
            .p_0()
            .rounded_none()
            .border_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .shadow_lg()
            .bg(theme::role(ColorRole::Layer01))
            .close_button(false)
            .overlay_closable(true)
            .content({
                let shown = shown.clone();
                move |content, _, _| content.min_h_0().px_0().child(shown.clone())
            })
    });
}

impl Desk {
    /// Why `agent` on `host` has no threads to offer, if it could have.
    fn bring_trouble(
        &self,
        host: Host,
        agent: &str,
        server: &str,
    ) -> Option<(String, Option<Fix>)> {
        let slot = self.slot(host, agent)?;
        if let Stage::Missing(_) = slot.stage {
            let why = crate::tr_with("Not installed on %{server}", &[("server", &server)]);
            return Some((why.into(), Some(Fix::Install)));
        }
        if let Stage::Failed(why) = &slot.stage {
            return Some((why.clone(), None));
        }
        if let Auth::Needed(_) = slot.auth {
            let why = crate::tr("Signed out, so its threads can't be listed");
            return Some((why.into(), Some(Fix::SignIn)));
        }
        if let Some(why) = self.bringing.failed.get(&(host, agent.to_owned())) {
            return Some((why.clone(), None));
        }
        let cannot = slot
            .caps()
            .is_some_and(|c| c.session_capabilities.list.is_none());
        cannot.then(|| (crate::tr("It does not list its threads").into(), None))
    }

    /// The list's lines: each agent on the project's server with threads
    /// to offer, or a reason it has none.
    fn bring_lines(&self, p: &Place, server: &str, cx: &gpui::App) -> Vec<Line> {
        let rows = self.bring_rows(p, cx);
        let searching = !self.bringing.search.read(cx).value().trim().is_empty();
        let mut agents: Vec<String> = (self.slots_on(p.host))
            .map(|s| s.entry.id.clone())
            .collect();
        for s in &rows {
            if !agents.contains(&s.meta.agent) {
                agents.push(s.meta.agent.clone());
            }
        }
        let now = SystemTime::now();
        let mut lines = Vec::new();
        for agent in agents {
            let mine: Vec<&crate::session::Session> = (rows.iter().copied())
                .filter(|s| s.meta.agent == agent)
                .collect();
            let trouble = self.bring_trouble(p.host, &agent, server);
            if mine.is_empty() && trouble.is_none() {
                continue;
            }
            let mut name = self.name_of(&agent);
            if p.host != Host::HERE {
                name = crate::tr_with(
                    "%{agent} on %{server}",
                    &[("agent", &name), ("server", &server)],
                )
                .into();
            }
            let count = if mine.is_empty() {
                crate::tr("Not listed").into()
            } else if self
                .bringing
                .open
                .as_ref()
                .is_some_and(|(_, adding)| !adding)
                && !self.bringing.left
            {
                crate::tr_with("%{n} new", &[("n", &mine.len())]).into()
            } else {
                crate::tr_with("%{n} threads", &[("n", &mine.len())]).into()
            };
            lines.push(Line::Head {
                agent: agent.clone(),
                name,
                count,
                keys: mine.iter().map(|s| s.key).collect(),
                ticked: mine.iter().filter(|s| self.ticked(s)).count(),
            });
            if let Some((why, fix)) = trouble {
                lines.push(Line::Trouble {
                    agent: agent.clone(),
                    why,
                    fix,
                });
            }
            let unfold = searching || self.bringing.older.contains(&agent);
            let (old, recent): (Vec<_>, Vec<_>) =
                (mine.iter().copied()).partition(|s| !unfold && older_than(s, OLDER, now));
            lines.extend(recent.into_iter().map(|s| {
                let ago = when::ago(s.meta.updated, now);
                let msgs = if s.items.is_empty() {
                    0
                } else {
                    let turns = s
                        .items
                        .iter()
                        .filter(|it| {
                            matches!(
                                it,
                                crate::session::Item::You(_) | crate::session::Item::Agent(_)
                            )
                        })
                        .count();
                    if turns > 0 { turns } else { s.items.len() }
                };
                let meta = match msgs {
                    0 => ago,
                    1 => format!("{ago} · {}", crate::tr("1 message")),
                    n => format!("{ago} · {}", crate::tr_with("%{n} messages", &[("n", &n)])),
                };
                Line::Row {
                    key: s.key,
                    title: s.shown_title().to_owned(),
                    meta,
                    ticked: self.ticked(s),
                    running: s.elsewhere,
                }
            }));
            if !old.is_empty() {
                lines.push(Line::Older {
                    agent,
                    n: old.len(),
                });
            }
        }
        lines
    }

    pub(crate) fn bringing_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((p, adding)) = self.bringing.open.clone() else {
            return div().into_any_element();
        };
        let faces = fonts::faces(cx).clone();
        let server = self
            .machine(p.host)
            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
        let here = p.host == Host::HERE;
        let name = self.project_name(&p);
        let (new, left) = (
            self.found_in(&p, Found::New).len(),
            self.found_in(&p, Found::Left).len(),
        );
        let eyebrow: SharedString = if adding {
            crate::tr_with(
                "Add project · %{project} · %{server}",
                &[("project", &name), ("server", &server)],
            )
        } else {
            format!("{name} · {server}").into()
        };
        let all = if self.bringing.left { left } else { new };
        let lede = if !adding {
            crate::tr("Threads your agents began outside u0, and those archived.")
        } else if here {
            crate::tr_with(
                "Your agents have %{n} threads in this folder. Tick the ones to keep.",
                &[("n", &all)],
            )
        } else {
            crate::tr_with(
                "The agents on %{server} have %{n} threads in this folder. Tick the ones to keep.",
                &[("server", &server), ("n", &all)],
            )
        };
        let lines = self.bring_lines(&p, &server, cx);
        let troubled = lines.iter().any(|l| matches!(l, Line::Trouble { .. }));
        let shown: Vec<u64> = (lines.iter())
            .filter_map(|l| match l {
                Line::Head { keys, .. } => Some(keys.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        let chosen_here = (shown.iter())
            .filter(|k| self.sessions.at(**k).is_some_and(|s| self.ticked(s)))
            .count();
        let chosen = (self.found_in(&p, Found::New).into_iter())
            .chain(self.found_in(&p, Found::Left))
            .filter(|s| self.ticked(s))
            .count();

        let desk = cx.entity();
        let tabs = (!adding).then(|| {
            let d = desk.clone();
            Tabs::new("bring-tabs")
                .value(if self.bringing.left { "left" } else { "new" })
                .trigger(TabsTrigger::new(
                    "new",
                    crate::tr_with("New (%{n})", &[("n", &new)]),
                ))
                .trigger(TabsTrigger::new(
                    "left",
                    crate::tr_with("Archived (%{n})", &[("n", &left)]),
                ))
                .on_value_change(move |v, _, cx| {
                    d.update(cx, |d, cx| {
                        d.bringing.left = v.as_ref() == "left";
                        cx.notify();
                    });
                })
        });
        let pick = |id: &'static str, label: SharedString, within, on| {
            let d = desk.clone();
            Button::new(id, label)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .on_click(move |_, _, cx| d.update(cx, |d, cx| d.tick_shown(within, on, cx)))
        };
        let bar = div()
            .flex()
            .items_center()
            .child(div().flex_1().min_w(px(0.)).child(fields::line_input(
                &self.bringing.search,
                false,
                fields::field_fill(true),
                Some(crate::tr("Search titles")),
                window,
                cx,
            )))
            .child(pick(
                "bring-week",
                crate::tr("Last 7 days"),
                Some(WEEK),
                true,
            ))
            .child(pick("bring-all", crate::tr("All"), None, true))
            .child(pick("bring-none", crate::tr("None"), None, false));
        let counted = if chosen_here == 0 {
            crate::tr("None chosen")
        } else {
            crate::tr_with(
                "%{n} of %{all} chosen",
                &[("n", &chosen_here), ("all", &shown.len())],
            )
        };
        let count = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(24.))
            .type_style(TypeStyle::Label01)
            .text_color(theme::role(ColorRole::TextSecondary))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::role(ColorRole::TextPrimary))
                    .child(counted),
            )
            .child(format!("· {}", crate::tr("newest first")))
            .child(div().flex_1())
            .when(self.still_listing(&p), |d| {
                d.child(
                    Spinner::new("bring-listing")
                        .size(SpinnerSize::Inline)
                        .description(crate::tr("Still listing")),
                )
            });

        let total = lines.len();
        let tall = px(LINE * total.clamp(1, SHOWN) as f32);
        let d = desk.clone();
        let host = p.host;
        let faces_list = faces.clone();
        let marks: Vec<_> = (lines.iter())
            .map(|l| match l {
                Line::Head { agent, .. } => Some(self.mark_of(agent)),
                _ => None,
            })
            .collect();
        let list_body: AnyElement = if total == 0 {
            div()
                .flex()
                .items_center()
                .h(px(LINE))
                .px(px(12.))
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextSecondary))
                .child(crate::tr("No threads here yet"))
                .into_any_element()
        } else {
            uniform_list("bring-list", total, move |range, _, _| {
                range
                    .map(|ix| bring_line(&lines[ix], marks[ix].as_ref(), ix, host, &faces_list, &d))
                    .collect()
            })
            .w_full()
            .h(tall)
            .into_any_element()
        };
        let list = div()
            .border_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .child(list_body);

        let body = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .type_style(TypeStyle::Body01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(lede),
            )
            .children(tabs)
            .child(bar)
            .child(count)
            .child(list);

        let note = if troubled {
            crate::tr("Theirs come in later, from the project's menu.")
        } else if !here {
            crate::tr_with(
                "The rest go to the Archive, on %{server}.",
                &[("server", &server)],
            )
        } else if adding {
            crate::tr("The rest go to Settings › Archive.")
        } else {
            crate::tr("Left ones stay in the Archive.")
        };
        let bring = desk.clone();
        let footer = vec![
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextHelper))
                .child(note)
                .into_any_element(),
            Button::new(
                "bring-skip",
                crate::tr(if adding {
                    "Skip, archive all"
                } else {
                    "Leave archived"
                }),
            )
            .variant(ButtonVariant::Secondary)
            .size(ButtonSize::Sm)
            .on_click(|_, window, cx| {
                window.dispatch_action(Box::new(gpui::base::actions::Cancel), cx);
            })
            .into_any_element(),
            Button::new(
                "bring-in",
                if chosen == 0 {
                    crate::tr("Bring in")
                } else {
                    crate::tr_with("Bring in %{n}", &[("n", &chosen)])
                },
            )
            .size(ButtonSize::Sm)
            .disabled(chosen == 0)
            .on_click(move |_, window, cx| {
                bring.update(cx, Desk::bring_in);
                window.dispatch_action(Box::new(gpui::base::actions::Cancel), cx);
            })
            .into_any_element(),
        ];

        div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .bg(theme::role(ColorRole::Layer01))
            .text_color(theme::role(ColorRole::TextPrimary))
            .child(
                div().absolute().top(px(8.)).right(px(8.)).child(
                    Button::new("bring-close", crate::tr("Close"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Close)
                        .icon_only(true)
                        // As Esc does: the dialog is told it closes.
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(gpui::base::actions::Cancel), cx);
                        }),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .pt(px(16.))
                    .px(px(16.))
                    .pb(px(16.))
                    .child(
                        div()
                            .pr(px(40.))
                            .mb(px(-8.))
                            .truncate()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(eyebrow),
                    )
                    .child(
                        div()
                            .pr(px(32.))
                            .type_style(TypeStyle::Heading03)
                            .font_weight(FontWeight::NORMAL)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(crate::tr("Bring in threads")),
                    )
                    .child(body),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.))
                    .px(px(16.))
                    .pb(px(16.))
                    .children(footer),
            )
            .into_any_element()
    }
}

/// One line of the list, drawn.
fn bring_line(
    line: &Line,
    mark: Option<&crate::ui::Mark>,
    ix: usize,
    host: Host,
    faces: &fonts::Faces,
    desk: &gpui::Entity<Desk>,
) -> AnyElement {
    let base = || {
        div()
            .id(("bring-line", ix))
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(LINE))
            .px(px(12.))
            .border_b_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
    };
    let secondary = |words: String| {
        div()
            .flex_none()
            .type_style(TypeStyle::Label01)
            .text_color(theme::role(ColorRole::TextSecondary))
            .whitespace_nowrap()
            .child(words)
    };
    match line {
        Line::Head {
            name,
            count,
            keys,
            ticked,
            ..
        } => {
            let (d, d_chk, keys, keys_chk) =
                (desk.clone(), desk.clone(), keys.clone(), keys.clone());
            let (none, every) = (keys.is_empty(), !keys.is_empty() && *ticked == keys.len());
            let a11y = SharedString::from(name.clone());
            base()
                .aria_label(a11y.clone())
                .bg(theme::role(ColorRole::LayerAccent01))
                .when(!none, |row| {
                    row.cursor_pointer().on_click(move |_, _, cx| {
                        d.update(cx, |d, cx| d.tick(&keys, !every, cx));
                    })
                })
                .child(
                    div()
                        .id(("bring-every-wrap", ix))
                        .aria_label(a11y)
                        .mr(px(-14.))
                        .flex_none()
                        .child(
                            Checkbox::new(("bring-every", ix))
                                .inline(true)
                                .checked(every)
                                .indeterminate(*ticked > 0 && !every)
                                .disabled(none)
                                .on_checked_change(move |on, _, cx| {
                                    cx.stop_propagation();
                                    d_chk.update(cx, |d, cx| d.tick(&keys_chk, on, cx));
                                }),
                        ),
                )
                .children(mark.map(|m| crate::ui::mark(faces, m, 16.)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .type_style(TypeStyle::BodyCompact01)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.clone()),
                )
                .child(secondary(count.clone()))
                .into_any_element()
        }
        Line::Trouble { agent, why, fix } => {
            let (d, agent) = (desk.clone(), agent.clone());
            base()
                .pl(px(36.))
                .pr(px(4.))
                .child(
                    Icon::carbon(CarbonIcon::WarningAltFilled)
                        .size(IconSize::S16)
                        .color(theme::role(ColorRole::SupportWarning)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(why.clone()),
                )
                .children(fix.map(|fix| {
                    let label = crate::tr(match fix {
                        Fix::Install => "Install",
                        Fix::SignIn => "Sign in",
                    });
                    Button::new(("bring-fix", ix), label)
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d.update(cx, |d, cx| match fix {
                                Fix::Install => d.install(host, &agent, cx),
                                Fix::SignIn => d.sign_in_agent(host, &agent, cx),
                            });
                        })
                }))
                .into_any_element()
        }
        Line::Row {
            key,
            title,
            meta,
            ticked,
            running,
        } => {
            let (d, d_chk, key, on) = (desk.clone(), desk.clone(), *key, !*ticked);
            let a11y = SharedString::from(title.clone());
            base()
                .aria_label(a11y.clone())
                .cursor_pointer()
                .hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                .on_click(move |_, _, cx| d.update(cx, |d, cx| d.tick(&[key], on, cx)))
                .child(
                    div()
                        .id(("bring-row-wrap", key))
                        .aria_label(a11y)
                        .mr(px(-14.))
                        .flex_none()
                        .child(
                            Checkbox::new(("bring-row", key))
                                .inline(true)
                                .checked(*ticked)
                                .on_checked_change(move |next, _, cx| {
                                    cx.stop_propagation();
                                    d_chk.update(cx, |d, cx| d.tick(&[key], next, cx));
                                }),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .type_style(TypeStyle::BodyCompact01)
                        .child(title.clone()),
                )
                .when(*running, |row| {
                    row.child(
                        Badge::new(crate::tr("Running in a terminal"))
                            .variant(BadgeVariant::Blue)
                            .size(BadgeSize::Sm),
                    )
                })
                .child(secondary(meta.clone()))
                .into_any_element()
        }
        Line::Older { agent, n } => {
            let (d, agent) = (desk.clone(), agent.clone());
            base()
                .pl(px(36.))
                .pr(px(4.))
                .child(secondary(
                    crate::tr_with("%{n} older than 30 days", &[("n", n)]).into(),
                ))
                .child(
                    Button::new(("bring-older", ix), crate::tr("Show"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d.update(cx, |d, cx| {
                                d.bringing.older.insert(agent.clone());
                                cx.notify();
                            });
                        }),
                )
                .into_any_element()
        }
    }
}
