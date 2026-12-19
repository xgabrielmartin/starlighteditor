use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::{App, Mode, Target};
use crate::domain::input::Input;
use crate::store::themes;
use crate::i18n::t;
use crate::domain::theme::{self, parse_hex, Theme, CATEGORIES};

#[derive(Default)]
pub(crate) struct Picker {
    pub(crate) filter: Input,
    pub(crate) list: Vec<usize>,
    pub(crate) selected: usize,
    pub(crate) offset: usize,
    pub(crate) height: usize,
    pub(crate) original: Option<Theme>,
}

#[derive(Default)]
pub(crate) struct ThemeEditor {
    pub(crate) original: Option<Theme>,
    pub(crate) row: usize,
    pub(crate) hex: Option<Input>,
    pub(crate) naming: Option<Input>,
}

pub(crate) fn editor_rows() -> Vec<&'static str> {
    let mut v = vec!["Background", "Text", "Selection"];
    v.extend(CATEGORIES.iter().skip(1));
    v
}

pub(crate) fn row_color(t: &Theme, row: usize) -> u32 {
    match row {
        0 => t.bg,
        1 => t.fg,
        2 => t.selection(),
        n => t.syntax_color(n - 2),
    }
}

fn set_row(t: &mut Theme, row: usize, c: u32) {
    match row {
        0 => t.bg = c,
        1 => t.fg = c,
        2 => t.sel_bg = Some(c),
        n => t.syntax[n - 2] = Some(c),
    }
}

impl App {
    pub(crate) fn set_theme(&mut self, t: Theme) {
        self.theme = t;
        self.refresh_colors();
    }

    pub(crate) fn refresh_colors(&mut self) {
        self.colors = self.theme.colors();
        if self.see_through() {
            self.colors.bg = theme::TERMINAL_BG;
        }
        self.layer_key = None;
    }

    pub(crate) fn see_through(&self) -> bool {
        self.transparent
    }

    fn reload_themes(&mut self) {
        self.themes = themes::all();
    }

    pub(crate) fn open_picker(&mut self) {
        self.reload_themes();
        let current = self.themes.iter().position(|t| t.name == self.theme.name).unwrap_or(0);
        self.picker = Picker {
            filter: Input::default(),
            list: (0..self.themes.len()).collect(),
            selected: current,
            offset: current.saturating_sub(8),
            height: self.picker.height.max(1),
            original: Some(self.theme.clone()),
        };
        self.mode = Mode::ThemePicker;
    }

    fn picker_filter(&mut self) {
        let f = self.picker.filter.text.to_lowercase();
        let current = self.theme.name.clone();
        self.picker.list = (0..self.themes.len()).filter(|&i| self.themes[i].name.to_lowercase().contains(&f)).collect();
        let at = self.picker.list.iter().position(|&i| self.themes[i].name == current).unwrap_or(0);
        self.picker.offset = 0;
        self.picker_select(at);
    }

    fn picker_select(&mut self, row: usize) {
        let p = &mut self.picker;
        if p.list.is_empty() {
            return;
        }
        p.selected = row.min(p.list.len() - 1);
        let h = p.height.max(1);
        if p.selected < p.offset {
            p.offset = p.selected;
        } else if p.selected >= p.offset + h {
            p.offset = p.selected + 1 - h;
        }
        let t = self.themes[p.list[p.selected]].clone();
        self.set_theme(t);
    }

    pub(crate) fn picker_scroll(&mut self, by: isize) {
        let p = &mut self.picker;
        let max = p.list.len().saturating_sub(p.height);
        p.offset = (p.offset as isize + by).clamp(0, max as isize) as usize;
    }

    fn picker_finish(&mut self, keep: bool) {
        self.mode = Mode::Edit;
        let original = self.picker.original.take();
        if keep {
            self.save_settings();
            self.say(tf!("theme: {name}", name = self.theme.name));
        } else if let Some(t) = original {
            self.set_theme(t);
        }
    }

