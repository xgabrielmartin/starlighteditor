use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub const TAB: usize = 4;
const UNDO_LIMIT: usize = 400;
const GROUP_GAP: Duration = Duration::from_millis(900);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

impl Pos {
    pub fn new(line: usize, col: usize) -> Pos {
        Pos { line, col }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    None,
    Insert,
    Delete,
    Other,
}

#[derive(Clone)]
struct Snap {
    lines: Vec<String>,
    cursor: Pos,
    anchor: Option<Pos>,
    dirty: bool,
}

pub struct Doc {
    pub lines: Vec<String>,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub cursor: Pos,
    pub anchor: Option<Pos>,
    pub want_col: Option<usize>,
    pub crlf: bool,
    pub trailing_newline: bool,
    pub first_changed: usize,
    undo: VecDeque<Snap>,
    redo: Vec<Snap>,
    last_kind: EditKind,
    last_edit: Instant,
}

pub fn byte_at(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map_or(s.len(), |(b, _)| b)
}

pub fn char_len(s: &str) -> usize {
    s.chars().count()
}

pub fn char_width(c: char) -> usize {
    if c == '\t' {
        return 1;
    }
    if (c as u32) < 0x20 || c == '\u{7f}' {
        return 1;
    }
    c.width().unwrap_or(1)
}

pub fn clusters(s: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let mut col = 0;
    s.grapheme_indices(true).map(move |(b, g)| {
        let c = col;
        col += g.chars().count();
        (c, b, g)
    })
}

pub fn cluster_width(g: &str, at: usize) -> usize {
    match g.chars().next() {
        Some('\t') => TAB - at % TAB,
        Some(c) if c.is_control() => 1,
        Some(_) => g.width().clamp(1, 2),
        None => 0,
    }
}

pub fn prev_boundary(s: &str, col: usize) -> usize {
    clusters(s).map(|(c, _, _)| c).take_while(|&c| c < col).last().unwrap_or(0)
}

pub fn next_boundary(s: &str, col: usize) -> usize {
    clusters(s).map(|(c, _, g)| c + g.chars().count()).find(|&e| e > col).unwrap_or_else(|| char_len(s))
}

pub fn snap(s: &str, col: usize, forward: bool) -> usize {
    let mut last = 0;
    for (c, _, _) in clusters(s) {
        if c == col {
            return c;
        }
        if c > col {
            return if forward { c } else { last };
        }
        last = c;
    }
    let n = char_len(s);
    if col >= n || forward { n } else { last }
}

pub fn display_col(s: &str, col: usize) -> usize {
    let mut x = 0;
    for (c, _, g) in clusters(s) {
        if c >= col {
            break;
        }
        x += cluster_width(g, x);
    }
    x
}

pub fn col_at_display(s: &str, x: usize) -> usize {
    let mut at = 0;
    for (i, _, g) in clusters(s) {
        let w = cluster_width(g, at);
        if x < at + w {
            return if x - at > (w - 1) / 2 && w > 1 { i + g.chars().count() } else { i };
        }
        at += w;
    }
    char_len(s)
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
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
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

pub fn wrap_rows(line: &str, width: usize) -> Vec<(usize, usize, usize)> {
    let width = width.max(1);
    let mut rows = vec![(0, 0, 0)];
    let (mut row_d, mut d) = (0, 0);
    let mut brk = None;
    for (i, b, g) in clusters(line) {
        let w = cluster_width(g, d);
        if d + w - row_d > width && d > row_d {
            let at = brk.take().unwrap_or((i, d, b));
            rows.push(at);
            row_d = at.1;
            if d + w - row_d > width && d > row_d {
                rows.push((i, d, b));
                row_d = d;
            }
        }
        d += w;
        if g == " " || g == "\t" {
            brk = Some((i + 1, d, b + 1));
        }
    }
    rows
}

pub fn row_of(rows: &[(usize, usize, usize)], col: usize) -> usize {
    rows.iter().rposition(|r| r.0 <= col).unwrap_or(0)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Doc {
    pub fn empty() -> Doc {
        Doc {
            lines: vec![String::new()],
            path: None,
            dirty: false,
            cursor: Pos::default(),
            anchor: None,
            want_col: None,
            crlf: false,
            trailing_newline: true,
            first_changed: 0,
            undo: VecDeque::new(),
            redo: Vec::new(),
            last_kind: EditKind::None,
            last_edit: Instant::now(),
        }
    }

    pub fn open(path: &Path) -> std::io::Result<(Doc, bool)> {
        let mut doc = Doc::empty();
        doc.path = Some(path.to_path_buf());
        let Ok(meta) = std::fs::metadata(path) else { return Ok((doc, true)) };
        if !meta.is_file() && !meta.is_dir() {
            return Err(std::io::Error::other("not a regular file"));
        }
        let bytes = std::fs::read(path)?;
        let lossy = std::str::from_utf8(&bytes).is_err();
        let text = String::from_utf8_lossy(&bytes);
        doc.crlf = text.contains("\r\n");
        doc.trailing_newline = text.is_empty() || text.ends_with('\n');
        let text = if doc.crlf { text.replace("\r\n", "\n") } else { text.into_owned() };
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        if doc.trailing_newline && lines.len() > 1 {
            lines.pop();
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        doc.lines = lines;
        Ok((doc, !lossy))
    }

    pub fn save(&mut self) -> std::io::Result<()> {
        let path = self.path.clone().ok_or_else(|| std::io::Error::other("no file name"))?;
        let nl = if self.crlf { "\r\n" } else { "\n" };
        let mut out = self.lines.join(nl);
        if self.trailing_newline && !(self.lines.len() == 1 && self.lines[0].is_empty()) {
            out.push_str(nl);
        }
        write_safely(&path, out.as_bytes())?;
        self.dirty = false;
        for s in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            s.dirty = true;
        }
        self.break_group();
        Ok(())
    }

    pub fn needs_save(&self) -> bool {
        let empty = self.lines.len() == 1 && self.lines[0].is_empty();
        let on_disk = self.path.as_ref().is_some_and(|p| p.exists());
        self.dirty && !(empty && !on_disk)
    }

    pub fn name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| crate::i18n::t("untitled"), |n| n.to_string_lossy().into_owned())
    }

    pub fn line_len(&self, line: usize) -> usize {
        self.lines.get(line).map_or(0, |l| char_len(l))
    }

    pub fn clamp(&self, p: Pos) -> Pos {
        let line = p.line.min(self.lines.len() - 1);
        Pos { line, col: p.col.min(self.line_len(line)) }
    }

    pub fn selection(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor?;
        if a == self.cursor {
            return None;
        }
        Some(if a < self.cursor { (a, self.cursor) } else { (self.cursor, a) })
    }

    pub fn text_between(&self, a: Pos, b: Pos) -> String {
        if a.line == b.line {
            let l = &self.lines[a.line];
            return l[byte_at(l, a.col)..byte_at(l, b.col)].to_string();
        }
        let first = &self.lines[a.line];
        let mut out = first[byte_at(first, a.col)..].to_string();
        for l in &self.lines[a.line + 1..b.line] {
            out.push('\n');
            out.push_str(l);
        }
        out.push('\n');
        let last = &self.lines[b.line];
        out.push_str(&last[..byte_at(last, b.col)]);
        out
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|(a, b)| self.text_between(a, b))
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(Pos::new(0, 0));
        let last = self.lines.len() - 1;
        self.cursor = Pos::new(last, self.line_len(last));
        self.break_group();
    }

