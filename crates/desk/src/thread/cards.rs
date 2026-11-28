//! The cards in a thread: how a turn ended, the agent stopping, and
//! signing in. A question asked before it goes on is `permission`'s.

use agent_client_protocol::v1::schema::StopReason;

use gpui::{Context, Div, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        alert::{Alert, AlertAction, AlertVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        dropdown_menu::{DropdownMenu, DropdownMenuKind, DropdownMenuSize},
        menu::MenuItem,
        typography::Inline,
    },
    icons::CarbonIcon,
    t3::{
        Spin,
        timeline::{ThreadBannerKind, ThreadErrorBanner},
    },
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::thread::{NoteKind, NoteLine},
};

use crate::{
    desk::{Desk, Place},
    fonts::Faces,
    hub::Slot,
    session::{Item, Session},
    theme, ui, when,
};

fn copy_button(id: SharedString, text: String) -> CarbonButton {
    CarbonButton::new(id, crate::tr("Copy"))
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Sm)
        .icon(CarbonIcon::Copy)
        .icon_only(true)
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
        })
}

impl Desk {
    /// The files a turn changed, as git saw them from its checkpoint
    /// before to the one after (`TurnChanges`): each opens the turn's
    /// diff, as does Show in diff; while nothing goes on, Undo puts the
    /// files back as they were before it (Restore to before, for one not
    /// the latest), and once undone Redo puts its changes back.
    fn turn_changes(s: &Session, i: usize, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        use u0ui::t3::chat::{TurnChanges, TurnChangesTexts, TurnFile};
        let turn = s.turn_of(i)?;
        let marks = s.turns.get(turn)?;
        marks.before.as_ref()?;
        let diff = marks.diff.as_ref().filter(|d| !d.is_empty())?;
        let files = diff
            .iter()
            .map(|f| {
                TurnFile::new(f.path.clone(), f.added, f.gone)
                    .status(crate::aside::diff::file_status_of(f))
            })
            .collect();
        let idle = !matches!(
            s.state,
            crate::session::State::Working | crate::session::State::Opening
        );
        let undone = s.redo.as_ref().is_some_and(|(t, _)| *t == turn);
        let last = s.turns.iter().rposition(|t| t.before.is_some()) == Some(turn);
        let undo = crate::tr(if undone {
            "Redo"
        } else if last {
            "Undo"
        } else {
            "Restore to before"
        });
        let (review, open) = (cx.entity(), cx.entity());
        let mut card =
            TurnChanges::new(SharedString::from(format!("changes-{}-{i}", s.key)), files)
                .texts(TurnChangesTexts {
                    changed: std::rc::Rc::new(|n| {
                        if n == 1 {
                            crate::tr("1 file changed")
                        } else {
                            crate::tr_with("%{n} files changed", &[("n", &n)])
                        }
                    }),
                    review: crate::tr("Show in diff"),
                    undo,
                })
                .on_review(move |_, cx| {
                    review.update(cx, |this, cx| {
                        this.show_changes(crate::git::Scope::Turn(turn), cx);
                    });
                })
                .on_open_file(move |path, _, cx| {
                    open.update(cx, |this, cx| {
                        this.show_changes(crate::git::Scope::Turn(turn), cx);
                        this.reveal_in_diff(std::path::Path::new(path.as_ref()), cx);
                    });
                });
        if idle {
            let desk = cx.entity();
            card = card.on_undo(move |window, cx| {
                desk.update(cx, |this, cx| this.ask_undo(turn, window, cx));
            });
        }
        Some(card)
    }

