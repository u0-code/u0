//! Settings › About (`SetAbout.dc.html`): updates, u0 elsewhere,
//! files and logs, support and privacy, and open source licenses.

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use u0ui::components::{
    button::{Button, ButtonSize, ButtonVariant},
    code_block::CopyButton,
    data_table::{DataTable, DataTableColumn, DataTableRow, TableSize},
};

use super::srow::{SGroup, SRow, carbon_page_with_tail, whole_row};
use crate::{
    desk::{Desk, updates::Updating},
    fonts::Faces,
    hub::Host,
    settings::Settings,
    theme, ui,
    update::{self, Channel},
};

const LICENSES: [(&str, &str, &str); 17] = [
    (
        "gpui-fast (GPUI Fast, a fork of Zed's gpui)",
        "0.1.19",
        "Apache-2.0",
    ),
    ("gpui-kit (gpui-component)", "0.11.0", "Apache-2.0"),
    ("u0ui (Carbon on gpui-kit)", "0.3.17", "Apache-2.0"),
    ("agent-client-protocol", "5.6.0", "Apache-2.0"),
    ("rmcp", "3.11.0", "Apache-2.0"),
    ("vt100 (the terminal's screen)", "0.18.1", "MIT"),
    ("hayro (PDF)", "0.9.0", "Apache-2.0 OR MIT"),
    (
        "gpui-webview (Preview, in gpui-kit)",
        "0.11.0",
        "Apache-2.0",
    ),
    (
        "lb-wry (wry, the system web view)",
        "0.53.3",
        "Apache-2.0 OR MIT",
    ),
    ("nucleo-matcher", "0.3.1", "MPL-2.0"),
    ("ureq", "3.5.2", "MIT OR Apache-2.0"),
    ("tokio", "1.54.1", "MIT"),
    ("serde", "1.0.229", "MIT OR Apache-2.0"),
    ("IBM Plex Sans (in u0ui)", "3.005", "OFL-1.1"),
    ("IBM Plex Mono (in u0ui)", "2.004", "OFL-1.1"),
    ("Material Symbols Sharp", "0.3.0", "Apache-2.0"),
    ("Simple Icons (brand marks)", "16.37.0", "CC0-1.0"),
];

