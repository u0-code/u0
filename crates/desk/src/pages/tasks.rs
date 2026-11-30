//! Settings › Scheduled tasks (`SetScheduled` & `TaskEditor`): `TaskRow` list
//! with `New scheduled task +` outside the card, and the full 1-column Carbon
//! `Edit task` / `New task` card below the list. Zero `gpui-kit` controls.

use std::time::SystemTime;

use gpui::{AnyElement, Context, Div, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        alert::{Alert, AlertAction, AlertVariant},
        alert_dialog::AlertDialog,
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        checkbox::Checkbox,
        empty::{Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle},
        form::FieldSize,
        input::Input as CarbonInput,
        list_box::ListItem,
        radio_group::{RadioGroup, RadioGroupItem, RadioOrientation},
        select::Select,
        switch::{Switch, SwitchSize},
        textarea::Textarea as CarbonTextarea,
        toggle::ToggleSize,
        toggle_group::{ToggleGroup, ToggleGroupItem, ToggleGroupType},
    },
    icons::CarbonIcon,
    theme::LayerLevel,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::{
        primitives::{CopyField, SecretField, SecretSource, Stepper, TimeField},
        tasks::{TaskRow, TaskRowTexts, TaskStatus},
    },
};

use super::Tab;
use super::srow::{SGroup, carbon_page};
use crate::{
    desk::{Desk, Place},
    fonts::{Faces, Weighted as _},
    store,
    tasks::{Moment, Overlap, Schedule, Task},
    theme, ui, when,
    workflows::Step,
};

const DAYS_MON_FIRST: [(u8, &str, &str); 7] = [
    (1, "Mo", "Monday"),
    (2, "Tu", "Tuesday"),
    (3, "We", "Wednesday"),
    (4, "Th", "Thursday"),
    (5, "Fr", "Friday"),
    (6, "Sa", "Saturday"),
    (0, "Su", "Sunday"),
];

