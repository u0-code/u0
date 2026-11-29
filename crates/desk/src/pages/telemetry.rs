//! Settings › Telemetry (`SetTelemetry.dc.html`), and the first-run
//! consent sheet (`ConsentSheet` on `Dialogs.dc.html`): how much the server
//! tells the people who make u0 (`telemetry`), on Carbon `SteppedSlider`;
//! the batch that would go next, shown exactly; and a new id for this
//! install.

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        alert::{Alert, AlertVariant},
        button::{Button, ButtonSize, ButtonVariant},
        dialog::ModalLook,
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    tokens::ColorRole,
    u0::{
        primitives::SteppedSlider,
        settings::{
            ConsentActions, ConsentSheet, ConsentTexts, Payload, TelemetryLevel, TelemetryPreview,
            TelemetryPreviewTexts,
        },
    },
};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{
    desk::Desk,
    fonts::{Faces, Weighted as _},
    hub::Host,
    proto::Call,
    telemetry::{Ask, Level},
    theme, ui,
};

/// A batch as the consent sheet's preview draws it: the JSON the server
/// answered, field for field and in its order; what does not read as
/// JSON, as the words it is.
fn payload_of(batch: &str) -> Payload {
    fn of(v: &serde_json::Value) -> Payload {
        use serde_json::Value;
        match v {
            Value::Null => Payload::Null,
            Value::Bool(b) => Payload::Bool(*b),
            Value::Number(n) => Payload::Number(n.as_f64().unwrap_or_default()),
            Value::String(s) => Payload::String(s.clone().into()),
            Value::Array(a) => Payload::Array(a.iter().map(of).collect()),
            Value::Object(o) => {
                Payload::Object(o.iter().map(|(k, v)| (k.clone().into(), of(v))).collect())
            }
        }
    }
    serde_json::from_str(batch)
        .map_or_else(|_| Payload::String(batch.to_owned().into()), |v| of(&v))
}

fn preview_texts() -> TelemetryPreviewTexts {
    TelemetryPreviewTexts {
        at_level: std::rc::Rc::new(|n| {
            crate::tr_with("What is sent at level %{n}", &[("n", &n.to_string())])
        }),
        at_named: std::rc::Rc::new(|name| {
            crate::tr_with("What is sent at %{name}", &[("name", &name)])
        }),
        copy: crate::tr("Copy JSON"),
        copied: crate::tr("Copied"),
    }
}

impl Desk {
    /// The `"What u0 tells"` card (`SetTelemetry.dc.html` `.tl-box`):
    /// `SteppedSlider`, 4 level rows with `" · chosen"` + 3px interactive start
    /// bar on the selected one, plus optional policy lock note.
    fn telemetry_levels_card(&self, faces: &Faces, cx: &mut Context<Self>) -> AnyElement {
        let current = self
            .settings_on(Host::HERE)
            .telemetry
            .unwrap_or(self.pages.telemetry_level);
        let current_ix = usize::from(u8::from(current));
        let by = crate::policy::locked("telemetry");
        let here_offline = self
            .machine(Host::HERE)
            .is_some_and(|m| m.up != crate::hub::Up::On);
        let disabled = by.is_some()
            || crate::policy::current().is_err()
            || self.settings_readonly(Host::HERE)
            || here_offline;
        let steps = Level::ALL.map(|l| crate::tr(l.name()));
        let abouts = Level::ALL.map(|l| crate::tr(l.about()));
        let desk = cx.entity();

        let slider_el = SteppedSlider::new("telemetry-stepped-slider", steps)
            .label(crate::tr(if by.is_some() {
                "Telemetry level, locked"
            } else {
                "Telemetry level"
            }))
            .value(current_ix)
            .describe(move |ix| abouts.get(ix).cloned().unwrap_or_default())
            .on_value_change(move |ix, _, cx| {
                if disabled {
                    return;
                }
                let picked = Level::try_from(u8::try_from(ix).unwrap_or(0)).unwrap_or(Level::Usage);
                desk.update(cx, |this, cx| {
                    this.pages.telemetry_level = picked;
                    this.settings_on_mut(Host::HERE).telemetry = Some(picked);
                    if let Some(m) = this.machine_mut(Host::HERE) {
                        m.settings.telemetry = Some(picked);
                    }
                    this.save_settings_on(Host::HERE);
                    this.pages.sent = Default::default();
                    if this.pages.telemetry_preview_open {
                        this.call(Host::HERE, Call::Telemetry(Ask::Show(picked)));
                    }
                    cx.notify();
                });
            });

        let level_rows = Level::ALL.into_iter().enumerate().map(|(ix, l)| {
            let chosen = l == current;
            let last = ix + 1 == Level::ALL.len();
            let name = if chosen {
                crate::tr_with(
                    "%{n} · %{name} · chosen",
                    &[
                        ("n", &u8::from(l).to_string()),
                        ("name", &crate::tr(l.name())),
                    ],
                )
            } else {
                SharedString::from(format!("{} · {}", u8::from(l), crate::tr(l.name())))
            };
            div()
                .relative()
                .flex()
                .items_baseline()
                .gap(px(16.))
                .py(px(8.))
                .px(px(12.))
                .when(!last, |d| {
                    d.border_b_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                })
                .when(chosen, |d| {
                    d.bg(theme::role(ColorRole::LayerSelected01)).child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(3.))
                            .bg(theme::role(ColorRole::BorderInteractive)),
                    )
                })
                .child(
                    div().w(px(168.)).flex_none().child(
                        ui::text(faces, name)
                            .text_size(px(crate::style::CAPTION))
                            .line_height(px(16.))
                            .weight(if chosen {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if chosen {
                                theme::text()
                            } else {
                                theme::text2()
                            }),
                    ),
                )
                .child(
                    ui::fine(faces, crate::tr(l.about()))
                        .flex_1()
                        .min_w(px(0.))
                        .text_color(if chosen {
                            theme::text()
                        } else {
                            theme::text2()
                        }),
                )
        });

