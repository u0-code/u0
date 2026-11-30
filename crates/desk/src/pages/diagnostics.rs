//! `Settings › Maintenance & diagnostics` (`SetMaintenance.dc.html`): H1
//! `"Maintenance"`, `Power` (4 rows: `awake`, `background_activity`,
//! `continue_after_restart`, `Background service`), `Storage` (`StorageBreakdown`),
//! and `Diagnostics` (4-card `StatsGrid`, `ProcessTree`, `LogTroubleRow`s,
//! diagnostic actions, and `OpenTelemetry export`).

use gpui::{AnyElement, ClipboardItem, Context, IntoElement, SharedString, div, prelude::*, px};
use u0ui::{
    components::button::{Button as CarbonButton, ButtonSize, ButtonVariant},
    t3::workspace::{StatBlock, StatTone, StatsGrid},
    u0::diagnostics::{
        LogLevel, LogTroubleRow, LogTroubleRowTexts, Process, ProcessTree, ProcessTreeTexts,
        StorageBreakdown, StorageItem, StorageTexts,
    },
};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{
    desk::Desk, diagnostics::Proc, fonts::Faces, hub::Host, settings::BackgroundActivity,
    tidy::Tidy, ui,
};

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
                node = node.kind(a.clone());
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

fn format_uptime(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        format!("{h}h {m}m")
    }
}

impl Desk {
    /// Carbon `Maintenance` page (`SetMaintenance.dc.html`).
    pub(super) fn diagnostics_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let here = self.pages.on == Host::HERE;
        let logs_dir = self.home_on(self.pages.on).join("logs");

        // ── 1. Power ──────────────────────────────────────────────────────
        let power = SGroup::new(
            crate::tr("Power"),
            vec![
                self.machine_switch(
                    "awake",
                    "Keep awake while agents work",
                    "Prevent this Mac from sleeping while an agent is running a turn.",
                    |s| s.awake,
                    |s, v| s.awake = v,
                    cx,
                ),
                self.machine_srow(
                    "background_activity",
                    "Background activity",
                    "How frequently background fetching and probes run while the window is hidden.",
                    [
                        ("Battery saver", BackgroundActivity::BatterySaver),
                        ("Balanced", BackgroundActivity::Balanced),
                        ("Full speed", BackgroundActivity::FullSpeed),
                    ],
                    |s| s.background_activity,
                    |s, v| s.background_activity = v,
                    cx,
                ),
                self.machine_switch(
                    "continue_after_restart",
                    "Continue threads after restarts",
                    "Resume working threads automatically after an update or relaunch.",
                    |s| s.continue_after_restart,
                    |s, v| s.continue_after_restart = v,
                    cx,
                ),
                self.service(cx),
            ],
        );

        // ── 2. Storage (`StorageBreakdown`) ───────────────────────────────
        let storage = self.storage_group(cx);

        // ── 3. Diagnostics (`StatsGrid`, `ProcessTree`, `LogTroubleRow`s, OTLP) ──
        let processes = &self.pages.processes.1;
        let memory_total = crate::tidy::shown(processes.memory);
        let held_bytes: u64 = processes.procs.iter().map(|p| p.kb * 1024).sum();
        let held = crate::tidy::shown(held_bytes);
        let cpu_total: f32 = processes.procs.iter().map(|p| p.cpu).sum();
        let trouble_count = self.pages.troubles.len();

        let offline = self.edited_offline();
        let uptime_text = if offline {
            crate::tr("Offline").to_string()
        } else if processes.uptime_secs > 0 {
            format_uptime(processes.uptime_secs)
        } else {
            crate::tr("Running").to_string()
        };
        let build_sub = if here {
            crate::update::this_build()
        } else {
            self.machine(self.pages.on)
                .and_then(|m| m.version.clone())
                .unwrap_or_default()
        };
        let mut server_stat = StatBlock::new(crate::tr("Server"), uptime_text.clone());
        if !offline {
            server_stat = server_stat.tone(StatTone::Success);
        }
        if !build_sub.is_empty() {
            server_stat = server_stat.sub(build_sub.clone());
        }
        let stats = StatsGrid::new("maint-stats")
            .child(server_stat)
            .child(
                StatBlock::new(crate::tr("CPU"), format!("{cpu_total:.1}%")).sub(crate::tr_with(
                    "Load %{load} on %{cores} cores",
                    &[("load", &processes.load), ("cores", &processes.cores)],
                )),
            )
            .child(
                StatBlock::new(crate::tr("Memory"), held.clone()).sub(crate::tr_with(
                    "of %{total} total",
                    &[("total", &memory_total)],
                )),
            )
            .child({
                let mut b = StatBlock::new(crate::tr("Log troubles"), trouble_count.to_string())
                    .sub(crate::tr("Warnings and errors"));
                if trouble_count > 0 {
                    b = b.tone(StatTone::Error);
                }
                b
            });

