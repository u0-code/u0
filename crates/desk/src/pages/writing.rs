//! The writer's tab: which agent, with which model, writes what u0 has
//! written for you, and your instructions for each kind of text.

use agent_client_protocol::v1::schema::SessionConfigOptionCategory as Category;
use gpui::component::{
    input::{Textarea, TextareaState},
    menu::PopupMenu,
};
use gpui::{AnyElement, Context, Entity, SharedString, prelude::*, px};

use super::srow::{SGroup, SRow, carbon_page};
use crate::{desk::Desk, fonts::Faces, hub::Host, thread::select_choices};

impl Desk {
    /// The writer's tab.
    pub(super) fn writing_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let desk_suggest = cx.entity();
        let desk_suggest_reset = cx.entity();
        let suggest_now = self.settings.writer.suggest;
        let suggest_def = crate::settings::Writer::default().suggest;
        let writer = SGroup::new(
            crate::tr("The writer"),
            vec![
                self.local_srow(
                    "writer-agent",
                    crate::tr("Writer"),
                    crate::tr("Runs in its own thread, deleted after; it costs a turn."),
                )
                .policy_key("writer")
                .keywords(["agent", "titles", "commit"])
                .control(self.writer_pick(cx)),
                self.local_srow(
                    "writer-model",
                    crate::tr("Model"),
                    crate::tr("The writer's model, as its agent lists them."),
                )
                .policy_key("writer")
                .disabled(self.settings.writer.agent.is_none())
                .control(self.writer_model(cx)),
                self.local_srow(
                    "suggest",
                    crate::tr("Suggest what to say next"),
                    crate::tr(
                        "After each turn, in the empty composer: Tab takes it, Esc lets it go.",
                    ),
                )
                .policy_key("writer")
                .keywords(["Tab"])
                .modified(suggest_now != suggest_def, move |_, cx| {
                    desk_suggest_reset.update(cx, |this, cx| {
                        this.settings.writer.suggest = suggest_def;
                        this.save_settings();
                        cx.notify();
                    });
                })
                .switch(suggest_now, move |on, _, cx| {
                    desk_suggest.update(cx, |this, cx| {
                        this.settings.writer.suggest = on;
                        this.save_settings();
                        cx.notify();
                    });
                }),
            ],
        );
        let yours = SGroup::new(
            crate::tr("Your instructions"),
            vec![
                instructions_row(
                    self,
                    "writer-titles",
                    "Titles",
                    "Written when you ask a thread for one again.",
                    &self.pages.titles,
                ),
                instructions_row(
                    self,
                    "writer-branches",
                    "Worktree branches",
                    "Named from what you first ask, once the worktree is made.",
                    &self.pages.branches,
                ),
                instructions_row(
                    self,
                    "writer-changes",
                    "Commit messages and pull requests",
                    "Your style for them, over the repository's own and its template.",
                    &self.pages.changes,
                ),
                instructions_row(
                    self,
                    "writer-guides",
                    "Review guides",
                    "How a pull request's guide walks you through its changes.",
                    &self.pages.guides,
                ),
                instructions_row(
                    self,
                    "writer-transcripts",
                    "Dictation, cleaned up",
                    "Where you asked for what you dictate to be cleaned up before it goes in.",
                    &self.pages.transcripts,
                ),
            ],
        );
        carbon_page(
            "settings-writing",
            super::Tab::Writing.title(),
            crate::tr("u0 has no model; one of your agents writes for it."),
            self.carbon_settings_banner(super::Tab::Writing, cx),
            vec![writer, yours],
            query,
            faces,
        )
    }

    /// The writer, as its agent and model: the session's own agent, or
    /// one chosen.
    pub(super) fn writer_shown(&self) -> String {
        let w = &self.settings.writer;
        match &w.agent {
            None => crate::tr("The thread's agent").to_string(),
            Some(agent) => {
                let model = w.model.as_ref().map_or_else(
                    || crate::tr("its default").to_string(),
                    |m| self.model_name(agent, m).unwrap_or_else(|| m.clone()),
                );
                format!("{} · {model}", self.name_of(agent))
            }
        }
    }

    /// The writer: the session's own agent, or one switched on.
    fn writer_pick(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut agents: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("The thread's agent"), None)];
        agents.extend(
            (self.settings.enabled.iter()).map(|id| (self.name_of(id).into(), Some(id.clone()))),
        );
        let desk = cx.entity();
        super::srow::select(
            "writer",
            agents,
            &self.settings.writer.agent,
            false,
            move |agent, _, cx| {
                desk.update(cx, |this, cx| {
                    let w = &mut this.settings.writer;
                    if w.agent != agent {
                        w.model = None;
                    }
                    w.agent = agent;
                    this.save_settings();
                    cx.notify();
                });
            },
        )
    }

    /// The writer's model, among those its agent lists; the thread's own
    /// with the thread's agent.
    fn writer_model(&self, cx: &mut Context<Self>) -> AnyElement {
        let w = &self.settings.writer;
        let mut models: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("Its default model"), None)];
        if let Some(agent) = &w.agent {
            models.extend(
                (self
                    .option_values(Host::HERE, agent, &Category::Model)
                    .into_iter())
                .map(|(id, name)| (name.into(), Some(id))),
            );
        }
        let desk = cx.entity();
        super::srow::select(
            "writer-model",
            models,
            &w.model,
            w.agent.is_none(),
            move |model, _, cx| {
                desk.update(cx, |this, cx| {
                    this.settings.writer.model = model;
                    this.save_settings();
                    cx.notify();
                });
            },
        )
    }

    /// The name `agent` gives the model `value`, as a session of it said.
    pub(super) fn model_name(&self, agent: &str, value: &str) -> Option<String> {
        let options = &self.slot(self.pages.on, agent)?.probe.as_ref()?.options;
        let option = options
            .iter()
            .find(|o| o.category == Some(Category::Model))?;
        let (_, choices) = select_choices(&option.kind)?;
        choices.into_iter().find(|c| c.0 == value).map(|c| c.1)
    }

    /// The agents switched on, each with its models, to choose one from.
    /// `chosen` is ticked; picking one hands it to `set`.
    pub(super) fn models_menu(
        &self,
        mut menu: PopupMenu,
        desk: &Entity<Self>,
        chosen: (Option<&str>, Option<&str>),
        set: fn(&mut Self, Option<String>, Option<String>),
    ) -> PopupMenu {
        let pick = |label: String, on: bool, agent: Option<String>, model: Option<String>| {
            Self::menu_item(desk, label, move |this, _, cx| {
                set(this, agent.clone(), model.clone());
                cx.notify();
            })
            .checked(on)
        };
        for slot in &self.slots {
            let agent = slot.entry.id.clone();
            let on = chosen.0 == Some(agent.as_str());
            menu = menu.label(self.name_of(&agent)).item(pick(
                crate::tr("Its default model").into(),
                on && chosen.1.is_none(),
                Some(agent.clone()),
                None,
            ));
            let models = slot
                .probe
                .as_ref()
                .and_then(|p| {
                    p.options
                        .iter()
                        .find(|o| o.category == Some(Category::Model))
                })
                .and_then(|o| select_choices(&o.kind))
                .map(|c| c.1)
                .unwrap_or_default();
            for (value, name, _) in models {
                let is_chosen = on && chosen.1 == Some(value.as_str());
                menu = menu.item(pick(name, is_chosen, Some(agent.clone()), Some(value)));
            }
        }
        menu.min_w(px(300.))
    }
}

/// A field for your instructions, `state`, under what it is for.
fn instructions_row(
    desk: &Desk,
    id: &'static str,
    name: &str,
    about: &str,
    state: &Entity<TextareaState>,
) -> SRow {
    desk.local_srow(id, crate::tr(name), crate::tr(about))
        .policy_key("writer")
        .stacked()
        .keywords(["instructions"])
        .control(gpui::div().w_full().child(Textarea::new(state)))
}
