use std::path::{Path, PathBuf};

use crate::domain::buffer::{Doc, Stamp};
use crate::store::error::StoreError;

pub(crate) struct Opened {
    pub(crate) doc: Doc,
    pub(crate) valid_utf8: bool,
}

fn stamp_of(meta: &std::fs::Metadata) -> Stamp {
    Stamp { modified: meta.modified().ok(), len: meta.len() }
}

pub(crate) fn stamp(path: &Path) -> Option<Stamp> {
    std::fs::metadata(path).ok().map(|m| stamp_of(&m))
}

pub(crate) fn open(path: &Path) -> Result<Opened, StoreError> {
    let Ok(meta) = std::fs::metadata(path) else {
        let mut doc = Doc::empty();
        doc.path = Some(path.to_path_buf());
        return Ok(Opened { doc, valid_utf8: true });
    };
    if !meta.is_file() && !meta.is_dir() {
        return Err(StoreError::NotRegularFile);
    }
    let bytes = std::fs::read(path)?;
    let valid_utf8 = std::str::from_utf8(&bytes).is_ok();
    let mut doc = Doc::from_text(&String::from_utf8_lossy(&bytes));
    doc.path = Some(path.to_path_buf());
    doc.on_disk = Some(stamp_of(&meta));
    Ok(Opened { doc, valid_utf8 })
}

pub(crate) fn save(doc: &mut Doc) -> Result<(), StoreError> {
    let path = doc.path.clone().ok_or(StoreError::NoFileName)?;
    write_safely(&path, doc.to_text().as_bytes())?;
    doc.on_disk = stamp(&path);
    doc.mark_saved();
    Ok(())
}

pub(crate) fn rename(from: &Path, to: &Path) -> Result<(), StoreError> {
    std::fs::rename(from, to)?;
    Ok(())
}

fn link_target(path: &Path) -> PathBuf {
    let mut p = path.to_path_buf();
    for _ in 0..40 {
        let Ok(to) = std::fs::read_link(&p) else { break };
        p = if to.is_absolute() { to } else { p.parent().unwrap_or(Path::new("")).join(to) };
    }
    p
}

fn write_safely(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let target = link_target(path);
    let old = std::fs::metadata(&target).ok();
    if old.is_some() {
        std::fs::OpenOptions::new().write(true).open(&target)?;
    }
    #[cfg(unix)]
    let linked = old.as_ref().is_some_and(|m| std::os::unix::fs::MetadataExt::nlink(m) > 1);
    #[cfg(not(unix))]
    let linked = false;
    let dir = target.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = target.file_name().map_or_else(|| "untitled".into(), |n| n.to_string_lossy().into_owned());
    let mut made = None;
    if !linked {
        for n in 0..100 {
            let tmp = dir.join(format!(".{name}.starlighteditor-{}-{n}.tmp", std::process::id()));
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            if old.is_some() {
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            }
            match options.open(&tmp) {
                Ok(f) => {
                    made = Some((tmp, f));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => break,
            }
        }
    }
    let Some((tmp, mut f)) = made else { return std::fs::write(&target, bytes) };
    let done = (|| {
        #[cfg(unix)]
        if let Some(m) = &old {
            use std::os::unix::fs::MetadataExt;
            if f.metadata()?.uid() != m.uid() || f.metadata()?.gid() != m.gid() {
                return Ok(false);
            }
        }
        std::io::Write::write_all(&mut f, bytes)?;
        f.sync_all()?;
        if let Some(m) = &old {
            f.set_permissions(m.permissions())?;
        }
        drop(f);
        std::fs::rename(&tmp, &target)?;
        Ok(true)
    })();
    match done {
        Ok(true) => Ok(()),
        Ok(false) => {
            let _ = std::fs::remove_file(&tmp);
            std::fs::write(&target, bytes)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn saves_replace_the_file_whole_and_keep_permissions_and_links() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("starlighteditor-safe-save-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, link) = (dir.join("run.sh"), dir.join("link.sh"));
        std::fs::write(&file, "old\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o750)).unwrap();
        std::os::unix::fs::symlink("run.sh", &link).unwrap();
        let mut d = open(&link).unwrap().doc;
        d.insert("new ");
        save(&mut d).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new old\n");
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "the link stays a link");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o750);
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names.len(), 2, "no temporary file left behind: {names:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_is_refused_instead_of_hanging() {
        let dir = std::env::temp_dir().join(format!("starlighteditor-fifo-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("notes.txt");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        assert!(open(&fifo).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
