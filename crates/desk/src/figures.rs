//! What Markdown shows as a picture rather than as words: a Mermaid
//! diagram (a code block in `mermaid`), drawn by mermaid-rs-renderer, and,
//! where the settings ask for it, a formula in TeX (`$…$`, `$$…$$`, a code
//! block in `math`), set by `ratex` (a port of `KaTeX`). Each is drawn as an SVG, natively, and
//! drawn again only when the look's text colour changes. One that cannot
//! be drawn shows what was written, and says why.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU8, Ordering},
};

use gpui::{
    App, IntoElement, Pixels, SharedString, Window,
    component::text::{
        InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
        markdown_ast::Node,
    },
    div,
    prelude::*,
    px,
};
use u0ui::{
    components::button::{Button as CarbonButton, ButtonSize, ButtonVariant},
    icons::{CarbonIcon, Icon as CarbonGlyph},
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
};

use crate::{style::PROSE, theme};

/// Whether `$…$` and `$$…$$` are set as formulas: the settings' choice,
/// set as the window is drawn, as t3code's "Render math".
static MATH: AtomicBool = AtomicBool::new(false);
static DIAGRAM_WIDTH: AtomicU8 = AtomicU8::new(0);

pub fn set_math(on: bool) {
    MATH.store(on, Ordering::Relaxed);
}

pub fn math() -> bool {
    MATH.load(Ordering::Relaxed)
}

pub fn set_diagram_width(width: crate::settings::DiagramWidth) {
    let raw = match width {
        crate::settings::DiagramWidth::ChatWidth => 0,
        crate::settings::DiagramWidth::Wide => 1,
        crate::settings::DiagramWidth::Full => 2,
    };
    DIAGRAM_WIDTH.store(raw, Ordering::Relaxed);
}

pub fn diagram_max_width() -> Option<f32> {
    match DIAGRAM_WIDTH.load(Ordering::Relaxed) {
        0 => Some(720.),
        1 => Some(880.),
        _ => None,
    }
}

/// What a figure is made of.
enum Kind {
    Mermaid,
    /// TeX, set apart on its own line or within one.
    Math {
        display: bool,
    },
}

/// A figure drawn: its picture and its size, in points.
#[derive(Clone)]
struct Drawn {
    image: Arc<gpui::Image>,
    width: f32,
    height: f32,
    /// How far down from its top a formula's baseline is.
    baseline: f32,
}

/// A figure as parsed: what was written, and the picture last made of it
/// with the text colour it was made in; an error where none could be.
struct Figure {
    kind: Kind,
    source: String,
    drawn: Mutex<(u32, Result<Drawn, String>)>,
}

impl Figure {
    fn new(kind: Kind, source: String) -> Self {
        let colour = colour();
        let drawn = draw(&kind, &source, colour);
        Self {
            kind,
            source,
            drawn: Mutex::new((key(colour), drawn)),
        }
    }

    /// The picture for the look now, drawn again if the look changed.
    fn now(&self) -> Result<Drawn, String> {
        let colour = colour();
        let mut drawn = self
            .drawn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if drawn.0 != key(colour) {
            *drawn = (key(colour), draw(&self.kind, &self.source, colour));
        }
        drawn.1.clone()
    }
}

fn colour() -> gpui::Rgba {
    theme::text().into()
}

fn key(c: gpui::Rgba) -> u32 {
    u32::from(c)
}

/// `source` drawn as `kind` is, in `colour`.
///
/// Third-party diagram and formula parsers (`mermaid-rs-renderer`, `ratex`,
/// `usvg`) are called inside `catch_unwind` so a malformed block scrolled
/// into view inside `AppKit`'s scroll callback degrades to an inline error card
/// instead of aborting the process.
fn draw(kind: &Kind, source: &str, colour: gpui::Rgba) -> Result<Drawn, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        draw_inner(kind, source, colour)
    })) {
        Ok(res) => res,
        Err(payload) => {
            let why = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_owned()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                String::from("layout panicked")
            };
            Err(why)
        }
    }
}

fn draw_inner(kind: &Kind, source: &str, colour: gpui::Rgba) -> Result<Drawn, String> {
    let (svg, baseline) = match kind {
        Kind::Mermaid => (mermaid(source, colour)?, 0.),
        Kind::Math { display } => tex(source, *display, colour)?,
    };
    let (width, height) =
        size(&svg).ok_or_else(|| crate::tr("the drawing has no size").to_string())?;
    Ok(Drawn {
        image: Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Svg,
            svg.into_bytes(),
        )),
        width,
        height,
        baseline,
    })
}

