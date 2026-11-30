//! `Settings › Secrets` (`SetSecrets.dc.html`): secret providers with status +
//! action buttons, `References` `SecretField` editor (`Call::SetSecretRef` /
//! `Call::DropSecretRef`), and the `When an agent asks` `SecretRequestCard` preview.

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        alert::AlertVariant,
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        checkbox::Checkbox,
        dropdown_menu::{DropdownMenu, DropdownMenuKind, DropdownMenuSize},
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle},
        form::FieldSize,
        input::Input as CarbonInput,
        menu::MenuItem,
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::timeline::{SecretField as CardSecretField, SecretRequestCard, SecretTexts},
    theme::LayerLevel,
    tokens::ColorRole,
    u0::primitives::{SecretField, SecretSource as UiSecretSource},
};

use super::{
    Tab,
    srow::{SGroup, SRow, carbon_page, whole_row},
};
use crate::{
    desk::Desk,
    fonts::{Faces, Weighted as _},
    hub::Host,
    proto::Call,
    secrets::{SecretRef, SecretSource},
    theme, ui,
};

fn to_ui_source(src: SecretSource) -> UiSecretSource {
    match src {
        SecretSource::Keychain => UiSecretSource::Keychain,
        SecretSource::OnePassword => UiSecretSource::OnePassword,
        SecretSource::Plain => UiSecretSource::Plain,
    }
}

fn from_ui_source(src: UiSecretSource) -> SecretSource {
    match src {
        UiSecretSource::Keychain => SecretSource::Keychain,
        UiSecretSource::OnePassword => SecretSource::OnePassword,
        UiSecretSource::Plain => SecretSource::Plain,
    }
}

impl Desk {
    /// Carbon `Secrets` page (`SetSecrets.dc.html`).
    pub(super) fn secrets_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = self.pages.on;
        let here = on == Host::HERE;

        // ── 1. Secret providers ───────────────────────────────────────────
        let providers: Vec<(SharedString, AnyElement)> = (self.pages.secret_providers.iter())
            .enumerate()
            .map(|(ix, p)| {
                let is_keychain = p.id.contains("keychain") || p.name.contains("Keychain");
                let status_el = div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                CarbonGlyph::carbon(if p.connected {
                                    CarbonIcon::CheckmarkFilled
                                } else {
                                    CarbonIcon::CircleStroke
                                })
                                .size_length(px(16.))
                                .color(theme::role(
                                    if p.connected {
                                        ColorRole::SupportSuccess
                                    } else {
                                        ColorRole::IconSecondary
                                    },
                                )),
                            )
                            .child(
                                ui::text(
                                    faces,
                                    crate::tr(if p.connected {
                                        "Connected"
                                    } else {
                                        "Not connected"
                                    }),
                                )
                                .text_size(px(13.))
                                .text_color(theme::text()),
                            ),
                    )
                    .when(is_keychain && here, |d| {
                        d.child(
                            CarbonButton::new(
                                SharedString::from(format!("provider-open-{ix}")),
                                crate::tr("Open Keychain"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(|_, _, _| {
                                let _ = std::process::Command::new("open")
                                    .args(["-a", "Keychain Access"])
                                    .spawn();
                            }),
                        )
                    });
                SRow::new(
                    SharedString::from(format!("provider-{}", p.id)),
                    p.name.clone(),
                )
                .description(p.detail.clone())
                .control(status_el)
                .into_search_row()
            })
            .collect();

        let offline = self.edited_offline();

        // ── 2. References (`SecretField` editor + project scope) ──────────
        let mut ref_rows: Vec<(SharedString, AnyElement)> = Vec::new();
        if let Some(err) = &self.pages.secrets_error {
            ref_rows.push(whole_row(
                "secrets-error-row",
                "",
                ui::alert("secrets-error", AlertVariant::Error)
                    .title(crate::tr("Secrets"))
                    .words(err.clone()),
            ));
        }