impl Desk {
    /// A single task row rendered with `u0ui::u0::tasks::TaskRow` (`SetScheduled`).
    fn task_row(&self, task: &Task, cx: &mut Context<Self>) -> AnyElement {
        let now = SystemTime::now();
        let twelve = self.settings.twelve;
        let id = task.id;
        let selected = self
            .tasks
            .draft
            .as_ref()
            .is_some_and(|d| d.task.id == id && id != 0);

        let icon = match &task.schedule {
            Schedule::Hook(_) => CarbonIcon::Link,
            Schedule::On { .. } => CarbonIcon::Notification,
            _ => CarbonIcon::Time,
        };

        let next_run: Option<SharedString> = match task.next {
            _ if task.paused => None,
            Some(at) if at <= store::secs(now) => Some(crate::tr("due now")),
            Some(at) => Some(when::said_at(store::time(at), now, twelve).into()),
            None if matches!(task.schedule, Schedule::Hook(_)) => Some(crate::tr("on webhook")),
            None if matches!(task.schedule, Schedule::On { .. }) => Some(crate::tr("on event")),
            None => None,
        };

        let last_status = task.last.as_ref().map(|r| {
            if r.going {
                TaskStatus::Running
            } else if r.error.is_some() {
                TaskStatus::Failed
            } else {
                TaskStatus::Ok
            }
        });
        let last_run = task
            .last
            .as_ref()
            .map(|r| SharedString::from(when::ago(store::time(r.at), now)));

        let schedule_text = task.schedule.said(twelve);
        let agent_name = match &task.workflow {
            Some(wf) => wf.clone(),
            None => self.name_of(&task.agent),
        };
        let project_name = if task.project.as_os_str().is_empty() {
            crate::tr("Workflow").to_string()
        } else {
            self.project_name(&Place::new(self.pages.on, task.project.clone()))
        };

        let desk_click = cx.entity();
        let desk_run = cx.entity();
        let desk_tog = cx.entity();

        let agent_mark = ui::mark(crate::fonts::faces(cx), &self.mark_of(&task.agent), 16.);
        let mut row = TaskRow::new(
            SharedString::from(format!("task-row-{id}")),
            task.title.clone(),
        )
        .icon(icon)
        .agent_mark(agent_mark)
        .show_monograms(false)
        .selected(selected)
        .schedule(schedule_text)
        .agent(agent_name)
        .project(project_name)
        .enabled(!task.paused)
        .texts(TaskRowTexts {
            last: std::rc::Rc::new(|t| crate::tr_with("Last run %{t}", &[("t", &t)])),
            next: std::rc::Rc::new(|t| crate::tr_with("Next run %{t}", &[("t", &t)])),
            paused: crate::tr("Paused"),
            succeeded: crate::tr("Succeeded"),
            failed: crate::tr("Failed"),
            running: crate::tr("Running"),
            run_now: crate::tr("Run now"),
            enabled: std::rc::Rc::new(|name| crate::tr_with("%{name} enabled", &[("name", &name)])),
        })
        .on_click(move |_, window, cx| {
            desk_click.update(cx, |this, cx| this.edit_task(id, window, cx));
        });
        let offline = self.edited_offline();
        if !offline {
            row = row
                .on_run(move |_, cx| {
                    desk_run.update(cx, |this, cx| {
                        this.run_task(id);
                        cx.notify();
                    });
                })
                .on_toggle(move |_, _, cx| {
                    desk_tog.update(cx, |this, cx| {
                        this.pause_task(id);
                        cx.notify();
                    });
                });
        }

        if let Some(n) = next_run {
            row = row.next_run(n);
        }
        if let Some(st) = last_status {
            row = row.last_status(st);
        }
        if let Some(lr) = last_run {
            row = row.last_run(lr);
        }
        div()
            .relative()
            .w_full()
            .child(row)
            .when(offline, |d| {
                d.child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(px(88.))
                        .cursor_not_allowed()
                        .occlude(),
                )
            })
            .into_any_element()
    }

    /// The Scheduled tasks tab (`SetScheduled`): intro with `Maintenance` link,
    /// `TaskRow` list, `New scheduled task +` directly on `Background`, and
    /// `TaskEditor` directly on `Background` below that.
    pub(super) fn tasks_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let host = self.pages.on;
        let desk_maint = cx.entity();
        let mname = self
            .machine(host)
            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());

        let intro = div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap(px(4.))
            .type_style(TypeStyle::Body01)
            .text_color(theme::role(ColorRole::TextSecondary))
            .child(crate::tr(
                "Start a thread on a schedule or when a webhook arrives. With Background service on (under",
            ))
            .child(
                div()
                    .id("tasks-go-maintenance")
                    .cursor_pointer()
                    .text_color(theme::role(ColorRole::LinkPrimary))
                    .hover(gpui::Styled::underline)
                    .child(crate::tr("Maintenance"))
                    .on_click(move |_, window, cx| {
                        desk_maint.update(cx, |this, cx| {
                            this.pick_settings_tab(Tab::Diagnostics, window, cx);
                        });
                    }),
            )
            .child(crate::tr_with(
                "), tasks start while the window is closed on %{machine}.",
                &[("machine", &mname)],
            ))
            .into_any_element();

        let mut groups: Vec<SGroup> = vec![SGroup::bare(vec![(
            "scheduled tasks webhook background service".into(),
            intro,
        )])];

        let has_tasks = matches!(self.tasks_on(host), Some(Ok(t)) if !t.is_empty());
        match self.tasks_on(host) {
            None => groups.push(SGroup::bare(vec![(
                "reading".into(),
                u0ui::components::spinner::Spinner::new("tasks-reading")
                    .size(u0ui::components::spinner::SpinnerSize::Inline)
                    .description(crate::tr("Reading…"))
                    .into_any_element(),
            )])),
            Some(Err(why)) => {
                groups.push(SGroup::bare(vec![(
                    "tasks.json error".into(),
                    crate::desk::banners::banner(
                        "tasks-bad-file",
                        AlertVariant::Error,
                        crate::tr("tasks.json does not read"),
                        self.tidy_why(why),
                        None,
                        None,
                    )
                    .into_any_element(),
                )]));
            }
            Some(Ok(tasks)) if tasks.is_empty() => {
                let writing = self.tasks.draft.is_some();
                groups.push(SGroup::bare(vec![(
                    "no tasks yet new scheduled task".into(),
                    Empty::new()
                        .child(
                            EmptyHeader::new()
                                .child(EmptyTitle::new(crate::tr("No tasks yet")))
                                .child(EmptyDescription::new(crate::tr(
                                    "Run a prompt with an agent on a schedule.",
                                ))),
                        )
                        .when(!writing, |e| {
                            e.child(
                                EmptyContent::new().child(
                                    CarbonButton::new(
                                        "empty-new-task",
                                        crate::tr("New scheduled task"),
                                    )
                                    .variant(ButtonVariant::Tertiary)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Add)
                                    .disabled(self.edited_offline())
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            this.new_task(window, cx);
                                        },
                                    )),
                                ),
                            )
                        })
                        .into_any_element(),
                )]));
            }
            Some(Ok(tasks)) => {
                let rows: Vec<(SharedString, AnyElement)> = tasks
                    .iter()
                    .map(|task| {
                        (
                            SharedString::from(format!(
                                "{} {} {}",
                                task.title,
                                task.agent,
                                task.project.display()
                            )),
                            self.task_row(task, cx),
                        )
                    })
                    .collect();
                groups.push(SGroup::of("", rows));
            }
        }

        if self.tasks.draft.is_none() && has_tasks {
            let desk_new = cx.entity();
            groups.push(SGroup::bare(vec![(
                "new scheduled task".into(),
                div()
                    .flex()
                    .child(
                        CarbonButton::new("new-task", crate::tr("New scheduled task"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Add)
                            .disabled(self.edited_offline())
                            .on_click(move |_, window, cx| {
                                desk_new.update(cx, |this, cx| this.new_task(window, cx));
                            }),
                    )
                    .into_any_element(),
            )]));
        }

        if let Some(editor) = self.task_editor(faces, cx) {
            groups.push(SGroup::bare(vec![(
                "edit task new task prompt workflow schedule webhook limits".into(),
                editor.into_any_element(),
            )]));
        }

        carbon_page(
            self.page_id("settings-tasks"),
            Tab::Tasks.title(),
            "".into(),
            self.carbon_settings_banner(Tab::Tasks, cx),
            groups,
            query,
            faces,
        )
    }

    /// Carbon `Edit task` / `New task` card (`TaskEditor.dc.html` & `SetScheduled.dc.html`).
    fn task_editor(&self, faces: &Faces, cx: &mut Context<Self>) -> Option<Div> {
        let draft = self.tasks.draft.as_ref()?;
        let task = &draft.task;
        let is_new = task.id == 0;
        let is_flow = task.workflow.is_some();
        let host = self.pages.on;
        let now = SystemTime::now();
        let twelve = self.settings.twelve;
        let policy_blocked = host == crate::hub::Host::HERE
            && matches!(task.schedule, Schedule::Hook(_))
            && crate::policy::allows(crate::policy::Limit::Webhooks).is_err();

        // Top failure alert if editing a task whose last run failed.
        let last_fail_alert = task.last.as_ref().and_then(|r| {
            let err = r.error.as_ref()?;
            let when_said = when::said_at(store::time(r.at), now, twelve);
            let sess_key = r.session.as_ref().and_then(|sid| {
                self.sessions
                    .all
                    .iter()
                    .find(|s| {
                        s.host == host
                            && s.meta.agent == task.agent
                            && s.meta.id.as_ref() == Some(sid)
                    })
                    .map(|s| s.key)
            });
            let desk_open = cx.entity();
            let mut alert = ui::alert("task-last-fail", AlertVariant::Error)
                .title(crate::tr_with(
                    "Last run failed %{when}",
                    &[("when", &when_said)],
                ))
                .words(err.clone());
            if let Some(key) = sess_key {
                alert = alert.action(AlertAction::new(crate::tr("Open thread")).on_click(
                    move |window, cx| {
                        desk_open.update(cx, |this, cx| {
                            this.close_settings(window, cx);
                            this.show(key, window, cx);
                        });
                    },
                ));
            }
            Some(alert)
        });

        let desk_pause = cx.entity();
        let head = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .pt(px(16.))
            .px(px(20.))
            .child(
                div()
                    .flex_1()
                    .type_style(TypeStyle::Heading02)
                    .text_color(theme::role(ColorRole::TextPrimary))
                    .child(crate::tr(if is_new { "New task" } else { "Edit task" })),
            )
            .child(
                Switch::new("ed-task-on")
                    .size(SwitchSize::Sm)
                    .label(crate::tr("Task on"))
                    .hide_label(true)
                    .checked(!task.paused)
                    .on_checked_change(move |on, _, cx| {
                        desk_pause.update(cx, |this, cx| {
                            if let Some(d) = &mut this.tasks.draft {
                                d.task.paused = !on;
                            }
                            cx.notify();
                        });
                    }),
            );

        // Agent & Project 2-column row (only for prompt-backed tasks).
        let agent_proj_row = (!is_flow).then(|| {
            let mut agent_items: Vec<ListItem> = Vec::new();
            for slot in self.slots_on(host) {
                let aid = slot.entry.id.clone();
                let aname = self.name_of(&aid);
                agent_items.push(ListItem::labeled(
                    format!("{aid}::"),
                    crate::tr_with("%{agent} · default", &[("agent", &aname)]),
                ));
                for (mid, mname) in self.option_values(
                    host,
                    &aid,
                    &agent_client_protocol::v1::schema::SessionConfigOptionCategory::Model,
                ) {
                    agent_items.push(ListItem::labeled(
                        format!("{aid}::{mid}"),
                        format!("{aname} · {mname}"),
                    ));
                }
            }
            let current_agent_val = (!task.agent.is_empty()).then(|| {
                SharedString::from(format!(
                    "{}::{}",
                    task.agent,
                    task.model.as_deref().unwrap_or("")
                ))
            });
            let desk_ag = cx.entity();
            let agent_select = Select::new("ed-task-agent")
                .label(crate::tr("Agent"))
                .size(FieldSize::Sm)
                .layer(LayerLevel::Two)
                .items(agent_items)
                .value(current_agent_val)
                .on_value_change(move |val, _, cx| {
                    if let Some(raw) = val
                        && let Some((aid, mid)) = raw.split_once("::")
                    {
                        let (aid, model) =
                            (aid.to_owned(), (!mid.is_empty()).then(|| mid.to_owned()));
                        desk_ag.update(cx, |this, cx| {
                            if let Some(d) = &mut this.tasks.draft {
                                if d.task.agent != aid {
                                    d.task.mode = None;
                                }
                                d.task.agent = aid;
                                d.task.model = model;
                            }
                            cx.notify();
                        });
                    }
                });

            let proj_items: Vec<ListItem> = self
                .edited()
                .folders
                .iter()
                .filter(|f| {
                    let place = Place::new(host, (*f).clone());
                    **f == task.project
                        || (!self.is_scratch(&place) && !self.prefs(&place).archived)
                })
                .map(|f| {
                    ListItem::labeled(
                        f.display().to_string(),
                        self.project_name(&Place::new(host, f.clone())),
                    )
                })
                .collect();
            let current_proj = (!task.project.as_os_str().is_empty())
                .then(|| SharedString::from(task.project.display().to_string()));
            let desk_proj = cx.entity();
            let proj_select = Select::new("ed-task-project")
                .label(crate::tr("Project"))
                .size(FieldSize::Sm)
                .layer(LayerLevel::Two)
                .items(proj_items)
                .value(current_proj)
                .on_value_change(move |val, _, cx| {
                    if let Some(p) = val {
                        let path = std::path::PathBuf::from(p.as_ref());
                        desk_proj.update(cx, |this, cx| {
                            if let Some(d) = &mut this.tasks.draft {
                                d.task.project = path;
                            }
                            cx.notify();
                        });
                    }
                });

            div()
                .flex()
                .gap(px(12.))
                .child(div().flex_1().min_w(px(0.)).child(agent_select))
                .child(div().flex_1().min_w(px(0.)).child(proj_select))
        });

        // Each run: prompt vs workflow.
        let run_kind_val = if is_flow { "flow" } else { "say" };
        let first_flow = self
            .flows
            .list
            .iter()
            .flatten()
            .next()
            .map(|f| f.name.clone())
            .unwrap_or_default();
        let desk_rk = cx.entity();
        let each_run_radio = RadioGroup::new("ed-task-each-run")
            .legend(crate::tr("Each run"))
            .orientation(RadioOrientation::Vertical)
            .value(run_kind_val)
            .item(RadioGroupItem::new("say").label(crate::tr("Says its prompt to the agent")))
            .item(RadioGroupItem::new("flow").label(crate::tr("Begins one of your workflows")))
            .on_value_change(move |val, _, cx| {
                let want_flow = val.as_ref() == "flow";
                let fallback = first_flow.clone();
                desk_rk.update(cx, |this, cx| {
                    if let Some(d) = &mut this.tasks.draft {
                        d.task.workflow = if want_flow {
                            Some(fallback.clone())
                        } else {
                            None
                        };
                    }
                    cx.notify();
                });
            });

        let flow_fields = task.workflow.as_ref().map(|wf_name| {
            let flow_items: Vec<ListItem> = self
                .flows
                .list
                .iter()
                .flatten()
                .map(|f| {
                    let label = if f.about.is_empty() {
                        f.name.clone()
                    } else {
                        format!("{} · {}", f.name, f.about)
                    };
                    ListItem::labeled(f.name.clone(), label)
                })
                .collect();
            let summary_note = self
                .flows
                .list
                .iter()
                .flatten()
                .find(|f| f.name == *wf_name)
                .map(|flow| {
                    let steps = flow
                        .steps
                        .iter()
                        .map(|s| match s {
                            Step::Agent { name, agent, .. } => {
                                let who = agent.as_deref().or(flow.agent.as_deref()).map_or_else(
                                    || crate::tr("Agent").to_string(),
                                    |a| self.name_of(a),
                                );
                                format!("{name} ({who})")
                            }
                            Step::Run { name, command, .. } => format!("{name} (runs {command})"),
                            Step::Ask { name, .. } => format!("{name}? (asks you)"),
                        })
                        .collect::<Vec<_>>()
                        .join(" → ");
                    format!("{wf_name}: {steps}")
                });
            let desk_fl = cx.entity();
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    Select::new("ed-task-workflow")
                        .label(crate::tr("Workflow"))
                        .size(FieldSize::Sm)
                        .layer(LayerLevel::Two)
                        .items(flow_items)
                        .value(Some(SharedString::from(wf_name.clone())))
                        .on_value_change(move |val, _, cx| {
                            if let Some(v) = val {
                                let name = v.to_string();
                                desk_fl.update(cx, |this, cx| {
                                    if let Some(d) = &mut this.tasks.draft {
                                        d.task.workflow = Some(name);
                                    }
                                    cx.notify();
                                });
                            }
                        }),
                )
                .child(
                    CarbonInput::new("ed-task-flow-input", &draft.flow_input)
                        .label(crate::tr("Input"))
                        .placeholder(crate::tr("Input (optional)"))
                        .helper_text(crate::tr(
                            "Passed as {{input}} to the workflow's steps (optional).",
                        ))
                        .size(FieldSize::Sm)
                        .layer(LayerLevel::Two),
                )
                .children(summary_note.map(|s| ui::fine(faces, s)))
        });

        // Limits for unattended runs.
        let mut mode_items: Vec<ListItem> =
            vec![ListItem::labeled("", crate::tr("The agent's default"))];
        if !task.agent.is_empty() {
            for (mid, mname) in self.modes_of(host, &task.agent) {
                mode_items.push(ListItem::labeled(mid, mname));
            }
        }
        let desk_mode = cx.entity();
        let mode_select = Select::new("ed-task-mode")
            .label(crate::tr("Mode"))
            .size(FieldSize::Sm)
            .layer(LayerLevel::Two)
            .items(mode_items)
            .value(Some(SharedString::from(
                task.mode.as_deref().unwrap_or("").to_owned(),
            )))
            .on_value_change(move |val, _, cx| {
                let picked = val
                    .map(std::string::ToString::to_string)
                    .filter(|s| !s.is_empty());
                desk_mode.update(cx, |this, cx| {
                    if let Some(d) = &mut this.tasks.draft {
                        d.task.mode = picked;
                    }
                    cx.notify();
                });
            });

        let overlap_val = match task.if_running {
            Overlap::Skip => "skip",
            Overlap::Queue => "queue",
            Overlap::Parallel => "parallel",
        };
        let desk_ov = cx.entity();
        let overlap_select = Select::new("ed-task-overlap")
            .label(crate::tr("If a run is going"))
            .size(FieldSize::Sm)
            .layer(LayerLevel::Two)
            .items([
                ListItem::labeled("skip", crate::tr("Skip the new one")),
                ListItem::labeled("queue", crate::tr("Wait its turn")),
                ListItem::labeled("parallel", crate::tr("Run both")),
            ])
            .value(Some(SharedString::from(overlap_val)))
            .on_value_change(move |val, _, cx| {
                if let Some(v) = val {
                    let next = match v.as_ref() {
                        "queue" => Overlap::Queue,
                        "parallel" => Overlap::Parallel,
                        _ => Overlap::Skip,
                    };
                    desk_ov.update(cx, |this, cx| {
                        if let Some(d) = &mut this.tasks.draft {
                            d.task.if_running = next;
                        }
                        cx.notify();
                    });
                }
            });

        let timeout_val = f64::from(task.timeout_mins.unwrap_or(30));
        let desk_to = cx.entity();
        let desk_thread_mode = cx.entity();
        let desk_wt = cx.entity();
        let desk_notify = cx.entity();

        let limits_group = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .pt(px(16.))
            .border_t_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .child(
                ui::text(faces, crate::tr("Limits for unattended runs"))
                    .weight(gpui::FontWeight::SEMIBOLD),
            )
            .when(!is_flow, |d| d.child(mode_select))
            .child(overlap_select)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(ui::text(faces, crate::tr("Stop after")))
                            .child(ui::fine(
                                faces,
                                crate::tr(
                                    "A run that goes past this is stopped and marked failed.",
                                ),
                            )),
                    )
                    .child(
                        Stepper::new("ed-task-timeout")
                            .value(timeout_val)
                            .min(1.)
                            .max(480.)
                            .step(1.)
                            .unit(crate::tr("min"))
                            .level(LayerLevel::Two)
                            .on_value_change(move |v, _, cx| {
                                #[allow(
                                    clippy::cast_possible_truncation,
                                    clippy::cast_sign_loss,
                                    reason = "stepper bounds clamp value to 1..=480"
                                )]
                                let mins = Some(v.round().clamp(1., 480.) as u32);
                                desk_to.update(cx, |this, cx| {
                                    if let Some(d) = &mut this.tasks.draft {
                                        d.task.timeout_mins = mins;
                                    }
                                    cx.notify();
                                });
                            }),
                    ),
            )
            .when(!is_flow, |d| {
                d.child(
                    RadioGroup::new("ed-task-thread")
                        .legend(crate::tr("Thread"))
                        .orientation(RadioOrientation::Vertical)
                        .value(if task.same { "same" } else { "new" })
                        .item(RadioGroupItem::new("new").label(crate::tr("A new thread each run")))
                        .item(RadioGroupItem::new("same").label(crate::tr("One thread, continued")))
                        .on_value_change(move |val, _, cx| {
                            let same = val.as_ref() == "same";
                            desk_thread_mode.update(cx, |this, cx| {
                                if let Some(d) = &mut this.tasks.draft {
                                    d.task.same = same;
                                }
                                cx.notify();
                            });
                        }),
                )
                .when(!task.same, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(ui::text(faces, crate::tr("Run in a new worktree")))
                                    .child(ui::fine(
                                        faces,
                                        crate::tr("Your checkout is never touched."),
                                    )),
                            )
                            .child(
                                Switch::new("ed-task-wt")
                                    .size(SwitchSize::Sm)
                                    .label(crate::tr("Run in a new worktree"))
                                    .hide_label(true)
                                    .checked(task.worktree)
                                    .on_checked_change(move |on, _, cx| {
                                        desk_wt.update(cx, |this, cx| {
                                            if let Some(d) = &mut this.tasks.draft {
                                                d.task.worktree = on;
                                            }
                                            cx.notify();
                                        });
                                    }),
                            ),
                    )
                })
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(ui::text(faces, crate::tr("Notify me when it needs me"))),
                    )
                    .child(
                        Switch::new("ed-task-notify")
                            .size(SwitchSize::Sm)
                            .label(crate::tr("Notify me when it needs me"))
                            .hide_label(true)
                            .checked(task.notify)
                            .on_checked_change(move |on, _, cx| {
                                desk_notify.update(cx, |this, cx| {
                                    if let Some(d) = &mut this.tasks.draft {
                                        d.task.notify = on;
                                    }
                                    cx.notify();
                                });
                            }),
                    ),
            );

        // Footer with Carbon `AlertDialog` confirmation for `Delete task`.
        let task_id = task.id;
        let task_title = if task.title.is_empty() {
            crate::tr("Scheduled task").to_string()
        } else {
            task.title.clone()
        };
        let confirm_open_val = self.pages.confirm_delete_task;
        let confirm_open_set = cx.entity();
        let desk_del = cx.entity();
        let desk_cancel = cx.entity();
        let desk_run_now = cx.entity();
        let desk_save = cx.entity();
        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(56.))
            .px(px(20.))
            .border_t_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .when(!is_new, |d| {
                d.child(
                    AlertDialog::new(SharedString::from(format!("ed-task-del-dlg-{task_id}")))
                        .open(confirm_open_val)
                        .on_open_change(move |open, _, cx| {
                            confirm_open_set.update(cx, |this, cx| {
                                this.pages.confirm_delete_task = open;
                                cx.notify();
                            });
                        })
                        .trigger(
                            CarbonButton::new("ed-task-delete", crate::tr("Delete task"))
                                .variant(ButtonVariant::DangerGhost)
                                .size(ButtonSize::Sm)
                                .disabled(self.edited_offline()),
                        )
                        .title(crate::tr_with(
                            "Delete “%{title}”?",
                            &[("title", &task_title)],
                        ))
                        .description(crate::tr(
                            "The scheduled task is removed; past threads it ran stay in your history.",
                        ))
                        .action_text(crate::tr("Delete task"))
                        .cancel_text(crate::tr("Cancel"))
                        .close_label(crate::tr("Close"))
                        .on_action(move |_, cx| {
                            desk_del.update(cx, |this, cx| {
                                this.pages.confirm_delete_task = false;
                                this.drop_task(task_id);
                                this.tasks.draft = None;
                                cx.notify();
                            });
                        }),
                )
            })
            .child(div().flex_1())
            .child(
                CarbonButton::new("ed-task-cancel", crate::tr("Cancel"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, _, cx| {
                        desk_cancel.update(cx, |this, cx| {
                            this.pages.confirm_delete_task = false;
                            this.tasks.draft = None;
                            cx.notify();
                        });
                    }),
            )
            .when(!is_new, |d| {
                d.child(
                    CarbonButton::new("ed-task-run-now", crate::tr("Run now"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .disabled(self.edited_offline())
                        .on_click(move |_, _, cx| {
                            desk_run_now.update(cx, |this, cx| {
                                this.run_task(task_id);
                                cx.notify();
                            });
                        }),
                )
            })
            .child(
                CarbonButton::new(
                    "ed-task-save",
                    crate::tr(if is_new { "Add task" } else { "Save task" }),
                )
                .variant(ButtonVariant::Primary)
                .size(ButtonSize::Sm)
                .disabled(policy_blocked || self.edited_offline())
                .on_click(move |_, _, cx| {
                    desk_save.update(cx, Desk::save_task);
                }),
            );

        Some(
            div()
                .flex()
                .flex_col()
                .w_full()
                .bg(theme::role(ColorRole::Layer01))
                .border_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(head)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .p(px(20.))
                        .children(last_fail_alert)
                        .when_some(draft.wrong.clone(), |d, why| {
                            d.child(
                                ui::alert("ed-task-wrong", AlertVariant::Error)
                                    .title(crate::tr("Could not save task"))
                                    .words(why),
                            )
                        })
                        .child(
                            CarbonInput::new("ed-task-title", &draft.title)
                                .label(crate::tr("Name"))
                                .placeholder(crate::tr("Morning triage"))
                                .size(FieldSize::Sm)
                                .layer(LayerLevel::Two),
                        )
                        .child(each_run_radio)
                        .when(!is_flow, |d| {
                            d.child(
                                CarbonTextarea::new("ed-task-prompt", &draft.prompt)
                                    .label(crate::tr("Prompt"))
                                    .placeholder(crate::tr("What to say to the agent each time"))
                                    .rows(3)
                                    .layer(LayerLevel::Two),
                            )
                        })
                        .children(agent_proj_row)
                        .children(flow_fields)
                        .child(self.task_trigger_group(faces, cx))
                        .when(!is_flow, |d| d.child(limits_group)),
                )
                .child(footer),
        )
    }

    fn task_trigger_group(&self, faces: &Faces, cx: &mut Context<Self>) -> Div {
        let Some(draft) = self.tasks.draft.as_ref() else {
            return div();
        };
        let task = &draft.task;
        let current_kind = match task.schedule {
            Schedule::Daily { .. } => "daily",
            Schedule::Every(_) => "every",
            Schedule::Once(_) => "once",
            Schedule::Hook(_) => "hook",
            Schedule::On { .. } => "on",
        };
        let desk_kind = cx.entity();
        let kind_select = Select::new("ed-task-trigger-kind")
            .label(crate::tr("Runs"))
            .size(FieldSize::Sm)
            .layer(LayerLevel::Two)
            .items([
                ListItem::labeled("daily", crate::tr("Daily")),
                ListItem::labeled("every", crate::tr("Every")),
                ListItem::labeled("once", crate::tr("Once")),
                ListItem::labeled("hook", crate::tr("On webhook")),
                ListItem::labeled("on", crate::tr("On an event")),
            ])
            .value(Some(SharedString::from(current_kind)))
            .on_value_change(move |val, _, cx| {
                if let Some(k) = val {
                    desk_kind.update(cx, |this, cx| {
                        let task_id = this.tasks.draft.as_ref().map_or(0, |d| d.task.id);
                        let saved_hook = this.saved_hook(task_id);
                        if let Some(d) = &mut this.tasks.draft {
                            d.task.schedule = match k.as_ref() {
                                "every" => Schedule::Every(30),
                                "once" => Schedule::Once(0),
                                "hook" => Schedule::Hook(
                                    saved_hook.unwrap_or_else(crate::tasks::Hook::new),
                                ),
                                "on" => Schedule::On {
                                    moment: Moment::TurnEnded,
                                    here: true,
                                },
                                _ => Schedule::Daily {
                                    minute: 9 * 60,
                                    days: vec![1, 2, 3, 4, 5],
                                },
                            };
                        }
                        cx.notify();
                    });
                }
            });

        let body: Div = match &task.schedule {
            Schedule::Daily { minute, days } => {
                let hm = format!("{:02}:{:02}", minute / 60, minute % 60);
                let desk_t = cx.entity();
                let time_field = TimeField::new("ed-task-daily-time")
                    .label(crate::tr("At"))
                    .value(hm)
                    .hour12(self.settings.twelve)
                    .level(LayerLevel::Two)
                    .on_value_change(move |val, _, cx| {
                        let (h, m) = u0ui::u0::primitives::time_field::parse_hm(val.as_ref());
                        desk_t.update(cx, |this, cx| {
                            if let Some(Schedule::Daily { minute, .. }) =
                                this.tasks.draft.as_mut().map(|d| &mut d.task.schedule)
                            {
                                *minute = u16::try_from(h * 60 + m).unwrap_or(9 * 60);
                            }
                            cx.notify();
                        });
                    });

                let selected_days: Vec<SharedString> = days
                    .iter()
                    .map(|d| SharedString::from(d.to_string()))
                    .collect();
                let desk_days = cx.entity();
                let mut tg = ToggleGroup::new("ed-task-daily-days")
                    .kind(ToggleGroupType::Multiple)
                    .size(ToggleSize::Sm)
                    .value(selected_days)
                    .on_value_change(move |vals, _, cx| {
                        let next: Vec<u8> =
                            vals.iter().filter_map(|s| s.parse::<u8>().ok()).collect();
                        desk_days.update(cx, |this, cx| {
                            if let Some(Schedule::Daily { days, .. }) =
                                this.tasks.draft.as_mut().map(|d| &mut d.task.schedule)
                            {
                                *days = next;
                            }
                            cx.notify();
                        });
                    });
                for (d_val, short, _) in DAYS_MON_FIRST {
                    tg = tg.item(ToggleGroupItem::new(d_val.to_string()).child(crate::tr(short)));
                }

                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(time_field)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(ui::fine(faces, crate::tr("On")))
                            .child(tg),
                    )
                    .child(ui::fine(
                        faces,
                        crate::tr("No day chosen: every day, in local time."),
                    ))
            }
            Schedule::Every(_) => div().flex().flex_col().gap(px(8.)).child(
                CarbonInput::new("ed-task-every", &draft.every)
                    .label(crate::tr("Every"))
                    .placeholder(crate::tr("Minutes, or 2h"))
                    .helper_text(crate::tr("Minutes, or a duration such as 2h."))
                    .size(FieldSize::Sm)
                    .layer(LayerLevel::Two),
            ),
            Schedule::Once(_) => div().flex().flex_col().gap(px(8.)).child(
                CarbonInput::new("ed-task-once", &draft.at)
                    .label(crate::tr("When"))
                    .placeholder("tomorrow, 5pm, in 3h")
                    .helper_text(crate::tr("Such as tomorrow, 5pm, in 3h."))
                    .size(FieldSize::Sm)
                    .layer(LayerLevel::Two),
            ),
            Schedule::Hook(hook) => self.hook_editor_fields(faces, hook, cx),
            Schedule::On { moment, here } => {
                let (moment, here) = (*moment, *here);
                let desk_m = cx.entity();
                let desk_h = cx.entity();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        RadioGroup::new("ed-task-event-moment")
                            .legend(crate::tr("When"))
                            .orientation(RadioOrientation::Vertical)
                            .value(match moment {
                                Moment::TurnEnded => "turn",
                                Moment::Asks => "asks",
                            })
                            .item(RadioGroupItem::new("turn").label(crate::tr("A turn ends")))
                            .item(
                                RadioGroupItem::new("asks")
                                    .label(crate::tr("An agent asks you something")),
                            )
                            .on_value_change(move |val, _, cx| {
                                let picked = if val.as_ref() == "asks" {
                                    Moment::Asks
                                } else {
                                    Moment::TurnEnded
                                };
                                desk_m.update(cx, |this, cx| {
                                    if let Some(Schedule::On { moment, .. }) =
                                        this.tasks.draft.as_mut().map(|d| &mut d.task.schedule)
                                    {
                                        *moment = picked;
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        Checkbox::new("ed-task-event-here")
                            .label(crate::tr("In this task's project alone"))
                            .checked(here)
                            .on_checked_change(move |checked, _, cx| {
                                desk_h.update(cx, |this, cx| {
                                    if let Some(Schedule::On { here, .. }) =
                                        this.tasks.draft.as_mut().map(|d| &mut d.task.schedule)
                                    {
                                        *here = checked;
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                    .child(ui::fine(
                        faces,
                        crate::tr("Runs only on your turns, never on one u0 began. {{event}} is untrusted event data."),
                    ))
            }
        };

        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .pt(px(16.))
            .border_t_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .child(ui::text(faces, crate::tr("Schedule")).weight(gpui::FontWeight::SEMIBOLD))
            .child(kind_select)
            .child(body)
    }

    fn hook_editor_fields(
        &self,
        faces: &Faces,
        hook: &crate::tasks::Hook,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(draft) = self.tasks.draft.as_ref() else {
            return div();
        };
        let token = &hook.token;
        let shared = self.pages.shared.as_ref();
        let port = shared.and_then(|s| s.serving.clone()?.ok());
        let tunnel = shared.and_then(|s| match &s.tunnel {
            crate::share::Tunnel::Up(host) => Some(host.clone()),
            _ => None,
        });
        let listening = port.is_some();
        let local_url = format!("http://127.0.0.1:{}/hook/{token}", port.unwrap_or(4317));
        let policy_blocked = self.pages.on == crate::hub::Host::HERE
            && crate::policy::allows(crate::policy::Limit::Webhooks).is_err();

        let desk_dev = cx.entity();
        let mut out = div().flex().flex_col().gap(px(10.));

        if policy_blocked {
            return out
                .child(
                    Alert::new("ed-hook-policy")
                        .variant(AlertVariant::Error)
                        .full_width(true)
                        .title(crate::tr("Webhooks are forbidden here"))
                        .words(crate::tr(
                            "Your organisation's policy turns webhook tasks off on this machine. Choose another schedule.",
                        )),
                )
                .child(ui::fine(
                    faces,
                    crate::tr("No address is shown: none would run it."),
                ));
        }

        if !listening {
            out = out.child(
                Alert::new("ed-hook-off")
                    .variant(AlertVariant::Warning)
                    .full_width(true)
                    .title(crate::tr("No call reaches this task"))
                    .words(crate::tr(
                        "Listening is off on this machine. Turn on Let other devices control this Mac in Devices; the tunnel's address shows once it is up.",
                    ))
                    .action(AlertAction::new(crate::tr("Open Devices")).on_click(
                        move |window, cx| {
                            desk_dev.update(cx, |this, cx| {
                                this.pick_settings_tab(Tab::Devices, window, cx);
                            });
                        },
                    )),
            );
        }

        out = out.child(
            CopyField::new("ed-hook-local", local_url)
                .label(crate::tr(if listening {
                    "On this Mac"
                } else {
                    "On this Mac, once listening"
                }))
                .dashed(!listening)
                .level(LayerLevel::Two)
                .button_labels(crate::tr("Open"), crate::tr("Copy"), crate::tr("Copied")),
        );

        if let Some(tun) = tunnel {
            out = out.child(
                CopyField::new("ed-hook-tunnel", format!("https://{tun}/hook/{token}"))
                    .label(crate::tr("Through the tunnel"))
                    .level(LayerLevel::Two)
                    .button_labels(crate::tr("Open"), crate::tr("Copy"), crate::tr("Copied")),
            );
        }

        let task_id = draft.task.id;
        let signed = hook.signed;
        let desk_renew = cx.entity();
        let desk_sign = cx.entity();

        out = out
            .child(
                div().flex().child(
                    CarbonButton::new("ed-hook-renew", crate::tr("New address"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .disabled(self.edited_offline())
                        .on_click(move |_, _, cx| {
                            desk_renew.update(cx, |this, cx| {
                                if this.edited_offline() {
                                    return;
                                }
                                if this.saved_hook(task_id).is_some() {
                                    this.call(
                                        this.pages.on,
                                        crate::proto::Call::RotateHook(task_id),
                                    );
                                } else if let Some(Schedule::Hook(h)) =
                                    this.tasks.draft.as_mut().map(|d| &mut d.task.schedule)
                                {
                                    h.token = crate::tasks::Hook::new().token;
                                }
                                cx.notify();
                            });
                        }),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(ui::text(faces, crate::tr("Signed")))
                            .child(ui::fine(
                                faces,
                                crate::tr(
                                    "Only a call whose body is signed with this secret runs it (X-Hub-Signature-256).",
                                ),
                            )),
                    )
                    .child(
                        Switch::new("ed-hook-signed")
                            .size(SwitchSize::Sm)
                            .label(crate::tr("Signed"))
                            .hide_label(true)
                            .checked(signed)
                            .on_checked_change(move |on, _, cx| {
                                desk_sign.update(cx, |this, cx| {
                                    if let Some(Schedule::Hook(h)) =
                                        this.tasks.draft.as_mut().map(|d| &mut d.task.schedule)
                                    {
                                        h.signed = on;
                                    }
                                    cx.notify();
                                });
                            }),
                    ),
            );

        if signed {
            let desk_sec = cx.entity();
            let has_saved_secret = self
                .saved_hook(task_id)
                .is_some_and(|old| old.signed && old.token == *token);
            let initial_sec = draft.secret.clone();
            let sec_placeholder = if has_saved_secret {
                SharedString::from("••••••••")
            } else {
                crate::tr("Its secret, as the sender has it")
            };
            out = out.child(
                SecretField::new(SharedString::from(format!(
                    "ed-hook-secret-{task_id}-{token}"
                )))
                .label(crate::tr("Secret, as the sender has it"))
                .level(LayerLevel::Two)
                .source(SecretSource::Plain)
                .sources([SecretSource::Plain])
                .value(initial_sec)
                .placeholder(sec_placeholder)
                .show_labels(crate::tr("Show value"), crate::tr("Hide value"))
                .on_change(move |val, _, cx| {
                    let s = val.to_string();
                    desk_sec.update(cx, |this, _| {
                        if let Some(d) = &mut this.tasks.draft {
                            d.secret = s;
                        }
                    });
                }),
            );
        } else {
            out = out.child(
                Alert::new("ed-hook-unsigned-warn")
                    .variant(AlertVariant::Warning)
                    .full_width(true)
                    .title(crate::tr("Anyone with the address can run it"))
                    .words(crate::tr(
                        "Unsigned, only its random token protects it. Turn Signed on, or keep the address to senders you trust.",
                    )),
            );
        }

        let status_rows = [
            ("202", crate::tr("it runs")),
            ("204", crate::tr("a rule of Only when does not hold")),
            ("200", crate::tr("a delivery heard before")),
            ("401", crate::tr("not signed as it must be")),
            (
                "404",
                crate::tr("unknown address, task paused, or webhooks forbidden"),
            ),
        ];

        out.child(
            CarbonInput::new("ed-hook-only", &draft.only)
                .label(crate::tr("Only when"))
                .placeholder("body.action = opened; header.x-github-event = pull_request")
                .helper_text(crate::tr("Each rule must hold; empty, every call runs it."))
                .size(FieldSize::Sm)
                .layer(LayerLevel::Two),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(status_rows.into_iter().map(|(code, meaning)| {
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(12.))
                        .child(
                            ui::fine_mono(faces, code)
                                .w(px(28.))
                                .flex_none()
                                .text_color(theme::text()),
                        )
                        .child(ui::fine(faces, meaning))
                })),
        )
    }
}
