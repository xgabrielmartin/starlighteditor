use std::path::PathBuf;

use crate::domain::background::mix;

pub const TERMINAL_BG: u32 = 0x0100_0000;

pub struct ThemeData {
    pub name: &'static str,
    pub bg: u32,
    pub fg: u32,
    pub sel_bg: Option<u32>,
    pub cursor: Option<u32>,
    pub ansi: [u32; 16],
}

include!(concat!(env!("OUT_DIR"), "/themes_data.rs"));

pub const CATEGORIES: [&str; 11] = ["Text", "Keywords", "Commands", "Types", "Attributes", "Variables", "Values", "Numbers", "Strings", "Characters", "Comments"];
pub const TEXT: usize = 0;
pub const COMMENTS: usize = 10;

pub const SCOPES: [&str; 11] = [
    "",
    "keyword - keyword.operator, storage.modifier, storage.type.function, storage.type.struct, storage.type.enum, storage.type.impl, storage.type.trait, storage.type.class, storage.type.module, keyword.control, markup.heading",
    "entity.name.function, support.function, variable.function, meta.function-call entity.name, entity.name.tag, support.macro, entity.name.macro",
    "storage.type, entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.trait, entity.name.namespace, support.type, support.class, entity.other.inherited-class",
    "entity.other.attribute-name, meta.attribute, meta.annotation, punctuation.definition.annotation, storage.type.annotation, markup.underline.link, entity.name.label, meta.preprocessor, keyword.other.preprocessor",
    "variable.parameter, variable.other, variable.language, support.variable, entity.name.variable, variable.other.member",
    "constant.language, constant.other, support.constant, entity.name.constant, markup.bold, markup.italic",
    "constant.numeric",
    "string, markup.raw, markup.inline.raw",
    "constant.character, string.regexp, constant.other.placeholder",
    "comment, punctuation.definition.comment",
];

const FROM_ANSI: [usize; 11] = [7, 5, 4, 3, 6, 1, 13, 9, 2, 14, 8];

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub custom: bool,
    pub bg: u32,
    pub fg: u32,
    pub sel_bg: Option<u32>,
    pub cursor: Option<u32>,
    pub ansi: [u32; 16],
    pub syntax: [Option<u32>; 11],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub bg: u32,
    pub fg: u32,
    pub panel: u32,
    pub raised: u32,
    pub frame: u32,
    pub dim: u32,
    pub line_no: u32,
    pub accent: u32,
    pub accent_fg: u32,
    pub accent_hi: u32,
    pub sel: u32,
    pub found: u32,
    pub list_sel: u32,
    pub sel_fg: u32,
    pub folder: u32,
    pub link: u32,
    pub exec: u32,
    pub syntax: [u32; 11],
}

fn channels(c: u32) -> [f32; 3] {
    [((c >> 16) & 0xff) as f32 / 255.0, ((c >> 8) & 0xff) as f32 / 255.0, (c & 0xff) as f32 / 255.0]
}

