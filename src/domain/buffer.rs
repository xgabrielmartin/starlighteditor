use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use crate::domain::text::{byte_at, char_len, col_at_display, display_col, next_boundary, prev_boundary, snap, width_of, TAB};
const UNDO_LIMIT: usize = 400;
const GROUP_GAP: Duration = Duration::from_millis(900);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) struct Pos {
    pub(crate) line: usize,
    pub(crate) col: usize,
}

impl Pos {
    pub(crate) fn new(line: usize, col: usize) -> Pos {
        Pos { line, col }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    None,
    Insert,
    Delete,
    Other,
}

struct Patch {
    at: usize,
    old: Vec<String>,
    len: usize,
}

struct Step {
    patches: Vec<Patch>,
    cursor: Pos,
    anchor: Option<Pos>,
    dirty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub(crate) modified: Option<SystemTime>,
    pub(crate) len: u64,
}

pub(crate) struct Doc {
    pub(crate) lines: Vec<String>,
    pub(crate) path: Option<PathBuf>,
    pub(crate) on_disk: Option<Stamp>,
    pub(crate) dirty: bool,
    pub(crate) cursor: Pos,
    pub(crate) anchor: Option<Pos>,
    pub(crate) want_col: Option<usize>,
    crlf: bool,
    trailing_newline: bool,
    bare_newline: bool,
    widths: Vec<Option<usize>>,
    pub(crate) first_changed: usize,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    last_kind: EditKind,
    last_edit: Instant,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Doc {
    pub(crate) fn empty() -> Doc {
        Doc {
            lines: vec![String::new()],
            path: None,
            on_disk: None,
            dirty: false,
            cursor: Pos::default(),
            anchor: None,
            want_col: None,
            crlf: false,
            trailing_newline: true,
            bare_newline: false,
            widths: Vec::new(),
            first_changed: 0,
            undo: VecDeque::new(),
            redo: Vec::new(),
            last_kind: EditKind::None,
            last_edit: Instant::now(),
        }
    }


    pub(crate) fn needs_save(&self, on_disk: bool) -> bool {
        let empty = self.lines.len() == 1 && self.lines[0].is_empty();
        self.dirty && !(empty && !on_disk)
    }

    pub(crate) fn file_name(&self) -> Option<String> {
        self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned())
    }

    pub(crate) fn from_text(text: &str) -> Doc {
        let mut doc = Doc::empty();
        let breaks = text.matches('\n').count();
        doc.crlf = breaks > 0 && text.matches("\r\n").count() == breaks;
        doc.bare_newline = text == "\n" || text == "\r\n";
        doc.trailing_newline = text.is_empty() || text.ends_with('\n');
        let text = if doc.crlf { text.replace("\r\n", "\n") } else { text.to_string() };
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        if doc.trailing_newline && lines.len() > 1 {
            lines.pop();
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        doc.lines = lines;
        doc
    }

    pub(crate) fn to_text(&self) -> String {
        let nl = if self.crlf { "\r\n" } else { "\n" };
        let mut out = self.lines.join(nl);
        let blank = self.lines.len() == 1 && self.lines[0].is_empty();
        if self.trailing_newline && (!blank || self.bare_newline) {
            out.push_str(nl);
        }
        out
    }

    pub(crate) fn mark_saved(&mut self) {
        self.dirty = false;
        for s in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            s.dirty = true;
        }
        self.break_group();
    }

    pub(crate) fn line_len(&self, line: usize) -> usize {
        self.lines.get(line).map_or(0, |l| char_len(l))
    }

    pub(crate) fn clamp(&self, p: Pos) -> Pos {
        let line = p.line.min(self.lines.len() - 1);
        Pos { line, col: p.col.min(self.line_len(line)) }
    }

    pub(crate) fn selection(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor?;
        if a == self.cursor {
            return None;
        }
        Some(if a < self.cursor { (a, self.cursor) } else { (self.cursor, a) })
    }

    fn text_between(&self, a: Pos, b: Pos) -> String {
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

    pub(crate) fn selected_text(&self) -> Option<String> {
        self.selection().map(|(a, b)| self.text_between(a, b))
    }

    pub(crate) fn select_all(&mut self) {
        self.anchor = Some(Pos::new(0, 0));
        let last = self.lines.len() - 1;
        self.cursor = Pos::new(last, self.line_len(last));
        self.break_group();
    }

    fn prepare_move(&mut self, extend: bool) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else {
            self.anchor = None;
        }
        self.break_group();
    }

