//! Carbon `ThreadComposer` (`ThreadComposer.dc.html` and `ComposerStates.dc.html`):
//! notices (`ComposerBannerStack`), changed-files bar, `/` and `@` suggestion
//! menu (`ComposerCommandMenu`), queued follow-ups (`.tc-later`), live
//! dictation bar (`.tc-dict`), attached/mentioned pills (`.tc-chips`), the
//! square `field-01` message box with 32px context/attachment chips, ghost
//! suggestion (`Tab` to accept), and the 40px Carbon footer (`+`, model,
//! effort, mode, context meter, dictation and `ComposerPrimaryActions`).

use gpui::component::{
    Sizable as _,
    input::{Enter, Escape, IndentInline, MoveDown, MoveUp, Textarea, TextareaState},
    menu::{PopupMenu, PopupMenuItem},
    popover::Popover,
    progress::ProgressCircle,
    speech::{SpeechError, SpeechEvent, SpeechStatus},
};
use gpui::{
    AnyElement, AppContext as _, Context, Div, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use u0ui::{
    components::{
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        dialog::{Dialog, DialogSize},
        form::FieldSize,
        input::Input as CarbonInput,
        kbd::Kbd,
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::composer::{
        AttachmentImage, AttachmentImageState, AttachmentTexts, BannerKind, CommandMenuItem,
        CommandMenuSection, ComposerAttachmentStrip, ComposerBanner, ComposerBannerStack,
        ComposerCommandMenu, ComposerPrimaryActions, ComposerState, ContextChip, ContextChipKind,
        PrimaryActionTexts, ReadOnlyComposerBar, VoiceInputPill, VoiceState, VoiceTexts,
    },
    t3::timeline::{WorkingIndicator, WorkingState},
    theme::LayerLevel,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::composer::{
        ChipKind, ComposerChip, MentionGroup, MentionItem, MentionKind, MentionList,
        MentionListTexts,
    },
};

use crate::{
    desk::{Desk, Popup, mention},
    fonts::Faces,
    keys::{EditQueued, SendAside, Stash},
    session::{Context as TextKind, Session, State},
    theme, ui,
};

impl Desk {
    /// Carbon `ThreadComposer`: notices and menus above, `.tc` stack in the
    /// middle, and stash/later controls underneath. On the New Thread page,
    /// `Desk::thread` embeds `composer_inner` undocked inside the top-down
    /// column, so the bottom dock stays empty.
    pub(crate) fn composer(
        &self,
        faces: &Faces,
        column: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if self.is_new_thread_page() {
            return div();
        }
        self.composer_inner(faces, column, true, window, cx)
    }

    pub(super) fn composer_inner(
        &self,
        faces: &Faces,
        column: f32,
        docked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let unbegun = self.unbegun();
        let Some(s) = self.session().or(unbegun.as_ref()) else {
            return div();
        };
        if let Some(shut) = self.shut(faces, s, column, window, cx) {
            return shut;
        }
        let name = self.name_of(&s.meta.agent);
        let short_name = self.short_name_of(&s.meta.agent);
        let working = matches!(s.state, State::Working | State::Opening);
        let waiting_approval = s.waiting().is_some();
        let suggested = self.suggestion(s.key, cx).map(SharedString::from);
        let offline = self
            .machine(s.host)
            .filter(|m| m.up != crate::hub::Up::On)
            .map(|m| m.name.clone());
        let placeholder = if let Some(server) = offline {
            crate::tr_with("Sent once %{name} is back", &[("name", &server)])
        } else if suggested.is_some() {
            SharedString::default()
        } else if waiting_approval {
            crate::tr("Answer the card above, or reply with a note")
        } else if s.eliciting().is_some() {
            crate::tr("Add a note to your answer, or reply in your own words")
        } else if !working && !s.items.is_empty() && s.planning() {
            crate::tr("Ask for changes to the plan")
        } else if working {
            crate::tr("Waits its turn, or ⇧⌘↵ steers")
        } else if s.items.is_empty() {
            crate::tr("Ask for a change. @ to mention, / for commands")
        } else {
            crate::tr_with(
                "Reply to %{name}. @ to mention, / for commands",
                &[("name", &short_name)],
            )
        };
        self.composer.input.update(cx, |i, cx| {
            if *i.presentation().placeholder() != placeholder {
                i.set_placeholder(placeholder, window, cx);
            }
        });

        let focused =
            gpui::Focusable::focus_handle(self.composer.input.read(cx), cx).is_focused(window);
        let offers = self.offers_menu(s, &short_name, column, cx);
        let has_offers = offers.is_some();
        let banners = self.banners_above(s, &name, column, cx);

        let mut root = div()
            .flex()
            .flex_col()
            .when(docked, |d| d.flex_none().items_center().pb(px(16.)))
            .when(!docked, gpui::Styled::w_full)
            .when(self.current.is_none(), |d| {
                d.capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                    this.begin_unbegun(window, cx);
                }))
            })
            .children(self.children_asking(faces, s, column, cx))
            .children(banners)
            .children(offers)
            .children(Self::planning_strip(faces, s, &short_name, column, cx));
        if docked {
            root = root.children(self.workspace_strip(faces, s, column, cx));
        }
        root.child(self.tc_stack(
            faces,
            s,
            &short_name,
            column,
            focused,
            has_offers,
            suggested,
            window,
            cx,
        ))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "the composer stack coordinates session, focus, offer guard and ghost suggestion"
    )]
    fn tc_stack(
        &self,
        faces: &Faces,
        s: &Session,
        agent_name: &str,
        column: f32,
        focused: bool,
        has_offers: bool,
        suggested: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let ctx_strip = self.attached_row(cx);
        let has_ctx = ctx_strip.is_some();
        let pad_top = if has_ctx { 10. } else { 16. };
        let frame = theme::role(if focused {
            ColorRole::Focus
        } else {
            ColorRole::BorderSubtle01
        });
        let suggest_overlay = suggested.map(|next| {
            let accept_text = next.to_string();
            div()
                .id("composer-suggest")
                .absolute()
                .top(px(pad_top))
                .left(px(16.))
                .right(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_text()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.composer.suggested = None;
                    this.put_line(&accept_text, window, cx);
                    let fh = gpui::Focusable::focus_handle(this.composer.input.read(cx), cx);
                    window.focus(&fh, cx);
                }))
                .child(
                    ui::text(faces, next)
                        .min_w(px(0.))
                        .truncate()
                        .italic()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(theme::role(ColorRole::TextSecondary)),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(12.))
                        .text_color(theme::role(ColorRole::TextHelper))
                        .child(Kbd::new("Tab"))
                        .child(crate::tr("to accept")),
                )
        });

        let dictate: AnyElement = {
            let active = self.dictation.is_some();
            let desk_mic = cx.entity();
            CarbonButton::new(
                "composer-mic",
                crate::keys::hint(cx, &crate::tr("Dictate"), "dictate"),
            )
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .icon(if active {
                CarbonIcon::StopFilled
            } else {
                CarbonIcon::Microphone
            })
            .icon_only(true)
            .on_click(move |_, window, cx| {
                desk_mic.update(cx, |this, cx| {
                    if this.dictation.is_some() {
                        this.finish_dictation(cx);
                    } else {
                        this.dictate(window, cx);
                    }
                });
            })
            .into_any_element()
        };

        let foot_left = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .min_w(px(0.))
            .overflow_hidden()
            .child(self.add_menu(s, cx))
            .child(self.model_chip(faces, s, cx))
            .children(self.effort_chip(s, cx))
            .children(self.mode_chip(faces, s, cx));

        let foot_right = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .children(self.context_meter(faces, s, cx))
            .child(dictate)
            .child(self.primary_actions(s, has_offers, cx));

        let box_el = div()
            .id("composer")
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(0.))
            .bg(theme::role(ColorRole::Field01))
            .when(focused, gpui::Styled::border_2)
            .when(!focused, gpui::Styled::border_1)
            .border_color(frame)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_drop(
                cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                    this.drop_files(paths.paths(), window, cx);
                }),
            )
            .on_drop(
                cx.listener(|this, d: &crate::sidebar::Dragged, window, cx| {
                    this.drop_session(d.key, window, cx);
                }),
            )
            .children(self.replying_row(faces, cx))
            .children(ctx_strip)
            .children(self.note_row(faces, cx))
            .child(
                div()
                    .relative()
                    .min_h(px(72.))
                    .pt(px(pad_top - 2.))
                    .pb(px(8.))
                    .px(px(16.))
                    .child(self.composer_line(cx))
                    .children(suggest_overlay),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .min_h(px(40.))
                    .px(px(8.))
                    .pb(px(8.))
                    .child(foot_left)
                    .child(foot_right),
            );

        let working = matches!(s.state, State::Working | State::Opening)
            && s.waiting().is_none()
            && s.eliciting().is_none();
        let working_indicator = working.then(|| {
            let secs = s.since.map_or(0, |t| t.elapsed().as_secs());
            let (st, label) = active_work_label(s);
            let mut ind =
                WorkingIndicator::new(SharedString::from(format!("working-{}", s.key)), st, secs)
                    .hint(crate::tr("Esc"), crate::tr("to interrupt"));
            if let Some(lbl) = label {
                ind = ind.label(lbl);
            }
            ind
        });

        div()
            .flex()
            .flex_col()
            .w(px(column))
            .gap(px(8.))
            .children(working_indicator)
            .children(self.queued_list(s, agent_name, cx))
            .children(self.dictation_row(window, cx))
            .children(self.mention_chips(faces, s, cx))
            .child(box_el)
    }

    /// `.tc-dict` (`VoiceInputPill`): Apple's on-device speech bar, the Writer
    /// tidying punctuation and names, or `.tc-dict--failed` when recognition fails.
    fn dictation_row(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<VoiceInputPill> {
        let speech = &self.speech.as_ref()?.state;
        let err_state = window.use_keyed_state("dictation-error", cx, |_, _| None::<SharedString>);
        let sub_state =
            window.use_keyed_state("dictation-error-sub", cx, |_, _| None::<Subscription>);
        if sub_state.read(cx).is_none() {
            let err_target = err_state.clone();
            let sub = cx.subscribe(speech, move |_, _, ev, cx| match ev {
                SpeechEvent::Started => {
                    err_target.update(cx, |slot, cx| {
                        if slot.take().is_some() {
                            cx.notify();
                        }
                    });
                }
                SpeechEvent::Error(why) => {
                    let msg = match why {
                        SpeechError::PermissionDenied => crate::tr(
                            "Not heard — u0 may not use speech recognition. Allow Speech Recognition and Microphone in System Settings › Privacy & Security.",
                        ),
                        SpeechError::Unsupported => crate::tr(
                            "Not heard — Language not on this Mac: add it in System Settings › Keyboard › Dictation.",
                        ),
                        other => crate::tr_with("Not heard — %{why}", &[("why", &other)]),
                    };
                    err_target.update(cx, |slot, cx| {
                        *slot = Some(msg);
                        cx.notify();
                    });
                }
                _ => {}
            });
            sub_state.update(cx, |slot, _| *slot = Some(sub));
        }

        if self.dictation.is_none() {
            let failed = err_state.read(cx).clone()?;
            let dismiss_state = err_state;
            return Some(
                VoiceInputPill::new("dictation", VoiceState::Error)
                    .error(failed)
                    .texts(VoiceTexts {
                        dismiss: crate::tr("Dismiss"),
                        ..VoiceTexts::default()
                    })
                    .on_cancel(move |_, cx| {
                        dismiss_state.update(cx, |slot, cx| {
                            *slot = None;
                            cx.notify();
                        });
                    }),
            );
        }

        let d = self.dictation.as_ref()?;
        let listening = speech.read(cx).status() == SpeechStatus::Recording;
        let state = if d.cleaning.is_some() {
            VoiceState::Cleaning
        } else if listening {
            VoiceState::Recording
        } else {
            VoiceState::Starting
        };
        let recording = if d.heard.is_empty() || !self.settings.voice.live_words {
            crate::tr("Listening")
        } else {
            SharedString::from(d.heard.clone())
        };
        let stop_label = SharedString::from(crate::keys::hint(cx, &crate::tr("Stop"), "dictate"));
        let (desk_stop, desk_cancel) = (cx.entity(), cx.entity());
        Some(
            VoiceInputPill::new("dictation", state)
                .texts(VoiceTexts {
                    recording,
                    starting: crate::tr("Waiting for speech recognition…"),
                    cleaning: crate::tr("Tidying"),
                    discard: crate::tr("Cancel"),
                    stop: stop_label,
                    ..VoiceTexts::default()
                })
                .on_stop(move |_, cx| {
                    desk_stop.update(cx, Desk::finish_dictation);
                })
                .on_cancel(move |window, cx| {
                    desk_cancel.update(cx, |this, cx| this.cancel_dictation(window, cx));
                }),
        )
    }

    /// `.tc-chips` (`ThreadComposer.dc.html`): extra folders (`s.meta.also`)
    /// and `@` mentions currently named in the composer line.
    fn mention_chips(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Option<Div> {
        use crate::desk::mention::Offer;
        let typed = self.composer.input.read(cx).value().to_string();
        let draft = s.is_draft();
        let key = s.key;
        let mut pills: Vec<AnyElement> = Vec::new();

        for (n, folder) in s.meta.also.iter().enumerate() {
            let label = Desk::shown(folder);
            let remove_label = crate::tr_with("Remove %{name}", &[("name", &label)]);
            pills.push(tc_pill(
                faces,
                SharedString::from(format!("tc-also-{n}")),
                CarbonIcon::Folder,
                label,
                draft.then(|| {
                    let desk = cx.entity();
                    (
                        remove_label,
                        Box::new(move |_: &mut Window, cx: &mut gpui::App| {
                            desk.update(cx, |this, cx| {
                                if let Some(sess) = this.sessions.at_mut(key)
                                    && n < sess.meta.also.len()
                                {
                                    sess.meta.also.remove(n);
                                }
                                cx.notify();
                            });
                        }) as Box<dyn Fn(&mut Window, &mut gpui::App)>,
                    )
                }),
            ));
        }

        if self.settings.rich_composer
            && self.settings.composer_context == crate::settings::ComposerContext::Chips
        {
            for (n, m) in self.composer.mentions.iter().enumerate() {
                if !typed.contains(&m.token) {
                    continue;
                }
                let (icon, label) = match &m.what {
                    Offer::File(f) => (CarbonIcon::Document, f.clone()),
                    Offer::Session { title, .. } => (CarbonIcon::Chat, ui::fit(title, 32)),
                    Offer::Pr { number, title } => (
                        CarbonIcon::PullRequest,
                        format!("#{number} {}", ui::fit(title, 24)),
                    ),
                    Offer::Issue {
                        number, key, title, ..
                    } => {
                        let tag = key
                            .as_deref()
                            .map_or_else(|| format!("#{number}"), str::to_owned);
                        (CarbonIcon::Ticket, format!("{tag} {}", ui::fit(title, 24)))
                    }
                    Offer::Model { label, .. } => (CarbonIcon::Bot, format!("@{label}")),
                    Offer::Command { .. } | Offer::Own { .. } => continue,
                };
                let remove_label = crate::tr_with("Remove %{name}", &[("name", &label)]);
                let tok = m.token.clone();
                let desk = cx.entity();
                pills.push(tc_pill(
                    faces,
                    SharedString::from(format!("tc-mention-{n}")),
                    icon,
                    label,
                    Some((
                        remove_label,
                        Box::new(move |window: &mut Window, cx: &mut gpui::App| {
                            desk.update(cx, |this, cx| {
                                let cur = this.composer.input.read(cx).value().to_string();
                                let cleaned = cur
                                    .replace(&format!("{tok} "), "")
                                    .replace(&tok, "")
                                    .trim_start()
                                    .to_owned();
                                this.put_line(&cleaned, window, cx);
                                if n < this.composer.mentions.len() {
                                    this.composer.mentions.remove(n);
                                }
                                cx.notify();
                            });
                        }),
                    )),
                ));
            }
        }

        (!pills.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.))
                .children(pills)
        })
    }

    /// The multi-line input itself, preserving all keyboard actions and paste
    /// handling (`Stash`, `SendAside`, `EditQueued`, list continuation, `Tab`
    /// suggestion accept, `Escape`, `↑`/`↓` prompt recall, image/long paste).
    fn composer_line(&self, cx: &mut Context<Self>) -> Div {
        let desk = cx.entity().downgrade();
        let prompt_face = crate::fonts::faces(cx).prompt.clone();
        div()
            .font_family(prompt_face)
            .text_size(px(crate::style::text_size()))
            .key_context(mention::CONTEXT)
            .on_action(cx.listener(|this, _: &Stash, window, cx| this.stash_typed(window, cx)))
            .on_action(cx.listener(|this, _: &SendAside, window, cx| {
                let queued = this.session().is_some_and(|s| {
                    matches!(s.state, State::Working | State::Opening) && !s.meta.queued.is_empty()
                });
                if this.typed(cx).is_empty() && queued {
                    this.steer(0, cx);
                } else {
                    this.send_typed(true, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &EditQueued, _, cx| {
                let queued = this
                    .session()
                    .and_then(|s| s.meta.queued.last().cloned().map(|q| (s.key, q)));
                if this.composer.input.read(cx).cursor() == 0
                    && let Some((key, was)) = queued
                {
                    this.composer.editing_queued = Some((key, was));
                    cx.notify();
                } else {
                    cx.propagate();
                }
            }))
            .capture_action(cx.listener(|this, enter: &Enter, window, cx| {
                let breaks = !enter.secondary && (enter.shift || !this.return_sends(cx));
                if this.settings.rich_composer && breaks && this.continue_list(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if let Some(key) = this.current
                    && let Some(next) = this.suggestion(key, cx).map(str::to_owned)
                {
                    this.composer.suggested = None;
                    this.put_line(&next, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.dictation.is_some() {
                    this.cancel_dictation(window, cx);
                    cx.stop_propagation();
                } else if this.composer.editing_queued.is_some() {
                    this.drop_queue_edit(cx);
                    this.put_line("", window, cx);
                    cx.notify();
                    cx.stop_propagation();
                } else if this.composer.noting.take().is_some()
                    || this.composer.previewing_chip.take().is_some()
                    || this.composer.held.take().is_some()
                {
                    cx.notify();
                    cx.stop_propagation();
                } else if this.current.and_then(|k| this.suggestion(k, cx)).is_some() {
                    this.composer.suggested = None;
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if this.recall(-1, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.recall(1, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(
                Textarea::new(&self.composer.input)
                    .small()
                    .appearance(false)
                    .on_paste(move |item, window, cx| {
                        !window.modifiers().shift
                            && desk
                                .update(cx, |this, cx| this.paste(item, window, cx))
                                .unwrap_or(false)
                    }),
            )
    }

    fn suggestion<'a>(&'a self, key: u64, cx: &gpui::App) -> Option<&'a str> {
        let (k, next) = self.composer.suggested.as_ref()?;
        (*k == key && self.composer.input.read(cx).value().is_empty()).then_some(next.as_str())
    }

    /// Read-only composer bar (`ReadOnlyComposerBar`) for removed-worktree,
    /// archived, or subagent threads, and the Guest suggestion/read-only dock
    /// (`Guest.dc.html` `.gv-pend` + Carbon `InputGroup`).
    fn shut(
        &self,
        faces: &Faces,
        s: &Session,
        column: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if let Some(m) = self
            .machine(s.host)
            .filter(|m| m.host != crate::hub::Host::HERE && m.scope == crate::access::Scope::Read)
            .or_else(|| self.guest_machine())
        {
            return Some(self.guest_composer_dock(faces, s, &m.name.clone(), column, window, cx));
        }
        let bar = if Desk::worktree_removed(s) {
            ReadOnlyComposerBar::new(s.meta.title.clone())
                .status(crate::tr("Read only · its worktree was removed"))
        } else if s.meta.flags.archived {
            let key = s.key;
            let desk = cx.entity();
            ReadOnlyComposerBar::new(crate::tr("Archived. Restore it to write in it again."))
                .action(
                    CarbonButton::new("restore", crate::tr("Restore"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            desk.update(cx, |this, cx| this.restore(key, cx));
                        }),
                )
        } else {
            let up = s.parent?;
            let parent = self
                .sessions
                .at(up)
                .map(|p| ui::fit(&p.meta.title, 40))
                .unwrap_or_default();
            let desk = cx.entity();
            ReadOnlyComposerBar::new(crate::tr_with(
                "A subagent of “%{parent}”: it answers to it.",
                &[("parent", &parent)],
            ))
            .action(
                CarbonButton::new("to-parent", crate::tr("Back to it"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, window, cx| {
                        desk.update(cx, |this, cx| this.show(up, window, cx));
                    }),
            )
        };
        Some(
            div()
                .flex()
                .flex_none()
                .justify_center()
                .pb(px(18.))
                .child(div().flex().flex_col().gap(px(8.)).w(px(column)).child(bar)),
        )
    }

    #[allow(
        clippy::too_many_lines,
        reason = "renders Guest.dc.html working row, .gv-pend suggestion card, InputGroup, and read-only caption"
    )]
    fn guest_composer_dock(
        &self,
        faces: &Faces,
        s: &Session,
        host_name: &str,
        column: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let pending_state = window.use_keyed_state(
            SharedString::from(format!("guest-suggest-pending-{}", s.key)),
            cx,
            |_, _| None::<(SharedString, SharedString)>,
        );
        let input_placeholder =
            crate::tr_with("Suggest a message to %{host}…", &[("host", &host_name)]);
        let guest_input = window
            .use_keyed_state(
                SharedString::from(format!("guest-suggest-input-{}", s.key)),
                cx,
                |w, cx| {
                    cx.new(|cx| {
                        TextareaState::new(w, cx)
                            .auto_grow(1, 5)
                            .placeholder(input_placeholder.clone())
                    })
                },
            )
            .read(cx)
            .clone();
        let obs_state = window.use_keyed_state(
            SharedString::from(format!("guest-suggest-obs-{}", s.key)),
            cx,
            |_, _| false,
        );
        if !*obs_state.read(cx) {
            obs_state.update(cx, |v, _| *v = true);
            cx.observe(&guest_input, |_, _, cx| cx.notify()).detach();
        }

        let working = matches!(s.state, State::Working | State::Opening)
            && s.waiting().is_none()
            && s.eliciting().is_none();
        let working_row = working.then(|| {
            let secs = s.since.map_or(0, |t| t.elapsed().as_secs());
            let (st, label) = active_work_label(s);
            let mut ind = WorkingIndicator::new(
                SharedString::from(format!("guest-working-{}", s.key)),
                st,
                secs,
            );
            if let Some(lbl) = label {
                ind = ind.label(lbl);
            }
            ind
        });

        let pending = pending_state.read(cx).clone();
        let pend_card = pending.as_ref().map(|(at_time, text)| {
            let withdraw_state = pending_state.clone();
            let restore_input = guest_input.clone();
            let restore_text = text.to_string();
            div()
                .flex()
                .w_full()
                .bg(theme::role(ColorRole::Background))
                .border_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(
                    div()
                        .w(px(3.))
                        .flex_none()
                        .self_stretch()
                        .bg(theme::role(ColorRole::BorderStrong01)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(8.))
                        .py(px(12.))
                        .pl(px(13.))
                        .pr(px(4.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextSecondary))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::role(ColorRole::TextPrimary))
                                        .child(crate::tr("Your suggestion")),
                                )
                                .child(
                                    Badge::new(crate::tr("Later"))
                                        .size(BadgeSize::Sm)
                                        .variant(BadgeVariant::Gray),
                                )
                                .child(crate::tr_with(
                                    "%{time} · waiting for %{host} to take it on that Mac",
                                    &[("time", at_time), ("host", &host_name)],
                                ))
                                .child(div().flex_1())
                                .child(
                                    CarbonButton::new("guest-withdraw", crate::tr("Withdraw"))
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Sm)
                                        .on_click(move |_, w, cx| {
                                            withdraw_state.update(cx, |slot, cx| {
                                                *slot = None;
                                                cx.notify();
                                            });
                                            restore_input.update(cx, |inp, cx| {
                                                inp.set_value(restore_text.clone(), w, cx);
                                            });
                                        }),
                                ),
                        )
                        .child(
                            ui::text(faces, text.clone())
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .text_color(theme::role(ColorRole::TextPrimary)),
                        ),
                )
        });

        let has_pending = pending.is_some();
        let input_group = if has_pending {
            div()
                .flex()
                .flex_col()
                .w_full()
                .bg(theme::role(ColorRole::Field01))
                .border_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(
                    div()
                        .min_h(px(64.))
                        .px(px(16.))
                        .py(px(12.))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(theme::role(ColorRole::TextDisabled))
                        .child(crate::tr_with(
                            "One suggestion at a time. You can write the next one after %{host} answers.",
                            &[("host", &host_name)],
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_h(px(40.))
                        .px(px(8.))
                        .border_t_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .child(
                            CarbonButton::new("guest-attach", crate::tr("Attach"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::Add)
                                .disabled(true),
                        )
                        .child(
                            div()
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextDisabled))
                                .child(crate::tr("Up to 4 files · 10 MB")),
                        )
                        .child(div().flex_1())
                        .child(
                            CarbonButton::new("guest-send-disabled", crate::tr("Send"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .disabled(true),
                        ),
                )
        } else {
            let typed_val = guest_input.read(cx).value().trim().to_string();
            let send_disabled = typed_val.is_empty();
            let send_state = pending_state;
            let clear_input = guest_input.clone();
            let twelve = self.settings.twelve;
            div()
                .flex()
                .flex_col()
                .w_full()
                .bg(theme::role(ColorRole::Field01))
                .border_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(
                    div().min_h(px(64.)).px(px(16.)).py(px(12.)).child(
                        u0ui::components::textarea::Textarea::new(
                            "guest-suggest-box",
                            &guest_input,
                        )
                        .layer(LayerLevel::One),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_h(px(40.))
                        .px(px(8.))
                        .border_t_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .child(
                            CarbonButton::new("guest-attach", crate::tr("Attach"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::Add)
                                .disabled(true),
                        )
                        .child(
                            div()
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextHelper))
                                .child(crate::tr("Up to 4 files · 10 MB")),
                        )
                        .child(div().flex_1())
                        .child(
                            CarbonButton::new("guest-send", crate::tr("Send"))
                                .variant(ButtonVariant::Primary)
                                .size(ButtonSize::Sm)
                                .disabled(send_disabled)
                                .on_click(move |_, w, cx| {
                                    let msg = clear_input.read(cx).value().trim().to_string();
                                    if msg.is_empty() {
                                        return;
                                    }
                                    let stamp = SharedString::from(crate::when::clock(
                                        std::time::SystemTime::now(),
                                        twelve,
                                    ));
                                    send_state.update(cx, |slot, cx| {
                                        *slot = Some((stamp, SharedString::from(msg)));
                                        cx.notify();
                                    });
                                    clear_input.update(cx, |inp, cx| inp.set_value("", w, cx));
                                }),
                        ),
                )
        };

        let caption = crate::tr_with(
            "Read only: you watch the threads, diffs and files of %{host}'s projects, and change nothing. Permission cards, terminals and settings stay with %{host}.",
            &[("host", &host_name)],
        );
        div().flex().flex_none().justify_center().pb(px(16.)).child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .w(px(column))
                .children(working_row)
                .children(pend_card)
                .child(input_group)
                .child(
                    div()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextHelper))
                        .child(caption),
                ),
        )
    }

    /// Context window meter (`14px` ring + tabular `%`), or red character
    /// count when over `mention::LIMIT`.
    fn context_meter(&self, faces: &Faces, s: &Session, cx: &gpui::App) -> Option<AnyElement> {
        let chars = self.typed(cx).chars().count();
        if chars > mention::LIMIT {
            let text = format!("{}k / {}k", chars / 1000, mention::LIMIT / 1000);
            return Some(
                div()
                    .id("context-over")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .px(px(6.))
                    .child(
                        div()
                            .size(px(10.))
                            .rounded_full()
                            .bg(theme::role(ColorRole::SupportError)),
                    )
                    .child(
                        ui::mono(faces, text)
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::role(ColorRole::TextPrimary)),
                    )
                    .into_any_element(),
            );
        }
        let u = s.usage.as_ref().filter(|u| u.size > 0)?;
        let share = (u.used as f32 / u.size as f32).clamp(0., 1.);
        let pct = (share * 100.).round() as u32;
        Some(
            div()
                .id("context-used")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(5.))
                .px(px(6.))
                .h(px(32.))
                .child(
                    ProgressCircle::new("context-ring")
                        .value(share * 100.)
                        .color(if share >= 0.9 {
                            theme::role(ColorRole::SupportError)
                        } else {
                            theme::role(ColorRole::IconSecondary)
                        })
                        .size(px(14.)),
                )
                .child(
                    ui::mono(faces, format!("{pct}%"))
                        .text_size(px(12.))
                        .text_color(theme::role(ColorRole::TextSecondary)),
                )
                .tooltip(ui::tip(crate::tr_with(
                    "%{share}% of the context used",
                    &[("share", &pct)],
                )))
                .into_any_element(),
        )
    }

    /// Primary Send / Steer / Queue / Stop controls (`ComposerPrimaryActions`).
    fn primary_actions(&self, s: &Session, has_offers: bool, cx: &mut Context<Self>) -> AnyElement {
        let working = matches!(s.state, State::Working | State::Opening);
        let typed = self.typed(cx);
        let empty = typed.is_empty();
        let over = typed.chars().count() > mention::LIMIT;
        let key = s.key;
        let force = working
            && self
                .stopping
                .is_some_and(|(k, t)| k == key && t.elapsed() > std::time::Duration::from_secs(8));
        if force {
            let desk = cx.entity();
            return div()
                .id("force-stop-wrap")
                .tooltip(ui::tip(crate::tr(
                    "It would not stop: its process is ended, and started again when wanted",
                )))
                .child(
                    CarbonButton::new("force-stop", crate::tr("Force stop"))
                        .variant(ButtonVariant::Danger)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            desk.update(cx, |this, cx| this.force_stop(key, cx));
                        }),
                )
                .into_any_element();
        }
        // A new thread run on several agents: one button says how many.
        let special = if s.is_draft() && !self.composer.draft.also_run.is_empty() && !empty && !over
        {
            let total = self.composer.draft.also_run.len() + 1;
            Some((
                "run-many",
                crate::tr_with("Run %{n} agents", &[("n", &total)]),
            ))
        } else {
            None
        };
        if let Some((id, label)) = special {
            let desk = cx.entity();
            return CarbonButton::new(id, label)
                .variant(ButtonVariant::Primary)
                .size(ButtonSize::Sm)
                .on_click(move |_, window, cx| {
                    desk.update(cx, |this, cx| this.send_typed(false, window, cx));
                })
                .into_any_element();
        }

        let other = if self.return_sends(cx) {
            "⌘Return"
        } else {
            "⇧⌘Return"
        };
        let texts = PrimaryActionTexts {
            send: crate::tr_with(
                "Send · %{keys} to go on in the background",
                &[("keys", &other)],
            ),
            steer: crate::tr("Steer"),
            steer_title: crate::tr("Interrupt the current step and send now"),
            queue: crate::tr("Queue"),
            queue_title: crate::tr("Send after this turn finishes"),
            stop: crate::tr("Stop"),
            stop_title: crate::keys::hint(cx, &crate::tr("Stop the turn"), "stop").into(),
            stop_short: crate::keys::hint(cx, &crate::tr("Stop the turn"), "stop").into(),
            ..PrimaryActionTexts::default()
        };
        let disabled = empty || over || has_offers || self.dictation.is_some();
        if working {
            let desk_send = cx.entity();
            let desk_stop = cx.entity();
            return div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    CarbonButton::new("composer-send-working", format!("{} ↵", crate::tr("Send")))
                        .variant(ButtonVariant::Primary)
                        .size(ButtonSize::Md)
                        .disabled(disabled)
                        .on_click(move |_, window, cx| {
                            desk_send.update(cx, |this, cx| this.send_typed(false, window, cx));
                        }),
                )
                .child(
                    CarbonButton::new("composer-stop", crate::tr("Stop"))
                        .variant(ButtonVariant::Secondary)
                        .size(ButtonSize::Md)
                        .icon(CarbonIcon::StopFilled)
                        .on_click(move |_, _, cx| {
                            desk_stop.update(cx, Self::stop);
                        }),
                )
                .into_any_element();
        }
        let desk_send = cx.entity();
        ComposerPrimaryActions::new("composer-primary", ComposerState::Idle)
            .texts(texts)
            .disabled(disabled)
            .empty(disabled)
            .on_send(move |window, cx| {
                desk_send.update(cx, |this, cx| this.send_typed(false, window, cx));
            })
            .into_any_element()
    }

    /// Stashed prompts (`⌘S`) and scheduled prompts (`Say it later`) above
    /// the docked composer when any apply.
    fn workspace_strip(
        &self,
        faces: &Faces,
        s: &Session,
        column: f32,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .w(px(column))
            .mb(px(6.));
        let mut any = false;
        if !self.composer.stashed.is_empty() {
            row = row.child(self.stash_menu(faces, cx));
            any = true;
        }
        if s.meta.id.is_some() && s.parent.is_none() {
            row = row.child(self.later_menu(faces, s, cx));
            any = true;
        }
        any.then_some(row)
    }

    /// `+` attach trigger in the Carbon footer left group.
    fn add_menu(&self, s: &Session, cx: &mut Context<Self>) -> Popover {
        let button = CarbonButton::new("add", crate::tr("Add files, a window, a folder"))
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .icon(CarbonIcon::Add)
            .icon_only(true);
        let able = s.host == crate::hub::Host::HERE;
        let desk = cx.entity();
        let anchor = if self.is_new_thread_page() {
            gpui::Anchor::TopLeft
        } else {
            gpui::Anchor::BottomLeft
        };
        over_box(
            Popover::new("composer-add")
                .open(self.popup == Popup::Add)
                .trigger(button.selected(self.popup == Popup::Add))
                .appearance(false)
                .on_open_change({
                    let desk = desk.clone();
                    move |open, window, cx| {
                        desk.update(cx, |d, cx| {
                            if *open {
                                d.popup = Popup::Add;
                            } else if d.popup == Popup::Add {
                                d.close_popup(window, cx);
                            }
                            cx.notify();
                        });
                    }
                })
                .content(move |_, window, cx| {
                    let desk = desk.clone();
                    let never = desk.read(cx).settings.snapshots.never_capture.clone();
                    let wins: Vec<_> = crate::macos::windows()
                        .into_iter()
                        .filter(|w| !crate::desk::mention::window_excluded(w, &never))
                        .collect();
                    PopupMenu::build(window, cx, move |mut menu, window, cx| {
                        let row =
                            |icon: &str,
                             says: &'static str,
                             f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                                Self::menu_item(&desk, crate::tr(says), f)
                                    .icon(ui::menu_glyph(icon))
                            };
                        menu =
                            menu.item(row("download", "Add files or photos", |_, window, cx| {
                                Self::attach_files(window, cx);
                            }));
                        if wins.is_empty() {
                            menu = menu.item(row("visibility", "Add a window", |this, _, cx| {
                                this.capture(None, cx);
                            }));
                        } else {
                            let sub_desk = desk.clone();
                            menu = menu.submenu_with_icon(
                                Some(ui::menu_glyph("visibility")),
                                crate::tr("Add a window"),
                                window,
                                cx,
                                move |mut sub, _, _| {
                                    sub = sub.item(PopupMenuItem::label(crate::tr(
                                        "A capture of a window, attached as a picture",
                                    )));
                                    for w in wins.iter().take(12) {
                                        let id = w.id;
                                        let title = if w.title.trim().is_empty() {
                                            w.app.clone()
                                        } else {
                                            ui::fit(&w.title, 36)
                                        };
                                        let app_name = w.app.clone();
                                        let click_desk = sub_desk.clone();
                                        sub = sub.item(
                                            PopupMenuItem::element(move |_, _| {
                                                window_preview_row(&title, &app_name)
                                            })
                                            .on_click(move |_, _, cx| {
                                                click_desk.update(cx, |this, cx| {
                                                    this.capture(Some(id), cx);
                                                });
                                            }),
                                        );
                                    }
                                    sub.separator().item(Self::menu_item(
                                        &sub_desk,
                                        crate::tr("Choose a window…"),
                                        |this, _, cx| this.capture(None, cx),
                                    ))
                                },
                            );
                        }
                        menu.when(able, |m| {
                            m.item(row("folder", "Add folder", |this, window, cx| {
                                this.attach_folders(window, cx);
                            }))
                        })
                        .min_w(px(240.))
                    })
                }),
            anchor,
        )
    }

    /// Notices above the composer (`ComposerBannerStack` + `ComposerBanner`).
    fn banners_above(
        &self,
        s: &Session,
        agent_name: &str,
        column: f32,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let mut banners: Vec<AnyElement> = Vec::new();

        if self.composer.draft.from_link && !(s.is_draft() && s.items.is_empty()) {
            let desk = cx.entity();
            banners.push(
                ComposerBanner::new("banner-prompt-link", BannerKind::Info)
                    .title(crate::tr("Opened from a prompt link"))
                    .body(crate::tr(
                        "Review it before sending — nothing runs until you send it.",
                    ))
                    .on_dismiss(move |_, cx| {
                        desk.update(cx, |this, cx| {
                            this.composer.draft.from_link = false;
                            cx.notify();
                        });
                    })
                    .into_any_element(),
            );
        }

        if let Some(up) = s.beside {
            let title = self
                .sessions
                .at(up)
                .map(|p| ui::fit(&p.meta.title, 40))
                .unwrap_or_default();
            let key = s.key;
            let answered = s
                .items
                .iter()
                .any(|i| matches!(i, crate::session::Item::Agent(_)));
            let mut banner = ComposerBanner::new("banner-beside", BannerKind::Info)
                .icon(CarbonIcon::Chat)
                .body(crate::tr_with(
                    "A side question of “%{title}”: it does not go in it.",
                    &[("title", &title)],
                ));
            if answered {
                let desk_add = cx.entity();
                banner = banner.action(
                    CarbonButton::new("answer-back", crate::tr("Add the answer to it"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, window, cx| {
                            desk_add.update(cx, |this, cx| this.answer_back(key, window, cx));
                        }),
                );
            }
            let desk_back = cx.entity();
            banner = banner.action(
                CarbonButton::new("beside-back", crate::tr("Back to it"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, window, cx| {
                        desk_back.update(cx, |this, cx| this.show(up, window, cx));
                    }),
            );
            banners.push(banner.into_any_element());
        }

        // Taken over from a terminal that still has it open: both can
        // write in it, and neither sees what the other says.
        if s.elsewhere && s.parent.is_none() {
            let mut banner = ComposerBanner::new("banner-elsewhere", BannerKind::Warning)
                .icon(CarbonIcon::Terminal)
                .title(crate::tr_with(
                    "%{name} has this thread open elsewhere too",
                    &[("name", &agent_name)],
                ))
                .body(crate::tr(
                    "The other process won't see what you send here: use one, or branch off.",
                ));
            if self.can_fork(s) {
                let (desk, key) = (cx.entity(), s.key);
                banner = banner.action(
                    CarbonButton::new("elsewhere-fork", crate::tr("Branch off a copy"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            desk.update(cx, |this, cx| this.fork(key, cx));
                        }),
                );
            }
            banners.push(banner.into_any_element());
        }

        if s.state != State::SignIn
            && let Some(crate::hub::Auth::Needed(why)) =
                self.slot(s.host, &s.meta.agent).map(|x| &x.auth)
        {
            let (host, a, b) = (s.host, s.meta.agent.clone(), s.meta.agent.clone());
            let desk_in = cx.entity();
            let desk_re = cx.entity();
            banners.push(
                ComposerBanner::new("banner-signin", BannerKind::Warning)
                    .title(crate::tr_with(
                        "%{name} needs you to sign in",
                        &[("name", &agent_name)],
                    ))
                    .body(why.clone())
                    .action(
                        CarbonButton::new("sign-in-now", crate::tr("Sign in"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Launch)
                            .on_click(move |_, _, cx| {
                                desk_in.update(cx, |this, cx| this.sign_in_agent(host, &a, cx));
                            }),
                    )
                    .action(
                        CarbonButton::new("signed-in", crate::tr("I’ve signed in"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                desk_re.update(cx, |this, cx| this.recheck_auth(host, &b, cx));
                            }),
                    )
                    .into_any_element(),
            );
        }

        if let Some(goal) = &s.goal {
            let (label, said) = if goal.paused {
                ("Resume", "/goal resume")
            } else {
                ("Pause", "/goal pause")
            };
            let desk_toggle = cx.entity();
            let desk_clear = cx.entity();
            banners.push(
                ComposerBanner::new("banner-goal", BannerKind::Info)
                    .icon(CarbonIcon::CheckmarkOutline)
                    .title(crate::tr(if goal.paused { "Goal, paused" } else { "Goal" }))
                    .body(goal.objective.clone())
                    .action(
                        CarbonButton::new("goal-toggle", crate::tr(label))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                desk_toggle.update(cx, |this, cx| this.say(said, cx));
                            }),
                    )
                    .action(
                        CarbonButton::new("goal-clear", crate::tr("Clear"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                desk_clear.update(cx, |this, cx| this.say("/goal clear", cx));
                            }),
                    )
                    .into_any_element(),
            );
        }

        if self.composer.held.is_some() {
            let n = self.composer.reading;
            let desk = cx.entity();
            banners.push(
                ComposerBanner::new("banner-held", BannerKind::Progress)
                    .title(if n == 1 {
                        crate::tr("Sending once the picture is ready")
                    } else {
                        crate::tr_with("Sending once %{n} pictures are ready", &[("n", &n)])
                    })
                    .body(crate::tr("Edit, or press Escape, to keep it back"))
                    .on_dismiss(move |_, cx| {
                        desk.update(cx, |this, cx| {
                            this.composer.held = None;
                            cx.notify();
                        });
                    })
                    .into_any_element(),
            );
        }

        if let (Some(was), Some(now)) = (&s.ran_on, &s.branch)
            && was != now
        {
            banners.push(
                ComposerBanner::new(
                    SharedString::from(format!("banner-branch-{}", s.key)),
                    BannerKind::Warning,
                )
                .title(crate::tr("The branch changed"))
                .body(crate::tr_with(
                    "It last ran on %{was}; what you send now goes on on %{now}.",
                    &[("was", was), ("now", now)],
                ))
                .into_any_element(),
            );
        }

        let count = self.typed(cx).chars().count();
        if count > mention::LIMIT {
            let desk_attach = cx.entity();
            banners.push(
                ComposerBanner::new("banner-over-limit", BannerKind::Error)
                    .title(crate::tr("This message is too long"))
                    .body(crate::tr_with(
                        "%{count} characters, %{over} over the %{limit} limit. Shorten or split it.",
                        &[
                            ("count", &count),
                            ("over", &(count - mention::LIMIT)),
                            ("limit", &mention::LIMIT),
                        ],
                    ))
                    .action(
                        CarbonButton::new("attach-over-limit", crate::tr("Attach as file"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                desk_attach.update(cx, |this, cx| {
                                    this.attach_typed_as_file(window, cx);
                                });
                            }),
                    )
                    .into_any_element(),
            );
        }

        (!banners.is_empty()).then(|| {
            div()
                .w(px(column))
                .mb(px(8.))
                .child(ComposerBannerStack::new("composer-banners").children(banners))
        })
    }

    /// Over the composer while the session is in a mode that only plans:
    /// that mode's name, as one the agent lists, and the keys that open
    /// its modes.
    fn planning_strip(
        faces: &Faces,
        s: &Session,
        agent: &str,
        column: f32,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !s.planning() {
            return None;
        }
        let mode = Self::mode_name(s)?;
        let keys = crate::keys::keys_of(cx, "mode");
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .w(px(column))
                .mb(px(8.))
                .text_size(px(crate::style::CAPTION))
                .text_color(theme::role(ColorRole::TextSecondary))
                .child(
                    CarbonGlyph::carbon(CarbonIcon::View)
                        .size_length(px(16.))
                        .color(theme::role(ColorRole::IconSecondary)),
                )
                .child(
                    ui::text(faces, mode)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::role(ColorRole::TextPrimary)),
                )
                .child(ui::text(
                    faces,
                    crate::tr_with("· one of the modes listed by %{name}", &[("name", &agent)]),
                ))
                .when(!keys.is_empty(), |d| {
                    d.child(ui::text(faces, "·"))
                        .child(Kbd::new(crate::keys::written(&keys)))
                        .child(ui::text(faces, crate::tr("opens them")))
                }),
        )
    }

    /// `/` commands (`ComposerCommandMenu`, scrollable `320px` up to `576px`)
    /// and `@` mentions (`u0ui::u0::composer::MentionList` with right-aligned
    /// folder/status detail).
    fn offers_menu(
        &self,
        _s: &Session,
        agent_name: &str,
        column: f32,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        use crate::desk::mention::Offer;
        let typed = self.typed(cx);
        let (_, list) = self.offers(&typed).filter(|(_, o)| !o.is_empty())?;
        let chosen = self.composer.offer.min(list.len() - 1);

        if typed.starts_with('/') {
            // Preserve flat `offers` index ordering across sections so `on_select`
            // maps 1-to-1 onto `take_offer(idx)`.
            let mut sections: Vec<CommandMenuSection> = Vec::new();
            for offer in list {
                let (group_label, icon, title, about) = match offer {
                    Offer::Command { name, about } => (
                        crate::tr_with("%{agent}'s commands", &[("agent", &agent_name)]),
                        CarbonIcon::Terminal,
                        format!("/{name}"),
                        about,
                    ),
                    Offer::Own { name, about } => {
                        let glyph = match name {
                            "clear" => CarbonIcon::Add,
                            "usage-limits" => CarbonIcon::Time,
                            "model" => CarbonIcon::Bot,
                            "branch" => CarbonIcon::Fork,
                            _ => CarbonIcon::Copy,
                        };
                        (
                            crate::tr("u0’s"),
                            glyph,
                            format!("/{name}"),
                            crate::tr(about).to_string(),
                        )
                    }
                    _ => continue,
                };
                let mut item = CommandMenuItem::new(title).icon(icon);
                if !about.is_empty() {
                    item = item.description(about);
                }
                match sections.last_mut() {
                    Some(tail_sec) if tail_sec.label == group_label => tail_sec.items.push(item),
                    _ => sections.push(CommandMenuSection::new(group_label, vec![item])),
                }
            }
            let desk = cx.entity();
            return Some(
                div().w(px(column)).mb(px(8.)).child(
                    div().w_full().max_w(px(576.)).child(
                        ComposerCommandMenu::new("composer-offers", sections)
                            .active_index(chosen)
                            .on_select(move |idx, window, cx| {
                                desk.update(cx, |this, cx| this.take_offer(idx, window, cx));
                            }),
                    ),
                ),
            );
        }

        let start = typed.rfind(char::is_whitespace).map_or(0, |i| {
            i + typed[i..].chars().next().map_or(1, char::len_utf8)
        });
        let query = typed[start..].strip_prefix('@').unwrap_or("");
        let mut groups: Vec<MentionGroup> = Vec::new();
        for offer in list {
            let (label, kind, item) = match offer {
                Offer::File(f) => {
                    let p = std::path::Path::new(&f);
                    let file_name = p
                        .file_name()
                        .map_or_else(|| f.clone(), |n| n.to_string_lossy().into_owned());
                    let parent = p
                        .parent()
                        .and_then(|d| d.to_str())
                        .filter(|d| !d.is_empty())
                        .map(str::to_owned);
                    let mut it = MentionItem::new(file_name).icon(CarbonIcon::Document);
                    if let Some(dir) = parent {
                        it = it.detail(dir);
                    }
                    (crate::tr("Files"), MentionKind::File, it)
                }
                Offer::Session { key, title } => {
                    let detail = self.sessions.at(key).map(|other| {
                        let short = self.short_name_of(&other.meta.agent);
                        if other.asks() {
                            format!("{short} · {}", crate::tr("Needs you"))
                        } else if matches!(other.state, State::Working | State::Opening) {
                            format!("{short} · {}", crate::tr("Working"))
                        } else {
                            short
                        }
                    });
                    let mut it = MentionItem::new(title).icon(CarbonIcon::Chat);
                    if let Some(d) = detail {
                        it = it.detail(d);
                    }
                    (crate::tr("Threads"), MentionKind::Session, it)
                }
                Offer::Pr { number, title } => (
                    crate::tr("Pull requests"),
                    MentionKind::File,
                    MentionItem::new(format!("#{number} {title}"))
                        .icon(CarbonIcon::PullRequest)
                        .detail(crate::tr("open")),
                ),
                Offer::Issue {
                    number,
                    key,
                    title,
                    detail,
                } => {
                    let tag = key
                        .as_deref()
                        .map_or_else(|| format!("#{number}"), str::to_owned);
                    (
                        crate::tr("Issues"),
                        MentionKind::File,
                        MentionItem::new(format!("{tag} {title}"))
                            .icon(CarbonIcon::Ticket)
                            .detail(detail),
                    )
                }
                Offer::Model { label, .. } => (
                    crate::tr("Models"),
                    MentionKind::File,
                    MentionItem::new(label)
                        .icon(CarbonIcon::Bot)
                        .detail(crate::tr("Switches to this model")),
                ),
                Offer::Command { .. } | Offer::Own { .. } => continue,
            };
            match groups.last_mut() {
                Some(g) if g.label == label => g.items.push(item),
                _ => groups.push(MentionGroup::new(label, kind, vec![item])),
            }
        }
        let desk = cx.entity();
        Some(
            div().w(px(column)).mb(px(8.)).child(
                div()
                    .id("mention-list-scroll")
                    .max_w(px(400.))
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .child(
                        MentionList::new(query.to_owned(), groups)
                            .active_index(chosen)
                            .on_select(move |idx, window, cx| {
                                desk.update(cx, |this, cx| this.take_offer(idx, window, cx));
                            })
                            .texts(MentionListTexts {
                                empty: std::rc::Rc::new(|q| {
                                    crate::tr_with(
                                        "No files or sessions match “%{q}”",
                                        &[("q", &q)],
                                    )
                                }),
                            }),
                    ),
            ),
        )
    }

    /// Context & attachment row inside `.t3-composer-box` (`ComposerAttachmentStrip`
    /// for 32px image thumbnails and uploading spinners, `ContextChip` for files
    /// and text excerpts).
    fn attached_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        use crate::desk::mention::Attached;
        if self.composer.draft.attached.is_empty() && self.composer.reading == 0 {
            return None;
        }

        let mut images: Vec<(usize, AttachmentImage)> = Vec::new();
        let mut chips: Vec<AnyElement> = Vec::new();

        for (n, a) in self.composer.draft.attached.iter().enumerate() {
            match a {
                Attached::Image { mime, bytes } => {
                    let src =
                        gpui::ImageSource::Image(std::sync::Arc::new(gpui::Image::from_bytes(
                            gpui::ImageFormat::from_mime_type(mime)
                                .unwrap_or(gpui::ImageFormat::Png),
                            bytes.clone(),
                        )));
                    let name = crate::tr_with("Image %{n}", &[("n", &(n + 1))]);
                    images.push((n, AttachmentImage::new(name).source(src)));
                }
                Attached::File(path) => {
                    let title = path.file_name().map_or_else(
                        || path.display().to_string(),
                        |f| f.to_string_lossy().into_owned(),
                    );
                    let kind = if path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                    {
                        ContextChipKind::DocPdf
                    } else {
                        ContextChipKind::File
                    };
                    let size = std::fs::metadata(path)
                        .ok()
                        .map(|m| crate::tidy::shown(m.len()));
                    let desk = cx.entity();
                    let remove_label = crate::tr_with("Remove %{name}", &[("name", &title)]);
                    let mut chip =
                        ContextChip::new(SharedString::from(format!("att-file-{n}")), kind, title)
                            .in_composer(true)
                            .remove_label(remove_label)
                            .on_remove(move |_, cx| {
                                desk.update(cx, |this, cx| this.detach(n, cx));
                            });
                    if let Some(sz) = size {
                        chip = chip.meta(sz);
                    }
                    chips.push(chip.into_any_element());
                }
                Attached::Text(c) => {
                    let kind = match c.kind {
                        TextKind::Quote => ContextChipKind::Citation,
                        TextKind::Terminal => ContextChipKind::Terminal,
                        TextKind::Review => ContextChipKind::ReviewComment,
                        TextKind::Paste => ContextChipKind::File,
                    };
                    let first_line = ui::fit(c.text.lines().next().unwrap_or_default(), 28);
                    let title = if c.note.is_empty() {
                        format!("{} · {first_line}", crate::tr(c.kind.name()))
                    } else {
                        format!("{}: {}", crate::tr(c.kind.name()), ui::fit(&c.note, 24))
                    };
                    let remove_label = crate::tr_with("Remove %{name}", &[("name", &title)]);
                    let desk_click = cx.entity();
                    let desk_rm = cx.entity();
                    let chip =
                        ContextChip::new(SharedString::from(format!("att-text-{n}")), kind, title)
                            .in_composer(true)
                            .remove_label(remove_label)
                            .on_click(move |_, cx| {
                                desk_click.update(cx, |this, cx| {
                                    this.composer.noting = None;
                                    this.toggle_chip_preview(n, cx);
                                });
                            })
                            .on_remove(move |_, cx| {
                                desk_rm.update(cx, |this, cx| this.detach(n, cx));
                            });
                    chips.push(chip.into_any_element());
                }
            }
        }

        let mut strip_images: Vec<AttachmentImage> =
            images.iter().map(|(_, img)| img.clone()).collect();
        for r in 0..self.composer.reading {
            strip_images.push(
                AttachmentImage::new(SharedString::from(format!("uploading-{r}")))
                    .state(AttachmentImageState::Uploading),
            );
        }

        let image_indices: Vec<(SharedString, usize)> =
            images.into_iter().map(|(ix, img)| (img.name, ix)).collect();
        let opened = image_indices.clone();
        let desk_img = cx.entity();
        let desk_open = cx.entity();

        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .pt(px(14.))
                .px(px(16.))
                .when(!strip_images.is_empty(), |row| {
                    row.child(
                        ComposerAttachmentStrip::new("composer-images", strip_images, Vec::new())
                            .in_composer(true)
                            .texts(AttachmentTexts {
                                remove: std::rc::Rc::new(|name| {
                                    crate::tr_with("Remove %{name}", &[("name", &name)])
                                }),
                                open: std::rc::Rc::new(|name| {
                                    crate::tr_with("Open %{name}", &[("name", &name)])
                                }),
                                ..AttachmentTexts::default()
                            })
                            .on_open(move |name, _, cx| {
                                if let Some(&(_, ix)) = opened.iter().find(|(n, _)| *n == name) {
                                    desk_open.update(cx, |this, cx| this.view_image(ix, cx));
                                }
                            })
                            .on_remove(move |name, _, cx| {
                                if let Some((_, ix)) =
                                    image_indices.iter().find(|(n, _)| *n == name)
                                {
                                    let ix = *ix;
                                    desk_img.update(cx, |this, cx| this.detach(ix, cx));
                                }
                            }),
                    )
                })
                .children(chips),
        )
    }

    /// Open attached image `n` at full size in a Carbon `Dialog`.
    fn view_image(&mut self, n: usize, cx: &mut Context<Self>) {
        if matches!(
            self.composer.draft.attached.get(n),
            Some(mention::Attached::Image { .. })
        ) {
            self.composer.viewing_attached = Some(n);
            cx.notify();
        }
    }

    /// Carbon `Dialog` showing the currently opened composer attachment image.
    pub(crate) fn attached_image_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let n = self.composer.viewing_attached?;
        let Some(mention::Attached::Image { mime, bytes }) = self.composer.draft.attached.get(n)
        else {
            return None;
        };
        let picture = std::sync::Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::from_mime_type(mime.as_str()).unwrap_or(gpui::ImageFormat::Png),
            bytes.clone(),
        ));
        let name = crate::tr_with("Image %{n}", &[("n", &(n + 1))]);
        let desk_close = cx.entity();
        Some(
            Dialog::new("attached-image-dialog")
                .open(true)
                .size(DialogSize::Lg)
                .passive(true)
                .title(name.clone())
                .close_label(crate::tr("Close"))
                .on_open_change(move |open, _, cx| {
                    if !open {
                        desk_close.update(cx, |this, cx| {
                            this.composer.viewing_attached = None;
                            cx.notify();
                        });
                    }
                })
                .child(super::image_viewer(
                    SharedString::from(format!("attached-image-viewer-{n}")),
                    name,
                    gpui::ImageSource::Image(picture),
                    bytes,
                ))
                .into_any_element(),
        )
    }

    /// Expanded excerpt preview (`ComposerChip`) and note field when a text
    /// chip is clicked (`self.composer.noting` or `self.composer.previewing_chip`).
    fn note_row(&self, _faces: &Faces, cx: &mut Context<Self>) -> Option<Div> {
        use crate::desk::mention::{Attached, Chip};
        let n = self.composer.noting.or(self.composer.previewing_chip)?;
        let editing = self.composer.noting == Some(n);
        let Some(Attached::Text(chip)) = self.composer.draft.attached.get(n) else {
            return None;
        };
        let kind = match chip.kind {
            TextKind::Quote => ChipKind::Quote,
            TextKind::Terminal => ChipKind::TerminalOutput,
            TextKind::Review => ChipKind::ReviewComment,
            TextKind::Paste => ChipKind::Quote,
        };
        let has_origin = matches!(chip, Chip { from: Some(_), .. });
        let desk_rm = cx.entity();
        let desk_edit = cx.entity();
        let desk_close = cx.entity();
        let desk_back = cx.entity();
        let desk_copy = cx.entity();
        let preview = ComposerChip::new("composer-chip-preview", kind, crate::tr(chip.kind.name()))
            .excerpt(chip.text.clone())
            .on_remove(move |_, cx| {
                desk_rm.update(cx, |this, cx| this.detach(n, cx));
            });

        let footer = if editing {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        CarbonInput::new("chip-note-input", &self.composer.note)
                            .size(FieldSize::Sm)
                            .layer(LayerLevel::Two),
                    ),
                )
                .when(has_origin, |d| {
                    d.child(
                        CarbonButton::new("chip-back", crate::tr("Show where"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                desk_back.update(cx, |this, cx| {
                                    this.go_back(n, window, cx);
                                });
                            }),
                    )
                })
                .child(
                    CarbonButton::new("chips-copy", crate::tr("Copy chips"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            desk_copy.update(cx, Self::copy_chips);
                        }),
                )
        } else {
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(4.))
                .when(has_origin, |d| {
                    d.child(
                        CarbonButton::new("chip-back", crate::tr("Show where"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                desk_back.update(cx, |this, cx| {
                                    this.go_back(n, window, cx);
                                });
                            }),
                    )
                })
                .child(
                    CarbonButton::new("chip-note-btn", crate::tr("Edit"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, window, cx| {
                            desk_edit.update(cx, |this, cx| {
                                this.composer.previewing_chip = None;
                                this.begin_note(n, window, cx);
                            });
                        }),
                )
                .child(
                    CarbonButton::new("chip-preview-close", crate::tr("Close"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Close)
                        .icon_only(true)
                        .on_click(move |_, _, cx| {
                            desk_close.update(cx, |this, cx| {
                                this.composer.previewing_chip = None;
                                cx.notify();
                            });
                        }),
                )
        };

        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .px(px(16.))
                .pt(px(10.))
                .child(preview)
                .child(footer),
        )
    }

    fn replying_row(&self, faces: &Faces, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        use crate::desk::mention::{Attached, Chip};
        let (n, text) =
            (self.composer.draft.attached.iter().enumerate()).find_map(|(n, a)| match a {
                Attached::Text(Chip {
                    kind: TextKind::Quote,
                    from: Some(_),
                    text,
                    ..
                }) => Some((n, text.clone())),
                _ => None,
            })?;
        Some(
            div()
                .id("replying")
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(16.))
                .pt(px(10.))
                .cursor_pointer()
                .child(
                    CarbonGlyph::carbon(CarbonIcon::Quotes)
                        .size_length(px(13.))
                        .color(theme::role(ColorRole::IconSecondary)),
                )
                .child(ui::one_line(ui::fine(
                    faces,
                    crate::tr_with(
                        "Replying to “%{said}”",
                        &[(
                            "said",
                            &ui::fit(text.lines().next().unwrap_or_default(), 60),
                        )],
                    ),
                )))
                .on_click(cx.listener(move |this, _, window, cx| this.go_back(n, window, cx))),
        )
    }

    /// What waits its turn while the agent works (the board's `.tc-later`,
    /// u0ui's `QueuedRunsControl`): each said in order as the turn ends,
    /// moved earlier, said now (the turn stopped for it), edited inline in its
    /// row (`.tc-later-row--edit`), or removed unsent.
    fn queued_list(
        &self,
        s: &Session,
        agent_name: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use u0ui::t3::composer::{QueuedRun, QueuedRunsControl, QueuedRunsTexts};
        if s.meta.queued.is_empty() {
            return None;
        }
        let count = s.meta.queued.len();
        let head = if count == 1 {
            crate::tr_with(
                "%{n} waits its turn · sent in order when %{name}'s turn ends",
                &[("n", &count), ("name", &agent_name)],
            )
        } else {
            crate::tr_with(
                "%{n} wait their turn · sent in order when %{name}'s turn ends",
                &[("n", &count), ("name", &agent_name)],
            )
        };
        // The one being edited, by what it said: wherever the queue moved it.
        let edited = (self.composer.editing_queued.as_ref())
            .filter(|(k, _)| *k == s.key)
            .and_then(|(_, was)| s.meta.queued.iter().position(|q| q == was));
        let items = (s.meta.queued.iter().enumerate())
            .map(|(n, text)| QueuedRun::new(text.clone()).editing(edited == Some(n)))
            .collect();
        let snapshot = s.meta.queued.clone();
        let key = s.key;
        let (earlier, now, save_desk, cancel_desk, remove) = (
            cx.entity(),
            cx.entity(),
            cx.entity(),
            cx.entity(),
            cx.entity(),
        );
        Some(
            QueuedRunsControl::new("composer-later", items)
                .icon(CarbonIcon::Time)
                .title(head)
                .collapsible(false)
                .numbered(false)
                .single_line(true)
                .bordered(true)
                .texts(QueuedRunsTexts {
                    editing: crate::tr("Editing"),
                    editing_aria: crate::tr("The waiting message, being edited"),
                    cancel: crate::tr("Cancel"),
                    save: crate::tr("Save"),
                    send_now: crate::tr("Send now"),
                    edit: crate::tr("Edit"),
                    remove: crate::tr("Remove"),
                    earlier: crate::tr("Earlier"),
                    ..QueuedRunsTexts::default()
                })
                .on_earlier(move |n, _, cx| {
                    earlier.update(cx, |this, cx| this.queue_earlier(n, cx));
                })
                .on_send_now(move |n, _, cx| now.update(cx, |this, cx| this.steer(n, cx)))
                .on_save_edit(move |n, val, _, cx| {
                    if let Some(was) = snapshot.get(n).cloned() {
                        save_desk.update(cx, |this, cx| {
                            let trimmed = val.trim();
                            if !trimmed.is_empty() {
                                this.save_queued(key, &was, trimmed, cx);
                            }
                            this.composer.editing_queued = None;
                        });
                    }
                })
                .on_cancel_edit(move |_, _, cx| {
                    cancel_desk.update(cx, |this, cx| {
                        this.drop_queue_edit(cx);
                        cx.notify();
                    });
                })
                .on_remove(move |n, _, cx| remove.update(cx, |this, cx| this.remove_queued(n, cx)))
                .into_any_element(),
        )
    }

    fn children_asking(
        &self,
        faces: &Faces,
        s: &Session,
        column: f32,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        (self.sessions.all.iter())
            .filter(|c| c.parent == Some(s.key))
            .filter_map(|c| {
                let asked = c.waiting()?;
                let key = format!("child-{}", c.key);
                Some(
                    div()
                        .w(px(column))
                        .mb(px(8.))
                        .child(
                            ui::text(
                                faces,
                                crate::tr_with(
                                    "Its subagent “%{title}” asks",
                                    &[("title", &ui::fit(&c.meta.title, 40))],
                                ),
                            )
                            .pb(px(4.))
                            .text_size(px(crate::style::CAPTION))
                            .text_color(theme::faint()),
                        )
                        .child(self.asked(faces, c, &key, asked, cx)),
                )
            })
            .collect()
    }
}

