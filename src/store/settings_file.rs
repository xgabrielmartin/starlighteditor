use std::path::PathBuf;

use crate::domain::background::{Kind, LEVELS, OLD_SKY_NAMES};
use crate::domain::settings::{CaretShape, FileView, Settings};
use crate::store::paths;

fn path() -> Option<PathBuf> {
    paths::config_dir().map(|d| d.join("settings"))
}

pub(crate) fn language() -> String {
    let text = path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "language").map_or_else(|| "auto".to_string(), |(_, v)| v.trim().to_string())
}

pub(crate) fn read() -> Option<String> {
    paths::migrate_old_dir();
    path().and_then(|p| std::fs::read_to_string(p).ok())
}

pub(crate) fn write(text: &str) -> bool {
    path().is_some_and(|p| paths::write_config_file(&p, text).is_ok())
}

pub(crate) fn parse(text: &str, mut s: Settings) -> Settings {
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        let level = || v.parse::<u8>().ok().map(|n| n.clamp(1, LEVELS));
        match k {
            "background" => s.background = Kind::parse(v).unwrap_or(s.background),
            "line_numbers" => s.line_numbers = v != "false",
            "soft_wrap" => s.soft_wrap = v == "true",
            "pause_while_typing" => s.pause_while_typing = v != "false",
            "theme" => s.theme = if v == "edit" { "Starlight".to_string() } else { v.to_string() },
            "transparent" => s.transparent = v != "false",
            "cursor" => s.cursor = CaretShape::parse(v).unwrap_or(s.cursor),
            "cursor_blink" => s.cursor_blink = level().unwrap_or(s.cursor_blink),
            "file_view" => s.file_view = FileView::parse(v).unwrap_or(s.file_view),
            "show_hidden_files" => s.show_hidden_files = v == "true",
            "language" => s.language = v.to_string(),
            _ => {
                for kind in Kind::all().skip(1) {
                    let old = match kind {
                        Kind::Galaxy(n) => OLD_SKY_NAMES[n as usize],
                        Kind::Off => kind.key(),
                    };
                    let slot = &mut s.levels[kind.index()];
                    for name in [kind.key(), old] {
                        if k == format!("{name}_intensity") {
                            slot.intensity = level().unwrap_or(slot.intensity);
                        } else if k == format!("{name}_speed") {
                            slot.speed = level().unwrap_or(slot.speed);
                        }
                    }
                }
            }
        }
    }
    s
}

pub(crate) fn render(s: &Settings) -> String {
    format!(
        "background={}\n{}line_numbers={}\nsoft_wrap={}\npause_while_typing={}\ntheme={}\ntransparent={}\nfile_view={}\nshow_hidden_files={}\ncursor={}\ncursor_blink={}\nlanguage={}\n",
        s.background.key(),
        Kind::all()
            .skip(1)
            .map(|k| format!("{0}_intensity={1}\n{0}_speed={2}\n", k.key(), s.levels[k.index()].intensity, s.levels[k.index()].speed))
            .collect::<String>(),
        s.line_numbers,
        s.soft_wrap,
        s.pause_while_typing,
        s.theme,
        s.transparent,
        s.file_view.name(),
        s.show_hidden_files,
        s.cursor.name(),
        s.cursor_blink,
        s.language
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::background::{Levels, DEFAULT_LEVELS};

    fn defaults() -> Settings {
        Settings {
            background: Kind::Galaxy(0),
            levels: DEFAULT_LEVELS,
            line_numbers: true,
            soft_wrap: false,
            pause_while_typing: true,
            theme: String::new(),
            transparent: false,
            file_view: FileView::List,
            show_hidden_files: false,
            cursor: CaretShape::Line,
            cursor_blink: 5,
            language: "auto".to_string(),
        }
    }

    #[test]
    fn the_file_format_is_unchanged() {
        let text = "background=starlight3\nstarlight3_intensity=12\nstarlight3_speed=0\nline_numbers=no\nsoft_wrap=yes\npause_while_typing=false\ntheme=edit\ntransparent=1\nfile_view=column\nshow_hidden_files=true\ncursor=underscore\ncursor_blink=7\nlanguage=de\n";
        let s = parse(text, defaults());
        assert_eq!(s.background, Kind::Galaxy(2));
        assert_eq!(s.levels[Kind::Galaxy(2).index()], Levels { intensity: 10, speed: 1 });
        assert!(s.line_numbers && !s.soft_wrap && !s.pause_while_typing && s.transparent && s.show_hidden_files);
        assert_eq!((s.theme.as_str(), s.file_view, s.cursor, s.cursor_blink, s.language.as_str()), ("Starlight", FileView::Column, CaretShape::Underscore, 7, "de"));
        let out = render(&s);
        assert!(out.starts_with("background=starlight3\nstarlight1_intensity=10\nstarlight1_speed=3\nstarlight2_intensity=10\nstarlight2_speed=3\nstarlight3_intensity=10\nstarlight3_speed=1\n"), "{out}");
        assert!(out.ends_with("starlight7_speed=3\nline_numbers=true\nsoft_wrap=false\npause_while_typing=false\ntheme=Starlight\ntransparent=true\nfile_view=column\nshow_hidden_files=true\ncursor=underscore\ncursor_blink=7\nlanguage=de\n"), "{out}");
        assert_eq!(parse(&out, defaults()), s);
    }
}