pub fn luminance(c: u32) -> f32 {
    let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let [r, g, b] = channels(c);
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

pub fn contrast(a: u32, b: u32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

pub fn lifted(c: u32, ground: u32, min: f32) -> u32 {
    let push = |towards: u32| {
        let mut out = c;
        for _ in 0..30 {
            if contrast(out, ground) >= min {
                break;
            }
            out = mix(out, towards, 0.10);
        }
        out
    };
    let first = if luminance(ground) < 0.4 { 0xffffff } else { 0x000000 };
    let a = push(first);
    if contrast(a, ground) >= min {
        return a;
    }
    let b = push(first ^ 0xffffff);
    if contrast(b, ground) > contrast(a, ground) {
        b
    } else {
        a
    }
}

pub fn readable_on(bg: u32) -> u32 {
    if contrast(0xffffff, bg) >= contrast(0x101010, bg) {
        0xffffff
    } else {
        0x101010
    }
}

impl Theme {
    pub fn from_data(d: &ThemeData) -> Theme {
        Theme { name: d.name.to_string(), custom: false, bg: d.bg, fg: d.fg, sel_bg: d.sel_bg, cursor: d.cursor, ansi: d.ansi, syntax: [None; 11] }
    }

    pub fn default_theme() -> Theme {
        Theme {
            name: "Starlight".into(),
            custom: false,
            bg: 0x0b0b0f,
            fg: 0xd6d6dc,
            sel_bg: None,
            cursor: Some(0x14b8a6),
            ansi: [
                0x0b0b0f, 0xf2777a, 0x99cc99, 0xffcc66, 0x6699cc, 0xcc99cc, 0x66cccc, 0xd3d0c8, 0x747369, 0xf99157, 0x99cc99, 0xffcc66, 0x6699cc, 0xcc99cc, 0x66cccc,
                0xf2f0ec,
            ],
            syntax: [None; 11],
        }
    }

    pub fn cursor_color(&self) -> Option<u32> {
        if self.name == "Starlight" && !self.custom {
            self.cursor
        } else {
            None
        }
    }

    pub fn palette_color(&self, cat: usize) -> u32 {
        if cat == TEXT {
            return self.fg;
        }
        let c = self.ansi[FROM_ANSI[cat]];
        if cat == COMMENTS {
            lifted(c, self.bg, 2.2)
        } else {
            lifted(c, self.bg, 3.0)
        }
    }

    pub fn syntax_color(&self, cat: usize) -> u32 {
        self.syntax[cat].unwrap_or_else(|| self.palette_color(cat))
    }

    pub fn selection(&self) -> u32 {
        if let (true, Some(s)) = (self.custom, self.sel_bg) {
            return s;
        }
        match self.sel_bg {
            Some(s) if contrast(s, self.fg) >= 1.6 => mix(self.bg, s, 0.75),
            _ => mix(self.bg, lifted(self.ansi[4], self.bg, 2.0), 0.45),
        }
    }

    fn list_selection(&self) -> u32 {
        let panel = mix(self.bg, self.fg, 0.07);
        let base = match self.sel_bg {
            Some(s) if contrast(s, self.fg) >= 1.6 => s,
            _ => mix(self.bg, self.ansi[4], 0.6),
        };
        lifted(base, panel, 1.7)
    }

    pub fn colors(&self) -> Colors {
        let (bg, fg) = (self.bg, self.fg);
        let accent = lifted(self.ansi[4], mix(bg, fg, 0.07), 2.2);
        Colors {
            bg,
            fg,
            panel: mix(bg, fg, 0.07),
            raised: mix(bg, fg, 0.16),
            frame: mix(bg, fg, 0.30),
            dim: mix(bg, fg, 0.45),
            line_no: lifted(mix(bg, fg, 0.65), bg, 3.0),
            accent,
            accent_fg: readable_on(accent),
            accent_hi: lifted(accent, mix(bg, fg, 0.07), 3.5),
            sel: self.selection(),
            found: mix(bg, lifted(self.ansi[3], bg, 3.0), 0.30),
            sel_fg: {
                let sel = self.list_selection();
                if contrast(fg, sel) >= 3.5 { fg } else { readable_on(sel) }
            },
            list_sel: self.list_selection(),
            folder: lifted(self.ansi[4], mix(bg, fg, 0.07), 3.0),
            link: lifted(self.ansi[6], mix(bg, fg, 0.07), 3.0),
            exec: lifted(self.ansi[2], mix(bg, fg, 0.07), 3.0),
            syntax: std::array::from_fn(|i| self.syntax_color(i)),
        }
    }

    pub fn to_file(&self) -> String {
        use std::fmt::Write as _;
        let mut s = format!("name={}\nbackground=#{:06x}\nforeground=#{:06x}\n", self.name, self.bg, self.fg);
        if let Some(c) = self.sel_bg {
            let _ = writeln!(s, "selection=#{c:06x}");
        }
        if let Some(c) = self.cursor {
            let _ = writeln!(s, "cursor=#{c:06x}");
        }
        for (i, c) in self.ansi.iter().enumerate() {
            let _ = writeln!(s, "palette{i}=#{c:06x}");
        }
        for (cat, c) in CATEGORIES.iter().zip(&self.syntax) {
            if let Some(c) = c {
                let _ = writeln!(s, "{}=#{c:06x}", cat.to_lowercase());
            }
        }
        s
    }

    pub fn from_file(text: &str) -> Option<Theme> {
        let mut t = Theme::default_theme();
        t.custom = true;
        t.name.clear();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let hex = || parse_hex(v);
            match k {
                "name" => t.name = v.to_string(),
                "background" => t.bg = hex()?,
                "foreground" => t.fg = hex()?,
                "selection" => t.sel_bg = hex(),
                "cursor" => t.cursor = hex(),
                _ => {
                    if let Some(i) = k.strip_prefix("palette").and_then(|n| n.parse::<usize>().ok()).filter(|&i| i < 16) {
                        t.ansi[i] = hex()?;
                    } else if let Some(i) = CATEGORIES.iter().position(|c| c.eq_ignore_ascii_case(k)) {
                        t.syntax[i] = hex();
                    }
                }
            }
        }
        (!t.name.is_empty()).then_some(t)
    }
}

pub fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    let s = if s.len() == 3 { s.chars().flat_map(|c| [c, c]).collect::<String>() } else { s.to_string() };
    (s.len() == 6).then(|| u32::from_str_radix(&s, 16).ok()).flatten()
}

