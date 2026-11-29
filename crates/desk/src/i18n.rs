//! The desk's words in your language, by rust-i18n, as gpui-kit's are: one
//! locale for both, set as the settings say (`language`; none, the
//! system's). Each string is its English, which is also its key in
//! `locales/app.yml`; one with no translation there shows in English. What
//! an agent says, and what the server says (its errors, a git's), stays
//! as it was written, as t3code leaves it.

use gpui::SharedString;

/// The languages offered, by locale, each in its own words: t3code's.
pub const LANGUAGES: [(&str, &str); 10] = [
    ("en", "English"),
    ("zh-CN", "简体中文"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("pt-BR", "Português (Brasil)"),
    ("ru", "Русский"),
    ("sv", "Svenska"),
];

/// `english`, in the language now set.
pub fn tr(english: &str) -> SharedString {
    SharedString::from(rust_i18n::t!(english).into_owned())
}

/// `english`, in the language now set, each `%{name}` in it filled in with
/// its value in `args`.
pub fn tr_with(english: &str, args: &[(&str, &dyn std::fmt::Display)]) -> SharedString {
    let (names, values): (Vec<&str>, Vec<String>) = args
        .iter()
        .map(|(name, value)| (*name, value.to_string()))
        .unzip();
    let text = rust_i18n::t!(english);
    SharedString::from(rust_i18n::replace_patterns(&text, &names, &values))
}

/// Speak `language` (a locale of `LANGUAGES`); none, the system's where
/// it is one of them, else English.
pub fn set(language: Option<&str>) {
    let system = sys_locale::get_locale().unwrap_or_default();
    let chosen = language.unwrap_or_else(|| of_system(&system));
    rust_i18n::set_locale(chosen);
}

/// Whether the active locale is CJK (`zh-CN`, `ja`, `ko`), where lines open
/// to `14/22` and `12/20` (`LongAndCJK`).
pub fn is_cjk() -> bool {
    cjk_locale(&rust_i18n::locale())
}

pub(crate) fn cjk_locale(locale: &str) -> bool {
    matches!(locale, "zh-CN" | "ja" | "ko")
}

/// The locale of `LANGUAGES` the system's (`zh-Hans-CN`, `de-AT`) is, by
/// its language. Chinese in Traditional characters (`Hant`, or Taiwan,
/// Hong Kong and Macau without a script) is not offered: English, as any
/// language not offered is.
fn of_system(system: &str) -> &'static str {
    let mut tags = system.split(['-', '_']);
    let language = tags.next().unwrap_or_default();
    let rest: Vec<&str> = tags.collect();
    match language {
        "zh" if rest.contains(&"Hans") => "zh-CN",
        "zh" if rest.iter().any(|t| ["Hant", "TW", "HK", "MO"].contains(t)) => "en",
        "zh" => "zh-CN",
        "pt" => "pt-BR",
        _ => (LANGUAGES.iter())
            .map(|(locale, _)| *locale)
            .find(|locale| *locale == language)
            .unwrap_or("en"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_s_language_is_the_one_offered_and_traditional_chinese_english() {
        for (system, offered) in [
            ("zh-Hans-CN", "zh-CN"),
            ("zh-CN", "zh-CN"),
            ("zh-Hans-HK", "zh-CN"),
            ("zh-Hant-TW", "en"),
            ("zh-HK", "en"),
            ("zh-MO", "en"),
            ("de-AT", "de"),
            ("pt-PT", "pt-BR"),
            ("ja_JP", "ja"),
            ("en-GB", "en"),
            ("nl-NL", "en"),
        ] {
            assert_eq!(of_system(system), offered, "{system}");
        }
        assert!(cjk_locale("zh-CN") && cjk_locale("ja") && cjk_locale("ko"));
        assert!(!cjk_locale("en") && !cjk_locale("de") && !cjk_locale("ru"));
    }

    #[test]
    fn a_string_is_said_in_a_language_and_in_english_where_it_has_none() {
        let zh = |key| rust_i18n::t!(key, locale = "zh-CN").into_owned();
        assert_eq!(zh("Settings…"), "设置…");
        assert_eq!(
            zh("Nothing like this was written"),
            "Nothing like this was written"
        );
    }

    /// The `%{name}`s of `text`, by name.
    fn holes(text: &str) -> Vec<&str> {
        let mut found: Vec<&str> = (text.split("%{").skip(1))
            .filter_map(|s| s.split_once('}').map(|(name, _)| name))
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn every_string_is_in_every_language_with_its_values_kept() {
        let mut said: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
        for line in include_str!("../locales/app.yml").lines() {
            if let Some(key) = line.strip_prefix('"').and_then(|l| l.strip_suffix("\":")) {
                said.push((key, Vec::new()));
            } else if let (Some((_, of)), Some((locale, text))) =
                (said.last_mut(), line.trim().split_once(": "))
            {
                of.push((locale, text));
            }
        }
        assert!(said.len() > 1000, "{} strings", said.len());
        for (key, of) in &said {
            for (locale, _) in &LANGUAGES[1..] {
                let text = of.iter().find(|(l, _)| l == locale).map(|(_, t)| *t);
                let text = text.unwrap_or_else(|| panic!("{key:?} has no {locale}"));
                assert_eq!(holes(text), holes(key), "{key:?} in {locale}");
            }
        }
    }

    fn unescape_yaml_key(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        let bytes = raw.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                match bytes[i + 1] {
                    b'n' => {
                        out.push('\n');
                        i += 2;
                    }
                    b't' => {
                        out.push('\t');
                        i += 2;
                    }
                    b'"' => {
                        out.push('"');
                        i += 2;
                    }
                    b'\\' => {
                        out.push('\\');
                        i += 2;
                    }
                    b'u' if i + 5 < bytes.len() => {
                        if let Ok(hex) = std::str::from_utf8(&bytes[i + 2..i + 6])
                            && let Ok(code) = u32::from_str_radix(hex, 16)
                            && let Some(ch) = char::from_u32(code)
                        {
                            out.push(ch);
                            i += 6;
                            continue;
                        }
                        out.push(char::from(bytes[i + 1]));
                        i += 2;
                    }
                    other => {
                        out.push(char::from(other));
                        i += 2;
                    }
                }
            } else {
                let ch = raw[i..].chars().next().unwrap_or('\0');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        out
    }

    fn unescape_rust_lit(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        let bytes = raw.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                match bytes[i + 1] {
                    b'n' => {
                        out.push('\n');
                        i += 2;
                    }
                    b't' => {
                        out.push('\t');
                        i += 2;
                    }
                    b'"' => {
                        out.push('"');
                        i += 2;
                    }
                    b'\'' => {
                        out.push('\'');
                        i += 2;
                    }
                    b'\\' => {
                        out.push('\\');
                        i += 2;
                    }
                    b'u' if i + 3 < bytes.len() && bytes[i + 2] == b'{' => {
                        if let Some(end) = raw[i + 3..].find('}')
                            && let Ok(code) = u32::from_str_radix(&raw[i + 3..i + 3 + end], 16)
                            && let Some(ch) = char::from_u32(code)
                        {
                            out.push(ch);
                            i += 3 + end + 1;
                            continue;
                        }
                        i += 2;
                    }
                    _ => i += 2,
                }
            } else {
                let ch = raw[i..].chars().next().unwrap_or('\0');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        out
    }

    fn walk_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk_rs(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }

    fn extract_strings_in_first_arg(src: &str, needle: &str, out: &mut Vec<String>) {
        let mut rest = src;
        while let Some(pos) = rest.find(needle) {
            let after = &rest[pos + needle.len()..];
            let bytes = after.as_bytes();
            let mut depth = 1usize;
            let mut k = 0;
            while k < bytes.len() && depth > 0 {
                match bytes[k] {
                    b'"' => {
                        let start = k + 1;
                        k += 1;
                        while k < bytes.len() {
                            if bytes[k] == b'\\' {
                                k += 2;
                            } else if bytes[k] == b'"' {
                                if depth == 1 {
                                    out.push(unescape_rust_lit(&after[start..k]));
                                }
                                k += 1;
                                break;
                            } else {
                                k += 1;
                            }
                        }
                    }
                    b'(' => {
                        depth += 1;
                        k += 1;
                    }
                    b')' => {
                        depth -= 1;
                        k += 1;
                    }
                    b',' if depth == 1 => break,
                    _ => k += 1,
                }
            }
            rest = after;
        }
    }

    #[test]
    fn every_called_ui_string_is_present_in_app_yml() {
        use std::collections::HashSet;
        let keys: HashSet<String> = include_str!("../locales/app.yml")
            .lines()
            .filter_map(|line| line.strip_prefix('"')?.strip_suffix("\":"))
            .map(unescape_yaml_key)
            .collect();
        let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk_rs(&src_dir, &mut files);
        files.sort();
        let mut missing = Vec::new();
        for file in files {
            let content = std::fs::read_to_string(&file).unwrap();
            let prod = content.split("#[cfg(test)]").next().unwrap_or(&content);
            assert!(
                !prod.contains("Texts::default()"),
                "{} uses English-only u0ui Texts::default(); populate fields via crate::tr / crate::tr_with",
                file.display()
            );
            let mut found = Vec::new();
            for pat in [
                "crate::tr(",
                "crate::tr_with(",
                "SGroup::new(",
                "Self::ask_folder(",
                "Desk::ask_folder(",
            ] {
                extract_strings_in_first_arg(prod, pat, &mut found);
            }
            for item in found {
                if !item.is_empty() && !keys.contains(&item) {
                    missing.push(format!("{}: {item:?}", file.display()));
                }
            }
        }
        for tab in crate::pages::Tab::NAV_ORDER {
            let _ = tab.title();
        }
        for level in crate::telemetry::Level::ALL {
            for s in [level.name(), level.about()] {
                if !keys.contains(s) {
                    missing.push(format!("telemetry::Level: {s:?}"));
                }
            }
        }
        for day in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
            if !keys.contains(day) {
                missing.push(format!("tasks weekday: {day:?}"));
            }
        }
        for sort in [
            "Sort: Recently updated",
            "Sort: Oldest first",
            "Sort: Priority",
        ] {
            if !keys.contains(sort) {
                missing.push(format!("forge sort: {sort:?}"));
            }
        }
        assert!(
            missing.is_empty(),
            "missing entries in locales/app.yml:\n{}",
            missing.join("\n")
        );
    }
}
