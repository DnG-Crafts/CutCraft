//! The interface in other languages. Text is written in English in the code
//! and looked up here at run time: `t("Open…")` gives the chosen language's
//! version, or the English if it hasn't been translated. Each language is a
//! JSON file in `crates/cutcraft/i18n/` mapping the English text to its
//! translation, built into the program.
//!
//! Text made with `format!` (messages with numbers or names in them) isn't
//! looked up, so it stays in English.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A language: its code (as saved in the preferences), its own name, its
/// English name, and its translations (None for English).
pub struct Language {
    pub code: &'static str,
    pub native: &'static str,
    pub english: &'static str,
    json: Option<&'static str>,
    /// A script egui's own fonts don't carry, so a system font is needed.
    pub script: Option<Script>,
}

/// Scripts that need a system font (Latin, Greek and Cyrillic are built in).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Script {
    Japanese,
    Korean,
    ChineseSimplified,
    ChineseTraditional,
    Thai,
    Georgian,
    Armenian,
}

impl Script {
    pub const ALL: [Script; 7] = [Script::Japanese, Script::ChineseSimplified, Script::ChineseTraditional, Script::Korean, Script::Thai, Script::Georgian, Script::Armenian];
}

/// In the order of the list the user's other apps use.
pub const LANGUAGES: &[Language] = &[
    Language { code: "en", native: "English", english: "English", json: None, script: None },
    Language { code: "es", native: "Español", english: "Spanish", json: Some(include_str!("../i18n/es.json")), script: None },
    Language { code: "fr", native: "Français", english: "French", json: Some(include_str!("../i18n/fr.json")), script: None },
    Language { code: "de", native: "Deutsch", english: "German", json: Some(include_str!("../i18n/de.json")), script: None },
    Language { code: "pt", native: "Português", english: "Portuguese", json: Some(include_str!("../i18n/pt.json")), script: None },
    Language { code: "it", native: "Italiano", english: "Italian", json: Some(include_str!("../i18n/it.json")), script: None },
    Language { code: "ja", native: "日本語", english: "Japanese", json: Some(include_str!("../i18n/ja.json")), script: Some(Script::Japanese) },
    Language { code: "ko", native: "한국어", english: "Korean", json: Some(include_str!("../i18n/ko.json")), script: Some(Script::Korean) },
    Language { code: "zh", native: "简体中文", english: "Chinese (Simplified)", json: Some(include_str!("../i18n/zh.json")), script: Some(Script::ChineseSimplified) },
    Language { code: "ru", native: "Русский", english: "Russian", json: Some(include_str!("../i18n/ru.json")), script: None },
    Language { code: "nl", native: "Nederlands", english: "Dutch", json: Some(include_str!("../i18n/nl.json")), script: None },
    Language { code: "pl", native: "Polski", english: "Polish", json: Some(include_str!("../i18n/pl.json")), script: None },
    Language { code: "tr", native: "Türkçe", english: "Turkish", json: Some(include_str!("../i18n/tr.json")), script: None },
    Language { code: "sv", native: "Svenska", english: "Swedish", json: Some(include_str!("../i18n/sv.json")), script: None },
    Language { code: "uk", native: "Українська", english: "Ukrainian", json: Some(include_str!("../i18n/uk.json")), script: None },
    Language { code: "vi", native: "Tiếng Việt", english: "Vietnamese", json: Some(include_str!("../i18n/vi.json")), script: None },
    Language { code: "th", native: "ไทย", english: "Thai", json: Some(include_str!("../i18n/th.json")), script: Some(Script::Thai) },
    Language { code: "id", native: "Bahasa Indonesia", english: "Indonesian", json: Some(include_str!("../i18n/id.json")), script: None },
    Language { code: "cs", native: "Čeština", english: "Czech", json: Some(include_str!("../i18n/cs.json")), script: None },
    Language { code: "el", native: "Ελληνικά", english: "Greek", json: Some(include_str!("../i18n/el.json")), script: None },
    Language { code: "hu", native: "Magyar", english: "Hungarian", json: Some(include_str!("../i18n/hu.json")), script: None },
    Language { code: "ro", native: "Română", english: "Romanian", json: Some(include_str!("../i18n/ro.json")), script: None },
    Language { code: "da", native: "Dansk", english: "Danish", json: Some(include_str!("../i18n/da.json")), script: None },
    Language { code: "nb", native: "Norsk bokmål", english: "Norwegian Bokmål", json: Some(include_str!("../i18n/nb.json")), script: None },
    Language { code: "fi", native: "Suomi", english: "Finnish", json: Some(include_str!("../i18n/fi.json")), script: None },
    Language { code: "zh-TW", native: "繁體中文", english: "Chinese (Traditional)", json: Some(include_str!("../i18n/zh-TW.json")), script: Some(Script::ChineseTraditional) },
    Language { code: "sk", native: "Slovenčina", english: "Slovak", json: Some(include_str!("../i18n/sk.json")), script: None },
    Language { code: "fil", native: "Filipino", english: "Filipino", json: Some(include_str!("../i18n/fil.json")), script: None },
    Language { code: "ms", native: "Bahasa Melayu", english: "Malay", json: Some(include_str!("../i18n/ms.json")), script: None },
    Language { code: "bg", native: "Български", english: "Bulgarian", json: Some(include_str!("../i18n/bg.json")), script: None },
    Language { code: "hr", native: "Hrvatski", english: "Croatian", json: Some(include_str!("../i18n/hr.json")), script: None },
    Language { code: "sr", native: "Српски", english: "Serbian", json: Some(include_str!("../i18n/sr.json")), script: None },
    Language { code: "ca", native: "Català", english: "Catalan", json: Some(include_str!("../i18n/ca.json")), script: None },
    Language { code: "lt", native: "Lietuvių", english: "Lithuanian", json: Some(include_str!("../i18n/lt.json")), script: None },
    Language { code: "lv", native: "Latviešu", english: "Latvian", json: Some(include_str!("../i18n/lv.json")), script: None },
    Language { code: "et", native: "Eesti", english: "Estonian", json: Some(include_str!("../i18n/et.json")), script: None },
    Language { code: "sl", native: "Slovenščina", english: "Slovenian", json: Some(include_str!("../i18n/sl.json")), script: None },
    Language { code: "ka", native: "ქართული", english: "Georgian", json: Some(include_str!("../i18n/ka.json")), script: Some(Script::Georgian) },
    Language { code: "hy", native: "Հայերեն", english: "Armenian", json: Some(include_str!("../i18n/hy.json")), script: Some(Script::Armenian) },
    Language { code: "mn", native: "Монгол", english: "Mongolian", json: Some(include_str!("../i18n/mn.json")), script: None },
    Language { code: "sw", native: "Kiswahili", english: "Swahili", json: Some(include_str!("../i18n/sw.json")), script: None },
];

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static TABLES: OnceLock<Vec<OnceLock<HashMap<&'static str, &'static str>>>> = OnceLock::new();

