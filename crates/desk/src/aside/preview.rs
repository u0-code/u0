//! The Preview tab (`TerminalBrowser` and `RightColumnStates` boards): with
//! no page open, the dev servers the session's terminals printed, to open;
//! on macOS, a page you opened, in the system's webview (`page`), under its
//! address bar and a strip naming its server.

use gpui::{Context, Div, div, prelude::*};
use u0ui::t3::workspace::{LocalServer, PreviewEmptyState, PreviewEmptyTexts};

use crate::desk::Desk;

impl Desk {
    /// Whether an administrator's policy disables in-app web views (`open_pages`
    /// locked to `PagesIn::Browser`).
    pub(crate) fn preview_policy_disabled(&self) -> bool {
        crate::policy::locked("open_pages").is_some()
            && self.settings.open_pages == crate::settings::PagesIn::Browser
    }

    /// The Preview tab: the page opened in it, or the dev servers to open.
    pub(super) fn preview_tab(&self, cx: &mut Context<Self>) -> Div {
        let tab = div().flex().flex_col().flex_1().min_h(gpui::px(0.));
        #[cfg(target_os = "macos")]
        if let Some(key) = self.current {
            return self.page_tab(tab, key, cx);
        }
        #[cfg(not(target_os = "macos"))]
        let tab = tab.child(self.missing_webview_banner(cx));
        tab.child(self.no_page(cx))
    }

    /// On Windows and Linux before a system webview backend is wired: explain
    /// what is missing (`WebView2` / `WebKitGTK`), how to install it, and offer
    /// opening in the system browser (`WebViewStates`).
    #[cfg(not(target_os = "macos"))]
    fn missing_webview_banner(&self, cx: &mut Context<Self>) -> Div {
        use gpui::{ClipboardItem, px};
        use u0ui::{
            components::{
                Button, ButtonSize, ButtonVariant, Empty, EmptyContent, EmptyDescription,
                EmptyHeader, EmptyMedia, EmptyTitle,
            },
            icons::{CarbonIcon, Icon},
            tokens::{ColorRole, TypeStyle},
            typography::TypeStyled as _,
        };

        let desk = cx.entity();
        let fallback_url = self
            .dev_servers()
            .into_iter()
            .next()
            .map(|s| s.printed)
            .or_else(|| self.web.lately.first().cloned());

        let (title, desc) = if cfg!(target_os = "windows") {
            (
                crate::tr("Previews need Microsoft’s WebView2 (about 2 MB)"),
                crate::tr(
                    "u0 shows pages with the web view Windows provides, and brings no engine of its own. Once it is installed, every app on this PC shares it, and Windows Update keeps it current.",
                ),
            )
        } else {
            (
                crate::tr("Previews need WebKitGTK"),
                crate::tr("Install it with your package manager in a terminal, then reload."),
            )
        };

        let cmds = (!cfg!(target_os = "windows")).then(|| {
            let managers = [
                (
                    "Ubuntu, Debian · apt",
                    "sudo apt install libwebkit2gtk-4.1-0",
                ),
                ("Fedora · dnf", "sudo dnf install webkit2gtk4.1"),
                ("Arch · pacman", "sudo pacman -S webkit2gtk-4.1"),
            ];
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .w_full()
                .children(managers.into_iter().map(|(label, cmd)| {
                    let copied = cmd.to_owned();
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .px(px(10.))
                        .py(px(6.))
                        .bg(crate::theme::role(ColorRole::Layer02))
                        .border_1()
                        .border_color(crate::theme::role(ColorRole::BorderSubtle01))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w(px(0.))
                                .child(
                                    div()
                                        .type_style(TypeStyle::Label01)
                                        .text_color(crate::theme::role(ColorRole::TextSecondary))
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .type_style(TypeStyle::Code01)
                                        .text_color(crate::theme::role(ColorRole::TextPrimary))
                                        .child(cmd),
                                ),
                        )
                        .child(
                            Button::new(cmd, crate::tr("Copy"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::Copy)
                                .icon_only(true)
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        copied.clone(),
                                    ));
                                }),
                        )
                }))
        });

        let d_ms = desk.clone();
        let acts = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .when(cfg!(target_os = "windows"), |d| {
                d.child(
                    Button::new("wv-get-ms", crate::tr("Get it from Microsoft"))
                        .variant(ButtonVariant::Secondary)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Launch)
                        .on_click(move |_, _, cx| {
                            d_ms.update(cx, |this, cx| {
                                this.browse(
                                    "https://go.microsoft.com/fwlink/p/?LinkId=2124703",
                                    cx,
                                );
                            });
                        }),
                )
            })
            .when_some(fallback_url, |d, u| {
                d.child(
                    Button::new("wv-open-browser", crate::tr("Open in your browser instead"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Launch)
                        .on_click(move |_, _, cx| {
                            let target = u.clone();
                            desk.update(cx, |this, cx| this.browse(&target, cx));
                        }),
                )
            });

        div()
            .flex_none()
            .px(px(24.))
            .pt(px(24.))
            .pb(px(16.))
            .border_b_1()
            .border_color(crate::theme::role(ColorRole::BorderSubtle01))
            .child(
                Empty::new()
                    .child(
                        EmptyMedia::new().child(
                            Icon::carbon(CarbonIcon::WarningAltFilled)
                                .size_length(px(32.))
                                .color(crate::theme::role(ColorRole::SupportWarning)),
                        ),
                    )
                    .child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(title))
                            .child(EmptyDescription::new(desc)),
                    )
                    .children(cmds)
                    .child(EmptyContent::new().child(acts)),
            )
    }

    /// With no page open: the dev servers to open, as cards, each opened
    /// here where u0 can show a page, else in your browser.
    pub(super) fn no_page(&self, cx: &mut Context<Self>) -> PreviewEmptyState {
        let (d_srv, d_rec) = (cx.entity(), cx.entity());
        let to = self.pages_to();
        let servers = self.dev_servers();
        let lately = self.web.lately.clone();
        let cards: Vec<LocalServer> = servers
            .iter()
            .map(|s| LocalServer::new(s.port().unwrap_or_default(), s.title.clone()))
            .collect();
        let body = if cfg!(target_os = "macos") {
            crate::tr(
                "Open an address above, or run a dev server in a terminal: what it prints shows here.",
            )
        } else {
            crate::tr("Dev servers your terminals print open in your browser.")
        };
        PreviewEmptyState::new("preview-empty")
            .servers(cards)
            .recent(lately.clone())
            .texts(PreviewEmptyTexts {
                title: crate::tr("No preview yet"),
                body,
                servers: crate::tr("Local servers"),
                recent: crate::tr("Recently used"),
            })
            .on_server(move |n, _, cx| {
                if let Some(s) = servers.get(n) {
                    let (host, printed) = (s.host, s.printed.clone());
                    d_srv.update(cx, |d, cx| d.open_address(host, printed, to, cx));
                }
            })
            .on_recent(move |n, _, cx| {
                if let Some(address) = lately.get(n).cloned() {
                    d_rec.update(cx, |d, cx| match to {
                        #[cfg(target_os = "macos")]
                        crate::desk::runs::To::Preview(key) => {
                            d.show_page(key, &address, true, cx);
                        }
                        crate::desk::runs::To::Browser => d.browse(&address, cx),
                    });
                }
            })
    }
}