    /// Over the answer to what you said at `you`: the agent's mark, its
    /// name and model, how long the turn took and when you asked; then
    /// its answer copied, quoted in your reply, or branched off after.
    pub(super) fn said_head(
        &self,
        faces: &Faces,
        s: &Session,
        you: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use agent_client_protocol::v1::schema::SessionConfigOptionCategory;
        use u0ui::t3::timeline::AssistantMessage;
        let end = s.items[you + 1..]
            .iter()
            .position(|x| matches!(x, Item::You(_) | Item::Told(_)))
            .map_or(s.items.len(), |p| you + 1 + p);
        let secs = s.items[you + 1..end].iter().find_map(|x| match x {
            Item::Ended { secs, .. } => Some(*secs),
            _ => None,
        });
        let answer = (you + 1..end).rev().find_map(|k| match &s.items[k] {
            Item::Agent(text) => Some((k, text.clone())),
            _ => None,
        });
        let mut who = self.short_name_of(&s.meta.agent);
        if let Some(model) = Self::option_name(s, &SessionConfigOptionCategory::Model) {
            who = format!("{who} · {model}");
        }
        let head_id = format!("said-{}-{you}", s.key);
        let group = SharedString::from(format!("{head_id}-group"));
        let mut head = AssistantMessage::new(SharedString::from(head_id.clone()))
            .mark(ui::mark(faces, &self.mark_of(&s.meta.agent), 16.))
            .model(who);
        if let Some(secs) = secs {
            head = head.elapsed(secs);
        }
        if let Some(t) = s.time_of(you) {
            head = head.time(when::said_at(
                t,
                std::time::SystemTime::now(),
                self.settings.twelve,
            ));
        }
        let mut actions = div()
            .absolute()
            .top_0()
            .right_0()
            .h(px(24.))
            .flex()
            .items_center()
            .gap(px(2.))
            .bg(theme::role(u0ui::tokens::ColorRole::Background))
            .invisible()
            .group_hover(group.clone(), gpui::Styled::visible);
        if let Some((at, text)) = answer {
            let key = s.key;
            let idle = matches!(
                s.state,
                crate::session::State::Idle | crate::session::State::Closed
            );
            let (copy, quoted) = (text.clone(), text);
            actions = actions
                .child(copy_button(
                    SharedString::from(format!("{head_id}-copy")),
                    copy,
                ))
                .child(
                    CarbonButton::new(
                        SharedString::from(format!("{head_id}-reply")),
                        crate::tr("Quote in your reply"),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Reply)
                    .icon_only(true)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.quote(&quoted, Some((key, at)), window, cx);
                    })),
                );
            if idle && s.through(at).is_some() && self.can_fork(s) {
                actions = actions.child(
                    CarbonButton::new(
                        SharedString::from(format!("{head_id}-fork")),
                        crate::tr("Branch off after this"),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Fork)
                    .icon_only(true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.fork_after(key, at, cx);
                    })),
                );
            }
        }
        div()
            .relative()
            .w_full()
            .group(group)
            .child(head)
            .child(actions)
    }

    fn handoff_menu(
        &self,
        s: &Session,
        prefix: &str,
        cx: &mut Context<Self>,
    ) -> Option<DropdownMenu> {
        let others = self.others(s.host, &s.meta.agent);
        if others.is_empty() {
            return None;
        }
        let key = s.key;
        let desk = cx.entity();
        let items: Vec<MenuItem> = others
            .into_iter()
            .map(|(id, other)| {
                let desk = desk.clone();
                MenuItem::item(other).on_select(move |window, cx| {
                    desk.update(cx, |this, cx| this.hand_off(key, &id, window, cx));
                })
            })
            .collect();
        Some(
            DropdownMenu::new(SharedString::from(format!("{prefix}-handoff")))
                .label(crate::tr("Continue with…"))
                .kind(DropdownMenuKind::Ghost)
                .size(DropdownMenuSize::Sm)
                .items(items),
        )
    }

    pub(super) fn worktree_removed(s: &Session) -> bool {
        matches!(
            &s.state,
            crate::session::State::Broken(why) if why.contains("worktree was removed")
        ) || (s.host == crate::hub::Host::HERE
            && s.meta.worktree.as_ref().is_some_and(|w| !w.path.exists()))
    }

    pub(super) fn ended(
        &self,
        s: &Session,
        i: usize,
        reason: StopReason,
        secs: u64,
        cx: &mut Context<Self>,
    ) -> Div {
        let took = when::took(std::time::Duration::from_secs(secs));
        let name = self.name_of(&s.meta.agent);
        let body: gpui::AnyElement = match reason {
            // A turn that ended as it should says nothing more: its
            // head says how long it took, its changes are under it.
            StopReason::EndTurn => div().into_any_element(),
            StopReason::Cancelled => NoteLine::new(
                NoteKind::Stopped,
                format!(
                    "{} · {}",
                    crate::tr("You stopped this turn"),
                    crate::tr_with("after %{took}", &[("took", &took)])
                ),
            )
            .into_any_element(),
            StopReason::Refusal => NoteLine::new(
                NoteKind::Error,
                crate::tr_with("%{name} refused to go on.", &[("name", &name)]),
            )
            .into_any_element(),
            other => {
                let words = crate::tr(if other == StopReason::MaxTokens {
                    "Stopped at the output limit."
                } else {
                    "Stopped at the turn's limit of requests."
                });
                let go = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        CarbonButton::new(
                            SharedString::from(format!("continue-{i}")),
                            crate::tr("Continue"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, _, _, cx| this.say("Continue", cx))),
                    )
                    .children(self.handoff_menu(s, &format!("continue-{i}"), cx));
                NoteLine::new(NoteKind::Limit, words)
                    .action(go)
                    .into_any_element()
            }
        };
        let checkpoint_err = s
            .turn_of(i)
            .and_then(|t| s.turns.get(t))
            .and_then(|t| t.checkpoint_error.as_deref());
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(body)
            .children(Self::turn_changes(s, i, cx))
            .when_some(checkpoint_err, |d, why| {
                let title = crate::tr("This turn can't be undone");
                let msg = crate::tr_with(
                    "Its files could not be checkpointed: %{why}",
                    &[("why", &why)],
                );
                let copy = format!("{title}\n{msg}");
                d.child(
                    ThreadErrorBanner::new(ThreadBannerKind::Warning, title)
                        .body(msg)
                        .action(copy_button(
                            SharedString::from(format!("ckpt-copy-{i}")),
                            copy,
                        )),
                )
            })
    }

    /// What went wrong in a turn; where it is a limit the agent hit,
    /// renders yellow `AlertVariant::Warning` (`ThreadStates`: `#ts-limit`)
    /// with inline scheduled-resume or retry actions and a `"Continue with…"`
    /// menu.
    pub(super) fn trouble_note(
        &self,
        s: &Session,
        i: usize,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = SharedString::from(format!("trouble-{}-{i}", s.key));
        let latest = !s.items[i..].iter().any(|x| matches!(x, Item::You(_)));
        if !latest || !text.to_lowercase().contains("limit") {
            return div().child(ui::trouble(id, text.to_owned()));
        }
        let key = s.key;
        let now = std::time::SystemTime::now();
        let short = self.short_name_of(&s.meta.agent);
        let title = crate::tr_with("%{name} stopped at its usage limit", &[("name", &short)]);
        let resuming = self
            .tasks_on(s.host)
            .and_then(|r| r.as_ref().ok())
            .and_then(|list| {
                list.iter().find(|t| {
                    t.same
                        && t.session == s.meta.id
                        && t.prompt == "Continue"
                        && matches!(t.schedule, crate::tasks::Schedule::Once(_))
                        && t.next.is_some()
                })
            });
        if let Some(task) = resuming {
            let (task_id, at) = (task.id, task.next.map(crate::store::time));
            let goes = at.map_or_else(
                || crate::tr("Goes on, as the limit resets. u0 put a one-time task in Scheduled tasks that says “Continue” in this thread then.").to_string(),
                |at| {
                    let clock = when::said_at(at, now, self.settings.twelve);
                    crate::tr_with(
                        "Goes on at %{clock}, as the limit resets. u0 put a one-time task in Scheduled tasks that says “Continue” in this thread then.",
                        &[("clock", &clock)],
                    ).to_string()
                },
            );
            let desk = cx.entity();
            return div().child(
                Alert::new(id)
                    .variant(AlertVariant::Warning)
                    .full_width(true)
                    .title(title)
                    .words(goes)
                    .action(
                        AlertAction::new(crate::tr("Don’t go on")).on_click(move |_, cx| {
                            desk.update(cx, |this, _| this.drop_task(task_id));
                        }),
                    ),
            );
        }
        let reset = when::reset_at(text, now);
        let desk_retry = cx.entity();
        let alert = Alert::new(id)
            .variant(AlertVariant::Warning)
            .full_width(true)
            .title(title)
            .words(if reset.is_some() {
                text.to_owned()
            } else {
                format!(
                    "{text}\n{}",
                    crate::tr(
                        "No reset time said, so nothing is scheduled. Usage › Subscription limits shows where each limit stands, where the agent says."
                    )
                )
            })
            .action(
                AlertAction::new(crate::tr("Try again"))
                    .on_click(move |_, cx| desk_retry.update(cx, |this, cx| this.say("Continue", cx))),
            );
        let mut extra = div().flex().flex_wrap().items_center().gap(px(4.));
        let mut has_extra = false;
        if let Some(at) = reset {
            has_extra = true;
            let clock = when::said_at(at, now, self.settings.twelve);
            extra = extra
                .child(
                    CarbonButton::new(
                        "limit-later",
                        crate::tr_with("Try again at %{clock}", &[("clock", &clock)]),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(move |this, _, _, cx| this.retry_at(key, at, cx))),
                )
                .child(
                    CarbonButton::new(
                        "limit-snooze",
                        crate::tr_with("Snooze till %{clock}", &[("clock", &clock)]),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.snooze(&[key], crate::desk::Later::At(at), cx);
                    })),
                );
        }
        if let Some(menu) = self.handoff_menu(s, "limit", cx) {
            has_extra = true;
            extra = extra.child(menu);
        }
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(alert)
            .when(has_extra, |d| d.child(extra))
    }

    /// The agent stopped / failed to start (`#ts-fail`), or the session's
    /// worktree was removed (`#ts-wt`).
    pub(super) fn broken(&self, s: &Session, why: &str, cx: &mut Context<Self>) -> Div {
        if Self::worktree_removed(s) {
            let wt_path = s
                .meta
                .worktree
                .as_ref()
                .map_or_else(|| s.meta.folder.clone(), |w| w.path.clone());
            let branch = s
                .meta
                .worktree
                .as_ref()
                .map(|w| w.branch.clone())
                .or_else(|| s.branch.clone())
                .unwrap_or_default();
            let place = Place::project_of(s);
            let btn_label = if branch.is_empty() {
                crate::tr("New thread")
            } else {
                crate::tr_with("New thread on %{branch}", &[("branch", &branch)])
            };
            let shown_wt = Desk::shown(&wt_path);
            let sentence = if branch.is_empty() {
                crate::tr_with("It was in %{path}.", &[("path", &"\x01p\x01")])
            } else {
                crate::tr_with(
                    "It was in %{path}. The branch %{branch} stays, and the thread stays readable.",
                    &[("path", &"\x01p\x01"), ("branch", &"\x01b\x01")],
                )
            };
            let mut inlines = Vec::new();
            for chunk in sentence.as_ref().split('\x01') {
                match chunk {
                    "p" => inlines.push(Inline::Code(shown_wt.clone().into())),
                    "b" => inlines.push(Inline::Code(branch.clone().into())),
                    "" => {}
                    plain => inlines.push(Inline::Text(plain.to_owned().into())),
                }
            }
            return div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    Alert::new(SharedString::from(format!("wt-gone-{}", s.key)))
                        .variant(AlertVariant::Info)
                        .full_width(true)
                        .title(crate::tr(
                            "Its worktree was removed. Start a new thread to go on.",
                        ))
                        .description_inlines(inlines),
                )
                .child(
                    div().child(
                        CarbonButton::new(
                            SharedString::from(format!("wt-new-{}", s.key)),
                            btn_label,
                        )
                        .variant(ButtonVariant::Primary)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Add)
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.new_in(place.clone(), window, cx);
                            },
                        )),
                    ),
                );
        }

        let name = self.name_of(&s.meta.agent);
        let title = crate::tr_with("%{name}: Failed to start.", &[("name", &name)]);
        let body = format!(
            "{why} {}",
            crate::tr("What you said is kept and sent once it starts.")
        );
        let copy = format!("{title}\n{body}");
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                ThreadErrorBanner::new(ThreadBannerKind::Error, title)
                    .body(body)
                    .action(copy_button(
                        SharedString::from(format!("broken-copy-{}", s.key)),
                        copy,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        CarbonButton::new("restart", crate::tr("Try again"))
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Renew)
                            .on_click(cx.listener(|this, _, window, cx| this.restart(window, cx))),
                    )
                    .child(
                        div()
                            .id("diagnose")
                            .flex()
                            .items_center()
                            .h(px(32.))
                            .px(px(12.))
                            .cursor_pointer()
                            .type_style(TypeStyle::BodyCompact01)
                            .text_color(theme::role(ColorRole::LinkPrimary))
                            .hover(gpui::Styled::underline)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_tab(crate::pages::Tab::Diagnostics, window, cx);
                            }))
                            .child(crate::tr("Open Diagnostics")),
                    ),
            )
    }

    /// The agent asks to be signed in before it opens the session (`#ts-sign`).
    pub(super) fn sign_in_card(&self, _faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let name = self.name_of(&s.meta.agent);
        let methods: Vec<(String, String)> = self
            .slot(s.host, &s.meta.agent)
            .into_iter()
            .flat_map(Slot::sign_ins)
            .map(|m: &agent_client_protocol::v1::schema::AuthMethod| {
                (m.id().0.to_string(), m.name().to_owned())
            })
            .collect();
        let busy = (self.signing.as_ref()).is_some_and(|(h, a)| s.of(*h, a));
        let mut buttons = div().flex().flex_wrap().items_center().gap(px(8.));
        if busy {
            buttons = buttons.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(Spin::new("signing-in").color(theme::role(ColorRole::Interactive)))
                    .child(
                        div()
                            .type_style(TypeStyle::BodyCompact01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(crate::tr("Waiting for the sign-in to finish")),
                    ),
            );
        } else {
            let host = s.host;
            for (n, (id, label)) in methods.into_iter().enumerate() {
                let agent = s.meta.agent.clone();
                let btn_label = if n == 0 && label.eq_ignore_ascii_case("sign in") {
                    crate::tr("Sign in").to_string()
                } else {
                    label
                };
                let mut btn = CarbonButton::new(SharedString::from(format!("auth-{n}")), btn_label)
                    .variant(if n == 0 {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ButtonSize::Sm)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.sign_in(host, &agent, &id, cx)),
                    );
                if n == 0 {
                    btn = btn.icon(CarbonIcon::Launch);
                }
                buttons = buttons.child(btn);
            }
        }
        let (host, agent) = (s.host, s.meta.agent.clone());
        buttons = buttons.child(
            CarbonButton::new("auth-retry", crate::tr("I’ve signed in"))
                .variant(ButtonVariant::Secondary)
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.retry_open(host, &agent, cx);
                })),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                Alert::new(SharedString::from(format!("sign-in-card-{}", s.key)))
                    .variant(AlertVariant::Warning)
                    .full_width(true)
                    .title(crate::tr_with("%{name} needs you to sign in", &[("name", &name)]))
                    .words(crate::tr_with(
                        "%{name} signs in with its own account; u0 never sees it. What you said is sent once you are in.",
                        &[("name", &name)],
                    )),
            )
            .child(buttons)
    }
}
