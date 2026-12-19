use std::path::{Path, PathBuf};

use crate::domain::buffer::Pos;
use crate::store::paths;

const PLACES_MAX: usize = 300;

struct Place {
    at: Pos,
    key: String,
}

fn places_path() -> Option<PathBuf> {
    paths::config_dir().map(|d| d.join("places"))
}

fn place_key(path: &Path) -> Option<String> {
    let full = std::fs::canonicalize(path).ok()?;
    full.to_str().filter(|s| !s.contains('\n')).map(str::to_string)
}

fn read_places() -> Vec<Place> {
    let text = places_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut f = l.splitn(3, '\t');
            let (line, col) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?);
            Some(Place { at: Pos::new(line, col), key: f.next()?.to_string() })
        })
        .collect()
}

pub(crate) fn recall(path: &Path) -> Option<Pos> {
    let key = place_key(path)?;
    read_places().into_iter().find(|p| p.key == key).map(|p| p.at)
}

pub(crate) fn remember(path: &Path, at: Pos) {
    let Some(key) = place_key(path) else { return };
    let mut places = read_places();
    let old = places.iter().position(|p| p.key == key);
    match old {
        Some(i) if places[i].at == at => return,
        None if at == Pos::default() => return,
        Some(i) => {
            places.remove(i);
        }
        None => {}
    }
    if at != Pos::default() {
        places.insert(0, Place { at, key });
    }
    places.truncate(PLACES_MAX);
    let Some(p) = places_path() else { return };
    let _ = paths::write_config_file(&p, &places.iter().map(|p| format!("{}\t{}\t{}\n", p.at.line, p.at.col, p.key)).collect::<String>());
}

#[cfg(test)]
mod tests {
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
