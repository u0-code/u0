//! Settings › Diagnostics, as t3code's: the processes u0 runs, as a
//! tree (agents, what they started, your terminals) with their CPU and
//! memory and this Mac's load, each stopped from here; and the warnings
//! and errors in u0's log.

use gpui::{AnyElement, ClipboardItem, Context, IntoElement, SharedString};
use u0ui::u0::diagnostics::{
    LogLevel, LogTroubleRow, LogTroubleRowTexts, Process, ProcessTree, ProcessTreeTexts,
};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{desk::Desk, diagnostics::Proc, fonts::Faces, hub::Host};

/// Convert flat preorder `procs` (each with its `depth`) into `u0ui`'s
/// nested `Process` tree, labelling any known agent processes.
fn build_process_tree(procs: &[Proc], agents: &[(String, u32)], desk: &Desk) -> Vec<Process> {
    fn under(
        procs: &[Proc],
        at: &mut usize,
        depth: usize,
        agents: &[(String, u32)],
        desk: &Desk,
    ) -> Vec<Process> {
        let mut out = Vec::new();
        while let Some(p) = procs.get(*at).filter(|p| p.depth == depth) {
            *at += 1;
            let children = under(procs, at, depth + 1, agents, desk);
            let agent = agents.iter().find(|(_, id)| *id == p.pid).map(|(a, _)| a);
            let name = match agent {
                Some(a) => desk.name_of(a),
                None => p.name.clone(),
            };
            let mut node = Process::new(p.pid, name, p.cpu, p.kb as f32 / 1024.);
            if let Some(a) = agent {
                node = node.kind(desk.name_of(a));
            }
            if !children.is_empty() {
                node = node.children(children);
            }
            out.push(node);
        }
        out
    }
    let first = procs.first().map_or(0, |p| p.depth);
    under(procs, &mut 0, first, agents, desk)
}

