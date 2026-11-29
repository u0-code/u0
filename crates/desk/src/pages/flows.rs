//! The Workflows workspace page (`Workflows` board): agent steps, commands
//! and questions, started by hand, on a schedule or by a webhook; run
//! history on the left and numbered step timeline on the right.

use std::time::SystemTime;

use gpui::base::SelectableText;
use gpui::component::scroll::ScrollableElement as _;
use gpui::{Context, Div, IntoElement, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        FieldSize, Input,
        tabs::{Tabs, TabsTrigger, TabsVariant},
    },
    prelude::*,
    t3::{
        Spin,
        base::fmt_elapsed,
        workspace::{RunState, WorkflowStateWord},
    },
    theme::LayerLevel,
};

use crate::{
    desk::{Desk, Place},
    proto::Call,
    store,
    tasks::{Schedule, Task},
    theme, when,
    workflows::{Run, State, Step, Workflow},
};

fn map_run_state(state: &State) -> RunState {
    match state {
        State::Going => RunState::Running,
        State::Asking => RunState::Waiting,
        State::Done => RunState::Succeeded,
        State::Paused(_) => RunState::Failed,
        State::Stopped(_) | State::Cancelled | State::Skipped => RunState::Cancelled,
    }
}

fn run_state_label(state: &State) -> SharedString {
    match state {
        State::Going => crate::tr("Going"),
        State::Asking => crate::tr("Waits on you"),
        State::Done => crate::tr("Done"),
        State::Paused(_) => crate::tr("Paused"),
        State::Stopped(_) => crate::tr("Stopped"),
        State::Cancelled => crate::tr("Cancelled"),
        State::Skipped => crate::tr("Skipped"),
    }
}

impl Desk {
    /// Any scheduled/webhook task on the active workflows host that starts `workflow`.
    fn workflow_task(&self, workflow: &str) -> Option<&Task> {
        self.tasks_on(self.flows_host())?
            .as_ref()
            .ok()?
            .iter()
            .find(|t| t.workflow.as_deref() == Some(workflow))
    }