        let footer_note = if let Some(by) = &by {
            crate::tr_with(
                "Locked at %{n}, %{name}, by %{by}. Ask whoever manages this Mac to change it.",
                &[
                    ("n", &u8::from(current).to_string()),
                    ("name", &crate::tr(current.name())),
                    ("by", by),
                ],
            )
        } else {
            crate::tr(
                "Each level sends what the one before it does, and more. None sends what you or an agent wrote, a path, a name of yours, a host, an address, a token or an error's words.",
            )
        };

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(20.))
            .w_full()
            .bg(theme::role(ColorRole::Layer01))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        ui::text(faces, crate::tr("What u0 tells"))
                            .text_size(px(14.))
                            .weight(gpui::FontWeight::SEMIBOLD),
                    )
                    .children(by.as_ref().map(|by| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                CarbonGlyph::carbon(CarbonIcon::Locked)
                                    .size_length(px(16.))
                                    .color(theme::role(ColorRole::IconSecondary)),
                            )
                            .child(ui::fine(
                                faces,
                                crate::tr_with("Managed by %{by}", &[("by", by)]),
                            ))
                    })),
            )
            .child(div().when(disabled, |d| d.opacity(0.65)).child(slider_el))
            .child(div().flex().flex_col().children(level_rows))
            .child(ui::fine(faces, footer_note).text_color(theme::text2()))
            .into_any_element()
    }

    /// The Telemetry tab (`U0_TABS` — shared across machines, stored on `Host::HERE`).
    pub(super) fn telemetry_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = self
            .settings_on(Host::HERE)
            .telemetry
            .unwrap_or(self.pages.telemetry_level);
        let at_ix = usize::from(u8::from(current));
        let sent = self.pages.sent[at_ix].clone();
        let preview_open = self.pages.telemetry_preview_open || sent.is_some();
        let here_offline = self
            .machine(Host::HERE)
            .is_some_and(|m| m.up != crate::hub::Up::On);

        let desk_show = cx.entity();
        let show_btn_label = crate::tr(if preview_open { "Hide" } else { "Show" });
        let mut install: Vec<(SharedString, AnyElement)> = vec![
            SRow::new("telemetry-show-row", crate::tr("Show what is sent"))
                .description(crate::tr(
                    "The next day's batch at this level, exactly as it goes.",
                ))
                .disabled(here_offline)
                .control(
                    super::srow::button("telemetry-show", show_btn_label, ui::Weight::Secondary)
                        .disabled(here_offline)
                        .on_click(move |_, _, cx| {
                            desk_show.update(cx, |this, cx| {
                                let cur = this
                                    .settings_on(Host::HERE)
                                    .telemetry
                                    .unwrap_or(this.pages.telemetry_level);
                                let open = this.pages.telemetry_preview_open
                                    || this.pages.sent.iter().any(Option::is_some);
                                if open {
                                    this.pages.telemetry_preview_open = false;
                                    this.pages.sent = Default::default();
                                } else {
                                    this.pages.telemetry_preview_open = true;
                                    this.call(Host::HERE, Call::Telemetry(Ask::Show(cur)));
                                }
                                cx.notify();
                            });
                        }),
                )
                .into_search_row(),
        ];

        if preview_open {
            let desk_hide = cx.entity();
            let desk_where = cx.entity();
            install.push(whole_row(
                "telemetry-preview-row",
                "telemetry json show what is sent",
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        TelemetryPreview::new(
                            "telemetry-sent",
                            TelemetryLevel::Named(crate::tr(current.name())),
                            payload_of(&sent.unwrap_or_else(|| crate::tr("Reading…").to_string())),
                        )
                        .unbounded(true)
                        .texts(preview_texts()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                Button::new("telemetry-hide", crate::tr("Hide"))
                                    .variant(ButtonVariant::Tertiary)
                                    .size(ButtonSize::Sm)
                                    .on_click(move |_, _, cx| {
                                        desk_hide.update(cx, |this, cx| {
                                            this.pages.telemetry_preview_open = false;
                                            this.pages.sent = Default::default();
                                            cx.notify();
                                        });
                                    }),
                            )
                            .child(
                                Button::new("telemetry-where", crate::tr("Where it goes"))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Launch)
                                    .on_click(move |_, _, cx| {
                                        desk_where.update(cx, |this, cx| {
                                            this.browse(
                                                "https://github.com/u0-code/u0/blob/main/website/docs/privacy-security.md",
                                                cx,
                                            );
                                        });
                                    }),
                            ),
                    ),
            ));
        }

        let id = self.pages.install_id.clone();
        let desk_forget = cx.entity();
        install.push(
            SRow::new("telemetry-forget-row", crate::tr("Reset install id"))
                .description(crate::tr(
                    "From the next batch on, this install is sent under a new random id, unlinked from the old.",
                ))
                .disabled(here_offline)
                .control(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .children(id.map(|s| ui::fine_mono(faces, s)))
                        .child(
                            super::srow::button(
                                "telemetry-forget",
                                crate::tr("Reset"),
                                ui::Weight::Secondary,
                            )
                            .disabled(here_offline)
                            .on_click(move |_, _, cx| {
                                desk_forget.update(cx, |this, cx| {
                                    this.call(Host::HERE, Call::Telemetry(Ask::Forget));
                                    this.pages.sent = Default::default();
                                    this.pages.install_id = None;
                                    this.pages.telemetry_reset_alert = true;
                                    cx.notify();
                                });
                            }),
                        ),
                )
                .into_search_row(),
        );

        let mut groups = vec![
            SGroup::bare(vec![(
                "what u0 tells telemetry level off basic usage detailed".into(),
                self.telemetry_levels_card(faces, cx),
            )]),
            SGroup::of(crate::tr("This install"), install),
        ];

        if self.pages.telemetry_reset_alert {
            let desk_dismiss = cx.entity();
            groups.push(SGroup::bare(vec![(
                "install id reset".into(),
                Alert::new("telemetry-reset-alert")
                    .variant(AlertVariant::Success)
                    .full_width(true)
                    .title(crate::tr("Install id reset"))
                    .words(crate::tr(
                        "From the next batch on, this install is sent under a new random id, unlinked from the old one.",
                    ))
                    .on_close(move |_, cx| {
                        desk_dismiss.update(cx, |this, cx| {
                            this.pages.telemetry_reset_alert = false;
                            cx.notify();
                        });
                    })
                    .into_any_element(),
            )]));
        }

        carbon_page(
            self.page_id("settings-telemetry"),
            super::Tab::Telemetry.title(),
            crate::tr(
                "How much u0 tells the people who make it. Counts of how it is used, never what you or your agents write.",
            ),
            self.carbon_settings_banner(super::Tab::Telemetry, cx),
            groups,
            query,
            faces,
        )
    }

    /// Ask, as u0 first opens, how much it may tell: Carbon `ConsentSheet`
    /// (`Dialogs.dc.html`), with close button, full intro text, unbounded named
    /// preview, and `"Continue with %{level}"` proceed action.
    pub(crate) fn ask_telemetry(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.telemetry.is_some()
            || self.settings_refused.is_some()
            || crate::policy::current().is_err()
        {
            return;
        }
        for level in Level::ALL {
            self.call(Host::HERE, Call::Telemetry(Ask::Show(level)));
        }
        self.pages.telemetry_consent_open = true;
        cx.notify();
    }

    /// Render the first-run Carbon `ConsentSheet` modal when open.
    pub(crate) fn telemetry_consent_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.pages.telemetry_consent_open {
            return None;
        }
        let sent = self.pages.sent.clone();
        let reading = crate::tr("Reading…");
        let (desk_continue, desk_close, desk_cancel) = (cx.entity(), cx.entity(), cx.entity());
        let texts = ConsentTexts {
            title: std::rc::Rc::new(|a| crate::tr_with("Welcome to %{app}", &[("app", &a)])),
            intro: std::rc::Rc::new(|_| {
                crate::tr(
                    "Choose what you share to help improve u0. Nothing is sent until you continue, and you can change it any time in Settings › Telemetry.",
                )
            }),
            slider: crate::tr("Telemetry"),
            levels: Level::ALL.map(|l| crate::tr(l.name())),
            describe: [
                crate::tr("Nothing leaves this Mac."),
                crate::tr("Once a day: version and switched-on agents."),
                crate::tr("Basic, plus daily feature and session counts."),
                crate::tr("Usage, plus startup timing, memory and models."),
            ],
            share_nothing: crate::tr("Keep telemetry off"),
            proceed: std::rc::Rc::new(|lvl| {
                crate::tr_with("Continue with %{level}", &[("level", &lvl)])
            }),
        };
        let sheet = ConsentSheet::new("first-run-telemetry")
            .app_name("u0")
            .default_level(1)
            .actions(ConsentActions::Dialog)
            .texts(texts)
            .telemetry_texts(preview_texts())
            .payload(move |lvl| {
                sent.get(lvl)
                    .cloned()
                    .flatten()
                    .map_or_else(|| Payload::String(reading.clone()), |b| payload_of(&b))
            })
            .on_continue(move |lvl, _, cx| {
                let chosen = Level::try_from(u8::try_from(lvl).unwrap_or(0)).unwrap_or(Level::Off);
                desk_continue.update(cx, |d, cx| {
                    d.pages.telemetry_consent_open = false;
                    d.pages.telemetry_level = chosen;
                    d.settings.telemetry = Some(chosen);
                    if let Some(m) = d.machine_mut(Host::HERE) {
                        m.settings.telemetry = Some(chosen);
                    }
                    d.save_settings_on(Host::HERE);
                    cx.notify();
                });
            });

        let look = ModalLook::current();
        let focus = window
            .use_keyed_state("telemetry-consent-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let close_btn = div().absolute().top(px(8.)).right(px(8.)).child(
            Button::new("close-telemetry-consent", crate::tr("Close"))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon_only(true)
                .icon(CarbonIcon::Close)
                .on_click(move |_, _, cx| {
                    desk_close.update(cx, |d, cx| {
                        d.pages.telemetry_consent_open = false;
                        cx.notify();
                    });
                }),
        );
        let surface = div()
            .relative()
            .w(px(512.))
            .bg(look.container)
            .border_1()
            .border_color(look.border)
            .occlude()
            .child(sheet)
            .child(close_btn);
        let scrim = div()
            .id("telemetry-consent-scrim")
            .size_full()
            .bg(look.scrim)
            .occlude()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            });
        Some(
            gpui::base::Dialog::new(cx)
                .open(true)
                .focus_handle(focus)
                .accessibility_label(crate::tr("Telemetry"))
                .close_on_backdrop_press(false)
                .on_ok(|_, _, cx| {
                    cx.propagate();
                    false
                })
                .on_cancel(move |_, _, cx| {
                    desk_cancel.update(cx, |d, cx| {
                        d.pages.telemetry_consent_open = false;
                        cx.notify();
                    });
                    false
                })
                .backdrop(scrim)
                .popup(surface)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_shows_the_batch_the_server_answered_field_for_field() {
        let shown = payload_of(
            r#"{"level":1,"version":"0.2.0","agents":{"codex":"0.9.4"},"listening":true}"#,
        );
        assert_eq!(
            shown,
            Payload::Object(vec![
                ("level".into(), Payload::Number(1.)),
                ("version".into(), Payload::String("0.2.0".into())),
                (
                    "agents".into(),
                    Payload::Object(vec![("codex".into(), Payload::String("0.9.4".into()))])
                ),
                ("listening".into(), Payload::Bool(true)),
            ])
        );
        let refused = "telemetry.json does not read, so nothing is sent.";
        assert_eq!(payload_of(refused), Payload::String(refused.into()));
    }
}
