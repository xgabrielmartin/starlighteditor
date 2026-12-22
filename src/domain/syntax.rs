use std::path::Path;
use std::time::{Duration, Instant};

use std::str::FromStr;

use syntect::highlighting::{Color, HighlightIterator, HighlightState, Highlighter, ScopeSelectors, StyleModifier, Theme, ThemeItem};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

const BUDGET: Duration = Duration::from_millis(12);
const WINDOW_LEAD: usize = 300;
const FAR: usize = 5000;
const DENSE: usize = 256;
const SPARSE: usize = 16;

const LONG_LINE: usize = 4000;

type Span = (usize, usize, u32);

pub(crate) struct Highlight {
    set: SyntaxSet,
    theme: Theme,
    syntax: usize,
    label: Option<&'static str>,
    run: Run,
    window: Option<Run>,
}

struct Run {
    start: usize,
    states: Vec<Option<Box<(ParseState, HighlightState)>>>,
    spans: Vec<Vec<Span>>,
}

impl Highlight {
    pub(crate) fn new() -> Highlight {
        let set = two_face::syntax::extra_newlines();
        let theme = category_theme();
        let syntax = index_of(&set, set.find_syntax_plain_text());
        let mut h = Highlight { set, theme, syntax, label: None, run: Run { start: 0, states: Vec::new(), spans: Vec::new() }, window: None };
        h.reset();
        h
    }

    pub(crate) fn name(&self) -> &str {
        self.label.unwrap_or(&self.set.syntaxes()[self.syntax].name)
    }

    pub(crate) fn detect(&mut self, path: Option<&Path>, first_line: &str) {
        let by_path = path.and_then(|p| {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            self.set.find_syntax_by_extension(ext).or_else(|| self.set.find_syntax_by_extension(name))
        });
        let zsh = path.is_some_and(is_zsh_path) || (by_path.is_none() && is_zsh_shebang(first_line));
        self.label = zsh.then_some("Zsh");
        let syn = if zsh { self.set.find_syntax_by_extension("sh") } else { by_path }
            .or_else(|| self.set.find_syntax_by_first_line(first_line))
            .unwrap_or_else(|| self.set.find_syntax_plain_text());
        self.syntax = index_of(&self.set, syn);
        self.reset();
    }

    pub(crate) fn reset(&mut self) {
        self.run = self.run_from(0);
        self.window = None;
    }

    fn run_from(&self, start: usize) -> Run {
        let hl = Highlighter::new(&self.theme);
        let first = (ParseState::new(&self.set.syntaxes()[self.syntax]), HighlightState::new(&hl, ScopeStack::new()));
        Run { start, states: vec![Some(Box::new(first))], spans: Vec::new() }
    }

    pub(crate) fn invalidate(&mut self, line: usize) {
        self.run.truncate(line);
        match &mut self.window {
            Some(w) if line >= w.start => w.truncate(line),
            w => *w = None,
        }
    }

    pub(crate) fn spans_for(&self, line: usize) -> &[Span] {
        let runs = [Some(&self.run), self.window.as_ref()];
        runs.into_iter().flatten().find_map(|r| r.spans.get(line.checked_sub(r.start)?)).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn ensure(&mut self, lines: &[String], top: usize, bottom: usize) -> bool {
        let bottom = bottom.min(lines.len().saturating_sub(1));
        if self.run.end() > bottom {
            self.window = None;
            return false;
        }
        let near = bottom - self.run.end() <= FAR;
        let hl = Highlighter::new(&self.theme);
        if near {
            self.run.extend(&self.set, &hl, lines, bottom, Some(Instant::now() + BUDGET));
            if self.run.end() > bottom {
                self.window = None;
                return false;
            }
        }
        let mut window = match self.window.take() {
            Some(w) if w.start <= top && top <= w.end() => w,
            _ => self.run_from(top.saturating_sub(WINDOW_LEAD)),
        };
        window.extend(&self.set, &hl, lines, bottom, None);
        self.window = Some(window);
        near
    }
}

impl Run {
    fn end(&self) -> usize {
        self.start + self.spans.len()
    }

    fn truncate(&mut self, line: usize) {
        let keep = line - self.start;
        self.spans.truncate(keep);
        self.states.truncate(keep + 1);
        while matches!(self.states.last(), Some(None)) {
            self.states.pop();
            self.spans.pop();
        }
    }