    /// Top bar of the Workflows workspace page (`.r2-top`).
    pub(crate) fn workflows_topbar(
        &self,
        left: Div,
        right: Div,
        _cx: &mut Context<Self>,
    ) -> (Div, Div) {
        let host = self.flows_host();
        let count = self.flows.list.iter().filter(|r| r.is_ok()).count();
        let asking = self.flows.runs.as_ref().ok().map_or(0, |rs| {
            rs.iter()
                .filter(|r| matches!(r.state, State::Asking))
                .count()
        });
        let next_at = (self.tasks_on(host).and_then(|r| r.as_ref().ok())).and_then(|ts| {
            ts.iter()
                .filter(|t| !t.paused && t.workflow.is_some())
                .filter_map(|t| t.next)
                .min()
        });
        let now = SystemTime::now();
        let ctx_line = if asking == 1 {
            crate::tr_with("%{n} workflows · 1 run needs you", &[("n", &count)])
        } else if asking > 1 {
            crate::tr_with(
                "%{n} workflows · %{runs} runs need you",
                &[("n", &count), ("runs", &asking)],
            )
        } else if let Some(ts) = next_at {
            let at = when::short_at(store::time(ts), now, self.settings.twelve);
            crate::tr_with(
                "%{n} workflows · next run %{when}",
                &[("n", &count), ("when", &at)],
            )
        } else {
            crate::tr_with("%{n} workflows", &[("n", &count)])
        };
        let folder = crate::workflows::folder(self.home_on(host));
        let here = host == crate::hub::Host::HERE;
        let line = div()
            .type_style(TypeStyle::BodyCompact01)
            .text_color(theme::role(ColorRole::TextSecondary))
            .child(ctx_line);
        (
            left.child(line),
            right.when(here, |r| {
                r.child(
                    Button::new("wf-finder-btn", crate::tr("Show in Finder"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Folder)
                        .on_click(move |_, _, cx| {
                            let shown = Some(folder.as_path())
                                .filter(|p| p.is_dir())
                                .or(folder.parent())
                                .unwrap_or(&folder);
                            cx.reveal_path(shown);
                        }),
                )
            }),
        )
    }

    /// What does not read: runs.json, said in a banner, and the workflow
    /// files, each with why and, on this Mac, Open; none, nothing.
    fn unreadable_flows(&self, cx: &mut Context<Self>) -> Option<Div> {
        let host = self.flows_host();
        let folder = crate::workflows::folder(self.home_on(host));
        let here = host == crate::hub::Host::HERE;
        let rows: Vec<Div> = self
            .flows
            .list
            .iter()
            .enumerate()
            .filter_map(|(n, f)| f.as_ref().err().map(|e| (n, e)))
            .map(|(n, (name, why))| {
                let file_name = if std::path::Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                {
                    name.clone()
                } else {
                    format!("{name}.json")
                };
                let path = folder.join(&file_name);
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .min_h(px(48.))
                    .px(px(16.))
                    .py(px(8.))
                    .bg(theme::role(ColorRole::Layer01))
                    .border_1()
                    .border_color(theme::role(ColorRole::SupportError))
                    .child(
                        Icon::carbon(CarbonIcon::ErrorFilled)
                            .size(IconSize::S16)
                            .color(theme::role(ColorRole::SupportError)),
                    )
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
                                    .child(file_name),
                            )
                            .child(
                                div()
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::SupportError))
                                    .child(SelectableText::new(("flow-err-why", n), why.clone())),
                            ),
                    )
                    .when(here, |d| {
                        d.child(
                            Button::new(
                                SharedString::from(format!("flow-open-err-{n}")),
                                crate::tr("Open"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Edit)
                            .on_click(cx.listener(
                                move |this, _, _, _| {
                                    this.edit(path.clone(), None);
                                },
                            )),
                        )
                    })
            })
            .collect();
        let runs_bad = self.flows.runs.as_ref().err().map(|why| {
            crate::desk::banners::banner(
                "runs-bad-file",
                u0ui::components::alert::AlertVariant::Error,
                crate::tr("runs.json does not read"),
                self.tidy_why(why),
                None,
                None,
            )
        });
        (runs_bad.is_some() || !rows.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(runs_bad)
                .children(rows)
        })
    }

    /// Full Workflows workspace page (`Workflows` board).
    pub(crate) fn workflows_page(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let valid: Vec<&Workflow> = self.flows.list.iter().flatten().collect();
        let header = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .type_style(TypeStyle::Heading04)
                    .text_color(theme::role(ColorRole::TextPrimary))
                    .child(crate::tr("Workflows")),
            )
            .child(
                div()
                    .type_style(TypeStyle::Body01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(crate::tr(
                        "Your files in ~/.u0/workflows/: steps that prompt an agent, run a command or ask you. The server runs them, so a run goes on while the window is closed.",
                    )),
            );

        let host = self.flows_host();
        let offline = self.flows_offline();
        let can_start = self.settings_on(host).workflows_enabled && !offline;
        if valid.is_empty() {
            use u0ui::components::empty::{
                Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle,
            };
            let path = crate::workflows::folder(self.home_on(host));
            let folder = Desk::shown(&path);
            let here = host == crate::hub::Host::HERE;
            return div()
                .id("workflows-workspace")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(24.))
                        .w_full()
                        .max_w(px(1040.))
                        .pt(px(28.))
                        .pb(px(32.))
                        .px(px(40.))
                        .child(header)
                        .children(self.unreadable_flows(cx))
                        .child(
                            Empty::new()
                                .child(
                                    EmptyHeader::new()
                                        .child(EmptyTitle::new(crate::tr("No workflows yet")))
                                        .child(EmptyDescription::new(crate::tr_with(
                                            "A workflow is a JSON file of yours in %{folder}: steps an agent, a command or a question. It is read as it is listed or started.",
                                            &[("folder", &folder)],
                                        ))),
                                )
                                // The folder is revealed where it is on this
                                // Mac; before the first workflow is saved it
                                // is not there yet, and its home is shown.
                                .when(here, |e| {
                                    e.child(
                                        EmptyContent::new().child(
                                            Button::new(
                                                "wf-empty-folder",
                                                crate::tr("Open the folder"),
                                            )
                                            .variant(ButtonVariant::Secondary)
                                            .size(ButtonSize::Sm)
                                            .icon(CarbonIcon::FolderOpen)
                                            .on_click(move |_, _, cx| {
                                                let shown = Some(path.as_path())
                                                    .filter(|p| p.is_dir())
                                                    .or(path.parent())
                                                    .unwrap_or(&path);
                                                cx.reveal_path(shown);
                                            }),
                                        ),
                                    )
                                }),
                        ),
                );
        }

        let chosen = self
            .flows
            .selected
            .as_deref()
            .and_then(|name| valid.iter().copied().find(|f| f.name == name))
            .or_else(|| {
                let latest = self.flows.runs.as_ref().ok()?.last()?;
                valid.iter().copied().find(|f| f.name == latest.workflow)
            })
            .unwrap_or(valid[0]);

        let desk_tabs = cx.entity();
        let mut tabs = Tabs::new("wf-tabs")
            .variant(TabsVariant::Line)
            .label(crate::tr("Workflows"))
            .value(chosen.name.clone())
            .on_value_change(move |picked, _, cx| {
                desk_tabs.update(cx, |this, cx| {
                    this.flows.selected = Some(picked.to_string());
                    this.flows.selected_run = None;
                    cx.notify();
                });
            });
        for f in &valid {
            let proj = f.project.as_ref().map_or_else(
                || crate::tr("All projects").to_string(),
                |p| self.project_name(&Place::new(host, p.clone())),
            );
            let sub = steps_line(f.steps.len(), &proj);
            tabs = tabs.trigger(TabsTrigger::new(
                f.name.clone(),
                format!("{} · {sub}", f.name),
            ));
        }
        let tabs = div().mt(px(24.)).child(tabs);

        // Metadata + action row (`.wf-metarow`).
        let task = self.workflow_task(&chosen.name).cloned();
        let proj_name = chosen.project.as_ref().map_or_else(
            || crate::tr("All projects").to_string(),
            |p| self.project_name(&Place::new(host, p.clone())),
        );
        let agent_name = chosen
            .agent
            .as_deref()
            .or_else(|| self.slots_on(host).next().map(|s| s.entry.id.as_str()))
            .map(|id| self.name_of(id));
        let trigger_desc = match &task {
            Some(t) => match &t.schedule {
                Schedule::Hook(h) if h.signed => {
                    crate::tr("Webhook, HMAC-signed · payload is data, not instructions")
                        .to_string()
                }
                Schedule::Hook(_) => {
                    crate::tr("Webhook · payload is data, not instructions").to_string()
                }
                _ => crate::tr("Scheduled · runs unattended").to_string(),
            },
            None => crate::tr("Started by hand").to_string(),
        };
        let mut where_parts = vec![format!("{}.json", chosen.name)];
        if let Some(ag) = &agent_name {
            where_parts.push(ag.clone());
        }
        where_parts.push(proj_name);
        where_parts.push(trigger_desc);
        let meta_where = where_parts.join(" · ");

        let flow_run_name = chosen.name.clone();
        let desk_run = cx.entity();
        let mut meta_left = div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .gap(px(24.))
            .type_style(TypeStyle::Label01)
            .text_color(theme::role(ColorRole::TextSecondary));
        if !chosen.about.is_empty() {
            meta_left = meta_left
                .child(div().truncate().child(chosen.about.clone()))
                .child(
                    div()
                        .flex_none()
                        .w(px(1.))
                        .h(px(12.))
                        .bg(theme::role(ColorRole::BorderSubtle01)),
                );
        }
        meta_left = meta_left.child(div().flex_none().whitespace_nowrap().child(meta_where));

        let mut metarow = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .mt(px(12.))
            .child(meta_left)
            .child(div().flex_1());

        if let Some(t) = task {
            let desk_pause = cx.entity();
            let tip = if t.paused {
                crate::tr("Resume trigger")
            } else {
                crate::tr("Pause trigger")
            };
            let icon = if t.paused {
                CarbonIcon::Play
            } else {
                CarbonIcon::Pause
            };
            metarow = metarow.child(
                Button::new("wf-pause-trigger", tip)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon_only(true)
                    .icon(icon)
                    .disabled(offline)
                    .on_click(move |_, _, cx| {
                        let mut next = t.clone();
                        next.paused = !next.paused;
                        desk_pause.update(cx, |this, cx| {
                            this.call(host, Call::SetTask(next));
                            cx.notify();
                        });
                    }),
            );
        }

        if let Some(inp) = &self.flows.input {
            metarow = metarow.child(
                div().w(px(200.)).child(
                    Input::new("wf-run-input", inp)
                        .size(FieldSize::Sm)
                        .layer(LayerLevel::One)
                        .disabled(!can_start),
                ),
            );
        }

        metarow = metarow.child(
            Button::new("wf-run-now-btn", crate::tr("Start"))
                .variant(ButtonVariant::Tertiary)
                .size(ButtonSize::Sm)
                .disabled(!can_start)
                .on_click(move |_, window, cx| {
                    let n = flow_run_name.clone();
                    desk_run.update(cx, |this, cx| this.start_flow(n, window, cx));
                }),
        );

        // Two-column Runs + Run Detail.
        let now = SystemTime::now();
        let now_secs = store::secs(now);
        let flow_runs: Vec<&Run> = self
            .flows
            .runs
            .as_ref()
            .map(|all| {
                all.iter()
                    .rev()
                    .filter(|r| r.workflow == chosen.name)
                    .collect()
            })
            .unwrap_or_default();

        let active_run = self
            .flows
            .selected_run
            .and_then(|id| flow_runs.iter().copied().find(|r| r.id == id))
            .or_else(|| flow_runs.first().copied());

        let mut runs_col = div().flex().flex_col().flex_none().w(px(288.)).child(
            div()
                .flex()
                .items_center()
                .h(px(32.))
                .pl(px(12.))
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextSecondary))
                .child(crate::tr_with(
                    "Runs of %{flow} · %{n}",
                    &[("flow", &chosen.name), ("n", &flow_runs.len())],
                )),
        );

        if flow_runs.is_empty() {
            runs_col = runs_col.child(
                div()
                    .pl(px(12.))
                    .py(px(8.))
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextHelper))
                    .child(crate::tr("No runs yet")),
            );
        } else {
            for r in &flow_runs {
                let rid = r.id;
                let selected = active_run.is_some_and(|a| a.id == rid);
                let title_str = if r.input.trim().is_empty() {
                    format!("#{rid}")
                } else {
                    r.input.clone()
                };
                let trig = if r.trigger.is_empty() {
                    crate::tr("By hand").to_string()
                } else {
                    r.trigger.clone()
                };
                let started = started_said(r.began, now);
                let meta_line = format!("{trig} · {started}");
                let desk_r = cx.entity();
                runs_col = runs_col.child(
                    div()
                        .id(SharedString::from(format!("wf-run-{rid}")))
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .w_full()
                        .min_h(px(52.))
                        .px(px(12.))
                        .py(px(6.))
                        .cursor_pointer()
                        .when(selected, |d| d.bg(theme::role(ColorRole::LayerSelected01)))
                        .when(!selected, |d| {
                            d.hover(|s| s.bg(theme::role(ColorRole::LayerHover01)))
                        })
                        .when(selected, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left_0()
                                    .w(px(3.))
                                    .bg(theme::role(ColorRole::BorderInteractive)),
                            )
                        })
                        .on_click(move |_, _, cx| {
                            desk_r.update(cx, |this, cx| {
                                this.flows.selected_run = Some(rid);
                                cx.notify();
                            });
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .type_style(TypeStyle::Code02)
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme::role(ColorRole::TextPrimary))
                                        .truncate()
                                        .child(title_str),
                                )
                                .child(
                                    div()
                                        .type_style(TypeStyle::Label01)
                                        .text_color(theme::role(ColorRole::TextSecondary))
                                        .truncate()
                                        .child(meta_line),
                                ),
                        )
                        .child(
                            WorkflowStateWord::new(map_run_state(&r.state))
                                .label(run_state_label(&r.state)),
                        ),
                );
            }
        }
        let desk_settings = cx.entity();
        runs_col = runs_col.child(
            div()
                .mt(px(12.))
                .px(px(12.))
                .flex()
                .flex_wrap()
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextSecondary))
                .child(crate::tr("Every workflow’s runs, nightly and triage too: "))
                .child(
                    div()
                        .id("wf-all-runs-settings")
                        .cursor_pointer()
                        .text_color(theme::role(ColorRole::LinkPrimary))
                        .hover(|s| s.text_color(theme::role(ColorRole::LinkPrimaryHover)))
                        .child(crate::tr("Settings › Workflows › Runs"))
                        .on_click(move |_, window, cx| {
                            desk_settings.update(cx, |this, cx| {
                                this.open_settings_tab(crate::pages::Tab::Workflows, window, cx);
                            });
                        }),
                ),
        );

        let detail_col = match active_run {
            Some(run) => self.workflow_run_detail(chosen, run, now, now_secs, cx),
            None => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .pl(px(32.))
                .border_l_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(
                    div()
                        .py(px(12.))
                        .type_style(TypeStyle::Body01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(crate::tr("No runs yet")),
                ),
        };

        div()
            .id("workflows-workspace")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(px(1040.))
                    .pt(px(28.))
                    .pb(px(32.))
                    .px(px(40.))
                    .child(header)
                    .children(self.unreadable_flows(cx).map(|d| d.mt(px(16.))))
                    .child(tabs)
                    .child(metarow)
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(32.))
                            .mt(px(24.))
                            .child(runs_col)
                            .child(detail_col),
                    ),
            )
    }

    /// Right-column detail timeline for a single workflow `run` (`.wf-detail`).
    fn workflow_run_detail(
        &self,
        flow: &Workflow,
        run: &Run,
        now: SystemTime,
        now_secs: u64,
        cx: &mut Context<Self>,
    ) -> Div {
        let offline = self.flows_offline();
        let total_steps = flow.steps.len().max(run.done.len());
        // Determine which step index failed or stopped.
        let last_done_failed = matches!(run.state, State::Paused(_))
            && run
                .done
                .last()
                .is_some_and(|d| d.exit_code.is_some_and(|c| c != 0));
        let failed_idx = match &run.state {
            State::Paused(_) if last_done_failed => Some(run.done.len().saturating_sub(1)),
            State::Paused(_) => Some(run.done.len()),
            _ => None,
        };
        let stopped_idx = match &run.state {
            State::Stopped(_) if total_steps > 0 => {
                Some(run.done.len().min(total_steps.saturating_sub(1)))
            }
            _ => None,
        };

        let sub_line = started_line(run, failed_idx.or(stopped_idx), now);

        let show_full_log = self.flows.full_log == Some(run.id);
        let mut items: Vec<gpui::AnyElement> = Vec::new();

        for idx in 0..total_steps {
            let is_last = idx + 1 == total_steps;
            let step_def = flow.steps.get(idx);
            let done = run.done.get(idx);
            let step_name = step_def
                .map(|s| s.name().to_owned())
                .or_else(|| done.map(|d| d.name.clone()))
                .unwrap_or_else(|| format!("Step {}", idx + 1));
            let base = format!("{}. {step_name}", idx + 1);
            let numbered = match step_def {
                Some(Step::Agent { agent, after, .. }) => {
                    let ag = agent
                        .as_deref()
                        .or(flow.agent.as_deref())
                        .map(|id| self.name_of(id));
                    let after_txt = after
                        .as_deref()
                        .map(|a| crate::tr_with(", after %{prev}", &[("prev", &a)]).to_string())
                        .unwrap_or_default();
                    match ag {
                        Some(ag) => format!("{base} · {ag}{after_txt}"),
                        None => format!("{base}{after_txt}"),
                    }
                }
                Some(Step::Ask { .. }) => format!("{base} · {}", crate::tr("asks you")),
                Some(Step::Run { command, .. }) => {
                    let mut parts = command.split_whitespace();
                    let prog = parts.next().unwrap_or("");
                    let sub = parts.next().filter(|p| !p.starts_with('-'));
                    let cmd = match sub {
                        Some(s @ ("tag" | "commit" | "push" | "test" | "build" | "check")) => {
                            format!("{prog} {s}")
                        }
                        _ => prog.to_owned(),
                    };
                    format!(
                        "{base} · {}",
                        crate::tr_with("runs %{cmd}", &[("cmd", &cmd)])
                    )
                }
                None => base,
            };

            let is_failed = failed_idx == Some(idx);
            let is_stopped = stopped_idx == Some(idx);
            let is_succeeded = !is_failed && !is_stopped && done.is_some();
            let is_asking = matches!(run.state, State::Asking) && idx == run.done.len();
            let is_running = matches!(run.state, State::Going) && idx == run.done.len();

            let mark: gpui::AnyElement = if is_running {
                Spin::new(SharedString::from(format!("wf-spin-{}-{idx}", run.id)))
                    .into_any_element()
            } else if is_succeeded {
                Icon::carbon(CarbonIcon::CheckmarkFilled)
                    .size_length(px(16.))
                    .color(theme::role(ColorRole::SupportSuccess))
                    .into_any_element()
            } else if is_failed {
                Icon::carbon(CarbonIcon::ErrorFilled)
                    .size_length(px(16.))
                    .color(theme::role(ColorRole::SupportError))
                    .into_any_element()
            } else if is_stopped {
                Icon::carbon(CarbonIcon::StopFilled)
                    .size_length(px(16.))
                    .color(theme::role(ColorRole::IconSecondary))
                    .into_any_element()
            } else if is_asking {
                Icon::carbon(CarbonIcon::Help)
                    .size_length(px(16.))
                    .color(theme::role(ColorRole::SupportInfo))
                    .into_any_element()
            } else {
                Icon::carbon(CarbonIcon::CircleDash)
                    .size_length(px(16.))
                    .color(theme::role(ColorRole::IconSecondary))
                    .into_any_element()
            };

            let pending = !is_succeeded && !is_failed && !is_stopped && !is_asking && !is_running;
            let mut right_meta = div()
                .flex()
                .items_baseline()
                .gap(px(6.))
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(if pending {
                    ColorRole::TextHelper
                } else {
                    ColorRole::TextSecondary
                }));

            if let Some(d) = done {
                right_meta = right_meta.child(fmt_elapsed(d.secs));
                if is_failed && let Some(code) = d.exit_code.filter(|c| *c != 0) {
                    right_meta = right_meta.child("·").child(
                        div()
                            .text_color(theme::role(ColorRole::TextError))
                            .child(crate::tr_with("exit %{code}", &[("code", &code)])),
                    );
                }
            } else if is_asking {
                let done_secs: u64 = run.done.iter().map(|d| d.secs).sum();
                let waiting_secs = now_secs.saturating_sub(run.began).saturating_sub(done_secs);
                let elapsed = fmt_elapsed(waiting_secs);
                right_meta = right_meta.child(crate::tr_with(
                    "waiting %{elapsed}",
                    &[("elapsed", &elapsed)],
                ));
            } else if is_stopped {
                right_meta = right_meta.child(crate::tr("Stopped"));
            } else if pending {
                right_meta = right_meta.child(crate::tr("not reached"));
            }

            let mut body = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(if is_failed { 12. } else { 8. }))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .type_style(if pending {
                                    TypeStyle::Body01
                                } else {
                                    TypeStyle::HeadingCompact01
                                })
                                .text_color(theme::role(if pending {
                                    ColorRole::TextSecondary
                                } else {
                                    ColorRole::TextPrimary
                                }))
                                .child(numbered),
                        )
                        .child(right_meta),
                );

            // Step detail line for succeeded / running steps.
            if is_succeeded {
                if let Some(Step::Run { command, .. }) = step_def {
                    body = body.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_baseline()
                            .gap(px(6.))
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(format!("{} ·", crate::tr("Command")))
                            .child(
                                div()
                                    .type_style(TypeStyle::Code01)
                                    .text_color(theme::role(ColorRole::TextPrimary))
                                    .child(command.clone()),
                            ),
                    );
                } else if let Some(d) = done {
                    let flow_host = self.flows_host();
                    let sess_link = d.session.as_ref().and_then(|(agent, sid)| {
                        let s = self.sessions.all.iter().find(|s| {
                            s.host == flow_host
                                && &s.meta.agent == agent
                                && s.meta.id.as_ref() == Some(sid)
                        })?;
                        Some(s.key)
                    });
                    let mode_label = match step_def {
                        Some(Step::Agent { mode: Some(m), .. }) => Some(m.clone()),
                        _ => None,
                    };
                    let summary = d.result.lines().next().unwrap_or_default().trim();
                    let mut detail_row = div()
                        .flex()
                        .flex_wrap()
                        .items_baseline()
                        .gap(px(6.))
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary));
                    let mut has_prev = false;
                    if let Some(m) = mode_label {
                        detail_row = detail_row.child(m);
                        has_prev = true;
                    }
                    if !summary.is_empty() {
                        if has_prev {
                            detail_row = detail_row.child("·");
                        }
                        detail_row = detail_row.child(
                            div()
                                .text_color(theme::role(ColorRole::TextPrimary))
                                .child(summary.to_owned()),
                        );
                        has_prev = true;
                    }
                    if let Some(key) = sess_link {
                        if has_prev {
                            detail_row = detail_row.child("·");
                        }
                        let desk_open = cx.entity();
                        detail_row = detail_row.child(
                            div()
                                .id(SharedString::from(format!("wf-open-sess-{}-{idx}", run.id)))
                                .cursor_pointer()
                                .text_color(theme::role(ColorRole::LinkPrimary))
                                .hover(|s| s.text_color(theme::role(ColorRole::LinkPrimaryHover)))
                                .child(crate::tr("Open"))
                                .on_click(move |_, window, cx| {
                                    desk_open.update(cx, |this, cx| this.show(key, window, cx));
                                }),
                        );
                    }
                    body = body.child(detail_row);
                }
            } else if pending && let Some(Step::Run { command, .. }) = step_def {
                body = body.child(
                    div()
                        .type_style(TypeStyle::Code01)
                        .text_color(theme::role(ColorRole::TextPrimary))
                        .child(command.clone()),
                );
            }

            if is_stopped
                && let State::Stopped(why) = &run.state
                && !why.trim().is_empty()
            {
                body = body.child(
                    div()
                        .relative()
                        .py(px(8.))
                        .px(px(12.))
                        .bg(theme::role(ColorRole::Layer01))
                        .type_style(TypeStyle::BodyCompact01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .w(px(2.))
                                .bg(theme::role(ColorRole::BorderStrong01)),
                        )
                        .child(SelectableText::new(
                            SharedString::from(format!("wf-stop-why-{}-{idx}", run.id)),
                            why.clone(),
                        )),
                );
            }

            // Failed / paused step log box + actions (`Fix in a thread`, `Resume`, `Full log`, `Copy`).
            if is_failed {
                let err_text = match (&run.state, done) {
                    (_, Some(d)) if !d.result.trim().is_empty() => d.result.clone(),
                    (State::Paused(why), _) => why.clone(),
                    _ => String::new(),
                };
                let max_lines = if show_full_log { 40 } else { 4 };
                let log_lines: Vec<String> = err_text
                    .lines()
                    .take(max_lines)
                    .map(str::to_owned)
                    .collect();
                if !log_lines.is_empty() {
                    body = body.child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .py(px(10.))
                            .px(px(12.))
                            .bg(theme::role(ColorRole::Layer01))
                            .overflow_hidden()
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left_0()
                                    .w(px(2.))
                                    .bg(theme::role(ColorRole::SupportError)),
                            )
                            .child({
                                // Its first line in `text-error`, the rest
                                // `text-primary`; selectable as one.
                                let first = log_lines[0].len();
                                div()
                                    .type_style(TypeStyle::Code01)
                                    .line_height(px(18.))
                                    .text_color(theme::role(ColorRole::TextPrimary))
                                    .child(
                                        SelectableText::new(
                                            SharedString::from(format!(
                                                "wf-log-text-{}-{idx}",
                                                run.id
                                            )),
                                            log_lines.join("\n"),
                                        )
                                        .highlights([(
                                            0..first,
                                            gpui::HighlightStyle {
                                                color: Some(theme::role(ColorRole::TextError)),
                                                ..Default::default()
                                            },
                                        )]),
                                    )
                            }),
                    );
                }

                let run_clone = run.clone();
                let title_clone = step_name.clone();
                let err_clone = err_text.clone();
                let rid = run.id;
                let desk_fix = cx.entity();
                let desk_resume = cx.entity();
                let desk_log = cx.entity();
                let copied = err_text.clone();
                body = body
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                Button::new(
                                    SharedString::from(format!("wf-fix-{rid}-{idx}")),
                                    crate::tr("Fix in a thread"),
                                )
                                .size(ButtonSize::Sm)
                                .disabled(offline)
                                .on_click(move |_, window, cx| {
                                    let r = run_clone.clone();
                                    let t = title_clone.clone();
                                    let e = err_clone.clone();
                                    desk_fix.update(cx, |this, cx| {
                                        this.fix_flow_in_thread(&r, &t, &e, window, cx);
                                    });
                                }),
                            )
                            .child(
                                Button::new(
                                    SharedString::from(format!("wf-resume-{rid}-{idx}")),
                                    crate::tr("Resume"),
                                )
                                .variant(ButtonVariant::Tertiary)
                                .size(ButtonSize::Sm)
                                .disabled(offline)
                                .on_click(move |_, _, cx| {
                                    desk_resume.update(cx, |this, _| {
                                        this.call(this.flows_host(), Call::ResumeFlow(rid));
                                    });
                                }),
                            )
                            .child(
                                Button::new(
                                    SharedString::from(format!("wf-log-{rid}-{idx}")),
                                    crate::tr(if show_full_log {
                                        "Hide log"
                                    } else {
                                        "Full log"
                                    }),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, _, cx| {
                                    desk_log.update(cx, |this, cx| {
                                        this.flows.full_log =
                                            if show_full_log { None } else { Some(rid) };
                                        cx.notify();
                                    });
                                }),
                            )
                            .child(
                                Button::new(
                                    SharedString::from(format!("wf-copy-{rid}-{idx}")),
                                    crate::tr("Copy"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::Copy)
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        copied.clone(),
                                    ));
                                }),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(-4.))
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextHelper))
                            .child(crate::tr_with(
                                "Runs %{step} again; the steps before keep their results.",
                                &[("step", &step_name)],
                            )),
                    );
            }

            // Waiting `Ask` step choices.
            if is_asking
                && let Some(Step::Ask {
                    title,
                    choices,
                    stop,
                    ..
                }) = step_def
            {
                let rid = run.id;
                let mut btns = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .children(choices.iter().enumerate().map(|(ci, choice)| {
                        let c = choice.clone();
                        let desk_ans = cx.entity();
                        Button::new(
                            SharedString::from(format!("wf-ans-{rid}-{ci}")),
                            choice.clone(),
                        )
                        .variant(if ci == 0 {
                            ButtonVariant::Default
                        } else {
                            ButtonVariant::Tertiary
                        })
                        .size(ButtonSize::Sm)
                        .disabled(offline)
                        .on_click(move |_, _, cx| {
                            let chosen_ans = c.clone();
                            desk_ans.update(cx, |this, _| {
                                this.answer_flow(rid, chosen_ans);
                            });
                        })
                    }));
                if !stop.is_empty() {
                    let stop_label = stop.join(" / ");
                    btns = btns.child(
                        div()
                            .ml(px(4.))
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextHelper))
                            .child(crate::tr_with(
                                "%{choice} stops the run.",
                                &[("choice", &stop_label)],
                            )),
                    );
                }
                body = body
                    .child(
                        div()
                            .type_style(TypeStyle::Body01)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(run.fill(title)),
                    )
                    .child(btns);
            }

            items.push(
                div()
                    .relative()
                    .flex()
                    .gap(px(12.))
                    .pb(px(if is_last {
                        0.
                    } else if is_failed {
                        28.
                    } else {
                        20.
                    }))
                    .when(!is_last, |li| {
                        li.child(
                            div()
                                .absolute()
                                .left(px(7.5))
                                .top(px(22.))
                                .bottom_0()
                                .w(px(1.))
                                .bg(theme::role(ColorRole::BorderSubtle01)),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .w(px(16.))
                            .h(px(20.))
                            .child(mark),
                    )
                    .child(body)
                    .into_any_element(),
            );
        }

        let active_run = !matches!(
            run.state,
            State::Done | State::Stopped(_) | State::Cancelled
        );
        let rid = run.id;
        let desk_cancel = cx.entity();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(20.))
            .pl(px(32.))
            .border_l_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_baseline()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .type_style(TypeStyle::Heading02)
                                                    .text_color(theme::role(ColorRole::TextPrimary))
                                                    .child(flow.name.clone()),
                                            )
                                            .when(!run.input.trim().is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .type_style(TypeStyle::Code02)
                                                        .text_color(theme::role(
                                                            ColorRole::TextPrimary,
                                                        ))
                                                        .child(run.input.clone()),
                                                )
                                            }),
                                    )
                                    .child(
                                        WorkflowStateWord::new(map_run_state(&run.state))
                                            .label(run_state_label(&run.state)),
                                    ),
                            )
                            .child(
                                div()
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextSecondary))
                                    .child(sub_line),
                            ),
                    )
                    .when(active_run, |d| {
                        d.child(
                            Button::new(
                                SharedString::from(format!("wf-cancel-{rid}")),
                                crate::tr("Cancel"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .disabled(offline)
                            .on_click(move |_, _, cx| {
                                desk_cancel.update(cx, |this, _| this.cancel_flow(rid));
                            }),
                        )
                    }),
            )
            .child(div().flex().flex_col().children(items))
    }
}

