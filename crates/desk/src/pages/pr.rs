//! A pull request read on its own page, as the `PullRequestDetail` board
//! sets it: its head; its tabs: the summary (its words, what happened on
//! it, your review), its changes with `u0ui::DiffFileHeader`, `DiffView`,
//! inline `ReviewThreadCard`s and `Viewed` box, and the guide the writer
//! wrote; beside them the column of `aside`.

use gpui::component::scroll::ScrollableElement as _;
use gpui::{AnyElement, Context, Div, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle},
        spinner::{Spinner, SpinnerSize},
        tabs::{Tabs, TabsTrigger, TabsVariant},
        textarea::Textarea,
    },
    prelude::*,
    t3::{
        review::{
            DetailHeaderTexts, DiffFileHeader, DiffFileHeaderTexts, DiffView, EventKind,
            FileStatus, PullRequestDetailHeader, PullRequestTimeline, Reaction, ReviewComment,
            ReviewDecision, ReviewForm, ReviewFormTexts, ReviewThreadCard, ReviewThreadTexts,
            ReviewVerdict, TimelineEvent,
        },
        shell::{Crumb, WorkspaceBreadcrumb},
    },
    theme::LayerLevel,
};

mod aside;

use crate::{
    aside::diff::{is_test, parse_hunks_context, renamed_from, render_diff_hunks},
    desk::{Desk, forge::Tab},
    fonts::Faces,
    github::{Act, Detail, Item},
    markdown, theme, ui, when,
};

/// When it was said, as read.
fn ago(text: &str) -> String {
    crate::when::parse(text).map_or_else(String::new, |t| {
        crate::when::ago(t, std::time::SystemTime::now())
    })
}

impl Desk {
    /// The top bar over a pull request read: the way back to the list and
    /// which one it is; it on its host.
    pub(crate) fn pr_topbar(&self, left: Div, right: Div, cx: &mut Context<Self>) -> (Div, Div) {
        let f = &self.forge;
        let repo = (f.folder.as_ref()).map(|p| self.forge_repo_label(p));
        let which = format!(
            "{} #{}",
            repo.unwrap_or_default(),
            f.chosen.unwrap_or_default()
        );
        let desk = cx.entity();
        let crumbs = WorkspaceBreadcrumb::new(
            "pr-crumbs",
            [
                Crumb::new(crate::tr("Pull requests")).on_click(move |_, cx| {
                    desk.update(cx, Desk::close_forge_item);
                }),
                Crumb::new(which.trim().to_owned()),
            ],
        );
        let url = match &f.detail {
            Some(Ok(d)) => Some(d.item.url.clone()),
            _ => None,
        };
        let open = url.map(|url| {
            let label = crate::forge::Host::of_url(&url).map_or_else(
                || crate::tr("Open on its host"),
                |h| crate::tr_with("Open on %{host}", &[("host", &h.name())]),
            );
            Button::new("pr-open", label)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon(CarbonIcon::Launch)
                .icon_only(true)
                .on_click(cx.listener(move |this, _, _, cx| this.browse(&url, cx)))
        });
        (left.child(crumbs), right.children(open))
    }