    fn extend(&mut self, set: &SyntaxSet, hl: &Highlighter, lines: &[String], bottom: usize, deadline: Option<Instant>) {
        while self.end() <= bottom && deadline.is_none_or(|d| Instant::now() < d) {
            let Some(Some(state)) = self.states.last() else { return };
            let mut state = state.clone();
            let (ps, hs) = &mut *state;
            self.spans.push(line_spans(set, hl, &lines[self.end()], ps, hs));
            self.states.push(Some(state));
            if let Some(old) = self.states.len().checked_sub(DENSE).filter(|i| i % SPARSE != 0) {
                self.states[old] = None;
            }
        }
    }
}

fn line_spans(set: &SyntaxSet, hl: &Highlighter, line: &str, ps: &mut ParseState, hs: &mut HighlightState) -> Vec<Span> {
    let mut spans = Vec::new();
    if line.len() > LONG_LINE {
        return spans;
    }
    let text = format!("{line}\n");
    if let Ok(ops) = ps.parse_line(&text, set) {
        let mut at = 0;
        for (style, piece) in HighlightIterator::new(hs, &ops, &text, hl) {
            let end = (at + piece.len()).min(line.len());
            if end > at {
                spans.push((at, end, u32::from(style.foreground.r)));
            }
            at += piece.len();
        }
    }
    spans
}

fn category_theme() -> Theme {
    let mut t = Theme::default();
    t.settings.foreground = Some(Color { r: 0, g: 0, b: 0, a: 255 });
    for (cat, sel) in crate::domain::theme::SCOPES.iter().enumerate().skip(1) {
        if let Ok(scope) = ScopeSelectors::from_str(sel) {
            t.scopes.push(ThemeItem { scope, style: StyleModifier { foreground: Some(Color { r: cat as u8, g: 0, b: 0, a: 255 }), background: None, font_style: None } });
        }
    }
    t
}

fn is_zsh_path(p: &Path) -> bool {
    const NAMES: [&str; 10] = [".zlogin", ".zlogout", ".zprofile", ".zshenv", ".zshrc", "zlogin", "zlogout", "zprofile", "zshenv", "zshrc"];
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    NAMES.contains(&name) || name.ends_with(".zsh") || name.ends_with(".zsh-theme")
}

fn is_zsh_shebang(first_line: &str) -> bool {
    let Some(rest) = first_line.strip_prefix("#!") else { return false };
    let mut words = rest.split_whitespace();
    let prog = |w: &str| w.rsplit('/').next().unwrap_or(w).to_string();
    match words.next().map(prog).as_deref() {
        Some("env") => words.find(|w| !w.starts_with('-')).is_some_and(|w| prog(w) == "zsh"),
        Some(p) => p == "zsh",
        None => false,
    }
}

fn index_of(set: &SyntaxSet, s: &SyntaxReference) -> usize {
    set.syntaxes().iter().position(|x| x.name == s.name).unwrap_or(0)
}

#[cfg(test)]
mod run_tests {
    use super::*;

    fn settled(lines: &[String], bottom: usize) -> Highlight {
        let mut h = Highlight::new();
        h.detect(Some(Path::new("a.rs")), "");
        while h.ensure(lines, bottom.saturating_sub(40), bottom) {}
        h
    }

    #[test]
    fn colours_after_an_edit_match_a_fresh_read() {
        let mut lines: Vec<String> = (0..600).map(|i| format!("let v{i} = \"text\"; // note {i}")).collect();
        let mut h = settled(&lines, 599);
        for (at, text) in [(590, "/* open"), (300, "*/ let a = 1;"), (37, "/* early"), (5, "\"unfinished")] {
            lines[at] = text.into();
            h.invalidate(at);
            while h.ensure(&lines, 559, 599) {}
            let fresh = settled(&lines, 599);
            for i in 0..600 {
                assert_eq!(h.spans_for(i), fresh.spans_for(i), "line {i} after editing {at}");
            }
        }
    }

    #[test]
    fn a_far_jump_colours_the_view_without_reading_everything_above() {
        let lines: Vec<String> = (0..FAR + 2000).map(|i| format!("let v{i} = 1;")).collect();
        let bottom = lines.len() - 1;
        let mut h = Highlight::new();
        h.detect(Some(Path::new("a.rs")), "");
        assert!(!h.ensure(&lines, bottom - 40, bottom));
        assert!(!h.spans_for(bottom).is_empty());
        assert!(h.run.spans.is_empty());
        h.invalidate(bottom - 3);
        assert!(!h.ensure(&lines, bottom - 40, bottom));
        assert!(!h.spans_for(bottom).is_empty());
    }
}

#[cfg(test)]
mod zsh_tests {
    use super::*;

    #[test]
    fn zsh_files_are_labelled_zsh_and_use_the_bash_grammar() {
        let mut h = Highlight::new();
        for name in [".zshrc", "/home/me/.zprofile", "zshenv", "prompt.zsh", "agnoster.zsh-theme"] {
            h.detect(Some(Path::new(name)), "");
            assert_eq!(h.name(), "Zsh", "{name}");
            assert_eq!(h.set.syntaxes()[h.syntax].name, "Bourne Again Shell (bash)");
        }
        for line in ["#!/bin/zsh", "#!/usr/bin/env zsh", "#!/usr/bin/env -S zsh -f"] {
            h.detect(Some(Path::new("script")), line);
            assert_eq!(h.name(), "Zsh", "{line}");
        }
        h.detect(Some(Path::new(".bashrc")), "");
        assert_eq!(h.name(), "Bourne Again Shell (bash)");
        h.detect(Some(Path::new("script")), "#!/bin/bash");
        assert_eq!(h.name(), "Bourne Again Shell (bash)");
    }
}
