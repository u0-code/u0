//! The writer's tab (`SetWriting` board): which agent, with which model,
//! writes what u0 has written for you, writer health alert when failing, and
//! `What it writes` using Carbon `Textarea` + `writer.*` key labels.

use agent_client_protocol::v1::schema::SessionConfigOptionCategory as Category;
use gpui::{AnyElement, Context, Entity, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        alert::{AlertAction, AlertVariant},
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        textarea::{Textarea as CarbonTextarea, TextareaState},
    },
    theme::LayerLevel,
    tokens::ColorRole,
};

use super::Tab;
use super::srow::{SGroup, carbon_page, whole_row};
use crate::{
    desk::Desk,
    fonts::Faces,
    hub::{Auth, Host, Stage},
    theme,
    thread::select_choices,
    ui,
};

impl Desk {
    /// The writer's tab (`SetWriting`).
    pub(super) fn writing_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let desk_suggest = cx.entity();
        let desk_suggest_reset = cx.entity();
        let edited = self.edited();
        let suggest_now = edited.writer.suggest;
        let suggest_def = crate::settings::Writer::default().suggest;
        let mut writer_agent_row = self
            .srow(
                "writer-agent",
                crate::tr("Writer"),
                crate::tr(
                    "One of your agents. The thread's agent: whoever the thread is with writes its title and commit.",
                ),
            )
            .policy_key("writer.agent")
            .keywords(["agent", "titles", "commit"]);
        let agent_locked = writer_agent_row.is_locked();
        writer_agent_row = writer_agent_row.control(self.writer_pick(agent_locked, cx));

        let mut writer_model_row = self
            .srow(
                "writer-model",
                crate::tr("Model"),
                crate::tr("The writer's model, as its agent lists them."),
            )
            .policy_key("writer.model")
            .disabled(self.edited_offline() || edited.writer.agent.is_none());
        let model_locked = writer_model_row.is_locked();
        writer_model_row = writer_model_row.control(self.writer_model(model_locked, cx));

        let writer = SGroup::new(
            crate::tr("The writer"),
            vec![
                writer_agent_row,
                writer_model_row,
                self.srow(
                    "suggest",
                    crate::tr("Suggest what to say next"),
                    crate::tr(
                        "After each turn, in the empty composer: Tab takes it, Esc lets it go.",
                    ),
                )
                .policy_key("writer.suggest")
                .keywords(["Tab"])
                .modified(suggest_now != suggest_def, move |_, cx| {
                    desk_suggest_reset.update(cx, |this, cx| {
                        this.edited_mut().writer.suggest = suggest_def;
                        this.save_edited();
                        cx.notify();
                    });
                })
                .switch(suggest_now, move |on, _, cx| {
                    desk_suggest.update(cx, |this, cx| {
                        this.edited_mut().writer.suggest = on;
                        this.save_edited();
                        cx.notify();
                    });
                }),
            ],
        )
        .description(crate::tr(
            "Chosen here only. Every other page shows it with \"Change in Writing\".",
        ));

