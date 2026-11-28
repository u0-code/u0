//! Settings › Devices: u0 used from one Mac on another, each way, a
//! switch for each at the top. "Let other devices control this Mac": its
//! server reached from elsewhere (listening, the tunnel, the pairing link
//! and its QR code, the devices paired and their keys), the server's the
//! settings are of. "Control other Macs": the u0s elsewhere this Mac
//! has paired with, which the window holds beside its own, the key it made
//! for each and how each stands, and pairing with a link. And the sheet
//! that asks before pairing, which can pair both ways.

use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{form::FieldSize, input::Input},
    theme::LayerLevel,
    u0::devices::{
        DeviceRow, DeviceRowTexts, MacRow, MacRowTexts, MacState, TunnelRow, TunnelRowTexts,
        TunnelState,
    },
};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{
    access::{Grant, Named, Scope},
    desk::Desk,
    fonts::Faces,
    hub::{Host, Machine, Up},
    key::{self, Key},
    reach::{Bind, Route},
    servers::Servers,
    share::{Share, Tunnel},
    ui::{self, Weight},
    when,
};

/// How long ago `secs` (since 1970) was.
fn ago(secs: u64) -> String {
    when::ago(crate::store::time(secs), std::time::SystemTime::now())
}

/// What a pairing link made for `grant` lets in, said in a phrase.
fn granted(grant: Grant) -> SharedString {
    let what = match grant.scope {
        Scope::Full => crate::tr("everything"),
        Scope::Read => crate::tr("read only"),
    };
    let long = match grant.days {
        None => crate::tr("until revoked"),
        Some(1) => crate::tr("for a day"),
        Some(d) => crate::tr_with("for %{days} days", &[("days", &d)]),
    };
    let said = if grant.ask {
        "For a device: %{what}, %{long}, once you let it in"
    } else {
        "For a device: %{what}, %{long}"
    };
    crate::tr_with(said, &[("what", &what), ("long", &long)])
}

