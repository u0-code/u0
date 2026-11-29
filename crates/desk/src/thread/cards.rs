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
    u0::thread::{
        CheckpointMarker, CheckpointMarkerTexts, NoteKind, NoteLine, TurnFooter, TurnFooterTexts,
    },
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
    fn turn_changes(
        &self,
        s: &Session,
        i: usize,
        cx: &mut Context<Self>,
    ) -> Option<u0ui::t3::chat::TurnChanges> {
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
        let key = s.key;
        let (review, open) = (cx.entity(), cx.entity());
        let mut card = TurnChanges::new(SharedString::from(format!("changes-{key}-{i}")), files)
            .review_variant(ButtonVariant::Ghost)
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
            .on_review(move |window, cx| {
                review.update(cx, |this, cx| {
                    this.focus_session(key, window, cx);
                    this.show_changes(crate::git::Scope::Turn(turn), cx);
                });
            })
            .on_open_file(move |path, window, cx| {
                open.update(cx, |this, cx| {
                    this.focus_session(key, window, cx);
                    this.show_changes(crate::git::Scope::Turn(turn), cx);
                    this.reveal_in_diff(std::path::Path::new(path.as_ref()), cx);
                });
            });
        if idle && !self.session_shut(s) {
            let desk = cx.entity();
            card = card.on_undo(move |window, cx| {
                desk.update(cx, |this, cx| this.ask_undo_in(key, turn, window, cx));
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
        use u0ui::t3::timeline::{AssistantMessage, AssistantMessageTexts};
        let after = s.items.get(you + 1..).unwrap_or(&[]);
        let end = after
            .iter()
            .position(|x| matches!(x, Item::You(_) | Item::Told(_)))
            .map_or(s.items.len(), |p| you + 1 + p);
        let turn_items = s.items.get(you + 1..end).unwrap_or(&[]);
        let secs = turn_items.iter().find_map(|x| match x {
            Item::Ended { secs, .. } => Some(*secs),
            _ => None,
        });
        let answer = (you + 1..end).rev().find_map(|k| match s.items.get(k) {
            Some(Item::Agent(text)) => Some((k, text.clone())),
            _ => None,
        });
        let mut who = self.short_name_of(&s.meta.agent);
        if let Some(model) = Self::option_name(s, &SessionConfigOptionCategory::Model) {
            who = format!("{who} · {model}");
        }
        let head_id = format!("said-{}-{you}", s.key);
        let mut head = AssistantMessage::new(SharedString::from(head_id))
            .mark(ui::mark(faces, &self.mark_of(&s.meta.agent), 16.))
            .model(who)
            .texts(AssistantMessageTexts {
                copy: crate::tr("Copy"),
                reply: crate::tr("Quote in your reply"),
                fork: crate::tr("Branch off after this"),
            });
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
        if let Some((at, text)) = answer {
            let key = s.key;
            let idle = matches!(
                s.state,
                crate::session::State::Idle | crate::session::State::Closed
            );
            let copy = text.clone();
            head = head.on_copy(move |_, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
            });
            if !self.session_shut(s) {
                let quoted = text;
                let desk_reply = cx.entity();
                head = head.on_reply(move |window, cx| {
                    desk_reply.update(cx, |this, cx| {
                        this.focus_session(key, window, cx);
                        this.quote(&quoted, Some((key, at)), window, cx);
                    });
                });
                if idle && s.through(at).is_some() && self.can_fork(s) {
                    let desk_fork = cx.entity();
                    head = head.on_fork(move |_, cx| {
                        desk_fork.update(cx, |this, cx| this.fork_after(key, at, cx));
                    });
                }
            }
        }
        head
    }

    fn handoff_menu(
        &self,
        s: &Session,
        prefix: &str,
        cx: &mut Context<Self>,
    ) -> Option<DropdownMenu> {
        if self.is_read_only_host(s.host) {
            return None;
        }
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

    pub(crate) fn worktree_removed(&self, s: &Session) -> bool {
        if s.meta.flags.archived && s.meta.worktree.is_some() {
            return false;
        }
        let removed_msg = crate::tr("Its worktree was removed. Start a new thread to go on.");
        matches!(
            &s.state,
            crate::session::State::Broken(why)
                if why.contains("worktree was removed") || why == removed_msg.as_ref()
        ) || ((s.meta.worktree.is_some() || s.meta.folder != s.meta.project)
            && self
                .held
                .get(&crate::desk::Place::folder_of(s))
                .is_some_and(|h| h.missing))
    }

    /// Whether `s` is shut for new turns and in-place mutations (read-only
    /// server, removed worktree, archived thread, or subagent child).
    pub(crate) fn session_shut(&self, s: &Session) -> bool {
        self.is_read_only_host(s.host)
            || self.worktree_removed(s)
            || s.meta.flags.archived
            || s.parent.is_some()
    }

    /// Whether `Page::Thread` is open on a non-shut session or unbegun start
    /// screen (even when a right-column pane is temporarily widened `whole`).
    pub(crate) fn can_write_in_thread(&self) -> bool {
        self.page == crate::desk::Page::Thread
            && self
                .session()
                .cloned()
                .or_else(|| self.unbegun())
                .is_some_and(|s| !self.session_shut(&s))
    }

    /// Whether the window currently mounts an editable composer (`Page::Thread`,
    /// not `whole`, with a non-shut session or unbegun start screen).
    pub(crate) fn has_writable_composer(&self) -> bool {
        !(self.panes.whole && self.session().is_some()) && self.can_write_in_thread()
    }

    pub(super) fn ended(
        &self,
        s: &Session,
        i: usize,
        reason: StopReason,
        secs: u64,
        cx: &mut Context<Self>,
    ) -> Div {
        let is_guest = self.is_read_only_host(s.host);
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
                let shut = self.session_shut(s);
                let can_handoff = !is_guest && !s.meta.flags.archived && s.parent.is_none();
                let mut line = NoteLine::new(NoteKind::Limit, words);
                if !shut || can_handoff {
                    let key = s.key;
                    let mut go = div().flex().flex_wrap().items_center().gap(px(2.));
                    if !shut {
                        go = go.child(
                            CarbonButton::new(
                                SharedString::from(format!("continue-{key}-{i}")),
                                crate::tr("Continue"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send_in(key, "Continue", cx);
                                },
                            )),
                        );
                    }
                    let handoff = can_handoff
                        .then(|| self.handoff_menu(s, &format!("continue-{key}-{i}"), cx))
                        .flatten();
                    if !shut || handoff.is_some() {
                        line = line.action(go.children(handoff));
                    }
                }
                line.into_any_element()
            }
        };
        let turn_ix = s.turn_of(i);
        let checkpoint_err = turn_ix
            .and_then(|t| s.turns.get(t))
            .and_then(|t| t.checkpoint_error.as_deref());
        let changes_card = self.turn_changes(s, i, cx);
        let idle = !matches!(
            s.state,
            crate::session::State::Working | crate::session::State::Opening
        );
        let earlier_turn = turn_ix.is_some_and(|t| t + 1 < s.turns.len());
        let checkpoint_marker = turn_ix
            .filter(|&t| {
                changes_card.is_none()
                    && checkpoint_err.is_none()
                    && earlier_turn
                    && s.turns.get(t).and_then(|m| m.before.as_ref()).is_some()
            })
            .map(|turn| {
                let mut marker = CheckpointMarker::new(
                    SharedString::from(format!("ckpt-{}-{i}", s.key)),
                    crate::tr("Checkpoint"),
                )
                .texts(CheckpointMarkerTexts {
                    restore: crate::tr("Restore to here"),
                    files: std::rc::Rc::new(|n| crate::tr_with(" · %{n} files", &[("n", &n)])),
                });
                if let Some(t) = s.time_of(i) {
                    marker = marker.time(when::clock(t, self.settings.twelve));
                }
                if idle && !self.session_shut(s) {
                    let key = s.key;
                    let desk = cx.entity();
                    marker = marker.on_restore(move |window, cx| {
                        desk.update(cx, |this, cx| this.ask_undo_in(key, turn, window, cx));
                    });
                }
                marker
            });

        let turn_start = (0..i)
            .rev()
            .find(|&k| matches!(s.items.get(k), Some(Item::You(_) | Item::Told(_))));
        let turn_answer =
            (turn_start.map_or(0, |u| u + 1)..i)
                .rev()
                .find_map(|k| match s.items.get(k) {
                    Some(Item::Agent(text)) => Some((k, text.clone())),
                    _ => None,
                });
        let footer = (self.settings.view == crate::settings::View::Verbose)
            .then_some(turn_answer)
            .flatten()
            .map(|(at, text)| {
                use agent_client_protocol::v1::schema::SessionConfigOptionCategory;
                let key = s.key;
                let mut foot =
                    TurnFooter::new(SharedString::from(format!("turnfoot-{}-{i}", s.key)))
                        .texts(TurnFooterTexts {
                            copy: crate::tr("Copy"),
                            fork: crate::tr("Branch off after this"),
                            retry: crate::tr("Try again"),
                        })
                        .on_copy(move |_, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                        });
                if let Some(model) = Self::option_name(s, &SessionConfigOptionCategory::Model) {
                    foot = foot.model(model);
                }
                if let Some(t) = s.time_of(i) {
                    foot = foot.time(when::clock(t, self.settings.twelve));
                }
                if idle && !self.session_shut(s) {
                    if s.through(at).is_some() && self.can_fork(s) {
                        let desk_fork = cx.entity();
                        foot = foot.on_fork(move |_, cx| {
                            desk_fork.update(cx, |this, cx| this.fork_after(key, at, cx));
                        });
                    }
                    if let Some(you_ix) =
                        turn_start.filter(|&u| matches!(s.items.get(u), Some(Item::You(_))))
                        && s.meta.id.is_some()
                    {
                        let desk_retry = cx.entity();
                        foot = foot.on_retry(move |window, cx| {
                            desk_retry.update(cx, |this, cx| {
                                this.rewind(key, you_ix, false, window, cx);
                            });
                        });
                    }
                }
                foot
            });

        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(body)
            .children(changes_card)
            .children(checkpoint_marker)
            .children(footer)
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
                            SharedString::from(format!("ckpt-copy-{}-{i}", s.key)),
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
        let latest = !s
            .items
            .get(i..)
            .unwrap_or(&[])
            .iter()
            .any(|x| matches!(x, Item::You(_)));
        let low = text.to_lowercase();
        let is_limit = low.contains("limit") || low.contains("quota") || low.contains("rate");
        if !latest || !is_limit {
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
        let is_guest = self.is_read_only_host(s.host);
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
            let mut alert = ui::alert(id, AlertVariant::Warning)
                .title(title)
                .words(goes);
            if !is_guest {
                let host = s.host;
                let desk = cx.entity();
                alert = alert.action(AlertAction::new(crate::tr("Don’t go on")).on_click(
                    move |_, cx| {
                        desk.update(cx, |this, _| this.drop_task_on(host, task_id));
                    },
                ));
            }
            return div().child(alert);
        }
        let reset = when::reset_at(text, now);
        let mut alert = ui::alert(id, AlertVariant::Warning)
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
            });
        if self.session_shut(s) {
            return div().child(alert);
        }
        let desk_retry = cx.entity();
        alert = alert.action(
            AlertAction::new(crate::tr("Try again")).on_click(move |_, cx| {
                desk_retry.update(cx, |this, cx| this.send_in(key, "Continue", cx));
            }),
        );
        let mut extra = div().flex().flex_wrap().items_center().gap(px(4.));
        let mut has_extra = false;
        if let Some(at) = reset {
            has_extra = true;
            let clock = when::said_at(at, now, self.settings.twelve);
            extra = extra
                .child(
                    CarbonButton::new(
                        SharedString::from(format!("limit-later-{key}-{i}")),
                        crate::tr_with("Try again at %{clock}", &[("clock", &clock)]),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(move |this, _, _, cx| this.retry_at(key, at, cx))),
                )
                .child(
                    CarbonButton::new(
                        SharedString::from(format!("limit-snooze-{key}-{i}")),
                        crate::tr_with("Snooze till %{clock}", &[("clock", &clock)]),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.snooze(&[key], crate::desk::Later::At(at), cx);
                    })),
                );
        }
        if let Some(menu) = self.handoff_menu(s, &format!("limit-{key}-{i}"), cx) {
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
        let is_guest = self.is_read_only_host(s.host);
        if self.worktree_removed(s) {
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
                .when(!is_guest, |d| {
                    d.child(
                        div().child(
                            CarbonButton::new(
                                SharedString::from(format!("wt-new-{}", s.key)),
                                btn_label,
                            )
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Add)
                            .on_click({
                                let br = branch.clone();
                                cx.listener(move |this, _, window, cx| {
                                    let br = br.clone();
                                    this.begin_about(
                                        place.clone(),
                                        None,
                                        std::rc::Rc::new(move |d, _, cx| {
                                            if !br.is_empty()
                                                && let Some(dk) = d.current
                                                && let Some(ds) =
                                                    d.sessions.at_mut(dk).filter(|ds| ds.is_draft())
                                            {
                                                ds.begin =
                                                    Some(crate::session::Begin::Branch(br.clone()));
                                                ds.wants_worktree = true;
                                                cx.notify();
                                            }
                                        }),
                                        window,
                                        cx,
                                    );
                                })
                            }),
                        ),
                    )
                });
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
            .when(!is_guest, |d| {
                let (key, host) = (s.key, s.host);
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            CarbonButton::new(
                                SharedString::from(format!("restart-{key}")),
                                crate::tr("Try again"),
                            )
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Renew)
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.restart_in(key, window, cx);
                                },
                            )),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("diagnose-{key}")))
                                .flex()
                                .items_center()
                                .h(px(32.))
                                .px(px(12.))
                                .cursor_pointer()
                                .type_style(TypeStyle::BodyCompact01)
                                .text_color(theme::role(ColorRole::LinkPrimary))
                                .hover(gpui::Styled::underline)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_settings_host(host);
                                    this.open_tab(crate::pages::Tab::Diagnostics, window, cx);
                                }))
                                .child(crate::tr("Open Diagnostics")),
                        ),
                )
            })
    }

    /// The agent asks to be signed in before it opens the session (`#ts-sign`).
    pub(super) fn sign_in_card(&self, _faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let name = self.name_of(&s.meta.agent);
        let alert = Alert::new(SharedString::from(format!("sign-in-card-{}", s.key)))
            .variant(AlertVariant::Warning)
            .full_width(true)
            .title(crate::tr_with("%{name} needs you to sign in", &[("name", &name)]))
            .words(crate::tr_with(
                "%{name} signs in with its own account; u0 never sees it. What you said is sent once you are in.",
                &[("name", &name)],
            ));
        if let Some(guest_host) = self
            .machine(s.host)
            .filter(|_| self.is_read_only_host(s.host))
            .map(|m| m.name.clone())
        {
            return div().flex().flex_col().gap(px(8.)).child(alert).child(
                div()
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(crate::tr_with(
                        "Waiting for %{host} to sign in.",
                        &[("host", &guest_host)],
                    )),
            );
        }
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
        let key = s.key;
        if busy {
            buttons = buttons.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        Spin::new(SharedString::from(format!("signing-in-{key}")))
                            .color(theme::role(ColorRole::Interactive)),
                    )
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
                let mut btn =
                    CarbonButton::new(SharedString::from(format!("auth-{key}-{n}")), btn_label)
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
            CarbonButton::new(
                SharedString::from(format!("auth-retry-{key}")),
                crate::tr("I’ve signed in"),
            )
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
            .child(alert)
            .child(buttons)
    }
}
