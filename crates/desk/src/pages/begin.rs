//! What a new thread begins with (`SetNewSessions`): the agent, model and
//! mode everywhere, and what each project last chose, to forget.

use agent_client_protocol::v1::schema::SessionConfigOptionCategory as Category;
use gpui::{Context, SharedString};
use u0ui::components::button::ButtonVariant;

use super::srow::{SGroup, SRow};
use crate::{desk::Desk, desk::Place, settings::Chosen};

impl Desk {
    /// The `Everywhere` group: the agent, model and mode a new thread
    /// begins with in a project that holds no choice of its own.
    pub(super) fn everywhere_group(&self, cx: &mut Context<Self>) -> SGroup {
        let on = self.pages.on;
        let set = self.edited();
        let agent = set.default_agent.clone();
        let mut agents: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("The thread on screen's"), None)];
        agents.extend((set.enabled.iter()).map(|id| (self.name_of(id).into(), Some(id.clone()))));
        let desk = cx.entity();
        let mut rows = vec![
            self.srow(
                "default_agent",
                crate::tr("Agent"),
                crate::tr("Who a new thread is with, of the agents switched on."),
            )
            .select(agents, &agent, move |picked, _, cx| {
                desk.update(cx, |this, cx| {
                    let set = this.edited_mut();
                    if set.default_agent != picked {
                        set.default_model = None;
                    }
                    set.default_agent = picked;
                    this.save_edited();
                    cx.notify();
                });
            }),
        ];
        let Some(agent) = agent else {
            return SGroup::new(crate::tr("Everywhere"), rows)
                .description(crate::tr("For a project that holds no choice of its own."));
        };
        let name = self.name_of(&agent);
        let mut listed: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("The agent's default"), None)];
        listed.extend(
            self.option_values(on, &agent, &Category::Model)
                .into_iter()
                .map(|(id, name)| (name.into(), Some(id))),
        );
        for id in set.models.get(&agent).into_iter().flatten() {
            if !listed.iter().any(|(_, v)| v.as_deref() == Some(id)) {
                listed.push((id.clone().into(), Some(id.clone())));
            }
        }
        let desk = cx.entity();
        rows.push(
            self.srow(
                "default_model",
                crate::tr("Model"),
                crate::tr_with("As %{agent} lists its models.", &[("agent", &name)]),
            )
            .select(listed, &set.default_model, move |picked, _, cx| {
                desk.update(cx, |this, cx| {
                    this.edited_mut().default_model = picked;
                    this.save_edited();
                    cx.notify();
                });
            }),
        );
        let mut modes: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("The agent's default"), None)];
        modes.extend(
            self.modes_of(on, &agent)
                .into_iter()
                .map(|(id, name)| (name.into(), Some(id))),
        );
        let mode = set.default_modes.get(&agent).cloned();
        let desk = cx.entity();
        rows.push(
            self.srow(
                "default_modes",
                crate::tr("Mode"),
                crate::tr_with(
                    "%{agent}'s own modes, as it lists them.",
                    &[("agent", &name)],
                ),
            )
            .select(modes, &mode, move |picked, _, cx| {
                desk.update(cx, |this, cx| {
                    let kept = &mut this.edited_mut().default_modes;
                    match picked {
                        Some(m) => kept.insert(agent.clone(), m),
                        None => kept.remove(&agent),
                    };
                    this.save_edited();
                    cx.notify();
                });
            }),
        );
        SGroup::new(crate::tr("Everywhere"), rows)
            .description(crate::tr("For a project that holds no choice of its own."))
    }

    /// The `Per project` group: what each project last chose, and Forget.
    /// None while no project has chosen anything.
    pub(super) fn per_project_group(&self, cx: &mut Context<Self>) -> Option<SGroup> {
        let on = self.pages.on;
        let set = self.edited();
        let rows: Vec<SRow> = (set.folders.iter())
            .filter_map(|folder| {
                let said: Vec<String> = (set.prefs.get(folder)?.last.iter())
                    .filter(|(_, c)| !is_empty(c))
                    .map(|(agent, c)| {
                        format!(
                            "{} · {}",
                            self.name_of(agent),
                            self.chosen_said(on, agent, c)
                        )
                    })
                    .collect();
                if said.is_empty() {
                    return None;
                }
                let place = Place::new(on, folder.clone());
                let desk = cx.entity();
                let folder = folder.clone();
                Some(
                    SRow::new(
                        SharedString::from(format!("last-{}", folder.display())),
                        self.project_name(&place),
                    )
                    .description(said.join("; "))
                    .disabled(self.edited_offline())
                    .button(
                        crate::tr("Forget"),
                        ButtonVariant::Ghost,
                        move |_, cx| {
                            desk.update(cx, |this, cx| {
                                if let Some(p) = this.edited_mut().prefs.get_mut(&folder) {
                                    p.last.clear();
                                }
                                this.save_edited();
                                cx.notify();
                            });
                        },
                    ),
                )
            })
            .collect();
        (!rows.is_empty()).then(|| {
            SGroup::new(crate::tr("Per project"), rows).description(crate::tr(
                "What was last chosen there. Forget, and its next thread takes the defaults.",
            ))
        })
    }

    /// The values an option of `category` takes in a session of `agent`
    /// on `host`, `(id, name)` each, as its probe's session listed them.
    pub(super) fn option_values(
        &self,
        host: crate::hub::Host,
        agent: &str,
        category: &Category,
    ) -> Vec<(String, String)> {
        (self.slot(host, agent).and_then(|s| s.probe.as_ref()))
            .and_then(|p| {
                p.options
                    .iter()
                    .find(|o| o.category.as_ref() == Some(category))
            })
            .and_then(|o| crate::thread::select_choices(&o.kind))
            .map(|(_, all)| all.into_iter().map(|(id, name, _)| (id, name)).collect())
            .unwrap_or_default()
    }

    /// The modes a session of `agent` on `host` offers, `(id, name)` each:
    /// its modes, else its option of the mode category.
    fn modes_of(&self, host: crate::hub::Host, agent: &str) -> Vec<(String, String)> {
        let modes = (self.slot(host, agent).and_then(|s| s.probe.as_ref()))
            .and_then(|p| p.modes.as_ref())
            .map(|m| {
                (m.available_modes.iter())
                    .map(|x| (x.id.0.to_string(), x.name.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if modes.is_empty() {
            self.option_values(host, agent, &Category::Mode)
        } else {
            modes
        }
    }

    /// What `chosen` says, by the names `agent` gives its values.
    fn chosen_said(&self, host: crate::hub::Host, agent: &str, chosen: &Chosen) -> String {
        let named = |id: &str| -> String {
            (self.slot(host, agent).and_then(|s| s.probe.as_ref()))
                .into_iter()
                .flat_map(|p| &p.options)
                .filter_map(|o| crate::thread::select_choices(&o.kind))
                .flat_map(|(_, all)| all)
                .chain(
                    self.modes_of(host, agent)
                        .into_iter()
                        .map(|(i, n)| (i, n, false)),
                )
                .find(|(i, _, _)| i == id)
                .map_or_else(|| id.to_owned(), |(_, n, _)| n)
        };
        (chosen.options.values().map(String::as_str))
            .chain(chosen.mode.as_deref())
            .map(named)
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// Whether nothing was chosen.
fn is_empty(c: &Chosen) -> bool {
    c.options.is_empty() && c.mode.is_none()
}
