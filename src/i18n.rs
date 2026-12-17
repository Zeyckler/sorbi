//! The interface in eleven languages. Spanish is the original: its text is the key, and
//! `locales/<code>.json` maps it to each translation (a text missing there shows in Spanish).
//! Placeholders such as `{ml}` are filled in by [`trf`]; translations keep them as they are.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    Es,
    En,
    Zh,
    Hi,
    Fr,
    Bn,
    Pt,
    Ru,
    Id,
    De,
    Ja,
}

impl Lang {
    pub const ALL: [Lang; 11] = [Lang::Es, Lang::En, Lang::Zh, Lang::Hi, Lang::Fr, Lang::Bn, Lang::Pt, Lang::Ru, Lang::Id, Lang::De, Lang::Ja];

    /// Its name in itself, for the language menu.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Es => "Español",
            Lang::En => "English",
            Lang::Zh => "中文（简体）",
            Lang::Hi => "हिन्दी",
            Lang::Fr => "Français",
            Lang::Bn => "বাংলা",
            Lang::Pt => "Português",
            Lang::Ru => "Русский",
            Lang::Id => "Bahasa Indonesia",
            Lang::De => "Deutsch",
            Lang::Ja => "日本語",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
            Lang::Zh => "zh",
            Lang::Hi => "hi",
            Lang::Fr => "fr",
            Lang::Bn => "bn",
            Lang::Pt => "pt",
            Lang::Ru => "ru",
            Lang::Id => "id",
            Lang::De => "de",
            Lang::Ja => "ja",
        }
    }

    /// The language of a locale tag such as "pt_BR.UTF-8" or "zh-Hans-CN", if Sorbi speaks it.
    fn from_tag(tag: &str) -> Option<Lang> {
        let primary = tag.split(['-', '_', '.', '@']).next()?.to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == primary)
    }

    /// The system's language, or English when Sorbi does not speak it.
    pub fn system() -> Lang {
        sys_locale::get_locales().find_map(|tag| Lang::from_tag(&tag)).unwrap_or(Lang::En)
    }

    /// The decimal separator its people write.
    pub fn decimal(self) -> &'static str {
        match self {
            Lang::Es | Lang::Fr | Lang::Pt | Lang::Ru | Lang::Id | Lang::De => ",",
            Lang::En | Lang::Zh | Lang::Hi | Lang::Bn | Lang::Ja => ".",
        }
    }

    fn source(self) -> &'static str {
        match self {
            Lang::Es => "{}",
            Lang::En => include_str!("../locales/en.json"),
            Lang::Zh => include_str!("../locales/zh.json"),
            Lang::Hi => include_str!("../locales/hi.json"),
            Lang::Fr => include_str!("../locales/fr.json"),
            Lang::Bn => include_str!("../locales/bn.json"),
            Lang::Pt => include_str!("../locales/pt.json"),
            Lang::Ru => include_str!("../locales/ru.json"),
            Lang::Id => include_str!("../locales/id.json"),
            Lang::De => include_str!("../locales/de.json"),
            Lang::Ja => include_str!("../locales/ja.json"),
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Switches the whole interface to `lang`.
pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize]
}

fn catalogue(lang: Lang) -> &'static HashMap<String, String> {
    static ALL: OnceLock<Vec<HashMap<String, String>>> = OnceLock::new();
    &ALL.get_or_init(|| Lang::ALL.iter().map(|l| serde_json::from_str(l.source()).unwrap_or_default()).collect())[lang as usize]
}

/// The text in the current language: the Spanish text goes in.
pub fn tr(es: &'static str) -> &'static str {
    text_in(current(), es)
}

/// The text in `lang`, whatever language is in use.
pub fn text_in(lang: Lang, es: &'static str) -> &'static str {
    catalogue(lang).get(es).map_or(es, String::as_str)
}

/// Like [`tr`], then fills in its `{placeholders}`.
pub fn trf(es: &'static str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut text = tr(es).to_owned();
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), &value.to_string());
    }
    text
}

fn russian_years(n: u32) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => " лет",
        (1, _) => " год",
        (2..=4, _) => " года",
        _ => " лет",
    }
}

/// The word after an age ("34 años"). Russian picks it by the number; the others need one form
/// (ages start at 14).
pub fn years(n: u32) -> String {
    if current() == Lang::Ru { russian_years(n).to_owned() } else { tr(" años").to_owned() }
}

/// A number written the current language's way.
pub fn number(value: f32) -> String {
    value.to_string().replace('.', current().decimal())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(text: &str) -> Vec<&str> {
        let mut found: Vec<&str> = text.match_indices('{').filter_map(|(i, _)| text[i..].find('}').map(|j| &text[i..i + j + 1])).collect();
        found.sort();
        found
    }

    /// Every text the code shows: the first argument of each tr and trf call.
    fn used_keys() -> Vec<String> {
        let sources = [include_str!("app.rs"), include_str!("hydration.rs"), include_str!("pack.rs"), include_str!("buddy.rs"), include_str!("i18n.rs")];
        let mut keys = Vec::new();
        for src in sources {
            for (i, _) in src.match_indices('(') {
                let name: String = src[..i].chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                // only tr( and trf( (the name comes out reversed); the text may start on the next line
                let Some(literal) = src[i + 1..].trim_start().strip_prefix('"').filter(|_| name == "rt" || name == "frt") else { continue };
                let mut key = String::new();
                let mut chars = literal.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => match chars.next() {
                            Some('n') => key.push('\n'),
                            Some(other) => key.push(other),
                            None => break,
                        },
                        '"' => break,
                        c => key.push(c),
                    }
                }
                keys.push(key);
            }
        }
        keys.sort();
        keys.dedup();
        keys
    }

    #[test]
    fn every_language_has_every_text() {
        let keys = used_keys();
        assert!(keys.len() > 100, "found {} texts", keys.len());
        for lang in Lang::ALL.into_iter().filter(|&l| l != Lang::Es) {
            let cat = catalogue(lang);
            let missing: Vec<&String> = keys.iter().filter(|k| !cat.contains_key(k.as_str())).collect();
            assert!(missing.is_empty(), "{}: missing {missing:?}", lang.code());
            let unused: Vec<&String> = cat.keys().filter(|k| !keys.contains(k)).collect();
            assert!(unused.is_empty(), "{}: no longer used {unused:?}", lang.code());
        }
    }

    #[test]
    fn translations_keep_their_placeholders() {
        for lang in Lang::ALL.into_iter().filter(|&l| l != Lang::Es) {
            for (es, text) in catalogue(lang) {
                assert_eq!(placeholders(es), placeholders(text), "{}: {es} → {text}", lang.code());
                assert!(!text.trim().is_empty() || es.trim().is_empty(), "{}: empty translation for {es}", lang.code());
            }
        }
    }

    #[test]
    fn russian_ages_agree_with_the_number() {
        let forms: Vec<&str> = [14, 21, 22, 25, 31, 34, 100, 101].into_iter().map(russian_years).collect();
        assert_eq!(forms, [" лет", " год", " года", " лет", " год", " года", " лет", " год"]);
    }

    #[test]
    fn locale_tags_pick_the_language() {
        assert_eq!(Lang::from_tag("pt_BR.UTF-8"), Some(Lang::Pt));
        assert_eq!(Lang::from_tag("zh-Hans-CN"), Some(Lang::Zh));
        assert_eq!(Lang::from_tag("de"), Some(Lang::De));
        assert_eq!(Lang::from_tag("it-IT"), None);
    }
}
