//! Settings › Telemetry (`SetTelemetry.dc.html`), and the first-run
//! consent sheet (`ConsentSheet` on `Dialogs.dc.html`): how much the server
//! tells the people who make u0 (`telemetry`), on Carbon `SteppedSlider`;
//! the batch that would go next, shown exactly; and a new id for this
//! install.

use gpui::component::{
    WindowExt as _,
    slider::{SliderEvent, SliderState},
};
use gpui::{AnyElement, Context, Entity, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        alert::{Alert, AlertVariant},
        button::{Button, ButtonSize, ButtonVariant},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    tokens::ColorRole,
    u0::{
        primitives::SteppedSlider,
        settings::{Payload, TelemetryPreview, TelemetryPreviewTexts},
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

/// Kept for `Pages::level` compatibility across `desk.rs`.
pub fn slider(level: Level, window: &mut Window, cx: &mut Context<Desk>) -> Entity<SliderState> {
    let state = cx.new(|_| {
        SliderState::new()
            .min(0.)
            .max(3.)
            .step(1.)
            .default_value(f32::from(u8::from(level)))
    });
    cx.subscribe_in(
        &state,
        window,
        |this, state, e: &SliderEvent, window, cx| {
            window.refresh();
            if let SliderEvent::Release(_) = e {
                let at = state.read(cx).value().start().round().clamp(0., 3.) as u8;
                let level = Level::try_from(at).unwrap_or(Level::Usage);
                let on = this.pages.on;
                this.pages.telemetry_level = level;
                if this.settings_on(on).telemetry.is_some() {
                    this.settings_on_mut(on).telemetry = Some(level);
                    this.save_settings_on(on);
                }
                this.pages.sent = Default::default();
                cx.notify();
            }
        },
    )
    .detach();
    state
}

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

impl Desk {
    /// The `"What u0 tells"` card (`SetTelemetry.dc.html` `.tl-box`):
    /// `SteppedSlider`, 4 level rows with `" · chosen"` on the selected one
    /// and no 3px blue left bar, plus optional policy lock note.
    fn telemetry_levels_card(&self, faces: &Faces, cx: &mut Context<Self>) -> AnyElement {
        let on = self.pages.on;
        let current = self
            .settings_on(on)
            .telemetry
            .unwrap_or(self.pages.telemetry_level);
        let current_ix = usize::from(u8::from(current));
        let by = crate::policy::locked("telemetry");
        let disabled = by.is_some() || self.edited_unreadable() || self.edited_offline();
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
                    let on = this.pages.on;
                    this.pages.telemetry_level = picked;
                    if this.settings_on(on).telemetry.is_some() {
                        this.settings_on_mut(on).telemetry = Some(picked);
                        this.save_settings_on(on);
                    }
                    this.pages.sent = Default::default();
                    if this.pages.telemetry_preview_open {
                        this.call(on, Call::Telemetry(Ask::Show(picked)));
                    }
                    cx.notify();
                });
            });

        let level_rows = Level::ALL.map(|l| {
            let chosen = l == current;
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
                .flex()
                .items_baseline()
                .gap(px(16.))
                .py(px(8.))
                .px(px(12.))
                .border_t_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .when(chosen, |d| d.bg(theme::role(ColorRole::LayerSelected01)))
                .child(
                    div().w(px(168.)).flex_none().child(
                        ui::text(faces, name)
                            .text_size(px(crate::style::BODY))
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
                        .text_color(theme::text2()),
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

    /// The Telemetry tab, of the server the settings are of.
    pub(super) fn telemetry_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = self.pages.on;
        let current = self
            .settings_on(on)
            .telemetry
            .unwrap_or(self.pages.telemetry_level);
        let at_ix = usize::from(u8::from(current));
        let sent = self.pages.sent[at_ix].clone();
        let preview_open = self.pages.telemetry_preview_open || sent.is_some();

        let desk_show = cx.entity();
        let show_btn_label = crate::tr(if preview_open { "Hide" } else { "Show" });
        let mut install: Vec<(SharedString, AnyElement)> = vec![
            SRow::new("telemetry-show-row", crate::tr("Show what is sent"))
                .description(crate::tr(
                    "The next day's batch at this level, exactly as it goes.",
                ))
                .control(
                    super::srow::button("telemetry-show", show_btn_label, ui::Weight::Secondary)
                        .on_click(move |_, _, cx| {
                            desk_show.update(cx, |this, cx| {
                                let cur = this
                                    .settings_on(this.pages.on)
                                    .telemetry
                                    .unwrap_or(this.pages.telemetry_level);
                                let open = this.pages.telemetry_preview_open
                                    || this.pages.sent.iter().any(Option::is_some);
                                if open {
                                    this.pages.telemetry_preview_open = false;
                                    this.pages.sent = Default::default();
                                } else {
                                    this.pages.telemetry_preview_open = true;
                                    this.call(this.pages.on, Call::Telemetry(Ask::Show(cur)));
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
                "telemetry json",
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        TelemetryPreview::new(
                            "telemetry-sent",
                            u32::from(u8::from(current)),
                            payload_of(&sent.unwrap_or_else(|| crate::tr("Reading…").to_string())),
                        )
                        .texts(TelemetryPreviewTexts {
                            at_level: std::rc::Rc::new(|n| {
                                crate::tr_with("What is sent at level %{n}", &[("n", &n.to_string())])
                            }),
                            copy: crate::tr("Copy JSON"),
                            copied: crate::tr("Copied"),
                            ..TelemetryPreviewTexts::default()
                        }),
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
                            .on_click(move |_, _, cx| {
                                desk_forget.update(cx, |this, cx| {
                                    this.call(this.pages.on, Call::Telemetry(Ask::Forget));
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
            SGroup::of(
                crate::tr("What u0 tells"),
                vec![whole_row(
                    "telemetry-levels",
                    "telemetry level off basic usage detailed",
                    self.telemetry_levels_card(faces, cx),
                )],
            ),
            SGroup::of(crate::tr("This install"), install),
        ];

        if self.pages.telemetry_reset_alert {
            let desk_dismiss = cx.entity();
            groups.push(SGroup::of(
                "",
                vec![whole_row(
                    "telemetry-reset-alert-row",
                    "install id reset",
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
                        }),
                )],
            ));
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
    /// (`Dialogs.dc.html`), with `.close_button(true)`, concise 1-line
    /// descriptions, and `"Continue"` proceed action.
    pub(crate) fn ask_telemetry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.telemetry.is_some()
            || self.settings_refused.is_some()
            || crate::policy::current().is_err()
        {
            return;
        }
        for level in Level::ALL {
            self.call(Host::HERE, Call::Telemetry(Ask::Show(level)));
        }
        let desk = cx.entity();
        let shown = cx.new(|cx| {
            crate::desk::Over::new(
                desk.clone(),
                |d, _, cx| {
                    use u0ui::u0::settings::{ConsentActions, ConsentSheet, ConsentTexts};
                    let sent = d.pages.sent.clone();
                    let reading = crate::tr("Reading…");
                    let desk = cx.entity();
                    let texts = ConsentTexts {
                        title: std::rc::Rc::new(|a| {
                            crate::tr_with("Welcome to %{app}", &[("app", &a)])
                        }),
                        intro: std::rc::Rc::new(|_| {
                            crate::tr(
                                "Nothing is sent until you continue. Change it any time in Settings › Telemetry.",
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
                        proceed: std::rc::Rc::new(|_| crate::tr("Continue")),
                    };
                    ConsentSheet::new("first-run-telemetry")
                        .app_name("u0")
                        .default_level(1)
                        .actions(ConsentActions::Dialog)
                        .texts(texts)
                        .payload(move |lvl| {
                            sent.get(lvl).cloned().flatten().map_or_else(
                                || Payload::String(reading.clone()),
                                |b| payload_of(&b),
                            )
                        })
                        .on_continue(move |lvl, window, cx| {
                            window.close_dialog(cx);
                            let chosen = Level::try_from(u8::try_from(lvl).unwrap_or(0))
                                .unwrap_or(Level::Off);
                            desk.update(cx, |d, cx| {
                                d.settings.telemetry = Some(chosen);
                                d.save_settings_on(Host::HERE);
                                cx.notify();
                            });
                        })
                        .into_any_element()
                },
                cx,
            )
        });
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .w(px(512.))
                .p_0()
                .rounded_none()
                .border_0()
                .close_button(true)
                .overlay_closable(false)
                .child(shown.clone())
        });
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
