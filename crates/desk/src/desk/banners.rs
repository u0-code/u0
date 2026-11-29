//! Cross-screen banners for unreadable files, organisation policy, and
//! servers out of reach (`Banners`), built on `u0ui`'s Carbon `Alert`.

use std::time::SystemTime;

use gpui::{AnyElement, Context, Div, SharedString, WeakEntity, div, prelude::*, px};
use u0ui::components::alert::{Alert, AlertAction, AlertVariant};
use u0ui::prelude::*;
use u0ui::t3::{
    Spin,
    shell::{ConnectionStatus, ConnectionStatusDot},
};

use super::Desk;
use crate::{
    fonts::Faces,
    hub::{Host, Machine, Up},
    pages::Tab,
    theme, when,
};

/// Build a full-width Carbon low-contrast `Alert` (`InlineNotification` /
/// `ActionableNotification`), its words copyable (`ui::alert`), with an optional external support link below it
/// (`.bnb-acts`, opened by the desk's `browse`) and an optional ghost action
/// button.
pub(crate) fn banner(
    id: impl Into<gpui::ElementId>,
    variant: AlertVariant,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    link: Option<(&str, SharedString, WeakEntity<Desk>)>,
    action: Option<AlertAction>,
) -> AnyElement {
    let id = id.into();
    let alert = crate::ui::alert(id.clone(), variant)
        .title(title)
        .words(body)
        .when_some(action, Alert::action);
    match link {
        None => alert.into_any_element(),
        Some((url, label, desk)) => {
            let url = url.to_owned();
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(alert)
                .child(
                    div()
                        .id((id, "support-link"))
                        .cursor_pointer()
                        .type_style(TypeStyle::BodyCompact01)
                        .text_color(color(ColorRole::LinkPrimary))
                        .hover(|s| s.text_color(color(ColorRole::LinkPrimaryHover)))
                        .child(format!("{label} ↗"))
                        .on_click(move |_, _, cx| {
                            let _ = desk.update(cx, |d, cx| d.browse(&url, cx));
                        }),
                )
                .into_any_element()
        }
    }
}

/// Short display host/path of a support URL (`https://it.example.com/u0` →
/// `it.example.com/u0`).
fn short_support(url: &str) -> &str {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
}

impl Desk {
    /// Shorten raw `<home>` paths inside file-reading errors so `~/.u0/…` is
    /// shown as `~` and custom `U0_HOME` directories do not form long unbroken
    /// paths.
    pub(crate) fn tidy_why(&self, why: &str) -> String {
        let raw = self.home.to_string_lossy();
        if raw.is_empty() {
            return why.to_owned();
        }
        let shown = Self::shown(&self.home);
        if shown.starts_with('~') {
            why.replace(raw.as_ref(), &shown)
        } else {
            why.replace(&format!("{raw}/"), "")
                .replace(raw.as_ref(), "u0")
        }
    }

    fn tidy_file_error(&self, why: &str, file: &str) -> String {
        Self::format_file_error(&self.tidy_why(why), file)
    }

    fn format_file_error(tidy: &str, file: &str) -> String {
        let mut s = tidy;
        for suffix in [
            ". Move it away to start afresh; until then nothing is saved.",
            " Move it away to start afresh; until then nothing is saved.",
            "; until then nothing is saved.",
            ". Until it is put right nothing is saved.",
            " Until it is put right nothing is saved.",
            " Move it away to start afresh; until then threads are not remembered.",
            ". Move it away to start afresh; until then threads are not remembered.",
        ] {
            if let Some(stripped) = s.strip_suffix(suffix) {
                s = stripped;
            }
        }
        if let Some((path_part, rest)) = s.split_once(" does not read (")
            && path_part.ends_with(file)
            && let Some(inner) = rest.strip_suffix(')')
        {
            return format!("{path_part}: {inner}");
        }
        s.to_owned()
    }

    /// Whether the settings shown on `host` are read-only (unreadable file,
    /// broken local policy, read-only paired server, or offline server).
    pub(crate) fn settings_readonly(&self, host: Host) -> bool {
        match self.machine(host) {
            Some(m) if host != Host::HERE => {
                m.refused.is_some() || m.up != Up::On || m.scope == crate::access::Scope::Read
            }
            _ => self.settings_refused.is_some() || crate::policy::current().is_err(),
        }
    }

