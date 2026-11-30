//! The column down the right, as the Carbon design draws it (`RightColumnStates`).
//! For a thread: `RightPanelTabs` for its diff, details, files, pull request,
//! devices, terminals, preview and side chats; a changed file opens here whole.
//! For an agent's page: what it is and how u0 runs it.

pub(crate) mod diff;
mod files;
mod output;
#[cfg(target_os = "macos")]
mod page;
mod preview;
mod repo;
mod review;
pub(crate) mod rules;
mod side;
mod sims;
mod tabs;

pub use files::Viewer;
#[cfg(target_os = "macos")]
pub use page::{Web, Went, answers};
pub use sims::Sims;
pub use tabs::{Column, Surface};

use std::rc::Rc;

use agent_client_protocol::v1::schema::{
    PlanEntryStatus, SessionConfigOptionCategory, ToolCallContent, ToolCallStatus,
};
use gpui::component::InteractiveElementExt as _;
use gpui::component::{
    resizable::{HandleEdge, resize_handle},
    scroll::ScrollableElement as _,
};
use gpui::{Context, Div, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        Button, ButtonSize, ButtonVariant, DropdownMenu, DropdownMenuKind, DropdownMenuSize, Empty,
        EmptyDescription, EmptyHeader, MenuItem,
    },
    icons::{CarbonIcon, Icon},
    t3::{
        review::{
            ChecksGlyph, ChecksStatus, ContextMeter, IssueState, IssueStateGlyph, PullRequestState,
            PullRequestStateGlyph, ThreadDetailsSection, thread::meter_percent,
        },
        timeline::{SubagentRow, SubagentStatus, SubagentTexts},
    },
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::{
        foundations::truncate::{Truncate, TruncateMode},
        thread::{PlanChecklist, PlanChecklistTexts, PlanItem, PlanStatus},
    },
};

use crate::{
    desk::{Desk, TOPBAR, draggable},
    fonts::Faces,
    proto::Call,
    session::{Item, Session, State},
    settings::Detail,
    theme, thread, ui,
    usage::Use,
    when,
};

/// The right column's edge, dragged.
#[derive(Clone)]
pub struct RightEdge;

impl gpui::Render for RightEdge {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// `.rp`: `background: var(--layer-01); border-left: 1px solid var(--border-subtle-01); overflow: hidden`.
fn frame(top: impl IntoElement, whole: bool) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .h_full()
        .overflow_hidden()
        .bg(theme::role(ColorRole::Layer01))
        .when(!whole, |d| {
            d.border_l_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
        })
        .child(top)
}

fn top() -> Div {
    draggable()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .h(px(TOPBAR))
        .px(px(10.))
        .border_b_1()
        .border_color(theme::role(ColorRole::BorderSubtle01))
}

/// Which pane of the split the column is for (`SplitSideChat`): a 38px
/// band on `background`, its dot in `border-interactive`, "Inspecting" in
/// 12px `text-secondary` and a `DropdownMenu` over open split panes.
fn inspecting(faces: &Faces, s: &Session, other: Option<&Session>, cx: &Context<Desk>) -> Div {
    let desk = cx.entity();
    let mut items = vec![MenuItem::item(s.shown_title().to_owned()).icon(CarbonIcon::Checkmark)];
    if let Some(o) = other {
        let d_swap = desk.clone();
        items.push(
            MenuItem::item(o.shown_title().to_owned()).on_select(move |window, cx| {
                d_swap.update(cx, |this, cx| this.focus_split_other(window, cx));
            }),
        );
    }
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(TOPBAR))
        .pl(px(16.))
        .pr(px(8.))
        .bg(theme::role(ColorRole::Background))
        .border_b_1()
        .border_color(theme::role(ColorRole::BorderSubtle01))
        .child(
            div()
                .size(px(8.))
                .flex_none()
                .rounded_full()
                .bg(theme::role(ColorRole::BorderInteractive)),
        )
        .child(
            ui::text(faces, crate::tr("Inspecting"))
                .flex_none()
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextSecondary)),
        )
        .child(
            div().flex_1().min_w(px(0.)).child(
                DropdownMenu::new("inspecting-pane")
                    .kind(DropdownMenuKind::Ghost)
                    .size(DropdownMenuSize::Sm)
                    .label(s.shown_title().to_owned())
                    .items(items),
            ),
        )
}

/// A section: its head and what is under it, ruled off below.
fn section(faces: &Faces, head: impl Into<SharedString>, note: Option<Div>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .px(px(16.))
        .py(px(14.))
        .border_b_1()
        .border_color(theme::role(ColorRole::BorderSubtle01))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(ui::label(faces, &head.into()).flex_1())
                .children(note),
        )
}

/// Small print that keeps its width in a row.
fn fine(faces: &Faces, text: impl Into<SharedString>) -> Div {
    ui::fine(faces, text).flex_none()
}

fn fine_mono(faces: &Faces, text: impl Into<SharedString>) -> Div {
    ui::fine_mono(faces, text).flex_none()
}

/// A row in a section: 28 high.
fn frow() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(28.))
        .text_size(px(crate::style::LABEL))
}

pub(super) fn empty(text: impl Into<SharedString>) -> Empty {
    Empty::new().child(EmptyHeader::new().child(EmptyDescription::new(text)))
}

/// One `.dt` definition row (`96px` key in `text-secondary`, value in `text-primary`).
fn dt_row(faces: &Faces, key: impl Into<SharedString>, value: impl IntoElement) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(12.))
        .type_style(TypeStyle::Label01)
        .child(
            ui::text(faces, key)
                .w(px(96.))
                .flex_none()
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextSecondary)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextPrimary))
                .child(value),
        )
}

