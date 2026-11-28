//! Settings › Diagnostics, as t3code's: the processes u0 runs, as a
//! tree (agents, what they started, your terminals) with their CPU and
//! memory and this Mac's load, each stopped from here; and the warnings
//! and errors in u0's log.

use gpui::component::{
    list::ListItem,
    tree::{TreeItem, tree},
};
use gpui::{AnyElement, App, Context, IntoElement, SharedString, div, prelude::*, px};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{
    desk::Desk,
    diagnostics::Proc,
    fonts::Faces,
    theme,
    ui::{self, Weight},
};

/// How high a process's row is in the tree.
const ROW: f32 = 44.;

/// The processes, in a tree's order (each with its depth), as gpui-kit's
/// tree takes them: each under the one before it that is less deep.
pub(crate) fn process_tree(procs: &[Proc]) -> Vec<TreeItem> {
    fn under(procs: &[Proc], at: &mut usize, depth: usize) -> Vec<TreeItem> {
        let mut out = Vec::new();
        while let Some(p) = procs.get(*at).filter(|p| p.depth == depth) {
            *at += 1;
            let children = under(procs, at, depth + 1);
            out.push(
                TreeItem::new(p.pid.to_string(), p.name.clone())
                    .children(children)
                    .expanded(true),
            );
        }
        out
    }
    let first = procs.first().map_or(1, |p| p.depth);
    under(procs, &mut 0, first)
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
                self.processes(faces, cx),
            )
        };
        let log: Vec<(SharedString, AnyElement)> = if self.pages.troubles.is_empty() {
            vec![SRow::new("log-empty", crate::tr("Nothing went wrong lately.")).into_search_row()]
        } else {
            (self.pages.troubles.iter())
                .enumerate()
                .map(|(n, entry)| {
                    let color = if entry.level == "error" {
                        theme::coral()
                    } else {
                        theme::text2()
                    };
                    let text = format!(
                        "{} {} {}: {}{}",
                        entry.time,
                        entry.level.to_uppercase(),
                        entry.source,
                        shortened(&entry.message),
                        if entry.count > 1 {
                            format!(" (×{})", entry.count)
                        } else {
                            String::new()
                        }
                    );
                    whole_row(
                        SharedString::from(format!("log-row-{n}")),
                        "log errors",
                        ui::fine_mono_said(faces, ("log-trouble", n), text).text_color(color),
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
            self.storage(faces, cx),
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

    /// u0's processes as gpui-kit's tree: each with its CPU and memory,
    /// an agent let go and any other stopped.
    fn processes(&self, faces: &Faces, cx: &mut Context<Self>) -> impl IntoElement {
        let desk = cx.entity();
        let faces = faces.clone();
        let rows = self.pages.processes.1.procs.len();
        div().w_full().h(px(ROW * rows as f32)).child(tree(
            &self.pages.process_tree,
            move |ix, entry, _, _, cx: &mut App| {
                let pid: u32 = entry.item().id.parse().unwrap_or_default();
                let (agents, processes) = &desk.read(cx).pages.processes;
                let p = processes.procs.iter().find(|p| p.pid == pid).cloned();
                // The tree's root is the server itself, on whichever machine:
                // u0 is not stopped from its own page.
                let ours = p.as_ref().is_some_and(|p| p.depth == 0);
                let agent = (agents.iter())
                    .find(|(_, id)| *id == pid)
                    .map(|(a, _)| a.clone());
                let name = match &agent {
                    Some(a) => desk.read(cx).name_of(a),
                    None => entry.item().label.to_string(),
                };
                let about = p.map_or_else(SharedString::default, |p| {
                    crate::tr_with(
                        "%{pid} · %{cpu}% CPU · %{memory}",
                        &[
                            ("pid", &pid),
                            ("cpu", &format!("{:.1}", p.cpu)),
                            ("memory", &crate::tidy::shown(p.kb * 1024)),
                        ],
                    )
                });
                let stop = desk.clone();
                let control = match agent {
                    _ if ours => None,
                    Some(id) => Some(
                        super::srow::button(
                            SharedString::from(format!("let-go-{ix}")),
                            crate::tr("Let it go"),
                            Weight::Secondary,
                        )
                        .on_click(move |_, _, cx| {
                            stop.update(cx, |this, cx| {
                                this.let_go(this.pages.on, &id);
                                this.weigh_agents(this.pages.on);
                                cx.notify();
                            });
                        }),
                    ),
                    None => Some(
                        super::srow::button(
                            SharedString::from(format!("stop-{ix}")),
                            crate::tr("Stop"),
                            Weight::Secondary,
                        )
                        .variant(u0ui::components::button::ButtonVariant::DangerGhost)
                        .on_click(move |_, _, cx| {
                            let d = stop.read(cx);
                            d.stop_process(d.pages.on, pid);
                        }),
                    ),
                };
                ListItem::new(ix)
                    .h(px(ROW))
                    .pl(px(4. + 18. * entry.depth() as f32))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(ui::described(&faces, name, Some(about)).flex_1())
                            .children(control),
                    )
            },
        ))
    }
}
