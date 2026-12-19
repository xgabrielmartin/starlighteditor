use std::path::PathBuf;

use crate::app::App;
use crate::domain::background::{Kind, LEVELS};
use crate::domain::buffer::Pos;

fn config_base() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| {
        if cfg!(windows) {
            dirs::config_dir()
        } else {
            dirs::home_dir().map(|h| h.join(".config"))
        }
    })
}

const DIR: &str = "starlighteditor";
const OLD_DIRS: [&str; 2] = ["sedit", "edit"];

pub fn config_dir() -> Option<PathBuf> {
    config_base().map(|b| b.join(DIR))
}

fn migrate_old_dir() {
    let Some(base) = config_base() else { return };
    let dir = base.join(DIR);
    if dir.exists() {
        return;
    }
    if let Some(old) = OLD_DIRS.iter().map(|o| base.join(o)).find(|o| o.join("settings").is_file()) {
        let _ = copy_dir(&old, &dir);
    }
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

fn path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("settings"))
}

pub fn language() -> String {
    let text = path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "language").map_or_else(|| "auto".to_string(), |(_, v)| v.trim().to_string())
}

pub fn load(app: &mut App) {
    migrate_old_dir();
    let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        let level = || v.parse::<u8>().ok().map(|n| n.clamp(1, LEVELS));
        match k {
            "background" => app.backdrop.kind = Kind::parse(v).unwrap_or(app.backdrop.kind),
            "line_numbers" => app.line_numbers = v != "false",
            "soft_wrap" => app.soft_wrap = v == "true",
            "pause_while_typing" => app.pause_typing = v != "false",
            "theme" => app.theme_name = if v == "edit" { "Starlight".to_string() } else { v.to_string() },
            "transparent" => app.transparent = v != "false",
            "cursor" => app.caret_shape = crate::app::CaretShape::parse(v).unwrap_or(app.caret_shape),
            "cursor_blink" => app.blink_speed = level().unwrap_or(app.blink_speed),
            "file_view" => app.file_view = crate::app::browser::FileView::parse(v).unwrap_or(app.file_view),
            "show_hidden_files" => app.show_hidden = v == "true",
            "language" => app.language = v.to_string(),
            _ => {
                for kind in Kind::all().skip(1) {
                    let old = match kind {
                        Kind::Galaxy(n) => crate::domain::background::OLD_SKY_NAMES[n as usize],
                        Kind::Off => kind.key(),
                    };
                    let slot = &mut app.backdrop.levels[kind.index()];
                    for name in [kind.key(), old] {
                        if k == format!("{name}_intensity") {
                            slot.0 = level().unwrap_or(slot.0);
                        } else if k == format!("{name}_speed") {
                            slot.1 = level().unwrap_or(slot.1);
                        }
                    }
                }
            }
        }
    }
    app.saved_settings = text;
}

const PLACES_MAX: usize = 300;

fn places_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("places"))
}

fn place_key(path: &std::path::Path) -> Option<String> {
    let full = std::fs::canonicalize(path).ok()?;
    full.to_str().filter(|s| !s.contains('\n')).map(str::to_string)
}

fn read_places() -> Vec<(usize, usize, String)> {
    let text = places_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut f = l.splitn(3, '\t');
            Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?.to_string()))
        })
        .collect()
}

pub fn recall(path: &std::path::Path) -> Option<Pos> {
    let key = place_key(path)?;
    read_places().into_iter().find(|p| p.2 == key).map(|(line, col, _)| Pos::new(line, col))
}

pub fn remember(path: &std::path::Path, at: Pos) {
    let Some(key) = place_key(path) else { return };
    let mut places = read_places();
    let old = places.iter().position(|p| p.2 == key);
    match old {
        Some(i) if (places[i].0, places[i].1) == (at.line, at.col) => return,
        None if at == Pos::default() => return,
        Some(i) => {
            places.remove(i);
        }
        None => {}
    }
    if at != Pos::default() {
        places.insert(0, (at.line, at.col, key));
    }
    places.truncate(PLACES_MAX);
    let Some(p) = places_path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, places.iter().map(|(l, c, k)| format!("{l}\t{c}\t{k}\n")).collect::<String>());
}

