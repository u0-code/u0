//! The Browser tab (`SetBrowser.dc.html`): where a page you open shows,
//! which browser of yours "Open in your browser" uses, dev servers and
//! port forwarding, and the website data the Preview tab kept.

use std::path::PathBuf;

use gpui::{AnyElement, Context, SharedString, Window, prelude::*, rems};
use u0ui::{
    components::{Button, ButtonSize, ButtonVariant, alert_dialog::AlertDialog},
    u0::primitives::Stepper,
};

use super::srow::{SGroup, SRow, carbon_page};
use crate::{
    desk::Desk,
    fonts::Faces,
    settings::{DevServerOpen, PagesIn, Settings},
    ui,
};

impl Desk {
    /// The Browser tab.
    pub(super) fn browser_tab(
        &self,
        query: &str,
        faces: &Faces,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let defaults = Settings::default();
        let any_managed = [
            "open_pages",
            "cmd_click_urls",
            "browser",
            "dev_server",
            "forward_port",
        ]
        .into_iter()
        .any(|k| crate::policy::locked(k).is_some());
        let banner = self
            .carbon_settings_banner(super::Tab::Browser, cx)
            .or_else(|| any_managed.then(super::prefs::managed_banner));
        let forward_locked = self.settings_readonly(crate::hub::Host::HERE);
        let (desk_port, desk_port_reset) = (cx.entity(), cx.entity());
        let port_now = self.settings.forward_port;
        let port_def = defaults.forward_port;
        let forward_row = self
            .local_srow(
                "forward_port",
                crate::tr("First port for forwarding"),
                crate::tr("Forwarded ports on this Mac start here; a port in use takes the next."),
            )
            .keywords(["port", "forward", "localhost"])
            .modified(port_now != port_def, move |_, cx| {
                desk_port_reset.update(cx, |this, cx| {
                    this.settings.forward_port = port_def;
                    this.save_settings();
                    cx.notify();
                });
            })
            .control(
                Stepper::new("forward-port-stepper")
                    .value(f64::from(port_now))
                    .min(1024.)
                    .max(65535.)
                    .step(1.)
                    .width(rems(8.5))
                    .disabled(forward_locked)
                    .on_value_change(move |v, _, cx| {
                        let port = v.round().clamp(1024., 65535.) as u16;
                        desk_port.update(cx, |this, cx| {
                            this.settings.forward_port = port;
                            this.save_settings();
                            cx.notify();
                        });
                    }),
            );
        let forwarded_note = SRow::new(
            "dev-servers-remote",
            crate::tr("Dev servers on another Mac"),
        )
        .description(crate::tr(
            "Its port comes to this Mac over its own link; Preview and your browser load it from 127.0.0.1.",
        ))
        .control(
            ui::fine_mono(
                faces,
                format!("127.0.0.1:{}", self.settings.forward_port),
            )
            .text_color(crate::theme::text2()),
        );
        let desk_agents = cx.entity();
        let agents_row = SRow::new(
            "browser-agents-tools",
            crate::tr("Agents' browser tools"),
        )
        .description(crate::tr(
            "Set in each agent's own config (its MCP servers), not in u0. Agents never drive Preview.",
        ))
        .button(
            crate::tr("Open Agents"),
            ButtonVariant::Tertiary,
            move |window, cx| {
                desk_agents.update(cx, |this, cx| {
                    this.pick_settings_tab(super::Tab::Agents, window, cx);
                });
            },
        );
        let mut groups = vec![
            SGroup::new(crate::tr("Pages"), self.pages_rows(faces, &defaults, cx)).description(
                crate::tr(
                    "A dev server's address, a link, a local HTML file: whatever you open, from a reply, the terminal, Files or ⌘K.",
                ),
            ),
            SGroup::new(crate::tr("Your browser"), self.browsers(cx)).description(crate::tr(
                "Found on this Mac. The one picked is what Open in your browser opens, from Preview and everywhere else.",
            )),
            SGroup::new(
                crate::tr("Dev servers"),
                vec![
                    self.global_select_srow(
                        "dev_server",
                        "When a dev server starts",
                        "Its address and port show in Details › Servers either way.",
                        [
                            ("Show it in Preview", DevServerOpen::Show),
                            ("Open it in your browser", DevServerOpen::Open),
                            ("Do nothing", DevServerOpen::Ignore),
                        ],
                        self.settings.dev_server,
                        defaults.dev_server,
                        |s, v| s.dev_server = v,
                        false,
                        cx,
                    ),
                    forwarded_note,
                    forward_row,
                ],
            )
            .description(crate::tr(
                "A dev server a terminal or an agent starts. Details › Servers and the drawer list them.",
            )),
        ];
        #[cfg(target_os = "macos")]
        {
            groups.push(
                SGroup::new(
                    crate::tr("Preview's data"),
                    vec![self.website_data(window, cx)],
                )
                .description(crate::tr(
                    "Cookies, storage and cache the pages you opened kept, in a store of u0's own, apart from your browser's.",
                )),
            );
        }
        groups.push(
            SGroup::new(crate::tr("Agents"), vec![agents_row]).description(crate::tr(
                "An agent that needs a browser uses a tool of its own (for example Playwright) and the browser that tool starts.",
            )),
        );
        carbon_page(
            self.page_id("settings-browser"),
            super::Tab::Browser.title(),
            crate::tr(
                "Where a page you open shows: in u0's Preview, beside the thread, or in a browser of yours.",
            ),
            banner,
            groups,
            query,
            faces,
        )
    }

