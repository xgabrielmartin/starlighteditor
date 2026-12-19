use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::Action;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shift {
    Any,
    Held,
}

#[derive(Clone, Copy)]
enum Key {
    Ctrl(char, Shift),
    F(u8, Shift),
    InEditor,
}

struct Binding {
    key: Key,
    action: Action,
    hint: Option<&'static str>,
}

const fn bind(key: Key, action: Action, hint: Option<&'static str>) -> Binding {
    Binding { key, action, hint }
}

static BINDINGS: &[Binding] = &[
    bind(Key::Ctrl('n', Shift::Held), Action::New, Some("Ctrl+Shift+N")),
    bind(Key::Ctrl('n', Shift::Any), Action::PageDown, None),
    bind(Key::Ctrl('b', Shift::Any), Action::PageUp, None),
    bind(Key::Ctrl('r', Shift::Any), Action::Redo, Some("Ctrl+R")),
    bind(Key::Ctrl('y', Shift::Any), Action::Redo, None),
    bind(Key::Ctrl('k', Shift::Any), Action::CutLine, Some("Ctrl+K")),
    bind(Key::Ctrl('u', Shift::Any), Action::Uncut, Some("Ctrl+U")),
    bind(Key::Ctrl('o', Shift::Any), Action::Open, Some("Ctrl+O")),
    bind(Key::Ctrl('s', Shift::Held), Action::SaveAs, None),
    bind(Key::Ctrl('s', Shift::Any), Action::Save, Some("Ctrl+S")),
    bind(Key::Ctrl('q', Shift::Any), Action::Quit, Some("Ctrl+Q")),
    bind(Key::Ctrl('z', Shift::Held), Action::Redo, None),
    bind(Key::Ctrl('z', Shift::Any), Action::Undo, Some("Ctrl+Z")),
    bind(Key::Ctrl('x', Shift::Any), Action::Cut, Some("Ctrl+X")),
    bind(Key::Ctrl('c', Shift::Any), Action::Copy, Some("Ctrl+C")),
    bind(Key::Ctrl('v', Shift::Any), Action::Paste, Some("Ctrl+V")),
    bind(Key::Ctrl('a', Shift::Any), Action::SelectAll, Some("Ctrl+A")),
    bind(Key::Ctrl('f', Shift::Any), Action::Find, Some("Ctrl+F")),
    bind(Key::Ctrl('g', Shift::Any), Action::GotoLine, Some("Ctrl+G")),
    bind(Key::Ctrl('h', Shift::Any), Action::Replace, Some("Ctrl+H")),
    bind(Key::Ctrl('t', Shift::Any), Action::ChooseTheme, Some("Ctrl+T")),
    bind(Key::Ctrl('l', Shift::Any), Action::Repaint, None),
    bind(Key::F(1, Shift::Any), Action::Help, None),
    bind(Key::F(3, Shift::Held), Action::FindPrev, Some("Shift+F3")),
    bind(Key::F(3, Shift::Any), Action::FindNext, Some("F3")),
    bind(Key::F(4, Shift::Any), Action::ToggleNav, Some("F4")),
    bind(Key::F(5, Shift::Any), Action::CycleBackground, Some("F5")),
    bind(Key::F(6, Shift::Any), Action::Fainter, Some("F6")),
    bind(Key::F(7, Shift::Any), Action::Brighter, Some("F7")),
    bind(Key::F(8, Shift::Any), Action::Slower, Some("F8")),
    bind(Key::F(9, Shift::Any), Action::Faster, Some("F9")),
    bind(Key::F(10, Shift::Any), Action::BlinkSlower, Some("F10")),
    bind(Key::F(11, Shift::Any), Action::BlinkFaster, Some("F11")),
    bind(Key::F(12, Shift::Any), Action::SaveAs, Some("F12")),
    bind(Key::InEditor, Action::Indent, Some("Tab")),
    bind(Key::InEditor, Action::Outdent, Some("Shift+Tab")),
];

pub(crate) fn shortcut(k: &KeyEvent) -> Option<Action> {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let shift = k.modifiers.contains(KeyModifiers::SHIFT);
    let matches = |want: Shift| want == Shift::Any || shift;
    if ctrl {
        let KeyCode::Char(c) = k.code else { return None };
        let c = c.to_ascii_lowercase();
        return BINDINGS.iter().find(|b| matches!(b.key, Key::Ctrl(bc, s) if bc == c && matches(s))).map(|b| b.action.clone());
    }
    let KeyCode::F(n) = k.code else { return None };
    BINDINGS.iter().find(|b| matches!(b.key, Key::F(bn, s) if bn == n && matches(s))).map(|b| b.action.clone())
}

pub(crate) fn hint(action: &Action) -> &'static str {
    BINDINGS.iter().find(|b| b.hint.is_some() && b.action == *action).and_then(|b| b.hint).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_name_their_keys() {
        for b in BINDINGS {
            let Some(hint) = b.hint else { continue };
            let expected = match b.key {
                Key::Ctrl(c, Shift::Held) => format!("Ctrl+Shift+{}", c.to_ascii_uppercase()),
                Key::Ctrl(c, Shift::Any) => format!("Ctrl+{}", c.to_ascii_uppercase()),
                Key::F(n, Shift::Held) => format!("Shift+F{n}"),
                Key::F(n, Shift::Any) => format!("F{n}"),
                Key::InEditor => hint.to_string(),
            };
            assert_eq!(hint, expected);
        }
    }
}
