use std::path::Path;
use std::time::{Duration, Instant};

use std::str::FromStr;

use syntect::highlighting::{Color, HighlightIterator, HighlightState, Highlighter, ScopeSelectors, StyleModifier, Theme, ThemeItem};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

const BUDGET: Duration = Duration::from_millis(12);
const WINDOW_LEAD: usize = 300;

const LONG_LINE: usize = 4000;

type Span = (usize, usize, u32);

pub(crate) struct Highlight {
    set: SyntaxSet,
    theme: Theme,
    syntax: usize,
    label: Option<&'static str>,
    states: Vec<(ParseState, HighlightState)>,
    spans: Vec<Vec<Span>>,
    window: Option<(usize, Vec<Vec<Span>>)>,
}

impl Highlight {
    pub(crate) fn new() -> Highlight {
        let set = two_face::syntax::extra_newlines();
        let theme = category_theme();
        let syntax = index_of(&set, set.find_syntax_plain_text());
        let mut h = Highlight { set, theme, syntax, label: None, states: Vec::new(), spans: Vec::new(), window: None };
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
        let syn = &self.set.syntaxes()[self.syntax];
        let hl = Highlighter::new(&self.theme);
        self.states = vec![(ParseState::new(syn), HighlightState::new(&hl, ScopeStack::new()))];
        self.spans.clear();
        self.window = None;
    }

    pub(crate) fn invalidate(&mut self, line: usize) {
        self.spans.truncate(line);
        self.states.truncate(line + 1);
        if self.window.as_ref().is_some_and(|(start, w)| line < start + w.len()) {
            self.window = None;
        }
    }

    pub(crate) fn spans_for(&self, line: usize) -> &[Span] {
        if let Some(v) = self.spans.get(line) {
            return v;
        }
        match &self.window {
            Some((start, w)) if line >= *start => w.get(line - start).map_or(&[], |v| &v[..]),
            _ => &[],
        }
    }

    pub(crate) fn ensure(&mut self, lines: &[String], top: usize, bottom: usize) -> bool {
        let bottom = bottom.min(lines.len().saturating_sub(1));
        let started = Instant::now();
        let hl = Highlighter::new(&self.theme);
        while self.spans.len() <= bottom && started.elapsed() < BUDGET {
            let i = self.spans.len();
            let (mut ps, mut hs) = self.states[i].clone();
            let spans = line_spans(&self.set, &hl, &lines[i], &mut ps, &mut hs);
            self.spans.push(spans);
            self.states.push((ps, hs));
        }
        if self.spans.len() > bottom {
            self.window = None;
            return false;
        }
        let covered = self.window.as_ref().is_some_and(|(start, w)| *start <= top.max(self.spans.len()) && start + w.len() > bottom);
        if !covered {
            let start = top.saturating_sub(WINDOW_LEAD).max(self.spans.len());
            let syn = &self.set.syntaxes()[self.syntax];
            let (mut ps, mut hs) = (ParseState::new(syn), HighlightState::new(&hl, ScopeStack::new()));
            let w = (start..=bottom).map(|i| line_spans(&self.set, &hl, &lines[i], &mut ps, &mut hs)).collect();
            self.window = Some((start, w));
        }
        true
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