/// A run's line under its name: when it began, what began it, and where it
/// is now. What began it is the server's word ("By hand", "Webhook"), set
/// apart, so none reads "by by hand".
fn started_line(run: &Run, failed: Option<usize>, now: SystemTime) -> SharedString {
    let elapsed = fmt_elapsed(
        run.ended
            .unwrap_or_else(|| store::secs(now))
            .saturating_sub(run.began),
    );
    let when = started_said(run.began, now);
    let trigger = if run.trigger.is_empty() {
        crate::tr("by hand").to_string()
    } else {
        run.trigger.to_lowercase()
    };
    let said: [(&str, &dyn std::fmt::Display); 3] = [
        ("when", &when),
        ("trigger", &trigger),
        ("elapsed", &elapsed),
    ];
    match (&run.state, failed) {
        (State::Paused(_), Some(idx)) => crate::tr_with(
            "Started %{when} · %{trigger} · stopped at step %{step} after %{elapsed}",
            &[said[0], said[1], said[2], ("step", &(idx + 1))],
        ),
        (State::Paused(_), None) => crate::tr_with(
            "Paused · started %{when} · %{trigger} · after %{elapsed}",
            &said,
        ),
        (State::Stopped(_), Some(idx)) => crate::tr_with(
            "Stopped · started %{when} · %{trigger} · step %{step} after %{elapsed}",
            &[said[0], said[1], said[2], ("step", &(idx + 1))],
        ),
        (State::Stopped(_), None) => crate::tr_with(
            "Stopped · started %{when} · %{trigger} · after %{elapsed}",
            &said,
        ),
        (State::Cancelled, _) => crate::tr_with(
            "Cancelled · started %{when} · %{trigger} · after %{elapsed}",
            &said,
        ),
        (State::Skipped, _) => crate::tr_with(
            "Skipped · started %{when} · %{trigger}",
            &[said[0], said[1]],
        ),
        (State::Done, _) => crate::tr_with(
            "Started %{when} · %{trigger} · completed in %{elapsed}",
            &said,
        ),
        (State::Going | State::Asking, _) => crate::tr_with(
            "Started %{when} · %{trigger} · running for %{elapsed}",
            &said,
        ),
    }
}

