use crate::domain::text::{self, char_len};

#[derive(Default, Clone)]
pub(crate) struct Input {
    pub(crate) text: String,
    pub(crate) cur: usize,
    pub(crate) anchor: Option<usize>,
}

impl Input {
    pub(crate) fn set(&mut self, s: &str) {
        self.text = s.to_string();
        self.cur = char_len(s);
        self.anchor = None;
    }

    pub(crate) fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        (a != self.cur).then(|| (a.min(self.cur), a.max(self.cur)))
    }

    pub(crate) fn selected_text(&self) -> Option<String> {
        self.selection().map(|(a, b)| self.text.chars().skip(a).take(b - a).collect())
    }

    pub(crate) fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        let (ba, bb) = (text::byte_at(&self.text, a), text::byte_at(&self.text, b));
        self.text.replace_range(ba..bb, "");
        self.cur = a;
        self.anchor = None;
        true
    }

    pub(crate) fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cur = char_len(&self.text);
    }

    pub(crate) fn select_word(&mut self, at: usize) {
        let chars: Vec<char> = self.text.chars().collect();
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        let at = at.min(chars.len().saturating_sub(1));
        if chars.is_empty() {
            return;
        }
        let (mut s, mut e) = (at, at);
        if word(chars[at]) {
            while s > 0 && word(chars[s - 1]) {
                s -= 1;
            }
            while e < chars.len() && word(chars[e]) {
                e += 1;
            }
        } else {
            e = at + 1;
        }
        self.anchor = Some(s);
        self.cur = e;
    }

    pub(crate) fn insert(&mut self, s: &str) {
        self.delete_selection();
        let s: String = s.chars().filter(|c| !c.is_control()).collect();
        let b = text::byte_at(&self.text, self.cur);
        self.text.insert_str(b, &s);
        self.cur += char_len(&s);
    }

    pub(crate) fn move_to(&mut self, at: usize, extend: bool) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cur);
            }
        } else {
            self.anchor = None;
        }
        self.cur = at.min(char_len(&self.text));
    }
}
