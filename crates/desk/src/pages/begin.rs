//! What a new thread begins with (`SetNewSessions`): all 5 `Everywhere` rows
//! (`Agent`, `Model`, `Mode`, `A new thread works`, `A worktree starts from`)
//! and the 5-column `Per project` `DataTable` + `Worktrees` link.

use std::collections::HashMap;

use agent_client_protocol::v1::schema::SessionConfigOptionCategory as Category;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        data_table::{DataTable, DataTableColumn, DataTableRow, TableSize},
    },
    tokens::ColorRole,
};

use super::Tab;
use super::srow::{SGroup, carbon_page, whole_row};
use crate::{
    desk::{Desk, Place},
    fonts::{Faces, Weighted as _},
    settings::{Chosen, Settings, WorktreeBase},
    theme, ui,
};

impl Desk {
    /// Settings › New threads (`SetNewSessions`).
    pub(super) fn new_threads_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut groups = vec![self.everywhere_group(cx)];
        if let Some(per_proj) = self.per_project_group(faces, cx) {
            groups.push(per_proj);
        }
        carbon_page(
            self.page_id("settings-new-threads"),
            Tab::NewThreads.title(),
            crate::tr(
                "What a new thread begins with, until you change it on the composer's chips. What you last chose for an agent in a project is what its next new thread there starts with.",
            ),
            self.carbon_settings_banner(Tab::NewThreads, cx),
            groups,
            query,
            faces,
        )
    }

    /// The `Everywhere` group: all 5 rows (`Agent`, `Model`, `Mode`,
    /// `A new thread works`, `A worktree starts from`) always visible.
    pub(super) fn everywhere_group(&self, cx: &mut Context<Self>) -> SGroup {
        let on = self.pages.on;
        let set = self.edited();
        let defaults = Settings::default();
        let agent = set.default_agent.clone();
        let effective_agent = agent
            .as_deref()
            .or_else(|| self.slots_on(on).next().map(|s| s.entry.id.as_str()));

        let mut agents: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("The thread on screen's"), None)];
        agents.extend((set.enabled.iter()).map(|id| (self.name_of(id).into(), Some(id.clone()))));
        let desk_agent = cx.entity();
        let desk_agent_reset = cx.entity();

        let mut listed: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("The agent's default"), None)];
        let mut model_about = crate::tr("Models of the active agent.").to_string();
        let mut mode_desc =
            crate::tr("The agent's own modes, as it lists them; u0 adds none.").to_string();

        if let Some(aid) = effective_agent {
            let aname = self.name_of(aid);
            model_about = crate::tr_with(
                "As %{agent} lists its models; your own ids too.",
                &[("agent", &aname)],
            )
            .to_string();
            mode_desc = crate::tr_with(
                "%{agent}'s own modes, as it lists them. In a thread, ⇧⌘A opens the mode menu.",
                &[("agent", &aname)],
            )
            .to_string();
            let hidden = set.hidden_models.get(aid);
            listed.extend(
                self.option_values(on, aid, &Category::Model)
                    .into_iter()
                    .filter(|(id, _)| {
                        set.default_model.as_deref() == Some(id.as_str())
                            || !hidden.is_some_and(|h| h.contains(id))
                    })
                    .map(|(id, name)| (name.into(), Some(id))),
            );
            for id in set.models.get(aid).into_iter().flatten() {
                if !listed.iter().any(|(_, v)| v.as_deref() == Some(id)) {
                    listed.push((id.clone().into(), Some(id.clone())));
                }
            }
        }

        let mut modes: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("The agent's default"), None)];
        if let Some(aid) = effective_agent {
            modes.extend(
                self.modes_of(on, aid)
                    .into_iter()
                    .map(|(id, name)| (name.into(), Some(id))),
            );
        }
        let current_mode = effective_agent.and_then(|aid| set.default_modes.get(aid).cloned());

        let desk_model = cx.entity();
        let desk_model_reset = cx.entity();
        let desk_mode = cx.entity();
        let desk_mode_reset = cx.entity();
        let desk_wt = cx.entity();
        let desk_wt_reset = cx.entity();
        let desk_from = cx.entity();
        let desk_from_reset = cx.entity();

        let aid_for_mode = effective_agent.map(str::to_owned);
        let aid_for_mode_reset = effective_agent.map(str::to_owned);
        let worktree_now = set.worktree;
        let from_now = set.worktree_from;

        let rows = vec![
            self.srow(
                "default_agent",
                crate::tr("Agent"),
                crate::tr(
                    "Who a new thread is with. Only agents switched on in Agents are offered.",
                ),
            )
            .modified(agent != defaults.default_agent, move |_, cx| {
                desk_agent_reset.update(cx, |this, cx| {
                    let s = this.edited_mut();
                    s.default_agent = None;
                    s.default_model = None;
                    this.save_edited();
                    cx.notify();
                });
            })
            .select(agents, &agent, move |picked, _, cx| {
                desk_agent.update(cx, |this, cx| {
                    let s = this.edited_mut();
                    if s.default_agent != picked {
                        s.default_model = None;
                    }
                    s.default_agent = picked;
                    this.save_edited();
                    cx.notify();
                });
            }),
            self.srow("default_model", crate::tr("Model"), model_about)
                .disabled(effective_agent.is_none() || self.edited_offline())
                .modified(set.default_model.is_some(), move |_, cx| {
                    desk_model_reset.update(cx, |this, cx| {
                        this.edited_mut().default_model = None;
                        this.save_edited();
                        cx.notify();
                    });
                })
                .select(listed, &set.default_model, move |picked, _, cx| {
                    desk_model.update(cx, |this, cx| {
                        this.edited_mut().default_model = picked;
                        this.save_edited();
                        cx.notify();
                    });
                }),
            self.srow("default_modes", crate::tr("Mode"), mode_desc)
                .disabled(effective_agent.is_none() || self.edited_offline())
                .modified(current_mode.is_some(), move |_, cx| {
                    if let Some(aid) = &aid_for_mode_reset {
                        let aid = aid.clone();
                        desk_mode_reset.update(cx, |this, cx| {
                            this.edited_mut().default_modes.remove(&aid);
                            this.save_edited();
                            cx.notify();
                        });
                    }
                })
                .select(modes, &current_mode, move |picked, _, cx| {
                    if let Some(aid) = &aid_for_mode {
                        let aid = aid.clone();
                        desk_mode.update(cx, |this, cx| {
                            let kept = &mut this.edited_mut().default_modes;
                            match picked {
                                Some(m) => kept.insert(aid, m),
                                None => kept.remove(&aid),
                            };
                            this.save_edited();
                            cx.notify();
                        });
                    }
                }),
            self.srow(
                "worktree",
                crate::tr("A new thread works"),
                crate::tr(
                    "In a git repository: in the folder, or a worktree of its own on a new branch.",
                ),
            )
            .modified(worktree_now != defaults.worktree, move |_, cx| {
                desk_wt_reset.update(cx, |this, cx| {
                    this.edited_mut().worktree = defaults.worktree;
                    this.save_edited();
                    cx.notify();
                });
            })
            .segmented(
                [
                    (crate::tr("Local"), false),
                    (crate::tr("New worktree"), true),
                ],
                worktree_now,
                move |picked, _, cx| {
                    desk_wt.update(cx, |this, cx| {
                        this.edited_mut().worktree = picked;
                        this.save_edited();
                        cx.notify();
                    });
                },
            ),
            self.srow(
                "worktree_from",
                crate::tr("A worktree starts from"),
                crate::tr("origin is fetched first; with no remote, or if the fetch fails, HEAD."),
            )
            .modified(from_now != defaults.worktree_from, move |_, cx| {
                desk_from_reset.update(cx, |this, cx| {
                    this.edited_mut().worktree_from = defaults.worktree_from;
                    this.save_edited();
                    cx.notify();
                });
            })
            .select(
                [
                    (
                        crate::tr("The remote's default branch"),
                        WorktreeBase::OriginDefault,
                    ),
                    (crate::tr("Local main"), WorktreeBase::LocalMain),
                    (
                        crate::tr("What is checked out (HEAD)"),
                        WorktreeBase::CurrentBranch,
                    ),
                ],
                &from_now,
                move |picked, _, cx| {
                    desk_from.update(cx, |this, cx| {
                        this.edited_mut().worktree_from = picked;
                        this.save_edited();
                        cx.notify();
                    });
                },
            ),
        ];

        SGroup::new(crate::tr("Everywhere"), rows)
            .description(crate::tr("For a project that holds no choice of its own."))
    }

    /// 5-column `Per project` `DataTable` listing every active project +
    /// `Forget` + `Worktrees` link footnote.
    pub(super) fn per_project_group(
        &self,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> Option<SGroup> {
        struct ProjRow {
            key: String,
            folder: std::path::PathBuf,
            name: String,
            where_sub: String,
            agent_name: String,
            agent_from: String,
            works_name: String,
            works_from: String,
            last_said: String,
            has_last: bool,
        }

        let on = self.pages.on;
        let set = self.edited();
        let mname = self
            .machine(on)
            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());

        let mut list: Vec<ProjRow> = Vec::new();
        for folder in &set.folders {
            let prefs = set.prefs.get(folder);
            if prefs.is_some_and(|p| p.archived) {
                continue;
            }
            let place = Place::new(on, folder.clone());
            if self.is_scratch(&place) {
                continue;
            }
            let name = self.project_name(&place);
            let held = self.held.get(&place);
            let is_git = held.is_some_and(|h| h.repo || !h.repos.is_empty());
            let repo_kind = match held {
                Some(h) if !h.repos.is_empty() => {
                    crate::tr_with("%{n} repositories", &[("n", &h.repos.len())]).to_string()
                }
                Some(h) if h.repo => crate::tr("git").to_string(),
                _ => crate::tr("not a repository").to_string(),
            };
            let where_sub = format!("{mname} · {repo_kind}");

            let own_agent = prefs.and_then(|p| p.agent.as_deref());
            let eff_agent = own_agent
                .or(set.default_agent.as_deref())
                .or_else(|| self.slots_on(on).next().map(|s| s.entry.id.as_str()));
            let agent_name = eff_agent.map_or_else(|| "—".to_owned(), |id| self.name_of(id));
            let agent_from = crate::tr(if own_agent.is_some() {
                "its own"
            } else {
                "everywhere's"
            })
            .to_string();

            let own_wt =
                prefs.and_then(|p| p.over.get("worktree").and_then(serde_json::Value::as_bool));
            let (works_name, works_from) = if is_git {
                let wt = own_wt.unwrap_or(set.worktree);
                (
                    crate::tr(if wt { "New worktree" } else { "Local" }).to_string(),
                    crate::tr(if own_wt.is_some() {
                        "its own"
                    } else {
                        "everywhere's"
                    })
                    .to_string(),
                )
            } else {
                (
                    crate::tr("In the folder").to_string(),
                    crate::tr("no git, so no worktree").to_string(),
                )
            };

            let last_entries: Vec<String> = prefs
                .map(|p| {
                    p.last
                        .iter()
                        .filter(|(_, c)| !is_empty(c))
                        .map(|(agent, c)| {
                            format!(
                                "{} · {}",
                                self.name_of(agent),
                                self.chosen_said(on, agent, c)
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let has_last = !last_entries.is_empty();
            let last_said = if has_last {
                last_entries.join("; ")
            } else {
                crate::tr("Nothing yet: the agent's defaults").to_string()
            };

            list.push(ProjRow {
                key: folder.display().to_string(),
                folder: folder.clone(),
                name,
                where_sub,
                agent_name,
                agent_from,
                works_name,
                works_from,
                last_said,
                has_last,
            });
        }

        if list.is_empty() {
            return None;
        }

        let mut meta_map: HashMap<String, ProjRow> = HashMap::new();
        let rows: Vec<DataTableRow> = list
            .into_iter()
            .map(|r| {
                let row = DataTableRow::new(r.key.clone())
                    .cell("project", r.name.clone())
                    .cell("agent", r.agent_name.clone())
                    .cell("works", r.works_name.clone())
                    .cell("last", r.last_said.clone())
                    .cell("act", if r.has_last { "1" } else { "" });
                meta_map.insert(r.key.clone(), r);
                row
            })
            .collect();

        let meta_rc = std::rc::Rc::new(meta_map);
        let (m1, m2, m3, m4) = (meta_rc.clone(), meta_rc.clone(), meta_rc.clone(), meta_rc);
        let desk_forget = cx.entity();
        let offline = self.edited_offline()
            || self.edited_unreadable()
            || crate::policy::current().is_err()
            || crate::policy::locked("prefs").is_some();
        let faces_1 = faces.clone();
        let faces_2 = faces.clone();
        let faces_3 = faces.clone();

        let columns = vec![
            DataTableColumn::new("project", crate::tr("Project")).render(move |val, row| {
                let sub = m1.get(row.id.as_ref()).map(|r| r.where_sub.clone());
                div()
                    .flex()
                    .flex_col()
                    .child(ui::text(&faces_1, val.clone()).weight(gpui::FontWeight::SEMIBOLD))
                    .when_some(sub, |d, s| d.child(ui::fine(&faces_1, s)))
                    .into_any_element()
            }),
            DataTableColumn::new("agent", crate::tr("Agent")).render(move |val, row| {
                let sub = m2.get(row.id.as_ref()).map(|r| r.agent_from.clone());
                div()
                    .flex()
                    .flex_col()
                    .child(ui::text(&faces_2, val.clone()))
                    .when_some(sub, |d, s| d.child(ui::fine(&faces_2, s)))
                    .into_any_element()
            }),
            DataTableColumn::new("works", crate::tr("Works")).render(move |val, row| {
                let sub = m3.get(row.id.as_ref()).map(|r| r.works_from.clone());
                div()
                    .flex()
                    .flex_col()
                    .child(ui::text(&faces_3, val.clone()))
                    .when_some(sub, |d, s| d.child(ui::fine(&faces_3, s)))
                    .into_any_element()
            }),
            DataTableColumn::new("last", crate::tr("Last chosen")),
            DataTableColumn::new("act", "")
                .align_end()
                .render(move |_, row| {
                    let info = m4.get(row.id.as_ref());
                    let Some(info) = info.filter(|r| r.has_last) else {
                        return div().into_any_element();
                    };
                    let folder = info.folder.clone();
                    let desk = desk_forget.clone();
                    CarbonButton::new(
                        SharedString::from(format!("forget-proj-{}", row.id)),
                        crate::tr("Forget"),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .disabled(offline)
                    .on_click(move |_, _, cx| {
                        let f = folder.clone();
                        desk.update(cx, |this, cx| {
                            if let Some(p) = this.edited_mut().prefs.get_mut(&f) {
                                p.last.clear();
                            }
                            this.save_edited();
                            cx.notify();
                        });
                    })
                    .into_any_element()
                }),
        ];

        let desk_wt = cx.entity();
        let footnote = div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap(px(4.))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(theme::role(ColorRole::TextSecondary))
            .child(crate::tr(
                "Forget clears what was last chosen there, so its next new thread takes the agent's defaults. Branch names, the worktree location and submodules are in",
            ))
            .child(
                div()
                    .id("new-sessions-go-worktrees")
                    .cursor_pointer()
                    .text_color(theme::role(ColorRole::LinkPrimary))
                    .hover(gpui::Styled::underline)
                    .child(crate::tr("Worktrees"))
                    .on_click(move |_, window, cx| {
                        desk_wt.update(cx, |this, cx| {
                            this.pick_settings_tab(Tab::Worktrees, window, cx);
                        });
                    }),
            );

        Some(
            SGroup::of(
                crate::tr("Per project"),
                vec![
                    whole_row(
                        "new-threads-per-proj-table-row",
                        "per project agent works last chosen forget",
                        DataTable::new("new-threads-per-project")
                            .size(TableSize::Sm)
                            .search(false)
                            .page_size(8)
                            .columns(columns)
                            .rows(rows),
                    ),
                    whole_row("new-threads-wt-note", "worktrees branch", footnote),
                ],
            )
            .description(crate::tr(
                "Each project's agent and where it works are set in Projects; the model, effort and mode are what you last chose there.",
            )),
        )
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
    pub(super) fn modes_of(&self, host: HostAlias, agent: &str) -> Vec<(String, String)> {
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

type HostAlias = crate::hub::Host;

/// Whether nothing was chosen.
fn is_empty(c: &Chosen) -> bool {
    c.options.is_empty() && c.mode.is_none()
}