impl Desk {
    pub(crate) fn aside(
        &self,
        faces: &Faces,
        cell: thread::drawer::Grid,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(s) = self.session() else {
            return frame(top(), self.panes.whole);
        };
        if self.panes.whole && self.surface() == Some(Surface::Diff) {
            return self.review_workspace(faces, s, cx);
        }
        let other = self.split.and_then(|sp| self.sessions.at(sp.other));
        let inspecting = (self.split.is_some() && !self.panes.whole)
            .then(|| inspecting(faces, s, other, cx).child(self.layout_controls(cx)));
        let head = div()
            .flex()
            .flex_col()
            .children(inspecting)
            .child(self.strip(s, cx));
        let scrolled = |body: Div| {
            div()
                .id("aside")
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .child(body)
                .overflow_y_scrollbar()
        };
        let body = match self.surface() {
            None => div().into_any_element(),
            Some(Surface::Details) => {
                scrolled(self.details_view(faces, s, false, cx)).into_any_element()
            }
            Some(Surface::Diff) => self.diff_tab(faces, s, cx).into_any_element(),
            Some(Surface::Files) => self.files_tab(faces, s, cx).into_any_element(),
            Some(Surface::File(path)) => self.file_tab(faces, s, &path, cx).into_any_element(),
            Some(Surface::Terminal) => self.terminal_view(faces, cell, cx).into_any_element(),
            Some(Surface::PullRequest) => {
                scrolled(self.pull_request(faces, s, cx).unwrap_or_else(|| {
                    section(faces, crate::tr("Pull request"), None)
                        .border_b_0()
                        .child(empty(crate::tr(
                            "None for this branch yet: commit, push and open one from the Diff tab.",
                        )))
                }))
                .into_any_element()
            }
            Some(Surface::Side(key)) => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .child(self.side_chat(faces, key, cx))
                .child(
                    div()
                        .id("side-thread-details")
                        .flex()
                        .flex_col()
                        .flex_none()
                        .max_h(px(280.))
                        .border_t_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .bg(theme::role(ColorRole::Layer01))
                        .child(self.details_view(faces, s, true, cx))
                        .overflow_y_scrollbar(),
                )
                .into_any_element(),
            Some(Surface::Devices) => scrolled(self.sims_tab(faces, cx)).into_any_element(),
            Some(Surface::Preview) => self.preview_tab(cx).into_any_element(),
            Some(Surface::Output(id)) => self.output_tab(faces, s, &id, cx).into_any_element(),
        };
        let split_device = !self.is_read_only_host(s.host)
            && self.settings_on(s.host).use_devices
            && self.viewer.beside_device
            && matches!(self.surface(), Some(Surface::File(_)));
        #[cfg(target_os = "macos")]
        let serve_card = (!self.is_read_only_host(s.host)
            && !self.preview_policy_disabled()
            && (self.surface() != Some(Surface::Preview) || !self.web.pages.contains_key(&s.key)))
        .then(|| self.other_thread_serve_card(faces, s.key, cx))
        .flatten();
        #[cfg(not(target_os = "macos"))]
        let serve_card: Option<Div> = None;
        let main_col = frame(head, self.panes.whole)
            .child(body)
            .children(serve_card);
        let container = if split_device {
            div()
                .relative()
                .flex()
                .flex_none()
                .h_full()
                .overflow_hidden()
                .child(main_col.flex_1().min_w(px(0.)))
                .child(self.device_split_pane(faces, cx))
        } else {
            main_col
        };
        container.when(!self.panes.whole, |c| {
            c.child(
                resize_handle::<RightEdge, RightEdge>("right-edge", gpui::Axis::Horizontal)
                    .inside(HandleEdge::Leading)
                    .on_drag(RightEdge, |edge, _, _, cx| cx.new(|_| edge.clone()))
                    .on_double_click(cx.listener(|this, _, _, cx| {
                        if this.setting_locked_on(crate::hub::Host::HERE, &["right"]) {
                            return;
                        }
                        this.settings.right = crate::settings::RIGHT;
                        this.save_settings();
                        cx.notify();
                    })),
            )
        })
    }

    /// The Details tab (`RightColumnStates` Column 2): collapsible Carbon
    /// `ThreadDetailsSection`s + `"Choose what shows here"` (omitted along
    /// with `Checkpoints` in `Side` chat per `SplitSideChat`).
    fn details_view(
        &self,
        faces: &Faces,
        s: &Session,
        in_side: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let shown = |d: Detail| !self.settings.hidden_details.contains(&d);
        div()
            .flex()
            .flex_col()
            .px(px(8.))
            .pt(px(4.))
            .pb(px(8.))
            .when(shown(Detail::Context), |d| {
                d.child(self.context(faces, s, cx))
            })
            .when(!in_side && shown(Detail::Checkpoints), |d| {
                d.child(self.checkpoints_section(faces, s))
            })
            .when(shown(Detail::Linked), |d| {
                d.child(self.linked_items(faces, s, cx))
            })
            .when(shown(Detail::Plan), |d| d.child(Self::plan(s)))
            .when(shown(Detail::Background), |d| {
                d.child(self.background(faces, s, cx))
            })
            .when(shown(Detail::Servers), |d| {
                d.child(self.servers(faces, s, cx))
            })
            .when(shown(Detail::Terminals), |d| {
                d.child(self.commands(faces, s, cx))
            })
            .when(shown(Detail::Lineage), |d| {
                d.child(self.lineage(faces, s, cx))
            })
            .when(!in_side, |d| {
                d.child(
                    div()
                        .flex()
                        .pt(px(8.))
                        .px(px(8.))
                        .child(self.details_chooser(cx)),
                )
            })
    }

