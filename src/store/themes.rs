use std::path::PathBuf;

use crate::domain::theme::{parse_hex, Theme, BUILT_IN, CATEGORIES};
use crate::store::error::StoreError;

pub(crate) fn to_text(t: &Theme) -> String {
    use std::fmt::Write as _;
    let mut s = format!("name={}\nbackground=#{:06x}\nforeground=#{:06x}\n", t.name, t.bg, t.fg);
    if let Some(c) = t.sel_bg {
        let _ = writeln!(s, "selection=#{c:06x}");
    }
    if let Some(c) = t.cursor {
        let _ = writeln!(s, "cursor=#{c:06x}");
    }
    for (i, c) in t.ansi.iter().enumerate() {
        let _ = writeln!(s, "palette{i}=#{c:06x}");
    }
    for (cat, c) in CATEGORIES.iter().zip(&t.syntax) {
        if let Some(c) = c {
            let _ = writeln!(s, "{}=#{c:06x}", cat.to_lowercase());
        }
    }
    s
}

pub(crate) fn from_text(text: &str) -> Option<Theme> {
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

fn themes_dir() -> Option<PathBuf> {
    crate::store::paths::config_dir().map(|d| d.join("themes"))
}

fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
    format!("{safe}.theme")
}

pub(crate) fn all() -> Vec<Theme> {
    let mut list = vec![Theme::default_theme()];
    list.extend(custom_themes());
    list.extend(BUILT_IN.iter().map(Theme::from_data));
    list
}

fn custom_themes() -> Vec<Theme> {
    let mut out: Vec<Theme> = themes_dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "theme"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| from_text(&t))
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

pub(crate) fn save_custom(t: &Theme) -> Result<(), StoreError> {
    let dir = themes_dir().ok_or(StoreError::NoConfigDir)?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(file_name(&t.name)), to_text(t))?;
    Ok(())
}

pub(crate) fn delete_custom(name: &str) -> Result<(), StoreError> {
    let dir = themes_dir().ok_or(StoreError::NoConfigDir)?;
    std::fs::remove_file(dir.join(file_name(name)))?;
    Ok(())
}


pub(crate) fn ensure_dir() {
    if let Some(dir) = themes_dir() {
        let _ = std::fs::create_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_theme_round_trips() {
        let mut t = Theme::from_data(&BUILT_IN[5]);
        t.name = "My Theme".into();
        t.custom = true;
        t.syntax[3] = Some(0x123456);
        let back = from_text(&to_text(&t)).unwrap();
        assert_eq!(back, t);
    }
}
