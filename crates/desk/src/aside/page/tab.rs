//! The Preview tab with a page in it, as the `TerminalBrowser` and
//! `RightColumnStates` boards draw it in the 400 column: u0ui's narrow
//! `PreviewChrome` (its More a menu holding the viewport and the zoom),
//! u0ui's `PreviewStrip` naming the dev server, u0ui's `ForwardedPortNote`
//! for a port brought
//! from another Mac, then the page, or why it does not load
//! (`WebViewStates`); with none, the dev servers and the addresses opened
//! lately.

use gpui::{
    ClipboardItem, Context, Div, Entity, FontWeight, SharedString, canvas, div, prelude::*, px,
};
use gpui_webview::WebView;
use u0ui::{
    components::{
        AlertDialog, Button, ButtonSize, ButtonVariant, Empty, EmptyContent, EmptyDescription,
        EmptyHeader, EmptyMedia, EmptyTitle, MenuItem,
    },
    icons::{CarbonIcon, Icon},
    t3::workspace::{ForwardedPortNote, PreviewChrome, PreviewChromeTexts, PreviewStrip},
    tokens::{ColorRole, TypeStyle},
    typography::{Phrase, TypeStyled as _},
};

use super::{Page, VIEWPORTS, fit, one_server, openable};
use crate::aside::rules;
use crate::{
    desk::{Desk, runs::To},
    fonts::Faces,
    hub::{Host, Up},
    theme, ui,
};

impl Desk {
    /// Whether an administrator's policy disables in-app web views (`open_pages`
    /// locked to `PagesIn::Browser`).
    fn preview_policy_disabled(&self) -> bool {
        crate::policy::locked("open_pages").is_some()
            && self.settings.open_pages == crate::settings::PagesIn::Browser
    }

    /// The Preview tab on macOS: the address bar, and under it the page
    /// with the strip naming its server, or the servers to open.
    pub(in crate::aside) fn page_tab(&self, tab: Div, key: u64, cx: &mut Context<Self>) -> Div {
        let (d_clear_open, d_clear_act) = (cx.entity(), cx.entity());
        let tx = self.tx.clone();
        let clear_alert = AlertDialog::new("page-clear-data-alert")
            .open(self.web.confirm_clear_data)
            .on_open_change(move |open, _, cx| {
                if !open {
                    d_clear_open.update(cx, |d, cx| {
                        d.web.confirm_clear_data = false;
                        cx.notify();
                    });
                }
            })
            .title(crate::tr("Clear website data?"))
            .description(crate::tr(
                "Cookies, local storage, and cached files kept by Preview’s web views will be removed.",
            ))
            .cancel_text(crate::tr("Cancel"))
            .action_text(crate::tr("Clear data"))
            .on_action(move |_, cx| {
                d_clear_act.update(cx, |d, cx| {
                    d.web.confirm_clear_data = false;
                    cx.notify();
                });
                crate::macos::clear_website_data(tx.clone());
            });
        let page = self.web.pages.get(&key);
        let tab = tab
            .child(clear_alert)
            .child(self.address_bar(key, page, cx));
        if self.preview_policy_disabled() {
            return tab.child(self.policy_disabled_preview(page, cx));
        }
        if let Some(page) = page {
            let address = page.address.clone();
            if let Some(unreached) = &page.unreached {
                return tab.child(self.unreached(key, unreached, cx));
            }
            let tab = tab
                .child(
                    self.page_strip(key, &address, cx)
                        .answering(page.unreached.is_none()),
                )
                .children(self.forwarded_note(&address, cx));
            // Its webview is made once this frame is drawn.
            return match page.view.clone() {
                Some(view) => tab.child(self.page_view(view, page)),
                None => tab.child(div().flex_1()),
            };
        }
        tab.child(self.no_page(cx))
    }

