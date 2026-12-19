use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) is_dir: bool,
    pub(crate) is_link: bool,
    pub(crate) is_exec: bool,
    pub(crate) size: u64,
    pub(crate) modified: Option<SystemTime>,
}

pub(crate) struct DirContents {
    pub(crate) entries: Vec<Entry>,
    pub(crate) more: usize,
}

pub(crate) fn read_dir(dir: &Path, hidden: bool, cap: usize) -> std::io::Result<DirContents> {
    let mut out = DirContents { entries: Vec::new(), more: 0 };
    for e in std::fs::read_dir(dir)?.flatten() {
        if out.entries.len() >= cap {
            out.more += 1;
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if !hidden && name.starts_with('.') {
            continue;
        }
        let path = e.path();
        let link = e.file_type().is_ok_and(|t| t.is_symlink());
        let meta = std::fs::metadata(&path).ok();
        out.entries.push(Entry {
            name,
            is_dir: meta.as_ref().is_some_and(std::fs::Metadata::is_dir),
            is_link: link,
            is_exec: meta.as_ref().is_some_and(|m| m.is_file() && is_executable(m)),
            size: meta.as_ref().map_or(0, std::fs::Metadata::len),
            modified: meta.and_then(|m| m.modified().ok()),
            path,
        });
    }
    Ok(out)
}

#[cfg(unix)]
fn is_executable(m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    false
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Completion {
    pub(crate) name: String,
    pub(crate) is_dir: bool,
}

pub(crate) fn completions(dir: &str, stem: &str) -> Option<Vec<Completion>> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut names: Vec<Completion> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.starts_with(stem) && (!name.starts_with('.') || stem.starts_with('.'))).then(|| Completion { name, is_dir: e.path().is_dir() })
        })
        .collect();
    names.sort();
    Some(names)
}

pub(crate) fn looks_binary(path: &Path) -> bool {
    if !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return false;
    }
    let mut buf = [0u8; 8192];
    let Ok(n) = std::fs::File::open(path).and_then(|mut f| f.read(&mut buf)) else { return false };
    let s = &buf[..n];
    let controls = s.iter().filter(|&&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0c)).count();
    s.contains(&0) || controls * 20 > s.len() || std::str::from_utf8(s).err().is_some_and(|e| e.error_len().is_some())
}

#[cfg(test)]
mod tests {
    #[test]
    fn spots_binary_files() {
        assert!(super::looks_binary(std::path::Path::new("src/galaxy_bg.bin")));
        assert!(!super::looks_binary(std::path::Path::new("src/app/browser.rs")));
    }
}
