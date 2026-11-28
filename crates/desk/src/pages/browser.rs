//! The Browser tab (the `SetBrowser` board): where a page you open shows,
//! which browser of yours "Open in your browser" uses, and the website
//! data the Preview tab's pages kept.

use std::path::PathBuf;

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use u0ui::{
    components::{Button, ButtonSize, ButtonVariant, form::FieldSize, input::Input as CarbonInput},
    theme::LayerLevel,
};

use super::srow::{SGroup, SRow, carbon_page};
use crate::{
    desk::Desk,
    fonts::Faces,
    settings::{PagesIn, Settings},
    ui,
};

impl Desk {
    /// The Browser tab.
    pub(super) fn browser_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let defaults = Settings::default();
        let any_managed = ["open_pages", "cmd_click_urls", "browser"]
            .into_iter()
            .any(|k| crate::policy::locked(k).is_some());
        let banner = self
            .carbon_settings_banner(super::Tab::Browser, cx)
            .or_else(|| any_managed.then(super::prefs::managed_banner));
        let forward_locked = self.settings_readonly(crate::hub::Host::HERE);
        let mut groups = vec![
            SGroup::new(crate::tr("Pages"), self.pages_rows(faces, &defaults, cx)),
            SGroup::new(
                crate::tr("Dev servers"),
                vec![
                    self.local_srow(
                        "forward_port",
                        crate::tr("First port for forwarding"),
                        crate::tr("Another Mac's dev server opens here on it, or the next free."),
                    )
                    .keywords(["port", "forward", "localhost"])
                    .control(
                        div().w(px(120.)).font_family(faces.mono.clone()).child(
                            CarbonInput::new("forward-port", &self.pages.forward_port)
                                .layer(LayerLevel::Two)
                                .size(FieldSize::Sm)
                                .disabled(forward_locked),
                        ),
                    ),
                ],
            ),
            SGroup::new(crate::tr("Your browser"), self.browsers(faces, cx)),
        ];
        #[cfg(target_os = "macos")]
        {
            groups.push(SGroup::new(
                crate::tr("Preview's data"),
                vec![self.website_data()],
            ));
        }
        carbon_page(
            "settings-browser",
            super::Tab::Browser.title(),
            crate::tr("Dev servers, links and HTML files open in u0's web view or your browser."),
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
    /// system's default first, then each other, the one in use said so.
    fn browsers(&self, faces: &Faces, cx: &mut Context<Self>) -> Vec<SRow> {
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
            faces,
            cx,
        )];
        for (n, b) in self.browsers.iter().filter(|b| !b.default).enumerate() {
            rows.push(self.browser_row(
                n + 1,
                name(&b.app).into(),
                Desk::shown(&b.app).into(),
                Some(b.app.clone()),
                faces,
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
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> SRow {
        let row = SRow::new(SharedString::from(format!("browser-{n}")), title)
            .description(about)
            .policy_key("browser")
            .unreadable(self.settings_refused.is_some());
        if self.settings.browser == app {
            return row.control(ui::text(faces, crate::tr("In use")));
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
    fn website_data(&self) -> SRow {
        let tx = self.tx.clone();
        SRow::new("website-data", crate::tr("Website data"))
            .description(crate::tr(
                "Cookies, storage and cache, kept apart from your browser's.",
            ))
            .control(
                Button::new("website-data-clear", crate::tr("Clear…"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(move |_, window, cx| {
                        use gpui::component::WindowExt as _;
                        let tx = tx.clone();
                        window.open_alert_dialog(cx, move |alert, _, _| {
                            let tx = tx.clone();
                            alert
                                .title(crate::tr("Clear website data?"))
                                .description(crate::tr(
                                    "Preview forgets all cookies, storage and cache. Your browser is untouched.",
                                ))
                                .ok_text(crate::tr("Clear"))
                                .show_cancel(true)
                                .on_ok(move |_, _, _| {
                                    crate::macos::clear_website_data(tx.clone());
                                    true
                                })
                        });
                    }),
            )
    }
}
