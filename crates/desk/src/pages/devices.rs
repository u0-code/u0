//! `Settings › Devices` (`SetAccess.dc.html`, `SetEnvironments.dc.html`,
//! `SetDevicesStates.dc.html`): 2-tab page (`This Mac, shared` | `Macs this one
//! controls`), compact `PairingCard`, waiting device warning cards, paired
//! `DeviceRow`s with short fingerprints, `On the phone` Preview rows, top
//! `"turned this Mac away"` `Alert`, expandable `How <name> is reached`,
//! `Sidebars in this window`, and `Pull request sharing`.

use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        alert::{AlertAction, AlertVariant},
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        dropdown_menu::{DropdownMenu, DropdownMenuKind, DropdownMenuSize},
        empty::{Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle},
        form::FieldSize,
        input::Input as CarbonInput,
        menu::MenuItem,
        tabs::{Tabs, TabsTrigger, TabsVariant},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::{
        ConnectionStatus, MachineKind,
        workspace::{EnvironmentRow, EnvironmentRowTexts},
    },
    theme::LayerLevel,
    tokens::ColorRole,
    u0::{
        devices::{DeviceRow, DeviceRowTexts, TunnelRow, TunnelRowTexts, TunnelState},
        primitives::CopyField,
    },
};

use super::{
    Tab,
    pairing::{device_kind, short_fingerprint},
    srow::{SGroup, SRow, carbon_page, whole_row},
};
use crate::{
    access::{MachineIcon, Named, Scope},
    desk::Desk,
    fonts::{Faces, Weighted as _},
    hub::{Host, Machine, Up},
    key::{self, Key},
    reach::Bind,
    servers::Servers,
    settings::MachineId,
    share::{Share, Tunnel},
    theme, ui, when,
};

fn ago(secs: u64) -> String {
    when::ago(crate::store::time(secs), std::time::SystemTime::now())
}

fn standing(d: &crate::access::Device) -> String {
    let what = match d.scope {
        Scope::Full => crate::tr("Everything"),
        Scope::Read => crate::tr("Read only"),
    };
    let Some(until) = d.until else {
        return what.to_string();
    };
    let when = when::said_at(
        crate::store::time(until),
        std::time::SystemTime::now(),
        false,
    );
    crate::tr_with(
        "%{what}, until %{when}",
        &[("what", &what), ("when", &when)],
    )
    .to_string()
}

impl Desk {
    /// Carbon `Devices` page (`SetAccess` + `SetEnvironments`).
    pub(super) fn devices_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let subtab_val = if self.pages.devices_subtab == 1 {
            "control"
        } else {
            "shared"
        };
        let desk_tab = cx.entity();
        let tabs_bar = Tabs::new("devices-subtabs")
            .variant(TabsVariant::Line)
            .value(SharedString::from(subtab_val))
            .trigger(TabsTrigger::new("shared", crate::tr("This Mac, shared")))
            .trigger(TabsTrigger::new(
                "control",
                crate::tr("Macs this one controls"),
            ))
            .on_value_change(move |val, _, cx| {
                let next = u8::from(val.as_ref() == "control");
                desk_tab.update(cx, |this, cx| {
                    this.pages.devices_subtab = next;
                    cx.notify();
                });
            });

        let mut groups = vec![SGroup::of(
            "",
            vec![whole_row(
                "devices-tabs-row",
                "this mac shared macs this one controls",
                tabs_bar,
            )],
        )];

        if self.pages.devices_subtab == 1 {
            groups.extend(self.devices_control_groups(faces, cx));
        } else {
            groups.extend(self.devices_shared_groups(faces, cx));
        }