    /// Whether this Mac's policy locks `key` on `host` (remote servers enforce
    /// their own policy, never `Host::HERE`'s).
    pub(crate) fn policy_locked_on(host: Host, key: &str) -> bool {
        host == Host::HERE
            && (crate::policy::current().is_err() || crate::policy::locked(key).is_some())
    }

    /// Whether mutating `keys` on `host` is blocked by server state,
    /// unreadable settings, or local policy (when `host == Host::HERE`).
    pub(crate) fn setting_locked_on(&self, host: Host, keys: &[&str]) -> bool {
        self.settings_readonly(host)
            || (host == Host::HERE && keys.iter().any(|k| crate::policy::locked(k).is_some()))
    }

    /// Whether editing `keys` on `self.pages.on` is blocked by server state,
    /// unreadable settings, or local policy (when `self.pages.on == Host::HERE`).
    pub(crate) fn edited_locked(&self, keys: &[&str]) -> bool {
        self.setting_locked_on(self.pages.on, keys)
    }

    /// Banners shown over the thread area: unreadable policy or
    /// `settings.json`, and the compact offline band when the session's
    /// server is out of reach.
    pub(crate) fn thread_banners(&self, faces: &Faces, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if let Err(bad) = crate::policy::current() {
            out.push(
                div()
                    .px(px(16.))
                    .pt(px(8.))
                    .child(Self::bad_policy_banner("thread-bad-policy", bad, cx))
                    .into_any_element(),
            );
        } else if !self.bad_settings_dismissed
            && let Some(why) = &self.settings_refused
        {
            let (desk, desk_close) = (cx.entity(), cx.entity());
            let again = AlertAction::new(crate::tr("Read them again")).on_click(move |_, cx| {
                desk.update(cx, Self::read_settings_again);
            });
            let tidy = format!(
                "{}.",
                self.tidy_file_error(why, "settings.json")
                    .trim_end_matches('.')
            );
            out.push(
                div()
                    .px(px(16.))
                    .pt(px(8.))
                    .child(
                        crate::ui::alert("thread-bad-settings", AlertVariant::Error)
                            .title(crate::tr("Your settings did not read"))
                            .words(crate::tr_with(
                                "%{why} u0 runs on its defaults and saves nothing until it reads.",
                                &[("why", &tidy)],
                            ))
                            .action(again)
                            .close_label(crate::tr("Close"))
                            .on_close(move |_, cx| {
                                desk_close.update(cx, |this, cx| {
                                    this.bad_settings_dismissed = true;
                                    cx.notify();
                                });
                            }),
                    )
                    .into_any_element(),
            );
        }
        if let Some(s) = self.session()
            && let Some(m) = self.machine(s.host).filter(|m| m.up != Up::On)
        {
            out.push(self.offline_band(faces, m, cx).into_any_element());
        }
        out
    }

