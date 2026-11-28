//! Settings › Source control, as t3code has it: each host a project's code
//! or issues can be on, the CLI found for it here and a token of yours,
//! kept in the Keychain; and what merging leaves out.

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{button::ButtonVariant, form::FieldSize, input::Input as CarbonInput},
    theme::LayerLevel,
};

use super::{
    Tab,
    srow::{SGroup, SRow, carbon_page},
};
use crate::{desk::Desk, fonts::Faces, forge::Host};

impl Desk {
    /// The Source control tab: each host, and what merging keeps.
    pub(super) fn source_control_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // A token holds everywhere: with a project chosen, it is not changed.
        let scoped = self.pages.scope.is_some();
        let hosts: Vec<SRow> = Host::ALL
            .into_iter()
            .enumerate()
            .map(|(n, host)| {
                let seen = self.pages.forges.iter().find(|s| s.host == host);
                let cli = match (host.cli(), seen.and_then(|s| s.cli.as_ref())) {
                    (Some(_), Some(version)) => {
                        crate::tr_with("%{version} found", &[("version", version)])
                    }
                    (Some(cli), None) if seen.is_some() => {
                        crate::tr_with("%{cli} not found on the PATH", &[("cli", &cli)])
                    }
                    (None, _) => crate::tr("Read over its API with a token"),
                    _ => SharedString::default(),
                };
                let about = if seen.is_some_and(|s| s.token) {
                    crate::tr_with("%{cli} · your token is in the Keychain", &[("cli", &cli)])
                } else {
                    cli
                };
                SRow::new(SharedString::from(format!("forge-host-{n}")), host.name())
                    .description(about)
                    .unreadable(self.edited_unreadable())
                    .disabled(scoped || self.edited_offline())
                    .control(self.token_field(n, cx))
            })
            .collect();
        let groups = vec![
            SGroup::new(crate::tr("Hosts"), hosts),
            SGroup::new(
                crate::tr("Merging"),
                vec![
                    self.own_srow(
                        "merge",
                        "Merged as",
                        "Used by Merge and by merging once checks pass.",
                        [
                            ("Squash", crate::git::Method::Squash),
                            ("Merge commit", crate::git::Method::Merge),
                            ("Rebase", crate::git::Method::Rebase),
                        ],
                        |s| s.merge,
                        |s, v| s.merge = v,
                        cx,
                    ),
                    self.own_srow(
                        "uncredit",
                        "Agents' credits in a squash",
                        "Lines crediting an agent are removed; a person's stay.",
                        [("Kept", false), ("Taken out", true)],
                        |s| s.uncredit,
                        |s, v| s.uncredit = v,
                        cx,
                    ),
                ],
            ),
        ];
        carbon_page(
            "settings-source-control",
            Tab::SourceControl.title(),
            crate::tr("Accounts for pull requests and issues, and what a merge keeps."),
            Some(
                self.scoped_banners(Tab::SourceControl, faces, cx)
                    .into_any_element(),
            ),
            groups,
            query,
            faces,
        )
    }

    /// The `n`th host's token: the way to remove it where one is kept, else
    /// a field to give one.
    fn token_field(&self, n: usize, cx: &mut Context<Self>) -> AnyElement {
        let host = Host::ALL[n];
        if self.pages.forges.iter().any(|s| s.host == host && s.token) {
            return super::srow::button(
                SharedString::from(format!("drop-token-{n}")),
                crate::tr("Remove token"),
                crate::ui::Weight::Secondary,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.set_token(host, None, cx)))
            .into_any_element();
        }
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div().w(px(200.)).child(
                    CarbonInput::new(
                        SharedString::from(format!("forge-token-{n}")),
                        &self.pages.tokens[n],
                    )
                    .layer(LayerLevel::Two)
                    .size(FieldSize::Sm)
                    .password(true),
                ),
            )
            .child(
                u0ui::components::button::Button::new(
                    SharedString::from(format!("keep-token-{n}")),
                    crate::tr("Keep"),
                )
                .variant(ButtonVariant::Tertiary)
                .size(u0ui::components::button::ButtonSize::Sm)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.keep_token(n, window, cx);
                })),
            )
            .into_any_element()
    }

    /// Keep the token typed for the `n`th host.
    fn keep_token(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let token = self.pages.tokens[n].read(cx).value().trim().to_owned();
        if token.is_empty() {
            return;
        }
        self.pages.tokens[n].update(cx, |i, cx| i.set_value("", window, cx));
        self.set_token(Host::ALL[n], Some(token), cx);
    }
}
