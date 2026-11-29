//! Font tokens and CJK fallbacks, backed by `u0ui`'s bundled IBM Plex
//! faces (`IBM Plex Sans`, `IBM Plex Mono`, `IBM Plex Serif` and
//! `u0 Inline Mono`, registered by `u0ui::init`).
//!
//! Chinese and Japanese text falls back through Carbon's stack (`PingFang SC`
//! at the weight of the surrounding run, then `Hiragino Sans GB` and
//! `Noto Sans CJK SC`, and `Apple Color Emoji`).

use gpui::{App, FontFallbacks, FontWeight, Global, SharedString, Styled};
use u0ui::tokens::FontFamilyKey;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Faces {
    pub ui: SharedString,
    pub mono: SharedString,
    pub prompt: SharedString,
    pub terminal: SharedString,
}

impl Global for Faces {}

/// Install the default Carbon font families (`IBM Plex Sans` and
/// `IBM Plex Mono`). Call after `u0ui::init(cx)` has registered the bundled
/// font files.
pub fn load(cx: &mut App) {
    let ui: SharedString = FontFamilyKey::Sans.primary().into();
    let mono: SharedString = FontFamilyKey::Mono.primary().into();
    cx.set_global(Faces {
        prompt: ui.clone(),
        terminal: mono.clone(),
        ui,
        mono,
    });
}

/// The fallback stack for characters outside IBM Plex: Chinese in
/// `PingFang SC` at the weight of the surrounding text (so semibold headings
/// keep semibold CJK glyphs on macOS), then `Hiragino Sans GB`,
/// `Noto Sans CJK SC` and `Apple Color Emoji`.
pub fn fallbacks(weight: FontWeight) -> FontFallbacks {
    let pingfang = if weight.0 >= FontWeight::SEMIBOLD.0 {
        "PingFangSC-Semibold"
    } else if weight.0 >= FontWeight::MEDIUM.0 {
        "PingFangSC-Medium"
    } else {
        "PingFangSC-Regular"
    };
    FontFallbacks::from_fonts(vec![
        pingfang.to_owned(),
        "Noto Sans SC".to_owned(),
        "Hiragino Sans GB".to_owned(),
        "Hiragino Sans".to_owned(),
        "Apple SD Gothic Neo".to_owned(),
        "Noto Sans CJK SC".to_owned(),
        "Apple Symbols".to_owned(),
        "Apple Color Emoji".to_owned(),
    ])
}

/// `el`, with the CJK and emoji fallbacks set on it.
pub fn with_fallbacks<E: Styled>(mut el: E) -> E {
    el.text_style().font_fallbacks = Some(fallbacks(FontWeight::NORMAL));
    el
}

/// Setting text's weight sets its CJK fallback weight with it.
pub trait Weighted: Styled + Sized {
    fn weight(mut self, weight: FontWeight) -> Self {
        let style = self.text_style();
        style.font_weight = Some(weight);
        style.font_fallbacks = Some(fallbacks(weight));
        self
    }
}

impl<E: Styled> Weighted for E {}

fn available<'a>(cx: &App, wanted: &'a str, fallback: &'a str) -> &'a str {
    if wanted == fallback
        || matches!(
            wanted,
            ".SystemUIFont" | "IBM Plex Sans" | "IBM Plex Mono" | "IBM Plex Serif"
        )
        || cx
            .text_system()
            .all_font_names()
            .iter()
            .any(|n| n == wanted)
    {
        wanted
    } else {
        fallback
    }
}

/// Resolve and install the UI, code, prompt and terminal font families from
/// `Settings`, falling back to `u0ui`'s bundled IBM Plex faces when an optional
/// system font is not installed on this Mac.
pub fn set_faces(
    cx: &mut App,
    ui_font: crate::settings::UiFont,
    mono: crate::settings::CodeFont,
    separate: bool,
    prompt: crate::settings::PromptFont,
    terminal: crate::settings::TerminalFont,
) {
    use crate::settings::{PromptFont, TerminalFont, UiFont};
    let sans_default = FontFamilyKey::Sans.primary();
    let mono_default = FontFamilyKey::Mono.primary();
    let ui_chosen = match ui_font {
        UiFont::PlexSans => sans_default,
        UiFont::System => ".SystemUIFont",
        UiFont::Inter => available(cx, "Inter", sans_default),
    };
    let mono_chosen = if separate {
        available(cx, mono.family(), mono_default)
    } else {
        mono_default
    };
    let prompt_chosen = if separate {
        match prompt {
            PromptFont::Interface => ui_chosen,
            PromptFont::PlexSerif => FontFamilyKey::Serif.primary(),
            PromptFont::PlexMono => mono_default,
        }
    } else {
        ui_chosen
    };
    let terminal_chosen = if separate {
        match terminal {
            TerminalFont::CodeFont => mono_chosen,
            TerminalFont::Menlo => available(cx, "Menlo", mono_chosen),
            TerminalFont::FiraCode => available(cx, "Fira Code", mono_chosen),
        }
    } else {
        mono_chosen
    };
    cx.set_global(Faces {
        ui: ui_chosen.into(),
        mono: mono_chosen.into(),
        prompt: prompt_chosen.into(),
        terminal: terminal_chosen.into(),
    });
}

pub fn faces(cx: &App) -> &Faces {
    cx.global::<Faces>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carbon_plex_families_and_cjk_fallbacks_are_configured() {
        assert_eq!(FontFamilyKey::Sans.primary(), "IBM Plex Sans");
        assert_eq!(FontFamilyKey::Mono.primary(), "IBM Plex Mono");
        assert_eq!(u0ui::typography::FONT_FILES.len(), 9);
        let bold = fallbacks(FontWeight::SEMIBOLD);
        assert_eq!(bold.fallback_list()[0], "PingFangSC-Semibold");
        let normal = fallbacks(FontWeight::NORMAL);
        assert_eq!(normal.fallback_list()[0], "PingFangSC-Regular");
    }
}
