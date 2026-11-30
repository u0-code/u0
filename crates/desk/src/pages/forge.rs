//! The PRs and Issues pages drawn, as their boards set them: the page's
//! title, its search and filters, and the list in sections (pull requests
//! by your part in them, issues by project); an issue read beside the
//! list.

use gpui::component::{menu::ContextMenuExt as _, scroll::ScrollableElement as _};
use gpui::{AnyElement, Context, Div, Hsla, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        AlertDialog, FieldSize, Input, Textarea,
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle},
        menu::MenuItem,
        typography::Inline,
    },
    prelude::*,
    t3::{
        review::{
            ChecksStatus, IssueRow, IssueState, Label, Priority, PullRequestRow, PullRequestState,
            ReviewDecision,
        },
        shell::{ListFilter, ListToolbar},
    },
    theme::LayerLevel,
};

mod issue;
mod menus;

use crate::{
    desk::{Desk, Place, forge::Sort},
    fonts::Faces,
    github::{Act, Item, Kind},
    theme,
    ui::{self, Weight},
    when,
};

fn when_of(text: &str) -> String {
    when::parse(text).map_or_else(String::new, |t| when::ago(t, std::time::SystemTime::now()))
}

/// A state as the filter says it, in sentence case as its neighbours.
pub fn state_word(state: &str) -> &'static str {
    match state {
        "open" => "Open",
        "closed" => "Closed",
        "merged" => "Merged",
        _ => "All",
    }
}

/// A pull request's state, as u0ui draws it.
pub fn pr_state(item: &Item) -> PullRequestState {
    match (item.state.as_str(), item.draft) {
        (_, true) => PullRequestState::Draft,
        ("merged", _) => PullRequestState::Merged,
        ("closed", _) => PullRequestState::Closed,
        _ => PullRequestState::Open,
    }
}

/// How its checks stand, from those passed, failed and still going: none
/// where it has none.
pub fn checks_of((passed, failed, going): (usize, usize, usize)) -> Option<ChecksStatus> {
    match () {
        () if failed > 0 => Some(ChecksStatus::Failed),
        () if going > 0 => Some(ChecksStatus::Running),
        () if passed > 0 => Some(ChecksStatus::Passed),
        () => None,
    }
}

/// A review's word, as the forge says it (`approved`, `changes
/// requested`, `review required`), as u0ui draws it.
pub fn decision(review: &str) -> Option<ReviewDecision> {
    match review {
        "approved" => Some(ReviewDecision::Approved),
        "changes requested" => Some(ReviewDecision::Changes),
        "review required" | "awaiting" | "pending" => Some(ReviewDecision::Awaiting),
        _ => None,
    }
}

/// Its labels in their colours (`#rrggbb`), the muted icon colour for one
/// the forge gives none.
pub fn labels_of(item: &Item) -> Vec<Label> {
    let coloured = |name: &String| {
        (item.label_colors.iter())
            .find(|(n, _)| n == name)
            .and_then(|(_, c)| u32::from_str_radix(c.trim_start_matches('#'), 16).ok())
            .map_or_else(
                || theme::role(ColorRole::IconSecondary),
                |c| Hsla::from(gpui::rgb(c)),
            )
    };
    (item.labels.iter())
        .map(|name| Label::new(name.clone(), coloured(name)))
        .collect()
}

/// An issue's state as u0ui draws it, from the forge's (`open`, `done`)
/// or Linear's (`progress`, `backlog`, `cancelled`) word.
pub fn issue_state(item: &Item) -> IssueState {
    match item.issue_state.as_deref() {
        Some("progress") => IssueState::Progress,
        Some("done") => IssueState::Done,
        Some("cancelled") => IssueState::Cancelled,
        Some("backlog") => IssueState::Backlog,
        _ if item.state == "closed" => IssueState::Done,
        _ => IssueState::Open,
    }
}

/// Linear's priority (1 urgent to 4 low; none 0).
pub fn priority_of(item: &Item) -> Option<Priority> {
    match item.priority? {
        1 => Some(Priority::Urgent),
        2 => Some(Priority::High),
        3 => Some(Priority::Medium),
        4 => Some(Priority::Low),
        _ => None,
    }
}

/// How the list is cut into sections: pull requests waiting on your
/// review, yours waiting, ready to merge, and drafts or dependency bots.
pub fn pr_section(item: &Item) -> usize {
    let author = item.author.to_ascii_lowercase();
    let bot = author == "dependabot"
        || author.starts_with("dependabot[")
        || author == "renovate"
        || author.starts_with("renovate[");
    if item.draft || bot {
        return 3;
    }
    if item.viewer_requested && item.state == "open" {
        return 0;
    }
    let ready = checks_of(item.checks) == Some(ChecksStatus::Passed)
        && decision(&item.review) == Some(ReviewDecision::Approved);
    if item.viewer_authored && !ready { 1 } else { 2 }
}

/// A filter, set to `value` where it has one.
fn valued(filter: ListFilter, value: Option<SharedString>) -> ListFilter {
    match value {
        Some(v) => filter.value(v),
        None => filter,
    }
}

