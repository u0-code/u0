//! `Settings › Threads` (`SetThreads.dc.html`): defaults and lifecycle for
//! threads on the chosen machine, with project-scoped overrides via `ScopeHeader`.

use std::path::PathBuf;

use gpui::{
    AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, px,
};
use u0ui::{
    components::{
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        form::FieldSize,
        input::Input as CarbonInput,
    },
    theme::LayerLevel,
};

use super::{
    Tab,
    srow::{SGroup, SRow, carbon_page, whole_row},
};
use crate::{
    desk::{Desk, Place},
    fonts::Faces,
    settings::Settings,
};

impl Desk {
    /// Carbon `Threads` page (`SetThreads.dc.html`).
    pub(super) fn threads_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scope = self.pages.scope.clone();
        let scoped = scope.is_some();
        let effective = scope
            .as_ref()
            .map_or_else(|| self.edited().clone(), |p| self.edited().of(p));
        let global = self.edited();
        let defaults = Settings::default();

        // ── 1. New threads summary & push confirmation ────────────────────
        let agent_label = global.default_agent.as_deref().map_or_else(
            || crate::tr("The thread on screen").to_string(),
            |id| self.name_of(id),
        );
        let work_where = crate::tr(if global.worktree {
            "New worktree"
        } else {
            "Local folder"
        });
        let desk_new_threads = cx.entity();
        let new_threads = SGroup::new(
            crate::tr("New threads"),
            vec![
                SRow::new("threads-new-summary", crate::tr("A new thread begins with"))
                    .description(format!("{agent_label} · {work_where}"))
                    .button(
                        crate::tr("Change in New threads"),
                        ButtonVariant::Ghost,
                        move |window, cx| {
                            desk_new_threads.update(cx, |this, cx| {
                                this.pick_settings_tab(Tab::NewThreads, window, cx);
                            });
                        },
                    ),
                self.machine_switch(
                    "ask_before_push",
                    "Ask before git push",
                    "Pause and ask before an agent pushes commits to a remote.",
                    |s| s.ask_before_push,
                    |s, v| s.ask_before_push = v,
                    cx,
                )
                .policy_key("ask_before_push")
                .disabled(scoped),
            ],
        );

        // ── 2. Replies and titles ─────────────────────────────────────────
        let edited_writer = &self.edited().writer;
        let writer_name = edited_writer.agent.as_deref().map_or_else(
            || crate::tr("The thread's own agent").to_string(),
            |id| self.name_of(id),
        );
        let titles_note: SharedString = if edited_writer.titles.trim().is_empty() {
            crate::tr("None set — u0's default title instructions are used.")
        } else {
            edited_writer.titles.trim().to_owned().into()
        };
        let desk_writer = cx.entity();
        let desk_titles = cx.entity();
        let replies = SGroup::new(
            crate::tr("Replies and titles"),
            vec![
                self.machine_switch(
                    "streaming",
                    "Response streaming",
                    "Stream agent replies as they arrive instead of waiting for completion.",
                    |s| s.streaming,
                    |s, v| s.streaming = v,
                    cx,
                )
                .disabled(scoped),
                SRow::new("threads-writer", crate::tr("Writer"))
                    .description(writer_name)
                    .button(
                        crate::tr("Change in Writing"),
                        ButtonVariant::Ghost,
                        move |window, cx| {
                            desk_writer.update(cx, |this, cx| {
                                this.pick_settings_tab(Tab::Writing, window, cx);
                            });
                        },
                    ),
                SRow::new(
                    "threads-title-prompt",
                    crate::tr("Your instructions for titles"),
                )
                .description(titles_note)
                .button(
                    crate::tr("Change in Writing"),
                    ButtonVariant::Ghost,
                    move |window, cx| {
                        desk_titles.update(cx, |this, cx| {
                            this.pick_settings_tab(Tab::Writing, window, cx);
                        });
                    },
                ),
            ],
        );

        // ── 3. Settling and archiving ─────────────────────────────────────
        let settle_on = effective.settle_days.is_some();
        let settle_days_val = effective.settle_days.unwrap_or(7);
        let settle_global_days = global.settle_days;
        let settle_overridden = scoped && effective.settle_days != settle_global_days;
        let scope_name = scope
            .as_ref()
            .map(|p| SharedString::from(self.project_name(&Place::new(self.pages.on, p.clone()))));
        let global_settle_label: SharedString = match settle_global_days {
            Some(d) => crate::tr_with("%{n} days", &[("n", &d)]),
            None => crate::tr("Off"),
        };

