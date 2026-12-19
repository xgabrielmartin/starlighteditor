use std::path::{Path, PathBuf};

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

pub(crate) fn config_dir() -> Option<PathBuf> {
    config_base().map(|b| b.join(DIR))
}

pub(crate) fn migrate_old_dir() {
    let Some(base) = config_base() else { return };
    let dir = base.join(DIR);
    if dir.exists() {
        return;
    }
    if let Some(old) = OLD_DIRS.iter().map(|o| base.join(o)).find(|o| o.join("settings").is_file()) {
        let _ = copy_dir(&old, &dir);
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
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

pub(crate) fn write_config_file(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, text)
}

pub(crate) fn home() -> Option<String> {
    dirs::home_dir().map(|h| h.to_string_lossy().into_owned()).filter(|h| !h.is_empty())
}

pub(crate) fn is_sep(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

pub(crate) fn expand(s: &str) -> String {
    match (s.strip_prefix('~'), home()) {
        (Some(rest), Some(h)) if rest.is_empty() || rest.starts_with(is_sep) => format!("{h}{rest}"),
        _ => s.to_string(),
    }
}

pub(crate) fn contract(s: &str) -> String {
    match home() {
        Some(h) if s == h => "~".into(),
        Some(h) if s.starts_with(&h) && s[h.len()..].starts_with(is_sep) => format!("~{}", &s[h.len()..]),
        _ => s.to_string(),
    }
}

pub(crate) fn cwd_prefix() -> String {
    let sep = std::path::MAIN_SEPARATOR;
    std::env::current_dir().map(|d| format!("{}{sep}", contract(&d.to_string_lossy()).trim_end_matches(is_sep))).unwrap_or_default()
}

pub(crate) fn root_dir() -> PathBuf {
    std::env::current_dir().ok().and_then(|d| d.ancestors().last().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from(std::path::MAIN_SEPARATOR_STR))
}