    /// Compact band over a thread whose server `m` is offline or refused
    /// (`Banners.dc.html` `.bnb-band`).
    fn offline_band(&self, _faces: &Faces, m: &Machine, cx: &mut Context<Self>) -> Div {
        let host = m.host;
        let now = SystemTime::now();
        let (lead, detail) = match &m.up {
            Up::Refused(why) => (
                crate::tr_with("%{name} turned this Mac away", &[("name", &m.name)]),
                crate::tr_with(
                    "%{why} · not tried again until Reach again",
                    &[("why", why)],
                ),
            ),
            Up::Reaching => (
                crate::tr_with("Reaching %{name}…", &[("name", &m.name)]),
                crate::tr("what this window had stays readable"),
            ),
            Up::Lost(_) | Up::On => {
                let since = m
                    .lost_since
                    .map(|t| when::said_at(t, now, self.settings.twelve));
                let secs = m.retry_in().map(|d| d.as_secs().max(1));
                let detail = match (since, secs) {
                    (Some(since), Some(secs)) => crate::tr_with(
                        "since %{since} · still readable · next try in %{secs} s",
                        &[("since", &since), ("secs", &secs)],
                    ),
                    (Some(since), None) => crate::tr_with(
                        "since %{since} · what this window had stays readable",
                        &[("since", &since)],
                    ),
                    _ => crate::tr("what this window had stays readable"),
                };
                (
                    crate::tr_with("%{name} is offline", &[("name", &m.name)]),
                    detail,
                )
            }
        };
        let reaching = matches!(m.up, Up::Reaching);
        let indicator: AnyElement = if reaching {
            Spin::new(SharedString::from(format!("bnb-spin-{}", host.0)))
                .size(12.)
                .into_any_element()
        } else {
            let status = match &m.up {
                Up::On => ConnectionStatus::Connected,
                Up::Reaching => ConnectionStatus::Connecting,
                Up::Refused(_) => ConnectionStatus::Error,
                Up::Lost(_) => ConnectionStatus::Offline,
            };
            ConnectionStatusDot::new(status)
                .id(SharedString::from(format!("bnb-dot-{}", host.0)))
                .label(lead.clone())
                .into_any_element()
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(36.))
            .pl(px(16.))
            .pr(px(8.))
            .py(px(6.))
            .bg(color(ColorRole::Layer01))
            .border_b_1()
            .border_color(theme::border())
            .child(indicator)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(6.))
                    .child(
                        div()
                            .type_style(TypeStyle::HeadingCompact01)
                            .text_color(color(ColorRole::TextPrimary))
                            .child(lead),
                    )
                    .child(
                        div()
                            .type_style(TypeStyle::Body01)
                            .text_color(color(ColorRole::TextSecondary))
                            .child(format!("· {detail}")),
                    ),
            )
            .child(
                Button::new("thread-reach-again", crate::tr("Reach again"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Renew)
                    .disabled(reaching)
                    .on_click(cx.listener(move |this, _, _, cx| this.reach_again(host, cx))),
            )
    }

    /// Warning banner in the sidebar when `sessions.json` did not read.
    pub(crate) fn sidebar_banner(&self, _faces: &Faces) -> Option<Div> {
        let why = self
            .machines
            .iter()
            .find_map(|m| m.store_refused.as_deref())?;
        let tidy = self.tidy_file_error(why, "sessions.json");
        Some(div().px(px(8.)).pt(px(8.)).pb(px(8.)).child(banner(
            "sidebar-bad-sessions",
            AlertVariant::Warning,
            crate::tr("sessions.json does not read"),
            crate::tr_with(
                "%{why}. Titles, pins and archive are shown from each agent’s own list and are not saved over the file.",
                &[("why", &tidy)],
            ),
            None,
            None,
        )))
    }

    /// The server whose files `tab`'s banners speak of: the one picked for
    /// a server's own page, this Mac for the window's own (its look, its
    /// keys), which are this Mac's whichever server is picked.
    fn banner_host(picked: Host, tab: Tab) -> Host {
        if tab.is_per_machine() {
            picked
        } else {
            Host::HERE
        }
    }

    /// Carbon `Alert` stack at the top of a `carbon_page` Settings tab
    /// (`General`, `NewThreads`, …).
    pub(crate) fn carbon_settings_banner(
        &self,
        tab: Tab,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        let on = Self::banner_host(self.pages.on, tab);
        if on == Host::HERE
            && let Err(bad) = crate::policy::current()
        {
            out.push(Self::bad_policy_banner("settings-bad-policy", bad, cx));
        } else if let Some(why) = match on {
            Host::HERE => self.settings_refused.clone(),
            _ => self.machine(on).and_then(|m| m.refused.clone()),
        } {
            let desk = cx.entity();
            let again = (on == Host::HERE).then(|| {
                AlertAction::new(crate::tr("Read them again")).on_click(move |_, cx| {
                    desk.update(cx, Self::read_settings_again);
                })
            });
            let body = if on == Host::HERE {
                let tidy = self.tidy_file_error(&why, "settings.json");
                crate::tr_with(
                    "%{why}. Controls are off and show defaults until the file reads.",
                    &[("why", &tidy)],
                )
            } else {
                SharedString::from(self.tidy_why(&why))
            };
            out.push(banner(
                "settings-bad-settings",
                AlertVariant::Error,
                crate::tr("Nothing here is saved"),
                body,
                None,
                again,
            ));
        } else if on != Host::HERE
            && let Some(m) = self.machine(on).filter(|m| m.up != Up::On)
        {
            let name = m.name.clone();
            let desk = cx.entity();
            let again = (!matches!(m.up, Up::Reaching)).then(|| {
                AlertAction::new(crate::tr("Reach again")).on_click(move |_, cx| {
                    desk.update(cx, |this, cx| this.reach_again(on, cx));
                })
            });
            out.push(banner(
                "settings-offline-server",
                AlertVariant::Warning,
                crate::tr_with("%{name} is offline: read only", &[("name", &name)]),
                crate::tr(
                    "Read only until it's back; u0 keeps retrying, every 30 seconds at most.",
                ),
                None,
                again,
            ));
        } else if on == Host::HERE
            && let Some(org) = crate::policy::organization()
        {
            let link = crate::policy::support_url().map(|u| {
                (
                    u,
                    crate::tr_with("Questions go to %{url}", &[("url", &short_support(u))]),
                    cx.entity().downgrade(),
                )
            });
            out.push(banner(
                "settings-managed-policy",
                AlertVariant::Info,
                crate::tr_with("Managed by %{by}", &[("by", &org)]),
                crate::tr_with(
                    "Locked settings are set by %{org}’s policy.",
                    &[("org", &org)],
                ),
                link,
                None,
            ));
        }

        if tab == Tab::Keybindings
            && let Some(why) = self.keys_refused.clone()
        {
            let path = self.home.join("keybindings.json");
            let desk = cx.entity();
            let open =
                AlertAction::new(crate::tr("Open keybindings.json")).on_click(move |_, cx| {
                    let path = path.clone();
                    desk.update(cx, |this, _| this.edit(path, None));
                });
            let tidy = self.tidy_why(&why);
            out.push(banner(
                "settings-bad-keys",
                AlertVariant::Warning,
                crate::tr("keybindings.json did not read, so it is ignored"),
                crate::tr_with(
                    "%{why} Default keys are used; the file is left untouched.",
                    &[("why", &tidy)],
                ),
                None,
                Some(open),
            ));
        }

        (!out.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .children(out)
                .into_any_element()
        })
    }

    fn bad_policy_banner(
        id: &'static str,
        bad: &crate::policy::BadPolicy,
        cx: &Context<Self>,
    ) -> AnyElement {
        let title = match &bad.organization {
            Some(org) => crate::tr_with("%{org}’s policy does not read", &[("org", org)]),
            None => crate::tr("The policy does not read"),
        };
        let link = bad.support_url.as_deref().map(|u| {
            (
                u,
                crate::tr_with("Ask at %{url}", &[("url", &short_support(u))]),
                cx.entity().downgrade(),
            )
        });
        banner(
            id,
            AlertVariant::Error,
            title,
            crate::tr_with(
                "%{why}. u0 runs on defaults and saves nothing. Ask your administrator.",
                &[("why", &bad.why)],
            ),
            link,
            None,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Desk, Host, Tab};

    #[test]
    fn a_window_own_page_speaks_of_this_macs_files_whichever_server_is_picked() {
        let other = Host(1);
        assert_eq!(Desk::banner_host(other, Tab::Appearance), Host::HERE);
        assert_eq!(Desk::banner_host(other, Tab::Keybindings), Host::HERE);
        assert_eq!(Desk::banner_host(other, Tab::Projects), other);
        assert_eq!(Desk::banner_host(Host::HERE, Tab::Projects), Host::HERE);
    }

    #[test]
    fn format_file_error_preserves_file_path_context() {
        assert_eq!(
            Desk::format_file_error(
                "~/.u0/settings.json does not read (expected `,` or `}` at line 14 column 3)",
                "settings.json"
            ),
            "~/.u0/settings.json: expected `,` or `}` at line 14 column 3"
        );
        assert_eq!(
            Desk::format_file_error(
                "~/.u0/settings.json does not read (unknown field `changes`, expected `publish` at line 29 column 17). Move it away to start afresh; until then nothing is saved.",
                "settings.json"
            ),
            "~/.u0/settings.json: unknown field `changes`, expected `publish` at line 29 column 17"
        );
    }
}