/// `said` with each path in it shortened as paths are shown, so a line of
/// the log reads on one line.
fn shortened(said: &str) -> String {
    let home = Desk::home_path();
    said.split(' ')
        .map(|word| {
            if word.starts_with('/') {
                crate::ui::short_path(std::path::Path::new(word), home.as_deref())
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Desk {
    /// The Diagnostics tab: this Mac, u0's processes, the log's troubles.
    pub(super) fn diagnostics_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let processes = &self.pages.processes.1;
        let memory = crate::tidy::shown(processes.memory);
        let held = crate::tidy::shown(processes.procs.iter().map(|p| p.kb * 1024).sum());
        let mac = crate::tr_with(
            "Load %{load} on %{cores} cores, %{memory} memory; u0 uses %{held}.",
            &[
                ("load", &processes.load),
                ("cores", &processes.cores),
                ("memory", &memory),
                ("held", &held),
            ],
        );
        let shown = if processes.procs.is_empty() {
            SRow::new("diagnostics-procs-empty", crate::tr("Processes"))
                .description(crate::tr("u0 runs nothing else now."))
                .into_search_row()
        } else {
            whole_row(
                "diagnostics-procs-tree",
                "processes diagnostics cpu memory",
                self.processes(cx),
            )
        };
        let here = self.pages.on == Host::HERE;
        let logs_dir = self.home_on(self.pages.on).join("logs");
        let log: Vec<(SharedString, AnyElement)> = if self.pages.troubles.is_empty() {
            vec![SRow::new("log-empty", crate::tr("Nothing went wrong lately.")).into_search_row()]
        } else {
            (self.pages.troubles.iter())
                .enumerate()
                .map(|(n, entry)| {
                    let level = match entry.level.as_str() {
                        "error" => LogLevel::Error,
                        "warning" | "warn" => LogLevel::Warning,
                        _ => LogLevel::Info,
                    };
                    let details = format!(
                        "{} {} {}: {}{}",
                        entry.time,
                        entry.level.to_uppercase(),
                        entry.source,
                        entry.message,
                        if entry.count > 1 {
                            format!(" (×{})", entry.count)
                        } else {
                            String::new()
                        }
                    );
                    let mut row = LogTroubleRow::new(("log-trouble", n), shortened(&entry.message))
                        .level(level)
                        .source(entry.source.clone())
                        .time(entry.time.clone())
                        .count(entry.count)
                        .texts(LogTroubleRowTexts {
                            copy: crate::tr("Copy details"),
                            ..LogTroubleRowTexts::default()
                        })
                        .on_copy(move |_, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(details.clone()));
                        });
                    if here {
                        let dir = logs_dir.clone();
                        row = row.on_open(move |_, cx| cx.reveal_path(&dir));
                    }
                    whole_row(
                        SharedString::from(format!("log-row-{n}")),
                        format!("log errors {} {}", entry.source, entry.message),
                        row,
                    )
                })
                .collect()
        };
        let groups = vec![
            SGroup::new(
                crate::tr("u0"),
                vec![
                    SRow::new("diagnostics-build", crate::tr("This build"))
                        .description(crate::update::this_build())
                        .button(
                            crate::tr("Copy"),
                            u0ui::components::button::ButtonVariant::Tertiary,
                            |_, cx| Desk::copy_version(cx),
                        ),
                    SRow::new("diagnostics-mac", crate::tr("This Mac"))
                        .description(mac)
                        .button(
                            crate::tr("Read again"),
                            u0ui::components::button::ButtonVariant::Tertiary,
                            {
                                let desk = cx.entity();
                                move |_, cx| {
                                    desk.update(cx, |this, _| this.diagnose(this.pages.on));
                                }
                            },
                        ),
                ],
            ),
            SGroup::new(crate::tr("Power"), vec![self.service(cx)]),
            SGroup::of(crate::tr("Processes"), vec![shown]),
            self.storage(cx),
            SGroup::of(crate::tr("Warnings and errors in the log"), log),
        ];
        carbon_page(
            "settings-diagnostics",
            super::Tab::Diagnostics.title(),
            crate::tr("What u0 runs on this Mac, and what went wrong."),
            self.carbon_settings_banner(super::Tab::Diagnostics, cx),
            groups,
            query,
            faces,
        )
    }

    /// Whether u0 runs as a launchd agent from login (`u0 service`), so
    /// its threads, tasks and devices go on with the window closed.
    fn service(&self, cx: &mut Context<Self>) -> SRow {
        let on = self.pages.shared.as_ref().map(|s| s.service);
        let desk = cx.entity();
        SRow::new("service", crate::tr("Background service"))
            .description(crate::tr(
                "Runs u0 from login, so work goes on with the window closed.",
            ))
            .disabled(on.is_none())
            .switch(on == Some(true), move |_, _, cx| {
                desk.update(cx, |this, _| {
                    this.call(
                        this.pages.on,
                        crate::proto::Call::Share(crate::share::Share::Service(on != Some(true))),
                    );
                });
            })
    }

    /// u0's processes as `u0ui::u0::diagnostics::ProcessTree`: each with
    /// its CPU and memory, an agent let go and any child stopped.
    fn processes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (agents, processes) = &self.pages.processes;
        let tree = build_process_tree(&processes.procs, agents, self);
        let root_pid = processes
            .procs
            .first()
            .filter(|p| p.depth == 0)
            .map(|p| p.pid);
        let desk = cx.entity();
        let mut texts = ProcessTreeTexts::default();
        texts.headers[4] = crate::tr("Stop");
        ProcessTree::new("diagnostics-procs-tree", tree)
            .texts(texts)
            .on_stop(move |pid, _, cx| {
                // The tree's root is the server itself, on whichever machine:
                // u0 is not stopped from its own page.
                if root_pid == Some(pid) {
                    return;
                }
                desk.update(cx, |this, cx| {
                    let agent = (this.pages.processes.0.iter())
                        .find(|(_, id)| *id == pid)
                        .map(|(a, _)| a.clone());
                    if let Some(id) = agent {
                        this.let_go(this.pages.on, &id);
                        this.weigh_agents(this.pages.on);
                        cx.notify();
                    } else {
                        this.stop_process(this.pages.on, pid);
                    }
                });
            })
    }
}
