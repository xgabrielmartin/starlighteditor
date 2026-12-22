use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(crate) const TAB: usize = 4;

pub(crate) fn byte_at(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map_or(s.len(), |(b, _)| b)
}

pub(crate) fn char_len(s: &str) -> usize {
    s.chars().count()
}

pub(crate) fn char_width(c: char) -> usize {
    if c == '\t' {
        return 1;
    }
    if (c as u32) < 0x20 || c == '\u{7f}' {
        return 1;
    }
    c.width().unwrap_or(1)
}

pub(crate) fn clusters(s: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let mut col = 0;
    s.grapheme_indices(true).map(move |(b, g)| {
        let c = col;
        col += g.chars().count();
        (c, b, g)
    })
}

pub(crate) fn cluster_width(g: &str, at: usize) -> usize {
    match g.chars().next() {
        Some('\t') => TAB - at % TAB,
        Some(c) if c.is_control() => 1,
        Some(_) => g.width().clamp(1, 2),
        None => 0,
    }
}

pub(crate) fn prev_boundary(s: &str, col: usize) -> usize {
    clusters(s).map(|(c, _, _)| c).take_while(|&c| c < col).last().unwrap_or(0)
}

pub(crate) fn next_boundary(s: &str, col: usize) -> usize {
    clusters(s).map(|(c, _, g)| c + g.chars().count()).find(|&e| e > col).unwrap_or_else(|| char_len(s))
}

pub(crate) fn snap(s: &str, col: usize, forward: bool) -> usize {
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

fn ascii_width(s: &str) -> usize {
    s.bytes().fold(0, |x, b| if b == b'\t' { x + TAB - x % TAB } else { x + 1 })
}

pub(crate) fn width_of(s: &str) -> usize {
    if s.is_ascii() { ascii_width(s) } else { display_col(s, usize::MAX) }
}

pub(crate) fn display_col_before(s: &str, from: (usize, usize), col: usize, limit: usize) -> Option<usize> {
    let (start, mut x) = from;
    for (c, _, g) in clusters(s) {
        if start + c >= col {
            break;
        }
        if x >= limit {
            return None;
        }
        x += cluster_width(g, x);
    }
    Some(x)
}

pub(crate) struct Needle {
    chars: Vec<char>,
    ascii: Option<Vec<u8>>,
    case: bool,
}

impl Needle {
    pub(crate) fn new(text: &str, case: bool) -> Needle {
        let chars: Vec<char> = text.chars().map(|c| fold(c, case)).collect();
        let ascii = chars.iter().map(|&c| c.is_ascii().then_some(c as u8)).collect();
        Needle { chars, ascii, case }
    }

    pub(crate) fn matches_in(&self, line: &str) -> Vec<(usize, usize)> {
        if self.chars.is_empty() {
            return Vec::new();
        }
        if line.is_ascii() {
            let Some(needle) = &self.ascii else { return Vec::new() };
            return if self.case { spans(line.as_bytes(), needle, |a, b| a == b) } else { spans(line.as_bytes(), needle, |a, b| a.to_ascii_lowercase() == *b) };
        }
        let hay: Vec<char> = line.chars().map(|c| fold(c, self.case)).collect();
        spans(&hay, &self.chars, |a, b| a == b)
    }
}

fn fold(c: char, case: bool) -> char {
    if case { c } else { c.to_lowercase().next().unwrap_or(c) }
}

fn spans<T>(hay: &[T], needle: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if needle.iter().zip(&hay[i..]).all(|(n, h)| same(h, n)) {
            out.push((i, i + needle.len()));
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

pub(crate) fn display_col(s: &str, col: usize) -> usize {
    if s.is_ascii() {
        return ascii_width(&s[..col.min(s.len())]);
    }
    let mut x = 0;
    for (c, _, g) in clusters(s) {
        if c >= col {
            break;
        }
        x += cluster_width(g, x);
    }
    x
}

pub(crate) fn col_at_display(s: &str, x: usize) -> usize {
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
pub(crate) fn wrap_rows(line: &str, width: usize) -> Vec<(usize, usize, usize)> {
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

pub(crate) fn row_of(rows: &[(usize, usize, usize)], col: usize) -> usize {
    rows.iter().rposition(|r| r.0 <= col).unwrap_or(0)
}
