//! `Settings › Secrets` (`SetSecrets.dc.html`): where the server the page
//! is of reads a secret from, as it last said (`Event::Secrets`), and
//! which of its agents' variables are kept secret, each a way to its
//! agent's page where it is set.

use gpui::{AnyElement, Context, SharedString};
use u0ui::components::{
    badge::{Badge, BadgeSize, BadgeVariant},
    button::ButtonVariant,
};

use super::{
    Tab,
    srow::{SGroup, SRow, carbon_page},
};
use crate::{desk::Desk, fonts::Faces};

impl Desk {
    /// Carbon `Secrets` page.
    pub(super) fn secrets_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let providers: Vec<SRow> = (self.pages.secret_providers.iter())
            .map(|p| {
                let (word, variant) = if p.connected {
                    ("Connected", BadgeVariant::Green)
                } else {
                    ("Not connected", BadgeVariant::Default)
                };
                SRow::new(
                    SharedString::from(format!("provider-{}", p.id)),
                    p.name.clone(),
                )
                .description(p.detail.clone())
                .control(
                    Badge::new(crate::tr(word))
                        .variant(variant)
                        .size(BadgeSize::Sm),
                )
            })
            .collect();
        let on = self.pages.on;
        let used: Vec<SRow> = (self.edited().env.iter())
            .filter_map(|(agent, vars)| {
                let kept: Vec<String> = (vars.iter())
                    .filter_map(|(name, value)| match value.as_deref() {
                        None => Some(
                            crate::tr_with("%{name} in the Keychain", &[("name", name)]).into(),
                        ),
                        Some(v) if v.starts_with("op://") => {
                            Some(crate::tr_with("%{name} from 1Password", &[("name", name)]).into())
                        }
                        Some(_) => None,
                    })
                    .collect();
                if kept.is_empty() {
                    return None;
                }
                let id = agent.clone();
                let desk = cx.entity();
                Some(
                    SRow::new(
                        SharedString::from(format!("secret-of-{agent}")),
                        self.name_of(agent),
                    )
                    .description(kept.join(" · "))
                    .button(
                        crate::tr("Change"),
                        ButtonVariant::Ghost,
                        move |window, cx| {
                            desk.update(cx, |this, cx| this.open_agent(on, &id, window, cx));
                        },
                    ),
                )
            })
            .collect();
        let mut groups = vec![
            SGroup::new(crate::tr("Secret providers"), providers).description(crate::tr(
                "Where u0 reads a secret when an agent needs one.",
            )),
        ];
        if !used.is_empty() {
            groups.push(
                SGroup::new(crate::tr("Kept secret"), used).description(crate::tr(
                    "Agents' variables whose values are never written to a file.",
                )),
            );
        }
        carbon_page(
            "settings-secrets",
            Tab::Secrets.title(),
            crate::tr("Agents get credentials by reference, read as they start."),
            self.carbon_settings_banner(Tab::Secrets, cx),
            groups,
            query,
            faces,
        )
    }
}
