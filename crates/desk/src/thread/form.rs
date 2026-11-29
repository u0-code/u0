//! What an agent asks a person for beyond a permission (ACP's
//! elicitation): inline Carbon cards (`RequestCard` for URL sign-ins,
//! `UserInputCard` for single- and multi-select choice questions, and
//! `Layer01` Carbon field cards for freeform and mixed-type schemas) above
//! the open composer.

use std::collections::{BTreeMap, BTreeSet};

use agent_client_protocol::v1::schema::{
    CreateElicitationResponse, ElicitationAcceptAction, ElicitationAction, ElicitationContentValue,
    ElicitationPropertySchema, ElicitationSchema, MultiSelectItems,
};
use gpui::component::input::{InputEvent, InputState};
use gpui::{Context, Entity, FontWeight, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::button::{Button as CarbonButton, ButtonSize, ButtonVariant},
    icons::{CarbonIcon, Icon as CarbonGlyph},
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::fields::{InlineCheck, field_fill, line_input},
};

use crate::{
    acp::Answer,
    desk::Desk,
    fonts::Faces,
    session::{Elicit, Session},
    theme, ui,
};

/// The choices a property of a form offers, each by its value and what it
/// is called, each once: none for one answered in words.
fn listed(p: &ElicitationPropertySchema) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = match p {
        ElicitationPropertySchema::String(p) => match (&p.one_of, &p.enum_values) {
            (Some(o), _) => o
                .iter()
                .map(|o| (o.value.clone(), o.title.clone()))
                .collect(),
            (_, Some(e)) => e.iter().map(|v| (v.clone(), v.clone())).collect(),
            _ => Vec::new(),
        },
        ElicitationPropertySchema::Boolean(_) => {
            vec![
                ("true".into(), crate::tr("Yes").into()),
                ("false".into(), crate::tr("No").into()),
            ]
        }
        ElicitationPropertySchema::Array(p) => match &p.items {
            MultiSelectItems::String(i) => {
                i.values.iter().map(|v| (v.clone(), v.clone())).collect()
            }
            MultiSelectItems::Titled(i) => (i.options.iter())
                .map(|o| (o.value.clone(), o.title.clone()))
                .collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let mut seen = std::collections::HashSet::new();
    out.retain(|(v, _)| seen.insert(v.clone()));
    out
}

/// Schema properties ordered with `schema.required` keys first (preserving the
/// agent's authored question sequence when `properties` was deserialized into
/// `BTreeMap`), followed by any remaining optional keys.
fn ordered_properties(schema: &ElicitationSchema) -> Vec<(&String, &ElicitationPropertySchema)> {
    let mut out = Vec::with_capacity(schema.properties.len());
    let mut seen = std::collections::HashSet::new();
    if let Some(req) = &schema.required {
        for key in req {
            if let Some((k, p)) = schema.properties.get_key_value(key)
                && seen.insert(k.as_str())
            {
                out.push((k, p));
            }
        }
    }
    for (k, p) in &schema.properties {
        if seen.insert(k.as_str()) {
            out.push((k, p));
        }
    }
    out
}

/// Convert a `UserInputCard` submitted answer text back into its typed
/// `ElicitationContentValue`, mapping option labels back to schema values and
/// splitting `\n`-joined multi-select answers for `Array` properties.
fn parse_choice_answer(
    p: &ElicitationPropertySchema,
    opts: &[(String, String)],
    chosen: &str,
) -> Option<ElicitationContentValue> {
    let resolve = |label: &str| {
        opts.iter()
            .find(|(_, l)| l == label)
            .map_or_else(|| label.to_owned(), |(v, _)| v.clone())
    };
    match p {
        ElicitationPropertySchema::Boolean(_) => {
            let raw = resolve(chosen.trim());
            (!raw.is_empty()).then_some(ElicitationContentValue::Boolean(raw == "true"))
        }
        ElicitationPropertySchema::Array(_) => {
            let vals: Vec<String> = chosen
                .split('\n')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(resolve)
                .collect();
            (!vals.is_empty()).then_some(ElicitationContentValue::StringArray(vals))
        }
        _ => {
            let trimmed = chosen.trim();
            (!trimmed.is_empty()).then(|| ElicitationContentValue::String(resolve(trimmed)))
        }
    }
}

/// Metadata `(title, description)` of an elicitation property.
fn property_text(p: &ElicitationPropertySchema) -> (Option<String>, Option<String>) {
    match p {
        ElicitationPropertySchema::String(s) => (s.title.clone(), s.description.clone()),
        ElicitationPropertySchema::Number(n) => (n.title.clone(), n.description.clone()),
        ElicitationPropertySchema::Integer(i) => (i.title.clone(), i.description.clone()),
        ElicitationPropertySchema::Boolean(b) => (b.title.clone(), b.description.clone()),
        ElicitationPropertySchema::Array(a) => (a.title.clone(), a.description.clone()),
        _ => (None, None),
    }
}

/// Initial choice selection(s) seeded from a property's `default`.
fn default_choices(p: &ElicitationPropertySchema, opts: &[(String, String)]) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for (val, _) in opts {
        let on = match p {
            ElicitationPropertySchema::String(s) => s.default.as_deref() == Some(val.as_str()),
            ElicitationPropertySchema::Boolean(b) => {
                b.default.map(|d| d.to_string()).as_deref() == Some(val.as_str())
            }
            ElicitationPropertySchema::Array(a) => a
                .default
                .as_ref()
                .is_some_and(|d| d.iter().any(|x| x == val)),
            _ => false,
        };
        if on {
            set.insert(val.clone());
        }
    }
    set
}