type RemoveHandler = Box<dyn Fn(&mut Window, &mut gpui::App)>;

/// One `.tc-chip` pill (`28px` height, `rounded_full`, `layer-accent-01`,
/// `16px` Carbon icon, `12px` mono label, `20px` circular `Close`).
fn tc_pill(
    faces: &Faces,
    id: SharedString,
    icon: CarbonIcon,
    label: String,
    on_remove: Option<(SharedString, RemoveHandler)>,
) -> AnyElement {
    let hover_bg = theme::role(ColorRole::LayerHover01);
    let rm_id = SharedString::from(format!("{id}-rm"));
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(28.))
        .pl(px(8.))
        .pr(px(if on_remove.is_some() { 4. } else { 8. }))
        .rounded_full()
        .bg(theme::role(ColorRole::LayerAccent01))
        .child(
            CarbonGlyph::carbon(icon)
                .size_length(px(16.))
                .color(theme::role(ColorRole::IconSecondary))
                .flex_none(),
        )
        .child(
            ui::mono(faces, label)
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(theme::role(ColorRole::TextPrimary)),
        )
        .when_some(on_remove, |pill, (rm_label, handler)| {
            pill.child(
                div()
                    .id(rm_id)
                    .role(gpui::Role::Button)
                    .tooltip(ui::tip(rm_label))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(20.))
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(move |_, window, cx| handler(window, cx))
                    .child(
                        CarbonGlyph::carbon(CarbonIcon::Close)
                            .size_length(px(14.))
                            .color(theme::role(ColorRole::IconSecondary)),
                    ),
            )
        })
        .into_any_element()
}