    pub(crate) fn picker_key(&mut self, k: KeyEvent) {
        let sel = self.picker.selected;
        let h = self.picker.height.max(1);
        match k.code {
            KeyCode::Esc => self.picker_finish(false),
            KeyCode::Enter => self.picker_finish(true),
            KeyCode::Up => self.picker_select(sel.saturating_sub(1)),
            KeyCode::Down => self.picker_select(sel + 1),
            KeyCode::PageUp => self.picker_select(sel.saturating_sub(h)),
            KeyCode::PageDown => self.picker_select(sel + h),
            KeyCode::Home if k.modifiers.contains(KeyModifiers::CONTROL) => self.picker_select(0),
            KeyCode::End if k.modifiers.contains(KeyModifiers::CONTROL) => self.picker_select(usize::MAX),
            _ => {
                if self.picker.filter.key(&k) {
                    self.picker_filter();
                }
            }
        }
    }

    pub(crate) fn picker_click(&mut self, target: Option<Target>, double: bool) {
        match target {
            Some(Target::ThemeRow(i)) => {
                self.picker_select(i);
                if double {
                    self.picker_finish(true);
                }
            }
            Some(Target::ThemeKeep) => self.picker_finish(true),
            Some(Target::Dialog | Target::ThemeList) => {}
            _ => self.picker_finish(false),
        }
    }

    pub(crate) fn open_editor(&mut self) {
        self.editor = ThemeEditor { original: Some(self.theme.clone()), row: 0, hex: None, naming: None };
        self.mode = Mode::ThemeEditor;
    }

    fn editor_set(&mut self, c: u32) {
        let mut t = self.theme.clone();
        set_row(&mut t, self.editor.row, c);
        self.set_theme(t);
    }

    fn editor_reset_row(&mut self) {
        let Some(o) = self.editor.original.clone() else { return };
        let mut t = self.theme.clone();
        match self.editor.row {
            0 => t.bg = o.bg,
            1 => t.fg = o.fg,
            2 => t.sel_bg = o.sel_bg,
            n => t.syntax[n - 2] = o.syntax[n - 2],
        }
        self.set_theme(t);
    }

    fn editor_cancel(&mut self) {
        self.mode = Mode::Edit;
        if let Some(t) = self.editor.original.take() {
            self.set_theme(t);
        }
    }

    fn editor_start_hex(&mut self) {
        let c = row_color(&self.theme, self.editor.row);
        let mut i = Input::default();
        i.set(&format!("#{c:06x}"));
        self.editor.hex = Some(i);
    }

    fn editor_apply_hex(&mut self) {
        let Some(i) = self.editor.hex.take() else { return };
        match parse_hex(&i.text) {
            Some(c) => self.editor_set(c),
            None => self.say(t("type a colour like #1e90ff")),
        }
    }

    fn editor_save(&mut self) {
        if !self.theme.custom {
            self.editor_start_naming();
            return;
        }
        match themes::save_custom(&self.theme) {
            Ok(()) => {
                self.mode = Mode::Edit;
                self.editor.original = None;
                self.reload_themes();
                self.save_settings();
                self.say(tf!("saved theme {name}", name = self.theme.name));
            }
            Err(e) => self.say(tf!("couldn't save the theme: {e}", e = e)),
        }
    }

    fn editor_start_naming(&mut self) {
        let mut i = Input::default();
        let base = if self.theme.custom { self.theme.name.clone() } else { tf!("{name} (mine)", name = self.theme.name) };
        i.set(&base);
        self.editor.naming = Some(i);
    }

    fn editor_save_new(&mut self) {
        let Some(i) = self.editor.naming.clone() else { return };
        let name = i.text.trim().to_string();
        if name.is_empty() {
            return;
        }
        if self.themes.iter().any(|t| t.name.eq_ignore_ascii_case(&name) && !(t.custom && t.name == self.theme.name)) && !self.theme.custom {
            self.say(tf!("there is already a theme called {name}", name = name));
            return;
        }
        let mut t = self.theme.clone();
        t.name.clone_from(&name);
        t.sel_bg = Some(t.selection());
        t.custom = true;
        match themes::save_custom(&t) {
            Ok(()) => {
                self.editor.naming = None;
                self.editor.original = None;
                self.mode = Mode::Edit;
                self.set_theme(t);
                self.reload_themes();
                self.save_settings();
                self.say(tf!("saved new theme {name}", name = name));
            }
            Err(e) => self.say(tf!("couldn't save the theme: {e}", e = e)),
        }
    }