/// What was answered, in words, for the thread.
fn said(content: &BTreeMap<String, ElicitationContentValue>) -> String {
    content
        .iter()
        .map(|(k, v)| {
            let v = match v {
                ElicitationContentValue::String(s) => s.clone(),
                ElicitationContentValue::Integer(n) => n.to_string(),
                ElicitationContentValue::Number(n) => n.to_string(),
                ElicitationContentValue::Boolean(b) => {
                    crate::tr(if *b { "yes" } else { "no" }).into()
                }
                ElicitationContentValue::StringArray(a) => a.join(", "),
                _ => String::new(),
            };
            format!("{k}: {v}")
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

type ChoicePairs = Vec<(String, String)>;

/// Keyed state for a multi-field Carbon elicitation form.
struct MixedFormState {
    inputs: Vec<Entity<InputState>>,
    choices: Vec<BTreeSet<String>>,
    error: Option<SharedString>,
}

impl Desk {
    /// Read-only elicitation card shown when viewing a remote `Scope::Read`
    /// guest session (`Guest.dc.html:140, 153`): preserves question details
    /// while disabling all action buttons and omitting callbacks.
    fn guest_elicit_card(
        &self,
        faces: &Faces,
        s: &Session,
        scope: &str,
        e: &Elicit,
        host_name: &str,
    ) -> gpui::AnyElement {
        let agent = &s.meta.agent;
        let short_name = self.short_name_of(agent);
        let note = div()
            .flex()
            .items_start()
            .gap(px(8.))
            .type_style(TypeStyle::Label01)
            .text_color(theme::role(ColorRole::TextSecondary))
            .child(
                CarbonGlyph::carbon(CarbonIcon::Information)
                    .size_length(px(16.))
                    .color(theme::role(ColorRole::IconSecondary))
                    .flex_none(),
            )
            .child(crate::tr_with(
                "Waiting for %{host} to answer.",
                &[("host", &host_name)],
            ));
        if e.url.is_some() {
            let name = self.name_of(agent);
            let row = |k: SharedString, v: SharedString| {
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .child(
                        ui::text(faces, k)
                            .w(px(96.))
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(theme::text2()),
                    )
                    .child(ui::text(faces, v).flex_1().min_w(px(0.)))
            };
            let about = div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(12.))
                .bg(theme::role(ColorRole::Layer02))
                .child(row(
                    crate::tr("Opens"),
                    crate::tr_with(
                        "The link %{name} gave, in your default browser",
                        &[("name", &name)],
                    ),
                ))
                .child(row(
                    crate::tr("Kept by"),
                    crate::tr_with(
                        "%{name}, as it keeps its own sign-ins; u0 stores nothing",
                        &[("name", &name)],
                    ),
                ));
            return div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .w_full()
                .p(px(16.))
                .bg(theme::role(ColorRole::Layer01))
                .border_1()
                .border_color(theme::role(ColorRole::BorderStrong01))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            CarbonGlyph::carbon(CarbonIcon::Password)
                                .size_length(px(16.))
                                .color(theme::role(ColorRole::IconPrimary))
                                .flex_none(),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .type_style(TypeStyle::BodyCompact01)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::role(ColorRole::TextPrimary))
                                .child(crate::tr_with(
                                    "%{name} needs you to sign in",
                                    &[("name", &name)],
                                )),
                        ),
                )
                .when(!e.message.trim().is_empty(), |d| {
                    d.child(
                        div()
                            .type_style(TypeStyle::Body01)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(e.message.clone()),
                    )
                })
                .child(about)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            CarbonButton::new(
                                SharedString::from(format!("elicit-guest-url-yes-{scope}")),
                                crate::tr("Open in browser"),
                            )
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .disabled(true),
                        )
                        .child(
                            CarbonButton::new(
                                SharedString::from(format!("elicit-guest-url-no-{scope}")),
                                crate::tr("Go on without it"),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .disabled(true),
                        ),
                )
                .child(note)
                .into_any_element();
        }

        let title = crate::tr_with("%{name} asks", &[("name", &short_name)]);
        let mut fields = div().flex().flex_col().gap(px(12.));
        let mut has_fields = false;
        if let Some(schema) = &e.form {
            let required: BTreeSet<&str> = schema
                .required
                .as_deref()
                .unwrap_or_default()
                .iter()
                .map(String::as_str)
                .collect();
            for (name, p) in ordered_properties(schema) {
                has_fields = true;
                let (t_opt, d_opt) = property_text(p);
                let heading = t_opt.unwrap_or_else(|| name.clone());
                let label_text: SharedString = if required.contains(name.as_str()) {
                    heading.into()
                } else {
                    crate::tr_with("%{name} (optional)", &[("name", &heading)])
                };
                let opts = listed(p);
                let control = if opts.is_empty() {
                    div()
                        .flex()
                        .items_center()
                        .min_h(px(32.))
                        .px(px(12.))
                        .bg(field_fill(true))
                        .border_b_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .type_style(TypeStyle::BodyCompact01)
                        .text_color(theme::role(ColorRole::TextDisabled))
                        .child(crate::tr("Your answer"))
                        .into_any_element()
                } else {
                    let defaults = default_choices(p, &opts);
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .children(opts.into_iter().map(|(val, label)| {
                            let chosen = defaults.contains(&val);
                            let (fill, frame) = u0ui::t3::timeline::option_colors(false, chosen);
                            div()
                                .flex()
                                .items_center()
                                .min_h(px(32.))
                                .px(px(12.))
                                .bg(fill)
                                .when_some(frame, |d, c| d.border_2().border_color(c))
                                .when(frame.is_none(), |d| {
                                    d.border_1()
                                        .border_color(theme::role(ColorRole::BorderSubtle01))
                                })
                                .type_style(TypeStyle::BodyCompact01)
                                .text_color(theme::role(ColorRole::TextDisabled))
                                .child(label)
                        }))
                        .into_any_element()
                };
                fields = fields.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .type_style(TypeStyle::Label01)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::role(ColorRole::TextPrimary))
                                .child(label_text),
                        )
                        .when_some(d_opt, |d, desc| {
                            d.child(
                                div()
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextSecondary))
                                    .child(desc),
                            )
                        })
                        .child(control),
                );
            }
        }
        let primary_label = match &e.form {
            Some(f) if f.properties.len() > 1 => crate::tr("Submit answers"),
            Some(_) => crate::tr("Submit answer"),
            None => crate::tr("Answer"),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .w_full()
            .p(px(16.))
            .bg(theme::role(ColorRole::Layer01))
            .border_1()
            .border_color(theme::role(ColorRole::BorderStrong01))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        CarbonGlyph::carbon(CarbonIcon::Chat)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::IconPrimary))
                            .flex_none(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .type_style(TypeStyle::BodyCompact01)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(title),
                    ),
            )
            .when(!e.message.trim().is_empty(), |d| {
                d.child(
                    div()
                        .type_style(TypeStyle::Body01)
                        .text_color(theme::role(ColorRole::TextPrimary))
                        .child(e.message.clone()),
                )
            })
            .when(has_fields, |d| d.child(fields))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        CarbonButton::new(
                            SharedString::from(format!("elicit-guest-sub-{scope}")),
                            primary_label,
                        )
                        .variant(ButtonVariant::Primary)
                        .size(ButtonSize::Sm)
                        .disabled(true),
                    )
                    .child(
                        CarbonButton::new(
                            SharedString::from(format!("elicit-guest-dec-{scope}")),
                            crate::tr("Decline"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .disabled(true),
                    ),
            )
            .child(note)
            .into_any_element()
    }

    /// Inline card in the thread for an unanswered elicitation (`ThreadQuestions`
    /// board): `RequestCard` for URL elicitations, `UserInputCard` for choice
    /// questionnaires (single- and multi-select), and Carbon `Layer01` field
    /// cards for freeform `ask_user` or mixed multi-field schemas, while leaving
    /// the main composer open below.
    pub(super) fn inline_elicit_card(
        &self,
        faces: &Faces,
        s: &Session,
        item_key: &str,
        e: &Elicit,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use u0ui::t3::timeline::{
            InputOption, InputQuestion, RequestCard, UserInputCard, UserInputTexts, option_colors,
        };
        let pane = if window.is_some() { "m" } else { "s" };
        let state_scope = format!("{item_key}-{}", e.id);
        let scope = format!("{pane}-{state_scope}");
        if let Some(guest_host) = self
            .machine(s.host)
            .filter(|_| self.is_read_only_host(s.host))
            .map(|m| m.name.clone())
        {
            return self.guest_elicit_card(faces, s, &scope, e, &guest_host);
        }
        let (agent, key, id) = (s.meta.agent.clone(), s.key, e.id);
        let short_name = self.short_name_of(&agent);
        let title = crate::tr_with("%{name} asks", &[("name", &short_name)]);
        if let Some(url) = e.url.clone() {
            let desk_yes = cx.entity();
            let desk_no = cx.entity();
            let (agent_yes, agent_no) = (agent.clone(), agent);
            let name = self.name_of(&agent_yes);
            let row = |k: gpui::SharedString, v: gpui::SharedString| {
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .child(
                        ui::text(faces, k)
                            .w(px(96.))
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(theme::text2()),
                    )
                    .child(ui::text(faces, v).flex_1().min_w(px(0.)))
            };
            let about = div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(row(
                    crate::tr("Opens"),
                    crate::tr_with(
                        "The link %{name} gave, in your default browser",
                        &[("name", &name)],
                    ),
                ))
                .child(row(
                    crate::tr("Kept by"),
                    crate::tr_with(
                        "%{name}, as it keeps its own sign-ins; u0 stores nothing",
                        &[("name", &name)],
                    ),
                ))
                .child(
                    ui::text(
                        faces,
                        crate::tr_with(
                            "The thread waits. Go on without it to let %{name} continue.",
                            &[("name", &name)],
                        ),
                    )
                    .text_size(px(12.))
                    .text_color(theme::text2()),
                );
            return RequestCard::new(
                gpui::SharedString::from(format!("elicit-url-{scope}")),
                crate::tr_with("%{name} needs you to sign in", &[("name", &name)]),
                crate::tr("Open in browser"),
                crate::tr("Go on without it"),
            )
            .icon(u0ui::Icon::carbon(u0ui::icons::CarbonIcon::Password))
            .body(e.message.clone())
            .preview(about)
            .on_primary(move |_, cx| {
                desk_yes.update(cx, |this, cx| {
                    this.browse(&url, cx);
                    let yes = CreateElicitationResponse::new(ElicitationAction::Accept(
                        ElicitationAcceptAction::new(),
                    ));
                    let words = crate::tr_with("Opened %{url}", &[("url", &url)]);
                    this.answer_form(&agent_yes, key, id, Answer::Form(yes), &words, cx);
                });
            })
            .on_secondary(move |_, cx| {
                desk_no.update(cx, |this, cx| {
                    let no = CreateElicitationResponse::new(ElicitationAction::Decline);
                    this.answer_form(
                        &agent_no,
                        key,
                        id,
                        Answer::Form(no),
                        &crate::tr("Declined"),
                        cx,
                    );
                });
            })
            .into_any_element();
        }
        if let Some(schema) = &e.form
            && !schema.properties.is_empty()
            && schema.properties.values().all(|p| !listed(p).is_empty())
        {
            let prop_meta: Vec<(String, ElicitationPropertySchema, ChoicePairs)> =
                ordered_properties(schema)
                    .into_iter()
                    .map(|(name, p)| (name.clone(), p.clone(), listed(p)))
                    .collect();
            let qs: Vec<InputQuestion> = prop_meta
                .iter()
                .map(|(name, p, opts)| {
                    let (t_opt, d_opt) = property_text(p);
                    let q_text = t_opt.or(d_opt).unwrap_or_else(|| {
                        if prop_meta.len() == 1 && !e.message.trim().is_empty() {
                            e.message.clone()
                        } else {
                            name.clone()
                        }
                    });
                    let is_multi = matches!(p, ElicitationPropertySchema::Array(_));
                    let allow_other = matches!(p, ElicitationPropertySchema::String(_));
                    let defaults = default_choices(p, opts);
                    let options = opts
                        .iter()
                        .map(|(val, label)| {
                            InputOption::new(label.clone()).default_choice(defaults.contains(val))
                        })
                        .collect();
                    InputQuestion::new(q_text, options)
                        .allow_other(allow_other)
                        .multiple(is_multi)
                })
                .collect();
            let desk_sub = cx.entity();
            let desk_skip = cx.entity();
            let (agent_sub, agent_skip) = (agent.clone(), agent);
            let texts = UserInputTexts {
                title: title.clone(),
                progress: std::rc::Rc::new(|i, n| {
                    crate::tr_with("Question %{i} of %{n}", &[("i", &i), ("n", &n)])
                }),
                other_placeholder: crate::tr("Something else…"),
                back: crate::tr("Back"),
                skip: crate::tr("Skip"),
                next: crate::tr("Next question"),
                submit_one: crate::tr("Submit answer"),
                submit_all: crate::tr("Submit answers"),
            };
            return UserInputCard::new(
                gpui::SharedString::from(format!("elicit-card-{scope}")),
                qs,
            )
            .title(title)
            .texts(texts)
            .on_submit(move |answers, _, cx| {
                let mut out = BTreeMap::new();
                for (idx, chosen_label) in answers {
                    let Some((name, p, opts)) = prop_meta.get(idx) else {
                        continue;
                    };
                    if let Some(val) = parse_choice_answer(p, opts, chosen_label.as_ref()) {
                        out.insert(name.clone(), val);
                    }
                }
                let words = said(&out);
                let resp = CreateElicitationResponse::new(ElicitationAction::Accept(
                    ElicitationAcceptAction::new().content(out),
                ));
                desk_sub.update(cx, |this, cx| {
                    this.answer_form(&agent_sub, key, id, Answer::Form(resp), &words, cx);
                });
            })
            .on_skip(move |_, cx| {
                desk_skip.update(cx, |this, cx| {
                    let no = CreateElicitationResponse::new(ElicitationAction::Decline);
                    this.answer_form(
                        &agent_skip,
                        key,
                        id,
                        Answer::Form(no),
                        &crate::tr("Declined"),
                        cx,
                    );
                });
            })
            .into_any_element();
        }
        // Freeform `ask_user` (or single-field text/numeric schema): clean
        // Carbon `Layer01` card matching `#h-ask` on `PermissionCards.dc.html`.
        let single_prop = e
            .form
            .as_ref()
            .filter(|f| f.properties.len() == 1)
            .and_then(|f| {
                ordered_properties(f)
                    .into_iter()
                    .next()
                    .map(|(k, v)| (k.clone(), v.clone()))
            });
        if let Some(win) = window {
            if e.form.is_none() || single_prop.is_some() {
                let default_val = single_prop
                    .as_ref()
                    .and_then(|(_, p)| match p {
                        ElicitationPropertySchema::String(s) => s.default.clone(),
                        ElicitationPropertySchema::Number(n) => n.default.map(|v| v.to_string()),
                        ElicitationPropertySchema::Integer(i) => i.default.map(|v| v.to_string()),
                        _ => None,
                    })
                    .unwrap_or_default();
                let input_state = win.use_keyed_state(
                    SharedString::from(format!("ask-user-input-{state_scope}")),
                    cx,
                    |win, cx| {
                        let st = InputState::new(win, cx);
                        if default_val.is_empty() {
                            st
                        } else {
                            st.default_value(default_val)
                        }
                    },
                );
                let field_err = win.use_keyed_state(
                    SharedString::from(format!("ask-user-err-{state_scope}")),
                    cx,
                    |_, _| None::<SharedString>,
                );
                let field_name = single_prop
                    .as_ref()
                    .map_or_else(|| "answer".to_owned(), |(k, _)| k.clone());
                let field_schema = single_prop.map(|(_, p)| p);
                let submit_freeform = {
                    let agent = agent.clone();
                    let input_state = input_state.clone();
                    let field_err = field_err.clone();
                    let field_name = field_name.clone();
                    let field_schema = field_schema.clone();
                    let desk = cx.entity();
                    move |cx: &mut gpui::App| {
                        let val_str = input_state.read(cx).value().trim().to_owned();
                        if val_str.is_empty() {
                            return;
                        }
                        let val = match &field_schema {
                            Some(ElicitationPropertySchema::Integer(_)) => {
                                let Ok(n) = val_str.parse::<i64>() else {
                                    field_err.update(cx, |e, cx| {
                                        *e = Some(crate::tr("A number, please."));
                                        cx.notify();
                                    });
                                    return;
                                };
                                ElicitationContentValue::Integer(n)
                            }
                            Some(ElicitationPropertySchema::Number(_)) => {
                                let Ok(n) = val_str.parse::<f64>() else {
                                    field_err.update(cx, |e, cx| {
                                        *e = Some(crate::tr("A number, please."));
                                        cx.notify();
                                    });
                                    return;
                                };
                                ElicitationContentValue::Number(n)
                            }
                            _ => ElicitationContentValue::String(val_str.clone()),
                        };
                        let mut out = BTreeMap::new();
                        out.insert(field_name.clone(), val);
                        let resp = CreateElicitationResponse::new(ElicitationAction::Accept(
                            ElicitationAcceptAction::new().content(out),
                        ));
                        desk.update(cx, |this, cx| {
                            this.answer_form(&agent, key, id, Answer::Form(resp), &val_str, cx);
                        });
                    }
                };
                let hooked = win.use_keyed_state(
                    SharedString::from(format!("ask-user-hook-{state_scope}")),
                    cx,
                    |_, _| false,
                );
                if !*hooked.read(cx) {
                    hooked.update(cx, |h, _| *h = true);
                    let submit_enter = submit_freeform.clone();
                    cx.subscribe(&input_state, move |_, _, ev: &InputEvent, cx| {
                        if matches!(ev, InputEvent::PressEnter { .. }) {
                            submit_enter(cx);
                        }
                    })
                    .detach();
                }
                let decline_agent = agent.clone();
                let desk_decline = cx.entity();
                let ask_heading = crate::tr_with("%{name} asks you", &[("name", &short_name)]);
                let err_msg = field_err.read(cx).clone();
                let field_box = line_input(
                    &input_state,
                    false,
                    field_fill(true),
                    Some(crate::tr("Your answer")),
                    win,
                    cx,
                );
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .w_full()
                    .p(px(16.))
                    .bg(theme::role(ColorRole::Layer01))
                    .border_1()
                    .border_color(theme::role(ColorRole::BorderStrong01))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                CarbonGlyph::carbon(CarbonIcon::Chat)
                                    .size_length(px(16.))
                                    .color(theme::role(ColorRole::IconPrimary))
                                    .flex_none(),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .type_style(TypeStyle::BodyCompact01)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::role(ColorRole::TextPrimary))
                                    .child(ask_heading),
                            )
                            .child(
                                div()
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextSecondary))
                                    .child("ask_user"),
                            ),
                    )
                    .child(
                        div()
                            .type_style(TypeStyle::Body01)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(e.message.clone()),
                    )
                    .child(field_box)
                    .when_some(err_msg, |d, msg| {
                        d.child(
                            div()
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextError))
                                .child(msg),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!("ask-answer-{scope}")),
                                    crate::tr("Answer"),
                                )
                                .variant(ButtonVariant::Primary)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, _, cx| submit_freeform(cx)),
                            )
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!("ask-decline-{scope}")),
                                    crate::tr("Decline"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, _, cx| {
                                    desk_decline.update(cx, |this, cx| {
                                        let no = CreateElicitationResponse::new(
                                            ElicitationAction::Decline,
                                        );
                                        this.answer_form(
                                            &decline_agent,
                                            key,
                                            id,
                                            Answer::Form(no),
                                            &crate::tr("Declined"),
                                            cx,
                                        );
                                    });
                                }),
                            ),
                    )
                    .into_any_element();
            }

            // Multi-field schema with freeform / numeric / mixed properties:
            // Carbon `Layer01` form card in `schema.required` order.
            if let Some(schema) = &e.form {
                let props: Vec<(String, ElicitationPropertySchema, ChoicePairs)> =
                    ordered_properties(schema)
                        .into_iter()
                        .map(|(k, p)| (k.clone(), p.clone(), listed(p)))
                        .collect();
                let required: BTreeSet<String> = schema
                    .required
                    .clone()
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
                let state = win.use_keyed_state(
                    SharedString::from(format!("mixed-elicit-{state_scope}")),
                    cx,
                    {
                        let props = props.clone();
                        move |win, cx| {
                            let inputs = props
                                .iter()
                                .map(|(_, p, _)| {
                                    let start = match p {
                                        ElicitationPropertySchema::String(s) => s.default.clone(),
                                        ElicitationPropertySchema::Number(n) => {
                                            n.default.map(|v| v.to_string())
                                        }
                                        ElicitationPropertySchema::Integer(i) => {
                                            i.default.map(|v| v.to_string())
                                        }
                                        _ => None,
                                    };
                                    cx.new(|cx| {
                                        let st = InputState::new(win, cx);
                                        match start {
                                            Some(v) if !v.is_empty() => st.default_value(v),
                                            _ => st,
                                        }
                                    })
                                })
                                .collect();
                            let choices = props
                                .iter()
                                .map(|(_, p, opts)| default_choices(p, opts))
                                .collect();
                            MixedFormState {
                                inputs,
                                choices,
                                error: None,
                            }
                        }
                    },
                );
                let inputs_snapshot = state.read(cx).inputs.clone();
                let choices_snapshot = state.read(cx).choices.clone();
                let err_snapshot = state.read(cx).error.clone();

                let mut field_rows = div().flex().flex_col().gap(px(12.));
                for (idx, (name, p, opts)) in props.iter().enumerate() {
                    let (t_opt, d_opt) = property_text(p);
                    let heading = t_opt.unwrap_or_else(|| name.clone());
                    let is_req = required.contains(name);
                    let label_text: SharedString = if is_req {
                        heading.into()
                    } else {
                        crate::tr_with("%{name} (optional)", &[("name", &heading)])
                    };
                    let control: gpui::AnyElement = if !opts.is_empty() {
                        let is_multi = matches!(p, ElicitationPropertySchema::Array(_));
                        let selected = choices_snapshot.get(idx).cloned().unwrap_or_default();
                        if is_multi {
                            let mut col = div().flex().flex_col().gap(px(6.));
                            for (opt_ix, (val, label)) in opts.iter().enumerate() {
                                let checked = selected.contains(val);
                                let val_owned = val.clone();
                                let st = state.clone();
                                col = col.child(
                                    InlineCheck::new(SharedString::from(format!(
                                        "elicit-{scope}-{idx}-chk-{opt_ix}"
                                    )))
                                    .checked(checked)
                                    .label(label.clone())
                                    .on_change(
                                        move |on, _, cx| {
                                            st.update(cx, |s, cx| {
                                                if let Some(set) = s.choices.get_mut(idx) {
                                                    if on {
                                                        set.insert(val_owned.clone());
                                                    } else {
                                                        set.remove(&val_owned);
                                                    }
                                                }
                                                s.error = None;
                                                cx.notify();
                                            });
                                        },
                                    ),
                                );
                            }
                            col.into_any_element()
                        } else {
                            let mut col = div().flex().flex_col().gap(px(4.));
                            for (opt_ix, (val, label)) in opts.iter().enumerate() {
                                let chosen = selected.contains(val);
                                let (fill, frame) = option_colors(false, chosen);
                                let val_owned = val.clone();
                                let st = state.clone();
                                col = col.child(
                                    div()
                                        .id(SharedString::from(format!(
                                            "elicit-{scope}-{idx}-opt-{opt_ix}"
                                        )))
                                        .flex()
                                        .items_center()
                                        .min_h(px(32.))
                                        .px(px(12.))
                                        .bg(fill)
                                        .when_some(frame, |d, c| d.border_2().border_color(c))
                                        .when(frame.is_none(), |d| {
                                            d.border_1().border_color(theme::role(
                                                ColorRole::BorderSubtle01,
                                            ))
                                        })
                                        .cursor_pointer()
                                        .type_style(TypeStyle::BodyCompact01)
                                        .text_color(theme::role(ColorRole::TextPrimary))
                                        .on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                if let Some(set) = s.choices.get_mut(idx) {
                                                    set.clear();
                                                    set.insert(val_owned.clone());
                                                }
                                                s.error = None;
                                                cx.notify();
                                            });
                                        })
                                        .child(label.clone()),
                                );
                            }
                            col.into_any_element()
                        }
                    } else if let Some(inp) = inputs_snapshot.get(idx) {
                        line_input(
                            inp,
                            false,
                            field_fill(true),
                            Some(crate::tr("Your answer")),
                            win,
                            cx,
                        )
                        .into_any_element()
                    } else {
                        div().into_any_element()
                    };

                    field_rows = field_rows.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .type_style(TypeStyle::Label01)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::role(ColorRole::TextPrimary))
                                    .child(label_text),
                            )
                            .when_some(d_opt, |d, desc| {
                                d.child(
                                    div()
                                        .type_style(TypeStyle::Label01)
                                        .text_color(theme::role(ColorRole::TextSecondary))
                                        .child(desc),
                                )
                            })
                            .child(control),
                    );
                }

                let submit_all = {
                    let state = state.clone();
                    let props = props.clone();
                    let required = required.clone();
                    let desk = cx.entity();
                    let agent = agent.clone();
                    move |cx: &mut gpui::App| {
                        let mut out = BTreeMap::new();
                        let inputs = state.read(cx).inputs.clone();
                        let choices = state.read(cx).choices.clone();
                        for (idx, (name, p, opts)) in props.iter().enumerate() {
                            let is_req = required.contains(name);
                            if !opts.is_empty() {
                                let picked: Vec<String> = opts
                                    .iter()
                                    .filter(|(v, _)| {
                                        choices.get(idx).is_some_and(|s| s.contains(v))
                                    })
                                    .map(|(v, _)| v.clone())
                                    .collect();
                                if picked.is_empty() {
                                    if is_req {
                                        return;
                                    }
                                    continue;
                                }
                                let val = match p {
                                    ElicitationPropertySchema::Boolean(_) => {
                                        ElicitationContentValue::Boolean(picked[0] == "true")
                                    }
                                    ElicitationPropertySchema::Array(_) => {
                                        ElicitationContentValue::StringArray(picked)
                                    }
                                    _ => ElicitationContentValue::String(picked[0].clone()),
                                };
                                out.insert(name.clone(), val);
                            } else if let Some(inp) = inputs.get(idx) {
                                let raw = inp.read(cx).value().trim().to_owned();
                                if raw.is_empty() {
                                    if is_req {
                                        return;
                                    }
                                    continue;
                                }
                                let val = match p {
                                    ElicitationPropertySchema::Integer(_) => {
                                        let Ok(n) = raw.parse::<i64>() else {
                                            state.update(cx, |s, cx| {
                                                s.error = Some(crate::tr("A number, please."));
                                                cx.notify();
                                            });
                                            return;
                                        };
                                        ElicitationContentValue::Integer(n)
                                    }
                                    ElicitationPropertySchema::Number(_) => {
                                        let Ok(n) = raw.parse::<f64>() else {
                                            state.update(cx, |s, cx| {
                                                s.error = Some(crate::tr("A number, please."));
                                                cx.notify();
                                            });
                                            return;
                                        };
                                        ElicitationContentValue::Number(n)
                                    }
                                    _ => ElicitationContentValue::String(raw),
                                };
                                out.insert(name.clone(), val);
                            }
                        }
                        let words = said(&out);
                        let resp = CreateElicitationResponse::new(ElicitationAction::Accept(
                            ElicitationAcceptAction::new().content(out),
                        ));
                        desk.update(cx, |this, cx| {
                            this.answer_form(&agent, key, id, Answer::Form(resp), &words, cx);
                        });
                    }
                };
                let desk_decline = cx.entity();
                let decline_agent = agent;
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .w_full()
                    .p(px(16.))
                    .bg(theme::role(ColorRole::Layer01))
                    .border_1()
                    .border_color(theme::role(ColorRole::BorderStrong01))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                CarbonGlyph::carbon(CarbonIcon::Chat)
                                    .size_length(px(16.))
                                    .color(theme::role(ColorRole::IconPrimary))
                                    .flex_none(),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .type_style(TypeStyle::BodyCompact01)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::role(ColorRole::TextPrimary))
                                    .child(title),
                            ),
                    )
                    .when(!e.message.trim().is_empty(), |d| {
                        d.child(
                            div()
                                .type_style(TypeStyle::Body01)
                                .text_color(theme::role(ColorRole::TextPrimary))
                                .child(e.message.clone()),
                        )
                    })
                    .child(field_rows)
                    .when_some(err_snapshot, |d, err| {
                        d.child(
                            div()
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextError))
                                .child(err),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!("form-submit-{scope}")),
                                    crate::tr("Submit answers"),
                                )
                                .variant(ButtonVariant::Primary)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, _, cx| submit_all(cx)),
                            )
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!("form-decline-{scope}")),
                                    crate::tr("Decline"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, _, cx| {
                                    desk_decline.update(cx, |this, cx| {
                                        let no = CreateElicitationResponse::new(
                                            ElicitationAction::Decline,
                                        );
                                        this.answer_form(
                                            &decline_agent,
                                            key,
                                            id,
                                            Answer::Form(no),
                                            &crate::tr("Declined"),
                                            cx,
                                        );
                                    });
                                }),
                            ),
                    )
                    .into_any_element();
            }
        }

        let decline = CarbonButton::new(
            SharedString::from(format!("form-decline-fallback-{scope}")),
            crate::tr("Decline"),
        )
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Sm)
        .on_click(cx.listener(move |this, _, _, cx| {
            let no = CreateElicitationResponse::new(ElicitationAction::Decline);
            this.answer_form(
                &agent,
                key,
                id,
                Answer::Form(no),
                &crate::tr("Declined"),
                cx,
            );
        }));
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .w_full()
            .p(px(16.))
            .bg(theme::role(ColorRole::Layer01))
            .border_1()
            .border_color(theme::role(ColorRole::BorderStrong01))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        CarbonGlyph::carbon(CarbonIcon::Chat)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::IconPrimary)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .type_style(TypeStyle::BodyCompact01)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(title),
                    )
                    .child(decline),
            )
            .child(ui::text(faces, e.message.clone()).text_size(px(crate::style::BODY)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_answer_is_sent_in_each_property_s_type() {
        let schema: ElicitationSchema = serde_json::from_value(serde_json::json!({
            "type": "object",
            "properties": {
                "db": {"type": "string", "enum": ["pg", "sqlite"]},
                "tests": {"type": "boolean"},
                "port": {"type": "integer"},
            },
        }))
        .unwrap();
        let mut answers = BTreeMap::new();
        answers.insert(
            "db".to_owned(),
            ElicitationContentValue::String("pg".into()),
        );
        answers.insert("tests".to_owned(), ElicitationContentValue::Boolean(true));
        answers.insert("port".to_owned(), ElicitationContentValue::Integer(8080));
        assert_eq!(said(&answers), "db: pg · port: 8080 · tests: yes");
        assert!(schema.properties.contains_key("port"));
    }

    #[test]
    fn schema_properties_follow_required_order_before_remaining_keys() {
        let schema: ElicitationSchema = serde_json::from_value(serde_json::json!({
            "type": "object",
            "required": ["second_date", "single_api"],
            "properties": {
                "alpha_note": {"type": "string"},
                "second_date": {"type": "string", "enum": ["beside", "dash"]},
                "single_api": {"type": "boolean"},
            },
        }))
        .unwrap();
        let keys: Vec<&str> = ordered_properties(&schema)
            .into_iter()
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(keys, vec!["second_date", "single_api", "alpha_note"]);
    }

    #[test]
    fn array_multi_select_answers_parse_newline_joined_choices_into_values() {
        let schema: ElicitationSchema = serde_json::from_value(serde_json::json!({
            "type": "object",
            "properties": {
                "targets": {
                    "type": "array",
                    "items": {
                        "anyOf": [
                            {"const": "ios", "title": "iOS Simulator"},
                            {"const": "android", "title": "Android Emulator"},
                            {"const": "web", "title": "Web Preview"}
                        ]
                    }
                }
            }
        }))
        .unwrap();
        let prop = schema.properties.get("targets").unwrap();
        let opts = listed(prop);
        let parsed = parse_choice_answer(prop, &opts, "iOS Simulator\nWeb Preview");
        assert_eq!(
            parsed,
            Some(ElicitationContentValue::StringArray(vec![
                "ios".into(),
                "web".into()
            ]))
        );
    }
}
