use std::collections::HashMap;
use std::sync::OnceLock;

const LANGUAGES: &[(&str, &str, &str)] = &[
    ("ar", "العربية", include_str!("lang/ar.txt")),
    ("bg", "Български", include_str!("lang/bg.txt")),
    ("bn", "বাংলা", include_str!("lang/bn.txt")),
    ("ca", "Català", include_str!("lang/ca.txt")),
    ("cs", "Čeština", include_str!("lang/cs.txt")),
    ("da", "Dansk", include_str!("lang/da.txt")),
    ("de", "Deutsch", include_str!("lang/de.txt")),
    ("el", "Ελληνικά", include_str!("lang/el.txt")),
    ("en-GB", "English (UK)", include_str!("lang/en-GB.txt")),
    ("es", "Español", include_str!("lang/es.txt")),
    ("es-419", "Español (Latinoamérica)", include_str!("lang/es-419.txt")),
    ("et", "Eesti", include_str!("lang/et.txt")),
    ("eu", "Euskara", include_str!("lang/eu.txt")),
    ("fa", "فارسی", include_str!("lang/fa.txt")),
    ("fi", "Suomi", include_str!("lang/fi.txt")),
    ("fr", "Français", include_str!("lang/fr.txt")),
    ("fr-CA", "Français (Canada)", include_str!("lang/fr-CA.txt")),
    ("gl", "Galego", include_str!("lang/gl.txt")),
    ("he", "עברית", include_str!("lang/he.txt")),
    ("hi", "हिन्दी", include_str!("lang/hi.txt")),
    ("hr", "Hrvatski", include_str!("lang/hr.txt")),
    ("hu", "Magyar", include_str!("lang/hu.txt")),
    ("id", "Bahasa Indonesia", include_str!("lang/id.txt")),
    ("it", "Italiano", include_str!("lang/it.txt")),
    ("ja", "日本語", include_str!("lang/ja.txt")),
    ("ko", "한국어", include_str!("lang/ko.txt")),
    ("lt", "Lietuvių", include_str!("lang/lt.txt")),
    ("lv", "Latviešu", include_str!("lang/lv.txt")),
    ("ms", "Bahasa Melayu", include_str!("lang/ms.txt")),
    ("nb", "Norsk bokmål", include_str!("lang/nb.txt")),
    ("nl", "Nederlands", include_str!("lang/nl.txt")),
    ("pl", "Polski", include_str!("lang/pl.txt")),
    ("pt-BR", "Português (Brasil)", include_str!("lang/pt-BR.txt")),
    ("pt-PT", "Português (Portugal)", include_str!("lang/pt-PT.txt")),
    ("ro", "Română", include_str!("lang/ro.txt")),
    ("ru", "Русский", include_str!("lang/ru.txt")),
    ("sk", "Slovenčina", include_str!("lang/sk.txt")),
    ("sl", "Slovenščina", include_str!("lang/sl.txt")),
    ("sr", "Српски", include_str!("lang/sr.txt")),
    ("sr-Latn", "Srpski", include_str!("lang/sr-Latn.txt")),
    ("sv", "Svenska", include_str!("lang/sv.txt")),
    ("th", "ไทย", include_str!("lang/th.txt")),
    ("tr", "Türkçe", include_str!("lang/tr.txt")),
    ("uk", "Українська", include_str!("lang/uk.txt")),
    ("vi", "Tiếng Việt", include_str!("lang/vi.txt")),
    ("zh-Hans", "简体中文", include_str!("lang/zh-Hans.txt")),
    ("zh-Hant", "繁體中文", include_str!("lang/zh-Hant.txt")),
    ("zh-HK", "繁體中文（香港）", include_str!("lang/zh-HK.txt")),
];

struct Catalog {
    words: HashMap<String, String>,
}

static CURRENT: OnceLock<Catalog> = OnceLock::new();

pub(crate) fn init(setting: &str) {
    let tag = match setting.trim() {
        "" | "auto" => detect(),
        s => supported(s).unwrap_or_else(detect),
    };
    let _ = CURRENT.set(load(tag));
}

fn parent(tag: &str) -> Option<&'static str> {
    match tag {
        "es-419" => Some("es"),
        "fr-CA" => Some("fr"),
        "zh-HK" => Some("zh-Hant"),
        _ => None,
    }
}