    /// A pull request read, on a page of its own, as its board sets it:
    /// its head, its tabs (Summary, Code, Guide); beside the summary and
    /// the guide, its merge box, checks, what it is about, its stack and
    /// its guide's stops.
    pub(crate) fn pr_page(&self, faces: &Faces, cx: &mut Context<Self>) -> Div {
        let f = &self.forge;
        let page = div().flex().flex_col().flex_1().min_h(px(0.));
        let d = match &f.detail {
            None => {
                use u0ui::components::spinner::{Spinner, SpinnerSize};
                return page.px(px(40.)).pt(px(24.)).child(
                    Spinner::new("pr-reading")
                        .size(SpinnerSize::Inline)
                        .description(crate::tr("Reading…")),
                );
            }
            Some(Err(e)) => {
                return page.px(px(40.)).pt(px(24.)).child(ui::trouble(
                    "pr-unread",
                    crate::tr_with("Couldn't read it: %{e}", &[("e", e)]),
                ));
            }
            Some(Ok(_)) if f.editing => {
                return page.child(self.forge_form(
                    faces,
                    &crate::tr("Edit"),
                    crate::tr("Save"),
                    cx,
                ));
            }
            Some(Ok(d)) => d,
        };
        if f.tab == Tab::Code {
            let max_code_w = if self.pr_use_split() {
                px(1440.)
            } else {
                px(960.)
            };
            let head = div()
                .flex()
                .flex_col()
                .gap(px(24.))
                .w_full()
                .max_w(px(1040.))
                .child(self.pr_head(d, cx))
                .child(self.pr_tabs(d, cx));
            // The diff scrolls itself, the width of the page.
            return page.child(div().px(px(40.)).pt(px(24.)).child(head)).child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .px(px(40.))
                    .pt(px(16.))
                    .pb(px(32.))
                    .child(
                        div()
                            .w_full()
                            .max_w(max_code_w)
                            .h_full()
                            .child(self.pr_code(d, cx)),
                    ),
            );
        }
        let guides_on = self
            .forge
            .folder
            .as_ref()
            .is_none_or(|p| self.settings_in(Some(p)).review_guides);
        let main = match f.tab {
            Tab::Guide if guides_on => self.pr_guide(faces, d, cx),
            _ => self.pr_summary(faces, d, cx),
        };
        let left_col = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .gap(px(24.))
            .child(self.pr_tabs(d, cx))
            .child(main);
        page.child(
            div()
                .id("pr-page")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scrollbar()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(24.))
                        .w_full()
                        .max_w(px(1040.))
                        .px(px(40.))
                        .pt(px(24.))
                        .pb(px(32.))
                        .child(self.pr_head(d, cx))
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap(px(32.))
                                .child(left_col)
                                .child(self.pr_aside(faces, d, cx)),
                        ),
                ),
        )
    }

    /// Its state, title, who wants it merged from where into where; it
    /// checked out in a worktree, its title edited, and the rest of what
    /// can be done with it.
    fn pr_head(&self, d: &Detail, cx: &mut Context<Self>) -> PullRequestDetailHeader {
        let item = &d.item;
        let (n, title) = (item.number, item.title.clone());
        let folder = self.forge.folder.clone().unwrap_or_default();
        let readonly = self.is_read_only_host(folder.host);
        let repo_label =
            Self::repo_slug_of_url(&item.url).unwrap_or_else(|| self.forge_repo_label(&folder));
        let mut head = PullRequestDetailHeader::new(
            "pr-head",
            u32::try_from(n).unwrap_or(u32::MAX),
            item.title.clone(),
        )
        .state(super::forge::pr_state(item))
        .repo(repo_label)
        .author(item.author.clone())
        .branches(item.branch.clone(), item.base.clone())
        .tabs(Vec::<SharedString>::new())
        .show_crumbs(false)
        .title_large(true)
        .divided(false)
        .texts(DetailHeaderTexts {
            back: crate::tr("Back"),
            edit_title: crate::tr("Edit title and description"),
            wants_to_merge: crate::tr("wants to merge"),
            into: crate::tr("into"),
        });
        if !readonly {
            head = head
                .on_edit({
                    let desk = cx.entity();
                    move |window, cx| desk.update(cx, |this, cx| this.edit_forge(false, window, cx))
                })
                .top_action(
                    Button::new("pr-worktree", crate::tr("Check out in a worktree"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Branch)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start_from_pr(folder.clone(), n, title.clone(), false, window, cx);
                        })),
                );
        }
        head
    }

    /// Its tabs: the summary, its code with how many of its files you
    /// viewed, its guide with how many stops.
    fn pr_tabs(&self, d: &Detail, cx: &mut Context<Self>) -> Div {
        let f = &self.forge;
        let seen = (f.pr.files.iter()).filter(|file| self.viewed(file)).count();
        let code_lbl = if f.pr.files.is_empty() {
            crate::tr("Code")
        } else {
            let sub = crate::tr_with(
                "%{seen} of %{total} files viewed",
                &[("seen", &seen), ("total", &f.pr.files.len())],
            );
            SharedString::from(format!("{} · {sub}", crate::tr("Code")))
        };
        let guides_on = f
            .folder
            .as_ref()
            .is_none_or(|p| self.settings_in(Some(p)).review_guides);
        let stops = self.pr_stops(d).len();
        let guide_lbl = if stops == 0 {
            crate::tr("Guide")
        } else {
            let sub = crate::tr_with("%{n} stops", &[("n", &stops)]);
            SharedString::from(format!("{} · {sub}", crate::tr("Guide")))
        };
        let val = match f.tab {
            Tab::Code => "code",
            Tab::Guide if guides_on => "guide",
            _ => "summary",
        };
        let desk = cx.entity();
        let mut tabs = Tabs::new("pr-detail-tabs")
            .variant(TabsVariant::Line)
            .flush(true)
            .value(val)
            .trigger(TabsTrigger::new("summary", crate::tr("Summary")))
            .trigger(TabsTrigger::new("code", code_lbl));
        if guides_on {
            tabs = tabs.trigger(TabsTrigger::new("guide", guide_lbl));
        }
        div()
            .w_full()
            .child(tabs.on_value_change(move |next, _, cx| {
                desk.update(cx, |this, cx| {
                    this.forge.tab = match next.as_ref() {
                        "code" => Tab::Code,
                        "guide" => Tab::Guide,
                        _ => Tab::Summary,
                    };
                    cx.notify();
                });
            }))
    }

    /// The summary: the guide when it is behind, its words ("What"), what
    /// happened on it, and your review.
    fn pr_summary(&self, faces: &Faces, d: &Detail, cx: &mut Context<Self>) -> Div {
        let section = |title: SharedString| {
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .pt(px(24.))
                .border_t_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(
                    div()
                        .type_style(TypeStyle::HeadingCompact01)
                        .text_color(theme::role(ColorRole::TextPrimary))
                        .child(title),
                )
        };
        let lines = self.forge.pr.lines.len();
        let texts = ReviewFormTexts {
            summary: crate::tr("Review summary"),
            placeholder: crate::tr("Leave a comment"),
            group: crate::tr("Review type"),
            options: [
                (
                    crate::tr("Comment"),
                    crate::tr("Submit general feedback without explicit approval."),
                ),
                (
                    crate::tr("Approve"),
                    crate::tr("Submit feedback and approve merging these changes."),
                ),
                (
                    crate::tr("Request changes"),
                    crate::tr("Submit feedback that must be addressed before merging."),
                ),
            ],
        };
        let desk = cx.entity();
        let review_id = SharedString::from(format!("pr-review-{}-{}", d.item.number, d.item.url));
        let review = ReviewForm::new(review_id)
            .flat(true)
            .texts(texts)
            .submit_label(if lines > 0 {
                crate::tr_with("Submit review with %{lines} on lines", &[("lines", &lines)])
            } else {
                crate::tr("Submit review")
            })
            .hint(crate::tr(
                "A comment needs a summary or a line comment. Approve can be sent empty.",
            ))
            .require_content_unless_approve(true)
            .has_line_comments(lines > 0)
            .on_submit_review(move |verdict, said, _, cx| {
                desk.update(cx, |d, cx| d.review_forge(verdict, &said, cx));
            });
        let readonly = self
            .forge
            .folder
            .as_ref()
            .is_some_and(|p| self.is_read_only_host(p.host));
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .children(self.pr_guide_behind(faces, d, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .type_style(TypeStyle::HeadingCompact01)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(crate::tr("What")),
                    )
                    .child(if d.body.trim().is_empty() {
                        ui::fine(faces, crate::tr("No description.")).into_any_element()
                    } else {
                        markdown::render(faces, "forge-body", &d.body, cx).into_any_element()
                    }),
            )
            .child(section(crate::tr("Activity")).child(self.pr_timeline(d, cx)))
            .when(!readonly, |el| {
                el.child(section(crate::tr("Your review")).child(review))
            })
    }

    /// What happened on it, first to last: its commits, labels, pushes,
    /// what was said and each review's verdict.
    fn pr_timeline(&self, d: &Detail, cx: &mut Context<Self>) -> AnyElement {
        type RawEntry<'a> = (
            &'a str,
            TimelineEvent,
            Option<String>,
            Option<Vec<(String, usize)>>,
        );
        let first_said_when = d
            .said
            .iter()
            .filter(|s| !(s.when.is_empty() || s.how == "commented" && s.body.trim().is_empty()))
            .map(|s| s.when.as_str())
            .min();
        let mut events: Vec<RawEntry<'_>> = (d.commits.iter())
            .map(|c| {
                let is_push = first_said_when.is_some_and(|w| c.when.as_str() > w);
                let kind = if is_push {
                    EventKind::Push
                } else {
                    EventKind::Commit
                };
                let e =
                    TimelineEvent::new(kind, c.who.clone(), ago(&c.when)).text(c.headline.clone());
                (c.when.as_str(), e, None, None)
            })
            .collect();
        if !d.item.labels.is_empty() {
            let label_when = d.commits.first().map_or("", |c| c.when.as_str());
            let label_ev =
                TimelineEvent::new(EventKind::Label, d.item.author.clone(), ago(label_when)).text(
                    crate::tr_with(
                        "labeled %{labels}",
                        &[("labels", &d.item.labels.join(", "))],
                    ),
                );
            events.push((label_when, label_ev, None, None));
        }
        if d.item.state == "merged" {
            let merged_ev = TimelineEvent::new(
                EventKind::Merged,
                d.item.author.clone(),
                ago(&d.item.updated),
            )
            .text(crate::tr_with(
                "merged into %{base}",
                &[("base", &d.item.base)],
            ));
            events.push((d.item.updated.as_str(), merged_ev, None, None));
        }
        // A review of only comments on lines says nothing here: they are
        // its conversations.
        let said = (d.said.iter()).filter(|s| !(s.how == "commented" && s.body.trim().is_empty()));
        let faces = crate::fonts::faces(cx).clone();
        for (at, s) in said.enumerate() {
            let verdict = super::forge::decision(&s.how).filter(|v| *v != ReviewDecision::Awaiting);
            let e = match verdict {
                Some(v) => {
                    TimelineEvent::new(EventKind::Review, s.who.clone(), ago(&s.when)).review(v)
                }
                None => TimelineEvent::new(EventKind::Comment, s.who.clone(), ago(&s.when)),
            }
            .content(markdown::render(
                &faces,
                &format!("pr-said-{at}"),
                &s.body,
                cx,
            ));
            events.push((
                s.when.as_str(),
                e,
                Some(format!("{}: {}", s.who, s.body)),
                Some(s.reactions.clone()),
            ));
        }
        if events.is_empty() {
            return ui::fine(crate::fonts::faces(cx), crate::tr("Nothing said yet."))
                .into_any_element();
        }
        events.sort_by(|a, b| a.0.cmp(b.0));
        let pr_num = d.item.number;
        let pr_place = self.forge.chosen_in.as_ref().or(self.forge.folder.as_ref());
        let quoted: Vec<Option<String>> = events.iter().map(|(_, _, q, _)| q.clone()).collect();
        let timeline_events: Vec<TimelineEvent> = events
            .into_iter()
            .enumerate()
            .map(|(ix, (_, mut ev, _, raw_rx))| {
                if let Some(base_rx) = raw_rx {
                    let mut merged: Vec<Reaction> = Vec::new();
                    for (emoji, cnt) in base_rx {
                        let mine = pr_place.is_some_and(|p| {
                            self.forge.pr.local_reactions.contains(&(
                                p.clone(),
                                pr_num,
                                ix,
                                emoji.clone(),
                            ))
                        });
                        merged.push(Reaction::new(emoji, cnt + usize::from(mine)).mine(mine));
                    }
                    for (r_place, n, e_ix, emoji) in &self.forge.pr.local_reactions {
                        if Some(r_place) == pr_place
                            && *n == pr_num
                            && *e_ix == ix
                            && !merged.iter().any(|r| r.emoji.as_ref() == emoji)
                        {
                            merged.push(Reaction::new(emoji.clone(), 1).mine(true));
                        }
                    }
                    if !merged.is_empty() {
                        ev = ev.reactions(merged);
                    }
                }
                ev
            })
            .collect();
        let readonly = self
            .forge
            .folder
            .as_ref()
            .is_some_and(|p| self.is_read_only_host(p.host));
        let (desk, desk_react) = (cx.entity(), cx.entity());
        let mut timeline = PullRequestTimeline::new("pr-timeline")
            .borderless_head(true)
            .square_reactions(true)
            .add_label(crate::tr("Add to thread"))
            .events(timeline_events);
        if !readonly {
            timeline = timeline
                .on_add_to_thread(move |at, window, cx| {
                    let Some(Some(said)) = quoted.get(at).cloned() else {
                        return;
                    };
                    desk.update(cx, |d, cx| d.add_pr_quote_to_thread(said, window, cx));
                })
                .on_react(move |ix, emoji, _, cx| {
                    desk_react.update(cx, |d, cx| {
                        d.toggle_pr_reaction(pr_num, ix, emoji.to_string(), cx);
                    });
                });
        }
        timeline.into_any_element()
    }

    /// Send a quoted PR comment or inline diff thread into a thread of the
    /// PR's repository, switching to `Page::Thread` and preserving any draft
    /// text already in the composer.
    fn add_pr_quote_to_thread(
        &mut self,
        said: String,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(place) = self.forge.folder.clone() else {
            return;
        };
        if self.is_read_only_host(place.host) {
            return;
        }
        let append_quote =
            |d: &mut Self, text: &str, window: &mut gpui::Window, cx: &mut Context<Self>| {
                let cur = d.typed(cx);
                let next = crate::desk::mention::joined(&cur, text);
                d.put_line(&next, window, cx);
                window.focus(
                    &gpui::Focusable::focus_handle(d.composer.input.read(cx), cx),
                    cx,
                );
            };
        if self
            .session()
            .is_some_and(|s| !self.session_shut(s) && self.session_matches_forge(s, &place))
        {
            self.page = crate::desk::Page::Thread;
            append_quote(self, &said, window, cx);
            cx.notify();
            return;
        }
        if let Some(sk) = self
            .sessions
            .all
            .iter()
            .filter(|s| {
                self.listed_now(s) && !self.session_shut(s) && self.session_matches_forge(s, &place)
            })
            .max_by_key(|s| {
                (
                    s.git_dir().as_ref() == Some(&place.folder) || s.meta.folder == place.folder,
                    crate::desk::lists::used(s),
                )
            })
            .map(|s| s.key)
        {
            self.page = crate::desk::Page::Thread;
            self.focus_session(sk, window, cx);
            append_quote(self, &said, window, cx);
            cx.notify();
            return;
        }
        self.page = crate::desk::Page::Thread;
        let fill = std::rc::Rc::new(
            move |d: &mut Self, window: &mut gpui::Window, cx: &mut Context<Self>| {
                let cur = d.typed(cx);
                let next = crate::desk::mention::joined(&cur, &said);
                d.put_line(&next, window, cx);
                window.focus(
                    &gpui::Focusable::focus_handle(d.composer.input.read(cx), cx),
                    cx,
                );
            },
        );
        self.begin_about(place, None, fill, window, cx);
    }

    /// Send your review: a comment where nothing else goes with it, else a
    /// review with its verdict and the comments on lines.
    pub(crate) fn review_forge(
        &mut self,
        verdict: ReviewVerdict,
        body: &str,
        cx: &mut Context<Self>,
    ) {
        let lines = self.forge.pr.lines.clone();
        let body = body.trim().to_owned();
        let act = match (verdict, lines.is_empty()) {
            (ReviewVerdict::Comment, true) if body.is_empty() => return,
            (ReviewVerdict::Comment, true) => Act::Comment(body),
            (v, _) => Act::Review {
                verdict: match v {
                    ReviewVerdict::Approve => "approve",
                    ReviewVerdict::Changes => "request-changes",
                    ReviewVerdict::Comment => "comment",
                }
                .to_owned(),
                body,
                lines,
            },
        };
        self.act_forge(act, cx);
    }

    /// Its changes: each file's `DiffFileHeader` with a Viewed box, its
    /// `DiffView` hunks, inline `ReviewThreadCard`s and draft comments,
    /// or a loading / empty / error state.
    pub(super) fn pr_code(&self, d: &Detail, cx: &mut Context<Self>) -> AnyElement {
        let r = &self.forge.pr;
        if let Some(err) = &r.diff_error {
            return div()
                .pt(px(16.))
                .child(ui::trouble(
                    "pr-code-err",
                    crate::tr_with("Couldn't read it: %{e}", &[("e", err)]),
                ))
                .into_any_element();
        }
        let Some(raw) = &r.raw_patch else {
            return div()
                .pt(px(16.))
                .child(
                    Spinner::new("pr-code-loading")
                        .size(SpinnerSize::Inline)
                        .description(crate::tr("Reading…")),
                )
                .into_any_element();
        };
        let hide_tests = self.settings.hide_test_files;
        let chunks: Vec<_> = split_patch_files(raw)
            .into_iter()
            .filter(|(path, _, _)| !(hide_tests && is_test(path)))
            .collect();
        if chunks.is_empty() {
            return div()
                .pt(px(16.))
                .child(
                    Empty::new().child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(crate::tr("None here.")))
                            .child(EmptyDescription::new(crate::tr(
                                "No changes in this pull request.",
                            ))),
                    ),
                )
                .into_any_element();
        }
        let readonly = self
            .forge
            .folder
            .as_ref()
            .is_some_and(|p| self.is_read_only_host(p.host));
        let desk = cx.entity();
        let highlight_words = self.settings.highlight_words;
        let diff_context = self.settings.diff_context;
        let twelve = self.settings.twelve;
        let mut list = div()
            .id("pr-code-scroll")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scrollbar();
        for (fix, (path, patch_chunk, status)) in chunks.into_iter().enumerate() {
            let file_meta = r.files.iter().find(|f| f.path == path);
            let (added, removed) = file_meta.map_or((0, 0), |f| (f.added, f.removed));
            let is_viewed = file_meta.is_some_and(|f| self.viewed(f));
            let is_collapsed = r.collapsed.contains(&path);
            let thread_count = d.threads.iter().filter(|t| t.path == path).count()
                + r.lines.iter().filter(|l| l.path == path).count();
            let (d_toggle, d_viewed) = (desk.clone(), desk.clone());
            let (t_path, v_path) = (path.clone(), path.clone());
            let mut header = DiffFileHeader::new(
                SharedString::from(format!("pr-dfh-{fix}-{path}")),
                path.clone(),
            )
            .bar(true)
            .status(status)
            .stat(added, removed)
            .collapsed(is_collapsed)
            .comments(thread_count)
            .viewed(is_viewed)
            .texts(DiffFileHeaderTexts {
                collapse: crate::tr("Collapse file"),
                expand: crate::tr("Expand file"),
                copy: crate::tr("Copy path"),
                copied: crate::tr("Copied!"),
                viewed: crate::tr("Viewed"),
            })
            .on_toggle(move |_, cx| {
                let p = t_path.clone();
                d_toggle.update(cx, |this, cx| {
                    if !this.forge.pr.collapsed.remove(&p) {
                        this.forge.pr.collapsed.insert(p);
                    }
                    cx.notify();
                });
            })
            .on_viewed(move |_, _, cx| {
                let p = v_path.clone();
                d_viewed.update(cx, |this, cx| this.toggle_viewed(&p, cx));
            });
            if let Some(old) = renamed_from(&patch_chunk) {
                header = header.renamed_from(old);
            }
            list = list.child(header);
            if is_collapsed {
                continue;
            }
            let hunks = parse_hunks_context(&patch_chunk, highlight_words, diff_context);
            let split = self.pr_use_split();
            let custom_look = split
                || readonly
                || self.settings.diff_theme_colors
                || self.settings.blue_orange
                || self.settings.diff_wrap;
            let build_annos = |hi: usize, li: usize, line_no: u64| -> Vec<AnyElement> {
                let mut annos: Vec<AnyElement> = Vec::new();
                for t in d
                    .threads
                    .iter()
                    .filter(|t| t.path == path && t.line == Some(line_no))
                {
                    annos.push(Self::pr_thread_card(t, true, readonly, cx).into_any_element());
                }
                if let Some(l) = r.lines.iter().find(|l| l.path == path && l.line == line_no) {
                    let at = r
                        .line_times
                        .get(&(l.path.clone(), l.line))
                        .copied()
                        .unwrap_or_else(std::time::SystemTime::now);
                    let clock = when::clock(at, twelve);
                    let (d_edit, d_del) = (desk.clone(), desk.clone());
                    let (ep, dp) = (l.path.clone(), l.path.clone());
                    let el = l.line;
                    annos.push(
                        ReviewThreadCard::new(SharedString::from(format!(
                            "pr-draft-{fix}-{hi}-{li}"
                        )))
                        .draft(true)
                        .in_diff(true)
                        .comments([ReviewComment::new(crate::tr("You"), clock, l.body.clone())
                            .note(crate::tr_with("on line %{n}", &[("n", &el)]))
                            .icon(CarbonIcon::User)
                            .color(u0ui::components::avatar::AvatarColor::Gray)])
                        .texts(ReviewThreadTexts {
                            reply: crate::tr("Reply…"),
                            reply_label: crate::tr("Reply"),
                            resolve: crate::tr("Resolve conversation"),
                            unresolve: crate::tr("Unresolve"),
                            add_to_chat: crate::tr("Add to thread"),
                            pending: crate::tr("Pending"),
                            not_sent: crate::tr("Not sent yet"),
                            edit: crate::tr("Edit"),
                            delete: crate::tr("Delete"),
                        })
                        .on_edit(move |window, cx| {
                            let p = ep.clone();
                            d_edit.update(cx, |this, cx| {
                                this.begin_line(p, el, window, cx);
                            });
                        })
                        .on_delete(move |_, cx| {
                            let p = dp.clone();
                            d_del.update(cx, |this, cx| this.drop_line(&p, el, cx));
                        })
                        .into_any_element(),
                    );
                }
                if r.commenting.as_ref() == Some(&(path.clone(), line_no)) {
                    let (d_save, d_cancel) = (desk.clone(), desk.clone());
                    annos.push(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .p(px(12.))
                            .bg(theme::role(ColorRole::Layer02))
                            .border_1()
                            .border_color(theme::role(ColorRole::BorderSubtle01))
                            .child(
                                Textarea::new(
                                    SharedString::from(format!("pr-note-{fix}-{hi}-{li}")),
                                    &r.note,
                                )
                                .placeholder(crate::tr("Comment on this line"))
                                .rows(2)
                                .layer(LayerLevel::Two),
                            )
                            .child(
                                div()
                                    .flex()
                                    .justify_end()
                                    .gap(px(8.))
                                    .child(
                                        Button::new(
                                            SharedString::from(format!(
                                                "pr-note-cancel-{fix}-{hi}-{li}"
                                            )),
                                            crate::tr("Cancel"),
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Sm)
                                        .on_click(
                                            move |_, _, cx| {
                                                d_cancel.update(cx, Desk::cancel_line);
                                            },
                                        ),
                                    )
                                    .child(
                                        Button::new(
                                            SharedString::from(format!(
                                                "pr-note-save-{fix}-{hi}-{li}"
                                            )),
                                            crate::tr("Save"),
                                        )
                                        .variant(ButtonVariant::Primary)
                                        .size(ButtonSize::Sm)
                                        .on_click(
                                            move |_, _, cx| {
                                                d_save.update(cx, Desk::add_line);
                                            },
                                        ),
                                    ),
                            )
                            .into_any_element(),
                    );
                }
                annos
            };
            if custom_look {
                let d_comment = desk.clone();
                let c_path = path.clone();
                list = list.child(render_diff_hunks(
                    "pr",
                    fix,
                    &hunks,
                    &self.settings,
                    split,
                    true,
                    if readonly {
                        crate::aside::diff::DiffCommentMode::Off
                    } else {
                        crate::aside::diff::DiffCommentMode::AddedOnly
                    },
                    move |ln, window, cx| {
                        let p = c_path.clone();
                        d_comment.update(cx, |this, cx| this.begin_line(p, ln, window, cx));
                    },
                    build_annos,
                ));
                continue;
            }
            let comment_lines: Vec<Vec<u64>> = hunks
                .iter()
                .map(|h| {
                    h.lines
                        .iter()
                        .map(|l| u64::from(l.new.unwrap_or(0)))
                        .collect()
                })
                .collect();
            let mut view = DiffView::new(SharedString::from(format!("pr-dfv-{fix}-{path}")))
                .comment_label(crate::tr("Comment on this line"))
                .comment_added_only(true);
            let mut seen_annos = std::collections::HashSet::<u64>::new();
            for (hi, hunk) in hunks.iter().enumerate() {
                for pass_new_only in [true, false] {
                    for (li, l) in hunk.lines.iter().enumerate() {
                        if pass_new_only && l.new.is_none() {
                            continue;
                        }
                        let line_no = u64::from(l.new.or(l.old).unwrap_or(0));
                        if line_no == 0 || seen_annos.contains(&line_no) {
                            continue;
                        }
                        let mut annos = build_annos(hi, li, line_no);
                        if !annos.is_empty() {
                            seen_annos.insert(line_no);
                            let content = if annos.len() == 1 {
                                annos.pop().expect("len == 1")
                            } else {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.))
                                    .children(annos)
                                    .into_any_element()
                            };
                            view = view.annotation(hi, li, content);
                        }
                    }
                }
            }
            let d_comment = desk.clone();
            let c_path = path.clone();
            view = view.hunks(hunks);
            if !readonly {
                view = view.on_comment(move |hi, li, window, cx| {
                    if let Some(&line_no) = comment_lines.get(hi).and_then(|v| v.get(li))
                        && line_no > 0
                    {
                        let p = c_path.clone();
                        d_comment.update(cx, |this, cx| this.begin_line(p, line_no, window, cx));
                    }
                });
            }
            list = list.child(view);
        }
        list.into_any_element()
    }

    fn pr_thread_card(
        t: &crate::github::Thread,
        in_diff: bool,
        readonly: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let place = match t.line {
            Some(line) => format!("{}:{line}", t.path),
            None => crate::tr_with("%{path} (its line is gone)", &[("path", &t.path)]).to_string(),
        };
        let comments = t.said.iter().enumerate().map(|(n, s)| {
            let c = ReviewComment::new(s.who.clone(), ago(&s.when), s.body.clone());
            if n == 0 { c.note(place.clone()) } else { c }
        });
        let (id, resolved) = (t.id.clone(), t.resolved);
        let quoted = (t.said.first())
            .map(|s| format!("{place}: {}", s.body.lines().next().unwrap_or_default()));
        let desk = cx.entity();
        let mut card = ReviewThreadCard::new(SharedString::from(format!("pr-thread-{}", t.id)))
            .in_diff(in_diff)
            .comments(comments.collect::<Vec<_>>())
            .resolved(resolved)
            .texts(ReviewThreadTexts {
                reply: crate::tr("Reply…"),
                reply_label: crate::tr("Reply"),
                resolve: crate::tr("Resolve conversation"),
                unresolve: crate::tr("Unresolve"),
                add_to_chat: crate::tr("Add to thread"),
                pending: crate::tr("Pending"),
                not_sent: crate::tr("Not sent yet"),
                edit: crate::tr("Edit"),
                delete: crate::tr("Delete"),
            });
        if !readonly {
            card = card
                .on_reply({
                    let (desk, id) = (desk.clone(), id.clone());
                    move |said, _, cx| {
                        let act = Act::Reply {
                            thread: id.clone(),
                            body: said.to_string(),
                        };
                        desk.update(cx, |d, cx| d.act_forge(act, cx));
                    }
                })
                .on_resolve({
                    let (desk, id) = (desk.clone(), id.clone());
                    move |_, cx| {
                        let act = Act::Resolve {
                            thread: id.clone(),
                            resolved: !resolved,
                        };
                        desk.update(cx, |d, cx| d.act_forge(act, cx));
                    }
                })
                .on_add_to_chat({
                    let desk = desk.clone();
                    move |window, cx| {
                        let Some(quoted) = quoted.clone() else { return };
                        desk.update(cx, |d, cx| d.add_pr_quote_to_thread(quoted, window, cx));
                    }
                });
        }
        div()
            .relative()
            .child(card)
            .when(readonly, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("pr-thread-ro-{}", t.id)))
                        .absolute()
                        .inset_0()
                        .occlude(),
                )
            })
            .into_any_element()
    }

    /// The stops of the guide written for the pull request read, as it
    /// reads them: none while there is none.
    pub(super) fn pr_stops(&self, d: &Detail) -> Vec<crate::desk::pr::GuideStopData> {
        match self.guide_for(d) {
            Some((_, _, _, Some(Ok(text)))) => crate::desk::pr::parse_guide_stops(text),
            _ => Vec::new(),
        }
    }

    /// A guide asked of the writer, or why one is not there yet.
    pub(super) fn pr_guide_ask(&self, d: &Detail, cx: &mut Context<Self>) -> AnyElement {
        let readonly = self
            .forge
            .folder
            .as_ref()
            .is_some_and(|p| self.is_read_only_host(p.host));
        let guide = self.guide_for(d);
        let ask = |label: &'static str| {
            Button::new("write-guide", crate::tr(label))
                .variant(ButtonVariant::Tertiary)
                .size(ButtonSize::Sm)
                .on_click(cx.listener(|this, _, _, cx| this.write_guide(cx)))
        };
        let faces = crate::fonts::faces(cx).clone();
        match guide {
            Some((_, _, _, None)) => div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(ui::live_dot())
                .child(ui::fine(
                    &faces,
                    crate::tr("The writer is reading the changes…"),
                ))
                .into_any_element(),
            Some((_, _, _, Some(Err(e)))) => div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(ui::trouble(
                    "guide-unwritten",
                    crate::tr_with("The writer couldn't write it: %{e}", &[("e", e)]),
                ))
                .when(!readonly, |el| el.child(div().child(ask("Try again"))))
                .into_any_element(),
            _ => div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(ui::fine(
                    &faces,
                    crate::tr("The writer orders the changes for reading, with what to check."),
                ))
                .when(!readonly, |el| {
                    el.child(div().child(ask("Write a review guide")))
                })
                .into_any_element(),
        }
    }

    /// Where the guide was written before its latest commits: so said,
    /// with the writer mark, the stop you were at, and the guide written
    /// again.
    fn pr_guide_behind(&self, faces: &Faces, d: &Detail, cx: &mut Context<Self>) -> Option<Div> {
        if self
            .forge
            .folder
            .as_ref()
            .is_some_and(|p| !self.settings_in(Some(p)).review_guides)
        {
            return None;
        }
        let (_, _, head, _) = self.guide_for(d)?;
        let stops = self.pr_stops(d);
        if *head == d.head || stops.is_empty() {
            return None;
        }
        let at = self.forge.pr.stop.min(stops.len() - 1) + 1;
        let commits_behind = d
            .commits
            .iter()
            .position(|c| {
                !c.short.is_empty() && (head.starts_with(&c.short) || c.short.starts_with(head))
            })
            .map_or(0, |ix| d.commits.len().saturating_sub(ix + 1));
        let behind_title = match commits_behind {
            1 => crate::tr("Review guide is 1 commit behind"),
            n if n > 1 => crate::tr_with("Review guide is %{n} commits behind", &[("n", &n)]),
            _ => crate::tr("The review guide is behind its latest commits"),
        };
        let host = self
            .forge
            .folder
            .as_ref()
            .map_or(crate::hub::Host::HERE, |p| p.host);
        let readonly = self.is_read_only_host(host);
        let settings = self.settings_on(host);
        let writer = settings
            .writer
            .agent
            .clone()
            .or_else(|| settings.enabled.first().cloned())
            .unwrap_or_else(|| "claude-acp".to_owned());
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .pl(px(16.))
                .pr(px(8.))
                .py(px(8.))
                .bg(theme::role(ColorRole::Layer01))
                .border_l_3()
                .border_color(theme::role(ColorRole::SupportWarning))
                .child(ui::mark(faces, &self.mark_of(&writer), 16.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .child(
                            div()
                                .type_style(TypeStyle::BodyCompact01)
                                .text_color(theme::role(ColorRole::TextPrimary))
                                .child(behind_title),
                        )
                        .child(
                            div()
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextSecondary))
                                .child(crate::tr_with("You were at stop %{n}", &[("n", &at)])),
                        ),
                )
                .child(
                    Button::new(
                        "guide-resume",
                        crate::tr_with("Resume at stop %{n}", &[("n", &at)]),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.forge.tab = Tab::Guide;
                        cx.notify();
                    })),
                )
                .when(!readonly, |el| {
                    el.child(
                        Button::new("guide-refresh", crate::tr("Refresh guide"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| this.write_guide(cx))),
                    )
                }),
        )
    }

    /// The guide to reading it, which the writer writes when asked: the
    /// stop you are at, the way to the next and the last, and the whole
    /// of it.
    fn pr_guide(&self, faces: &Faces, d: &Detail, cx: &mut Context<Self>) -> Div {
        let body = div().flex().flex_col().gap(px(16.));
        let text = match self.guide_for(d) {
            Some((_, _, _, Some(Ok(text)))) => text.clone(),
            _ => return body.child(self.pr_guide_ask(d, cx)),
        };
        let stops = self.pr_stops(d);
        let body = body.children(self.pr_guide_behind(faces, d, cx));
        if stops.is_empty() {
            return body.child(markdown::render(faces, "pr-guide", &text, cx));
        }
        let at = self.forge.pr.stop.min(stops.len() - 1);
        let stop = &stops[at];
        let go = |id: &'static str, label: &'static str, to: Option<usize>| {
            Button::new(id, crate::tr(label))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .disabled(to.is_none())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(to) = to {
                        this.forge.pr.stop = to;
                        cx.notify();
                    }
                }))
        };
        let file = stop.file.clone();
        body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(16.))
                .bg(theme::role(ColorRole::Layer01))
                .child(
                    div()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(crate::tr_with(
                            "Stop %{at} of %{n}",
                            &[("at", &(at + 1)), ("n", &stops.len())],
                        )),
                )
                .child(
                    div()
                        .type_style(TypeStyle::HeadingCompact02)
                        .text_color(theme::role(ColorRole::TextPrimary))
                        .child(stop.title.clone()),
                )
                .when(!stop.note.is_empty(), |el| {
                    el.child(
                        div()
                            .type_style(TypeStyle::Body01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(stop.note.clone()),
                    )
                })
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(go("guide-back", "Previous stop", at.checked_sub(1)))
                        .child(go(
                            "guide-next",
                            "Next stop",
                            (at + 1 < stops.len()).then_some(at + 1),
                        ))
                        .children(file.map(|stop_file| {
                            let target_file = stop_file.clone();
                            Button::new("guide-code", crate::tr("Its code"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::Code)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let clean = target_file
                                        .split(':')
                                        .next()
                                        .unwrap_or(&target_file)
                                        .trim_start_matches("./");
                                    let suffix = format!("/{clean}");
                                    this.forge
                                        .pr
                                        .collapsed
                                        .retain(|p| p != clean && !p.ends_with(&suffix));
                                    this.forge.tab = Tab::Code;
                                    cx.notify();
                                }))
                        })),
                ),
        )
        .child(markdown::render(faces, "pr-guide", &text, cx))
    }
}