impl Desk {
    /// This build's version and commit, put on the clipboard: what to say
    /// in a bug.
    pub(crate) fn copy_version(cx: &mut gpui::App) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(update::this_build()));
    }

    /// Carbon `About` page (`SetAbout.dc.html`).
    pub(super) fn about_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let defaults = Settings::default();
        let home = self.home.clone();
        let logs = self.home.join("logs");
        let channel = match self.settings.channel {
            Channel::Stable => crate::tr("Stable"),
            Channel::Nightly => crate::tr("Nightly"),
        };
        let server_ver = self
            .machine(Host::HERE)
            .and_then(|m| m.version.clone())
            .unwrap_or_else(update::this_build);

        let desk_cmd = cx.entity();
        let desk_qr = cx.entity();
        let desk_welcome = cx.entity();
        let elsewhere_group = SGroup::new(
            crate::tr("Get u0 elsewhere"),
            vec![
                SRow::new("install-command", crate::tr("u0 command"))
                    .description(crate::tr(
                        "Puts u0 in ~/.local/bin. Then u0 <folder> opens a project; u0 serve, u0 status and u0 thread work too.",
                    ))
                    .button(
                        crate::tr("Install command"),
                        ButtonVariant::Tertiary,
                        move |_, cx| {
                            desk_cmd.update(cx, |this, _| this.install_command());
                        },
                    ),
                SRow::new("about-mobile-app", crate::tr("Mobile app"))
                    .description(crate::tr(
                        "iOS and Android. It pairs like a Mac: scan the one-time pairing QR from Devices. No account.",
                    ))
                    .button(
                        crate::tr("Show pairing QR"),
                        ButtonVariant::Tertiary,
                        move |window, cx| {
                            desk_qr.update(cx, |this, cx| {
                                this.pick_settings_tab(super::Tab::Devices, window, cx);
                            });
                        },
                    ),
                self.local_srow(
                    "welcomed",
                    crate::tr("Welcome page"),
                    crate::tr("Set up agents, your phone and projects again."),
                )
                .button(
                    crate::tr("Open welcome page"),
                    ButtonVariant::Tertiary,
                    move |window, cx| {
                        desk_welcome.update(cx, |this, cx| {
                            this.palette.open = false;
                            this.set_settings_host(crate::hub::Host::HERE);
                            this.onboarding.show_pair = false;
                            this.onboarding.picked_folders.clear();
                            this.onboarding.excluded_folders.clear();
                            this.onboarding.reopened = true;
                            this.call(
                                crate::hub::Host::HERE,
                                crate::proto::Call::Share(crate::share::Share::Look),
                            );
                            this.close_settings(window, cx);
                        });
                    },
                ),
            ],
        )
        .description(crate::tr(
            "The command line, your phone and the welcome tour.",
        ));

        let files_group = SGroup::new(
            crate::tr("Files and logs"),
            vec![
                SRow::new("show-home", crate::tr("Where u0 keeps its files"))
                    .description(Desk::shown(&self.home))
                    .button(crate::tr("Show"), ButtonVariant::Tertiary, move |_, cx| {
                        cx.open_with_system(&home);
                    }),
                SRow::new("show-logs", crate::tr("u0's log"))
                    .description(crate::tr(
                        "A file a day in logs/, kept as long as Keep logs says: what to send with a bug.",
                    ))
                    .button(crate::tr("Show"), ButtonVariant::Tertiary, move |_, cx| {
                        cx.open_with_system(&logs);
                    }),
                self.global_select_srow(
                    "log_days",
                    "Keep logs",
                    "The days of log kept; older files go as u0 starts.",
                    [("3 days", 3), ("14 days", 14), ("30 days", 30)],
                    self.settings.log_days,
                    defaults.log_days,
                    |s, v| s.log_days = v,
                    false,
                    cx,
                ),
            ],
        )
        .description(crate::tr("What u0 keeps on This Mac, and its log."));

        let telemetry_level = self
            .settings
            .telemetry
            .unwrap_or(self.pages.telemetry_level);
        let desk_issue = cx.entity();
        let desk_tele = cx.entity();
        let desk_privacy = cx.entity();
        let support_group = SGroup::new(
            crate::tr("Support and privacy"),
            vec![
                SRow::new("about-report-issue", crate::tr("Report a problem"))
                    .description(crate::tr(
                        "Open an issue on GitHub and attach the recent log from Files and logs.",
                    ))
                    .button(
                        crate::tr("Report an issue…"),
                        ButtonVariant::Tertiary,
                        move |_, cx| {
                            desk_issue.update(cx, |this, cx| {
                                this.browse("https://github.com/u0-code/u0/issues/new", cx);
                            });
                        },
                    ),
                SRow::new("about-telemetry", crate::tr("Product usage data"))
                    .description(crate::tr(
                        "How much u0 tells the people who make it, the exact batch it sends and its install id.",
                    ))
                    .control(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                ui::text(faces, crate::tr(telemetry_level.name()))
                                    .text_size(px(crate::style::BODY))
                                    .text_color(theme::text2()),
                            )
                            .child(
                                Button::new("about-open-telemetry", crate::tr("Settings › Telemetry"))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .on_click(move |_, window, cx| {
                                        desk_tele.update(cx, |this, cx| {
                                            this.pick_settings_tab(
                                                super::Tab::Telemetry,
                                                window,
                                                cx,
                                            );
                                        });
                                    }),
                            ),
                    ),
                SRow::new("about-privacy-policy", crate::tr("Privacy policy"))
                    .button(crate::tr("Open"), ButtonVariant::Tertiary, move |_, cx| {
                        desk_privacy.update(cx, |this, cx| {
                            this.browse(
                                "https://github.com/u0-code/u0/blob/main/website/docs/privacy-security.md",
                                cx,
                            );
                        });
                    }),
            ],
        )
        .description(crate::tr(
            "Reporting problems, and what u0 tells the people who make it.",
        ));

        let q = query.trim().to_lowercase();
        let show_licenses = q.is_empty()
            || "open source licenses third-party software package version license".contains(&q)
            || crate::tr("Open source licenses")
                .to_lowercase()
                .contains(&q)
            || LICENSES
                .iter()
                .any(|(n, _, l)| n.to_lowercase().contains(&q) || l.to_lowercase().contains(&q));
        let licenses_tail = show_licenses
            .then(|| {
                let table = DataTable::new("about-licenses-table")
                    .size(TableSize::Sm)
                    .page_size(5)
                    .search(false)
                    .columns(vec![
                        DataTableColumn::new("name", crate::tr("Package")),
                        DataTableColumn::new("version", crate::tr("Version")).align_end(),
                        DataTableColumn::new("license", crate::tr("License")),
                    ])
                    .rows(
                        LICENSES
                            .iter()
                            .enumerate()
                            .map(|(ix, (name, ver, lic))| {
                                DataTableRow::new(SharedString::from(ix.to_string()))
                                    .cell("name", *name)
                                    .cell("version", *ver)
                                    .cell("license", *lic)
                            })
                            .collect(),
                    );
                SGroup::of(
                    crate::tr("Open source licenses"),
                    vec![whole_row("about-licenses-row", "licenses packages", table)],
                )
                .description(crate::tr("Third-party software in this build."))
                .into_section("")
            })
            .flatten();

        let groups = vec![
            self.updates_group(cx),
            elsewhere_group,
            files_group,
            support_group,
        ];
        carbon_page_with_tail(
            self.page_id("settings-about"),
            super::Tab::About.title(),
            crate::tr_with(
                "%{build} · %{channel} · server %{server} on This Mac · Apache-2.0",
                &[
                    ("build", &update::this_build()),
                    ("channel", &channel),
                    ("server", &server_ver),
                ],
            ),
            self.carbon_settings_banner(super::Tab::About, cx),
            groups,
            licenses_tail,
            query,
            faces,
        )
    }

    /// The Updates group (`SetAbout.dc.html`): Version, Release notes,
    /// Update track, Agent CLIs on This Mac, and `check_agents`.
    pub(super) fn updates_group(&self, cx: &mut Context<Self>) -> SGroup {
        let build = update::this_build();
        let said = match &self.updates.now {
            Updating::Idle => crate::tr_with("This is %{build}.", &[("build", &build)]),
            Updating::Checking => crate::tr("Looking on GitHub…"),
            Updating::Newest => {
                crate::tr_with("This is %{build}. It is the newest.", &[("build", &build)])
            }
            Updating::Found(found) => crate::tr_with(
                "u0 %{version} is out. This is %{build}.",
                &[("version", &found.name), ("build", &build)],
            ),
            Updating::Installing(what) => format!("{what}…").into(),
            Updating::Ready => crate::tr("The update is in place: u0 runs it once opened again."),
            Updating::Failed(why) => crate::tr_with("Couldn't look: %{why}", &[("why", why)]),
        };
        let mut rows: Vec<(SharedString, AnyElement)> = vec![
            SRow::new("updates-version", crate::tr("Version"))
                .description(said)
                .control(self.update_button(cx))
                .into_search_row(),
        ];
        if let Updating::Found(found) = &self.updates.now
            && !found.notes.trim().is_empty()
        {
            let notes = ui::fit(found.notes.trim(), 600);
            rows.push(whole_row(
                "updates-notes",
                "",
                ui::text(crate::fonts::faces(cx), notes)
                    .text_size(px(crate::style::CAPTION))
                    .line_height(px(18.))
                    .text_color(theme::text2()),
            ));
        }
        let defaults = Settings::default();
        rows.push(
            self.global_segmented_srow(
                "channel",
                "Update track",
                "Nightly gets each build of main.",
                [("Stable", Channel::Stable), ("Nightly", Channel::Nightly)],
                self.settings.channel,
                defaults.channel,
                |s, v| s.channel = v,
                false,
                cx,
            )
            .into_search_row(),
        );
        let enabled_names: Vec<String> = self
            .settings
            .enabled
            .iter()
            .map(|id| self.name_of(id))
            .collect();
        let cli_desc = if enabled_names.is_empty() {
            crate::tr("No agent CLIs switched on yet.")
        } else {
            crate::tr_with(
                "%{agents}. Other Macs update from Devices.",
                &[("agents", &enabled_names.join(", "))],
            )
        };
        let desk_agents = cx.entity();
        rows.push(
            SRow::new("updates-agent-clis", crate::tr("Agent CLIs on This Mac"))
                .description(cli_desc)
                .button(
                    crate::tr("Open Agents"),
                    ButtonVariant::Ghost,
                    move |window, cx| {
                        desk_agents.update(cx, |this, cx| {
                            this.pick_settings_tab(super::Tab::Agents, window, cx);
                        });
                    },
                )
                .into_search_row(),
        );
        rows.push(
            self.global_switch_srow(
                "check_agents",
                "Check for agent CLI updates",
                "Look for new versions each day.",
                self.settings.check_agents,
                defaults.check_agents,
                |s, v| s.check_agents = v,
                cx,
            )
            .into_search_row(),
        );
        SGroup::of(crate::tr("Updates"), rows)
            .description(crate::tr("How This Mac gets new versions of u0."))
    }

    /// What can be done about an update now: copy, release notes, look,
    /// install, restart.
    fn update_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = match &self.updates.now {
            Updating::Idle | Updating::Newest => Some(("Check now", ButtonVariant::Tertiary)),
            Updating::Found(_) => Some(("Install", ButtonVariant::Primary)),
            Updating::Ready => Some(("Restart", ButtonVariant::Primary)),
            Updating::Failed(_) => Some(("Try again", ButtonVariant::Tertiary)),
            Updating::Checking | Updating::Installing(_) => None,
        };
        let desk_notes = cx.entity();
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                CopyButton::new("copy-version", update::this_build())
                    .size(32.)
                    .quiet(true)
                    .label(crate::tr("Copy the version"))
                    .feedback(crate::tr("Copied")),
            )
            .child(
                Button::new("update-release-notes", crate::tr("Release notes"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, _, cx| {
                        desk_notes.update(cx, |this, cx| {
                            this.browse("https://github.com/u0-code/u0/releases", cx);
                        });
                    }),
            )
            .children(button.map(|(label, variant)| {
                Button::new("update", crate::tr(label))
                    .variant(variant)
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, window, cx| match this.updates.now {
                        Updating::Found(_) => this.install_update(cx),
                        Updating::Ready => this.reopen(window, cx),
                        _ => {
                            this.check_update(true);
                            cx.notify();
                        }
                    }))
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::LICENSES;

    #[test]
    fn licenses_table_matches_cargo_lock_versions() {
        let lock = include_str!("../../../../Cargo.lock");
        let crate_of = |label: &str| -> Option<&'static str> {
            match label {
                "gpui-fast (GPUI Fast, a fork of Zed's gpui)" => Some("gpui-fast"),
                "gpui-kit (gpui-component)" => Some("gpui-kit"),
                "u0ui (Carbon on gpui-kit)" => Some("u0ui"),
                "agent-client-protocol" => Some("agent-client-protocol"),
                "rmcp" => Some("rmcp"),
                "vt100 (the terminal's screen)" => Some("vt100"),
                "hayro (PDF)" => Some("hayro"),
                "gpui-webview (Preview, in gpui-kit)" => Some("gpui-webview"),
                "lb-wry (wry, the system web view)" => Some("lb-wry"),
                "nucleo-matcher" => Some("nucleo-matcher"),
                "ureq" => Some("ureq"),
                "tokio" => Some("tokio"),
                "serde" => Some("serde"),
                "Material Symbols Sharp" => Some("gpui-material-symbols"),
                _ => None,
            }
        };
        for &(label, version, _) in &LICENSES {
            let Some(pkg) = crate_of(label) else {
                continue;
            };
            let needle = format!("name = \"{pkg}\"\nversion = \"{version}\"");
            assert!(
                lock.contains(&needle),
                "LICENSES entry `{label}` ({version}) does not match Cargo.lock for `{pkg}`"
            );
        }
    }
}