        let proc_el = if processes.procs.is_empty() {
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

        let mut diag_rows: Vec<(SharedString, AnyElement)> = vec![
            whole_row(
                "maint-stats-row",
                "diagnostics server cpu memory uptime",
                stats,
            ),
            proc_el,
        ];

        if self.pages.troubles.is_empty() {
            diag_rows.push(
                SRow::new("log-empty", crate::tr("Nothing went wrong lately."))
                    .description(crate::tr("Warnings and errors from u0's log appear here."))
                    .into_search_row(),
            );
        } else {
            for (n, entry) in self.pages.troubles.iter().enumerate() {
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
                        open: crate::tr("Open log"),
                        copy: crate::tr("Copy details"),
                    })
                    .on_copy(move |_, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(details.clone()));
                    });
                if here {
                    let dir = logs_dir.clone();
                    row = row.on_open(move |_, cx| cx.reveal_path(&dir));
                }
                diag_rows.push(whole_row(
                    SharedString::from(format!("log-row-{n}")),
                    format!("log errors {} {}", entry.source, entry.message),
                    row,
                ));
            }
        }

        let (d_refresh, d_copy) = (cx.entity(), cx.entity());
        let copy_head = if build_sub.is_empty() {
            "u0".to_owned()
        } else {
            build_sub
        };
        let copy_summary = format!(
            "{copy_head}\nServer: {uptime_text} | CPU: {cpu_total:.1}% | Memory: {held} / {memory_total} | Troubles: {trouble_count}",
        );
        diag_rows.push(whole_row(
            "maint-diag-actions",
            "copy diagnostics trace files read again",
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    CarbonButton::new("diag-copy", crate::tr("Copy diagnostics"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_summary.clone()));
                            let _ = &d_copy;
                        }),
                )
                .child(
                    CarbonButton::new("diag-refresh", crate::tr("Read again"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .disabled(self.edited_offline())
                        .on_click(move |_, _, cx| {
                            d_refresh.update(cx, |this, _| this.diagnose(this.pages.on));
                        }),
                )
                .when(here, |d| {
                    let dir = logs_dir.clone();
                    d.child(
                        CarbonButton::new("diag-traces", crate::tr("Open trace files"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| cx.reveal_path(&dir)),
                    )
                }),
        ));

        let otlp_set = self.edited().otlp_endpoint.is_some();
        let d_otlp_reset = cx.entity();
        diag_rows.push(
            self.srow(
                "otlp_endpoint",
                crate::tr("OpenTelemetry export"),
                crate::tr(
                    "Optional OTLP HTTP endpoint for traces and metrics (e.g. http://localhost:4318/v1/traces).",
                ),
            )
            .modified(otlp_set, move |window, cx| {
                d_otlp_reset.update(cx, |this, cx| {
                    this.edited_mut().otlp_endpoint = None;
                    this.pages
                        .otlp_input
                        .update(cx, |i, cx| i.set_value("", window, cx));
                    this.save_edited();
                    cx.notify();
                });
            })
            .text_input(&self.pages.otlp_input, "http://localhost:4318", faces, true)
            .into_search_row(),
        );

        let diagnostics = SGroup::of(crate::tr("Diagnostics"), diag_rows);

        carbon_page(
            self.page_id("settings-diagnostics"),
            crate::tr("Maintenance"),
            crate::tr("Power, storage and diagnostics for this Mac."),
            self.carbon_settings_banner(super::Tab::Diagnostics, cx),
            vec![power, storage, diagnostics],
            query,
            faces,
        )
    }

    fn storage_group(&self, cx: &mut Context<Self>) -> SGroup {
        let free = self.pages.sizes.free_bytes;
        let can_tidy = !self.edited_offline() && self.store_refused(self.pages.on).is_none();
        let storage_items: Vec<StorageItem> = (self.pages.sizes.buckets.iter())
            .map(|b| {
                let mut detail = if free > 0 && b.label == "Worktrees" {
                    crate::tr_with(
                        "%{detail} · %{free} free",
                        &[("detail", &b.detail), ("free", &crate::tidy::shown(free))],
                    )
                    .to_string()
                } else {
                    b.detail.clone()
                };
                if let Some(c) = b.cleanable.filter(|&c| c > 0) {
                    detail = format!(
                        "{detail} · {}",
                        crate::tr_with(
                            "%{size} · %{freed} can be freed",
                            &[
                                ("size", &crate::tidy::shown(b.bytes)),
                                ("freed", &crate::tidy::shown(c)),
                            ],
                        )
                    );
                }
                let mut item = StorageItem::new(b.label.clone(), detail, b.bytes as f64);
                let tidy_label = match b.label.as_str() {
                    "Worktrees"
                    | "Thread database"
                    | "Checkpoints"
                    | "Snapshots and attachments"
                        if can_tidy && b.cleanable.is_some_and(|c| c > 0) =>
                    {
                        Some(crate::tr("Clean"))
                    }
                    _ => None,
                };
                if let Some(t) = tidy_label {
                    item = item.tidy(t);
                }
                item
            })
            .collect();
        let desk = cx.entity();
        let mut breakdown = StorageBreakdown::new("storage-breakdown", storage_items)
            .texts(StorageTexts {
                used: std::rc::Rc::new(|total| match total {
                    Some(t) => crate::tr_with("used by u0 · %{free} free on disk", &[("free", &t)]),
                    None => crate::tr("used by u0"),
                }),
                kept: crate::tr("In use"),
            })
            .on_tidy(move |label, _, cx| {
                let what = match label.as_ref() {
                    "Worktrees" => Some(Tidy::Worktrees),
                    "Thread database" => Some(Tidy::Records),
                    "Checkpoints" => Some(Tidy::Checkpoints),
                    "Snapshots and attachments" => Some(Tidy::Snapshots),
                    _ => None,
                };
                if let Some(what) = what {
                    desk.update(cx, |this, cx| this.tidy(what, cx));
                }
            });
        if free > 0 {
            breakdown = breakdown.total(free as f64);
        }
        let mut items = vec![whole_row(
            "storage-breakdown-row",
            "storage worktrees records checkpoints snapshots tidy",
            breakdown,
        )];
        if let Some(tidied) = self.pages.tidied.clone() {
            items.push(
                SRow::new("storage-tidied", crate::tr("Tidy"))
                    .description(tidied)
                    .into_search_row(),
            );
        }
        if let Some(refused) = self.store_refused(self.pages.on).cloned() {
            items.push(whole_row(
                "store-refused-row",
                "",
                ui::trouble("store-refused", refused),
            ));
        }
        SGroup::of(crate::tr("Storage"), items).description(crate::tr_with(
            "In %{home}. Uncommitted worktrees are kept; undo covers this run only.",
            &[("home", &Desk::shown(self.home_on(self.pages.on)))],
        ))
    }

    fn service(&self, cx: &mut Context<Self>) -> SRow {
        let on = self.pages.shared.as_ref().map(|s| s.service);
        let desk = cx.entity();
        SRow::new("service", crate::tr("Background service"))
            .description(crate::tr(
                "Runs u0 from login, so work goes on with the window closed.",
            ))
            .disabled(on.is_none() || self.edited_offline())
            .switch(on == Some(true), move |_, _, cx| {
                desk.update(cx, |this, _| {
                    this.call(
                        this.pages.on,
                        crate::proto::Call::Share(crate::share::Share::Service(on != Some(true))),
                    );
                });
            })
    }

    fn processes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (agents, processes) = &self.pages.processes;
        let tree = build_process_tree(&processes.procs, agents, self);
        let root_pid = processes
            .procs
            .first()
            .filter(|p| p.depth == 0)
            .map(|p| p.pid);
        let faces = crate::fonts::faces(cx).clone();
        let marks: std::collections::HashMap<SharedString, ui::Mark> = agents
            .iter()
            .map(|(a, _)| (SharedString::from(a.clone()), self.mark_of(a)))
            .collect();
        let desk = cx.entity();
        let texts = ProcessTreeTexts {
            headers: [
                crate::tr("Process"),
                "PID".into(),
                "CPU".into(),
                crate::tr("Memory"),
                crate::tr("Stop"),
            ],
            toggle: std::rc::Rc::new(|open, n| {
                if open {
                    crate::tr_with("Collapse %{name}", &[("name", &n)])
                } else {
                    crate::tr_with("Expand %{name}", &[("name", &n)])
                }
            }),
            stop: std::rc::Rc::new(|n| crate::tr_with("Stop %{name}", &[("name", &n)])),
        };
        let mut proc_tree = ProcessTree::new("diagnostics-procs-tree", tree)
            .render_mark(move |p| {
                p.kind
                    .as_ref()
                    .and_then(|k| marks.get(k))
                    .map(|m| ui::mark(&faces, m, 14.))
            })
            .texts(texts);
        if !self.edited_offline() {
            proc_tree = proc_tree.on_stop(move |pid, _, cx| {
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
            });
        }
        proc_tree
    }
}