fn load(tag: &'static str) -> Catalog {
    let file = |tag: &str| LANGUAGES.iter().find(|l| l.0 == tag).map_or("", |l| l.2);
    let mut words = parent(tag).map(|p| parse(file(p))).unwrap_or_default();
    words.extend(parse(file(tag)));
    Catalog { words }
}

fn parse(file: &str) -> HashMap<String, String> {
    file.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once(" = "))
        .map(|(k, v)| (k.trim().replace("\\n", "\n"), v.trim().replace("\\n", "\n")))
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .collect()
}

pub(crate) fn t(s: &str) -> String {
    match CURRENT.get() {
        Some(c) => lookup(c, s),
        None => s.to_string(),
    }
}

fn lookup(c: &Catalog, s: &str) -> String {
    let core = s.trim_matches(' ');
    let Some(word) = c.words.get(core) else { return s.to_string() };
    let lead = &s[..s.len() - s.trim_start_matches(' ').len()];
    let trail = &s[s.trim_end_matches(' ').len()..];
    format!("{lead}{word}{trail}")
}

pub(crate) fn tf(s: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = t(s);
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    out
}

macro_rules! tf {
    ($s:expr $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::i18n::tf($s, &[$((stringify!($name), &$value as &dyn std::fmt::Display)),*])
    };
}

fn detect() -> &'static str {
    for var in ["LC_ALL", "LC_MESSAGES"] {
        if let Some(tag) = std::env::var(var).ok().and_then(|v| supported(&v)) {
            return tag;
        }
    }
    if let Ok(list) = std::env::var("LANGUAGE") {
        if let Some(tag) = list.split(':').find_map(supported) {
            return tag;
        }
    }
    if let Some(tag) = platform::preferred().iter().find_map(|t| supported(t)) {
        return tag;
    }
    std::env::var("LANG").ok().and_then(|v| supported(&v)).unwrap_or("en")
}

fn supported(raw: &str) -> Option<&'static str> {
    let latin = raw.contains("@latin");
    let clean = raw.split(['.', '@']).next().unwrap_or("").replace('_', "-");
    let parts: Vec<&str> = clean.split('-').filter(|p| !p.is_empty()).collect();
    let lang = parts.first()?.to_ascii_lowercase();
    if lang == "c" || lang == "posix" {
        return None;
    }
    let script = parts.iter().skip(1).find(|p| p.len() == 4).map(|p| p.to_ascii_lowercase());
    let region = parts.iter().skip(1).find(|p| p.len() == 2 || p.len() == 3 && p.bytes().all(|b| b.is_ascii_digit())).map(|p| p.to_ascii_uppercase());
    let (script, region) = (script.as_deref(), region.as_deref());
    let tag = match lang.as_str() {
        "en" => match region {
            Some("US" | "PH" | "AS" | "GU" | "MP" | "PR" | "UM" | "VI") | None => "en",
            _ => "en-GB",
        },
        "zh" => match (script, region) {
            (_, Some("HK" | "MO")) if script != Some("hans") => "zh-HK",
            (Some("hant"), _) | (None, Some("TW")) => "zh-Hant",
            _ => "zh-Hans",
        },
        "pt" => if region.is_some_and(|r| r != "BR") { "pt-PT" } else { "pt-BR" },
        "es" => match region {
            None | Some("ES") => "es",
            _ => "es-419",
        },
        "fr" => if region == Some("CA") { "fr-CA" } else { "fr" },
        "sr" => if latin || script == Some("latn") { "sr-Latn" } else { "sr" },
        "no" | "nn" | "nb" => "nb",
        "iw" => "he",
        "in" => "id",
        "zsm" => "ms",
        other => LANGUAGES.iter().find(|l| l.0 == other)?.0,
    };
    Some(if tag == "en" { "en" } else { LANGUAGES.iter().find(|l| l.0 == tag)?.0 })
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{c_char, c_void};

    type CFTypeRef = *const c_void;
    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> CFTypeRef;
        fn CFArrayGetCount(array: CFTypeRef) -> isize;
        fn CFArrayGetValueAtIndex(array: CFTypeRef, index: isize) -> CFTypeRef;
        fn CFStringGetCString(s: CFTypeRef, buf: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(cf: CFTypeRef);
    }

    pub(crate) fn preferred() -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let list = CFLocaleCopyPreferredLanguages();
            if list.is_null() {
                return out;
            }
            for i in 0..CFArrayGetCount(list) {
                let s = CFArrayGetValueAtIndex(list, i);
                let mut buf = [0 as c_char; 64];
                if !s.is_null() && CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0 {
                    out.push(std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned());
                }
            }
            CFRelease(list);
        }
        out
    }
}