/// A Mermaid diagram as an SVG in Carbon tokens (`0px` square nodes,
/// transparent canvas) for the active light or dark ink.
fn mermaid(source: &str, colour: gpui::Rgba) -> Result<String, String> {
    let light = colour.r + colour.g + colour.b < 1.5;
    let mut theme = if light {
        let mut t = mermaid_rs_renderer::Theme::modern();
        t.primary_color = "#ffffff".into();
        t.primary_text_color = "#161616".into();
        t.primary_border_color = "#8d8d8d".into();
        t.line_color = "#525252".into();
        t.secondary_color = "#f4f4f4".into();
        t.tertiary_color = "#e0e0e0".into();
        t.edge_label_background = "#f4f4f4".into();
        t.cluster_background = "#f4f4f4".into();
        t.cluster_border = "#c6c6c6".into();
        t.text_color = "#161616".into();
        t
    } else {
        let mut t = mermaid_rs_renderer::Theme::dark();
        t.primary_color = "#262626".into();
        t.primary_text_color = "#f4f4f4".into();
        t.primary_border_color = "#6f6f6f".into();
        t.line_color = "#c6c6c6".into();
        t.secondary_color = "#393939".into();
        t.tertiary_color = "#525252".into();
        t.edge_label_background = "#393939".into();
        t.cluster_background = "#262626".into();
        t.cluster_border = "#525252".into();
        t.text_color = "#f4f4f4".into();
        t
    };
    theme.background = "transparent".into();
    let options = mermaid_rs_renderer::RenderOptions {
        theme,
        ..mermaid_rs_renderer::RenderOptions::default()
    };
    let svg =
        mermaid_rs_renderer::render_with_options(source, options).map_err(|e| e.to_string())?;
    Ok(strip_rect_rounding(&svg))
}

/// Carbon geometry (`0px` corner radius): flatten any `rx="..."` / `ry="..."`
/// attributes emitted on `<rect ...>` elements by `mermaid-rs-renderer` while
/// leaving circles, paths, and text untouched.
fn strip_rect_rounding(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(pos) = rest.find("<rect") {
        let after_name = rest.as_bytes().get(pos + 5).copied();
        let is_rect_tag = matches!(after_name, Some(b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'>'));
        if !is_rect_tag {
            out.push_str(&rest[..pos + 5]);
            rest = &rest[pos + 5..];
            continue;
        }
        out.push_str(&rest[..pos]);
        let from_tag = &rest[pos..];
        let Some(end) = from_tag.find('>') else {
            out.push_str(from_tag);
            return out;
        };
        out.push_str(&zero_rect_radii(&from_tag[..=end]));
        rest = &from_tag[end + 1..];
    }
    out.push_str(rest);
    out
}

