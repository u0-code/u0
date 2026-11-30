//! Full tool-call output in the right column (`Surface::Output`), drawn as a
//! virtualized line list so multi-megabyte outputs scroll without stutter and
//! `⌘F` searches in them (`LongAndMany`).

use agent_client_protocol::v1::schema::{ToolCallContent, ToolCallId};
use gpui::{
    ClipboardItem, Context, Div, FontWeight, SharedString, StyledText, TextRun, div, prelude::*,
    px, uniform_list,
};
use u0ui::{
    components::{FieldSize, Input},
    prelude::*,
    theme::LayerLevel,
};

use crate::{
    desk::Desk,
    fonts::Faces,
    session::{Session, text_of},
    theme,
    thread::{
        kinds,
        output::{self, Ink, Line},
    },
    ui,
};

fn styled_output_line(faces: &Faces, line: &Line) -> StyledText {
    let mut each = vec![Ink::Plain; line.text.len()];
    for (r, ink) in &line.inks {
        each[r.clone()].fill(*ink);
    }
    for r in kinds::alarms(&line.text) {
        each[r].fill(Ink::Red);
    }
    let mut runs: Vec<TextRun> = Vec::new();
    for ink in each {
        let color = match ink {
            Ink::Plain => theme::text(),
            Ink::Red => theme::coral(),
            Ink::Green => theme::code_argument(),
            Ink::Yellow => theme::code_number(),
            Ink::Blue => theme::code_program(),
        };
        if let Some(last) = runs.last_mut().filter(|r| r.color == color) {
            last.len += 1;
            continue;
        }
        runs.push(TextRun {
            len: 1,
            font: gpui::Font {
                family: faces.mono.clone(),
                features: gpui::FontFeatures::default(),
                fallbacks: Some(crate::fonts::fallbacks(FontWeight::NORMAL)),
                weight: FontWeight::NORMAL,
                style: gpui::FontStyle::Normal,
            },
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    StyledText::new(SharedString::from(line.text.clone())).with_runs(runs)
}

impl Desk {
    /// Full text of the tool call `id` in session `s`, unfenced as the thread
    /// prints it.
    pub(crate) fn tool_output_text(s: &Session, id: &ToolCallId) -> String {
        let Some(tool) = s.tools().find(|t| &t.call.tool_call_id == id) else {
            return String::new();
        };
        tool.call
            .content
            .iter()
            .filter_map(|c| match c {
                ToolCallContent::Content(x) => {
                    let t = text_of(&x.content);
                    (!t.trim().is_empty()).then(|| output::unfenced(&t).to_owned())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Tab label for `Surface::Output(id)`.
    pub(crate) fn output_tab_name(s: &Session, id: &ToolCallId) -> String {
        s.tools().find(|t| &t.call.tool_call_id == id).map_or_else(
            || crate::tr("Output").to_string(),
            |t| {
                let cmd = t.command_line();
                let short = cmd.split_whitespace().next().unwrap_or(&t.call.title);
                ui::fit(short, 24)
            },
        )
    }

    /// The right-column viewer for `Surface::Output(id)`: command header with
    /// size and Copy, optional `⌘F` search bar, and virtualized mono lines.
    pub(super) fn output_tab(
        &self,
        faces: &Faces,
        s: &Session,
        id: &ToolCallId,
        cx: &mut Context<Self>,
    ) -> Div {
        let full = Self::tool_output_text(s, id);
        let parsed: std::rc::Rc<[Line]> = output::lines(&full).into();
        let total = parsed.len();
        let bytes = crate::tidy::shown(full.len() as u64);
        let tool = s.tools().find(|t| &t.call.tool_call_id == id);
        let title = tool.map_or_else(|| id.0.to_string(), crate::session::Tool::command_line);
        // `LongAndMany`: `exit <code> · <took> · <bytes>`.
        let exit = tool
            .and_then(|t| t.call.raw_output.as_ref())
            .and_then(|v| v.get("exit_code").or_else(|| v.get("exitCode")))
            .and_then(serde_json::Value::as_i64);
        let mut parts = Vec::new();
        if let Some(code) = exit {
            parts.push(crate::tr_with("exit %{code}", &[("code", &code)]).to_string());
        }
        if let Some(took) = tool.and_then(crate::session::Tool::took_said) {
            parts.push(crate::when::took(took));
        }
        parts.push(bytes);
        let said = parts.join(" \u{00b7} ");

        let query = if self.find.open {
            self.find.input.read(cx).value().trim().to_lowercase()
        } else {
            String::new()
        };
        let hits: Vec<usize> = if query.is_empty() {
            Vec::new()
        } else {
            parsed
                .iter()
                .enumerate()
                .filter(|(_, l)| l.text.to_lowercase().contains(&query))
                .map(|(i, _)| i)
                .collect()
        };
        let active_line = (!hits.is_empty()).then(|| hits[self.find.at.min(hits.len() - 1)]);

        let copy_text = full;
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(36.))
            .pl(px(12.))
            .pr(px(8.))
            .bg(color(ColorRole::Layer01))
            .border_b_1()
            .border_color(theme::border())
            .child(Icon::carbon(CarbonIcon::Terminal).size(IconSize::S16))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .type_style(TypeStyle::Code01)
                    .text_color(theme::text())
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(title),
            )
            .child(
                div()
                    .flex_none()
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::muted())
                    .child(said),
            )
            .child(
                Button::new("copy-full-output", crate::tr("Copy"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Copy)
                    .icon_only(true)
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                    }),
            );

        let search = self.find.open.then(|| {
            let count = if query.is_empty() {
                SharedString::default()
            } else if hits.is_empty() {
                crate::tr("No match")
            } else {
                crate::tr_with(
                    "%{n} of %{all}",
                    &[
                        ("n", &(self.find.at.min(hits.len() - 1) + 1)),
                        ("all", &hits.len()),
                    ],
                )
            };
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .px(px(12.))
                .py(px(6.))
                .bg(color(ColorRole::Layer01))
                .border_b_1()
                .border_color(theme::border())
                .child(
                    div().flex_1().child(
                        Input::new("output-find-input", &self.find.input)
                            .placeholder(crate::tr("Find in thread"))
                            .size(FieldSize::Sm)
                            .layer(LayerLevel::Two),
                    ),
                )
                .when(!count.is_empty(), |d| {
                    d.child(
                        div()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::muted())
                            .child(count),
                    )
                })
                .child(
                    Button::new("output-find-prev", crate::tr("Previous"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::ChevronUp)
                        .icon_only(true)
                        .on_click(cx.listener(|this, _, _, cx| this.find_next(true, cx))),
                )
                .child(
                    Button::new("output-find-next", crate::tr("Next"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::ChevronDown)
                        .icon_only(true)
                        .on_click(cx.listener(|this, _, _, cx| this.find_next(false, cx))),
                )
                .child(
                    Button::new("output-find-close", crate::tr("Close"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Close)
                        .icon_only(true)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_find(window, cx);
                        })),
                )
        });

        let faces_list = faces.clone();
        let query_list = query;
        let list = uniform_list("full-tool-output", total, move |range, _, _| {
            range
                .map(|ix| {
                    let line = &parsed[ix];
                    let matched =
                        !query_list.is_empty() && line.text.to_lowercase().contains(&query_list);
                    let current = active_line == Some(ix);
                    // `LongAndMany`: mono 12/19 in `text-primary`, 16px at each side.
                    div()
                        .h(px(19.))
                        .px(px(16.))
                        .when(current, |d| d.bg(color(ColorRole::LayerSelected02)))
                        .when(matched && !current, |d| {
                            d.bg(color(ColorRole::LayerSelected01))
                        })
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font_family(faces_list.mono.clone())
                        .text_size(px(crate::style::MONO))
                        .line_height(px(19.))
                        .text_color(theme::text())
                        .child(if line.text.is_empty() {
                            output::styled_one(&faces_list, line)
                        } else {
                            styled_output_line(&faces_list, line)
                        })
                })
                .collect()
        })
        .track_scroll(&self.output_scroll)
        .py(px(12.))
        .flex_1()
        .min_h(px(0.));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .bg(color(ColorRole::Layer01))
            .child(head)
            .children(search)
            .child(list)
    }
}