#[cfg(windows)]
mod platform {
    const MUI_LANGUAGE_NAME: u32 = 0x8;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserPreferredUILanguages(flags: u32, count: *mut u32, buffer: *mut u16, size: *mut u32) -> i32;
    }

    pub(crate) fn preferred() -> Vec<String> {
        let (mut count, mut size) = (0u32, 0u32);
        unsafe {
            if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut size) == 0 || size == 0 {
                return Vec::new();
            }
            let mut buf = vec![0u16; size as usize];
            if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buf.as_mut_ptr(), &mut size) == 0 {
                return Vec::new();
            }
            buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    pub(super) fn preferred() -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english() -> Vec<String> {
        include_str!("lang/keys.txt").lines().filter(|l| !l.is_empty()).map(|l| l.replace("\\n", "\n")).collect()
    }

    #[test]
    fn catalogues_only_hold_known_texts() {
        let known = english();
        for (tag, _, file) in LANGUAGES {
            for k in parse(file).keys() {
                assert!(known.contains(k), "{tag}: {k:?} is not a text the program shows");
            }
        }
    }

    #[test]
    fn locale_names_map_to_catalogues() {
        assert_eq!(supported("de_DE.UTF-8"), Some("de"));
        assert_eq!(supported("pt_BR.UTF-8"), Some("pt-BR"));
        assert_eq!(supported("pt-PT"), Some("pt-PT"));
        assert_eq!(supported("pt"), Some("pt-BR"));
        assert_eq!(supported("zh-Hans-CN"), Some("zh-Hans"));
        assert_eq!(supported("zh_TW.UTF-8"), Some("zh-Hant"));
        assert_eq!(supported("zh-HK"), Some("zh-HK"));
        assert_eq!(supported("zh-Hant-HK"), Some("zh-HK"));
        assert_eq!(supported("en-US"), Some("en"));
        assert_eq!(supported("en-AU"), Some("en-GB"));
        assert_eq!(supported("es-419"), Some("es-419"));
        assert_eq!(supported("es_MX"), Some("es-419"));
        assert_eq!(supported("es_ES"), Some("es"));
        assert_eq!(supported("sr_RS@latin"), Some("sr-Latn"));
        assert_eq!(supported("sr-Cyrl-RS"), Some("sr"));
        assert_eq!(supported("no_NO"), Some("nb"));
        assert_eq!(supported("en_GB.UTF-8"), Some("en-GB"));
        assert_eq!(supported("C"), None);
        assert_eq!(supported("C.UTF-8"), None);
        assert_eq!(supported("POSIX"), None);
        assert_eq!(supported("xx_YY"), None);
    }

    #[test]
    fn every_catalogue_parses_and_keeps_placeholders() {
        for (tag, _, file) in LANGUAGES {
            let words = parse(file);
            if parent(tag).is_none() && *tag != "en-GB" {
                for k in english() {
                    assert!(words.contains_key(&k), "{tag} is missing {k:?}");
                }
            }
            for (k, v) in &words {
                for name in ["{name}", "{n}", "{e}", "{v}", "{old}", "{text}", "{m}", "{key}", "{what}"] {
                    assert_eq!(k.matches(name).count(), v.matches(name).count(), "{tag}: {name} in {k:?} -> {v:?}");
                }
            }
        }
    }

    #[test]
    fn padding_is_kept() {
        let de = load("de");
        assert_eq!(lookup(&de, " Cancel "), " Abbrechen ");
        assert_eq!(lookup(&de, "no such text"), "no such text");
        let mx = load("es-419");
        assert_eq!(lookup(&mx, "Cancel"), lookup(&load("es"), "Cancel"), "regional files fall back to their parent");
    }
}