/// When a run began, as its row and its line say: "now", "27m ago", or
/// the day ("Fri") once it is older.
fn started_said(began: u64, now: SystemTime) -> String {
    match when::ago(store::time(began), now).as_str() {
        "now" => crate::tr("now").to_string(),
        s if s.ends_with('m') || s.ends_with('h') => {
            crate::tr_with("%{ago} ago", &[("ago", &s)]).to_string()
        }
        other => other.to_owned(),
    }
}

/// A workflow's tab line: how many steps, and what starts it.
fn steps_line(steps: usize, trigger: &str) -> SharedString {
    if steps == 1 {
        crate::tr_with("1 step · %{trigger}", &[("trigger", &trigger)])
    } else {
        crate::tr_with(
            "%{n} steps · %{trigger}",
            &[("n", &steps), ("trigger", &trigger)],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_started_by_hand_says_by_once() {
        let now = SystemTime::now();
        let run = Run {
            id: 1,
            workflow: "release".into(),
            input: String::new(),
            trigger: "By hand".into(),
            began: store::secs(now) - 120,
            ended: Some(store::secs(now) - 60),
            state: State::Done,
            done: Vec::new(),
            turn: None,
            worktree: None,
        };
        let line = started_line(&run, None, now);
        assert!(line.starts_with("Started 2m ago · by hand"), "{line}");
        assert!(!line.contains("by by"), "{line}");
    }

    #[test]
    fn a_workflow_of_one_step_says_step_not_steps() {
        assert_eq!(steps_line(1, "by hand").as_ref(), "1 step · by hand");
        assert_eq!(steps_line(3, "webhook").as_ref(), "3 steps · webhook");
    }

    #[test]
    fn stopped_cancelled_and_skipped_runs_use_neutral_state_and_non_running_lines() {
        let now = SystemTime::now();
        let make = |state: State| Run {
            id: 2,
            workflow: "deploy".into(),
            input: String::new(),
            trigger: "By hand".into(),
            began: store::secs(now) - 180,
            ended: Some(store::secs(now) - 120),
            state,
            done: Vec::new(),
            turn: None,
            worktree: None,
        };
        let stopped = make(State::Stopped("Hold chosen".into()));
        assert_eq!(map_run_state(&stopped.state), RunState::Cancelled);
        assert_eq!(run_state_label(&stopped.state).as_ref(), "Stopped");
        let stopped_line = started_line(&stopped, Some(1), now);
        assert!(stopped_line.starts_with("Stopped ·"), "{stopped_line}");
        assert!(!stopped_line.contains("running for"), "{stopped_line}");

        let cancelled = make(State::Cancelled);
        let cancel_line = started_line(&cancelled, None, now);
        assert!(cancel_line.starts_with("Cancelled ·"), "{cancel_line}");
        assert!(!cancel_line.contains("running for"), "{cancel_line}");

        let skipped = make(State::Skipped);
        let skip_line = started_line(&skipped, None, now);
        assert!(skip_line.starts_with("Skipped ·"), "{skip_line}");
        assert!(!skip_line.contains("running for"), "{skip_line}");
    }
}