/// The language in use.
pub fn current() -> &'static Language {
    &LANGUAGES[CURRENT.load(Ordering::Relaxed).min(LANGUAGES.len() - 1)]
}

/// Use the language with this code (English if it isn't one of ours).
pub fn set(code: &str) {
    let i = LANGUAGES.iter().position(|l| l.code == code).unwrap_or(0);
    CURRENT.store(i, Ordering::Relaxed);
}

fn table(i: usize) -> &'static HashMap<&'static str, &'static str> {
    let tables = TABLES.get_or_init(|| LANGUAGES.iter().map(|_| OnceLock::new()).collect());
    tables[i].get_or_init(|| {
        let Some(json) = LANGUAGES[i].json else { return HashMap::new() };
        let map: HashMap<String, String> = serde_json::from_str(json).unwrap_or_default();
        // kept for the program's lifetime, like the text built into it
        map.into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (&*Box::leak(k.into_boxed_str()), &*Box::leak(v.into_boxed_str()))).collect()
    })
}

/// `english` in the language in use.
pub fn t(english: &'static str) -> &'static str {
    let i = CURRENT.load(Ordering::Relaxed);
    if i == 0 {
        return english;
    }
    table(i).get(english).copied().unwrap_or(english)
}

/// `english` known only at run time (a name the core library gives, say).
/// The English is one of [`DYNAMIC`] so it gets translated.
pub fn tr(english: &str) -> &str {
    let i = CURRENT.load(Ordering::Relaxed);
    if i == 0 {
        return english;
    }
    table(i).get(english).copied().unwrap_or(english)
}

/// English shown through [`tr`]: text made outside this crate.
#[allow(dead_code)] // read by tools/i18n_missing.py
pub const DYNAMIC: &[&str] = &[
    "All cut lines",
    // a GRBL machine's state (grbl_ui shows the part before any ':')
    "Not connected",
    "Connecting",
    "Connecting over Bluetooth",
    "Waiting for GRBL",
    "Idle",
    "Run",
    "Hold",
    "Jog",
    "Alarm",
    "Door",
    "Check",
    "Home",
    "Sleep",
];

/// A sentence with values in it. `template` has `{}` where each value goes,
/// in order; a translation may put them in another order with `{0}`, `{1}`…
pub fn tf(template: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    fill(t(template), args)
}

fn fill(s: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    let mut next = 0;
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("{{") {
            out.push('{');
            rest = r;
        } else if let Some(r) = rest.strip_prefix("}}") {
            out.push('}');
            rest = r;
        } else if rest.starts_with('{') && rest.find('}').is_some() {
            let end = rest.find('}').unwrap_or(0);
            let inner = &rest[1..end];
            let idx = if inner.is_empty() {
                next += 1;
                Some(next - 1)
            } else {
                inner.parse::<usize>().ok()
            };
            match idx.and_then(|i| args.get(i)) {
                Some(a) => out.push_str(&a.to_string()),
                None => out.push_str(&rest[..=end]),
            }
            rest = &rest[end + 1..];
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// `english` where the same English means different things: looked up as
/// "english|context" (e.g. "Cut|clipboard"), shown as `english` when it
/// isn't translated.
pub fn tc(context: &'static str, english: &'static str) -> &'static str {
    let i = CURRENT.load(Ordering::Relaxed);
    if i == 0 {
        return english;
    }
    let key = format!("{english}|{context}");
    table(i).get(key.as_str()).copied().unwrap_or(english)
}

/// The system fonts that carry a script egui's own fonts don't, most fitting first.
pub fn script_font_files(which: Script) -> &'static [&'static str] {
    const NOTO_CJK: [&str; 2] = ["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"];
    match which {
        Script::Japanese => &["C:\\Windows\\Fonts\\YuGothM.ttc", "C:\\Windows\\Fonts\\meiryo.ttc", "C:\\Windows\\Fonts\\msgothic.ttc", "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", NOTO_CJK[0], NOTO_CJK[1]],
        Script::Korean => &["C:\\Windows\\Fonts\\malgun.ttf", "/System/Library/Fonts/AppleSDGothicNeo.ttc", NOTO_CJK[0], NOTO_CJK[1]],
        Script::ChineseSimplified => &["C:\\Windows\\Fonts\\msyh.ttc", "C:\\Windows\\Fonts\\simsun.ttc", "/System/Library/Fonts/PingFang.ttc", NOTO_CJK[0], NOTO_CJK[1]],
        Script::ChineseTraditional => &["C:\\Windows\\Fonts\\msjh.ttc", "C:\\Windows\\Fonts\\mingliub.ttc", "/System/Library/Fonts/PingFang.ttc", NOTO_CJK[0], NOTO_CJK[1]],
        Script::Thai => &["C:\\Windows\\Fonts\\LeelawUI.ttf", "C:\\Windows\\Fonts\\tahoma.ttf", "/System/Library/Fonts/Supplemental/Thonburi.ttc", "/usr/share/fonts/truetype/noto/NotoSansThai-Regular.ttf"],
        Script::Georgian => &["C:\\Windows\\Fonts\\sylfaen.ttf", "/usr/share/fonts/truetype/noto/NotoSansGeorgian-Regular.ttf"],
        Script::Armenian => &["C:\\Windows\\Fonts\\sylfaen.ttf", "/usr/share/fonts/truetype/noto/NotoSansArmenian-Regular.ttf"],
    }
}