        let (d1, d2, d3, d4) = (cx.entity(), cx.entity(), cx.entity(), cx.entity());
        let (sc1, sc2) = (scope.clone(), scope.clone());
        let auto_settle_row = self
            .srow(
                "auto_settle",
                crate::tr("Auto-settle inactive threads"),
                crate::tr(
                    "Move idle threads to Settled in the sidebar; anything said brings them back.",
                ),
            )
            .policy_key("settle_days")
            .project_override(
                settle_overridden,
                scope_name.clone(),
                global_settle_label.clone(),
                move |_, cx| {
                    d1.update(cx, |this, cx| {
                        if let Some(p) = this.pages.scope.clone() {
                            this.edited_mut()
                                .hold(&p, |s| s.settle_days = settle_global_days);
                            this.save_edited();
                            this.settings_took(cx);
                        }
                        cx.notify();
                    });
                },
            )
            .modified(
                !scoped && global.settle_days != defaults.settle_days,
                move |_, cx| {
                    d2.update(cx, |this, cx| {
                        this.edited_mut().settle_days = defaults.settle_days;
                        this.save_edited();
                        this.settings_took(cx);
                        cx.notify();
                    });
                },
            )
            .switch(settle_on, move |on, _, cx| {
                let next = if on {
                    Some(settle_days_val.max(1))
                } else {
                    None
                };
                d3.update(cx, |this, cx| {
                    match &sc1 {
                        Some(p) => this.edited_mut().hold(p, |s| s.settle_days = next),
                        None => this.edited_mut().settle_days = next,
                    }
                    this.save_edited();
                    this.settings_took(cx);
                    cx.notify();
                });
            });