    /// Empty/policy-blocked state (`WebViewStates`, "Previews are off on this Mac").
    fn policy_disabled_preview(&self, page: Option<&Page>, cx: &mut Context<Self>) -> Div {
        let desk = cx.entity();
        let addr = page
            .map(|p| p.address.clone())
            .or_else(|| self.web.lately.first().cloned())
            .unwrap_or_default();
        div()
            .flex_1()
            .min_h(px(0.))
            .px(px(24.))
            .pt(px(32.))
            .pb(px(24.))
            .overflow_hidden()
            .child(
                Empty::new()
                    .child(
                        EmptyMedia::new().child(
                            Icon::carbon(CarbonIcon::Locked)
                                .size_length(px(32.))
                                .color(theme::role(ColorRole::IconSecondary)),
                        ),
                    )
                    .child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(crate::tr("Previews are off on this Mac")))
                            .child(EmptyDescription::new(crate::tr(
                                "A policy set by your organization stops apps from using WKWebView. Pages you open go to your browser.",
                            ))),
                    )
                    .when(!addr.is_empty(), |e| {
                        e.child(
                            EmptyContent::new().child(
                                Button::new("policy-open-browser", crate::tr("Open in your browser"))
                                    .variant(ButtonVariant::Primary)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Launch)
                                    .on_click(move |_, _, cx| {
                                        let u = addr.clone();
                                        desk.update(cx, |d, cx| d.browse(&u, cx));
                                    }),
                            ),
                        )
                    }),
            )
    }

    /// The page's address bar (u0ui's `PreviewChrome`, narrow, as the 400
    /// column has it): back, forward, reload or stop, the address (typed,
    /// it opens), and More, the page's menu; your browser is in the strip
    /// under it.
    fn address_bar(&self, key: u64, page: Option<&Page>, cx: &mut Context<Self>) -> PreviewChrome {
        let desk = cx.entity();
        let address = page.map(|p| p.address.clone()).unwrap_or_default();
        let view = page.and_then(|p| p.view.clone());
        let (back, forward, loading) = view.as_ref().map_or((false, false, false), |v| {
            use wry::WebViewExtMacOS as _;
            let webkit = v.read(cx).raw().webview();
            // SAFETY: WebKit's view, read on the main thread it lives on.
            unsafe {
                (
                    webkit.canGoBack(),
                    webkit.canGoForward(),
                    webkit.isLoading(),
                )
            }
        });
        let mut chrome = PreviewChrome::new("page-chrome", address.clone())
            .narrow(true)
            .zoom(page.map_or(100, |p| (p.zoom * 100.).round() as u32))
            .secure(page.is_some_and(|p| p.address.starts_with("https:")))
            .loading(loading)
            .can_back(back)
            .can_forward(forward)
            .texts(PreviewChromeTexts {
                back: crate::tr("Back"),
                forward: crate::tr("Forward"),
                reload: crate::tr("Reload"),
                stop: crate::tr("Stop"),
                address: crate::tr("Address"),
                viewport: crate::tr("Viewport"),
                open_external: crate::tr("Open in your browser"),
                more: crate::tr("More actions"),
            })
            .more_menu(self.page_menu(key, cx))
            .on_navigate({
                let desk = desk.clone();
                move |typed, _, cx| desk.update(cx, |d, cx| d.navigate(key, &typed, cx))
            });
        if let Some(field) = page
            .and_then(|p| p.field.as_ref())
            .or(self.web.empty_field.as_ref())
        {
            chrome = chrome.address(field);
        }
        if let Some(view) = view {
            let (back, forward, stop) = (view.clone(), view.clone(), view);
            chrome = chrome
                // WebKit's own history, not the page's `history`, which
                // the page may have redefined.
                .on_back(move |_, cx| {
                    use wry::WebViewExtMacOS as _;
                    // SAFETY: on the main thread WebKit's view lives on.
                    drop(unsafe { back.read(cx).raw().webview().goBack() });
                })
                .on_forward(move |_, cx| {
                    use wry::WebViewExtMacOS as _;
                    // SAFETY: on the main thread WebKit's view lives on.
                    drop(unsafe { forward.read(cx).raw().webview().goForward() });
                })
                .on_reload({
                    let desk = desk.clone();
                    move |_, cx| desk.update(cx, |d, cx| d.reload_page(key, false, cx))
                })
                .on_stop(move |_, cx| {
                    use wry::WebViewExtMacOS as _;
                    // SAFETY: on the main thread WebKit's view lives on.
                    unsafe { stop.read(cx).raw().webview().stopLoading() }
                });
        }
        chrome
    }

    /// More's menu (`RightColumnStates`, "More, above the page"): what to
    /// do with the page, then its viewport and zoom, and clearing site data,
    /// wired in both empty and loaded states.
    fn page_menu(&self, key: u64, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let desk = cx.entity();
        let page = self.web.pages.get(&key);
        let has_page = page.is_some();
        let address = page.map(|p| p.address.clone()).unwrap_or_default();
        let unshown = page.is_none_or(|p| p.view.is_none() || p.unreached.is_some());
        let zoom_pct = page.map_or(100, |p| (p.zoom * 100.).round() as u32);
        let address_field = page
            .and_then(|p| p.field.clone())
            .or_else(|| self.web.empty_field.clone());

        let names: Vec<SharedString> = VIEWPORTS.iter().map(|(n, _)| crate::tr(n)).collect();
        let viewport = MenuItem::radio_group(crate::tr("Viewport"), names)
            .selected_item(Some(self.web.viewport))
            .on_select_item({
                let desk = desk.clone();
                move |n, _, cx| {
                    desk.update(cx, |d, cx| {
                        d.web.viewport = n;
                        cx.notify();
                    });
                }
            });
        let zoom = |label: &str, by: i32| {
            let desk = desk.clone();
            MenuItem::item(crate::tr(label))
                .disabled(!has_page)
                .on_select(move |_, cx| desk.update(cx, |d, cx| d.zoom_page(key, by, cx)))
        };
        // The browser it opens in, by name, as the board's `Safari`: the
        // one chosen in Settings › Browser, else the system's, once known.
        let mut browse = MenuItem::item(crate::tr("Open in your browser"));
        if let Some(name) = self
            .settings
            .browser
            .as_ref()
            .or_else(|| self.browsers.iter().find(|b| b.default).map(|b| &b.app))
            .and_then(|app| app.file_stem())
        {
            browse = browse.shortcut(name.to_string_lossy().into_owned());
        }

        let (copied, opened) = (address.clone(), address);
        let d_clear = desk.clone();
        let mut items = vec![
            MenuItem::item(crate::tr("Reload"))
                .shortcut("⌘R")
                .disabled(!has_page)
                .on_select({
                    let desk = desk.clone();
                    move |_, cx| desk.update(cx, |d, cx| d.reload_page(key, false, cx))
                }),
            MenuItem::item(crate::tr("Reload, skipping the cache"))
                .shortcut("⇧⌘R")
                .disabled(!has_page)
                .on_select({
                    let desk = desk.clone();
                    move |_, cx| desk.update(cx, |d, cx| d.reload_page(key, true, cx))
                }),
            MenuItem::item(crate::tr("Open an address…"))
                .shortcut("⌘L")
                .disabled(address_field.is_none())
                .on_select(move |window, cx| {
                    if let Some(field) = &address_field {
                        field.focus(window, cx);
                    }
                }),
            MenuItem::item(crate::tr("Copy address"))
                .disabled(!has_page)
                .on_select(move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                }),
            // A file page is yours, not your browser's.
            browse
                .disabled(!has_page || rules::for_browser(&opened).is_none())
                .on_select({
                    let desk = desk.clone();
                    move |_, cx| desk.update(cx, |d, cx| d.browse(&opened, cx))
                }),
            MenuItem::divider(),
            // The page as WebKit draws it, beside what you write: only
            // while one is shown.
            MenuItem::item(crate::tr("Add a screenshot to the chat"))
                .disabled(unshown)
                .on_select({
                    let desk = desk.clone();
                    move |_, cx| desk.update(cx, |d, cx| d.shoot_page(key, cx))
                }),
            MenuItem::item(crate::tr("Viewport"))
                .shortcut(
                    VIEWPORTS
                        .get(self.web.viewport)
                        .map_or_else(SharedString::default, |(name, _)| crate::tr(name)),
                )
                .submenu([viewport]),
            MenuItem::item(crate::tr("Zoom"))
                .shortcut(format!("{zoom_pct}%"))
                .disabled(!has_page)
                .submenu([
                    zoom("Zoom in", 1),
                    zoom("Zoom out", -1),
                    zoom("Actual size", 0),
                ]),
            MenuItem::divider(),
            MenuItem::item(crate::tr("Clear this site’s data…")).on_select(move |_, cx| {
                d_clear.update(cx, |d, cx| {
                    d.web.confirm_clear_data = true;
                    cx.notify();
                });
            }),
        ];
        if has_page {
            items.push(MenuItem::divider());
            items.push(
                MenuItem::item(crate::tr("Close the page")).on_select(move |_, cx| {
                    desk.update(cx, |d, cx| {
                        d.web.pages.remove(&key);
                        cx.notify();
                    });
                }),
            );
        }
        items
    }

    /// The strip under the address bar (u0ui's `PreviewStrip`): the dev
    /// server the page is of, its menu switching to another, the machine
    /// it runs on, and your browser.
    fn page_strip(&self, key: u64, address: &str, cx: &mut Context<Self>) -> PreviewStrip {
        let desk = cx.entity();
        let servers = self.dev_servers();
        let at = servers.iter().position(|s| one_server(&s.url, address));
        let strip = if let Some(s) = at.map(|n| &servers[n]) {
            PreviewStrip::new("page-strip", s.title.clone(), s.port()).machine(s.machine.clone())
        } else {
            let url = url::Url::parse(address).ok();
            PreviewStrip::new(
                "page-strip",
                url.as_ref()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_else(|| address.to_owned()),
                url.as_ref().and_then(url::Url::port),
            )
            .machine(crate::tr("This Mac"))
        };
        // Each server by its name, and under it `pnpm dev · localhost:5173
        // · This Mac`, its address as code; its dot green, red for the one
        // shown while nothing answers there.
        let unreached = self
            .web
            .pages
            .get(&key)
            .is_some_and(|p| p.unreached.is_some());
        let names: Vec<SharedString> = servers.iter().map(|s| s.title.clone().into()).collect();
        let details: Vec<Phrase> = servers
            .iter()
            .map(|s| {
                let at = url::Url::parse(&s.printed).ok().and_then(|u| {
                    let port = u.port_or_known_default()?;
                    Some(format!("{}:{port}", u.host_str()?))
                });
                let line = [s.command.clone(), at.clone(), Some(s.machine.clone())]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" \u{00b7} ");
                Phrase::marking(&line, at.as_deref().unwrap_or_default())
            })
            .collect();
        let dots: Vec<_> = (0..servers.len())
            .map(|n| {
                Some(if unreached && Some(n) == at {
                    ColorRole::SupportError
                } else {
                    ColorRole::SupportSuccess
                })
            })
            .collect();
        let targets: Vec<_> = servers.into_iter().map(|s| (s.host, s.printed)).collect();
        let menu = MenuItem::radio_group(crate::tr("Dev servers your terminals printed"), names)
            .option_details(details)
            .option_dots(dots)
            .selected_item(at)
            .on_select_item({
                let desk = desk.clone();
                move |n, _, cx| {
                    if let Some((host, printed)) = targets.get(n).cloned() {
                        desk.update(cx, |d, cx| {
                            d.open_address(host, printed, To::Preview(key), cx);
                        });
                    }
                }
            });
        // Then the page's address field, to type another over it.
        let typed = self
            .web
            .pages
            .get(&key)
            .and_then(|p| p.field.clone())
            .map(|field| {
                MenuItem::item(crate::tr("Open an address…"))
                    .detail(crate::tr("A URL, or a local HTML file"))
                    .on_select(move |window, cx| field.focus(window, cx))
            });
        let items = std::iter::once(menu).chain(
            typed
                .into_iter()
                .flat_map(|item| [MenuItem::divider(), item]),
        );
        let strip = strip
            .servers(crate::tr("Dev servers your terminals printed"), items)
            .heading(true);
        // A file page is yours, not your browser's.
        match rules::for_browser(address) {
            Some(url) => strip.action(crate::tr("Open in your browser"), move |_, cx| {
                desk.update(cx, |d, cx| d.browse(url.as_str(), cx));
            }),
            None => strip,
        }
    }

    /// Under the strip, for a page of a server on another Mac
    /// (`RightColumnStates`' `.pv-fwd`, u0ui's `ForwardedPortNote`): that
    /// its port is brought here, its address as code, and Stop, which ends
    /// that.
    fn forwarded_note(&self, address: &str, cx: &mut Context<Self>) -> Option<ForwardedPortNote> {
        let s = self
            .dev_servers()
            .into_iter()
            .find(|s| s.forwarded.is_some() && one_server(&s.url, address))?;
        let (there, here) = s.forwarded?;
        let (desk, host) = (cx.entity(), s.host);
        let text = crate::tr_with(
            "Port %{there} on %{machine}, forwarded to 127.0.0.1:%{here} on this Mac over its own signed link. Your browser opens the same address.",
            &[("there", &there), ("machine", &s.machine), ("here", &here)],
        );
        let note = Phrase::marking(&text, &format!("127.0.0.1:{here}"));
        Some(ForwardedPortNote::new("page-forwarded", note).action(
            crate::tr("Stop"),
            move |_, cx| {
                desk.update(cx, |d, cx| d.stop_forward(host, there, cx));
            },
        ))
    }

    /// In the page's place while nothing answers at its address (`WebViewStates`
    /// "The page does not load" and "Another Mac’s port, no longer forwarded").
    fn unreached(&self, key: u64, address: &str, cx: &mut Context<Self>) -> Div {
        let desk = cx.entity();
        let url = url::Url::parse(address).ok();
        let port = url.as_ref().and_then(url::Url::port_or_known_default);
        let host = url
            .as_ref()
            .and_then(|u| u.host_str().map(str::to_owned))
            .unwrap_or_default();
        let at = port.map_or_else(|| host.clone(), |p| format!("{host}:{p}"));

        // Lost paired host whose port was forwarded to `127.0.0.1:<port>`.
        let lost = port.and_then(|local_port| {
            self.machines.iter().find_map(|m| {
                if m.host == Host::HERE || !matches!(m.up, Up::Lost(_)) {
                    return None;
                }
                let fwd = m.forwards.iter().find(|f| f.port == local_port)?;
                let server = self
                    .dev_servers()
                    .into_iter()
                    .find(|s| one_server(&s.url, address))
                    .map(|s| match s.command {
                        Some(cmd) => format!("{} \u{00b7} {cmd}", s.title),
                        None => s.title,
                    });
                Some((m.name.clone(), fwd.there, fwd.port, m.lost_since, server))
            })
        });

        if let Some((machine, there, here, lost_since, server)) = lost {
            let local_at = format!("127.0.0.1:{here}");
            let when = lost_since.map(|t| crate::when::clock(t, self.settings.twelve));
            let summary = match &when {
                Some(t) => crate::tr_with(
                    "%{local} was %{machine}’s port %{port}, forwarded over its signed link. The link dropped at %{time}; u0 tries again on its own.",
                    &[
                        ("local", &local_at),
                        ("machine", &machine),
                        ("port", &there),
                        ("time", t),
                    ],
                ),
                None => crate::tr_with(
                    "%{local} was %{machine}’s port %{port}, forwarded over its signed link. The link dropped; u0 tries again on its own.",
                    &[
                        ("local", &local_at),
                        ("machine", &machine),
                        ("port", &there),
                    ],
                ),
            };
            let facts = div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .when_some(server, |f, srv| {
                    f.child(Self::wv_fact(&crate::tr("Server"), &srv))
                })
                .when_some(when, |f, t| {
                    f.child(Self::wv_fact(&crate::tr("Last seen"), &t))
                });
            return div()
                .flex_1()
                .min_h(px(0.))
                .px(px(24.))
                .pt(px(32.))
                .pb(px(24.))
                .overflow_hidden()
                .child(
                    Empty::new()
                        .child(
                            EmptyMedia::new().child(
                                Icon::carbon(CarbonIcon::ErrorFilled)
                                    .size_length(px(32.))
                                    .color(theme::role(ColorRole::SupportError)),
                            ),
                        )
                        .child(
                            EmptyHeader::new()
                                .child(EmptyTitle::new(crate::tr_with(
                                    "%{machine} is out of reach",
                                    &[("machine", &machine)],
                                )))
                                .child(EmptyDescription::new(summary)),
                        )
                        .child(facts)
                        .child(
                            EmptyContent::new().child(
                                Button::new(
                                    "page-reach-again",
                                    crate::tr_with(
                                        "Reach %{machine} again",
                                        &[("machine", &machine)],
                                    ),
                                )
                                .variant(ButtonVariant::Primary)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::Renew)
                                .on_click(move |_, _, cx| {
                                    desk.update(cx, |d, cx| d.reload_page(key, false, cx));
                                }),
                            ),
                        ),
                );
        }

        let brought = self
            .dev_servers()
            .into_iter()
            .find(|s| one_server(&s.url, address))
            .and_then(|s| Some((s.forwarded?.0, s.machine)));

        let scripts = self
            .session()
            .map(|s| s.scripts.clone())
            .unwrap_or_default();
        let ended_term = self.session_terminals().into_iter().find(|t| {
            t.ended.is_some()
                && (crate::desk::runs::address(&t.text()).is_some_and(|u| one_server(&u, address))
                    || t.script.as_ref().is_some_and(|name| {
                        scripts.iter().any(|s| {
                            &s.name == name
                                && s.preview.as_deref().is_some_and(|p| one_server(p, address))
                        })
                    }))
        });

        let matched_script = scripts
            .iter()
            .find(|s| {
                s.preview.as_deref().is_some_and(|p| one_server(p, address))
                    || ended_term
                        .and_then(|t| t.script.as_ref())
                        .is_some_and(|n| n == &s.name)
            })
            .or_else(|| scripts.iter().find(|s| s.name == "dev"))
            .map(|s| (s.name.clone(), s.command.clone()));

        let why = match brought {
            Some((there, machine)) => crate::tr_with(
                "Nothing answered on port %{port} of %{machine}. Is its dev server running?",
                &[("port", &there), ("machine", &machine)],
            ),
            None => match ended_term {
                Some(t) => {
                    let t_name = t.script.clone().unwrap_or_else(|| t.title.clone());
                    match self
                        .web
                        .ended_at
                        .get(&t.id)
                        .map(|at| crate::when::clock(*at, self.settings.twelve))
                    {
                        Some(time) => crate::tr_with(
                            "Is the dev server running? Nothing answered on port %{port} on This Mac. Its terminal, %{name}, exited at %{time}.",
                            &[
                                ("port", &port.unwrap_or_default()),
                                ("name", &t_name),
                                ("time", &time),
                            ],
                        ),
                        None => crate::tr_with(
                            "Is the dev server running? Nothing answered on port %{port} on This Mac. Its terminal, %{name}, exited.",
                            &[("port", &port.unwrap_or_default()), ("name", &t_name)],
                        ),
                    }
                }
                None => crate::tr_with(
                    "Is the dev server running? Nothing answered on port %{port} on This Mac.",
                    &[("port", &port.unwrap_or_default())],
                ),
            },
        };

        let acts = if let Some((script_name, script_cmd)) = matched_script {
            let (d_run, d_try) = (desk.clone(), desk);
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .child(
                    Button::new(
                        "page-run-script",
                        crate::tr_with("Run %{script}", &[("script", &script_cmd)]),
                    )
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Terminal)
                    .on_click(move |_, window, cx| {
                        let name = script_name.clone();
                        d_run.update(cx, |d, cx| {
                            d.run_script(&name, window, cx);
                            d.reload_when_ready(key);
                        });
                    }),
                )
                .child(
                    Button::new("page-again", crate::tr("Try again"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Renew)
                        .on_click(move |_, _, cx| {
                            d_try.update(cx, |d, cx| d.reload_page(key, false, cx));
                        }),
                )
        } else {
            div().flex().flex_col().items_start().gap(px(8.)).child(
                Button::new("page-again", crate::tr("Try again"))
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Renew)
                    .on_click(move |_, _, cx| {
                        desk.update(cx, |d, cx| d.reload_page(key, false, cx));
                    }),
            )
        };

        div()
            .flex_1()
            .min_h(px(0.))
            .px(px(24.))
            .pt(px(32.))
            .pb(px(24.))
            .overflow_hidden()
            .child(
                Empty::new()
                    .child(
                        EmptyMedia::new().child(
                            Icon::carbon(CarbonIcon::ErrorFilled)
                                .size_length(px(32.))
                                .color(theme::role(ColorRole::SupportError)),
                        ),
                    )
                    .child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(crate::tr_with(
                                "Can't reach %{address}",
                                &[("address", &at)],
                            )))
                            .child(EmptyDescription::new(why)),
                    )
                    .child(EmptyContent::new().child(acts)),
            )
    }

    fn wv_fact(label: &str, value: &str) -> Div {
        div()
            .flex()
            .items_baseline()
            .gap(px(12.))
            .child(
                div()
                    .w(px(88.))
                    .flex_none()
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(label.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextPrimary))
                    .child(value.to_owned()),
            )
    }

    /// The page, laid out at the viewport chosen: as wide as the column, or
    /// as the device's width and zoomed down where the column is narrower;
    /// then zoomed as you set it.
    fn page_view(&self, view: Entity<WebView>, page: &Page) -> Div {
        let viewport = self.web.viewport;
        let (zoomed, yours) = (view.clone(), page.zoom);
        let fitted = canvas(
            move |bounds, _, cx| {
                let zoom = fit(viewport, f32::from(bounds.size.width)) * yours;
                let page = zoomed.read(cx);
                if (page.zoom() - zoom).abs() > f64::EPSILON {
                    let _ = page.set_zoom(zoom);
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .relative()
            .flex()
            .flex_1()
            .min_h(px(0.))
            .justify_center()
            .bg(theme::role(ColorRole::Layer02))
            .child(fitted)
            .child(
                div()
                    .h_full()
                    .w_full()
                    .when_some(VIEWPORTS.get(viewport).and_then(|v| v.1), |d, width| {
                        d.max_w(px(width))
                    })
                    .child(view),
            )
    }

    /// An address typed in the bar: opened here when it is a page's.
    fn navigate(&mut self, key: u64, typed: &str, cx: &mut Context<Self>) {
        match openable(typed) {
            Some(url) => self.show_page(key, url.as_str(), true, cx),
            None => self.trouble(
                crate::tr_with(
                    "%{address} is not a web address or a file of yours",
                    &[("address", &typed)],
                ),
                None,
                None,
            ),
        }
    }

    /// Persistent `.fv-serve` floating card (`FileViewers`, "Preview · stays at
    /// hand while you switch threads") when another session has an open live
    /// dev-server preview and the current session does not.
    pub(in crate::aside) fn other_thread_serve_card(
        &self,
        faces: &Faces,
        cur_key: u64,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let (other_key, other_page) = self.web.pages.iter().find(|(k, p)| {
            **k != cur_key && !self.web.dismissed_serve.contains(*k) && p.unreached.is_none()
        })?;
        let other_key = *other_key;
        let other_sess = self.sessions.at(other_key)?;
        let address = other_page.address.clone();
        let parsed = url::Url::parse(&address).ok()?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        let host_port = match parsed.port() {
            Some(p) => format!("{}:{p}", parsed.host_str()?),
            None => parsed.host_str()?.to_owned(),
        };
        let project = other_sess.meta.project.file_name().map_or_else(
            || Desk::shown(&other_sess.meta.project),
            |n| n.to_string_lossy().into_owned(),
        );
        let term = self.drawer.terminals.iter().find(|t| {
            t.session == other_key
                && t.ended.is_none()
                && crate::desk::runs::address(&t.text()).is_some_and(|u| one_server(&u, &address))
        });
        let script = term.and_then(|t| {
            let name = t.script.as_ref()?;
            other_sess.scripts.iter().find(|s| &s.name == name)
        });
        let served_by = match (script, term) {
            (Some(sc), Some(t)) => crate::tr_with(
                "%{cmd} in terminal %{name}",
                &[
                    ("cmd", &sc.command),
                    ("name", &t.script.as_deref().unwrap_or(&t.title)),
                ],
            )
            .to_string(),
            (None, Some(t)) => {
                crate::tr_with("terminal %{name}", &[("name", &t.title)]).to_string()
            }
            _ => other_sess.meta.title.clone(),
        };
        let machine = self
            .machine(other_sess.host)
            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
        let here_line = if other_sess.host == Host::HERE {
            crate::tr("Its own port; nothing is forwarded")
        } else {
            crate::tr("Forwarded over its signed link")
        };

        let desk = cx.entity();
        let (d_close, d_show, d_browse) = (desk.clone(), desk.clone(), desk);
        let (show_addr, browse_addr) = (address.clone(), address);

        Some(
            div()
                .flex_none()
                .p(px(12.))
                .border_t_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .bg(theme::role(ColorRole::Layer01))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .bg(theme::role(ColorRole::Layer02))
                        .border_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .min_h(px(36.))
                                .pl(px(12.))
                                .pr(px(4.))
                                .border_b_1()
                                .border_color(theme::role(ColorRole::BorderSubtle01))
                                .child(
                                    Icon::carbon(CarbonIcon::Earth)
                                        .size_length(px(16.))
                                        .color(theme::role(ColorRole::IconSecondary)),
                                )
                                .child(
                                    ui::mono(faces, host_port)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .type_style(TypeStyle::Code01)
                                        .text_color(theme::role(ColorRole::TextPrimary)),
                                )
                                .child(
                                    ui::one_line(
                                        ui::text(faces, project)
                                            .type_style(TypeStyle::Label01)
                                            .text_color(theme::role(ColorRole::TextSecondary)),
                                    )
                                    .flex_1()
                                    .min_w(px(0.)),
                                )
                                .child(
                                    Button::new("fv-serve-close", crate::tr("Close"))
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Sm)
                                        .icon(CarbonIcon::Close)
                                        .icon_only(true)
                                        .on_click(move |_, _, cx| {
                                            d_close.update(cx, |d, cx| {
                                                d.web.dismissed_serve.insert(other_key);
                                                cx.notify();
                                            });
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .px(px(12.))
                                .py(px(8.))
                                .child(Self::wv_fact(&crate::tr("Served by"), &served_by))
                                .child(Self::wv_fact(&crate::tr("On"), &machine))
                                .child(Self::wv_fact(&crate::tr("Here"), &here_line)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.))
                                .px(px(12.))
                                .pb(px(10.))
                                .child(
                                    Button::new("fv-serve-show", crate::tr("Show in Preview"))
                                        .variant(ButtonVariant::Primary)
                                        .size(ButtonSize::Sm)
                                        .on_click(move |_, _, cx| {
                                            let u = show_addr.clone();
                                            d_show.update(cx, |d, cx| {
                                                d.show_page(cur_key, &u, false, cx);
                                            });
                                        }),
                                )
                                .child(
                                    Button::new(
                                        "fv-serve-browser",
                                        crate::tr("Open in your browser"),
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Launch)
                                    .on_click(
                                        move |_, _, cx| {
                                            let u = browse_addr.clone();
                                            d_browse.update(cx, |d, cx| d.browse(&u, cx));
                                        },
                                    ),
                                ),
                        ),
                ),
        )
    }
}
