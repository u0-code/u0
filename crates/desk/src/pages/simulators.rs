//! `Settings › Simulators & devices` (`SetDevices.dc.html`): access policy
//! (`Ask | Always allow | Off`), `Stepper` concurrency limit, `Device sources`
//! (`EnvironmentRow`), and `Device tool updates` (`DataTable` with `Call::InstallAxe`).

use gpui::{
    AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, px,
};
use u0ui::{
    components::{
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        data_table::{DataTable, DataTableColumn, DataTableRow, TableSize},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::{
        ConnectionStatus, MachineKind,
        workspace::{EnvironmentRow, EnvironmentRowTexts},
    },
    theme::LayerLevel,
    tokens::ColorRole,
    u0::primitives::Stepper,
};

use super::{
    Tab,
    srow::{SGroup, SRow, carbon_page, whole_row},
};
use crate::{
    desk::Desk,
    fonts::Faces,
    proto::Call,
    settings::{DeviceAccess, Settings},
    theme,
};

impl Desk {
    /// Carbon `Simulators & devices` page (`SetDevices.dc.html`).
    pub(super) fn simulators_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let off = self.edited().agent_devices == DeviceAccess::Off;
        let max_sims = self.edited().max_simulators.clamp(1, 8);
        let default_max = Settings::default().max_simulators;
        let (d_ad1, d_ad2, d_ad3) = (cx.entity(), cx.entity(), cx.entity());
        let (d_ms1, d_ms2) = (cx.entity(), cx.entity());

        let agent_devices_val = self.edited().agent_devices;
        let agent_devices_default = Settings::default().agent_devices;
        let agent_devices_row = self
            .srow(
                "agent_devices",
                crate::tr("Agents can use devices"),
                crate::tr("Look, tap, type and take screenshots through u0's tools."),
            )
            .modified(agent_devices_val != agent_devices_default, move |_, cx| {
                d_ad1.update(cx, |this, cx| {
                    this.edited_mut().agent_devices = agent_devices_default;
                    this.save_edited();
                    cx.notify();
                });
            })
            .select(
                [
                    (crate::tr("Ask each thread"), DeviceAccess::Ask),
                    (crate::tr("Always allow"), DeviceAccess::Allow),
                    (crate::tr("Off"), DeviceAccess::Off),
                ],
                &agent_devices_val,
                move |v, _, cx| {
                    d_ad2.update(cx, |this, cx| {
                        this.edited_mut().agent_devices = v;
                        this.save_edited();
                        cx.notify();
                    });
                },
            );
        let _ = d_ad3;

        let mut max_sims_row = self
            .srow(
                "max_simulators",
                crate::tr("Simulators running at once"),
                crate::tr("An agent may not start another past this limit; you still can."),
            )
            .disabled(self.edited_offline() || off || !self.edited().local_simulators)
            .modified(max_sims != default_max, move |_, cx| {
                d_ms1.update(cx, |this, cx| {
                    this.edited_mut().max_simulators = default_max;
                    this.save_edited();
                    cx.notify();
                });
            });
        let max_sims_locked = max_sims_row.is_locked();
        max_sims_row = max_sims_row.control(
            Stepper::new("max-simulators-stepper")
                .value(f64::from(max_sims))
                .min(1.)
                .max(8.)
                .step(1.)
                .unit(crate::tr("max"))
                .level(LayerLevel::Two)
                .disabled(max_sims_locked)
                .on_value_change(move |v, _, cx| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped positive stepper range 1..=8 fits u32"
                    )]
                    let next = (v.round().clamp(1., 8.)) as u32;
                    d_ms2.update(cx, |this, cx| {
                        this.edited_mut().max_simulators = next;
                        this.save_edited();
                        cx.notify();
                    });
                }),
        );

        let access_group = SGroup::new(
            crate::tr("Access"),
            vec![
                self.machine_switch(
                    "use_devices",
                    "Use devices",
                    "Offer the Devices tab in the right column.",
                    |s| s.use_devices,
                    |s, v| s.use_devices = v,
                    cx,
                ),
                agent_devices_row,
                self.machine_switch(
                    "local_simulators",
                    "Local simulators",
                    "Boot a simulator or emulator here when an agent asks for one.",
                    |s| s.local_simulators,
                    |s, v| s.local_simulators = v,
                    cx,
                )
                .disabled(off),
                max_sims_row,
            ],
        )
        .description(crate::tr(
            "Whether agents may drive simulators and emulators here.",
        ));

        // ── 2. Device sources ─────────────────────────────────────────────
        let host = self.pages.on;
        let machine_name = self
            .machine(host)
            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
        let devs = self
            .sims
            .listed
            .as_ref()
            .map_or(&[][..], |(d, _)| d.as_slice());
        let ios_count = devs.iter().filter(|d| !d.android).count();
        let android_count = devs.iter().filter(|d| d.android).count();
        let running_count = devs.iter().filter(|d| d.running).count();
        let tools_summary = if self.pages.device_tools.is_empty() {
            "simctl · adb".to_owned()
        } else {
            self.pages
                .device_tools
                .iter()
                .filter_map(|t| t.installed.as_ref().map(|_| t.name.as_str()))
                .collect::<Vec<_>>()
                .join(" · ")
        };
        let detail = crate::tr_with(
            "%{ios} iOS · %{android} Android · %{running} booted",
            &[
                ("ios", &ios_count),
                ("android", &android_count),
                ("running", &running_count),
            ],
        );
        let d_refresh = cx.entity();
        let local_source = EnvironmentRow::new("sim-source-local", machine_name)
            .kind(MachineKind::Laptop)
            .transport(if tools_summary.is_empty() {
                crate::tr("Local")
            } else {
                tools_summary.into()
            })
            .status(ConnectionStatus::Connected)
            .detail(detail)
            .current(true)
            .texts(EnvironmentRowTexts {
                current: crate::tr("This computer"),
                options: crate::tr("Refresh"),
            })
            .actions(
                CarbonButton::new("sim-sources-refresh", crate::tr("Refresh"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .disabled(self.edited_offline())
                    .on_click(move |_, _, cx| {
                        d_refresh.update(cx, |this, _| {
                            this.call(this.pages.on, Call::Devices);
                        });
                    }),
            );

        let sources_group = SGroup::of(
            crate::tr("Device sources"),
            vec![
                whole_row(
                    "sim-source-local-row",
                    "device sources simulators emulators local usb ssh",
                    local_source,
                ),
                SRow::new("sim-sources-later", crate::tr("USB & remote device hosts"))
                    .description(crate::tr(
                        "USB-tethered Android phones and remote SSH simulator hosts.",
                    ))
                    .control(
                        Badge::new(crate::tr("Later"))
                            .variant(BadgeVariant::Outline)
                            .size(BadgeSize::Sm),
                    )
                    .into_search_row(),
            ],
        );

        // ── 3. Device tool updates ────────────────────────────────────────
        let tool_table = self.device_tools_table(faces, cx);
        let tools_group = SGroup::of(
            crate::tr("Device tool updates"),
            vec![whole_row(
                "sim-tools-table-row",
                "axe xcode adb platform-tools install update",
                tool_table,
            )],
        );

        carbon_page(
            self.page_id("settings-simulators"),
            Tab::Simulators.title(),
            crate::tr(
                "iOS simulators and Android emulators agents test on, shown in the Devices tab.",
            ),
            self.carbon_settings_banner(Tab::Simulators, cx),
            vec![access_group, sources_group, tools_group],
            query,
            faces,
        )
    }

    fn device_tools_table(&self, _faces: &Faces, cx: &mut Context<Self>) -> AnyElement {
        let tools: Vec<crate::devices::ToolStatus> = if self.pages.device_tools.is_empty() {
            crate::devices::tools()
        } else {
            self.pages.device_tools.clone()
        };
        let rows: Vec<DataTableRow> = tools
            .iter()
            .enumerate()
            .map(|(ix, t)| {
                let status = if t.installed.is_some() {
                    "installed"
                } else {
                    "missing"
                };
                let can_install = t.name.contains("AXe") && t.installed.is_none();
                DataTableRow::new(ix.to_string())
                    .cell("tool", t.name.clone())
                    .cell(
                        "version",
                        t.installed
                            .clone()
                            .unwrap_or_else(|| crate::tr("Not installed").to_string()),
                    )
                    .cell("status", status)
                    .cell("act", if can_install { "install" } else { "" })
            })
            .collect();

        let desk_install = cx.entity();
        let offline = self.edited_offline();
        let cols = vec![
            DataTableColumn::new("tool", crate::tr("Tool")),
            DataTableColumn::new("version", crate::tr("Installed")),
            DataTableColumn::new("status", crate::tr("Status")).render(|val, _| {
                if val.as_ref() == "installed" {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            CarbonGlyph::carbon(CarbonIcon::CheckmarkFilled)
                                .size_length(px(14.))
                                .color(theme::role(ColorRole::SupportSuccess)),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text())
                                .child(crate::tr("Ready")),
                        )
                        .into_any_element()
                } else {
                    div()
                        .text_size(px(13.))
                        .text_color(theme::text2())
                        .child(crate::tr("Missing"))
                        .into_any_element()
                }
            }),
            DataTableColumn::new("act", "")
                .align_end()
                .render(move |val, row| {
                    if val.as_ref() != "install" {
                        return div().into_any_element();
                    }
                    let d = desk_install.clone();
                    CarbonButton::new(
                        SharedString::from(format!("install-tool-{}", row.id)),
                        crate::tr("Install AXe"),
                    )
                    .variant(ButtonVariant::Tertiary)
                    .size(ButtonSize::Sm)
                    .disabled(offline)
                    .on_click(move |_, _, cx| {
                        d.update(cx, |this, cx| {
                            this.call(this.pages.on, Call::InstallAxe);
                            cx.notify();
                        });
                    })
                    .into_any_element()
                }),
        ];

        DataTable::new("sim-tools-table")
            .columns(cols)
            .rows(rows)
            .search(false)
            .size(TableSize::Sm)
            .layer(LayerLevel::One)
            .into_any_element()
    }
}