    pub(crate) fn word_at(&self, p: Pos) -> (Pos, Pos) {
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

    fn step(&self) -> Step {
        Step { patches: Vec::new(), cursor: self.cursor, anchor: self.anchor, dirty: self.dirty }
    }

    fn touch(&mut self, at: usize, before: usize, after: usize) {
        self.mark_changed(at);
        if self.widths.len() == self.lines.len() {
            self.widths.splice(at..at + before, std::iter::repeat_n(None, after));
        }
        let Some(step) = self.undo.back_mut() else { return };
        if let Some(p) = step.patches.last_mut() {
            if p.at <= at && at + before <= p.at + p.len {
                p.len = p.len - before + after;
                return;
            }
        }
        step.patches.push(Patch { at, old: self.lines[at..at + before].to_vec(), len: after });
    }

    pub(crate) fn widest(&mut self) -> usize {
        if self.widths.len() != self.lines.len() {
            self.widths = vec![None; self.lines.len()];
        }
        self.widths.iter_mut().zip(&self.lines).map(|(w, l)| *w.get_or_insert_with(|| width_of(l))).max().unwrap_or(0)
    }

    pub(crate) fn break_group(&mut self) {
        self.last_kind = EditKind::None;
    }

    fn begin(&mut self, kind: EditKind) {
        let now = Instant::now();
        if kind != self.last_kind || kind == EditKind::Other || now.duration_since(self.last_edit) > GROUP_GAP {
            self.undo.push_back(self.step());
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

    fn restore(&mut self, s: Step) -> Step {
        let mut back = self.step();
        for Patch { at, old, len } in s.patches.into_iter().rev() {
            self.mark_changed(at);
            if self.widths.len() == self.lines.len() {
                self.widths.splice(at..at + len, std::iter::repeat_n(None, old.len()));
            }
            let restored = old.len();
            let old = self.lines.splice(at..at + len, old).collect();
            back.patches.push(Patch { at, old, len: restored });
        }
        self.cursor = s.cursor;
        self.anchor = s.anchor;
        self.dirty = s.dirty;
        self.want_col = None;
        self.break_group();
        back
    }

    pub(crate) fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop_back() else { return false };
        let back = self.restore(s);
        self.redo.push(back);
        true
    }

    pub(crate) fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        let back = self.restore(s);
        self.undo.push_back(back);
        true
    }

    fn remove_range(&mut self, a: Pos, b: Pos) {
        self.touch(a.line, b.line - a.line + 1, 1);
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
        self.touch(at.line, 1, 1 + text.matches('\n').count());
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

    pub(crate) fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let kind = if text.chars().count() == 1 && text != "\n" && self.selection().is_none() { EditKind::Insert } else { EditKind::Other };
        self.begin(kind);
        self.delete_selection_raw();
        self.insert_raw(&text);
    }

    pub(crate) fn newline(&mut self) {
        self.begin(EditKind::Other);
        self.delete_selection_raw();
        self.insert_raw("\n");
    }

    pub(crate) fn delete_selection(&mut self) -> bool {
        if self.selection().is_none() {
            return false;
        }
        self.begin(EditKind::Other);
        self.delete_selection_raw()
    }

    pub(crate) fn backspace(&mut self, word: bool) {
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

    pub(crate) fn delete_forward(&mut self, word: bool) {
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

    pub(crate) fn indent_lines(&mut self, out: bool) {
        let (a, b) = self.selection().unwrap_or((self.cursor, self.cursor));
        let last = if b.col == 0 && b.line > a.line { b.line - 1 } else { b.line };
        self.begin(EditKind::Other);
        self.touch(a.line, last + 1 - a.line, last + 1 - a.line);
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

    pub(crate) fn set_lines(&mut self, changed: Vec<(usize, String)>) {
        if changed.is_empty() {
            return;
        }
        self.begin(EditKind::Other);
        for (i, l) in changed {
            self.touch(i, 1, 1);
            self.lines[i] = l;
        }
        self.anchor = None;
        self.cursor = self.clamp(self.cursor);
    }

    pub(crate) fn replace_range(&mut self, a: Pos, b: Pos, with: &str) {
        self.begin(EditKind::Other);
        self.remove_range(a, b);
        self.insert_raw(with);
    }

    pub(crate) fn left_of(&self, p: Pos) -> Pos {
        if p.col > 0 {
            Pos::new(p.line, prev_boundary(&self.lines[p.line], p.col))
        } else if p.line > 0 {
            Pos::new(p.line - 1, self.line_len(p.line - 1))
        } else {
            p
        }
    }

    pub(crate) fn right_of(&self, p: Pos) -> Pos {
        if p.col < self.line_len(p.line) {
            Pos::new(p.line, next_boundary(&self.lines[p.line], p.col))
        } else if p.line + 1 < self.lines.len() {
            Pos::new(p.line + 1, 0)
        } else {
            p
        }
    }

    pub(crate) fn word_left_of(&self, p: Pos) -> Pos {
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

    pub(crate) fn word_right_of(&self, p: Pos) -> Pos {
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

    pub(crate) fn move_to(&mut self, p: Pos, extend: bool) {
        self.prepare_move(extend);
        self.cursor = self.clamp(p);
        self.want_col = None;
    }

    pub(crate) fn move_vert(&mut self, delta: isize, extend: bool) {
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

    pub(crate) fn home(&mut self, extend: bool) {
        let line = &self.lines[self.cursor.line];
        let first = line.chars().take_while(|c| c.is_whitespace()).count();
        let col = if self.cursor.col == first { 0 } else { first };
        self.move_to(Pos::new(self.cursor.line, col), extend);
    }

    pub(crate) fn end(&mut self, extend: bool) {
        let l = self.cursor.line;
        self.move_to(Pos::new(l, self.line_len(l)), extend);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::text::{col_at_display, display_col, wrap_rows};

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
        assert!(d.needs_save(false));
        for _ in 0..4 {
            d.backspace(false);
        }
        assert!(d.dirty && !d.needs_save(false), "typed then deleted it all: quit cleanly");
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
    fn undo_and_redo_retrace_every_edit() {
        let mut d = doc("one\ntwo words\n\tthree\nfour");
        let mut seed = 7u64;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % n
        };
        let mut seen = vec![d.lines.clone()];
        for _ in 0..300 {
            let line = roll(d.lines.len());
            d.cursor = d.clamp(Pos::new(line, roll(12)));
            let line = roll(d.lines.len());
            d.anchor = (roll(3) == 0).then(|| d.clamp(Pos::new(line, roll(12))));
            d.break_group();
            match roll(8) {
                0 => d.newline(),
                1 => d.backspace(false),
                2 => d.delete_forward(true),
                3 => d.indent_lines(false),
                4 => d.indent_lines(true),
                5 => d.insert("a\nbb\nccc"),
                6 => d.set_lines(vec![(0, "x".into()), (d.lines.len() - 1, "y\tz".into())]),
                _ => {
                    d.anchor = None;
                    d.insert("q");
                    d.insert("r");
                }
            }
            if d.undo.len() == seen.len() {
                seen.push(d.lines.clone());
            }
            let widest = d.lines.iter().map(|l| display_col(l, char_len(l))).max().unwrap();
            assert_eq!(d.widest(), widest);
        }
        for want in seen.iter().rev().skip(1) {
            assert!(d.undo());
            assert_eq!(&d.lines, want);
        }
        assert!(!d.undo());
        for want in &seen[1..] {
            assert!(d.redo());
            assert_eq!(&d.lines, want);
        }
        assert!(!d.redo());
    }

    #[test]
    fn undo_keeps_only_the_lines_that_changed() {
        let mut d = doc(&"line\n".repeat(5000));
        for _ in 0..50 {
            d.newline();
        }
        let kept: usize = d.undo.iter().flat_map(|s| &s.patches).map(|p| p.old.len()).sum();
        assert_eq!(kept, 50);
    }

    #[test]
    fn line_endings_come_back_as_they_were() {
        for text in ["", "\n", "\r\n", "a", "a\n", "a\r\nb\r\n", "a\r\nb\nc\r\n", "a\nb\r\nc", "\n\n", "a\r\nb"] {
            assert_eq!(Doc::from_text(text).to_text(), text, "{text:?}");
        }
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
}