pub fn themes_dir() -> Option<PathBuf> {
    crate::store::settings_file::config_dir().map(|d| d.join("themes"))
}

fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
    format!("{safe}.theme")
}

pub fn all() -> Vec<Theme> {
    let mut list = vec![Theme::default_theme()];
    list.extend(custom_themes());
    list.extend(BUILT_IN.iter().map(Theme::from_data));
    list
}

pub fn custom_themes() -> Vec<Theme> {
    let mut out: Vec<Theme> = themes_dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "theme"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| Theme::from_file(&t))
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

pub fn save_custom(t: &Theme) -> std::io::Result<()> {
    let dir = themes_dir().ok_or_else(|| std::io::Error::other("no home folder"))?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(file_name(&t.name)), t.to_file())
}

pub fn delete_custom(name: &str) -> std::io::Result<()> {
    let dir = themes_dir().ok_or_else(|| std::io::Error::other("no home folder"))?;
    std::fs::remove_file(dir.join(file_name(name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_is_compiled_in() {
        assert!(BUILT_IN.len() > 400);
    }

    #[test]
    fn custom_theme_round_trips() {
        let mut t = Theme::from_data(&BUILT_IN[5]);
        t.name = "My Theme".into();
        t.custom = true;
        t.syntax[3] = Some(0x123456);
        let back = Theme::from_file(&t.to_file()).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn syntax_colours_are_readable() {
        for d in BUILT_IN.iter().take(200) {
            let t = Theme::from_data(d);
            for c in 1..10 {
                assert!(contrast(t.syntax_color(c), t.bg) >= 2.9, "{} category {c}", d.name);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn line_numbers_readable_but_dimmer() {
    for d in BUILT_IN {
        let t = Theme::from_data(d);
        let c = t.colors();
        assert!(contrast(c.line_no, t.bg) >= 2.9, "{}", d.name);
    }
}

#[cfg(test)]
#[test]
fn browser_colours_readable() {
    for d in BUILT_IN {
        let c = Theme::from_data(d).colors();
        for (what, col) in [("folder", c.folder), ("link", c.link), ("exec", c.exec)] {
            assert!(contrast(col, c.panel) >= 2.9, "{} {what}", d.name);
        }
        assert!(contrast(c.sel_fg, c.list_sel) >= 3.0, "{} selection", d.name);
    }
}
