//! Settings › Diagnostics, as t3code's: the processes u0 runs, as a
//! tree (agents, what they started, your terminals) with their CPU and
//! memory and this Mac's load, each stopped from here; and the warnings
//! and errors in u0's log.

use gpui::component::{
    list::ListItem,
    tree::{TreeItem, tree},
};
use gpui::{App, Context, IntoElement, SharedString, WeakEntity, div, prelude::*, px};

use super::srow::{Group, Item, group, item, whole};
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
    pub(super) fn diagnostics(&self, w: &WeakEntity<Desk>) -> Vec<Group> {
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
        let words = &["processes", "diagnostics", "cpu", "memory"];
        let shown = if processes.procs.is_empty() {
            item(
                w,
                crate::tr("Processes"),
                crate::tr("u0 runs nothing else now."),
                |_, _, _| div().into_any_element(),
            )
        } else {
            whole(w, words, |d, faces, cx| {
                d.processes(faces, cx).into_any_element()
            })
        };
        let log: Vec<Item> = if self.pages.troubles.is_empty() {
            vec![item(
                w,
                crate::tr("Nothing went wrong lately."),
                "",
                |_, _, _| div().into_any_element(),
            )]
        } else {
            (self.pages.troubles.iter().cloned())
                .enumerate()
                .map(|(n, entry)| {
                    whole(w, &["log", "errors"], move |_, faces, _| {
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
                        ui::fine_mono_said(faces, ("log-trouble", n), text)
                            .text_color(color)
                            .into_any_element()
                    })
                })
                .collect()
        };
        vec![
            group(
                crate::tr("u0"),
                vec![
                    item(
                        w,
                        crate::tr("This build"),
                        crate::update::this_build(),
                        |_, _, _| {
                            super::srow::button(
                                "diagnostics-version",
                                crate::tr("Copy"),
                                Weight::Secondary,
                            )
                            .on_click(|_, _, cx| Desk::copy_version(cx))
                            .into_any_element()
                        },
                    ),
                    item(w, crate::tr("This Mac"), mac, |_, _, cx| {
                        super::srow::button(
                            "diagnostics-read",
                            crate::tr("Read again"),
                            Weight::Secondary,
                        )
                        .on_click(cx.listener(|this, _, _, _| this.diagnose(this.pages.on)))
                        .into_any_element()
                    }),
                ],
            ),
            group(crate::tr("Power"), vec![self.service(w)]),
            group(crate::tr("Processes"), vec![shown]),
            self.storage(w),
            group(crate::tr("Warnings and errors in the log"), log),
        ]
    }

    /// Whether u0 runs as a launchd agent from login (`u0 service`), so
    /// its threads, tasks and devices go on with the window closed.
    fn service(&self, w: &WeakEntity<Desk>) -> Item {
        let on = self.pages.shared.as_ref().map(|s| s.service);
        item(
            w,
            crate::tr("Background service"),
            crate::tr("Runs u0 from login, so work goes on with the window closed."),
            move |_, _, cx| {
                super::srow::flip(
                    "service",
                    crate::tr("Background service"),
                    on == Some(true),
                    cx,
                    move |this, _, _| {
                        this.call(
                            this.pages.on,
                            crate::proto::Call::Share(crate::share::Share::Service(
                                on != Some(true),
                            )),
                        );
                    },
                )
                .disabled(on.is_none())
                .into_any_element()
            },
        )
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
