//! Workflows on the desk: those your files define and their runs, as the
//! server says them (`workflows`) and what a run's input is typed in.

use gpui::component::input::InputState;
use gpui::{AppContext as _, Context, Entity, Window};

use super::{Desk, Page, Place};
use crate::{
    proto::Call,
    workflows::{Run, Workflow},
};

/// The workflows as the desk has them.
pub struct Flows {
    /// Host whose workflows and runs are currently held in `list` and `runs`.
    pub host: Option<crate::hub::Host>,
    /// Each workflow, or why its file does not read (by name).
    pub list: Vec<Result<Workflow, (String, String)>>,
    /// The runs, or why they do not read.
    pub runs: Result<Vec<Run>, String>,
    /// What a run is begun with, as typed.
    pub input: Option<Entity<InputState>>,
    /// Per-workflow `{{input}}` fields on `Settings › Workflows`.
    pub row_inputs: std::collections::HashMap<String, Entity<InputState>>,
    /// Selected workflow name in the workspace tabs (`None` = first available).
    pub selected: Option<String>,
    /// Selected run id in the left `Runs` column (`None` = latest run of selected workflow).
    pub selected_run: Option<u64>,
    /// Run id whose full step output log is expanded (`Full log`).
    pub full_log: Option<u64>,
}

impl Default for Flows {
    fn default() -> Self {
        Self {
            host: None,
            list: Vec::new(),
            runs: Ok(Vec::new()),
            input: None,
            row_inputs: std::collections::HashMap::new(),
            selected: None,
            selected_run: None,
            full_log: None,
        }
    }
}

impl Desk {
    pub(crate) fn flows_host(&self) -> crate::hub::Host {
        if self.is_read_only_host(self.pages.on) {
            crate::hub::Host::HERE
        } else {
            self.pages.on
        }
    }

    pub(crate) fn flows_offline(&self) -> bool {
        let host = self.flows_host();
        host != crate::hub::Host::HERE
            && self
                .machine(host)
                .is_some_and(|m| m.up != crate::hub::Up::On)
    }

    /// Ask for the workflows and their runs, and make the line a run's
    /// input is typed in.
    pub(crate) fn read_flows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.flows.input.is_none() {
            self.flows.input = Some(cx.new(|cx| {
                InputState::new(window, cx).placeholder(crate::tr("Input, such as 1.4.0"))
            }));
        }
        let host = self.flows_host();
        if self.flows.host != Some(host) {
            self.flows.host = Some(host);
            self.flows.list.clear();
            self.flows.runs = Ok(Vec::new());
            self.flows.row_inputs.clear();
            self.flows.selected = None;
            self.flows.selected_run = None;
            self.flows.full_log = None;
        }
        self.sync_flow_row_inputs(window, cx);
        self.call(host, Call::Workflows);
    }

    pub(crate) fn sync_flow_row_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.flows.row_inputs.retain(|name, _| {
            self.flows
                .list
                .iter()
                .any(|e| matches!(e, Ok(f) if &f.name == name))
        });
        for entry in &self.flows.list {
            let Ok(flow) = entry else { continue };
            let name = flow.name.clone();
            let wf = name.clone();
            self.flows.row_inputs.entry(name).or_insert_with(|| {
                let state = cx.new(|cx| {
                    InputState::new(window, cx).placeholder(crate::tr("Input (optional)"))
                });
                cx.subscribe_in(
                    &state,
                    window,
                    move |this, input, e: &gpui::component::input::InputEvent, window, cx| {
                        if matches!(e, gpui::component::input::InputEvent::PressEnter { .. }) {
                            let host = this.flows_host();
                            let enabled = this.settings_on(host).workflows_enabled;
                            if enabled && !this.is_read_only_host(host) && !this.flows_offline() {
                                let typed = input.read(cx).value().trim().to_owned();
                                input.update(cx, |i, cx| i.set_value("", window, cx));
                                this.call(
                                    host,
                                    Call::StartFlow {
                                        workflow: wf.clone(),
                                        input: typed,
                                    },
                                );
                                cx.notify();
                            }
                        }
                    },
                )
                .detach();
                state
            });
        }
    }

    /// Begin a run of `workflow` with what is typed as its input.
    pub(crate) fn start_flow(
        &mut self,
        workflow: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = self.flows_host();
        if self.is_read_only_host(host) {
            return;
        }
        let input = self
            .flows
            .input
            .as_ref()
            .map(|i| i.read(cx).value().trim().to_owned());
        self.call(
            host,
            Call::StartFlow {
                workflow,
                input: input.unwrap_or_default(),
            },
        );
        if let Some(i) = &self.flows.input {
            i.update(cx, |i, cx| i.set_value("", window, cx));
        }
    }

    /// Open a thread in the run's worktree (or project) pre-filled with the failed step's output.
    pub(crate) fn fix_flow_in_thread(
        &mut self,
        run: &Run,
        step_title: &str,
        error_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = self.flows_host();
        if self.is_read_only_host(host) {
            return;
        }
        let flow = self
            .flows
            .list
            .iter()
            .flatten()
            .find(|f| f.name == run.workflow);
        let step_folder = flow.and_then(|f| {
            let step = f.steps.iter().find(|s| s.name() == step_title)?;
            match step {
                crate::workflows::Step::Agent { project, .. } => project.clone(),
                crate::workflows::Step::Run { dir, .. } => dir.clone(),
                crate::workflows::Step::Ask { .. } => None,
            }
        });
        let shared_wt = run.worktree.clone();
        let use_shared_wt = step_folder.is_none();
        let folder = step_folder
            .or_else(|| shared_wt.as_ref().map(|w| w.repo.clone()))
            .or_else(|| flow.and_then(|f| f.project.clone()))
            .or_else(|| {
                self.chosen_project()
                    .filter(|p| p.host == host)
                    .map(|p| p.folder)
            })
            .or_else(|| {
                self.projects()
                    .into_iter()
                    .find(|p| p.host == host && !self.is_scratch(p))
                    .map(|p| p.folder)
            });
        let Some(folder) = folder else {
            self.open_page(Page::Thread, window, cx);
            return;
        };
        let place = Place::new(host, folder);
        let prompt = format!(
            "Fix failed workflow step “{step_title}” in Run #{} of {}:\n\n```\n{}\n```",
            run.id,
            run.workflow,
            error_text.trim()
        );
        let fill = std::rc::Rc::new(
            move |d: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                if use_shared_wt
                    && let Some(w) = &shared_wt
                    && let Some(key) = d.current
                {
                    if let Some(s) = d.sessions.at_mut(key) {
                        s.wants_worktree = false;
                        s.meta.folder.clone_from(&w.path);
                        s.branch = Some(w.branch.clone());
                        s.meta.worktree = Some(w.clone());
                    }
                    d.look(key);
                }
                d.put_line(&prompt, window, cx);
            },
        );
        self.begin_about(place, None, fill, window, cx);
    }

    /// Answer the question the run `run` waits on.
    pub(crate) fn answer_flow(&self, run: u64, choice: String) {
        self.call(self.flows_host(), Call::AnswerFlow { run, choice });
    }

    pub(crate) fn cancel_flow(&self, run: u64) {
        self.call(self.flows_host(), Call::CancelFlow(run));
    }
}