/// `.cmb-win` miniature `40×26` Carbon window preview frame alongside the
/// window title and owning app name (`ComposerMore.dc.html`).
fn window_preview_row(title: &str, app: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .py(px(2.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .w(px(40.))
                .h(px(26.))
                .bg(theme::role(ColorRole::LayerAccent01))
                .border_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .px(px(3.))
                        .h(px(6.))
                        .border_b_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .child(div().size(px(2.)).bg(theme::role(ColorRole::IconSecondary)))
                        .child(div().size(px(2.)).bg(theme::role(ColorRole::IconSecondary))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(px(0.))
                .child(
                    div()
                        .truncate()
                        .type_style(TypeStyle::BodyCompact01)
                        .text_color(theme::role(ColorRole::TextPrimary))
                        .child(title.to_owned()),
                )
                .child(
                    div()
                        .truncate()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(app.to_owned()),
                ),
        )
}

/// A menu of the composer, opened upward from its mark at `corner` over
/// the box.
pub(super) fn over_box(menu: Popover, corner: gpui::Anchor) -> Popover {
    menu.anchor(corner).offset(px(4.))
}

/// A menu of the composer's at its left.
pub(super) fn over_line(menu: Popover) -> Popover {
    over_box(menu, gpui::Anchor::BottomLeft)
}

fn active_work_label(s: &Session) -> (WorkingState, Option<String>) {
    use agent_client_protocol::v1::schema::ToolCallStatus;
    if let Some(crate::session::Item::Tool(t)) = s.items.iter().rev().find(|i| {
        matches!(
            i,
            crate::session::Item::Tool(t)
                if matches!(t.call.status, ToolCallStatus::Pending | ToolCallStatus::InProgress)
        )
    }) {
        let title = t.call.title.trim();
        let label = if title.is_empty() {
            None
        } else {
            Some(format!("{title}…"))
        };
        return (WorkingState::Working, label);
    }
    if matches!(
        s.items.last(),
        Some(crate::session::Item::Thought { secs: None, .. })
    ) {
        return (WorkingState::Thinking, None);
    }
    (WorkingState::Working, None)
}