/// Split `text` into `Inline::Text` and `Inline::Code` runs around `gh` CLI commands.
fn gh_install_inlines(text: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut rest = text;
    for cmd in ["brew install gh", "gh auth login"] {
        if let Some((before, after)) = rest.split_once(cmd) {
            if !before.is_empty() {
                out.push(Inline::Text(SharedString::from(before.to_owned())));
            }
            out.push(Inline::Code(SharedString::from(cmd)));
            rest = after;
        }
    }
    if !rest.is_empty() {
        out.push(Inline::Text(SharedString::from(rest.to_owned())));
    }
    out
}

/// The sections' names, in order.
const PR_SECTIONS: [&str; 4] = [
    "Needs your review",
    "Yours · waiting",
    "Ready to merge",
    "Draft & dependencies",
];

impl Desk {
    /// The top bar over a page of them: the repositories read and when,
    /// or, over a pull request read, the way back to the list and to it on
    /// its host.
    pub(crate) fn forge_topbar(&self, left: Div, right: Div, cx: &mut Context<Self>) -> (Div, Div) {
        let f = &self.forge;
        if f.kind == Kind::Pr && f.chosen.is_some() {
            return self.pr_topbar(left, right, cx);
        }
        let mut names: Vec<String> = match &f.every {
            Some(every) => every
                .iter()
                .map(|(p, _)| self.forge_repo_label(p))
                .collect(),
            None => f.folder.iter().map(|p| self.forge_repo_label(p)).collect(),
        };
        if let Some(when) = f.listed_at {
            let ago = when::ago(when, std::time::SystemTime::now());
            names.push(if ago == "now" {
                crate::tr("synced just now").to_string()
            } else {
                crate::tr_with("synced %{when} ago", &[("when", &ago)]).to_string()
            });
        }
        let line = div()
            .type_style(TypeStyle::BodyCompact01)
            .text_color(theme::role(ColorRole::TextSecondary))
            .child(ui::one_line(div().child(names.join(" · "))));
        (left.child(line), right)
    }