        carbon_page(
            self.page_id("settings-devices"),
            Tab::Devices.title(),
            crate::tr("Use u0 from another Mac. Each pairs with its own key, kept on it."),
            self.carbon_settings_banner(Tab::Devices, cx),
            groups,
            query,
            faces,
        )
    }

    fn devices_shared_groups(&self, faces: &Faces, cx: &mut Context<Self>) -> Vec<SGroup> {
        let on = (self.machine(self.pages.on))
            .filter(|_| self.pages.on != Host::HERE)
            .map_or_else(|| crate::tr("this Mac").to_string(), |m| m.name.clone());
        let serving = self.pages.shared.as_ref().map(|s| s.serving.clone());
        let about = match &serving {
            None => crate::tr_with("Asking %{on} how it is shared…", &[("on", &on)]),
            Some(Some(Ok(port))) => {
                let devices = (self.pages.shared.as_ref())
                    .and_then(|s| s.devices.as_ref().ok())
                    .map_or(&[][..], Vec::as_slice);
                let waiting = devices.iter().filter(|d| d.waiting).count();
                crate::tr_with(
                    "On 127.0.0.1:%{port} · %{paired} paired · %{waiting} waiting for you",
                    &[
                        ("port", port),
                        ("paired", &(devices.len() - waiting)),
                        ("waiting", &waiting),
                    ],
                )
            }
            Some(Some(Err(_)) | None) => crate::tr("Off: nothing listens, and no device comes in."),
        };
        let forbidden = self.pages.on == Host::HERE
            && crate::policy::allows(crate::policy::Limit::Remote).is_err();
        let about = if forbidden {
            crate::tr_with(
                "Off by %{org}'s policy.",
                &[("org", &crate::policy::organization().unwrap_or_default())],
            )
        } else {
            about
        };
        let failed = match &serving {
            Some(Some(Err(why))) => Some(why.clone()),
            _ => None,
        };
        let known = serving.is_some();
        let listening = matches!(serving, Some(Some(Ok(_))));
        let asked = matches!(serving, Some(Some(_)));
        let desk_serve = cx.entity();
        let serve = SRow::new(
            "serve-row",
            crate::tr_with("Let other devices control %{on}", &[("on", &on)]),
        )
        .description(about)
        .disabled(!known || self.edited_offline() || (forbidden && !asked))
        .switch(listening, move |_, _, cx| {
            desk_serve.update(cx, |this, _| {
                this.share(Share::Serve(!asked));
                if !asked {
                    this.new_link();
                }
            });
        })
        .into_search_row();

        let devices_err = self
            .pages
            .shared
            .as_ref()
            .and_then(|s| s.devices.as_ref().err().cloned());

        let mut head_rows: Vec<(SharedString, AnyElement)> = Vec::new();
        if listening && let Some(tunnel) = self.quick_tunnel(cx) {
            head_rows.push(tunnel);
        }
        if let Some(why) = devices_err {
            head_rows.push(whole_row(
                "devices-bad-file-row",
                "",
                crate::desk::banners::banner(
                    "devices-bad-file",
                    AlertVariant::Error,
                    crate::tr("devices.json does not read"),
                    self.tidy_why(&why),
                    None,
                    None,
                ),
            ));
        }
        if let Some(why) =
            failed.filter(|_| self.pages.shared.as_ref().is_none_or(|s| s.devices.is_ok()))
        {
            head_rows.push(whole_row(
                "devices-failed-row",
                "",
                ui::trouble("devices-failed", why),
            ));
        }
        head_rows.push(serve);

        if let Some(shared) = &self.pages.shared {
            let bind = shared.bind;
            let desk_bind = cx.entity();
            head_rows.push(
                SRow::new("listen-on-row", crate::tr("Listen on"))
                    .description(crate::tr(
                        "Also on Tailscale or every network, with TLS on the next port.",
                    ))
                    .disabled(self.edited_offline())
                    .segmented(
                        [
                            (crate::tr("This Mac"), Bind::Here),
                            (crate::tr("Tailscale"), Bind::Tailscale),
                            (crate::tr("Every network"), Bind::Network),
                        ],
                        bind,
                        move |to, _, cx| {
                            desk_bind.update(cx, |this, _| this.share(Share::Bind(to)));
                        },
                    )
                    .into_search_row(),
            );

            let routes_text = match &shared.routes {
                Ok(rs) if !rs.is_empty() => rs
                    .iter()
                    .map(|(r, host)| format!("{}: {host}", crate::tr(r.name())))
                    .collect::<Vec<_>>()
                    .join(" · "),
                Ok(_) => format!("127.0.0.1:{}", shared.port),
                Err(why) => why.clone(),
            };
            head_rows.push(
                SRow::new("reached-at-row", crate::tr("Reached at"))
                    .description(routes_text)
                    .into_search_row(),
            );

            let awake = shared.awake;
            let desk_awake = cx.entity();
            head_rows.push(
                SRow::new(
                    "serve-awake-row",
                    crate::tr("Keep the Mac awake while serving"),
                )
                .description(crate::tr(
                    "So that it can be reached with its lid open and no one at it.",
                ))
                .disabled(self.edited_offline())
                .switch(awake, move |on, _, cx| {
                    desk_awake.update(cx, |this, _| this.share(Share::Awake(on)));
                })
                .into_search_row(),
            );

            let icon_now = shared.icon;
            let desk_icon = cx.entity();
            head_rows.push(
                SRow::new("machine-icon-row", crate::tr("Machine icon"))
                    .description(crate::tr(
                        "Icon shown for this Mac in Devices and the sidebar.",
                    ))
                    .disabled(self.edited_offline())
                    .select(
                        [
                            (crate::tr("Laptop"), MachineIcon::Laptop),
                            (crate::tr("Desktop"), MachineIcon::Desktop),
                            (crate::tr("Server"), MachineIcon::Server),
                            (crate::tr("Cloud"), MachineIcon::Cloud),
                        ],
                        &icon_now,
                        move |picked, _, cx| {
                            desk_icon.update(cx, |this, _| this.share(Share::Icon(picked)));
                        },
                    )
                    .into_search_row(),
            );
        }

        let mut groups = vec![SGroup::of(crate::tr("This Mac"), head_rows)];

        if listening {
            groups.push(SGroup::of(
                crate::tr("Pair a device with this Mac"),
                vec![whole_row(
                    "devices-pair-offer",
                    "pairing link qr code scope expires",
                    self.pairing_offer_controls(faces, cx),
                )],
            ));
            groups.push(SGroup::of(
                crate::tr("Devices that control this Mac"),
                self.devices_paired_list(faces, cx),
            ));
            groups.push(SGroup::of(crate::tr("Tunnel"), self.tunnel_rows(cx)));
        }

        let desk_agents = cx.entity();
        groups.push(SGroup::new(
            crate::tr("Read-only links and agents outside u0"),
            vec![
                SRow::new("devices-outside-agents", crate::tr("Agents outside u0"))
                    .description(crate::tr(
                        "Give Claude Code, Codex or other local tools access to u0's MCP tools.",
                    ))
                    .button(
                        crate::tr("Open Agents"),
                        ButtonVariant::Ghost,
                        move |window, cx| {
                            desk_agents.update(cx, |this, cx| {
                                this.pick_settings_tab(Tab::Agents, window, cx);
                            });
                        },
                    ),
            ],
        ));

        groups.push(SGroup::new(
            crate::tr("On the phone"),
            vec![
                self.machine_switch(
                    "phone_confirm",
                    "Confirm actions from a paired phone",
                    "Show approval prompts on your paired phone when you are away from this Mac.",
                    |s| s.phone_confirm,
                    |s, v| s.phone_confirm = v,
                    cx,
                )
                .badge(crate::tr("Preview")),
                self.machine_switch(
                    "phone_live_activities",
                    "Live Activities",
                    "Show running thread progress on your iPhone Lock Screen.",
                    |s| s.phone_live_activities,
                    |s, v| s.phone_live_activities = v,
                    cx,
                )
                .badge(crate::tr("Preview")),
                self.machine_switch(
                    "phone_dev_server",
                    "Open dev servers on phone",
                    "Forward running preview links directly to a paired phone.",
                    |s| s.phone_dev_server,
                    |s, v| s.phone_dev_server = v,
                    cx,
                )
                .badge(crate::tr("Preview")),
            ],
        ));

        groups
    }

    fn devices_control_groups(&self, faces: &Faces, cx: &mut Context<Self>) -> Vec<SGroup> {
        let control = self.controls();
        let desk_ctl = cx.entity();
        let mut groups: Vec<SGroup> = Vec::new();

        if let Some(refused_mac) = self
            .machines
            .iter()
            .skip(1)
            .find(|m| matches!(m.up, Up::Refused(_)))
        {
            let name = refused_mac.name.clone();
            let host = refused_mac.host;
            let d_reach = cx.entity();
            groups.push(SGroup::of(
                "",
                vec![whole_row(
                    "devices-turned-away-alert",
                    "turned away refused",
                    ui::alert("devices-turned-away", AlertVariant::Error)
                        .title(crate::tr_with(
                            "%{name} turned this Mac away",
                            &[("name", &name)],
                        ))
                        .words(crate::tr(
                            "Its key or grant may have been revoked. Pair again or retry the connection.",
                        ))
                        .action(
                            AlertAction::new(crate::tr("Reach again")).on_click(move |_, cx| {
                                d_reach.update(cx, |this, cx| this.reach_again(host, cx));
                            }),
                        ),
                )],
            ));
        }

        groups.push(SGroup::new(
            "",
            vec![
                SRow::new("control-row", crate::tr("Control other Macs"))
                    .description(crate::tr(if control {
                        "Paired Macs show in this window; pair one with its link."
                    } else {
                        "Off: this Mac controls only itself."
                    }))
                    .unreadable(self.pages.servers_refused.is_some())
                    .switch(control, move |_, window, cx| {
                        desk_ctl.update(cx, |this, cx| this.set_control(!control, window, cx));
                    }),
            ],
        ));

        if control || self.pages.servers_refused.is_some() {
            groups.push(SGroup::of(
                crate::tr("Macs this Mac controls"),
                self.machines_rows(faces, cx),
            ));
            if control {
                groups.push(SGroup::of(
                    crate::tr("Pair with another Mac"),
                    vec![self.pair_field(cx)],
                ));
            }
        }

        let mut sidebar_rows = vec![
            self.local_srow(
                "machine_id",
                crate::tr("Machine label in title bar"),
                crate::tr("How threads running on paired Macs identify their machine."),
            )
            .select(
                [
                    (crate::tr("Color and name"), MachineId::ColorAndName),
                    (crate::tr("Name only"), MachineId::NameOnly),
                    (crate::tr("Off"), MachineId::Off),
                ],
                &self.settings.machine_id,
                {
                    let d = cx.entity();
                    move |picked, _, cx| {
                        d.update(cx, |this, cx| {
                            this.settings.machine_id = picked;
                            this.save_settings();
                            cx.notify();
                        });
                    }
                },
            ),
        ];
        for (ix, m) in self.machines.iter().skip(1).enumerate() {
            let name = m.name.clone();
            let shown = !self.settings.hidden_servers.contains(&name);
            let d_vis = cx.entity();
            let n_vis = name.clone();
            sidebar_rows.push(
                SRow::new(
                    SharedString::from(format!("sidebar-mac-vis-{ix}")),
                    crate::tr_with("Show %{name} in sidebar", &[("name", &name)]),
                )
                .policy_key("hidden_servers")
                .unreadable(self.settings_refused.is_some())
                .switch(shown, move |on, _, cx| {
                    let n = n_vis.clone();
                    d_vis.update(cx, |this, cx| {
                        this.settings.hidden_servers.retain(|s| s != &n);
                        if !on {
                            this.settings.hidden_servers.push(n);
                        }
                        this.save_settings();
                        cx.notify();
                    });
                }),
            );
        }
        groups.push(SGroup::new(
            crate::tr("Sidebars in this window"),
            sidebar_rows,
        ));

        groups.push(SGroup::new(
            crate::tr("Pull request sharing"),
            vec![self.machine_switch(
                "pr_sharing",
                "Share pull request state with read-only Macs",
                "Allow read-only guests to see linked pull request checks and review state.",
                |s| s.pr_sharing,
                |s, v| s.pr_sharing = v,
                cx,
            )],
        ));

        groups
    }

    fn controls(&self) -> bool {
        self.pages.servers.control
    }

    fn quick_tunnel(&self, cx: &mut Context<Self>) -> Option<(SharedString, AnyElement)> {
        let shared = self.pages.shared.as_ref()?;
        let (Tunnel::Up(host), None) = (&shared.tunnel, &shared.named) else {
            return None;
        };
        let full = (shared
            .devices
            .as_ref()
            .map_or(&[][..], Vec::as_slice)
            .iter())
        .filter(|d| !d.waiting && d.scope == Scope::Full)
        .count();
        let words = crate::tr_with(
            "At %{host}, a new address each start; %{n} paired may do everything.",
            &[("host", host), ("n", &full)],
        );
        let desk = cx.entity().downgrade();
        let stop = AlertAction::new(crate::tr("Stop tunnel")).on_click(move |_, cx| {
            let _ = desk.update(cx, |d, _| d.share(Share::Tunnel(false)));
        });
        Some(whole_row(
            "quick-tunnel-row",
            "tunnel",
            crate::desk::banners::banner(
                "quick-tunnel",
                AlertVariant::Warning,
                crate::tr("Reached through a quick tunnel"),
                words,
                None,
                Some(stop),
            ),
        ))
    }

    fn tunnel_rows(&self, cx: &mut Context<Self>) -> Vec<(SharedString, AnyElement)> {
        let Some(shared) = &self.pages.shared else {
            return Vec::new();
        };
        let missing_cf = self.pages.on == Host::HERE && !self.on_path.contains(&"cloudflared");
        let tunnel_state = match &shared.tunnel {
            Tunnel::Off if missing_cf => TunnelState::Missing,
            Tunnel::Off => TunnelState::Stopped,
            Tunnel::Starting => TunnelState::Starting,
            Tunnel::Up(_) => TunnelState::Running,
            Tunnel::Down(_) => TunnelState::Error,
        };
        let err_why = match &shared.tunnel {
            Tunnel::Down(why) => Some(why.clone()),
            _ => None,
        };
        let texts = TunnelRowTexts {
            title: crate::tr("Tunnel"),
            tool: crate::tr("cloudflared"),
            state: Rc::new(move |s| match s {
                TunnelState::Running => crate::tr("Running"),
                TunnelState::Starting => crate::tr("Starting"),
                TunnelState::Stopped => crate::tr("Stopped"),
                TunnelState::Error => match &err_why {
                    Some(why) => crate::tr_with("Stopped: %{why}", &[("why", why)]),
                    None => crate::tr("Stopped"),
                },
                TunnelState::Missing => {
                    crate::tr("cloudflared is not installed: brew install cloudflared")
                }
            }),
            stop: crate::tr("Stop"),
            start: crate::tr("Start"),
            install: crate::tr("Install"),
            ..TunnelRowTexts::default()
        };
        let (desk_start, desk_stop) = (cx.entity(), cx.entity());
        let mut tunnel_row = TunnelRow::new("tunnel-row")
            .state(tunnel_state)
            .texts(texts)
            .on_start(move |_, cx| desk_start.update(cx, |this, _| this.share(Share::Tunnel(true))))
            .on_stop(move |_, cx| desk_stop.update(cx, |this, _| this.share(Share::Tunnel(false))));
        if let Tunnel::Up(host) = &shared.tunnel {
            tunnel_row = tunnel_row.address(host.clone());
        }
        let tunnel = whole_row("tunnel-row", "tunnel cloudflared", tunnel_row);

        let named = shared.named.is_some();
        let address = match &shared.named {
            Some(host) => crate::tr_with("A named tunnel of yours, at %{host}.", &[("host", host)]),
            None => crate::tr("A quick tunnel: a new address each start, so pair again."),
        };
        let ssh_cmd = format!("ssh -N -L 4317:127.0.0.1:{} <this-mac>", shared.port);
        let ssh_row = SRow::new("ssh-forward-row", crate::tr("SSH port forwarding"))
            .description(crate::tr("Or reach this Mac over SSH without a tunnel."))
            .control(
                div()
                    .w(px(280.))
                    .child(CopyField::new("devices-ssh-fwd", ssh_cmd).level(LayerLevel::Two)),
            )
            .into_search_row();

        let (d_unname, d_name) = (cx.entity(), cx.entity());
        let named_row = SRow::new("tunnel-address-row", crate::tr("Named tunnel"))
            .description(address)
            .control(if named {
                CarbonButton::new("unname", crate::tr("Use a quick tunnel"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, _, cx| {
                        d_unname.update(cx, |this, _| this.share(Share::Named(None)));
                    })
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div().w(px(140.)).child(
                            CarbonInput::new("devices-named-host", &self.pages.named_host)
                                .size(FieldSize::Sm)
                                .layer(LayerLevel::Two),
                        ),
                    )
                    .child(
                        div().w(px(140.)).child(
                            CarbonInput::new("devices-named-token", &self.pages.named_token)
                                .password(true)
                                .size(FieldSize::Sm)
                                .layer(LayerLevel::Two),
                        ),
                    )
                    .child(
                        CarbonButton::new("name", crate::tr("Use"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                d_name.update(cx, |this, cx| {
                                    let host =
                                        this.pages.named_host.read(cx).value().trim().to_owned();
                                    let token =
                                        this.pages.named_token.read(cx).value().trim().to_owned();
                                    if !host.is_empty() && !token.is_empty() {
                                        this.share(Share::Named(Some(Named { token, host })));
                                    }
                                });
                            }),
                    )
                    .into_any_element()
            })
            .into_search_row();

        vec![tunnel, named_row, ssh_row]
    }

    pub(crate) fn new_link(&mut self) {
        self.share(Share::Link(self.pages.grant, self.pages.route));
        if let Some(server) = self.machine(self.pages.on).and_then(|m| m.local()) {
            self.pages.offered = server.offered();
        }
    }

    fn devices_paired_list(
        &self,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> Vec<(SharedString, AnyElement)> {
        match self.pages.shared.as_ref().map(|s| &s.devices) {
            None => Vec::new(),
            Some(Err(why)) => vec![whole_row(
                "devices-trouble-row",
                "",
                ui::alert("devices-trouble", AlertVariant::Error)
                    .title(crate::tr("Devices"))
                    .words(why.clone()),
            )],
            Some(Ok(devices)) if devices.is_empty() => {
                vec![SRow::new("devices-empty", crate::tr("No device is paired")).into_search_row()]
            }
            Some(Ok(devices)) => (devices.iter())
                .map(|d| {
                    let print = short_fingerprint(&key::fingerprint(&d.key));
                    if d.waiting {
                        return whole_row(
                            SharedString::from(format!("device-wait-{print}")),
                            d.label.clone(),
                            Self::waiting_device_row(d, &print, faces, cx),
                        );
                    }
                    let here =
                        (self.pages.shared.as_ref()).is_some_and(|s| s.linked.contains(&d.key));
                    let when_seen = if here {
                        crate::tr("Here").to_string()
                    } else {
                        ago(d.seen)
                    };
                    let meta = if d.until.is_some() {
                        format!("{} · {when_seen}", standing(d))
                    } else {
                        when_seen
                    };
                    let away = d.key.clone();
                    let desk_revoke = cx.entity();
                    whole_row(
                        SharedString::from(format!("device-{print}")),
                        d.label.clone(),
                        DeviceRow::new(
                            SharedString::from(format!("device-{print}")),
                            d.label.clone(),
                        )
                        .kind(device_kind(&d.label))
                        .fingerprint(print)
                        .last_seen(meta)
                        .can_control(d.scope == Scope::Full)
                        .texts(DeviceRowTexts {
                            revoke: crate::tr("Revoke"),
                            ..DeviceRowTexts::default()
                        })
                        .on_revoke(move |_, cx| {
                            let k = away.clone();
                            desk_revoke.update(cx, |this, _| this.share(Share::Revoke(k)));
                        }),
                    )
                })
                .collect(),
        }
    }

    fn waiting_device_row(
        dev: &crate::access::Device,
        short_fp: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let k_app = dev.key.clone();
        let k_deny = dev.key.clone();
        let (d_app, d_deny) = (cx.entity(), cx.entity());
        let icon = match device_kind(&dev.label) {
            MachineKind::Phone => CarbonIcon::Mobile,
            _ => CarbonIcon::Laptop,
        };
        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .p(px(16.))
            .w_full()
            .bg(theme::role(ColorRole::Layer02))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.))
                    .bg(theme::role(ColorRole::SupportWarning)),
            )
            .child(
                CarbonGlyph::carbon(icon)
                    .size_length(px(20.))
                    .color(theme::role(ColorRole::IconPrimary))
                    .flex_none(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                ui::text(faces, dev.label.clone())
                                    .text_size(px(14.))
                                    .weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::text()),
                            )
                            .child(
                                Badge::new(crate::tr("Waiting"))
                                    .variant(BadgeVariant::Outline)
                                    .size(BadgeSize::Sm),
                            )
                            .child(
                                Badge::new(crate::tr(if dev.scope == Scope::Full {
                                    "Can control"
                                } else {
                                    "Read only"
                                }))
                                .variant(BadgeVariant::Outline)
                                .size(BadgeSize::Sm),
                            ),
                    )
                    .child(ui::fine_mono(faces, short_fp.to_owned())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        CarbonButton::new(
                            SharedString::from(format!("wait-deny-{short_fp}")),
                            crate::tr("Turn away"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            let k = k_deny.clone();
                            d_deny.update(cx, |this, _| this.share(Share::Revoke(k)));
                        }),
                    )
                    .child(
                        CarbonButton::new(
                            SharedString::from(format!("wait-allow-{short_fp}")),
                            crate::tr("Let in"),
                        )
                        .variant(ButtonVariant::Primary)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            let k = k_app.clone();
                            d_app.update(cx, |this, _| this.share(Share::Approve(k)));
                        }),
                    ),
            )
            .into_any_element()
    }

    fn machines_rows(
        &self,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> Vec<(SharedString, AnyElement)> {
        let port = crate::access::Access::new(&self.home)
            .kept()
            .map_or(0, |k| k.port);
        let mut rows: Vec<(SharedString, AnyElement)> = Vec::new();
        if let Some(why) = self.pages.servers_refused.clone() {
            rows.push(whole_row(
                "servers-bad-row",
                "",
                crate::desk::banners::banner(
                    "servers-bad",
                    AlertVariant::Error,
                    crate::tr("Couldn't read your servers"),
                    self.tidy_why(&why),
                    None,
                    None,
                ),
            ));
        }
        for s in self.pages.servers.held(port) {
            let name = s.name.clone();
            let held = (self.machines.iter()).find(|m| m.host != Host::HERE && m.name == name);
            let status = match held.map(|m| &m.up) {
                Some(Up::On) => ConnectionStatus::Connected,
                Some(Up::Reaching) => ConnectionStatus::Connecting,
                Some(Up::Refused(_)) => ConnectionStatus::Error,
                Some(Up::Lost(_)) | None => ConnectionStatus::Offline,
            };
            let state_word = match held.map(|m| &m.up) {
                Some(Up::On) => crate::tr("In this window"),
                Some(Up::Reaching) => crate::tr("Reaching it"),
                Some(Up::Refused(_)) => crate::tr("Turned away"),
                Some(Up::Lost(_)) | None => crate::tr("Offline"),
            };
            let fp = short_fingerprint(&key::fingerprint(&s.key));
            let ver = held
                .and_then(|m| m.version.as_deref())
                .map(|v| format!("u0 {v}"))
                .unwrap_or_default();
            let detail = if ver.is_empty() {
                format!("{state_word} · {fp}")
            } else {
                format!("{state_word} · {ver} · {fp}")
            };

            let (d_reach, d_sel, d_forget) = (cx.entity(), cx.entity(), cx.entity());
            let host_opt = held.map(|m| m.host);
            let name_sel = name.clone();
            let name_forget = name.clone();

            let actions = div()
                .flex()
                .items_center()
                .gap(px(4.))
                .when_some(host_opt, |d, host| {
                    d.child(
                        CarbonButton::new(
                            SharedString::from(format!("mac-reach-{name}")),
                            crate::tr("Reach again"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d_reach.update(cx, |this, cx| this.reach_again(host, cx));
                        }),
                    )
                })
                .child(
                    DropdownMenu::new(SharedString::from(format!("mac-more-{name}")))
                        .kind(DropdownMenuKind::Ghost)
                        .size(DropdownMenuSize::Sm)
                        .overflow_icon(CarbonIcon::OverflowMenuVertical)
                        .overflow_label(crate::tr("More actions"))
                        .item(MenuItem::item(crate::tr("How it is reached")).on_select(
                            move |_, cx| {
                                let n = name_sel.clone();
                                d_sel.update(cx, |this, cx| {
                                    this.pages.selected_server =
                                        if this.pages.selected_server.as_ref() == Some(&n) {
                                            None
                                        } else {
                                            Some(n)
                                        };
                                    cx.notify();
                                });
                            },
                        ))
                        .item(MenuItem::divider())
                        .item(MenuItem::item(crate::tr("Forget")).danger(true).on_select(
                            move |_, cx| {
                                let n = name_forget.clone();
                                d_forget.update(cx, |this, cx| {
                                    this.change_servers(|sv| {
                                        sv.forget(&n);
                                        Ok(())
                                    });
                                    this.hold_servers();
                                    cx.notify();
                                });
                            },
                        )),
                );

            rows.push(whole_row(
                SharedString::from(format!("machine-{name}")),
                format!("{name} {}", s.host),
                EnvironmentRow::new(SharedString::from(format!("env-{name}")), name.clone())
                    .kind(MachineKind::Laptop)
                    .transport(s.host.clone())
                    .status(status)
                    .detail(detail)
                    .texts(EnvironmentRowTexts {
                        current: crate::tr("This computer"),
                        options: crate::tr("Options"),
                    })
                    .actions(actions),
            ));

            if self.pages.selected_server.as_ref() == Some(&name) {
                rows.push(whole_row(
                    SharedString::from(format!("machine-detail-{name}")),
                    "",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .p(px(16.))
                        .w_full()
                        .bg(theme::role(ColorRole::Layer02))
                        .child(
                            ui::text(
                                faces,
                                crate::tr_with("How %{name} is reached", &[("name", &name)]),
                            )
                            .text_size(px(13.))
                            .weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::text()),
                        )
                        .child(
                            CopyField::new(
                                SharedString::from(format!("mac-host-{name}")),
                                s.host.clone(),
                            )
                            .label(crate::tr("Endpoint"))
                            .level(LayerLevel::Two),
                        ),
                ));
            }
        }
        if rows.is_empty() {
            rows.push(whole_row(
                "machines-empty-row",
                "",
                Empty::new()
                    .child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(crate::tr("No Mac paired yet")))
                            .child(EmptyDescription::new(crate::tr(
                                "Paired Macs show in this window. Pair with another’s link.",
                            ))),
                    )
                    .child(
                        EmptyContent::new().child(
                            CarbonButton::new(
                                "empty-pair-mac",
                                crate::tr("Pair with another Mac…"),
                            )
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Link)
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.pages.pair_link.update(cx, |i, cx| i.focus(window, cx));
                                },
                            )),
                        ),
                    ),
            ));
        }
        rows
    }

    fn pair_field(&self, cx: &mut Context<Self>) -> (SharedString, AnyElement) {
        SRow::new("pair-field-row", crate::tr("Pair with a link"))
            .description(crate::tr(
                "Paste the link the other Mac shows under Pair a device with this Mac.",
            ))
            .control(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div().w(px(260.)).child(
                            CarbonInput::new("devices-pair-link", &self.pages.pair_link)
                                .size(FieldSize::Sm)
                                .layer(LayerLevel::Two),
                        ),
                    )
                    .child(
                        CarbonButton::new("add-server", crate::tr("Pair"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .loading(self.pages.pairing)
                            .on_click(cx.listener(|this, _, window, cx| this.pair(window, cx))),
                    ),
            )
            .into_search_row()
    }

    pub(crate) fn share(&mut self, share: Share) {
        self.call(self.pages.on, crate::proto::Call::Share(share));
    }

    pub(crate) fn set_control(&mut self, on: bool, _: &mut Window, cx: &mut Context<Self>) {
        self.change_servers(|s| {
            s.control = on;
            Ok(())
        });
        self.hold_servers();
        cx.notify();
    }

    pub(crate) fn hold_servers(&mut self) {
        let port = crate::access::Access::new(&self.home)
            .kept()
            .map_or(0, |k| k.port);
        let wanted: Vec<crate::servers::Server> = self.pages.servers.held(port).cloned().collect();
        let gone: Vec<Host> = (self.machines.iter())
            .filter(|m| m.host != Host::HERE)
            .filter(|m| !wanted.iter().any(|s| m.paired.as_ref() == Some(s)))
            .map(|m| m.host)
            .collect();
        for host in gone {
            self.forget_host(host, true);
            self.machines.retain(|m| m.host != host);
            if self.pages.on == host {
                self.pages.on = Host::HERE;
            }
        }
        for s in wanted {
            if !(self.machines.iter()).any(|m| m.paired.as_ref() == Some(&s)) {
                self.last_host += 1;
                let m = Machine::linked(Host(self.last_host), &s, &self.tx);
                self.machines.push(m);
            }
        }
    }

    pub(crate) fn reach_again(&mut self, host: Host, cx: &mut Context<Self>) {
        if let Some(m) = self.machine(host) {
            m.again();
        }
        cx.notify();
    }

    pub(crate) fn pair(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pasted = self.pages.pair_link.read(cx).value().trim().to_owned();
        match crate::reach::pairing(&pasted) {
            Some((way, code)) => self.begin_pair_confirm(way, code, window, cx),
            None => self.trouble(
                crate::tr("That is not a pairing link"),
                Some(crate::tr("It begins u0://pair").into()),
                None,
            ),
        }
        cx.notify();
    }

    pub(crate) fn pair_with(
        &mut self,
        way: &crate::reach::Way,
        code: &str,
        kept: &str,
        both: bool,
        cx: &mut Context<Self>,
    ) {
        let back = match self.machines[0].local() {
            Some(server) if both => match server.back_link(way) {
                Ok(back) => Some(back),
                Err(why) => {
                    self.trouble(
                        crate::tr_with(
                            "%{host} can't be let control this Mac",
                            &[("host", &way.host)],
                        ),
                        Some(
                            crate::tr_with(
                                "%{why} This Mac pairs with it one way only.",
                                &[("why", &why)],
                            )
                            .into(),
                        ),
                        None,
                    );
                    None
                }
            },
            _ => None,
        };
        self.pages.pairing = true;
        let key = Key::read(kept).expect("a key just made reads");
        crate::hub::pair(
            self.home.clone(),
            way.clone(),
            code.to_owned(),
            key,
            back,
            self.tx.clone(),
        );
        cx.notify();
    }

    pub(crate) fn change_servers(
        &mut self,
        change: impl FnOnce(&mut Servers) -> Result<(), String>,
    ) {
        if let Err(why) = Servers::change(&self.home, change) {
            self.trouble(crate::tr("Couldn't keep your machines"), Some(why), None);
        }
        self.read_servers();
    }

    pub(crate) fn read_servers(&mut self) {
        match Servers::load(&self.home) {
            Ok(servers) => {
                self.pages.servers = servers;
                self.pages.servers_refused = None;
            }
            Err(why) => self.pages.servers_refused = Some(why),
        }
    }
}