    /// `Checkpoints` section: `Turn N · <prompt>`, `<k> files` / `no change`, `<clock>`,
    /// plus the explanatory caption.
    fn checkpoints_section(&self, faces: &Faces, s: &Session) -> ThreadDetailsSection {
        if s.turns.is_empty() {
            return ThreadDetailsSection::new(
                "det-checkpoints",
                crate::tr(Detail::Checkpoints.head()),
            )
            .default_open(false)
            .child(empty(crate::tr(
                "Before and after each turn, out of your index and branch. Undo is under each turn in the thread.",
            )));
        }
        let prompts: Vec<(usize, &str)> = s
            .items
            .iter()
            .enumerate()
            .filter_map(|(idx, it)| match it {
                Item::You(text) => Some((idx, text.lines().next().unwrap_or_default().trim())),
                _ => None,
            })
            .collect();
        // `.cp { padding: 0 8px 8px }`.
        let mut rows = div().flex().flex_col().px(px(8.)).pb(px(8.));
        for (i, turn) in s.turns.iter().enumerate().rev() {
            let count = turn.diff.as_ref().map_or(0, Vec::len);
            let files = if count == 0 {
                crate::tr("no change")
            } else {
                crate::tr_with("%{n} files", &[("n", &count)])
            };
            let turn_label = match prompts.get(i).filter(|(_, p)| !p.is_empty()) {
                Some((_, p)) => crate::tr_with(
                    "Turn %{n} \u{00b7} %{prompt}",
                    &[("n", &(i + 1)), ("prompt", p)],
                ),
                None => crate::tr_with("Turn %{n}", &[("n", &(i + 1))]),
            };
            let clock = prompts.get(i).and_then(|(item_ix, _)| {
                s.times
                    .iter()
                    .find(|(ix, _)| ix == item_ix)
                    .map(|(_, at)| when::clock(*at, self.settings.twelve))
            });
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(28.))
                    .type_style(TypeStyle::Label01)
                    .child(
                        ui::one_line(
                            ui::text(faces, turn_label)
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextPrimary)),
                        )
                        .flex_1()
                        .min_w(px(0.)),
                    )
                    .child(
                        ui::text(faces, files)
                            .flex_none()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary)),
                    )
                    .children(clock.map(|t| {
                        ui::text(faces, t)
                            .flex_none()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                    })),
            );
        }
        rows = rows.child(
            ui::text(
                faces,
                crate::tr(
                    "Before and after each turn, out of your index and branch. Undo is under each turn in the thread.",
                ),
            )
            .type_style(TypeStyle::Label01)
            .text_color(theme::role(ColorRole::TextSecondary)),
        );
        ThreadDetailsSection::new("det-checkpoints", crate::tr(Detail::Checkpoints.head()))
            .count(s.turns.len())
            .child(rows)
    }

    /// Linked pull requests and issues inside a collapsible `ThreadDetailsSection`.
    fn linked_items(
        &self,
        faces: &Faces,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> ThreadDetailsSection {
        let desk = cx.entity();
        let key = s.key;
        let project_place = crate::desk::Place::project_of(s);
        let repo_place = self.session_forge_place(s);
        let prefs_place = repo_place.as_ref().unwrap_or(&project_place);
        let linear_team = self.prefs(prefs_place).linear;

        let mut menu_items: Vec<MenuItem> = Vec::new();
        let mut offered: Vec<(crate::github::Kind, u64)> = Vec::new();
        let already =
            |kind: crate::github::Kind, num: u64, offered: &[(crate::github::Kind, u64)]| {
                s.meta
                    .links
                    .iter()
                    .any(|l| l.kind == kind && l.number == num)
                    || offered.contains(&(kind, num))
            };
        let push_offer = |menu_items: &mut Vec<MenuItem>,
                          offered: &mut Vec<(crate::github::Kind, u64)>,
                          kind: crate::github::Kind,
                          num: u64,
                          id_str: String,
                          title: String| {
            offered.push((kind, num));
            let link = crate::store::Link {
                kind,
                number: num,
                title: title.clone(),
            };
            let d_add = desk.clone();
            let icon = match kind {
                crate::github::Kind::Pr => CarbonIcon::PullRequest,
                crate::github::Kind::Issue => CarbonIcon::CircleDash,
            };
            menu_items.push(
                MenuItem::item(ui::fit(&format!("{id_str} {title}"), 44))
                    .icon(icon)
                    .on_select(move |_, cx| {
                        let link = link.clone();
                        d_add.update(cx, |d, cx| {
                            let is_pr = link.kind == crate::github::Kind::Pr;
                            d.link(key, link);
                            if is_pr && d.settings.proactive_panels {
                                d.open_surface(Surface::PullRequest, cx);
                            } else {
                                cx.notify();
                            }
                        });
                    }),
            );
        };
        if let Some(pr) = s
            .git
            .pr
            .as_ref()
            .filter(|p| !already(crate::github::Kind::Pr, p.number, &offered))
        {
            push_offer(
                &mut menu_items,
                &mut offered,
                crate::github::Kind::Pr,
                pr.number,
                format!("#{}", pr.number),
                pr.title.clone(),
            );
        }
        if let Some(place) = &repo_place {
            let active_kind = self.forge.kind;
            for item in self.forge_rows_of(Some(place)) {
                if offered.len() >= 10 {
                    break;
                }
                if already(active_kind, item.number, &offered) {
                    continue;
                }
                let id_str = item
                    .key
                    .clone()
                    .or_else(|| {
                        (active_kind == crate::github::Kind::Issue)
                            .then(|| {
                                linear_team
                                    .as_deref()
                                    .map(|t| format!("{t}-{}", item.number))
                            })
                            .flatten()
                    })
                    .unwrap_or_else(|| format!("#{}", item.number));
                push_offer(
                    &mut menu_items,
                    &mut offered,
                    active_kind,
                    item.number,
                    id_str,
                    item.title.clone(),
                );
            }
            for (num, title) in self.prs.get(place).into_iter().flatten() {
                if offered.len() >= 10 {
                    break;
                }
                if !already(crate::github::Kind::Pr, *num, &offered) {
                    push_offer(
                        &mut menu_items,
                        &mut offered,
                        crate::github::Kind::Pr,
                        *num,
                        format!("#{num}"),
                        title.clone(),
                    );
                }
            }
            for (num, title) in self.issues.get(place).into_iter().flatten() {
                if offered.len() >= 10 {
                    break;
                }
                if !already(crate::github::Kind::Issue, *num, &offered) {
                    let id_str = linear_team
                        .as_deref()
                        .map_or_else(|| format!("#{num}"), |t| format!("{t}-{num}"));
                    push_offer(
                        &mut menu_items,
                        &mut offered,
                        crate::github::Kind::Issue,
                        *num,
                        id_str,
                        title.clone(),
                    );
                }
            }
        }
        if !menu_items.is_empty() {
            menu_items.push(MenuItem::divider());
        }
        let (d_prs, d_issues, d_fetch) = (desk.clone(), desk.clone(), desk.clone());
        let fetch_place = repo_place.clone();
        menu_items.push(
            MenuItem::item(crate::tr("Pull requests"))
                .icon(CarbonIcon::PullRequest)
                .on_select(move |window, cx| {
                    d_prs.update(cx, |d, cx| {
                        d.open_forge(crate::github::Kind::Pr, window, cx);
                    });
                }),
        );
        menu_items.push(
            MenuItem::item(crate::tr("Issues"))
                .icon(CarbonIcon::CircleDash)
                .on_select(move |window, cx| {
                    d_issues.update(cx, |d, cx| {
                        d.open_forge(crate::github::Kind::Issue, window, cx);
                    });
                }),
        );

        let link_menu = DropdownMenu::new("det-link-btn")
            .kind(DropdownMenuKind::Ghost)
            .size(DropdownMenuSize::Sm)
            .label(crate::tr("Link"))
            .on_open_change(move |open, _, cx| {
                if open && let Some(place) = fetch_place.clone() {
                    d_fetch.update(cx, |d, cx| {
                        if (!d.is_read_only_host(place.host)
                            || d.settings_on(place.host).pr_sharing)
                            && !d.prs.contains_key(&place)
                        {
                            d.prs.insert(place.clone(), Vec::new());
                            let call = crate::proto::Call::ListPrs {
                                folder: place.folder.clone(),
                            };
                            d.call(place.host, call);
                        }
                        if d.forge.chosen.is_none()
                            && !d.forge.creating
                            && !d.forge.editing
                            && (d.forge.folder.as_ref() != Some(&place)
                                || d.forge.rows.list.is_none())
                        {
                            d.forge.folder = Some(place);
                            d.forge.every = None;
                            d.list_forge(cx);
                        }
                    });
                }
            })
            .items(menu_items);

        let guest = self.is_read_only_host(s.host);
        let count = s.meta.links.len();
        let mut sec = ThreadDetailsSection::new("det-linked", crate::tr(Detail::Linked.head()));
        if !guest {
            sec = sec.action(link_menu);
        }
        if count > 0 {
            sec = sec.count(count);
        } else {
            return sec.default_open(false).child(empty(crate::tr(
                "No pull requests or issues linked to this thread.",
            )));
        }

        let mut list = div().flex().flex_col();
        for (ix, link) in s.meta.links.iter().enumerate() {
            let (id_text, glyph) = match link.kind {
                crate::github::Kind::Pr => {
                    let state = s
                        .git
                        .pr
                        .as_ref()
                        .filter(|p| p.number == link.number)
                        .map_or(PullRequestState::Open, |p| {
                            if p.draft {
                                PullRequestState::Draft
                            } else if p.state == "merged" {
                                PullRequestState::Merged
                            } else if p.state == "closed" {
                                PullRequestState::Closed
                            } else {
                                PullRequestState::Open
                            }
                        });
                    (
                        format!("#{}", link.number),
                        PullRequestStateGlyph::new(state).into_any_element(),
                    )
                }
                crate::github::Kind::Issue => {
                    let issue_id = repo_place
                        .as_ref()
                        .and_then(|p| {
                            self.forge_items_of(crate::github::Kind::Issue, p)
                                .iter()
                                .find(|i| i.number == link.number)
                                .and_then(|i| i.key.clone())
                        })
                        .or_else(|| {
                            linear_team
                                .as_deref()
                                .map(|t| format!("{t}-{}", link.number))
                        })
                        .unwrap_or_else(|| format!("#{}", link.number));
                    (
                        issue_id,
                        IssueStateGlyph::new(IssueState::Open)
                            .interactive_progress(true)
                            .into_any_element(),
                    )
                }
            };
            let checks = s
                .git
                .pr
                .as_ref()
                .filter(|p| link.kind == crate::github::Kind::Pr && p.number == link.number)
                .and_then(|p| {
                    if p.failed > 0 {
                        Some(ChecksStatus::Failed)
                    } else if p.going > 0 {
                        Some(ChecksStatus::Running)
                    } else if p.passed > 0 {
                        Some(ChecksStatus::Passed)
                    } else {
                        None
                    }
                });
            let d_unlink = desk.clone();
            let gone = link.clone();
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_h(px(32.))
                    .pl(px(4.))
                    .when(ix > 0, |d| {
                        d.border_t_1()
                            .border_color(theme::role(ColorRole::BorderSubtle01))
                    })
                    .child(glyph)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w(px(0.))
                            .items_center()
                            .gap(px(4.))
                            .overflow_hidden()
                            .child(
                                ui::mono(faces, id_text.clone())
                                    .flex_none()
                                    .type_style(TypeStyle::Code01)
                                    .text_color(theme::role(ColorRole::TextSecondary)),
                            )
                            .child(ui::one_line(
                                ui::text(faces, link.title.clone())
                                    .type_style(TypeStyle::Body01)
                                    .text_color(theme::role(ColorRole::TextPrimary)),
                            )),
                    )
                    .children(checks.map(ChecksGlyph::new))
                    .when(!guest, |d| {
                        d.child(
                            Button::new(
                                SharedString::from(format!("det-unlink-{ix}")),
                                crate::tr_with("Unlink %{id}", &[("id", &id_text)]),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Unlink)
                            .icon_only(true)
                            .on_click(move |_, _, cx| {
                                let gone = gone.clone();
                                d_unlink.update(cx, |d, cx| {
                                    d.link(key, gone);
                                    cx.notify();
                                });
                            }),
                        )
                    }),
            );
        }
        sec.child(list)
    }

    /// Lineage section (`ThreadDetailsSection`), shown with no count while
    /// the thread has no kin.
    fn lineage(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> ThreadDetailsSection {
        let section = ThreadDetailsSection::new("det-lineage", crate::tr(Detail::Lineage.head()))
            .default_open(false);
        let id = s.meta.id.as_ref().map(|i| i.0.to_string());
        let mut kin: Vec<(SharedString, &Session)> = Vec::new();
        if let Some(o) = self.origin_of(s).and_then(|k| self.sessions.at(k)) {
            kin.push((crate::tr("Branched off"), o));
        }
        for o in &self.sessions.all {
            let word = if o.parent == Some(s.key) {
                crate::tr("Subagent")
            } else if o.beside.is_some_and(|(u, _)| u == s.key) {
                crate::tr("Side chat")
            } else if o.host == s.host
                && o.meta.agent == s.meta.agent
                && id.is_some()
                && o.meta.from == id
            {
                crate::tr("Branch")
            } else {
                continue;
            };
            kin.push((word, o));
        }
        if kin.is_empty() {
            return section.child(empty(crate::tr(
                "Branches, subagents and side chats of this thread.",
            )));
        }
        let count = kin.len();
        let mut list = div().flex().flex_col();
        for (word, o) in kin {
            let (key, side) = (o.key, o.beside.is_some_and(|(u, _)| u == s.key));
            list = list.child(
                frow()
                    .id(SharedString::from(format!("kin-{key}")))
                    .cursor_pointer()
                    .child(ui::mark(faces, &self.mark_of(&o.meta.agent), 14.))
                    .child(ui::one_line(ui::text(faces, o.meta.title.clone())).flex_1())
                    .child(fine(faces, word))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if side {
                            this.open_surface(Surface::Side(key), cx);
                        } else {
                            this.show(key, window, cx);
                        }
                    })),
            );
        }
        section.count(count).child(list)
    }

    /// Footer menu opening `Popup::Details`: Carbon's ghost `sm` `DropdownMenu`,
    /// "Choose what shows here" (`RightColumnStates`' `.det-foot`).
    fn details_chooser(&self, cx: &mut Context<Self>) -> DropdownMenu {
        let desk = cx.entity();
        let details_locked = self.setting_locked_on(crate::hub::Host::HERE, &["hidden_details"]);
        let mut items: Vec<MenuItem> = Vec::new();
        for d in Detail::ALL {
            let on = !self.settings.hidden_details.contains(&d);
            let desk = desk.clone();
            let mut item = MenuItem::item(crate::tr(d.head()))
                .disabled(details_locked)
                .on_select(move |_, cx| {
                    desk.update(cx, |this, cx| {
                        if this.setting_locked_on(crate::hub::Host::HERE, &["hidden_details"]) {
                            return;
                        }
                        let hidden = &mut this.settings.hidden_details;
                        if on {
                            hidden.push(d);
                        } else {
                            hidden.retain(|h| *h != d);
                        }
                        this.save_settings();
                        cx.notify();
                    });
                });
            if on {
                item = item.icon(CarbonIcon::Checkmark);
            }
            items.push(item);
        }
        let d_all = desk.clone();
        items.push(MenuItem::divider());
        items.push(
            MenuItem::item(crate::tr("Show them all"))
                .disabled(details_locked)
                .on_select(move |_, cx| {
                    d_all.update(cx, |this, cx| {
                        if this.setting_locked_on(crate::hub::Host::HERE, &["hidden_details"]) {
                            return;
                        }
                        this.settings.hidden_details.clear();
                        this.save_settings();
                        cx.notify();
                    });
                }),
        );
        DropdownMenu::new("details-rows")
            .kind(DropdownMenuKind::Ghost)
            .size(DropdownMenuSize::Sm)
            .label(crate::tr("Choose what shows here"))
            .open(self.popup == crate::desk::Popup::Details)
            .on_open_change(move |open, _, cx| {
                desk.update(cx, |this, cx| {
                    this.popup = if open {
                        crate::desk::Popup::Details
                    } else {
                        crate::desk::Popup::Closed
                    };
                    cx.notify();
                });
            })
            .items(items)
    }

    /// Background subagents (`ThreadDetailsSection`).
    fn background(
        &self,
        faces: &Faces,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> ThreadDetailsSection {
        let family = s.parent.unwrap_or(s.key);
        let kids: Vec<&Session> = self
            .sessions
            .all
            .iter()
            .filter(|c| c.parent == Some(family))
            .collect();
        if kids.is_empty() {
            return ThreadDetailsSection::new(
                "det-background",
                crate::tr(Detail::Background.head()),
            )
            .default_open(false)
            .child(empty(crate::tr("Subagents the thread spawns run here.")));
        }
        let live = |c: &Session| c.sub.working() || c.sub.needs_you;
        let going = kids.iter().filter(|c| live(c)).count();
        let over = kids.len() - going;
        let total = kids.len();
        let fold = format!("background-{family}");
        let open = self.expanded.contains(&fold);
        let row_of = |id: SharedString| {
            frow()
                .id(id)
                .px(px(6.))
                .mx(px(-6.))
                .hover(|st| st.bg(theme::role(ColorRole::LayerHover01)))
        };
        let sub_texts = SubagentTexts {
            open: crate::tr("Open chat"),
            stop: crate::tr("Stop it"),
            label: Rc::new(|st| {
                crate::tr(match st {
                    SubagentStatus::Running => "Running",
                    SubagentStatus::Queued => "Queued",
                    SubagentStatus::Waiting => "Needs you",
                    SubagentStatus::Idle => "Idle",
                    SubagentStatus::Completed => "Done",
                    SubagentStatus::Failed => "Failed",
                    SubagentStatus::Stopped => "Stopped",
                })
            }),
        };
        let sub_row = |c: &Session, cx: &mut Context<Self>| {
            let key = c.key;
            let desk = cx.entity();
            let d_stop = desk.clone();
            let mark = ui::mark(crate::fonts::faces(cx), &self.mark_of(&c.meta.agent), 16.);
            let mut row = SubagentRow::new(
                SharedString::from(format!("bg-sub-{key}")),
                self.name_of(&c.meta.agent),
                c.meta.title.clone(),
            )
            .mark(mark)
            .status(crate::thread::subagent::status(c))
            .texts(sub_texts.clone())
            .on_open(move |window, cx| {
                desk.update(cx, |this, cx| this.show(key, window, cx));
            });
            if let Some(took) = c.sub.took() {
                row = row.elapsed(took.as_secs());
            }
            if !self.is_read_only_host(s.host) && c.sub.working() && c.sub.stoppable {
                row = row.on_stop(move |_, cx| {
                    d_stop.update(cx, |this, cx| this.stop_sub(key, cx));
                });
            }
            row
        };
        let mut list = div().flex().flex_col();
        for c in kids.iter().filter(|c| c.sub.needs_you) {
            list = list.child(sub_row(c, cx));
        }
        for c in kids.iter().filter(|c| c.sub.working() && !c.sub.needs_you) {
            list = list.child(sub_row(c, cx));
        }
        if over > 0 {
            let toggle = fold.clone();
            list = list.child(
                row_of(SharedString::from(format!("bg-over-{family}")))
                    .cursor_pointer()
                    .child(
                        Icon::carbon(if open {
                            CarbonIcon::ChevronDown
                        } else {
                            CarbonIcon::ChevronRight
                        })
                        .size_length(px(12.))
                        .color(theme::role(ColorRole::IconSecondary)),
                    )
                    .child(fine(
                        faces,
                        crate::tr_with("%{n} finished", &[("n", &over)]),
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.expanded.remove(&toggle) {
                            this.expanded.insert(toggle.clone());
                        }
                        cx.notify();
                    })),
            );
            if open {
                for c in kids.iter().filter(|c| !live(c)) {
                    list = list.child(sub_row(c, cx));
                }
            }
        }
        ThreadDetailsSection::new("det-background", crate::tr(Detail::Background.head()))
            .count(if going > 0 { going } else { total })
            .default_open(going > 0)
            .child(list)
    }

    fn plan(s: &Session) -> ThreadDetailsSection {
        let Some(plan) = s.plan.as_ref().filter(|p| !p.entries.is_empty()) else {
            return ThreadDetailsSection::new("det-plan", crate::tr(Detail::Plan.head()))
                .default_open(false)
                .child(empty(crate::tr("Shown when the agent makes one.")));
        };
        let items: Vec<PlanItem> = plan
            .entries
            .iter()
            .map(|e| {
                let status = match e.status {
                    PlanEntryStatus::Completed => PlanStatus::Done,
                    PlanEntryStatus::InProgress => PlanStatus::InProgress,
                    _ => PlanStatus::Pending,
                };
                PlanItem::new(e.content.clone(), status)
            })
            .collect();
        let count = items.len();
        let texts = PlanChecklistTexts {
            progress: Rc::new(|done, all| {
                crate::tr_with("%{done} of %{all} done", &[("done", &done), ("all", &all)])
            }),
            state: Rc::new(|s| {
                let label = match s {
                    PlanStatus::InProgress => crate::tr("In progress"),
                    PlanStatus::Done => crate::tr("Done"),
                    PlanStatus::Pending => crate::tr("Pending"),
                    PlanStatus::NeedsYou => crate::tr("Needs you"),
                    PlanStatus::Skipped => crate::tr("Skipped"),
                };
                format!(" ({label})").into()
            }),
        };
        ThreadDetailsSection::new("det-plan", crate::tr(Detail::Plan.head()))
            .count(count)
            .default_open(false)
            .child(
                PlanChecklist::new(
                    SharedString::from(format!("det-plan-list-{}", s.key)),
                    crate::tr(Detail::Plan.head()),
                )
                .items(items)
                .texts(texts),
            )
    }

    /// Dev servers in `Details` (`ThreadDetailsSection`).
    fn servers(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> ThreadDetailsSection {
        let found: Vec<(u64, String)> = self
            .drawer
            .terminals
            .iter()
            .filter(|t| t.session == s.key && t.ended.is_none())
            .filter_map(|t| crate::desk::runs::address(&t.text()).map(|a| (t.id, a)))
            .collect();
        if found.is_empty() {
            return ThreadDetailsSection::new("det-servers", crate::tr(Detail::Servers.head()))
                .default_open(false)
                .child(empty(crate::tr(
                    "Dev servers started in this thread's terminals appear here.",
                )));
        }
        let count = found.len();
        let host = s.host;
        let guest = self.is_read_only_host(host);
        let desk = cx.entity();
        let mut list = div().flex().flex_col();
        for (n, (id, address)) in found.into_iter().enumerate() {
            let open = address.clone();
            let (d_open, d_stop) = (desk.clone(), desk.clone());
            list = list.child(
                frow()
                    .child(ui::dot(theme::role(ColorRole::SupportSuccess)))
                    .child(ui::one_line(fine_mono(faces, address)).flex_1())
                    .child(
                        Button::new(
                            SharedString::from(format!("serve-open-{n}")),
                            crate::tr("Open"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            let open = open.clone();
                            d_open.update(cx, |this, cx| {
                                let to = this.pages_to();
                                this.open_address(host, open, to, cx);
                            });
                        }),
                    )
                    .when(!guest, |d| {
                        d.child(
                            Button::new(
                                SharedString::from(format!("serve-stop-{n}")),
                                crate::tr("Stop"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                d_stop.update(cx, |this, cx| this.close_terminal(id, cx));
                            }),
                        )
                    }),
            );
        }
        ThreadDetailsSection::new("det-servers", crate::tr(Detail::Servers.head()))
            .count(count)
            .default_open(false)
            .child(list)
    }

    fn commands(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> ThreadDetailsSection {
        let guest = self.is_read_only_host(s.host);
        let commands: Vec<_> = s.commands().collect();
        if commands.is_empty() {
            return ThreadDetailsSection::new("det-terminals", crate::tr(Detail::Terminals.head()))
                .default_open(false)
                .child(empty(crate::tr("Commands the agent runs, live.")));
        }
        let running = commands
            .iter()
            .filter(|t| {
                matches!(
                    t.call.status,
                    ToolCallStatus::Pending | ToolCallStatus::InProgress
                )
            })
            .count();
        let mut list = div().flex().flex_col();
        for t in commands.iter().rev().take(6) {
            let live = matches!(
                t.call.status,
                ToolCallStatus::Pending | ToolCallStatus::InProgress
            );
            let failed = t.call.status == ToolCallStatus::Failed;
            let dot = if live {
                ui::live_dot().into_any_element()
            } else {
                ui::dot(if failed {
                    theme::role(ColorRole::SupportError)
                } else {
                    theme::role(ColorRole::SupportSuccess)
                })
                .into_any_element()
            };
            let time = if live {
                fine(faces, t.running().map(when::took).unwrap_or_default())
                    .text_color(theme::role(ColorRole::LinkPrimary))
            } else if failed {
                fine(faces, crate::tr("failed")).text_color(theme::role(ColorRole::SupportError))
            } else {
                fine(faces, t.took_said().map(when::took).unwrap_or_default())
            };
            let text = t.command_line();
            let group = SharedString::from(format!("ran-{}", t.call.tool_call_id.0));
            let again = text.clone();
            list = list.child(
                frow()
                    .id(group.clone())
                    .group(group.clone())
                    .child(dot)
                    .child(div().flex_1().min_w(px(0.)).child(thread::command(
                        faces,
                        &text,
                        crate::style::CAPTION,
                    )))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .child(time.when(!live && !guest, |d| {
                                d.group_hover(group.clone(), gpui::Styled::invisible)
                            }))
                            .when(!live && !guest, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .right(px(-4.))
                                        .invisible()
                                        .group_hover(group, gpui::Styled::visible)
                                        .child(
                                            Button::new(
                                                SharedString::from(format!(
                                                    "rerun-{}",
                                                    t.call.tool_call_id.0
                                                )),
                                                crate::tr("Run it in a terminal of yours"),
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ButtonSize::Sm)
                                            .icon(CarbonIcon::Play)
                                            .icon_only(true)
                                            .on_click(
                                                cx.listener(move |this, _, window, cx| {
                                                    this.open_terminal(Some(&again), window, cx);
                                                }),
                                            ),
                                        ),
                                )
                            }),
                    ),
            );
            if live
                && let Some(out) = t.call.content.iter().find_map(|c| match c {
                    ToolCallContent::Content(x) => Some(crate::session::text_of(&x.content)),
                    _ => None,
                })
            {
                let tail: Vec<&str> = out.lines().rev().take(3).collect();
                let tail: Vec<&str> = tail.into_iter().rev().collect();
                list = list.child(
                    thread::well(faces)
                        .px(px(10.))
                        .py(px(8.))
                        .text_size(px(crate::style::CAPTION))
                        .line_height(px(17.))
                        .child(tail.join("\n")),
                );
            }
        }
        ThreadDetailsSection::new("det-terminals", crate::tr(Detail::Terminals.head()))
            .count(commands.len())
            .default_open(running > 0)
            .child(list)
    }

    /// `Context` section: `ContextMeter` + `.dt` definition list (`Agent`, `Mode`,
    /// `Folder`, `Worktree`, `Began`, `Used`).
    fn context(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> ThreadDetailsSection {
        if !self.used.contains_key(&s.key)
            && let Some(id) = &s.meta.id
            && self.review.used_asked.borrow_mut().insert(s.key)
        {
            self.call(
                s.host,
                Call::Used {
                    records: vec![(s.key, s.meta.agent.clone(), id.clone())],
                },
            );
        }
        let agent_short = self.name_of(&s.meta.agent);
        let model_opt = Self::option_name(s, &SessionConfigOptionCategory::Model);
        let effort_opt = Self::option_name(s, &SessionConfigOptionCategory::ThoughtLevel);
        let meter = s.usage.as_ref().filter(|u| u.size > 0).map(|u| {
            let pct = meter_percent(u.used, u.size);
            let name = model_opt.as_deref().unwrap_or(&agent_short);
            let label = crate::tr_with(
                "%{model} \u{00b7} %{pct}% of its window",
                &[("model", &name), ("pct", &pct)],
            );
            ContextMeter::new(u.used, u.size)
                .label(label)
                .tokens_label(crate::tr("tokens"))
        });

        let mut agent_desc = agent_short.clone();
        if let Some(m) = &model_opt {
            agent_desc = format!("{agent_desc} \u{00b7} {m}");
        }
        if let Some(e) = &effort_opt {
            let eff = crate::tr_with("effort %{level}", &[("level", e)]);
            agent_desc = format!("{agent_desc} \u{00b7} {eff}");
        }

        // `.dt { gap: 6px 12px; padding: 4px 8px 8px }`.
        let mut dl = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(8.))
            .pt(px(4.))
            .pb(px(8.))
            .child(dt_row(
                faces,
                crate::tr("Agent"),
                ui::text(faces, agent_desc).type_style(TypeStyle::Label01),
            ));

        if let Some(mode) = Desk::mode_name(s) {
            let said = crate::tr_with(
                "%{mode}, as %{name} lists it",
                &[("mode", &mode), ("name", &agent_short)],
            );
            dl = dl.child(dt_row(
                faces,
                crate::tr("Mode"),
                ui::text(faces, said).type_style(TypeStyle::Label01),
            ));
        }

        dl = dl.child(dt_row(
            faces,
            crate::tr("Folder"),
            ui::mono(faces, Desk::shown(&s.meta.folder)).type_style(TypeStyle::Code01),
        ));
        for folder in &s.meta.also {
            dl = dl.child(dt_row(
                faces,
                crate::tr("And in"),
                ui::mono(faces, Desk::shown(folder)).type_style(TypeStyle::Code01),
            ));
        }

        if let Some(wt) = &s.meta.worktree {
            let removable = !self.is_read_only_host(s.host)
                && !matches!(s.state, State::Working | State::Opening);
            let wt_for_click = wt.clone();
            let desk = cx.entity();
            let base = s
                .git
                .compare_to
                .as_deref()
                .or_else(|| s.git.pr.as_ref().map(|p| p.base.as_str()))
                .filter(|b| !b.is_empty());
            let wt_text = match base {
                Some(b) => crate::tr_with(
                    "%{branch} from %{base}",
                    &[("branch", &wt.branch), ("base", &b)],
                ),
                None => wt.branch.clone().into(),
            };
            dl = dl.child(dt_row(
                faces,
                crate::tr("Worktree"),
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .font_family(faces.mono.clone())
                            .type_style(TypeStyle::Code01)
                            .child(
                                Truncate::new("det-wt-name", wt_text.to_string())
                                    .mode(TruncateMode::Middle),
                            ),
                    )
                    .when(removable, |d| {
                        d.child(
                            Button::new("remove-worktree", crate::tr("Remove"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, _, cx| {
                                    let wt = wt_for_click.clone();
                                    desk.update(cx, |this, cx| {
                                        this.git_action(
                                            crate::repo::GitAction::RemoveWorktree {
                                                worktree: wt,
                                                force: false,
                                            },
                                            cx,
                                        );
                                    });
                                }),
                        )
                    }),
            ));
        }

        let twelve = self.settings.twelve;
        let now = std::time::SystemTime::now();
        let day = when::start_of_day(now);
        let began = if s.meta.begun >= day {
            crate::tr_with(
                "Today %{time}",
                &[("time", &when::clock(s.meta.begun, twelve))],
            )
        } else {
            when::said_at(s.meta.begun, now, twelve).into()
        };
        let begun_text = match self.server_chip(s.host) {
            Some(srv) => crate::tr_with(
                "%{when} \u{00b7} on %{server}",
                &[("when", &began), ("server", &srv)],
            ),
            None => began,
        };
        dl = dl.child(dt_row(
            faces,
            crate::tr("Began"),
            ui::text(faces, begun_text).type_style(TypeStyle::Label01),
        ));

        if let Some(used_rows) = self.used.get(&s.key) {
            let (mut in_tok, mut out_tok, mut cost) = (0u64, 0u64, None::<(f64, String)>);
            for u in used_rows {
                match &u.what {
                    Use::Tokens(t) => {
                        in_tok += t.usage.input_tokens;
                        out_tok += t.usage.output_tokens;
                    }
                    Use::Cost { amount, currency } => {
                        cost = Some((*amount, currency.clone()));
                    }
                    Use::Limit(_) | Use::Turn | Use::LimitPaused => {}
                }
            }
            if in_tok > 0 || out_tok > 0 {
                let (in_k, out_k) = ((in_tok + 500) / 1000, (out_tok + 500) / 1000);
                let said = match cost {
                    Some((amt, cur)) if cur == "USD" || cur == "$" => crate::tr_with(
                        "%{in_k}k tokens in \u{00b7} %{out_k}k out \u{00b7} %{cost}, as %{name} reports it",
                        &[
                            ("in_k", &in_k),
                            ("out_k", &out_k),
                            ("cost", &format!("${amt:.2}")),
                            ("name", &agent_short),
                        ],
                    ),
                    _ => crate::tr_with(
                        "%{in_k}k tokens in \u{00b7} %{out_k}k out, as %{name} reports it",
                        &[("in_k", &in_k), ("out_k", &out_k), ("name", &agent_short)],
                    ),
                };
                dl = dl.child(dt_row(
                    faces,
                    crate::tr("Used"),
                    ui::text(faces, said).type_style(TypeStyle::Label01),
                ));
            }
        }

        ThreadDetailsSection::new("det-context", crate::tr(Detail::Context.head()))
            .children(meter)
            .child(dl)
    }
}