    pub(crate) fn forge_page(&self, faces: &Faces, cx: &mut Context<Self>) -> Div {
        let f = &self.forge;
        if f.kind == Kind::Pr && f.chosen.is_some() {
            return self.pr_page(faces, cx);
        }
        let list = div()
            .id("forge-page")
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_y_scrollbar()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(px(1040.))
                    .px(px(40.))
                    .pt(px(28.))
                    .pb(px(32.))
                    .child(self.forge_head())
                    .child(div().mt(px(20.)).child(self.forge_toolbar(cx)))
                    .child(self.forge_list(faces, cx)),
            );
        let side = (f.kind == Kind::Issue && (f.chosen.is_some() || f.creating)).then(|| {
            div()
                .w(px(400.))
                .flex_none()
                .h_full()
                .flex()
                .flex_col()
                .border_l_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .bg(theme::role(ColorRole::Layer01))
                .child(if f.creating {
                    self.forge_form(faces, &crate::tr("New issue"), crate::tr("Create"), cx)
                } else {
                    self.issue_aside(faces, cx)
                })
        });
        let close_open = f.confirm_close_issue.is_some();
        let (close_key, close_desc) = f
            .confirm_close_issue
            .as_ref()
            .map_or_else(Default::default, |(_, _, k, t)| (k.clone(), t.clone()));
        let (d_close_open, d_close_act) = (cx.entity(), cx.entity());
        let close_alert = AlertDialog::new("issue-close-alert")
            .close_label(crate::tr("Close"))
            .open(close_open)
            .on_open_change(move |open, _, cx| {
                if !open {
                    d_close_open.update(cx, |this, cx| {
                        this.forge.confirm_close_issue = None;
                        cx.notify();
                    });
                }
            })
            .title(crate::tr_with("Close %{key}?", &[("key", &close_key)]))
            .description(close_desc)
            .cancel_text(crate::tr("Cancel"))
            .action_text(crate::tr("Close issue"))
            .on_action(move |_, cx| {
                d_close_act.update(cx, |this, cx| {
                    if let Some((place, n, _, _)) = this.forge.confirm_close_issue.take() {
                        this.act_on_in(place, n, Act::Close, cx);
                    }
                    cx.notify();
                });
            });
        div()
            .flex()
            .flex_1()
            .min_h(px(0.))
            .child(close_alert)
            .child(list)
            .children(side)
    }

    /// The page's title and what it lists, frameless per `.r2-page`.
    fn forge_head(&self) -> Div {
        let (title, desc) = match self.forge.kind {
            Kind::Pr => (
                "Pull requests",
                "Open across your projects, with their checks and reviews.",
            ),
            Kind::Issue => (
                "Issues",
                "From your projects’ trackers — GitHub, GitLab and Linear — alongside the threads working on them.",
            ),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .type_style(TypeStyle::Heading04)
                    .text_color(theme::role(ColorRole::TextPrimary))
                    .child(crate::tr(title)),
            )
            .child(
                div()
                    .type_style(TypeStyle::Body01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(crate::tr(desc)),
            )
    }

    /// The host the page's project keeps them on, by what was listed.
    fn forge_host(&self) -> Option<crate::forge::Host> {
        let url = (self.forge.rows.items().first()).map(|i| i.url.as_str());
        url.and_then(crate::forge::Host::of_url)
    }

    /// The search, the filters (its state, project, your part, a label;
    /// for issues where they are kept), the order and the views saved.
    fn forge_toolbar(&self, cx: &mut Context<Self>) -> ListToolbar {
        let f = &self.forge;
        let desk = cx.entity();
        let pick = |go: fn(&mut Desk, usize, &mut gpui::Window, &mut Context<Desk>)| {
            let desk = desk.clone();
            move |n: usize, window: &mut gpui::Window, cx: &mut gpui::App| {
                desk.update(cx, |d, cx| go(d, n, window, cx));
            }
        };
        let radio = |name: &str, options: Vec<SharedString>, at: usize| {
            MenuItem::radio_group(crate::tr(name), options).selected_item(Some(at))
        };
        // Its state.
        let states: &[&'static str] = match f.kind {
            Kind::Pr => &["open", "closed", "merged", "all"],
            Kind::Issue => &["open", "closed", "all"],
        };
        let at = states.iter().position(|s| *s == f.state).unwrap_or(0);
        let state = ListFilter::new(crate::tr("State"))
            .value(crate::tr(state_word(f.state)))
            .menu([radio(
                "State",
                states.iter().map(|s| crate::tr(state_word(s))).collect(),
                at,
            )
            .on_select_item(pick(|d, n, _, cx| {
                let states: &[&'static str] = match d.forge.kind {
                    Kind::Pr => &["open", "closed", "merged", "all"],
                    Kind::Issue => &["open", "closed", "all"],
                };
                d.forge.state = states[n];
                d.list_forge(cx);
            }))]);
        // Your part in them: a pull request opened by you or a loaded author,
        // or an issue assigned to you.
        let yours = match f.kind {
            Kind::Pr => {
                let mut authors: Vec<String> = f
                    .rows
                    .items()
                    .iter()
                    .map(|i| i.author.clone())
                    .filter(|a| !a.is_empty())
                    .chain(f.author.clone())
                    .collect();
                authors.sort();
                authors.dedup();
                let selected_ix = if let Some(sel) = &f.author {
                    authors.iter().position(|a| a == sel).map_or(0, |n| n + 2)
                } else {
                    usize::from(f.part == 1)
                };
                let value = if let Some(sel) = &f.author {
                    Some(SharedString::from(sel.clone()))
                } else if f.part == 1 {
                    Some(crate::tr("You"))
                } else {
                    None
                };
                let opts: Vec<SharedString> = [crate::tr("Anyone"), crate::tr("You")]
                    .into_iter()
                    .chain(authors.iter().cloned().map(SharedString::from))
                    .collect();
                let d_auth = desk.clone();
                valued(ListFilter::new(crate::tr("Author")), value).menu([radio(
                    "Author",
                    opts,
                    selected_ix,
                )
                .on_select_item(move |n, _, cx| {
                    let chosen_auth = n.checked_sub(2).and_then(|ix| authors.get(ix).cloned());
                    d_auth.update(cx, |d, cx| {
                        d.forge.part = usize::from(n == 1);
                        d.forge.author = chosen_auth;
                        d.list_forge(cx);
                    });
                })])
            }
            Kind::Issue => valued(
                ListFilter::new(crate::tr("Assignee")),
                (f.part == 2).then(|| crate::tr("Me")),
            )
            .menu([radio(
                "Assignee",
                vec![crate::tr("Anyone"), crate::tr("Me")],
                usize::from(f.part == 2),
            )
            .on_select_item(pick(|d, n, _, cx| {
                d.forge.part = if n == 0 { 0 } else { 2 };
                d.list_forge(cx);
            }))]),
        };
        let toolbar = ListToolbar::new("forge-bar")
            .nowrap_filters(true)
            .search_state(f.search.clone())
            .search_width(if f.kind == Kind::Pr { 240. } else { 160. })
            .placeholder(crate::tr(match f.kind {
                Kind::Pr => "Filter pull requests",
                Kind::Issue => "Search",
            }))
            .filter(state);
        let readonly = f
            .folder
            .as_ref()
            .is_some_and(|p| self.is_read_only_host(p.host));
        let can_bind_linear = !readonly
            && f.every.is_none()
            && f.folder
                .as_ref()
                .is_some_and(|p| !self.setting_locked_on(p.host, &["prefs"]));
        let toolbar = match f.kind {
            Kind::Pr => toolbar
                .filter(self.forge_repository_filter(cx))
                .filter(yours)
                .filter(self.forge_label_filter(cx)),
            Kind::Issue => toolbar
                .filter(self.forge_repository_filter(cx))
                .filter(yours)
                .when(can_bind_linear, |t| t.filter(self.forge_tracker_filter(cx))),
        };
        self.forge_views_of(toolbar, cx).when(
            f.kind == Kind::Issue && f.binding && can_bind_linear,
            |t| {
                t.action(
                    div().w(px(200.)).child(
                        Input::new("forge-linear-team", &f.team)
                            .placeholder(crate::tr("A Linear team's key, such as ENG"))
                            .size(FieldSize::Sm)
                            .layer(LayerLevel::One),
                    ),
                )
            },
        )
    }

    /// Which project's: every one's, or one repository's.
    fn forge_repository_filter(&self, cx: &mut Context<Self>) -> ListFilter {
        let f = &self.forge;
        let places = self.forge_places_for(f.kind);
        let at = match (&f.every, &f.folder) {
            (Some(_), _) | (_, None) => 0,
            (None, Some(p)) => places.iter().position(|q| q == p).map_or(0, |n| n + 1),
        };
        let names: Vec<SharedString> = std::iter::once(crate::tr("All projects"))
            .chain(places.iter().map(|p| self.forge_name(p).into()))
            .collect();
        let desk = cx.entity();
        let value = (at > 0).then(|| self.forge_name(&places[at - 1]).into());
        valued(ListFilter::new(crate::tr("Repository")), value).menu([MenuItem::radio_group(
            crate::tr("Repository"),
            names,
        )
        .selected_item(Some(at))
        .on_select_item(move |n, window, cx| {
            let place = places.get(n.wrapping_sub(1)).cloned();
            desk.update(cx, |d, cx| d.list_projects(n == 0, place, window, cx));
        })])
    }

    /// The label they carry: one of those of the pull requests listed.
    fn forge_label_filter(&self, cx: &mut Context<Self>) -> ListFilter {
        let f = &self.forge;
        let mut labels: Vec<String> = (f.rows.items().iter())
            .flat_map(|i| i.labels.iter().cloned())
            .chain(f.label.clone())
            .collect();
        labels.sort();
        labels.dedup();
        let at = (f.label.as_ref()).and_then(|l| labels.iter().position(|x| x == l));
        let names: Vec<SharedString> = std::iter::once(crate::tr("Any"))
            .chain(labels.iter().map(|l| SharedString::from(l.clone())))
            .collect();
        let desk = cx.entity();
        valued(
            ListFilter::new(crate::tr("Label")),
            f.label.clone().map(Into::into),
        )
        .menu([MenuItem::radio_group(crate::tr("Label"), names)
            .selected_item(Some(at.map_or(0, |n| n + 1)))
            .on_select_item(move |n, _, cx| {
                let label = labels.get(n.wrapping_sub(1)).cloned();
                desk.update(cx, |d, cx| {
                    d.forge.label = label;
                    d.list_forge(cx);
                });
            })])
    }

    /// Where the project's issues are kept: its host's, or a Linear
    /// team's, bound by its key.
    fn forge_tracker_filter(&self, cx: &mut Context<Self>) -> ListFilter {
        let f = &self.forge;
        let team = (f.folder.as_ref()).and_then(|p| self.prefs(p).linear);
        let host = (self
            .forge_host()
            .filter(|h| *h != crate::forge::Host::Linear))
        .map_or_else(|| crate::tr("Its host"), |h| h.name().into());
        let linear = team.as_ref().map_or_else(
            || crate::tr("A Linear team…"),
            |t| crate::tr_with("Linear · %{team}", &[("team", t)]),
        );
        let value = team.as_ref().map(|_| linear.clone()).or_else(|| {
            self.forge_host()
                .filter(|h| *h != crate::forge::Host::GitHub)
                .map(|h| h.name().into())
        });
        let desk = cx.entity();
        valued(
            ListFilter::new(crate::tr("Tracker")),
            f.every.is_none().then_some(value).flatten(),
        )
        .menu([MenuItem::radio_group(crate::tr("Tracker"), [host, linear])
            .selected_item(Some(usize::from(team.is_some())))
            .on_select_item(move |n, window, cx| {
                desk.update(cx, |d, cx| {
                    if n == 0 {
                        d.forge.binding = false;
                        (d.forge.team).update(cx, |i, cx| i.set_value("", window, cx));
                        d.bind_linear(cx);
                    } else {
                        d.forge.binding = true;
                        let team = d.forge.team.clone();
                        team.update(cx, |i, cx| {
                            window.focus(&gpui::Focusable::focus_handle(&*i, cx), cx);
                        });
                        cx.notify();
                    }
                });
            })])
    }

    /// The orders it can be shown in, and the views saved: each chosen to
    /// show it, the one shown saved, or a saved one removed.
    fn forge_views_of(&self, toolbar: ListToolbar, cx: &mut Context<Self>) -> ListToolbar {
        let f = &self.forge;
        let views_locked = self.setting_locked_on(crate::hub::Host::HERE, &["views"]);
        let sorts = Sort::of(f.kind);
        let views: Vec<_> = (self.settings.views.iter())
            .filter(|v| v.kind == f.kind)
            .cloned()
            .collect();
        let removes: Vec<String> = if views_locked {
            Vec::new()
        } else {
            (views.iter())
                .map(|v| crate::tr_with("Remove %{name}", &[("name", &v.name)]).to_string())
                .collect()
        };
        let names: Vec<SharedString> = (sorts.iter().map(|s| crate::tr(s.word())))
            .chain(views.iter().map(|v| v.name.clone().into()))
            .chain(removes.iter().cloned().map(SharedString::from))
            .collect();
        let desk = cx.entity();
        if views_locked {
            use u0ui::components::dropdown_menu::{
                DropdownMenu, DropdownMenuKind, DropdownMenuSize,
            };
            let items = names.into_iter().map(|name| {
                let desk = desk.clone();
                let sorts = sorts.to_vec();
                let views = views.clone();
                MenuItem::item(name.clone()).on_select(move |window, cx| {
                    desk.update(cx, |d, cx| {
                        if let Some(s) = sorts.iter().find(|s| crate::tr(s.word()) == name) {
                            d.forge.sort = *s;
                            cx.notify();
                        } else if let Some(v) = views.iter().find(|v| v.name == name.as_ref()) {
                            d.show_view(v, window, cx);
                        }
                    });
                })
            });
            return toolbar
                .labels([
                    crate::tr("Saved views"),
                    SharedString::default(),
                    crate::tr("Clear"),
                ])
                .action(
                    DropdownMenu::new("forge-bar-views")
                        .label(crate::tr(f.sort.word()))
                        .kind(DropdownMenuKind::Ghost)
                        .size(DropdownMenuSize::Md)
                        .items(items),
                );
        }
        let save = crate::tr("Save this view");
        toolbar
            .views(names)
            .view(crate::tr(f.sort.word()))
            .labels([crate::tr("Saved views"), save.clone(), crate::tr("Clear")])
            .on_view_change(move |name, window, cx| {
                desk.update(cx, |d, cx| {
                    if let Some(s) = sorts.iter().find(|s| crate::tr(s.word()) == name) {
                        d.forge.sort = *s;
                        cx.notify();
                    } else if let Some(v) = views.iter().find(|v| v.name == name.as_ref()) {
                        d.show_view(v, window, cx);
                    } else if let Some(at) = removes.iter().position(|r| r == name.as_ref()) {
                        d.remove_view(&views[at].name, cx);
                    } else if name == save {
                        d.save_view(cx);
                    }
                });
            })
    }

    /// The list in its sections, or why there is none.
    fn forge_list(&self, faces: &Faces, cx: &mut Context<Self>) -> AnyElement {
        let f = &self.forge;
        let project = match &f.folder {
            _ if f.every.is_some() => crate::tr("All projects").to_string(),
            Some(p) => self.forge_name(p),
            None => crate::tr("No project").to_string(),
        };
        let state = match &f.rows.list {
            None => {
                use u0ui::components::spinner::{Spinner, SpinnerSize};
                return div()
                    .pt(px(32.))
                    .child(
                        Spinner::new("forge-reading")
                            .size(SpinnerSize::Inline)
                            .description(crate::tr("Reading…")),
                    )
                    .into_any_element();
            }
            Some(Err(why)) => Err(why.clone()),
            Some(Ok(items)) if items.is_empty() => Ok(()),
            Some(Ok(_)) => return self.forge_sections(faces, cx).into_any_element(),
        };
        if let Some(full) = self.forge_state(&project, state.clone(), cx) {
            return full.into_any_element();
        }
        div()
            .pt(px(32.))
            .child(match state {
                Err(e) => ui::trouble(
                    "forge-unlisted",
                    crate::tr_with("Couldn't list them: %{e}", &[("e", &e)]),
                )
                .into_any_element(),
                Ok(()) => Empty::new()
                    .child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(crate::tr("None here.")))
                            .child(EmptyDescription::new(crate::tr(
                                "Nothing matched these filters.",
                            ))),
                    )
                    .into_any_element(),
            })
            .into_any_element()
    }

    /// Each section: its name and how many, then its rows in the order
    /// chosen.
    fn forge_sections(&self, faces: &Faces, cx: &mut Context<Self>) -> Div {
        let f = &self.forge;
        let rows = &f.rows;
        let place_of = |row: usize| {
            rows.kin(row)
                .0
                .map(|(p, _)| p.clone())
                .or_else(|| f.folder.clone())
                .unwrap_or_default()
        };
        let all: Vec<(usize, &Item)> = rows.items().iter().enumerate().collect();
        // Pull requests by your part in them; issues by project.
        let sections: Vec<(String, Vec<usize>)> = match f.kind {
            Kind::Pr => PR_SECTIONS
                .iter()
                .enumerate()
                .map(|(n, name)| {
                    let of = all.iter().filter(|(_, i)| pr_section(i) == n);
                    (crate::tr(name).to_string(), of.map(|(r, _)| *r).collect())
                })
                .collect(),
            Kind::Issue if rows.groups.is_empty() => {
                let name = f.folder.as_ref().map(|p| self.forge_name(p));
                vec![(name.unwrap_or_default(), (0..all.len()).collect())]
            }
            Kind::Issue => {
                let mut start = 0;
                (rows.groups.iter())
                    .map(|(_, name, len)| {
                        let r = (start..start + len).collect();
                        start += len;
                        (name.clone(), r)
                    })
                    .collect()
            }
        };
        let mut page = div().flex().flex_col();
        for (name, members) in sections.into_iter().filter(|(_, m)| !m.is_empty()) {
            let items: Vec<&Item> = members.iter().map(|r| all[*r].1).collect();
            let ordered = f.sort.sorted(items);
            let mut section = div().flex().flex_col().mt(px(32.)).child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.))
                    .pb(px(8.))
                    .border_b_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .type_style(TypeStyle::HeadingCompact01)
                    .text_color(theme::role(ColorRole::TextPrimary))
                    .child(name)
                    .child(
                        div()
                            .type_style(TypeStyle::BodyCompact01)
                            .text_color(theme::role(ColorRole::TextHelper))
                            .child(ordered.len().to_string()),
                    ),
            );
            for item in ordered {
                // Where it is in the list, for its project.
                let row = (all.iter())
                    .position(|(_, i)| std::ptr::eq(*i, item))
                    .unwrap_or_default();
                let place = place_of(row);
                section = section.child(match f.kind {
                    Kind::Pr => self.pr_row(item, place, row, cx),
                    Kind::Issue => self.issue_row(faces, item, place, row, cx),
                });
            }
            page = page.child(section);
        }
        page
    }

    /// A pull request's row, opened to read it; its menu on a right click.
    fn pr_row(&self, item: &Item, place: Place, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let desk = cx.entity();
        let n = item.number;
        let at = place.clone();
        let url = item.url.clone();
        let repo_label =
            Self::repo_slug_of_url(&item.url).unwrap_or_else(|| self.forge_repo_label(&place));
        let mut r = PullRequestRow::new(
            SharedString::from(format!("pr-{row}")),
            u32::try_from(n).unwrap_or(u32::MAX),
            item.title.clone(),
        )
        .state(pr_state(item))
        .repo(repo_label)
        .author(item.author.clone())
        .branches(item.branch.clone(), item.base.clone())
        .labels(labels_of(item))
        .comments(item.comments)
        .time(when_of(&item.updated))
        .unread(item.viewer_requested && item.state == "open" && !item.draft)
        .aligned_side(true)
        .divided(false)
        .show_avatar(false)
        .on_click({
            let desk = desk.clone();
            move |_, cx| {
                desk.update(cx, |d, cx| {
                    d.open_pr_item(at.clone(), n, &url, cx);
                });
            }
        });
        if let Some(c) = checks_of(item.checks) {
            r = r.checks(c);
        }
        if let Some(rv) = decision(&item.review) {
            r = r.review(rv);
        }
        if item.added + item.removed > 0 {
            r = r.stat(item.added, item.removed);
        }
        Self::row_menu(r, item, place, row, desk)
    }

    /// An issue's row, read beside the list; the threads on it, and how the
    /// latest stands.
    fn issue_row(
        &self,
        _: &Faces,
        item: &Item,
        place: Place,
        row: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let desk = cx.entity();
        let n = item.number;
        let at = place.clone();
        let threads = self.issue_threads(&place, n);
        let chosen = self.forge.chosen == Some(n) && self.forge.folder.as_ref() == Some(&place);
        let key = (item.key.clone()).unwrap_or_else(|| format!("#{n}"));
        let pill = threads.first().and_then(|s| self.thread_pill(s));
        let mut r = IssueRow::new(
            SharedString::from(format!("issue-{row}")),
            key,
            item.title.clone(),
        )
        .state(issue_state(item))
        .interactive_progress(true)
        .labels(labels_of(item))
        .time(when_of(&item.updated))
        .when(pill.is_none(), |r| r.linked_threads(threads.len()))
        .selected(chosen)
        .divided(false)
        .dash_when_unprioritized(true)
        .show_assignee_avatar(false)
        .on_click({
            let desk = desk.clone();
            move |_, cx| {
                desk.update(cx, |d, cx| {
                    d.forge.folder = Some(at.clone());
                    d.read_forge(n, cx);
                });
            }
        });
        if let Some(p) = priority_of(item) {
            r = r.priority(p);
        }
        if let Some(who) = &item.assignee {
            r = r.assignee(who.clone());
        }
        if let Some(pill) = pill {
            r = r.trailing(pill);
        }
        Self::row_menu(r, item, place, row, desk)
    }

    /// Whether `s` belongs to the forge repository `place`.
    pub(crate) fn session_matches_forge(&self, s: &crate::session::Session, place: &Place) -> bool {
        if s.host != place.host {
            return false;
        }
        if let Some(sp) = self.session_forge_place(s) {
            return &sp == place;
        }
        !s.meta.project.as_os_str().is_empty()
            && s.git.repo.is_none()
            && s.git.repos.is_empty()
            && (s.meta.folder == place.folder || s.meta.project == place.folder)
    }

    /// The sessions about the issue `n` of `place`, the latest first.
    pub(crate) fn issue_threads(&self, place: &Place, n: u64) -> Vec<&crate::session::Session> {
        let mut found: Vec<_> = (self.sessions.all.iter())
            .filter(|s| self.session_matches_forge(s, place))
            .filter(|s| (s.meta.links.iter()).any(|l| l.kind == Kind::Issue && l.number == n))
            .collect();
        found.sort_by_key(|s| std::cmp::Reverse(s.meta.updated));
        found
    }

    /// How a thread stands, as a pill: its agent and its state; none for
    /// one with nothing going on.
    pub(crate) fn thread_pill(&self, s: &crate::session::Session) -> Option<u0ui::t3::StatusPill> {
        use crate::desk::lists::{self, Status as S};
        use u0ui::t3::Status;
        let status = lists::status(s)?;
        let pill = match status {
            S::Working => Status::Working,
            S::Approval | S::SignIn | S::Plan => Status::NeedsYou,
            S::Failed | S::Limited => Status::Failed,
            S::Done | S::Woke => Status::Done,
        };
        let label = format!(
            "{} · {}",
            self.name_of(&s.meta.agent),
            crate::tr(status.word())
        );
        Some(u0ui::t3::StatusPill::new(pill).label(label))
    }

    /// A row with what can be done with it on a right click.
    fn row_menu(
        row: impl IntoElement,
        item: &Item,
        place: Place,
        n: usize,
        desk: gpui::Entity<Self>,
    ) -> AnyElement {
        let item = item.clone();
        div()
            .id(SharedString::from(format!("forge-row-{n}")))
            .child(row)
            .context_menu(move |menu, _, cx| {
                desk.read(cx).forge_menu(&item, place.clone(), menu, &desk)
            })
            .into_any_element()
    }

    /// Full-body empty or error state on the PRs / Issues page (`EmptyStates`).
    fn forge_state(
        &self,
        project: &str,
        list: Result<(), String>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        use u0ui::components::alert::{Alert, AlertVariant};
        use u0ui::components::empty::{
            Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle,
        };
        use u0ui::prelude::*;
        let f = &self.forge;
        let wrap = |center: bool| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .pt(px(24.))
                .pb(px(32.))
                .gap(px(16.))
                .when(center, |d| d.items_start().justify_center())
        };
        let is_github = |why: &str| -> bool {
            let linear_bound = f
                .folder
                .as_ref()
                .is_some_and(|p| self.prefs(p).linear.is_some());
            let err_lc = why.to_ascii_lowercase();
            let other_host = err_lc.contains("gitlab")
                || err_lc.contains("bitbucket")
                || err_lc.contains("azure")
                || err_lc.contains("linear");
            !linear_bound
                && !other_host
                && self
                    .forge_host()
                    .is_none_or(|h| h == crate::forge::Host::GitHub)
        };
        match list {
            Err(why) if why == "no remote" => Some(
                wrap(true).child(
                    Empty::new()
                        .child(
                            EmptyHeader::new()
                                .child(EmptyTitle::new(crate::tr_with(
                                    "%{project} has no host",
                                    &[("project", &project)],
                                )))
                                .child(EmptyDescription::new(crate::tr(
                                    "Add a remote with git remote add origin, then read again.",
                                ))),
                        )
                        .child(
                            EmptyContent::new()
                                .child(
                                    Button::new("forge-no-host-again", crate::tr("Read again"))
                                        .variant(ButtonVariant::Secondary)
                                        .size(ButtonSize::Sm)
                                        .icon(CarbonIcon::Renew)
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.list_forge(cx)),
                                        ),
                                )
                                .child(
                                    Button::new("forge-no-host-all", crate::tr("All projects"))
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Sm)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.list_projects(true, None, window, cx);
                                        })),
                                ),
                        ),
                ),
            ),
            Err(why) if why.starts_with("no token:") => {
                let host_name = why
                    .strip_prefix("no token:")
                    .and_then(|s| s.split(':').next())
                    .map_or("host", str::trim);
                let host = f.folder.as_ref().map(|p| p.host);
                Some(
                    wrap(false)
                        .child(
                            Alert::new("forge-no-token")
                                .variant(AlertVariant::Info)
                                .title(crate::tr("Only what is public"))
                                .description(crate::tr_with(
                                    "%{project} is private; add a %{host} token.",
                                    &[("host", &host_name), ("project", &project)],
                                )),
                        )
                        .child(
                            Button::new(
                                "forge-give-token",
                                crate::tr("Give a token in Source control › Hosts"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    if let Some(h) = host {
                                        this.set_settings_host(h);
                                    }
                                    this.open_tab(crate::pages::Tab::SourceControl, window, cx);
                                },
                            )),
                        ),
                )
            }
            Err(why) if why.contains("Linear team") => {
                let place = f.folder.clone();
                let can_bind = place.as_ref().is_some_and(|p| {
                    !self.is_read_only_host(p.host) && !self.setting_locked_on(p.host, &["prefs"])
                });
                let mut empty = Empty::new().child(
                    EmptyHeader::new()
                        .child(EmptyTitle::new(crate::tr_with(
                            "%{project}’s issues come through Linear",
                            &[("project", &project)],
                        )))
                        .child(EmptyDescription::new(crate::tr_with(
                            "Bind %{project} to a Linear team key, such as ENG, in its project settings.",
                            &[("project", &project)],
                        ))),
                );
                if can_bind {
                    empty = empty.child(
                        EmptyContent::new().child(
                            Button::new("forge-choose-linear", crate::tr("Choose a Linear team"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.forge.every = None;
                                    this.forge.folder.clone_from(&place);
                                    this.forge.binding = true;
                                    this.show_team(window, cx);
                                    let team = this.forge.team.clone();
                                    team.update(cx, |i, cx| {
                                        window.focus(&gpui::Focusable::focus_handle(&*i, cx), cx);
                                    });
                                    cx.notify();
                                })),
                        ),
                    );
                }
                Some(wrap(true).child(empty))
            }
            Err(why)
                if is_github(&why)
                    && ((f
                        .folder
                        .as_ref()
                        .is_none_or(|p| p.host == crate::hub::Host::HERE)
                        && !self.on_path.contains(&"gh"))
                        || (why.contains("gh") && why.contains("No such file"))) =>
            {
                let gh_hint = crate::tr(
                    "brew install gh, then gh auth login, or add a token in Source control › Hosts.",
                );
                Some(
                    wrap(false)
                        .child(
                            Alert::new("forge-no-gh")
                                .full_width(true)
                                .variant(AlertVariant::Warning)
                                .title(crate::tr(
                                    "GitHub is reached with gh, and gh is not on this Mac",
                                ))
                                .description_inlines(gh_install_inlines(&gh_hint)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(8.))
                                .child(
                                    Button::new(
                                        "forge-copy-brew-gh",
                                        crate::tr("Copy brew install gh"),
                                    )
                                    .variant(ButtonVariant::Secondary)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Copy)
                                    .on_click(|_, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            "brew install gh".into(),
                                        ));
                                    }),
                                )
                                .child(
                                    Button::new("forge-no-gh-again", crate::tr("Read again"))
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Sm)
                                        .icon(CarbonIcon::Renew)
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.list_forge(cx)),
                                        ),
                                ),
                        ),
                )
            }
            Ok(()) => {
                let filtered = f.part != 0
                    || f.author.is_some()
                    || f.state != "open"
                    || f.label.is_some()
                    || !f.search.read(cx).value().trim().is_empty();
                let desc = if f.kind == Kind::Issue && f.part != 0 && f.state == "open" {
                    crate::tr_with(
                        "No open issue in %{project} is assigned to you or was opened by you.",
                        &[("project", &project)],
                    )
                } else {
                    crate::tr("Nothing matched these filters.")
                };
                let mut actions = EmptyContent::new();
                if filtered {
                    actions = actions.child(
                        Button::new("forge-show-all", crate::tr("Show All"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.forge.part = 0;
                                this.forge.author = None;
                                this.forge.state = "open";
                                this.forge.label = None;
                                this.forge
                                    .search
                                    .update(cx, |i, cx| i.set_value("", window, cx));
                                this.list_forge(cx);
                            })),
                    );
                }
                let can_create_issue = f.kind == Kind::Issue
                    && f.every.is_none()
                    && f.folder
                        .as_ref()
                        .is_some_and(|p| !self.is_read_only_host(p.host));
                if can_create_issue {
                    actions = actions.child(
                        Button::new("forge-empty-new-issue", crate::tr("New issue"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Add)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.edit_forge(true, window, cx);
                            })),
                    );
                }
                Some(
                    wrap(true).child(
                        Empty::new()
                            .child(
                                EmptyHeader::new()
                                    .child(EmptyTitle::new(crate::tr("None here.")))
                                    .child(EmptyDescription::new(desc)),
                            )
                            .when(filtered || can_create_issue, |e| e.child(actions)),
                    ),
                )
            }
            _ => None,
        }
    }
}

