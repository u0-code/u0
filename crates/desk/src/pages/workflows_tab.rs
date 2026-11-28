//! Settings › Workflows (`SetWorkflows` board): your workflows in
//! `~/.u0/workflows/`, quick-start inputs, filtered run cards with step
//! timelines and inline actions, `Workflows` & `Keep skipped runs` settings,
//! and the command-quoting note.

use std::time::SystemTime;

use gpui::base::SelectableText;
use gpui::{AnyElement, Context, Div, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        alert::AlertVariant,
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        empty::{Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle},
        form::FieldSize,
        input::{Input as CarbonInput, InputState},
        toggle::ToggleSize,
        toggle_group::{ToggleGroup, ToggleGroupItem},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::{Spin, base::fmt_elapsed},
    theme::LayerLevel,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::primitives::Stepper,
};

use super::Tab;
use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{
    desk::{Desk, Place},
    fonts::{Faces, Weighted as _},
    proto::Call,
    settings::Settings,
    store, theme, ui, when,
    workflows::{self, Run, State, Step, Workflow},
};

impl Desk {
    /// Settings › Workflows (`SetWorkflows`).
    pub(super) fn workflows_settings_tab(
        &self,
        query: &str,
        faces: &Faces,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let host = self.pages.on;
        let folder = workflows::folder(self.home_on(host));
        let here = host == crate::hub::Host::HERE;
        let settings = self.edited();
        let defaults = Settings::default();

        // ── Header with link to Scheduled tasks ────────────────────────────
        let mut items: Vec<(SharedString, AnyElement)> = Vec::new();
        let desk_tasks = cx.entity();
        items.push(whole_row(
            "wf-set-intro-row",
            "scheduled tasks background restart",
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .gap(px(4.))
                .type_style(TypeStyle::Body01)
                .text_color(theme::role(ColorRole::TextSecondary))
                .child(crate::tr(
                    "Steps that prompt an agent, run a command or ask you, one after another. The server runs them, so a run goes on while the window is closed and after a restart. A task in",
                ))
                .child(
                    div()
                        .id("wf-set-go-tasks")
                        .cursor_pointer()
                        .text_color(theme::role(ColorRole::LinkPrimary))
                        .hover(gpui::Styled::underline)
                        .child(crate::tr("Scheduled tasks"))
                        .on_click(move |_, window, cx| {
                            desk_tasks.update(cx, |this, cx| {
                                this.pick_settings_tab(Tab::Tasks, window, cx);
                            });
                        }),
                )
                .child(crate::tr("can begin one too.")),
        ));

        // ── Your workflows ─────────────────────────────────────────────────
        let mut flow_rows: Vec<(SharedString, AnyElement)> = Vec::new();
        for (ix, entry) in self.flows.list.iter().enumerate() {
            match entry {
                Ok(flow) => {
                    flow_rows.push(self.workflow_def_row(host, ix, flow, window, cx));
                }
                Err((name, why)) => {
                    let file_name = if std::path::Path::new(name)
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                    {
                        name.clone()
                    } else {
                        format!("{name}.json")
                    };
                    let mut row =
                        SRow::new(SharedString::from(format!("wf-bad-{ix}")), name.clone())
                            .description(crate::tr_with(
                                "%{file} · can't start until it reads",
                                &[("file", &file_name)],
                            ))
                            .error(Some(why.clone().into()));
                    if here {
                        let path = folder.join(&file_name);
                        row = row.control(
                            CarbonButton::new(
                                SharedString::from(format!("wf-bad-open-{ix}")),
                                crate::tr("Open"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(
                                move |this, _, _, _| {
                                    this.edit(path.clone(), None);
                                },
                            )),
                        );
                    }
                    flow_rows.push(row.into_search_row());
                }
            }
        }

        if flow_rows.is_empty() {
            let folder_empty = folder.clone();
            flow_rows.push(whole_row(
                "wf-set-empty",
                "workflows empty",
                Empty::new()
                    .child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(crate::tr("No workflows yet")))
                            .child(EmptyDescription::new(crate::tr_with(
                                "JSON files in %{folder} appear here as you add them.",
                                &[("folder", &Desk::shown(&folder))],
                            ))),
                    )
                    .when(here, |e| {
                        e.child(
                            EmptyContent::new().child(
                                CarbonButton::new("wf-set-empty-open", crate::tr("Show in Finder"))
                                    .variant(ButtonVariant::Secondary)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Folder)
                                    .on_click(move |_, _, cx| {
                                        let shown = Some(folder_empty.as_path())
                                            .filter(|p| p.is_dir())
                                            .or(folder_empty.parent())
                                            .unwrap_or(&folder_empty);
                                        cx.reveal_path(shown);
                                    }),
                            ),
                        )
                    }),
            ));
        }

        let desk_board = cx.entity();
        let file_count = self.flows.list.len();
        let folder_foot = folder.clone();
        flow_rows.push(whole_row(
            "wf-set-foot",
            "folder finder workflows board",
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .w_full()
                .child(ui::fine(
                    faces,
                    crate::tr_with(
                        "%{folder} · %{n} files · read again each time this page opens",
                        &[("folder", &Desk::shown(&folder)), ("n", &file_count)],
                    ),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .when(here, |d| {
                            d.child(
                                CarbonButton::new("wf-set-finder", crate::tr("Show in Finder"))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Folder)
                                    .on_click(move |_, _, cx| {
                                        let shown = Some(folder_foot.as_path())
                                            .filter(|p| p.is_dir())
                                            .or(folder_foot.parent())
                                            .unwrap_or(&folder_foot);
                                        cx.reveal_path(shown);
                                    }),
                            )
                        })
                        .child(
                            CarbonButton::new("wf-set-open-board", crate::tr("Edit in Workflows"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, window, cx| {
                                    desk_board.update(cx, |this, cx| {
                                        this.close_settings(window, cx);
                                        this.open_page(crate::desk::Page::Workflows, window, cx);
                                    });
                                }),
                        ),
                ),
        ));

        let flows_group = SGroup::of(crate::tr("Your workflows"), flow_rows).description(crate::tr(
            "Each a JSON file of yours, named by its file name. Type an input (optional) and press Start: it is {{input}} in the steps.",
        ));

        // ── Runs ───────────────────────────────────────────────────────────
        let runs_group = self.workflows_runs_group(faces, cx);

        // ── Workflows settings ─────────────────────────────────────────────
        let enabled_now = settings.workflows_enabled;
        let enabled_def = defaults.workflows_enabled;
        let desk_en = cx.entity();
        let desk_en_reset = cx.entity();

        let days_now = settings.skipped_runs_days;
        let days_def = defaults.skipped_runs_days;
        let desk_days = cx.entity();
        let desk_days_reset = cx.entity();

        let set_group = SGroup::new(
            crate::tr("Workflows"),
            vec![
                SRow::new("workflows_enabled", crate::tr("Workflows"))
                    .badge(crate::tr("Preview"))
                    .policy_key("workflows_enabled")
                    .description(crate::tr(
                        "Off, nothing starts: not by hand, nor from a task. The files are left alone.",
                    ))
                    .keywords(["workflows", "preview", "enable"])
                    .unreadable(self.edited_unreadable())
                    .disabled(self.edited_offline())
                    .modified(enabled_now != enabled_def, move |_, cx| {
                        desk_en_reset.update(cx, |this, cx| {
                            this.settings_on_mut(host).workflows_enabled = enabled_def;
                            this.save_settings_on(host);
                            cx.notify();
                        });
                    })
                    .switch(enabled_now, move |on, _, cx| {
                        desk_en.update(cx, |this, cx| {
                            this.settings_on_mut(host).workflows_enabled = on;
                            this.save_settings_on(host);
                            cx.notify();
                        });
                    }),
                self.srow(
                    "skipped_runs_days",
                    crate::tr("Keep skipped runs"),
                    crate::tr(
                        "A run skipped because the one before was still going stays under Runs this long.",
                    ),
                )
                .keywords(["skipped", "runs", "days", "retention"])
                .modified(days_now != days_def, move |_, cx| {
                    desk_days_reset.update(cx, |this, cx| {
                        this.settings_on_mut(host).skipped_runs_days = days_def;
                        this.save_settings_on(host);
                        cx.notify();
                    });
                })
                .control(
                    Stepper::new("wf-skipped-days")
                        .value(f64::from(days_now))
                        .min(0.)
                        .max(90.)
                        .step(1.)
                        .unit(crate::tr("days"))
                        .level(LayerLevel::Two)
                        .disabled(self.edited_offline() || self.edited_unreadable())
                        .on_value_change(move |v, _, cx| {
                            #[allow(
                                clippy::cast_possible_truncation,
                                clippy::cast_sign_loss,
                                reason = "stepper bounds clamp value to 0..=90"
                            )]
                            let val = v.round().clamp(0., 90.) as u32;
                            desk_days.update(cx, |this, cx| {
                                this.settings_on_mut(host).skipped_runs_days = val;
                                this.save_settings_on(host);
                                cx.notify();
                            });
                        }),
                ),
            ],
        )
        .description(crate::tr_with(
            "Kept in settings.json on %{machine}.",
            &[("machine", &self.machine(host).map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone()))],
        ));

        // ── Values in commands ─────────────────────────────────────────────
        let values_group = SGroup::of(
            crate::tr("Values in commands"),
            vec![whole_row(
                "wf-values-note",
                "values input step shell command quoting",
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .type_style(TypeStyle::Body01)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(crate::tr(
                                "In a run step, {{input}} and {{<step name>}} are each given to /bin/sh as an argument, quoted for where they stand: the shell never reads a value as words of the command.",
                            )),
                    )
                    .child(
                        div()
                            .type_style(TypeStyle::Body01)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(crate::tr(
                                "u0 takes a value only as an argument of a command named plainly (echo, printf, cd or a program); anywhere else the run pauses, saying why. Put a value after -- (git fetch origin -- {{ref}}). A command that runs its words as code (sh -c, ssh, xargs) runs a value as code.",
                            )),
                    ),
            )],
        )
        .description(crate::tr(
            "How a run step's command takes the input and earlier results.",
        ));

        carbon_page(
            self.page_id("settings-workflows"),
            Tab::Workflows.title(),
            "".into(),
            self.carbon_settings_banner(Tab::Workflows, cx),
            vec![
                SGroup::of("", items),
                flows_group,
                runs_group,
                set_group,
                values_group,
            ],
            query,
            faces,
        )
    }

    fn workflow_def_row(
        &self,
        host: crate::hub::Host,
        ix: usize,
        flow: &Workflow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (SharedString, AnyElement) {
        let step_summary = flow
            .steps
            .iter()
            .map(|s| match s {
                Step::Agent { name, agent, .. } => {
                    let who = agent
                        .as_deref()
                        .or(flow.agent.as_deref())
                        .map_or_else(|| crate::tr("Agent").to_string(), |a| self.name_of(a));
                    format!("{name} ({who})")
                }
                Step::Run { name, command, .. } => format!("{name} (runs {command})"),
                Step::Ask { name, .. } => format!("{name}? (asks you)"),
            })
            .collect::<Vec<_>>()
            .join(" → ");
        let proj = flow
            .project
            .as_ref()
            .map(|p| self.project_name(&Place::new(host, p.clone())));
        let desc = match (flow.about.is_empty(), proj) {
            (false, Some(p)) => format!("{} · {step_summary} · {p}", flow.about),
            (false, None) => format!("{} · {step_summary}", flow.about),
            (true, Some(p)) => format!("{step_summary} · {p}"),
            (true, None) => step_summary,
        };
        let fname = flow.name.clone();
        let input_state = window.use_keyed_state(
            SharedString::from(format!("wf-set-input-{}-{fname}", host.0)),
            cx,
            |window, cx| InputState::new(window, cx).placeholder(crate::tr("Input (optional)")),
        );
        let input_for_start = input_state.clone();
        let enabled = self.edited().workflows_enabled;
        let desk_start = cx.entity();
        let flow_start = fname.clone();
        SRow::new(SharedString::from(format!("wf-def-{ix}")), fname)
            .description(desc)
            .keywords(["workflow", "start", "run"])
            .control(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div().w(px(200.)).child(
                            CarbonInput::new(
                                SharedString::from(format!("wf-def-inp-{ix}")),
                                &input_state,
                            )
                            .size(FieldSize::Sm)
                            .layer(LayerLevel::Two)
                            .disabled(!enabled || self.edited_offline()),
                        ),
                    )
                    .child(
                        CarbonButton::new(
                            SharedString::from(format!("wf-def-start-{ix}")),
                            crate::tr("Start"),
                        )
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .disabled(!enabled || self.edited_offline())
                        .on_click(move |_, _, cx| {
                            let input = input_for_start.read(cx).value().trim().to_owned();
                            let wf = flow_start.clone();
                            desk_start.update(cx, |this, cx| {
                                this.call(
                                    host,
                                    Call::StartFlow {
                                        workflow: wf,
                                        input,
                                    },
                                );
                                cx.notify();
                            });
                        }),
                    ),
            )
            .into_search_row()
    }

    fn workflows_runs_group(&self, faces: &Faces, cx: &mut Context<Self>) -> SGroup {
        let all_runs: Vec<&Run> = self
            .flows
            .runs
            .as_ref()
            .map(|r| r.iter().rev().collect())
            .unwrap_or_default();
        let need_you = all_runs
            .iter()
            .filter(|r| matches!(r.state, State::Asking | State::Paused(_)))
            .count();
        let going = all_runs
            .iter()
            .filter(|r| matches!(r.state, State::Going))
            .count();
        let filter = self.pages.workflows_run_filter;
        let filtered: Vec<&Run> = all_runs
            .iter()
            .copied()
            .filter(|r| match filter {
                0 => matches!(r.state, State::Asking | State::Paused(_)),
                1 => matches!(r.state, State::Going),
                _ => true,
            })
            .take(20)
            .collect();

        let desk_f = cx.entity();
        let filter_bar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .w_full()
            .child(
                ToggleGroup::new("wf-set-run-filter")
                    .size(ToggleSize::Sm)
                    .value([SharedString::from(filter.to_string())])
                    .on_value_change(move |val, _, cx| {
                        let next = match val.first().map(SharedString::as_ref) {
                            Some("0") => 0,
                            Some("1") => 1,
                            _ => 2,
                        };
                        desk_f.update(cx, |this, cx| {
                            this.pages.workflows_run_filter = next;
                            cx.notify();
                        });
                    })
                    .item(
                        ToggleGroupItem::new("0")
                            .child(crate::tr_with("Need you · %{n}", &[("n", &need_you)])),
                    )
                    .item(
                        ToggleGroupItem::new("1")
                            .child(crate::tr_with("Going · %{n}", &[("n", &going)])),
                    )
                    .item(
                        ToggleGroupItem::new("2")
                            .child(crate::tr_with("All · %{n}", &[("n", &all_runs.len())])),
                    ),
            );

        let mut items: Vec<(SharedString, AnyElement)> =
            vec![whole_row("wf-runs-filter", "runs filter", filter_bar)];

        if let Err(why) = &self.flows.runs {
            items.push(whole_row(
                "wf-runs-bad",
                "",
                crate::desk::banners::banner(
                    "wf-set-runs-err",
                    AlertVariant::Error,
                    crate::tr("runs.json does not read"),
                    self.tidy_why(why),
                    None,
                    None,
                ),
            ));
        } else if filtered.is_empty() {
            items.push(
                SRow::new("wf-runs-empty", crate::tr("No matching runs"))
                    .description(crate::tr(
                        "Start a workflow above or from a scheduled task.",
                    ))
                    .into_search_row(),
            );
        } else {
            let now = SystemTime::now();
            for run in filtered {
                items.push(whole_row(
                    SharedString::from(format!("wf-set-run-{}", run.id)),
                    format!("{} {}", run.workflow, run.input),
                    self.workflow_run_card(faces, run, now, cx),
                ));
            }
        }

        SGroup::of(crate::tr("Runs"), items)
    }

    fn workflow_run_card(
        &self,
        faces: &Faces,
        run: &Run,
        now: SystemTime,
        cx: &mut Context<Self>,
    ) -> Div {
        let rid = run.id;
        let flow = self
            .flows
            .list
            .iter()
            .flatten()
            .find(|f| f.name == run.workflow);
        let (badge_word, badge_variant) = match &run.state {
            State::Asking => ("Waits on you", BadgeVariant::Purple),
            State::Paused(_) => ("Paused", BadgeVariant::Red),
            State::Going => ("Going", BadgeVariant::Blue),
            State::Done => ("Done", BadgeVariant::Green),
            State::Stopped(_) => ("Stopped", BadgeVariant::WarmGray),
            State::Cancelled => ("Cancelled", BadgeVariant::Gray),
            State::Skipped => ("Skipped", BadgeVariant::Gray),
        };
        let elapsed = fmt_elapsed(
            run.ended
                .unwrap_or_else(|| store::secs(now))
                .saturating_sub(run.began),
        );
        let started = when::ago(store::time(run.began), now);
        let sub = match &run.state {
            State::Skipped => crate::tr_with(
                "%{when} · skipped because an earlier run was still going · kept %{days} days",
                &[
                    ("when", &started),
                    ("days", &self.edited().skipped_runs_days),
                ],
            )
            .to_string(),
            _ => format!(
                "{} · {} · {} · {elapsed}",
                if run.trigger.is_empty() {
                    crate::tr("By hand").to_string()
                } else {
                    run.trigger.clone()
                },
                started,
                crate::tr_with("%{n} steps done", &[("n", &run.done.len())]),
            ),
        };

        let auto_open = matches!(run.state, State::Asking | State::Paused(_));
        let expanded = auto_open || self.pages.workflows_expanded.contains(&rid);
        let active_or_asking = !run.over();
        let desk_cancel = cx.entity();
        let desk_toggle = cx.entity();

        let mut card = div().flex().flex_col().gap(px(8.)).w_full().child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    ui::text(faces, run.workflow.clone())
                                        .weight(gpui::FontWeight::SEMIBOLD),
                                )
                                .when(!run.input.is_empty(), |d| {
                                    d.child(ui::fine_mono(faces, run.input.clone()))
                                })
                                .child(
                                    Badge::new(crate::tr(badge_word))
                                        .variant(badge_variant)
                                        .size(BadgeSize::Sm),
                                ),
                        )
                        .child(ui::fine(faces, sub)),
                )
                .when(active_or_asking, |d| {
                    d.child(
                        CarbonButton::new(
                            SharedString::from(format!("wf-set-cancel-{rid}")),
                            crate::tr("Cancel"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            desk_cancel.update(cx, |this, _| this.cancel_flow(rid));
                        }),
                    )
                })
                .when(!auto_open && !run.done.is_empty(), |d| {
                    d.child(
                        CarbonButton::new(
                            SharedString::from(format!("wf-set-exp-{rid}")),
                            crate::tr(if expanded {
                                "Hide steps"
                            } else {
                                "Show its steps"
                            }),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(if expanded {
                            CarbonIcon::ChevronUp
                        } else {
                            CarbonIcon::ChevronDown
                        })
                        .icon_only(true)
                        .on_click(move |_, _, cx| {
                            desk_toggle.update(cx, |this, cx| {
                                if !this.pages.workflows_expanded.remove(&rid) {
                                    this.pages.workflows_expanded.insert(rid);
                                }
                                cx.notify();
                            });
                        }),
                    )
                }),
        );

        if expanded {
            let mut steps_box = div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .pt(px(10.))
                .border_t_1()
                .border_color(theme::role(ColorRole::BorderSubtle01));

            for (s_ix, done) in run.done.iter().enumerate() {
                let sess_link = done.session.as_ref().and_then(|(agent, sid)| {
                    self.sessions
                        .all
                        .iter()
                        .find(|s| &s.meta.agent == agent && s.meta.id.as_ref() == Some(sid))
                        .map(|s| s.key)
                });
                let summary = done
                    .result
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                let desk_open = cx.entity();
                steps_box = steps_box.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .child(
                            CarbonGlyph::carbon(CarbonIcon::CheckmarkFilled)
                                .size_length(px(16.))
                                .color(theme::role(ColorRole::SupportSuccess))
                                .flex_none(),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(
                                            ui::mono(faces, done.name.clone())
                                                .weight(gpui::FontWeight::SEMIBOLD),
                                        )
                                        .child(ui::fine(faces, fmt_elapsed(done.secs)))
                                        .when_some(sess_link, |d, key| {
                                            d.child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "wf-set-open-{rid}-{s_ix}"
                                                    )))
                                                    .cursor_pointer()
                                                    .text_size(px(12.))
                                                    .text_color(theme::role(ColorRole::LinkPrimary))
                                                    .hover(gpui::Styled::underline)
                                                    .child(crate::tr("Open"))
                                                    .on_click(move |_, window, cx| {
                                                        desk_open.update(cx, |this, cx| {
                                                            this.close_settings(window, cx);
                                                            this.show(key, window, cx);
                                                        });
                                                    }),
                                            )
                                        }),
                                )
                                .when(!summary.is_empty(), |d| d.child(ui::fine(faces, summary))),
                        ),
                );
            }

            if run.state == State::Asking
                && let Some(Step::Ask {
                    name,
                    title,
                    choices,
                    ..
                }) = flow.and_then(|f| f.steps.get(run.done.len()))
            {
                let mut btns = div().flex().flex_wrap().items_center().gap(px(8.));
                for (ci, choice) in choices.iter().enumerate() {
                    let c = choice.clone();
                    let d_ans = cx.entity();
                    btns = btns.child(
                        CarbonButton::new(
                            SharedString::from(format!("wf-set-ans-{rid}-{ci}")),
                            choice.clone(),
                        )
                        .variant(if ci == 0 {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Tertiary
                        })
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            let c = c.clone();
                            d_ans.update(cx, |this, _| this.answer_flow(rid, c));
                        }),
                    );
                }
                steps_box = steps_box.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .child(
                            CarbonGlyph::carbon(CarbonIcon::Help)
                                .size_length(px(16.))
                                .color(theme::role(ColorRole::SupportInfo))
                                .flex_none(),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(
                                    ui::mono(faces, name.clone())
                                        .weight(gpui::FontWeight::SEMIBOLD),
                                )
                                .child(ui::text(faces, run.fill(title)))
                                .child(btns),
                        ),
                );
            } else if let State::Paused(why) = &run.state {
                let d_res = cx.entity();
                steps_box = steps_box.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .child(
                            CarbonGlyph::carbon(CarbonIcon::ErrorFilled)
                                .size_length(px(16.))
                                .color(theme::role(ColorRole::SupportError))
                                .flex_none(),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .p(px(10.))
                                        .bg(theme::bg())
                                        .border_l_2()
                                        .border_color(theme::role(ColorRole::SupportError))
                                        .type_style(TypeStyle::Code01)
                                        .child(SelectableText::new(
                                            SharedString::from(format!("wf-set-err-{rid}")),
                                            why.clone(),
                                        )),
                                )
                                .child(
                                    div().flex().items_center().gap(px(8.)).child(
                                        CarbonButton::new(
                                            SharedString::from(format!("wf-set-res-{rid}")),
                                            crate::tr("Resume"),
                                        )
                                        .variant(ButtonVariant::Tertiary)
                                        .size(ButtonSize::Sm)
                                        .on_click(
                                            move |_, _, cx| {
                                                d_res.update(cx, |this, cx| {
                                                    this.call(this.pages.on, Call::ResumeFlow(rid));
                                                    cx.notify();
                                                });
                                            },
                                        ),
                                    ),
                                ),
                        ),
                );
            } else if run.state == State::Going
                && let Some(step) = flow.and_then(|f| f.steps.get(run.done.len()))
            {
                steps_box = steps_box.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(Spin::new(SharedString::from(format!("wf-set-spin-{rid}"))))
                        .child(
                            ui::mono(faces, step.name().to_owned())
                                .weight(gpui::FontWeight::SEMIBOLD),
                        )
                        .child(ui::fine(faces, crate::tr("Running…"))),
                );
            }

            card = card.child(steps_box);
        }

        card
    }
}