        let writer_alert = self.writer_health_alert(cx);
        let banner = match (self.carbon_settings_banner(Tab::Writing, cx), writer_alert) {
            (Some(top), Some(err)) => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .w_full()
                    .child(top)
                    .child(err)
                    .into_any_element(),
            ),
            (a, b) => a.or(b),
        };

        let desk_voice = cx.entity();
        let desk_guides_tog = cx.entity();
        let voice_clean_word = crate::tr(if self.settings.voice.clean {
            "On"
        } else {
            "Off"
        });
        let guides_custom = !self.edited().writer.guides.trim().is_empty();
        let guides_open = self.pages.writing_guides_open;
        let guides_locked = self.writer_key_locked("writer.guides");
        let transcripts_locked = self.writer_key_locked("writer.transcripts");

        let yours = SGroup::of(
            crate::tr("What it writes"),
            vec![
                instructions_item(
                    "writer-titles",
                    "Titles",
                    "A thread's title, from what you first said; again when you choose Regenerate title.",
                    "writer.titles",
                    "Such as: under six words, no trailing period",
                    2,
                    &self.pages.titles,
                    self.writer_key_locked("writer.titles"),
                    faces,
                ),
                instructions_item(
                    "writer-branches",
                    "Worktree branches",
                    "Named from what you first ask, once the worktree is made. A branch already pushed is never renamed.",
                    "writer.branches",
                    "Such as: kebab-case, at most four words",
                    2,
                    &self.pages.branches,
                    self.writer_key_locked("writer.branches"),
                    faces,
                ),
                instructions_item(
                    "writer-changes",
                    "Commit messages and pull requests",
                    "Write it in the commit form, and Create PR's title and description. Your style goes over the repository's own and its pull request template.",
                    "writer.changes",
                    "As the repository's recent commits do",
                    3,
                    &self.pages.changes,
                    self.writer_key_locked("writer.changes"),
                    faces,
                ),
                whole_row(
                    "writer-guides-row",
                    "review guides instructions",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .w_full()
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap(px(16.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .child(ui::text(faces, crate::tr("Review guides")))
                                        .child(ui::fine(
                                            faces,
                                            crate::tr(
                                                "A guide to reviewing a pull request, written when you ask for one on its page: where to start, what changed and why, what to check. u0's rules alone.",
                                            ),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(
                                            Badge::new(crate::tr(if guides_custom {
                                                "Custom"
                                            } else {
                                                "No instructions"
                                            }))
                                            .variant(if guides_custom {
                                                BadgeVariant::Blue
                                            } else {
                                                BadgeVariant::Gray
                                            })
                                            .size(BadgeSize::Sm),
                                        )
                                        .child(
                                            CarbonButton::new(
                                                "toggle-guides-edit",
                                                crate::tr(if guides_open { "Hide" } else { "Edit" }),
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ButtonSize::Sm)
                                            .disabled(guides_locked)
                                            .on_click(move |_, _, cx| {
                                                desk_guides_tog.update(cx, |this, cx| {
                                                    this.pages.writing_guides_open =
                                                        !this.pages.writing_guides_open;
                                                    cx.notify();
                                                });
                                            }),
                                        ),
                                ),
                        )
                        .when(guides_open || guides_custom, |d| {
                            d.child(
                                CarbonTextarea::new("writer-guides-input", &self.pages.guides)
                                    .label(crate::tr("Your instructions for review guides"))
                                    .hide_label(true)
                                    .rows(2)
                                    .layer(LayerLevel::Two)
                                    .disabled(guides_locked)
                                    .placeholder(crate::tr(
                                        "Group the files by what they do, the riskiest first",
                                    )),
                            )
                        }),
                ),
                whole_row(
                    "writer-transcripts-row",
                    "dictation cleaned up voice cleanup tidy",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .w_full()
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap(px(16.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .child(ui::text(faces, crate::tr("Dictation, cleaned up")))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_baseline()
                                                .gap(px(4.))
                                                .child(ui::fine(
                                                    faces,
                                                    crate::tr(
                                                        "What you dictate, before it goes in, where Tidy with the Writer is on.",
                                                    ),
                                                ))
                                                .child(
                                                    div()
                                                        .id("writing-go-voice")
                                                        .cursor_pointer()
                                                        .text_size(px(12.))
                                                        .text_color(theme::role(ColorRole::LinkPrimary))
                                                        .hover(gpui::Styled::underline)
                                                        .child(crate::tr_with(
                                                            "Voice › Cleanup › Tidy with the Writer is %{state}.",
                                                            &[("state", &voice_clean_word)],
                                                        ))
                                                        .on_click(move |_, window, cx| {
                                                            desk_voice.update(cx, |this, cx| {
                                                                this.pick_settings_tab(
                                                                    Tab::Voice,
                                                                    window,
                                                                    cx,
                                                                );
                                                            });
                                                        }),
                                                ),
                                        ),
                                )
                                .child(ui::fine_mono(faces, "writer.transcripts")),
                        )
                        .child(
                            CarbonTextarea::new("writer-transcripts-input", &self.pages.transcripts)
                                .label(crate::tr("Your instructions for dictation"))
                                .hide_label(true)
                                .rows(2)
                                .layer(LayerLevel::Two)
                                .disabled(transcripts_locked)
                                .placeholder(crate::tr(
                                    "Correct what was misheard, take out fillers, punctuate",
                                )),
                        ),
                ),
                whole_row(
                    "writer-suggest-summary",
                    "what to say next tab",
                    div()
                        .flex()
                        .items_start()
                        .gap(px(16.))
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(ui::text(faces, crate::tr("What to say next")))
                                .child(ui::fine(
                                    faces,
                                    crate::tr(
                                        "After each turn, while Suggest what to say next is on (above): Tab takes it, Esc lets it go. u0's rules alone.",
                                    ),
                                )),
                        )
                        .child(
                            Badge::new(crate::tr(if suggest_now { "On" } else { "Off" }))
                                .variant(if suggest_now {
                                    BadgeVariant::Green
                                } else {
                                    BadgeVariant::Gray
                                })
                                .size(BadgeSize::Sm),
                        ),
                ),
            ],
        )
        .description(crate::tr(
            "Your instructions go after u0's own rules. Empty: u0's rules alone.",
        ));

        carbon_page(
            self.page_id("settings-writing"),
            Tab::Writing.title(),
            crate::tr(
                "u0 has no model of its own: an agent of yours writes what u0 writes for you, in a thread of its own, deleted once it answers. It spends what a turn spends.",
            ),
            banner,
            vec![writer, yours],
            query,
            faces,
        )
    }

    fn writer_health_alert(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let host = self.pages.on;
        let agent_id = self
            .edited()
            .writer
            .agent
            .as_deref()
            .or_else(|| self.slots_on(host).next().map(|s| s.entry.id.as_str()))?;
        let slot = self.slot(host, agent_id)?;
        let problem = match (&slot.stage, &slot.auth) {
            (_, Auth::Needed(_)) => Some(crate::tr_with(
                "%{name} needs you to sign in. Until it can, a new thread is titled with your first words and the commit form's Write it is off.",
                &[("name", &self.name_of(agent_id))],
            )),
            (Stage::Failed(why), _) => Some(why.clone().into()),
            _ => None,
        }?;
        let mut alert = ui::alert("writer-health-alert", AlertVariant::Error)
            .title(crate::tr("The writer did not start"))
            .words(problem);
        if !self.edited_offline() && matches!(slot.auth, Auth::Needed(_)) {
            let desk = cx.entity();
            let aid = agent_id.to_owned();
            let name = self.name_of(agent_id);
            alert = alert.action(
                AlertAction::new(crate::tr_with("Sign in to %{name}", &[("name", &name)]))
                    .on_click(move |_, cx| {
                        let aid = aid.clone();
                        desk.update(cx, |this, cx| {
                            this.sign_in_agent(host, &aid, cx);
                        });
                    }),
            );
        }
        Some(alert.into_any_element())
    }

    /// The writer on `self.pages.on`, as its agent and model.
    pub(super) fn writer_shown(&self) -> String {
        self.writer_shown_on(self.pages.on)
    }

    /// The writer on `host`, as its agent and model: the session's own agent,
    /// or one chosen.
    pub(super) fn writer_shown_on(&self, host: Host) -> String {
        let w = &self.settings_on(host).writer;
        match &w.agent {
            None => crate::tr("The thread's agent").to_string(),
            Some(agent) => {
                let model = w.model.as_ref().map_or_else(
                    || crate::tr("its default").to_string(),
                    |m| {
                        self.model_name_on(host, agent, m)
                            .unwrap_or_else(|| m.clone())
                    },
                );
                format!("{} · {model}", self.name_of(agent))
            }
        }
    }

    pub(crate) fn writer_key_locked(&self, key: &str) -> bool {
        self.edited_locked(&[key, "writer"])
    }

    /// The writer: the session's own agent, or one switched on.
    fn writer_pick(&self, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        let host = self.pages.on;
        let edited = self.edited();
        let mut agents: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("The thread's agent"), None)];
        agents
            .extend((edited.enabled.iter()).map(|id| (self.name_of(id).into(), Some(id.clone()))));
        let desk = cx.entity();
        super::srow::select(
            "writer",
            agents,
            &edited.writer.agent,
            locked,
            move |agent, _, cx| {
                desk.update(cx, |this, cx| {
                    let w = &mut this.settings_on_mut(host).writer;
                    if w.agent != agent {
                        w.model = None;
                    }
                    w.agent = agent;
                    this.save_settings_on(host);
                    cx.notify();
                });
            },
        )
    }

    /// The writer's model, among those its agent lists; the thread's own
    /// with the thread's agent.
    fn writer_model(&self, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        let host = self.pages.on;
        let w = &self.edited().writer;
        let mut models: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("Its default model"), None)];
        if let Some(agent) = &w.agent {
            models.extend(
                (self
                    .option_values(host, agent, &Category::Model)
                    .into_iter())
                .map(|(id, name)| (name.into(), Some(id))),
            );
        }
        let desk = cx.entity();
        super::srow::select(
            "writer-model",
            models,
            &w.model,
            locked || w.agent.is_none(),
            move |model, _, cx| {
                desk.update(cx, |this, cx| {
                    this.settings_on_mut(host).writer.model = model;
                    this.save_settings_on(host);
                    cx.notify();
                });
            },
        )
    }

    /// The name `agent` gives the model `value` on `host`, as a session of it said.
    pub(super) fn model_name_on(&self, host: Host, agent: &str, value: &str) -> Option<String> {
        let options = &self.slot(host, agent)?.probe.as_ref()?.options;
        let option = options
            .iter()
            .find(|o| o.category == Some(Category::Model))?;
        let (_, choices) = select_choices(&option.kind)?;
        choices.into_iter().find(|c| c.0 == value).map(|c| c.1)
    }
}

/// One instruction item in `What it writes` with Carbon `Textarea` and key label.
#[allow(
    clippy::too_many_arguments,
    reason = "renders one writer instruction card with id, copy, key tag, placeholder, lock state and faces"
)]
fn instructions_item(
    id: &'static str,
    name: &'static str,
    about: &'static str,
    key_label: &'static str,
    placeholder: &'static str,
    rows: usize,
    state: &Entity<TextareaState>,
    locked: bool,
    faces: &Faces,
) -> (SharedString, AnyElement) {
    whole_row(
        id,
        format!("{name} {key_label} instructions"),
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .w_full()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(ui::text(faces, crate::tr(name)))
                            .child(ui::fine(faces, crate::tr(about))),
                    )
                    .child(ui::fine_mono(faces, key_label)),
            )
            .child(
                CarbonTextarea::new(SharedString::from(format!("{id}-ta")), state)
                    .label(crate::tr(name))
                    .hide_label(true)
                    .rows(rows)
                    .layer(LayerLevel::Two)
                    .disabled(locked)
                    .placeholder(crate::tr(placeholder)),
            ),
    )
}