impl Desk {
    /// A title and words: editing the one read, or a new issue.
    pub(super) fn forge_form(
        &self,
        faces: &Faces,
        head: &str,
        done: SharedString,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .gap(px(10.))
            .p(px(20.))
            .child(ui::label(faces, head))
            .when(
                self.forge.creating && !self.forge.templates.is_empty(),
                |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.))
                            .child(ui::fine(faces, crate::tr("Begin from")))
                            .children(self.forge.templates.iter().enumerate().map(
                                |(n, (name, _))| {
                                    Button::new(
                                        SharedString::from(format!("template-{n}")),
                                        name.clone(),
                                    )
                                    .variant(Weight::Secondary.variant())
                                    .size(ButtonSize::Sm)
                                    .on_click(cx.listener(
                                        move |this, _, window, cx| this.use_template(n, window, cx),
                                    ))
                                },
                            )),
                    )
                },
            )
            .child(
                Input::new("forge-form-title", &self.forge.title)
                    .placeholder(crate::tr("Title"))
                    .size(FieldSize::Md)
                    .layer(LayerLevel::Two),
            )
            .child(
                Textarea::new("forge-form-body", &self.forge.body)
                    .placeholder(crate::tr("What it is about"))
                    .layer(LayerLevel::Two),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        Button::new("form-done", done)
                            .variant(Weight::Primary.variant())
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| this.save_forge(cx))),
                    )
                    .child(
                        Button::new("form-cancel", crate::tr("Cancel"))
                            .variant(Weight::Quiet.variant())
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.forge.editing = false;
                                this.forge.creating = false;
                                cx.notify();
                            })),
                    ),
            )
    }
}
