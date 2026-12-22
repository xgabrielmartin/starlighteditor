use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;

static BOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) const HOLD: &str = "--hold-clipboard";
#[cfg(all(unix, not(target_os = "macos")))]
static COPIED: Mutex<Option<String>> = Mutex::new(None);

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn hand_over() {
    use std::os::unix::process::CommandExt;
    let Some(text) = COPIED.lock().ok().and_then(|mut c| c.take()) else { return };
    if with_board(|b| b.get_text().ok()).as_deref() != Some(text.as_str()) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let child = Command::new(exe).arg(HOLD).current_dir("/").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn();
    if let Some(mut stdin) = child.ok().and_then(|mut c| c.stdin.take()) {
        let _ = stdin.write_all(text.as_bytes());
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub(crate) fn hand_over() {}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn hold() -> anyhow::Result<()> {
    use arboard::SetExtLinux;
    let text = std::io::read_to_string(std::io::stdin())?;
    arboard::Clipboard::new()?.set().wait().text(text)?;
    Ok(())
}

fn with_board<T>(f: impl FnOnce(&mut arboard::Clipboard) -> Option<T>) -> Option<T> {
    let mut guard = BOARD.lock().ok()?;
    if guard.is_none() {
        *guard = arboard::Clipboard::new().ok();
    }
    f(guard.as_mut()?)
}

#[cfg(target_os = "windows")]
const COPY: &[&[&str]] = &[&["clip.exe"]];
#[cfg(target_os = "windows")]
const PASTE: &[&[&str]] = &[&["powershell.exe", "-NoProfile", "-Command", "Get-Clipboard -Raw"]];

#[cfg(target_os = "macos")]
const COPY: &[&[&str]] = &[&["pbcopy"]];
#[cfg(target_os = "macos")]
const PASTE: &[&[&str]] = &[&["pbpaste"]];

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const COPY: &[&[&str]] = &[&["wl-copy"], &["xclip", "-selection", "clipboard"], &["xsel", "--clipboard", "--input"]];
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const PASTE: &[&[&str]] = &[&["wl-paste", "--no-newline"], &["xclip", "-selection", "clipboard", "-o"], &["xsel", "--clipboard", "--output"]];

pub(crate) fn copy(text: &str) {
    if with_board(|b| b.set_text(text.to_string()).ok()).is_some() {
        #[cfg(all(unix, not(target_os = "macos")))]
        if let Ok(mut copied) = COPIED.lock() {
            *copied = Some(text.to_string());
        }
        return;
    }
    for cmd in COPY {
        let child = Command::new(cmd[0]).args(&cmd[1..]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        if let Ok(mut child) = child {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().is_ok_and(|s| s.success()) {
                return;
            }
        }
    }
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{}\x07", base64(text.as_bytes()));
    let _ = out.flush();
}

pub(crate) fn paste() -> Option<String> {
    if let Some(t) = with_board(|b| b.get_text().ok()) {
        return Some(t);
    }
    for cmd in PASTE {
        if let Ok(out) = Command::new(cmd[0]).args(&cmd[1..]).stderr(Stdio::null()).output() {
            if out.status.success() {
                let mut t = String::from_utf8_lossy(&out.stdout).into_owned();
                if cfg!(target_os = "windows") && t.ends_with("\r\n") {
                    t.truncate(t.len() - 2);
                }
                return Some(t);
            }
        }
    }
    None
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_known_values() {
        assert_eq!(super::base64(b"hi"), "aGk=");
        assert_eq!(super::base64(b"abc"), "YWJj");
        assert_eq!(super::base64(b"a"), "YQ==");
    }
}