    pub fn prepare_move(&mut self, extend: bool) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else {
            self.anchor = None;
        }
        self.break_group();
    }

    pub fn word_at(&self, p: Pos) -> (Pos, Pos) {
        let chars: Vec<char> = self.lines[p.line].chars().collect();
        if chars.is_empty() {
            return (p, p);
        }
        let at = p.col.min(chars.len() - 1);
        let kind = |c: char| if is_word(c) { 0 } else if c.is_whitespace() { 1 } else { 2 };
        let k = kind(chars[at]);
        let mut s = at;
        while s > 0 && kind(chars[s - 1]) == k {
            s -= 1;
        }
        let mut e = at;
        while e < chars.len() && kind(chars[e]) == k {
            e += 1;
        }
        (Pos::new(p.line, s), Pos::new(p.line, e))
    }

    fn snap(&self) -> Snap {
        Snap { lines: self.lines.clone(), cursor: self.cursor, anchor: self.anchor, dirty: self.dirty }
    }

    pub fn break_group(&mut self) {
        self.last_kind = EditKind::None;
    }

    fn begin(&mut self, kind: EditKind) {
        let now = Instant::now();
        if kind != self.last_kind || kind == EditKind::Other || now.duration_since(self.last_edit) > GROUP_GAP {
            self.undo.push_back(self.snap());
            if self.undo.len() > UNDO_LIMIT {
                self.undo.pop_front();
            }
        }
        self.redo.clear();
        self.last_kind = kind;
        self.last_edit = now;
        self.dirty = true;
        self.want_col = None;
    }

    fn mark_changed(&mut self, line: usize) {
        self.first_changed = self.first_changed.min(line);
    }

    fn restore(&mut self, s: Snap) {
        let first = self.lines.iter().zip(&s.lines).position(|(a, b)| a != b).unwrap_or(self.lines.len().min(s.lines.len()));
        self.mark_changed(first);
        self.lines = s.lines;
        self.cursor = s.cursor;
        self.anchor = s.anchor;
        self.dirty = s.dirty;
        self.want_col = None;
        self.break_group();
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop_back() else { return false };
        let now = self.snap();
        self.redo.push(now);
        self.restore(s);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        let now = self.snap();
        self.undo.push_back(now);
        self.restore(s);
        true
    }

    fn remove_range(&mut self, a: Pos, b: Pos) {
        self.mark_changed(a.line);
        let tail = {
            let last = &self.lines[b.line];
            last[byte_at(last, b.col)..].to_string()
        };
        let first = &mut self.lines[a.line];
        first.truncate(byte_at(first, a.col));
        first.push_str(&tail);
        if b.line > a.line {
            self.lines.drain(a.line + 1..=b.line);
        }
        self.cursor = a;
        self.anchor = None;
    }

    fn delete_selection_raw(&mut self) -> bool {
        if let Some((a, b)) = self.selection() {
            self.remove_range(a, b);
            true
        } else {
            self.anchor = None;
            false
        }
    }

    fn insert_raw(&mut self, text: &str) {
        let at = self.cursor;
        self.mark_changed(at.line);
        let line = &mut self.lines[at.line];
        let split = byte_at(line, at.col);
        let tail = line.split_off(split);
        let mut parts = text.split('\n');
        let first = parts.next().unwrap_or("");
        self.lines[at.line].push_str(first);
        let rest: Vec<String> = parts.map(str::to_string).collect();
        let (row, col) = match rest.last() {
            Some(last) => (at.line + rest.len(), char_len(last)),
            None => (at.line, at.col + char_len(first)),
        };
        self.lines.splice(at.line + 1..at.line + 1, rest);
        self.lines[row].push_str(&tail);
        self.cursor = Pos::new(row, col);
    }

    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let kind = if text.chars().count() == 1 && text != "\n" && self.selection().is_none() { EditKind::Insert } else { EditKind::Other };
        self.begin(kind);
        self.delete_selection_raw();
        self.insert_raw(&text);
    }

    pub fn newline(&mut self) {
        self.begin(EditKind::Other);
        self.delete_selection_raw();
        self.insert_raw("\n");
    }

    pub fn delete_selection(&mut self) -> bool {
        if self.selection().is_none() {
            return false;
        }
        self.begin(EditKind::Other);
        self.delete_selection_raw()
    }

    pub fn backspace(&mut self, word: bool) {
        if self.selection().is_some() {
            self.delete_selection();
            return;
        }
        self.anchor = None;
        let c = self.cursor;
        if c.col == 0 && c.line == 0 {
            return;
        }
        let from = if c.col == 0 {
            Pos::new(c.line - 1, self.line_len(c.line - 1))
        } else if word {
            self.word_left_of(c)
        } else {
            let line = &self.lines[c.line];
            let before: String = line.chars().take(c.col).collect();
            if !before.is_empty() && before.chars().all(|ch| ch == ' ') {
                let n = (c.col - 1) % TAB + 1;
                Pos::new(c.line, c.col - n)
            } else {
                Pos::new(c.line, prev_boundary(line, c.col))
            }
        };
        self.begin(EditKind::Delete);
        self.remove_range(from, c);
    }

    pub fn delete_forward(&mut self, word: bool) {
        if self.selection().is_some() {
            self.delete_selection();
            return;
        }
        self.anchor = None;
        let c = self.cursor;
        let len = self.line_len(c.line);
        let to = if c.col >= len {
            if c.line + 1 >= self.lines.len() {
                return;
            }
            Pos::new(c.line + 1, 0)
        } else if word {
            self.word_right_of(c)
        } else {
            Pos::new(c.line, next_boundary(&self.lines[c.line], c.col))
        };
        self.begin(EditKind::Delete);
        self.remove_range(c, to);
    }

    pub fn indent_lines(&mut self, out: bool) {
        let (a, b) = self.selection().unwrap_or((self.cursor, self.cursor));
        let last = if b.col == 0 && b.line > a.line { b.line - 1 } else { b.line };
        self.begin(EditKind::Other);
        self.mark_changed(a.line);
        let pad = " ".repeat(TAB);
        let mut shift = vec![0isize; self.lines.len()];
        for (i, s) in shift.iter_mut().enumerate().take(last + 1).skip(a.line) {
            let line = &mut self.lines[i];
            if out {
                let n = if line.starts_with('\t') { 1 } else { line.chars().take(TAB).take_while(|c| *c == ' ').count() };
                line.drain(..n);
                *s = -(n as isize);
            } else if !line.is_empty() {
                line.insert_str(0, &pad);
                *s = TAB as isize;
            }
        }
        for p in std::iter::once(&mut self.cursor).chain(self.anchor.as_mut()) {
            p.col = (p.col as isize + shift[p.line]).max(0) as usize;
        }
    }

    pub fn set_lines(&mut self, changed: Vec<(usize, String)>) {
        let Some(&(first, _)) = changed.first() else { return };
        self.begin(EditKind::Other);
        self.mark_changed(first);
        for (i, l) in changed {
            self.lines[i] = l;
        }
        self.anchor = None;
        self.cursor = self.clamp(self.cursor);
    }

    pub fn replace_range(&mut self, a: Pos, b: Pos, with: &str) {
        self.begin(EditKind::Other);
        self.remove_range(a, b);
        self.insert_raw(with);
    }

    pub fn left_of(&self, p: Pos) -> Pos {
        if p.col > 0 {
            Pos::new(p.line, prev_boundary(&self.lines[p.line], p.col))
        } else if p.line > 0 {
            Pos::new(p.line - 1, self.line_len(p.line - 1))
        } else {
            p
        }
    }

    pub fn right_of(&self, p: Pos) -> Pos {
        if p.col < self.line_len(p.line) {
            Pos::new(p.line, next_boundary(&self.lines[p.line], p.col))
        } else if p.line + 1 < self.lines.len() {
            Pos::new(p.line + 1, 0)
        } else {
            p
        }
    }

    pub fn word_left_of(&self, p: Pos) -> Pos {
        if p.col == 0 {
            return self.left_of(p);
        }
        let chars: Vec<char> = self.lines[p.line].chars().collect();
        let mut i = p.col;
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        if i > 0 && is_word(chars[i - 1]) {
            while i > 0 && is_word(chars[i - 1]) {
                i -= 1;
            }
        } else if i > 0 {
            while i > 0 && !is_word(chars[i - 1]) && !chars[i - 1].is_whitespace() {
                i -= 1;
            }
        }
        Pos::new(p.line, snap(&self.lines[p.line], i, false))
    }

    pub fn word_right_of(&self, p: Pos) -> Pos {
        let chars: Vec<char> = self.lines[p.line].chars().collect();
        if p.col >= chars.len() {
            return self.right_of(p);
        }
        let mut i = p.col;
        if is_word(chars[i]) {
            while i < chars.len() && is_word(chars[i]) {
                i += 1;
            }
        } else if !chars[i].is_whitespace() {
            while i < chars.len() && !is_word(chars[i]) && !chars[i].is_whitespace() {
                i += 1;
            }
        }
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        Pos::new(p.line, snap(&self.lines[p.line], i, true))
    }

    pub fn move_to(&mut self, p: Pos, extend: bool) {
        self.prepare_move(extend);
        self.cursor = self.clamp(p);
        self.want_col = None;
    }

    pub fn move_vert(&mut self, delta: isize, extend: bool) {
        self.prepare_move(extend);
        let want = self.want_col.unwrap_or_else(|| display_col(&self.lines[self.cursor.line], self.cursor.col));
        let target = self.cursor.line as isize + delta;
        if target < 0 {
            self.cursor = Pos::new(0, 0);
        } else if target as usize >= self.lines.len() {
            let last = self.lines.len() - 1;
            self.cursor = Pos::new(last, self.line_len(last));
        } else {
            let line = target as usize;
            self.cursor = Pos::new(line, col_at_display(&self.lines[line], want).min(self.line_len(line)));
        }
        self.want_col = Some(want);
    }

    pub fn home(&mut self, extend: bool) {
        let line = &self.lines[self.cursor.line];
        let first = line.chars().take_while(|c| c.is_whitespace()).count();
        let col = if self.cursor.col == first { 0 } else { first };
        self.move_to(Pos::new(self.cursor.line, col), extend);
    }

    pub fn end(&mut self, extend: bool) {
        let l = self.cursor.line;
        self.move_to(Pos::new(l, self.line_len(l)), extend);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> Doc {
        let mut d = Doc::empty();
        d.lines = text.split('\n').map(String::from).collect();
        d
    }

    #[test]
    fn every_script_moves_by_whole_characters() {
        let line = "e\u{301}x\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}y中กำשלום";
        let mut d = doc(line);
        let stops: Vec<usize> = std::iter::successors(Some(0), |&c| (c < char_len(line)).then(|| d.right_of(Pos::new(0, c)).col)).collect();
        assert_eq!(&stops[..8], &[0, 2, 3, 8, 9, 10, 12, 13]);
        assert_eq!(display_col(line, 8), 1 + 1 + 2, "é is one cell, the family two");
        assert_eq!(display_col(line, 10), 4 + 1 + 2, "中 is two cells");
        assert_eq!(col_at_display(line, 3), 8, "a click on the emoji's right half lands after it");
        d.cursor = Pos::new(0, 8);
        d.backspace(false);
        assert_eq!(d.lines[0], "e\u{301}xy中กำשלום", "the whole family goes at once");
        d.cursor = Pos::new(0, 0);
        d.delete_forward(false);
        assert_eq!(d.lines[0], "xy中กำשלום", "the accent goes with its letter");
        assert_eq!(d.left_of(Pos::new(0, 5)).col, 3, "Thai vowel stays with its consonant");
    }

    #[test]
    fn empty_new_buffer_needs_no_save() {
        let mut d = Doc::empty();
        d.insert("oops");
        assert!(d.needs_save());
        for _ in 0..4 {
            d.backspace(false);
        }
        assert!(d.dirty && !d.needs_save(), "typed then deleted it all: quit cleanly");
    }

    #[test]
    fn insert_multiline_and_undo() {
        let mut d = doc("hello world");
        d.cursor = Pos::new(0, 5);
        d.insert(",\nbig");
        assert_eq!(d.lines, vec!["hello,", "big world"]);
        assert_eq!(d.cursor, Pos::new(1, 3));
        d.undo();
        assert_eq!(d.lines, vec!["hello world"]);
        d.redo();
        assert_eq!(d.lines, vec!["hello,", "big world"]);
    }

    #[test]
    fn typing_groups_into_one_undo() {
        let mut d = doc("");
        for c in "abc".chars() {
            d.insert(&c.to_string());
        }
        d.undo();
        assert_eq!(d.lines, vec![""]);
    }

    #[test]
    fn selection_delete_across_lines() {
        let mut d = doc("one\ntwo\nthree");
        d.anchor = Some(Pos::new(0, 1));
        d.cursor = Pos::new(2, 2);
        assert_eq!(d.selected_text().unwrap(), "ne\ntwo\nth");
        d.backspace(false);
        assert_eq!(d.lines, vec!["oree"]);
    }

    #[test]
    fn tabs_and_wide_chars_map_to_screen() {
        assert_eq!(display_col("\tab", 1), 4);
        assert_eq!(display_col("日本", 1), 2);
        assert_eq!(col_at_display("日本x", 4), 2);
    }

    #[test]
    fn soft_wrap_breaks_after_spaces_or_mid_word() {
        let starts = |l: &str, w| wrap_rows(l, w).iter().map(|r| r.0).collect::<Vec<_>>();
        assert_eq!(starts("one two three", 8), vec![0, 8]);
        assert_eq!(starts("abcdefghij", 4), vec![0, 4, 8]);
        assert_eq!(starts("short", 10), vec![0]);
        assert_eq!(wrap_rows("日本語", 4).iter().map(|r| (r.0, r.1, r.2)).collect::<Vec<_>>(), vec![(0, 0, 0), (2, 4, 6)]);
    }

    #[test]
    fn indent_and_outdent() {
        let mut d = doc("a\nb");
        d.anchor = Some(Pos::new(0, 0));
        d.cursor = Pos::new(1, 1);
        d.indent_lines(false);
        assert_eq!(d.lines, vec!["    a", "    b"]);
        d.indent_lines(true);
        assert_eq!(d.lines, vec!["a", "b"]);
    }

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
        let (mut d, _) = Doc::open(&link).unwrap();
        d.insert("new ");
        d.save().unwrap();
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
        assert!(Doc::open(&fifo).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