fn zero_rect_radii(tag: &str) -> String {
    let bytes = tag.as_bytes();
    let mut out = String::with_capacity(tag.len());
    let mut i = 0;
    while i < bytes.len() {
        let prev_boundary = i == 0 || bytes[i - 1].is_ascii_whitespace();
        if prev_boundary
            && i + 4 < bytes.len()
            && bytes[i] == b'r'
            && (bytes[i + 1] == b'x' || bytes[i + 1] == b'y')
            && bytes[i + 2] == b'='
            && (bytes[i + 3] == b'"' || bytes[i + 3] == b'\'')
        {
            let quote = bytes[i + 3];
            if let Some(close_rel) = tag[i + 4..].find(char::from(quote)) {
                out.push('r');
                out.push(char::from(bytes[i + 1]));
                out.push('=');
                out.push(char::from(quote));
                out.push('0');
                out.push(char::from(quote));
                i += 4 + close_rel + 1;
                continue;
            }
        }
        let ch = tag[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// A formula as an SVG (`20px` for display math, `PROSE` inline), its
/// glyphs drawn as outlines, and how far down its baseline is.
fn tex(source: &str, display: bool, colour: gpui::Rgba) -> Result<(String, f32), String> {
    const PAD: f64 = 1.;
    let nodes = ratex_parser::parse(source).map_err(|e| e.to_string())?;
    let options = ratex_layout::LayoutOptions {
        style: if display {
            ratex_types::MathStyle::Display
        } else {
            ratex_types::MathStyle::Text
        },
        color: ratex_types::Color {
            r: colour.r,
            g: colour.g,
            b: colour.b,
            a: colour.a,
        },
        ..ratex_layout::LayoutOptions::default()
    };
    let laid = ratex_layout::layout(&nodes, &options);
    let base_text = f64::from(crate::style::text_size());
    let size = if display {
        base_text * (20. / f64::from(PROSE))
    } else {
        base_text
    };
    let svg = ratex_svg::render_to_svg(
        &ratex_layout::to_display_list(&laid),
        &ratex_svg::SvgOptions {
            font_size: size,
            padding: PAD,
            embed_glyphs: true,
            ..ratex_svg::SvgOptions::default()
        },
    );
    Ok((svg, (PAD + laid.height * size) as f32))
}

/// An SVG's size, as usvg (what draws it) reads it: its `width` and
/// `height`, else its `viewBox`.
pub(crate) fn size(svg: &str) -> Option<(f32, f32)> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    Some((tree.size().width(), tree.size().height()))
}

/// A figure on its own: Mermaid diagrams sit in a `Layer01` card with a
/// `32px` `LayerAccent01` header (`Flow` + `"Mermaid"` + Copy source), while
/// display TeX math is centered at `20px` with `16px` vertical padding.
fn block(figure: &Figure, cx: &App) -> gpui::AnyElement {
    match figure.now() {
        Ok(d) => match figure.kind {
            Kind::Mermaid => {
                let id = SharedString::from(format!("figure-{:x}", d.image.id()));
                let copy_src = figure.source.clone();
                div()
                    .w_full()
                    .when_some(diagram_max_width(), |el, max_w| el.max_w(px(max_w)))
                    .bg(theme::role(ColorRole::Layer01))
                    .border_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(32.))
                            .pl(px(12.))
                            .pr(px(4.))
                            .gap(px(8.))
                            .bg(theme::role(ColorRole::LayerAccent01))
                            .border_b_1()
                            .border_color(theme::role(ColorRole::BorderSubtle01))
                            .child(
                                CarbonGlyph::carbon(CarbonIcon::Flow)
                                    .size_length(px(14.))
                                    .color(theme::role(ColorRole::IconSecondary)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextSecondary))
                                    .child(crate::tr("Mermaid")),
                            )
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!("{id}-copy")),
                                    crate::tr("Copy"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::Copy)
                                .icon_only(true)
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        copy_src.clone(),
                                    ));
                                }),
                            ),
                    )
                    .child(
                        div()
                            .id(id)
                            .w_full()
                            .overflow_x_scroll()
                            .p(px(16.))
                            .flex()
                            .justify_center()
                            .child(gpui::img(d.image).w(px(d.width)).h(px(d.height))),
                    )
                    .into_any_element()
            }
            Kind::Math { .. } => div()
                .id(SharedString::from(format!("figure-{:x}", d.image.id())))
                .w_full()
                .overflow_x_scroll()
                .py(px(16.))
                .flex()
                .justify_center()
                .child(gpui::img(d.image).w(px(d.width)).h(px(d.height)))
                .into_any_element(),
        },
        Err(why) => {
            // Under the source's own name, so each figure keeps its own.
            let id = gpui::ElementId::Name(format!("figure:{}", figure.source).into());
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(crate::ui::trouble(
                    (id.clone(), "why"),
                    crate::tr_with("This can't be drawn: %{why}", &[("why", &why)]),
                ))
                .child(
                    div()
                        .font_family(crate::fonts::faces(cx).mono.clone())
                        .whitespace_normal()
                        .child(gpui::base::SelectableText::new(
                            (id, "source"),
                            figure.source.clone(),
                        )),
                )
                .into_any_element()
        }
    }
}

/// Mermaid diagrams, and formulas set apart where math is on.
pub struct Figures(pub bool);