/// What a device paired may do, and until when, said in a phrase.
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
    /// Devices: this Mac controlled from others, and others from it.
    pub(super) fn devices_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = (self.machine(self.pages.on))
            .filter(|_| self.pages.on != Host::HERE)
            .map_or_else(|| crate::tr("this Mac").to_string(), |m| m.name.clone());
        // None until the server has said how it is shared.
        let serving = self.pages.shared.as_ref().map(|s| s.serving.clone());
        let about = match &serving {
            None => crate::tr_with("Asking %{on} how it is shared…", &[("on", &on)]),
            Some(Some(Ok(port))) => {
                // How many are in, and how many wait for you, at a glance.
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
        // This Mac's organisation may forbid it listening at all: the
        // server refuses then, and the switch says so before it is tried.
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
        // The switch says what runs: on only while it listens. Asked for
        // and failed, it is off, and why stands under it as trouble; a
        // click lets go of the wish, and the next asks again.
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
        .disabled(!known || (forbidden && !asked))
        .switch(listening, move |_, _, cx| {
            desk_serve.update(cx, |this, _| {
                this.share(Share::Serve(!asked));
                if !asked {
                    this.new_link();
                }
            });
        })
        .into_search_row();
        // The port kept, listened on or not: another where something else
        // holds it. None while devices.json does not read.
        let port = (self.pages.shared.as_ref().filter(|s| s.devices.is_ok())).map(|s| {
            SRow::new("devices-port-row", crate::tr("Port"))
                .description(crate::tr_with(
                    "Now %{port}; a network takes the next. Devices paired before a change pair again.",
                    &[("port", &s.port)],
                ))
                .control(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div().w(px(90.)).child(
                                Input::new("devices-port", &self.pages.port)
                                    .hide_label(true)
                                    .label(crate::tr("Port"))
                                    .size(FieldSize::Sm)
                                    .layer(LayerLevel::Two),
                            ),
                        )
                        .child(
                            ui::button("set-port", crate::tr("Use"), Weight::Secondary).on_click(
                                cx.listener(|this, _, window, cx| this.set_port(window, cx)),
                            ),
                        ),
                )
                .into_search_row()
        });
        let control = self.controls();
        let desk_ctl = cx.entity();
        let controlling = SRow::new("control-row", crate::tr("Control other Macs"))
            .description(crate::tr(if control {
                "Paired Macs show in this window; pair one with its link."
            } else {
                "Off: this Mac controls only itself."
            }))
            .switch(control, move |_, window, cx| {
                desk_ctl.update(cx, |this, cx| this.set_control(!control, window, cx));
            })
            .into_search_row();
        let devices_err = self
            .pages
            .shared
            .as_ref()
            .and_then(|s| s.devices.as_ref().err().cloned());
        let mut head_rows: Vec<(SharedString, AnyElement)> = vec![serve];
        if let Some(why) = devices_err {
            head_rows.push(whole_row(
                "devices-bad-file-row",
                "",
                crate::desk::banners::banner(
                    "devices-bad-file",
                    u0ui::components::alert::AlertVariant::Error,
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
        head_rows.extend(port);
        head_rows.push(controlling);
        let mut groups = vec![SGroup::of("", head_rows)];
        if listening && let Some(tunnel) = self.quick_tunnel(cx) {
            groups.push(SGroup::of("", vec![tunnel]));
        }
        if listening {
            groups.push(SGroup::of(
                crate::tr("Pair a device with this Mac"),
                self.pairing_link(cx),
            ));
            groups.push(SGroup::of(crate::tr("Reach"), self.reached(cx)));
            groups.push(SGroup::of(
                crate::tr("Devices that control this Mac"),
                self.devices(faces, cx),
            ));
        }
        if control || self.pages.servers_refused.is_some() {
            groups.push(SGroup::of(
                crate::tr("Macs this Mac controls"),
                self.machines(cx),
            ));
            if control {
                groups.push(SGroup::of(
                    crate::tr("Pair with another Mac"),
                    vec![self.pair_field(cx)],
                ));
            }
        }
        carbon_page(
            "settings-devices",
            super::Tab::Devices.title(),
            crate::tr("Use u0 from another Mac. Each pairs with its own key, kept on it."),
            self.carbon_settings_banner(super::Tab::Devices, cx),
            groups,
            query,
            faces,
        )
    }

    /// Whether this Mac controls others, as kept.
    fn controls(&self) -> bool {
        self.pages.servers.control
    }

    /// The pairing link offered, its QR code under it; or the way to make
    /// another.
    fn pairing_link(&self, cx: &mut Context<Self>) -> Vec<(SharedString, AnyElement)> {
        let grant = self.pages.grant;
        let desk_scope = cx.entity();
        let scope = SRow::new("grant-scope-row", crate::tr("What it may do"))
            .description(crate::tr(
                "Read only sees threads, diffs and files, and changes nothing.",
            ))
            .segmented(
                [
                    (crate::tr("Everything"), Scope::Full),
                    (crate::tr("Read only"), Scope::Read),
                ],
                grant.scope,
                move |picked, _, cx| {
                    desk_scope.update(cx, |this, cx| {
                        this.pages.grant.scope = picked;
                        this.new_link();
                        cx.notify();
                    });
                },
            )
            .into_search_row();
        let desk_days = cx.entity();
        let ends = SRow::new("grant-days-row", crate::tr("For how long"))
            .description(crate::tr(
                "After that it is turned away, and pairs again with a new link.",
            ))
            .segmented(
                [
                    (crate::tr("Until revoked"), None),
                    (crate::tr("A day"), Some(1)),
                    (crate::tr("A week"), Some(7)),
                    (crate::tr("30 days"), Some(30)),
                ],
                grant.days,
                move |picked, _, cx| {
                    desk_days.update(cx, |this, cx| {
                        this.pages.grant.days = picked;
                        this.new_link();
                        cx.notify();
                    });
                },
            )
            .into_search_row();
        let desk_ask = cx.entity();
        let ask = SRow::new("grant-ask-row", crate::tr("Ask me before letting it in"))
            .description(crate::tr("It waits under Devices until you let it in."))
            .switch(grant.ask, move |on, _, cx| {
                desk_ask.update(cx, |this, cx| {
                    this.pages.grant.ask = on;
                    this.new_link();
                    cx.notify();
                });
            })
            .into_search_row();
        // Whether this Mac pairs back: asked of a link for everything alone.
        let desk_both = cx.entity();
        let both = SRow::new("grant-both-row", crate::tr("Pair both ways"))
            .description(crate::tr(
                "Pair back when asked and control the other Mac too. For your own Macs.",
            ))
            .disabled(grant.scope != Scope::Full)
            .switch(
                grant.both && grant.scope == Scope::Full,
                move |on, _, cx| {
                    desk_both.update(cx, |this, cx| {
                        this.pages.grant.both = on;
                        this.new_link();
                        cx.notify();
                    });
                },
            )
            .into_search_row();
        // Which way the link names: each this Mac is reached by now.
        let mut kinds: Vec<Route> = (self.pages.shared.as_ref())
            .and_then(|s| s.routes.as_ref().ok())
            .map(|r| r.iter().map(|(route, _)| *route).collect())
            .unwrap_or_default();
        kinds.dedup();
        let chosen = self.pages.route;
        let mut route_choices = vec![(crate::tr("Best"), None)];
        for r in kinds {
            route_choices.push((crate::tr(r.name()), Some(r)));
        }
        let desk_route = cx.entity();
        let way = SRow::new("link-route-row", crate::tr("Reached by"))
            .description(crate::tr(
                "On a network, the link pins this Mac's certificate.",
            ))
            .segmented(route_choices, chosen, move |picked, _, cx| {
                desk_route.update(cx, |this, cx| {
                    this.pages.route = picked;
                    this.new_link();
                    cx.notify();
                });
            })
            .into_search_row();
        // The link this desk made, while the server says it is still good.
        let live = self.pages.shared.as_ref().and_then(|s| s.offer);
        let body = match (self.pages.offered.clone())
            .filter(|(_, made, grant)| live == Some((*made, *grant)))
        {
            Some((_, _, made_for)) => granted(made_for),
            None => crate::tr("The last link was used, or is out of date: make another."),
        };
        vec![
            scope,
            ends,
            ask,
            both,
            way,
            whole_row(
                "pair-card-row",
                "pairing link qr code",
                self.pairing_card("settings-pair-card", body, cx),
            ),
        ]
    }

    /// A warning while this Mac is reached through a quick tunnel: an
    /// address anyone may find, and how many paired devices may do
    /// everything through it; with the way to stop it.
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
        let stop = u0ui::components::alert::AlertAction::new(crate::tr("Stop tunnel")).on_click(
            move |_, cx| {
                let _ = desk.update(cx, |d, _| d.share(Share::Tunnel(false)));
            },
        );
        Some(whole_row(
            "quick-tunnel-row",
            "tunnel",
            crate::desk::banners::banner(
                "quick-tunnel",
                u0ui::components::alert::AlertVariant::Warning,
                crate::tr("Reached through a quick tunnel"),
                words,
                None,
                Some(stop),
            ),
        ))
    }

    /// How this Mac is reached: the tunnel, its address, staying awake.
    fn reached(&self, cx: &mut Context<Self>) -> Vec<(SharedString, AnyElement)> {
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
        let desk_start = cx.entity();
        let desk_stop = cx.entity();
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
        let mode_ctl = if named {
            super::srow::button("unname", crate::tr("Use a quick tunnel"), Weight::Quiet)
                .on_click(cx.listener(|this, _, _, _| this.share(Share::Named(None))))
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div().w(px(150.)).child(
                        Input::new("devices-named-host", &self.pages.named_host)
                            .hide_label(true)
                            .label(crate::tr("Host"))
                            .size(FieldSize::Sm)
                            .layer(LayerLevel::Two),
                    ),
                )
                .child(
                    div().w(px(150.)).child(
                        Input::new("devices-named-token", &self.pages.named_token)
                            .hide_label(true)
                            .label(crate::tr("Tunnel token"))
                            .password(true)
                            .size(FieldSize::Sm)
                            .layer(LayerLevel::Two),
                    ),
                )
                .child(
                    super::srow::button("name", crate::tr("Use"), Weight::Secondary).on_click(
                        cx.listener(|this, _, _, cx| {
                            let host = this.pages.named_host.read(cx).value().trim().to_owned();
                            let token = this.pages.named_token.read(cx).value().trim().to_owned();
                            if !host.is_empty() && !token.is_empty() {
                                this.share(Share::Named(Some(Named { token, host })));
                            }
                        }),
                    ),
                )
                .into_any_element()
        };
        let mode = SRow::new("tunnel-address-row", crate::tr("Address"))
            .description(address)
            .control(mode_ctl)
            .into_search_row();
        let awake = shared.awake;
        let desk_awake = cx.entity();
        let keep_awake = SRow::new(
            "serve-awake-row",
            crate::tr("Keep the Mac awake while serving"),
        )
        .description(crate::tr(
            "So that it can be reached with its lid open and no one at it.",
        ))
        .switch(awake, move |on, _, cx| {
            desk_awake.update(cx, |this, _| this.share(Share::Awake(on)));
        })
        .into_search_row();
        let bind = shared.bind;
        let desk_bind = cx.entity();
        let listen = SRow::new("listen-on-row", crate::tr("Listen on"))
            .description(crate::tr(
                "Also on Tailscale or every network, with TLS on the next port.",
            ))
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
            .into_search_row();
        let routes: Vec<(SharedString, AnyElement)> = match &shared.routes {
            Err(why) => vec![whole_row(
                "routes-trouble-row",
                "",
                ui::alert(
                    "routes-trouble",
                    u0ui::components::alert::AlertVariant::Warning,
                )
                .title(crate::tr("Not on a network"))
                .words(why.clone()),
            )],
            Ok(routes) => (routes.iter())
                .enumerate()
                .map(|(n, (route, host))| {
                    SRow::new(
                        SharedString::from(format!("route-{n}")),
                        crate::tr(route.name()),
                    )
                    .description(host.clone())
                    .into_search_row()
                })
                .collect(),
        };
        [tunnel, mode, listen]
            .into_iter()
            .chain(routes)
            .chain([keep_awake])
            .collect()
    }

    /// Make a new pairing link, as chosen above it.
    pub(crate) fn new_link(&mut self) {
        self.share(Share::Link(self.pages.grant, self.pages.route));
        // This Mac's own server, in this process, is asked for it at once;
        // one elsewhere tells this desk alone (`Event::Offered`).
        if let Some(server) = self.machine(self.pages.on).and_then(|m| m.local()) {
            self.pages.offered = server.offered();
        }
    }

    /// The devices paired with this Mac, each by its key's fingerprint.
    fn devices(&self, faces: &Faces, cx: &mut Context<Self>) -> Vec<(SharedString, AnyElement)> {
        match self.pages.shared.as_ref().map(|s| &s.devices) {
            None => Vec::new(),
            Some(Err(why)) => vec![whole_row(
                "devices-trouble-row",
                "",
                ui::alert(
                    "devices-trouble",
                    u0ui::components::alert::AlertVariant::Error,
                )
                .title(crate::tr("Devices"))
                .words(why.clone()),
            )],
            Some(Ok(devices)) if devices.is_empty() => {
                vec![SRow::new("devices-empty", crate::tr("No device is paired")).into_search_row()]
            }
            Some(Ok(devices)) => (devices.iter())
                .map(|d| {
                    let print = key::fingerprint(&d.key);
                    if d.waiting {
                        return whole_row(
                            SharedString::from(format!("device-{print}")),
                            d.label.clone(),
                            self.waiting_device_card(d, faces, cx),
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
                        .kind(super::pairing::device_kind(&d.label))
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

    /// The Macs paired with, each in this window: how it stands, the way
    /// to reach it again and to forget it.
    fn machines(&self, cx: &mut Context<Self>) -> Vec<(SharedString, AnyElement)> {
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
                    u0ui::components::alert::AlertVariant::Error,
                    crate::tr("Couldn't read your servers"),
                    self.tidy_why(&why),
                    None,
                    None,
                ),
            ));
        }
        rows.extend((self.pages.servers.held(port)).map(|s| {
            let name = s.name.clone();
            let held = (self.machines.iter()).find(|m| m.host != Host::HERE && m.name == name);
            let state = match held.map(|m| &m.up) {
                Some(Up::On) => MacState::Online,
                Some(Up::Reaching) => MacState::Reaching,
                Some(Up::Refused(_)) => MacState::TurnedAway,
                Some(Up::Lost(_)) | None => MacState::Offline,
            };
            let refused_why = match held.map(|m| &m.up) {
                Some(Up::Refused(why)) => Some(why.clone()),
                _ => None,
            };
            let texts = MacRowTexts {
                state: Rc::new(move |ms| match ms {
                    MacState::Online => crate::tr("In this window"),
                    MacState::Reaching => crate::tr("Reaching it"),
                    MacState::TurnedAway => match &refused_why {
                        Some(why) => crate::tr_with("Turned away: %{why}", &[("why", why)]),
                        None => crate::tr("Turned away"),
                    },
                    MacState::Offline => crate::tr("Offline; reaching it again"),
                }),
                ..MacRowTexts::default()
            };
            let mut row = MacRow::new(SharedString::from(format!("machine-{name}")), name.clone())
                .state(state)
                .action_label(Some(crate::tr("Forget")))
                .reach_label(crate::tr("Reach again"))
                .texts(texts);
            if let Some(v) = held.and_then(|m| m.version.as_ref()) {
                row = row.version(v.clone());
            }
            if let Some(host) = held.map(|m| m.host) {
                let desk_reach = cx.entity();
                row = row.on_reach(move |_, cx| {
                    desk_reach.update(cx, |this, cx| this.reach_again(host, cx));
                });
            }
            let name_forget = name.clone();
            let desk_forget = cx.entity();
            row = row.on_forget(move |_, cx| {
                let n = name_forget.clone();
                desk_forget.update(cx, |this, cx| {
                    this.change_servers(|sv| {
                        sv.forget(&n);
                        Ok(())
                    });
                    this.hold_servers();
                    cx.notify();
                });
            });
            whole_row(
                SharedString::from(format!("machine-{name}")),
                format!("{name} {}", s.host),
                row,
            )
        }));
        if rows.is_empty() {
            use u0ui::components::empty::{
                Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle,
            };
            use u0ui::prelude::*;
            rows.push(whole_row(
                "machines-empty-row",
                "",
                Empty::new()
                    .child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(crate::tr("No device is paired")))
                            .child(EmptyDescription::new(crate::tr(
                                "Paired Macs show in this window. Pair with another’s link.",
                            ))),
                    )
                    .child(
                        EmptyContent::new().child(
                            Button::new("empty-pair-mac", crate::tr("Pair with another Mac…"))
                                .variant(ButtonVariant::Secondary)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::Link)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.pages.pair_link.update(cx, |i, cx| i.focus(window, cx));
                                })),
                        ),
                    ),
            ));
        }
        rows
    }

    /// Where a link from another Mac is pasted to pair with it.
    fn pair_field(&self, cx: &mut Context<Self>) -> (SharedString, AnyElement) {
        SRow::new("pair-field-row", crate::tr("Pair with a link"))
            .description(crate::tr(
                "Paste the link the other Mac shows under Pair a device with this Mac.",
            ))
            .control(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div().w(px(260.)).child(
                            Input::new("devices-pair-link", &self.pages.pair_link)
                                .hide_label(true)
                                .label(crate::tr("Pairing link"))
                                .size(FieldSize::Sm)
                                .layer(LayerLevel::Two),
                        ),
                    )
                    .child(
                        super::srow::button("add-server", crate::tr("Pair"), Weight::Primary)
                            .loading(self.pages.pairing)
                            .on_click(cx.listener(|this, _, window, cx| this.pair(window, cx))),
                    ),
            )
            .into_search_row()
    }

    /// Ask the server the settings are of something of sharing.
    pub(crate) fn share(&mut self, share: Share) {
        self.call(self.pages.on, crate::proto::Call::Share(share));
    }

    /// Listen at the port written, which the server checks is free; what
    /// is not a port is said so here.
    fn set_port(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let written = self.pages.port.read(cx).value().trim().to_owned();
        match written.parse::<u16>() {
            Ok(port) => {
                self.share(Share::Port(port));
                (self.pages.port).update(cx, |i, cx| i.set_value("", window, cx));
            }
            Err(_) => self.trouble(
                crate::tr("A port is a number from 1024 to 65535"),
                None,
                None,
            ),
        }
        cx.notify();
    }

    /// Control other Macs, or only this one: the window holds those
    /// paired with, or lets go of them.
    pub(crate) fn set_control(&mut self, on: bool, _: &mut Window, cx: &mut Context<Self>) {
        self.change_servers(|s| {
            s.control = on;
            Ok(())
        });
        self.hold_servers();
        cx.notify();
    }

    /// Hold each server paired with while this Mac controls others, as
    /// `servers.json` says now, reaching those not held yet; let go of
    /// those it no longer says (forgotten, paired again, or control turned
    /// off), and of what the desk had of them.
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

    /// Reach the server `host` again now, rather than when its wait is
    /// over.
    pub(crate) fn reach_again(&mut self, host: Host, cx: &mut Context<Self>) {
        if let Some(m) = self.machine(host) {
            m.again();
        }
        cx.notify();
    }

    /// Pair with the server whose link is pasted.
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

    /// Pair with the server `way` by `code` with the key kept as
    /// `kept`; `both` ways, if this Mac can be reached back.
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

    /// Change the servers paired with as `change` does, and show them so.
    pub(crate) fn change_servers(
        &mut self,
        change: impl FnOnce(&mut Servers) -> Result<(), String>,
    ) {
        if let Err(why) = Servers::change(&self.home, change) {
            self.trouble(crate::tr("Couldn't keep your machines"), Some(why), None);
        }
        self.read_servers();
    }

    /// The servers paired with, read again for Devices; one that does not
    /// read stays said there, in its banner, rather than told again each
    /// time it is read (the window told it once, as it opened).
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