        if self.pages.secret_refs.is_empty() && !self.pages.secrets_adding {
            let media = EmptyMedia::new();
            let icon_color = media.icon_color();
            ref_rows.push(whole_row(
                "secret-refs-empty",
                "references empty",
                Empty::new()
                    .child(
                        EmptyHeader::new()
                            .child(
                                media.child(
                                    CarbonGlyph::carbon(CarbonIcon::Password)
                                        .size_length(px(32.))
                                        .color(icon_color),
                                ),
                            )
                            .child(EmptyTitle::new(crate::tr("No secret references yet")))
                            .child(EmptyDescription::new(crate::tr(
                                "Store credentials in the macOS Keychain or link 1Password op:// paths.",
                            ))),
                    ),
            ));
        }

        for sr in &self.pages.secret_refs {
            let scope_label = if sr.projects.is_empty() {
                crate::tr("All projects")
            } else if sr.projects.len() == 1 {
                let name = self.project_name(&crate::desk::Place::new(on, sr.projects[0].clone()));
                crate::tr_with("%{project} only", &[("project", &name)])
            } else {
                crate::tr_with("%{n} projects", &[("n", &sr.projects.len())])
            };
            let remote_keychain_warn =
                !here && matches!(sr.source, SecretSource::Keychain | SecretSource::Plain);
            let warn_text = remote_keychain_warn.then(|| {
                let machine_name = self
                    .machine(on)
                    .map_or_else(|| crate::tr("this server").to_string(), |m| m.name.clone());
                crate::tr_with(
                    "Keychain values stay on This Mac, so agents on %{machine} can’t read it. Use a 1Password reference instead.",
                    &[("machine", &machine_name)],
                )
            });
            let val = match sr.source {
                SecretSource::OnePassword => sr.reference.clone().unwrap_or_default(),
                SecretSource::Keychain => sr.reference.clone().unwrap_or_default(),
                SecretSource::Plain => String::new(),
            };
            let placeholder: SharedString = match sr.source {
                SecretSource::OnePassword => "op://Vault/Item/field".into(),
                SecretSource::Keychain => sr
                    .reference
                    .clone()
                    .unwrap_or_else(|| format!("u0 / {}", crate::secrets::ref_account(&sr.name)))
                    .into(),
                SecretSource::Plain => "••••••••".into(),
            };
            let (d_chg, d_src, d_rm) = (cx.entity(), cx.entity(), cx.entity());
            let (sr_c, sr_s, name_rm) = (sr.clone(), sr.clone(), sr.name.clone());

            let mut field = SecretField::new(SharedString::from(format!(
                "secret-field-{}-{}-{:?}",
                on.0, sr.name, sr.source
            )))
            .level(LayerLevel::Two)
            .value(val)
            .placeholder(placeholder)
            .source(to_ui_source(sr.source))
            .sources(UiSecretSource::ALL)
            .show_labels(crate::tr("Show value"), crate::tr("Hide value"));
            if !offline {
                field = field
                    .on_change(move |text, _, cx| {
                        let mut updated = sr_c.clone();
                        let raw = text.trim().to_owned();
                        if raw.is_empty() {
                            return;
                        }
                        let value_opt = match updated.source {
                            SecretSource::OnePassword => {
                                if !raw.starts_with("op://")
                                    || Some(raw.as_str()) == updated.reference.as_deref()
                                {
                                    return;
                                }
                                updated.reference = Some(raw);
                                None
                            }
                            SecretSource::Keychain => {
                                if raw.chars().all(|c| c == '•') {
                                    return;
                                }
                                if let Some((svc, acct)) = raw.split_once('/')
                                    && !svc.trim().is_empty()
                                    && !acct.trim().is_empty()
                                {
                                    let norm = format!("{} / {}", svc.trim(), acct.trim());
                                    if Some(norm.as_str()) == updated.reference.as_deref() {
                                        return;
                                    }
                                    updated.reference = Some(norm);
                                    None
                                } else {
                                    return;
                                }
                            }
                            SecretSource::Plain => {
                                if raw.chars().all(|c| c == '•') {
                                    return;
                                }
                                updated.reference = None;
                                Some(raw)
                            }
                        };
                        d_chg.update(cx, |this, _| {
                            this.call(
                                on,
                                Call::SetSecretRef {
                                    entry: updated,
                                    value: value_opt,
                                },
                            );
                        });
                    })
                    .on_source_change(move |new_src, _, cx| {
                        let mut updated = sr_s.clone();
                        updated.source = from_ui_source(new_src);
                        match updated.source {
                            SecretSource::OnePassword => {
                                if !updated
                                    .reference
                                    .as_deref()
                                    .unwrap_or("")
                                    .starts_with("op://")
                                {
                                    updated.reference = Some("op://Vault/Item/field".into());
                                }
                            }
                            SecretSource::Keychain => {
                                if updated
                                    .reference
                                    .as_deref()
                                    .unwrap_or("")
                                    .starts_with("op://")
                                {
                                    updated.reference = None;
                                }
                            }
                            SecretSource::Plain => {
                                updated.reference = None;
                            }
                        }
                        d_src.update(cx, |this, _| {
                            this.call(
                                on,
                                Call::SetSecretRef {
                                    entry: updated,
                                    value: None,
                                },
                            );
                        });
                    });
            }

            let projects_menu = self.secret_projects_menu(on, sr, offline, cx);
            ref_rows.push(whole_row(
                SharedString::from(format!("secret-ref-{}-{}", on.0, sr.name)),
                format!("{} {} secret reference", sr.name, scope_label),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .min_h(px(24.))
                            .child(
                                ui::mono(faces, sr.name.clone())
                                    .text_size(px(12.))
                                    .weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::text()),
                            )
                            .child(
                                ui::text(faces, scope_label)
                                    .flex_1()
                                    .min_w(px(0.))
                                    .text_size(px(12.))
                                    .text_color(theme::text2()),
                            )
                            .child(projects_menu)
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!(
                                        "secret-ref-rm-{}-{}",
                                        on.0, sr.name
                                    )),
                                    crate::tr("Remove"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .disabled(offline)
                                .on_click(move |_, _, cx| {
                                    let n = name_rm.clone();
                                    d_rm.update(cx, |this, cx| {
                                        this.call(on, Call::DropSecretRef(n));
                                        cx.notify();
                                    });
                                }),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .when(offline, |d| d.opacity(0.5))
                            .child(field)
                            .when(offline, |d| {
                                d.child(div().absolute().inset_0().cursor_not_allowed().occlude())
                            }),
                    )
                    .when_some(warn_text, |d, warn| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    CarbonGlyph::carbon(CarbonIcon::WarningAltFilled)
                                        .size_length(px(16.))
                                        .color(theme::role(ColorRole::SupportWarning))
                                        .flex_none(),
                                )
                                .child(
                                    ui::text(faces, warn)
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .text_color(theme::text()),
                                ),
                        )
                    }),
            ));
        }

        if self.pages.secrets_adding {
            let (d_save, d_op, d_cancel) = (cx.entity(), cx.entity(), cx.entity());
            ref_rows.push(whole_row(
                "secret-ref-add-form",
                "add secret reference",
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div().w(px(180.)).child(
                                    CarbonInput::new(
                                        "secret-new-name",
                                        &self.pages.secret_new_name,
                                    )
                                    .placeholder("API_KEY")
                                    .layer(LayerLevel::Two)
                                    .size(FieldSize::Sm)
                                    .disabled(offline),
                                ),
                            )
                            .child(
                                div().flex_1().child(
                                    CarbonInput::new("secret-new-val", &self.pages.secret_new_val)
                                        .placeholder(crate::tr(
                                            "Secret value or op://vault/item/field",
                                        ))
                                        .layer(LayerLevel::Two)
                                        .size(FieldSize::Sm)
                                        .password(!self.pages.secret_new_op)
                                        .disabled(offline),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                Checkbox::new("secret-new-op")
                                    .label(crate::tr("1Password op:// reference"))
                                    .checked(self.pages.secret_new_op)
                                    .disabled(offline)
                                    .on_checked_change(move |checked, window, cx| {
                                        d_op.update(cx, |this, cx| {
                                            this.pages.secret_new_op = checked;
                                            this.pages.secret_new_val.update(cx, |i, cx| {
                                                i.set_masked(!checked, window, cx);
                                            });
                                            cx.notify();
                                        });
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(
                                        CarbonButton::new("secret-new-cancel", crate::tr("Cancel"))
                                            .variant(ButtonVariant::Ghost)
                                            .size(ButtonSize::Sm)
                                            .on_click(move |_, window, cx| {
                                                d_cancel.update(cx, |this, cx| {
                                                    this.pages.secrets_adding = false;
                                                    this.pages.secret_new_op = false;
                                                    this.pages.secret_new_name.update(
                                                        cx,
                                                        |i, cx| {
                                                            i.set_value("", window, cx);
                                                        },
                                                    );
                                                    this.pages.secret_new_val.update(
                                                        cx,
                                                        |i, cx| {
                                                            i.set_value("", window, cx);
                                                            i.set_masked(true, window, cx);
                                                        },
                                                    );
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                    .child(
                                        CarbonButton::new(
                                            "secret-new-save",
                                            crate::tr("Save reference"),
                                        )
                                        .variant(ButtonVariant::Primary)
                                        .size(ButtonSize::Sm)
                                        .disabled(offline)
                                        .on_click(
                                            move |_, window, cx| {
                                                d_save.update(cx, |this, cx| {
                                                    let name = this
                                                        .pages
                                                        .secret_new_name
                                                        .read(cx)
                                                        .value()
                                                        .trim()
                                                        .to_owned();
                                                    let val = this
                                                        .pages
                                                        .secret_new_val
                                                        .read(cx)
                                                        .value()
                                                        .trim()
                                                        .to_owned();
                                                    if !name.is_empty() && !val.is_empty() {
                                                        let (source, reference, value) = if this
                                                            .pages
                                                            .secret_new_op
                                                            || val.starts_with("op://")
                                                        {
                                                            (
                                                                SecretSource::OnePassword,
                                                                Some(val),
                                                                None,
                                                            )
                                                        } else {
                                                            (SecretSource::Plain, None, Some(val))
                                                        };
                                                        this.call(
                                                            on,
                                                            Call::SetSecretRef {
                                                                entry: SecretRef {
                                                                    name,
                                                                    source,
                                                                    reference,
                                                                    projects: Vec::new(),
                                                                },
                                                                value,
                                                            },
                                                        );
                                                        this.pages.secrets_adding = false;
                                                        this.pages.secret_new_op = false;
                                                        this.pages.secret_new_name.update(
                                                            cx,
                                                            |i, cx| {
                                                                i.set_value("", window, cx);
                                                            },
                                                        );
                                                        this.pages.secret_new_val.update(
                                                            cx,
                                                            |i, cx| {
                                                                i.set_value("", window, cx);
                                                                i.set_masked(true, window, cx);
                                                            },
                                                        );
                                                    }
                                                    cx.notify();
                                                });
                                            },
                                        ),
                                    ),
                            ),
                    ),
            ));
        } else {
            let desk_add_ref = cx.entity();
            ref_rows.push(whole_row(
                "secret-ref-add-row",
                "add secret reference 1password keychain",
                CarbonButton::new("secret-ref-add", crate::tr("Add secret reference"))
                    .variant(ButtonVariant::Tertiary)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Add)
                    .disabled(offline)
                    .on_click(move |_, _, cx| {
                        desk_add_ref.update(cx, |this, cx| {
                            this.pages.secrets_adding = true;
                            cx.notify();
                        });
                    }),
            ));
        }

        // ── 3. When an agent asks (`SecretRequestCard` preview) ───────────
        let ask_preview = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(12.))
            .w_full()
            .child(
                ui::text(faces, crate::tr("Preview"))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(theme::text2()),
            )
            .child(
                SecretRequestCard::new("secrets-ask-preview", "STRIPE_TEST_KEY")
                    .description(crate::tr(
                        "Used to run integration tests against the sandbox billing API.",
                    ))
                    .fields(vec![CardSecretField::new(crate::tr("Value"))])
                    .texts(SecretTexts {
                        requested: crate::tr("Requested by the agent · Preview"),
                        decline: crate::tr("Deny"),
                        save: crate::tr("Save to Keychain & allow"),
                    }),
            )
            .child(
                div()
                    .id("secrets-ask-preview-inert")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    }),
            );

        let groups = vec![
            SGroup::of(crate::tr("Secret providers"), providers).description(crate::tr(
                "Where u0 reads a secret when an agent needs one.",
            )),
            SGroup::of(crate::tr("References"), ref_rows).description(crate::tr(
                "Named secrets passed to agents only as references, never stored in plain JSON.",
            )),
            SGroup::of(
                crate::tr("When an agent asks"),
                vec![whole_row(
                    "secrets-ask-preview-row",
                    "agent asks secret request card keychain preview",
                    ask_preview,
                )],
            )
            .description(crate::tr(
                "If a thread needs a secret that has no reference, the agent asks in the thread with a private card like this one. Only you see what you type, and it is saved as a typed value.",
            )),
        ];

        carbon_page(
            self.page_id("settings-secrets"),
            Tab::Secrets.title(),
            crate::tr("Agents get credentials by reference, read as they start."),
            self.carbon_settings_banner(Tab::Secrets, cx),
            groups,
            query,
            faces,
        )
    }

    fn secret_projects_menu(
        &self,
        on: Host,
        sr: &SecretRef,
        offline: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut candidates: Vec<std::path::PathBuf> = (self.edited().folders.iter())
            .filter(|f| {
                let place = crate::desk::Place::new(on, (*f).clone());
                !self.prefs(&place).archived && !self.is_scratch(&place)
            })
            .cloned()
            .collect();
        for existing in &sr.projects {
            if !candidates.contains(existing) {
                candidates.push(existing.clone());
            }
        }

        let all_checked = sr.projects.is_empty();
        let d_all = cx.entity();
        let sr_all = sr.clone();
        let mut all_item = MenuItem::item(crate::tr("All projects"))
            .disabled(offline)
            .on_select(move |_, cx| {
                if all_checked {
                    return;
                }
                let mut updated = sr_all.clone();
                updated.projects.clear();
                d_all.update(cx, |this, cx| {
                    this.call(
                        on,
                        Call::SetSecretRef {
                            entry: updated,
                            value: None,
                        },
                    );
                    cx.notify();
                });
            });
        if all_checked {
            all_item = all_item.icon(CarbonIcon::Checkmark);
        }

        let mut menu = DropdownMenu::new(SharedString::from(format!(
            "secret-ref-projects-{}-{}",
            on.0, sr.name
        )))
        .kind(DropdownMenuKind::Ghost)
        .size(DropdownMenuSize::Sm)
        .label(crate::tr("Change projects"))
        .item(all_item);

        if !candidates.is_empty() {
            menu = menu.item(MenuItem::divider());
            for folder in candidates {
                let is_in = sr.projects.contains(&folder);
                let sole_checked = is_in && sr.projects.len() == 1;
                let label = self.project_name(&crate::desk::Place::new(on, folder.clone()));
                let d_proj = cx.entity();
                let sr_proj = sr.clone();
                let mut item = MenuItem::item(label)
                    .disabled(offline || sole_checked)
                    .on_select(move |_, cx| {
                        let mut updated = sr_proj.clone();
                        if is_in {
                            updated.projects.retain(|p| p != &folder);
                        } else {
                            updated.projects.push(folder.clone());
                        }
                        d_proj.update(cx, |this, cx| {
                            this.call(
                                on,
                                Call::SetSecretRef {
                                    entry: updated,
                                    value: None,
                                },
                            );
                            cx.notify();
                        });
                    });
                if is_in {
                    item = item.icon(CarbonIcon::Checkmark);
                }
                menu = menu.item(item);
            }
        }

        div()
            .relative()
            .when(offline, |d| d.opacity(0.5))
            .child(menu)
            .when(offline, |d| {
                d.child(div().absolute().inset_0().cursor_not_allowed().occlude())
            })
            .into_any_element()
    }
}
