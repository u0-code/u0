//! An issue read beside the list, as the Issues board sets it: its state,
//! key and host over it, with it opened there and closed; its title,
//! labels, state, priority and who it is assigned to, and its words; the
//! threads about it, linked pull requests, what was said, and the line to
//! say something.

use agent_client_protocol::v1::schema::SessionConfigOptionCategory;
use gpui::component::scroll::ScrollableElement as _;
use gpui::{AnyElement, Context, Div, SharedString, div, prelude::*, px};
use u0ui::{
    components::textarea::Textarea,
    prelude::*,
    t3::{
        Status as ThreadStatus,
        review::{IssueStateGlyph, LabelChip, Priority, PullRequestState},
        shell::ThreadRow,
    },
    u0::panels::{LinkedItem, LinkedItemsSection, LinkedItemsTexts},
};

use crate::{
    desk::{Desk, lists},
    fonts::Faces,
    github::{Act, Ask, Detail, Kind},
    markdown,
    store::Link,
    theme, ui,
};

impl Desk {
    /// The issue read, or why it is not.
    pub(super) fn issue_aside(&self, faces: &Faces, cx: &mut Context<Self>) -> Div {
        let shell = div().flex().flex_col().flex_1().min_h(px(0.));
        match &self.forge.detail {
            None => shell.p(px(24.)).child({
                use u0ui::components::spinner::{Spinner, SpinnerSize};
                Spinner::new("issue-reading")
                    .size(SpinnerSize::Inline)
                    .description(crate::tr("Reading…"))
            }),
            Some(Err(e)) => shell.p(px(24.)).child(ui::trouble(
                "issue-unread",
                crate::tr_with("Couldn't read it: %{e}", &[("e", e)]),
            )),
            Some(Ok(_)) if self.forge.editing => {
                shell.child(self.forge_form(faces, &crate::tr("Edit"), crate::tr("Save"), cx))
            }
            Some(Ok(d)) => shell.child(self.issue_head(d, cx)).child(
                div()
                    .id("issue-body")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(24.))
                            .p(px(24.))
                            .child(Self::issue_about(faces, d, cx))
                            .child(self.issue_threads_section(d, cx))
                            .child(self.issue_linked_section(d, cx))
                            .child(self.issue_said(faces, d, cx)),
                    ),
            ),
        }
    }

    /// Its state, key, host and team; it opened there and closed or opened
    /// again.
    fn issue_head(&self, d: &Detail, cx: &mut Context<Self>) -> Div {
        let item = &d.item;
        let host = crate::forge::Host::of_url(&item.url);
        let key = (item.key.clone()).unwrap_or_else(|| format!("#{}", item.number));
        let close_key = key.clone();
        let close_title = item.title.clone();
        let close_place = self.forge.folder.clone().unwrap_or_default();
        let readonly = self.is_read_only_host(close_place.host);
        let close_n = item.number;
        let said: Vec<String> = [Some(key), host.map(|h| h.name().to_owned())]
            .into_iter()
            .chain([d.team_name.clone()])
            .flatten()
            .collect();
        let url = item.url.clone();
        let open = item.state == "open";
        let open_on = host.map_or_else(
            || crate::tr("Open on its host"),
            |h| crate::tr_with("Open in %{host}", &[("host", &h.name())]),
        );
        div()
            .h(px(38.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(24.))
            .pr(px(12.))
            .border_b_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .child(IssueStateGlyph::new(super::issue_state(item)).interactive_progress(true))
            .child(
                ui::one_line(
                    div()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(said.join(" · ")),
                )
                .flex_1(),
            )
            .child(
                Button::new("issue-open", open_on)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Launch)
                    .icon_only(true)
                    .on_click(cx.listener(move |this, _, _, cx| this.browse(&url, cx))),
            )
            .when(!readonly, |d| {
                d.child(
                    Button::new(
                        "issue-close",
                        crate::tr(if open { "Close issue" } else { "Reopen issue" }),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(if open {
                        CarbonIcon::Close
                    } else {
                        CarbonIcon::Renew
                    })
                    .icon_only(true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if open {
                            this.forge.confirm_close_issue = Some((
                                close_place.clone(),
                                close_n,
                                close_key.clone(),
                                close_title.clone(),
                            ));
                            cx.notify();
                        } else {
                            this.act_forge(Act::Reopen, cx);
                        }
                    })),
                )
            })
            .child(self.forge_actions(item, cx))
    }

    /// Its title; its labels, state, priority and who it is assigned to;
    /// its words.
    fn issue_about(faces: &Faces, d: &Detail, cx: &mut Context<Self>) -> Div {
        let item = &d.item;
        let mut meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .type_style(TypeStyle::Label01)
            .text_color(theme::role(ColorRole::TextSecondary))
            .children(
                (super::labels_of(item).into_iter()).map(|l| LabelChip::new(l.name, l.color)),
            );
        let mut words = vec![crate::tr(super::issue_state(item).label()).to_string()];
        if let Some(p) = super::priority_of(item) {
            words.push(
                crate::tr(match p {
                    Priority::Urgent => "Urgent",
                    Priority::High => "High priority",
                    Priority::Medium => "Medium priority",
                    Priority::Low => "Low priority",
                })
                .to_string(),
            );
        }
        if !d.assignees.is_empty() {
            let who = d.assignees.join(", ");
            words.push(crate::tr_with("Assigned to %{who}", &[("who", &who)]).to_string());
        }
        for (idx, w) in words.into_iter().enumerate() {
            if idx > 0 {
                meta = meta.child(
                    div()
                        .text_color(theme::role(ColorRole::TextHelper))
                        .child("·"),
                );
            }
            meta = meta.child(div().child(w));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .type_style(TypeStyle::Heading03)
                    .text_color(theme::role(ColorRole::TextPrimary))
                    .child(item.title.clone()),
            )
            .child(meta)
            .child(if d.body.trim().is_empty() {
                ui::fine(faces, crate::tr("No description.")).into_any_element()
            } else {
                markdown::render(faces, "issue-words", &d.body, cx).into_any_element()
            })
    }

    /// The threads about it, the latest first, each opened with a press;
    /// primary CTA answers waiting questions or opens/starts a thread.
    fn issue_threads_section(&self, d: &Detail, cx: &mut Context<Self>) -> Div {
        let Some(place) = self.forge.folder.clone() else {
            return div();
        };
        let readonly = self.is_read_only_host(place.host);
        let n = d.item.number;
        let threads = self.issue_threads(&place, n);
        let now = std::time::SystemTime::now();
        let rows: Vec<AnyElement> = (threads.iter())
            .map(|s| {
                let key = s.key;
                let status = match lists::status(s) {
                    Some(lists::Status::Working) => ThreadStatus::Working,
                    Some(lists::Status::Approval | lists::Status::SignIn | lists::Status::Plan) => {
                        ThreadStatus::NeedsYou
                    }
                    Some(lists::Status::Failed | lists::Status::Limited) => ThreadStatus::Failed,
                    Some(lists::Status::Done | lists::Status::Woke) => ThreadStatus::Done,
                    None => ThreadStatus::Idle,
                };
                let agent = self.name_of(&s.meta.agent);
                let model = Self::option_name(s, &SessionConfigOptionCategory::Model);
                let mut prov_parts = vec![agent];
                if let Some(m) = model {
                    prov_parts.push(m);
                }
                if let Some(pr) = &s.git.pr {
                    prov_parts.push(format!("#{}", pr.number));
                }
                let mut row = ThreadRow::new(
                    SharedString::from(format!("issue-thread-{key}")),
                    s.meta.title.clone(),
                )
                .flush(true)
                .status(status)
                .provider(prov_parts.join(" · "))
                .time(crate::when::ago(s.meta.updated, now))
                .unread(s.meta.flags.unread)
                .on_click({
                    let desk = cx.entity();
                    move |window, cx| desk.update(cx, |this, cx| this.show(key, window, cx))
                });
                if let Some(branch) = &s.branch {
                    row = row.branch(branch.clone());
                }
                if status == ThreadStatus::Working
                    && let Some(since) = s.since
                {
                    row = row.elapsed(since.elapsed().as_secs());
                }
                row.into_any_element()
            })
            .collect();
        let title = d.item.title.clone();
        let primary_btn = if let Some(first) = threads.first().copied() {
            let first_key = first.key;
            let q_count = (!readonly)
                .then(|| {
                    first
                        .eliciting()
                        .and_then(|e| e.form.as_ref())
                        .map(|f| f.properties.len())
                        .filter(|&c| c > 0)
                        .or_else(|| first.asks().then_some(1))
                })
                .flatten();
            let label = match q_count {
                Some(c) if c > 1 => crate::tr_with("Answer %{n} questions", &[("n", &c)]),
                Some(_) => crate::tr("Answer question"),
                None => crate::tr("Open thread"),
            };
            Some(
                Button::new("issue-primary-thread", label)
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::ArrowRight)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show(first_key, window, cx);
                    })),
            )
        } else if !readonly {
            let (p2, t2) = (place.clone(), title.clone());
            Some(
                Button::new("issue-start", crate::tr("Start thread"))
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Add)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_from_issue(p2.clone(), n, &t2, false, None, window, cx);
                    })),
            )
        } else {
            None
        };
        let acts = primary_btn.map(|btn| {
            let mut row = div().flex().gap(px(8.)).mt(px(4.)).child(btn);
            if !threads.is_empty() && !readonly {
                row = row.child(
                    Button::new("issue-start", crate::tr("New thread"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Add)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start_from_issue(
                                place.clone(),
                                n,
                                &title,
                                false,
                                None,
                                window,
                                cx,
                            );
                        })),
                );
            }
            row
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(crate::tr(if threads.len() == 1 {
                        "Thread on this issue"
                    } else {
                        "Threads on this issue"
                    })),
            )
            .children(rows)
            .children(acts)
    }

    /// Linked pull requests associated with threads on this issue.
    fn issue_linked_section(&self, d: &Detail, cx: &mut Context<Self>) -> Div {
        let Some(place) = self.forge.folder.clone() else {
            return div();
        };
        let threads = self.issue_threads(&place, d.item.number);
        let mut entries: Vec<(LinkedItem, u64, Link)> = Vec::new();
        let mut seen: Vec<u64> = Vec::new();
        for s in &threads {
            if let Some(pr) = &s.git.pr
                && !seen.contains(&pr.number)
            {
                seen.push(pr.number);
                let state = match (pr.state.as_str(), pr.draft) {
                    (_, true) => PullRequestState::Draft,
                    ("merged", _) => PullRequestState::Merged,
                    ("closed", _) => PullRequestState::Closed,
                    _ => PullRequestState::Open,
                };
                let mut item =
                    LinkedItem::pull_request(format!("#{}", pr.number), state, pr.title.clone());
                if let Some(c) = super::checks_of((pr.passed, pr.failed, pr.going)) {
                    item = item.checks(c);
                }
                entries.push((
                    item,
                    s.key,
                    Link {
                        kind: Kind::Pr,
                        number: pr.number,
                        title: pr.title.clone(),
                    },
                ));
            }
            for l in &s.meta.links {
                if l.kind == Kind::Pr && !seen.contains(&l.number) {
                    seen.push(l.number);
                    entries.push((
                        LinkedItem::pull_request(
                            format!("#{}", l.number),
                            PullRequestState::Open,
                            l.title.clone(),
                        ),
                        s.key,
                        l.clone(),
                    ));
                }
            }
        }
        let target_thread = threads.first().map(|s| s.key);
        let issue_num = d.item.number;
        let issue_title = d.item.title.clone();
        let unlink_map: Vec<(SharedString, u64, Link)> = entries
            .iter()
            .map(|(it, k, l)| (it.id.clone(), *k, l.clone()))
            .collect();
        let desk_link = cx.entity();
        let desk_unlink = cx.entity();
        let desk_pick = cx.entity();
        let place_pick = place.clone();
        let texts = LinkedItemsTexts {
            title: crate::tr("Linked"),
            link: crate::tr("Link"),
            unlink: std::rc::Rc::new(|id| crate::tr_with("Unlink %{id}", &[("id", &id)])),
            empty: crate::tr("No pull requests or issues linked to this session."),
        };
        let readonly = self.is_read_only_host(place.host);
        let picker = (!readonly)
            .then_some(self.forge.issue_prs.as_ref())
            .flatten()
            .map(|loaded_prs| {
                let candidate_prs: Vec<(u64, String)> = loaded_prs
                    .iter()
                    .filter(|pr| !seen.contains(&pr.number))
                    .map(|pr| (pr.number, pr.title.clone()))
                    .collect();
                if candidate_prs.is_empty() {
                    div()
                        .px(px(12.))
                        .py(px(8.))
                        .bg(theme::role(ColorRole::Layer02))
                        .border_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(crate::tr(
                            "No unlinked open pull requests in this repository.",
                        ))
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .bg(theme::role(ColorRole::Layer02))
                        .border_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .children(candidate_prs.into_iter().map(|(pr_n, pr_title)| {
                            let d_row = desk_pick.clone();
                            let p_row = place_pick.clone();
                            let iss_t = issue_title.clone();
                            let row_label = format!("#{pr_n} · {pr_title}");
                            div()
                                .id(SharedString::from(format!("issue-link-pr-{pr_n}")))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .px(px(12.))
                                .py(px(6.))
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::role(ColorRole::LayerHover02)))
                                .on_click(move |_, window, cx| {
                                    let pr_t = pr_title.clone();
                                    let p_in = p_row.clone();
                                    let i_title = iss_t.clone();
                                    d_row.update(cx, |this, cx| {
                                        let link = Link {
                                            kind: Kind::Pr,
                                            number: pr_n,
                                            title: pr_t,
                                        };
                                        if let Some(key) = target_thread {
                                            this.link(key, link);
                                        } else {
                                            this.start_from_issue(
                                                p_in,
                                                issue_num,
                                                &i_title,
                                                false,
                                                Some(link),
                                                window,
                                                cx,
                                            );
                                        }
                                        this.forge.issue_prs = None;
                                        cx.notify();
                                    });
                                })
                                .child(
                                    Icon::carbon(CarbonIcon::PullRequest)
                                        .size_length(px(14.))
                                        .color(theme::role(ColorRole::IconSecondary)),
                                )
                                .child(
                                    ui::one_line(
                                        div()
                                            .type_style(TypeStyle::BodyCompact01)
                                            .text_color(theme::role(ColorRole::TextPrimary))
                                            .child(row_label),
                                    )
                                    .flex_1()
                                    .min_w(px(0.)),
                                )
                        }))
                }
            });
        let mut section =
            LinkedItemsSection::new("issue-linked", entries.into_iter().map(|(it, _, _)| it))
                .texts(texts);
        if !readonly {
            section = section
                .on_link(move |_, cx| {
                    let p = place.clone();
                    desk_link.update(cx, |this, cx| {
                        if this.forge.issue_prs.is_some() {
                            this.forge.issue_prs = None;
                        } else {
                            this.forge.issue_prs = Some(Vec::new());
                            this.ask_forge_of(
                                p,
                                Kind::Pr,
                                Ask::List {
                                    state: "open".into(),
                                    search: String::new(),
                                },
                            );
                        }
                        cx.notify();
                    });
                })
                .on_unlink(move |id, _, cx| {
                    if let Some((_, key, link)) = unlink_map.iter().find(|(i, _, _)| i == &id) {
                        let link = link.clone();
                        let key = *key;
                        desk_unlink.update(cx, |this, cx| {
                            this.link(key, link);
                            cx.notify();
                        });
                    }
                });
        }
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().relative().child(section).when(readonly, |d| {
                d.child(
                    div()
                        .id("issue-linked-readonly")
                        .absolute()
                        .inset_0()
                        .occlude(),
                )
            }))
            .children(picker)
    }

    /// What was said on it, oldest first, and the line to say something,
    /// sent with ⌘↵ or its button.
    fn issue_said(&self, faces: &Faces, d: &Detail, cx: &mut Context<Self>) -> Div {
        let host = crate::forge::Host::of_url(&d.item.url).map_or_else(
            || crate::tr("Its host").to_string(),
            |h| h.name().to_owned(),
        );
        let empty = self.forge.line.read(cx).value().trim().is_empty();
        let mut said = div().flex().flex_col().gap(px(4.)).child(
            div()
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextSecondary))
                .child(crate::tr_with("Comments · %{n}", &[("n", &d.said.len())])),
        );
        for (n, s) in d.said.iter().enumerate() {
            said = said.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .pt(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(
                                div()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::role(ColorRole::TextPrimary))
                                    .child(s.who.clone()),
                            )
                            .child(super::when_of(&s.when)),
                    )
                    .child(markdown::render(
                        faces,
                        &format!("issue-said-{n}"),
                        &s.body,
                        cx,
                    )),
            );
        }
        let readonly = self
            .forge
            .folder
            .as_ref()
            .is_some_and(|p| self.is_read_only_host(p.host));
        said.when(!readonly, |said| {
            said.child(div().h(px(12.)))
                .child(
                    Textarea::new("issue-comment", &self.forge.line)
                        .placeholder(crate::tr("Leave a comment"))
                        .rows(2)
                        .layer(u0ui::theme::LayerLevel::Two),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .mt(px(8.))
                        .child(
                            ui::one_line(
                                div()
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextHelper))
                                    .child(match &self.forge.doing {
                                        Some(doing) => format!("{doing}…"),
                                        None => crate::tr_with(
                                            "⌘↵ to post · syncs to %{host}",
                                            &[("host", &host)],
                                        )
                                        .to_string(),
                                    }),
                            )
                            .flex_1(),
                        )
                        .child(
                            Button::new("issue-comment", crate::tr("Comment"))
                                .variant(ButtonVariant::Secondary)
                                .size(ButtonSize::Sm)
                                .disabled(empty)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.say_forge(window, cx)),
                                ),
                        ),
                )
        })
    }
}