fn render(app: &App) -> String {
    let b = &app.backdrop;
    format!(
        "background={}\n{}line_numbers={}\nsoft_wrap={}\npause_while_typing={}\ntheme={}\ntransparent={}\nfile_view={}\nshow_hidden_files={}\ncursor={}\ncursor_blink={}\nlanguage={}\n",
        b.kind.key(),
        Kind::all()
            .skip(1)
            .map(|k| format!("{0}_intensity={1}\n{0}_speed={2}\n", k.key(), b.levels[k.index()].0, b.levels[k.index()].1))
            .collect::<String>(),
        app.line_numbers,
        app.soft_wrap,
        app.pause_typing,
        app.theme.name,
        app.transparent,
        app.file_view.name(),
        app.show_hidden,
        app.caret_shape.name(),
        app.blink_speed,
        app.language
    )
}

pub fn save(app: &mut App) {
    let text = render(app);
    if text == app.saved_settings {
        return;
    }
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(p, &text).is_ok() {
        app.saved_settings = text;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn old_settings_carry_over_and_digital_rain_falls_back() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("edit-settings-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("edit")).unwrap();
        std::fs::write(dir.join("edit/settings"), "background=matrix\nmatrix_intensity=6\nmatrix_speed=2\nstarlight1_speed=7\n").unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let app = crate::app::App::new(None);
        assert_eq!(app.backdrop.kind, crate::domain::background::Kind::Galaxy(0));
        assert_eq!(app.backdrop.speed(), 7, "settings from the old folder were carried over");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod rename_tests {
    #[test]
    fn galaxy_settings_carry_over_to_starlight() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-starlight-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sedit")).unwrap();
        std::fs::write(dir.join("sedit/settings"), "background=galaxy8\ngalaxy8_intensity=6\ngalaxy8_speed=2\ngalaxy_speed=9\n").unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        assert_eq!(app.backdrop.kind, crate::domain::background::Kind::Galaxy(4));
        assert_eq!(app.backdrop.kind.name(), "Starlight 5");
        assert_eq!((app.backdrop.intensity(), app.backdrop.speed()), (6, 2));
        assert_eq!(app.backdrop.levels[crate::domain::background::Kind::Galaxy(0).index()].1, 9, "Galaxy's speed is now Starlight 1's");
        crate::store::settings_file::save(&mut app);
        let saved = std::fs::read_to_string(dir.join("starlighteditor/settings")).unwrap();
        assert!(saved.contains("background=starlight5") && saved.contains("starlight5_speed=2") && !saved.contains("galaxy"), "{saved}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod write_tests {
    #[test]
    fn settings_are_written_only_when_they_change() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-write-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let file = dir.join("starlighteditor/settings");
        let mut app = crate::app::App::new(None);
        crate::store::settings_file::save(&mut app);
        assert!(file.is_file(), "the first save writes the file");
        std::fs::remove_file(&file).unwrap();
        crate::store::settings_file::save(&mut app);
        assert!(!file.exists(), "nothing changed, so nothing is written");
        app.line_numbers = !app.line_numbers;
        crate::store::settings_file::save(&mut app);
        assert!(file.is_file(), "a change is written");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod place_tests {
    use crate::domain::buffer::Pos;

    #[test]
    fn cursor_places_are_remembered_and_only_written_on_change() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-places-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let (file, places) = (dir.join("a.txt"), dir.join("starlighteditor/places"));
        std::fs::write(&file, "x\n").unwrap();
        super::remember(&file, Pos::default());
        assert!(!places.exists(), "the top of a file isn't stored");
        super::remember(&file, Pos::new(7, 2));
        assert_eq!(super::recall(&file), Some(Pos::new(7, 2)));
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        std::fs::File::options().write(true).open(&places).unwrap().set_modified(old).unwrap();
        super::remember(&file, Pos::new(7, 2));
        assert_eq!(std::fs::metadata(&places).unwrap().modified().unwrap(), old, "unchanged: nothing written");
        super::remember(&file, Pos::default());
        assert_eq!(super::recall(&file), None, "back at the top: forgotten");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