        let mut settle_days_row = self
            .srow(
                "settle_days",
                crate::tr("Auto-settle days"),
                crate::tr("Days without activity before a thread settles."),
            )
            .disabled(self.edited_offline() || !settle_on);
        let settle_days_locked = settle_days_row.is_locked();
        settle_days_row = settle_days_row.control(
            u0ui::u0::primitives::Stepper::new("settle-days-stepper")
                .value(f64::from(settle_days_val))
                .min(1.)
                .max(90.)
                .step(1.)
                .unit(crate::tr("days"))
                .level(LayerLevel::Two)
                .disabled(settle_days_locked)
                .on_value_change(move |v, _, cx| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped positive stepper range 1..=90 fits u32"
                    )]
                    let days = (v.round().clamp(1., 90.)) as u32;
                    d4.update(cx, |this, cx| {
                        match &sc2 {
                            Some(p) => {
                                this.edited_mut().hold(p, |s| s.settle_days = Some(days));
                            }
                            None => this.edited_mut().settle_days = Some(days),
                        }
                        this.save_edited();
                        this.settings_took(cx);
                        cx.notify();
                    });
                }),
        );

        let archive_on = global.archive_after.is_some();
        let archive_days_val = global.archive_after.unwrap_or(30);
        let (a1, a2, a3) = (cx.entity(), cx.entity(), cx.entity());
        let auto_archive_row = self
            .srow(
                "auto_archive",
                crate::tr("Auto-archive settled threads"),
                crate::tr(
                    "Remove settled threads from the sidebar automatically; restore anytime from Archive.",
                ),
            )
            .policy_key("archive_after")
            .disabled(self.edited_offline() || scoped)
            .modified(
                !scoped && global.archive_after != defaults.archive_after,
                move |_, cx| {
                    a1.update(cx, |this, cx| {
                        this.edited_mut().archive_after = defaults.archive_after;
                        this.save_edited();
                        cx.notify();
                    });
                },
            )
            .switch(archive_on, move |on, _, cx| {
                let next = if on {
                    Some(archive_days_val.max(1))
                } else {
                    None
                };
                a2.update(cx, |this, cx| {
                    this.edited_mut().archive_after = next;
                    this.save_edited();
                    cx.notify();
                });
            });

        let mut archive_days_row = self
            .srow(
                "archive_after",
                crate::tr("Archive after settling"),
                crate::tr("Days after settling before archiving."),
            )
            .disabled(self.edited_offline() || scoped || !archive_on);
        let archive_days_locked = archive_days_row.is_locked();
        archive_days_row = archive_days_row.control(
            u0ui::u0::primitives::Stepper::new("archive-after-stepper")
                .value(f64::from(archive_days_val))
                .min(1.)
                .max(365.)
                .step(1.)
                .unit(crate::tr("days"))
                .level(LayerLevel::Two)
                .disabled(archive_days_locked)
                .on_value_change(move |v, _, cx| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped positive stepper range 1..=365 fits u32"
                    )]
                    let days = (v.round().clamp(1., 365.)) as u32;
                    a3.update(cx, |this, cx| {
                        this.edited_mut().archive_after = Some(days);
                        this.save_edited();
                        cx.notify();
                    });
                }),
        );

        let settle_hook_cmd = scope
            .as_ref()
            .or_else(|| global.folders.first())
            .and_then(|dir| {
                self.held
                    .get(&crate::desk::Place::new(self.pages.on, dir.clone()))?
                    .scripts
                    .iter()
                    .find(|s| s.settle || s.stop)
                    .map(|s| s.command.clone())
            });
        let desk_proj = cx.entity();
        let settle_hook_row = SRow::new("threads-settle-hook", crate::tr("Settle hook"))
            .description(
                settle_hook_cmd
                    .unwrap_or_else(|| crate::tr("None configured in u0.json.").to_string()),
            )
            .button(
                crate::tr("Edit in Projects"),
                ButtonVariant::Ghost,
                move |window, cx| {
                    desk_proj.update(cx, |this, cx| {
                        this.pick_settings_tab(Tab::Projects, window, cx);
                    });
                },
            );

        let settling = SGroup::new(
            crate::tr("Settling and archiving"),
            vec![
                auto_settle_row,
                settle_days_row,
                self.machine_switch(
                    "settle_merged",
                    "Settle when PR merges or closes",
                    "Mark the thread settled once its pull request closes or merges.",
                    |s| s.settle_merged,
                    |s, v| s.settle_merged = v,
                    cx,
                )
                .disabled(scoped),
                self.machine_switch(
                    "keep_with_pr",
                    "Keep threads with an open PR",
                    "Never auto-settle a thread while its pull request stays open.",
                    |s| s.keep_with_pr,
                    |s, v| s.keep_with_pr = v,
                    cx,
                )
                .disabled(scoped),
                settle_hook_row,
                auto_archive_row,
                archive_days_row,
            ],
        )
        .description(crate::tr(
            "Settled is done for now; archived is out of the sidebar.",
        ));

        // ── 4. Pausing and limits ─────────────────────────────────────────
        let def_snoozes = Settings::default().snoozes;
        let changed_snoozes = self.settings.snoozes != def_snoozes;
        let desk_reset = cx.entity();
        let desk_snooze_tog = cx.entity();
        let snooze_open = self.pages.threads_snooze_open;
        let snooze_preview = self.settings.snoozes.join(", ");
        let mut snooze_row = self
            .local_srow(
                "snoozes",
                crate::tr("Snooze options"),
                crate::tr_with("Presets: %{list}", &[("list", &snooze_preview)]),
            )
            .disabled(scoped)
            .modified(changed_snoozes, move |window, cx| {
                let joined = def_snoozes.join(", ");
                desk_reset.update(cx, |this, cx| {
                    this.settings.snoozes.clone_from(&def_snoozes);
                    this.pages
                        .snoozes
                        .update(cx, |i, cx| i.set_value(joined, window, cx));
                    this.save_settings();
                    cx.notify();
                });
            });
        let snooze_locked = snooze_row.is_locked();
        let snooze_control = if snooze_open && !snooze_locked {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div().w(px(200.)).child(
                        CarbonInput::new("threads-snoozes-input", &self.pages.snoozes)
                            .layer(LayerLevel::Two)
                            .size(FieldSize::Sm)
                            .disabled(snooze_locked),
                    ),
                )
                .child(
                    CarbonButton::new("threads-snoozes-done", crate::tr("Done"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .disabled(snooze_locked)
                        .on_click(move |_, _, cx| {
                            desk_snooze_tog.update(cx, |this, cx| {
                                this.pages.threads_snooze_open = false;
                                cx.notify();
                            });
                        }),
                )
                .into_any_element()
        } else {
            CarbonButton::new("threads-snoozes-edit", crate::tr("Edit presets"))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .disabled(snooze_locked)
                .on_click(move |_, _, cx| {
                    desk_snooze_tog.update(cx, |this, cx| {
                        this.pages.threads_snooze_open = true;
                        cx.notify();
                    });
                })
                .into_any_element()
        };
        snooze_row = snooze_row.control(snooze_control);

        let resume_overridden = scoped && effective.resume_at_reset != global.resume_at_reset;
        let (r1, r2, r3) = (cx.entity(), cx.entity(), cx.entity());
        let sc_resume = scope.clone();
        let resume_row = self
            .srow(
                "resume_at_reset",
                crate::tr("Resume when limits reset"),
                crate::tr(
                    "Automatically continue a turn stopped by a usage limit once the limit resets.",
                ),
            )
            .project_override(
                resume_overridden,
                scope_name,
                crate::tr(if global.resume_at_reset { "On" } else { "Off" }),
                move |_, cx| {
                    r1.update(cx, |this, cx| {
                        if let Some(p) = this.pages.scope.clone() {
                            let global_v = this.edited().resume_at_reset;
                            this.edited_mut().hold(&p, |s| s.resume_at_reset = global_v);
                            this.save_edited();
                            this.settings_took(cx);
                        }
                        cx.notify();
                    });
                },
            )
            .modified(
                !scoped && global.resume_at_reset != defaults.resume_at_reset,
                move |_, cx| {
                    r2.update(cx, |this, cx| {
                        this.edited_mut().resume_at_reset = defaults.resume_at_reset;
                        this.save_edited();
                        this.settings_took(cx);
                        cx.notify();
                    });
                },
            )
            .switch(effective.resume_at_reset, move |on, _, cx| {
                r3.update(cx, |this, cx| {
                    match &sc_resume {
                        Some(p) => this.edited_mut().hold(p, |s| s.resume_at_reset = on),
                        None => this.edited_mut().resume_at_reset = on,
                    }
                    this.save_edited();
                    this.settings_took(cx);
                    cx.notify();
                });
            });

        let limits = SGroup::new(
            crate::tr("Pausing and limits"),
            vec![
                snooze_row,
                self.machine_switch(
                    "snooze_until_reset",
                    "Snooze until limits reset",
                    "Offer a one-click snooze until the agent's limit reset time.",
                    |s| s.snooze_until_reset,
                    |s, v| s.snooze_until_reset = v,
                    cx,
                )
                .disabled(scoped),
                resume_row,
            ],
        );

        // ── 5. Project overrides summary ──────────────────────────────────
        let override_rows = self.thread_override_rows(cx);
        let overrides = SGroup::of(crate::tr("Project overrides"), override_rows);

        carbon_page(
            self.page_id("settings-threads"),
            Tab::Threads.title(),
            crate::tr("When threads settle, archive and pause. A project can hold its own."),
            Some(
                self.scoped_banners(Tab::Threads, faces, cx)
                    .into_any_element(),
            ),
            vec![new_threads, replies, settling, limits, overrides],
            query,
            faces,
        )
    }

    fn thread_override_rows(&self, cx: &mut Context<Self>) -> Vec<(SharedString, AnyElement)> {
        let keys = ["settle_days", "resume_at_reset"];
        let mut out: Vec<(SharedString, AnyElement)> = Vec::new();
        for (ix, folder) in self.edited().folders.iter().enumerate() {
            let Some(prefs) = self.edited().prefs.get(folder) else {
                continue;
            };
            let matched: Vec<&str> = prefs
                .over
                .keys()
                .filter(|k| keys.contains(&k.as_str()))
                .map(String::as_str)
                .collect();
            if matched.is_empty() {
                continue;
            }
            let name = self.project_name(&Place::new(self.pages.on, folder.clone()));
            let summary = matched.join(" · ");
            let (f_show, f_reset): (PathBuf, PathBuf) = (folder.clone(), folder.clone());
            let (d_show, d_reset) = (cx.entity(), cx.entity());
            out.push(
                SRow::new(SharedString::from(format!("threads-over-{ix}")), name)
                    .description(summary)
                    .control(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!("threads-over-show-{ix}")),
                                    crate::tr("Show"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, _, cx| {
                                    let p = f_show.clone();
                                    d_show.update(cx, |this, cx| {
                                        this.pages.scope = Some(p);
                                        cx.notify();
                                    });
                                }),
                            )
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!("threads-over-reset-{ix}")),
                                    crate::tr("Reset"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .disabled(
                                    self.edited_offline()
                                        || self.edited_unreadable()
                                        || crate::policy::current().is_err()
                                        || crate::policy::locked("prefs").is_some(),
                                )
                                .on_click(move |_, _, cx| {
                                    let p = f_reset.clone();
                                    d_reset.update(cx, |this, cx| {
                                        if let Some(prefs) = this.edited_mut().prefs.get_mut(&p) {
                                            for k in keys {
                                                prefs.over.remove(k);
                                            }
                                        }
                                        this.save_edited();
                                        this.settings_took(cx);
                                        cx.notify();
                                    });
                                }),
                            ),
                    )
                    .into_search_row(),
            );
        }
        if out.is_empty() {
            out.push(whole_row(
                "threads-overrides-empty",
                "overrides",
                SRow::new(
                    "threads-overrides-none",
                    crate::tr("No project overrides thread settings"),
                )
                .description(crate::tr(
                    "Pick a project above to give it its own settling or limit rules.",
                )),
            ));
        }
        out
    }
}