    pub(crate) fn editor_key(&mut self, k: KeyEvent) {
        if let Some(mut i) = self.editor.naming.take() {
            match k.code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    self.editor.naming = Some(i);
                    self.editor_save_new();
                }
                _ => {
                    i.key(&k);
                    self.editor.naming = Some(i);
                }
            }
            return;
        }
        if let Some(mut i) = self.editor.hex.take() {
            match k.code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    self.editor.hex = Some(i);
                    self.editor_apply_hex();
                }
                KeyCode::Char(c) if !c.is_ascii_hexdigit() && c != '#' => self.editor.hex = Some(i),
                _ => {
                    i.key(&k);
                    if let Some(c) = parse_hex(&i.text).filter(|_| i.text.trim_start_matches('#').len() == 6) {
                        self.editor_set(c);
                    }
                    self.editor.hex = Some(i);
                }
            }
            return;
        }
        let rows = editor_rows().len();
        match k.code {
            KeyCode::Esc => self.editor_cancel(),
            KeyCode::Up => self.editor.row = (self.editor.row + rows - 1) % rows,
            KeyCode::Down | KeyCode::Tab => self.editor.row = (self.editor.row + 1) % rows,
            KeyCode::Enter => self.editor_start_hex(),
            KeyCode::Delete | KeyCode::Backspace => self.editor_reset_row(),
            KeyCode::Char('s') if k.modifiers.contains(KeyModifiers::CONTROL) => self.editor_save(),
            _ => {}
        }
    }

    pub(crate) fn editor_click(&mut self, target: Option<Target>) {
        if self.editor.naming.is_some() && target != Some(Target::EditorName) && target != Some(Target::EditorSaveNew) {
            self.editor.naming = None;
        }
        if self.editor.hex.is_some() && !matches!(target, Some(Target::EditorHex(_))) {
            self.editor_apply_hex();
        }
        match target {
            Some(Target::EditorRow(r)) => self.editor.row = r,
            Some(Target::EditorHex(r)) => {
                self.editor.row = r;
                self.editor_start_hex();
            }
            Some(Target::Swatch(c)) => self.editor_set(c),
            Some(Target::EditorReset) => self.editor_reset_row(),
            Some(Target::EditorSave) => self.editor_save(),
            Some(Target::EditorSaveNew) => {
                if self.editor.naming.is_some() {
                    self.editor_save_new();
                } else {
                    self.editor_start_naming();
                }
            }
            Some(Target::EditorCancel) => self.editor_cancel(),
            _ => {}
        }
    }

    pub(crate) fn rename_theme(&mut self, name: &str) {
        if !self.theme.custom || name == self.theme.name {
            return;
        }
        if self.themes.iter().any(|t| t.name.eq_ignore_ascii_case(name)) {
            self.say(tf!("there is already a theme called {name}", name = name));
            return;
        }
        let old = self.theme.name.clone();
        let mut t = self.theme.clone();
        t.name = name.to_string();
        match themes::save_custom(&t).and_then(|()| themes::delete_custom(&old)) {
            Ok(()) => {
                self.set_theme(t);
                self.reload_themes();
                self.save_settings();
                self.say(tf!("renamed {old} to {name}", old = old, name = name));
            }
            Err(e) => self.say(tf!("couldn't rename the theme: {e}", e = e)),
        }
    }

    pub(crate) fn delete_theme(&mut self) {
        self.mode = Mode::Edit;
        if !self.theme.custom {
            return;
        }
        let name = self.theme.name.clone();
        match themes::delete_custom(&name) {
            Ok(()) => {
                self.set_theme(Theme::default_theme());
                self.reload_themes();
                self.save_settings();
                self.say(tf!("deleted theme {name}", name = name));
            }
            Err(e) => self.say(tf!("couldn't delete the theme: {e}", e = e)),
        }
    }
}