    fn pages_rows(&self, faces: &Faces, defaults: &Settings, cx: &mut Context<Self>) -> Vec<SRow> {
        let safari = (self.browsers.iter())
            .find(|b| b.id == "com.apple.Safari")
            .and_then(|b| b.version.clone());
        let engine = match safari {
            Some(v) => crate::tr_with("WebKit · Safari %{v}", &[("v", &v)]),
            None if cfg!(target_os = "macos") => crate::tr("WebKit, macOS's own"),
            None => crate::tr("None yet on this system"),
        };
        let desk_cmd = cx.entity();
        let desk_cmd_reset = cx.entity();
        let cmd_now = self.settings.cmd_click_urls;
        let cmd_def = defaults.cmd_click_urls;
        vec![
            self.global_segmented_srow(
                "open_pages",
                "Open pages in",
                "Preview shows pages in the right column.",
                [
                    ("u0's Preview", PagesIn::Preview),
                    ("Your browser", PagesIn::Browser),
                ],
                self.settings.open_pages,
                defaults.open_pages,
                |s, v| s.open_pages = v,
                false,
                cx,
            )
            .keywords(["Preview", "browser", "web view", "page"]),
            SRow::new("web-engine", crate::tr("Web engine"))
                .description(crate::tr(
                    "The system's own engine; without one, pages open in your browser.",
                ))
                .control(ui::text(faces, engine).text_color(crate::theme::text2())),
            self.local_srow(
                "cmd_click_urls",
                crate::tr("⌘-click a printed address"),
                crate::tr("Opens where pages open; ⌥⌘-click opens it in your browser."),
            )
            .modified(cmd_now != cmd_def, move |_, cx| {
                desk_cmd_reset.update(cx, |this, cx| {
                    this.settings.cmd_click_urls = cmd_def;
                    this.save_settings();
                    cx.notify();
                });
            })
            .switch(cmd_now, move |on, _, cx| {
                desk_cmd.update(cx, |this, cx| {
                    this.settings.cmd_click_urls = on;
                    this.save_settings();
                    cx.notify();
                });
            }),
        ]
    }

    /// The browsers on this Mac, as the settings dialog opened: the
    /// system's default first, then each other; active browser states
    /// "In use" in its subtitle.
    fn browsers(&self, cx: &mut Context<Self>) -> Vec<SRow> {
        let name = |app: &PathBuf| {
            app.file_stem()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        };
        let default = self.browsers.iter().find(|b| b.default);
        let mut rows = vec![self.browser_row(
            0,
            match default {
                Some(b) => crate::tr_with("System default · %{name}", &[("name", &name(&b.app))]),
                None => crate::tr("System default"),
            },
            crate::tr("What macOS opens links with"),
            None,
            cx,
        )];
        for (n, b) in self.browsers.iter().filter(|b| !b.default).enumerate() {
            rows.push(self.browser_row(
                n + 1,
                name(&b.app).into(),
                Desk::shown(&b.app).into(),
                Some(b.app.clone()),
                cx,
            ));
        }
        rows
    }

    /// The browser of row `n`, `app` (`None`: the system's default), and
    /// the way to use it.
    fn browser_row(
        &self,
        n: usize,
        title: SharedString,
        about: SharedString,
        app: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> SRow {
        let active = self.settings.browser == app;
        let line = if active {
            if app.is_none() {
                crate::tr("In use: what macOS opens links with")
            } else {
                crate::tr_with("In use · %{path}", &[("path", &about)])
            }
        } else {
            about
        };
        let row = SRow::new(SharedString::from(format!("browser-{n}")), title)
            .description(line)
            .policy_key("browser")
            .unreadable(self.settings_refused.is_some());
        if active {
            return row;
        }
        let desk = cx.entity();
        row.button(
            crate::tr("Use this browser"),
            ButtonVariant::Ghost,
            move |_, cx| {
                let app = app.clone();
                desk.update(cx, |this, cx| {
                    this.settings.browser = app;
                    this.save_settings();
                    cx.notify();
                });
            },
        )
    }

    /// The website data the pages kept, and Clear…, asked first.
    #[cfg(target_os = "macos")]
    fn website_data(&self, window: &mut Window, cx: &mut Context<Self>) -> SRow {
        let tx = self.tx.clone();
        let confirm_open = window.use_keyed_state("website-data-clear-confirm", cx, |_, _| false);
        let confirm_open_val = *confirm_open.read(cx);
        let confirm_open_chg = confirm_open.clone();
        let confirm_open_act = confirm_open;
        SRow::new("website-data", crate::tr("Website data"))
            .description(crate::tr(
                "Cookies, storage and cache, kept apart from your browser's.",
            ))
            .control(
                AlertDialog::new("website-data-clear-alert")
                    .open(confirm_open_val)
                    .on_open_change(move |open, _, cx| {
                        confirm_open_chg.update(cx, |s, cx| {
                            *s = open;
                            cx.notify();
                        });
                    })
                    .trigger(
                        Button::new("website-data-clear", crate::tr("Clear…"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm),
                    )
                    .title(crate::tr("Clear website data?"))
                    .description(crate::tr(
                        "Preview forgets all cookies, storage and cache. Your browser is untouched.",
                    ))
                    .action_text(crate::tr("Clear"))
                    .cancel_text(crate::tr("Cancel"))
                    .close_label(crate::tr("Close"))
                    .on_action(move |_, cx| {
                        confirm_open_act.update(cx, |s, cx| {
                            *s = false;
                            cx.notify();
                        });
                        crate::macos::clear_website_data(tx.clone());
                    }),
            )
    }
}
