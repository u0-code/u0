//! `Settings › Simulators & devices` (`SetDevices.dc.html`): whether the
//! Devices tab is offered, and what agents may do with the simulators and
//! emulators of the machine the page is of.

use gpui::{AnyElement, Context};

use super::{
    Tab,
    srow::{SGroup, SRow, carbon_page},
};
use crate::{
    desk::Desk,
    fonts::Faces,
    settings::{DeviceAccess, Settings},
};

impl Desk {
    /// Carbon `Simulators & devices` page.
    pub(super) fn simulators_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let off = self.edited().agent_devices == DeviceAccess::Off;
        let groups = vec![
            SGroup::new(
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
                    self.machine_srow(
                        "agent_devices",
                        "Agents can use devices",
                        "Look, tap, type and take screenshots through u0's tools.",
                        [
                            ("Ask each thread", DeviceAccess::Ask),
                            ("Off", DeviceAccess::Off),
                        ],
                        |s| s.agent_devices,
                        |s, v| s.agent_devices = v,
                        cx,
                    ),
                    self.machine_switch(
                        "local_simulators",
                        "Agents start devices",
                        "Boot a simulator or emulator here when an agent asks for one.",
                        |s| s.local_simulators,
                        |s, v| s.local_simulators = v,
                        cx,
                    )
                    .disabled(off),
                    self.machine_srow(
                        "max_simulators",
                        "Devices running at once",
                        "An agent may not start another past this; you still can.",
                        [("1", 1), ("2", 2), ("3", 3), ("4", 4)],
                        |s| s.max_simulators,
                        |s, v| s.max_simulators = v,
                        cx,
                    )
                    .disabled(off || !self.edited().local_simulators),
                ],
            )
            .description(crate::tr(
                "Whether agents may drive simulators and emulators here.",
            )),
        ];
        carbon_page(
            "settings-simulators",
            Tab::Simulators.title(),
            crate::tr(
                "iOS simulators and Android emulators agents test on, shown in the Devices tab.",
            ),
            self.carbon_settings_banner(Tab::Simulators, cx),
            groups,
            query,
            faces,
        )
    }

    /// A setting of the server the page is of, set for the whole machine:
    /// never for a project, whatever another page chose.
    #[allow(
        clippy::too_many_arguments,
        reason = "a setting row binds its key, copy, choices, getter and setter"
    )]
    fn machine_srow<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        choices: [(&'static str, T); N],
        get: fn(&Settings) -> T,
        set: fn(&mut Settings, T),
        cx: &mut Context<Self>,
    ) -> SRow {
        let now = get(self.edited());
        let default = get(&Settings::default());
        let desk_set = cx.entity();
        let desk_reset = cx.entity();
        let choices = choices.map(|(l, v)| (crate::tr(l), v));
        let row = self.srow(id, crate::tr(title), crate::tr(about)).modified(
            now != default,
            move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(this.edited_mut(), default);
                    this.save_edited();
                    cx.notify();
                });
            },
        );
        let picked = move |v: T, _: &mut gpui::Window, cx: &mut gpui::App| {
            desk_set.update(cx, |this, cx| {
                set(this.edited_mut(), v);
                this.save_edited();
                cx.notify();
            });
        };
        if N > 3 {
            row.select(choices, &now, picked)
        } else {
            row.segmented(choices, now, picked)
        }
    }

    /// As `machine_srow`, a setting that is on or off.
    fn machine_switch(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        get: fn(&Settings) -> bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> SRow {
        let now = get(self.edited());
        let default = get(&Settings::default());
        let desk_set = cx.entity();
        let desk_reset = cx.entity();
        self.srow(id, crate::tr(title), crate::tr(about))
            .modified(now != default, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(this.edited_mut(), default);
                    this.save_edited();
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                desk_set.update(cx, |this, cx| {
                    set(this.edited_mut(), on);
                    this.save_edited();
                    cx.notify();
                });
            })
    }
}