impl MarkdownPlugin for Figures {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &'static str {
        "figure"
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let figure = match node {
            Node::Code(code) if code.lang.as_deref() == Some("mermaid") => {
                Figure::new(Kind::Mermaid, code.value.clone())
            }
            Node::Code(code) if self.0 && code.lang.as_deref() == Some("math") => {
                Figure::new(Kind::Math { display: true }, code.value.clone())
            }
            Node::Math(m) if self.0 => Figure::new(Kind::Math { display: true }, m.value.clone()),
            _ => return None,
        };
        let written = cx.node_source(node).unwrap_or(&figure.source).to_owned();
        let text = figure.source.clone();
        Some(
            MarkdownNode::new("figure", figure)
                .text(text)
                .markdown(written),
        )
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        node.data::<Figure>()
            .map_or_else(|| div().into_any_element(), |f| block(f, cx))
    }
}

/// Formulas within a line, where math is on: set on the line's baseline;
/// one that cannot be set stays as written.
pub struct Formulas;

impl MarkdownPlugin for Formulas {
    fn name(&self) -> &'static str {
        "formula"
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::InlineMath(m) = node else {
            return None;
        };
        let figure = Figure::new(Kind::Math { display: false }, m.value.clone());
        let written = cx
            .node_source(node)
            .map_or_else(|| format!("${}$", m.value), str::to_owned);
        Some(
            MarkdownNode::new("formula", figure)
                .text(written.clone())
                .markdown(written),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        _: &InlineRenderContext,
        _: &mut Window,
        _: &mut App,
    ) -> Option<InlineElement> {
        let d = node.data::<Figure>()?.now().ok()?;
        Some(
            InlineElement::new(gpui::img(d.image).w(px(d.width)).h(px(d.height)))
                .with_baseline(Pixels::from(d.baseline)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: gpui::Rgba = gpui::Rgba {
        r: 0.,
        g: 0.,
        b: 0.,
        a: 1.,
    };

    #[test]
    fn a_mermaid_flowchart_is_drawn_with_its_words() {
        let d = draw(&Kind::Mermaid, "flowchart LR\n  A[Start] --> B[End]", BLACK).unwrap();
        assert!(d.width > 0. && d.height > 0.);
        let svg = std::str::from_utf8(d.image.bytes()).unwrap();
        assert!(svg.contains("Start") && !svg.contains("foreignObject"));
    }

    #[test]
    fn a_diagram_that_does_not_read_says_why() {
        assert!(draw(&Kind::Mermaid, "not a diagram at all", BLACK).is_err());
    }

    #[test]
    fn a_diagram_whose_parser_panics_returns_an_error_instead_of_crashing() {
        assert!(draw(&Kind::Mermaid, "flowchart LR\n  A[/] --> B", BLACK).is_err());
        assert!(draw(&Kind::Mermaid, "flowchart LR\n  A[\\] --> B", BLACK).is_err());
    }

    #[test]
    fn a_formula_is_set_as_outlines_in_the_text_colour() {
        let d = draw(
            &Kind::Math { display: false },
            r"\frac{x^2}{\sqrt{y}}",
            BLACK,
        )
        .unwrap();
        let svg = std::str::from_utf8(d.image.bytes()).unwrap();
        assert!(svg.contains("<path") && !svg.contains("<text"));
        assert!(d.baseline > 0. && d.baseline < d.height);
    }

    #[test]
    fn a_formula_that_does_not_read_says_why() {
        assert!(draw(&Kind::Math { display: true }, r"\frac{x", BLACK).is_err());
    }

    #[test]
    fn an_svg_is_as_large_as_it_says_by_its_view_box_or_its_size() {
        let svg = |attrs: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {attrs}/>"#);
        assert_eq!(
            size(&svg("viewBox='0,0,170.5,50.25'")),
            Some((170.5, 50.25))
        );
        assert_eq!(size(&svg(r#"width="40" height="30""#)), Some((40., 30.)));
        assert_eq!(size("<svg>"), None);
    }

    #[test]
    fn mermaid_rectangles_have_every_corner_radius_flattened_to_zero() {
        let raw = r#"<svg><rect x="0" y="0" rx="8" ry="8"/><rect rx='4.5' width="10"/><ellipse rx="12" ry="6"/><text>rx="9"</text></svg>"#;
        assert_eq!(
            strip_rect_rounding(raw),
            r#"<svg><rect x="0" y="0" rx="0" ry="0"/><rect rx='0' width="10"/><ellipse rx="12" ry="6"/><text>rx="9"</text></svg>"#
        );
    }
}