/// Split a raw unified diff patch into `(path, chunk, status)` per file.
fn split_patch_files(raw: &str) -> Vec<(String, String, FileStatus)> {
    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();
    for line in raw.lines() {
        if line.starts_with("diff --git ") && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.trim().is_empty() {
        chunks.push(current);
    }
    chunks
        .into_iter()
        .filter_map(|chunk| {
            let mut path = None;
            let mut status = FileStatus::Modified;
            for l in chunk.lines() {
                if l.starts_with("new file mode ") {
                    status = FileStatus::Added;
                } else if l.starts_with("deleted file mode ") {
                    status = FileStatus::Deleted;
                } else if l.starts_with("rename from ") {
                    status = FileStatus::Renamed;
                } else if let Some(p) = l.strip_prefix("+++ b/") {
                    path = Some(p.to_owned());
                } else if path.is_none()
                    && let Some(rest) = l.strip_prefix("diff --git ")
                    && let Some((_, b)) = rest.rsplit_once(" b/")
                {
                    path = Some(b.to_owned());
                }
            }
            Some((path?, chunk, status))
        })
        .collect()
}

/// The pull requests its branch is stacked on, and those stacked on it,
/// among those listed: by number.
pub fn stack(item: &Item, listed: &[Item]) -> (Option<u64>, Vec<u64>) {
    let under = (listed.iter())
        .find(|i| i.number != item.number && !item.base.is_empty() && i.branch == item.base)
        .map(|i| i.number);
    let over = (listed.iter())
        .filter(|i| i.number != item.number && !item.branch.is_empty() && i.base == item.branch)
        .map(|i| i.number)
        .collect();
    (under, over)
}
