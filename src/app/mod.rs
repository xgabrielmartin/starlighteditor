pub(crate) mod browser;
pub(crate) mod theme_ui;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use crate::domain::background::{self, Backdrop, Kind};
use crate::domain::buffer::{Doc, Pos};
use crate::domain::text::{self, char_len, col_at_display};
use crate::app::browser::{Browser, SortKey};
use crate::domain::syntax::Highlight;
use crate::domain::theme::{Colors, Theme};
pub use crate::app::theme_ui::{Picker, ThemeEditor};
use crate::platform::clipboard;
use crate::domain::settings::{CaretShape, FileView, Settings};
use crate::store::{document, listing, paths, places, settings_file, themes};
use crate::i18n::t;

pub const MENUS: &[&str] = &["File", "Edit", "View", "Theme", "Background", "About"];
pub const ABOUT_MENU: usize = 5;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const TYPING_QUIET: Duration = Duration::from_millis(1200);
const MESSAGE_FOR: Duration = Duration::from_secs(4);
const WHEEL_LINES: usize = 3;
const SETTLE: Duration = Duration::from_millis(120);

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    CutLine,
    ToggleNav,
    Repaint,
    Uncut,
    PageUp,
    PageDown,
    ChooseTheme,
    EditTheme,
    RenameTheme,
    DeleteTheme,
    New,
    Open,
    Save,
    SaveAs,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Indent,
    Outdent,
    Find,
    FindNext,
    FindPrev,
    Replace,
    GotoLine,
    ToggleLineNumbers,
    ToggleWrap,
    SetCaret(CaretShape),
    BlinkFaster,
    BlinkSlower,
    SetFileView(FileView),
    ToggleTransparent,
    Background(Kind),
    CycleBackground,
    Brighter,
    Fainter,
    Faster,
    Slower,
    Help,
}

impl Action {
    fn keeps_menu(&self) -> bool {
        matches!(self, Action::Brighter | Action::Fainter | Action::Faster | Action::Slower | Action::Background(_) | Action::BlinkFaster | Action::BlinkSlower)
    }
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    pub key: &'static str,
    pub action: Option<Action>,
    pub checked: Option<bool>,
    pub heading: bool,
    pub meter: Option<Meter>,
}

impl MenuItem {
    fn new(label: impl Into<String>, key: &'static str, action: Action) -> MenuItem {
        MenuItem { label: t(&label.into()), key, action: Some(action), checked: None, heading: false, meter: None }
    }
    fn check(label: impl Into<String>, key: &'static str, action: Action, on: bool) -> MenuItem {
        MenuItem { checked: Some(on), ..MenuItem::new(label, key, action) }
    }
    fn sep() -> MenuItem {
        MenuItem { label: String::new(), key: "", action: None, checked: None, heading: false, meter: None }
    }
    fn heading(label: &str) -> MenuItem {
        MenuItem { label: t(label), key: "", action: None, checked: None, heading: true, meter: None }
    }
    fn info(label: String) -> MenuItem {
        MenuItem { label, key: "", action: None, checked: None, heading: false, meter: None }
    }
    fn meter(label: &str, meter: Meter) -> MenuItem {
        MenuItem { label: t(label), key: "", action: None, checked: None, heading: false, meter: Some(meter) }
    }
    pub fn is_sep(&self) -> bool {
        self.action.is_none() && self.label.is_empty()
    }
}

pub struct OpenMenu {
    pub index: usize,
    pub items: Vec<MenuItem>,
    pub hover: Option<usize>,
    pub pressed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meter {
    Intensity,
    Speed,
    Blink,
}


const BLINK_HALF_MS: [u64; 10] = [1000, 850, 720, 620, 530, 460, 400, 340, 290, 250];
pub const DEFAULT_BLINK: u8 = 5;

pub const METER_LABEL: usize = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    MeterCell(Meter, u8),
    StatusLn,
    BrowserItem(usize, usize),
    BrowserCrumb(usize),
    BrowserUp,
    BrowserHeader(SortKey),
    BrowserView(FileView),
    BrowserHidden,
    BrowserOpen,
    BrowserCancel,
    BrowserBody,
    BrowserFilter,
    StatusHelp,
    StatusName,
    StatusCol,
    ThemeRow(usize),
    ThemeList,
    ThemeKeep,
    ThemeCancel,
    EditorRow(usize),
    EditorHex(usize),
    Swatch(u32),
    EditorSaveNew,
    EditorSave,
    EditorReset,
    EditorCancel,
    EditorName,
    Menu(usize),
    MenuItem(usize),
    MenuBox,
    Text,
    Gutter,
    Track,
    Thumb,
    Button(usize),
    BarToggle,
    BarPrev,
    BarNext,
    BarClose,
    BarInput,
    ReplaceInput,
    ReplaceOne,
    ReplaceAll,
    Dialog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptKind {
    SaveAs,
    Goto,
    RenameTheme,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Quit,
    New,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Edit,
    Find,
    Prompt(PromptKind),
    Confirm(After),
    Help,
    About,
    ThemePicker,
    ThemeEditor,
    ConfirmDelete,
    StatusEdit(bool),
    RenameFile,
    Browser,
}

#[derive(Default, Clone)]
pub struct Input {
    pub text: String,
    pub cur: usize,
    pub anchor: Option<usize>,
}

impl Input {
    pub fn set(&mut self, s: &str) {
        self.text = s.to_string();
        self.cur = char_len(s);
        self.anchor = None;
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        (a != self.cur).then(|| (a.min(self.cur), a.max(self.cur)))
    }

    fn selected_text(&self) -> Option<String> {
        self.selection().map(|(a, b)| self.text.chars().skip(a).take(b - a).collect())
    }

    fn delete_selection(&mut self) -> bool {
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

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cur = char_len(&self.text);
    }

    pub fn select_word(&mut self, at: usize) {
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

    pub fn insert(&mut self, s: &str) {
        self.delete_selection();
        let s: String = s.chars().filter(|c| !c.is_control()).collect();
        let b = text::byte_at(&self.text, self.cur);
        self.text.insert_str(b, &s);
        self.cur += char_len(&s);
    }

    pub fn move_to(&mut self, at: usize, extend: bool) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cur);
            }
        } else {
            self.anchor = None;
        }
        self.cur = at.min(char_len(&self.text));
    }

    pub fn key(&mut self, k: &KeyEvent) -> bool {
        let n = char_len(&self.text);
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        match k.code {
            KeyCode::Char(c) if ctrl => match c.to_ascii_lowercase() {
                'a' => self.select_all(),
                'c' => crate::platform::clipboard::copy(&self.selected_text().unwrap_or_else(|| self.text.clone())),
                'x' => {
                    let t = self.selected_text().unwrap_or_else(|| {
                        self.select_all();
                        self.text.clone()
                    });
                    crate::platform::clipboard::copy(&t);
                    return self.delete_selection();
                }
                'v' => {
                    if let Some(t) = crate::platform::clipboard::paste() {
                        self.insert(t.lines().next().unwrap_or(""));
                        return true;
                    }
                }
                'u' => {
                    self.set("");
                    return true;
                }
                _ => {}
            },
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::ALT) => {
                self.insert(&c.to_string());
                return true;
            }
            KeyCode::Backspace | KeyCode::Delete if self.selection().is_some() => return self.delete_selection(),
            KeyCode::Backspace if self.cur > 0 => {
                self.anchor = None;
                let from = text::prev_boundary(&self.text, self.cur);
                let (a, b) = (text::byte_at(&self.text, from), text::byte_at(&self.text, self.cur));
                self.text.replace_range(a..b, "");
                self.cur = from;
                return true;
            }
            KeyCode::Delete if self.cur < n => {
                self.anchor = None;
                let to = text::next_boundary(&self.text, self.cur);
                let (a, b) = (text::byte_at(&self.text, self.cur), text::byte_at(&self.text, to));
                self.text.replace_range(a..b, "");
                return true;
            }
            KeyCode::Left => match self.selection() {
                Some((a, _)) if !shift => self.move_to(a, false),
                _ => self.move_to(text::prev_boundary(&self.text, self.cur), shift),
            },
            KeyCode::Right => match self.selection() {
                Some((_, b)) if !shift => self.move_to(b, false),
                _ => self.move_to(text::next_boundary(&self.text, self.cur), shift),
            },
            KeyCode::Home => self.move_to(0, shift),
            KeyCode::End => self.move_to(n, shift),
            _ => {}
        }
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Select,
    Words(Pos, Pos),
    Lines(usize),
    Thumb(u16),
}

pub struct Layout {
    pub area: Rect,
    pub edit: Rect,
    pub gutter: u16,
    pub text: Rect,
    pub bar: Option<u16>,
    pub status: u16,
}

pub struct App {
    pub doc: Doc,
    pub hl: Highlight,
    pub browser: Option<Browser>,
    pub file_view: FileView,
    pub show_hidden: bool,
    pub theme: Theme,
    pub colors: Colors,
    pub theme_name: String,
    pub themes: Vec<Theme>,
    pub picker: Picker,
    pub editor: ThemeEditor,
    pub hl_pending: bool,
    pub caret: Option<(u16, u16)>,
    pub status_caret: Option<(u16, u16)>,
    pub repaint: bool,
    pub caret_shape: CaretShape,
    pub nav: bool,
    pub blink_speed: u8,
    pub caret_shape_dirty: bool,
    pub cursor_color_sent: Option<u32>,
    pub caret_painted: bool,
    last_input: Instant,
    caret_was_on: bool,
    last_scroll: Option<Instant>,
    pub name_box: Option<(u16, usize)>,
    name_drag: bool,
    pub backdrop: Backdrop,
    pub layer: Vec<background::Cell>,
    pub layer_key: Option<(u64, Kind, u8, u32, bool)>,
    pub transparent: bool,
    pub line_numbers: bool,
    pub soft_wrap: bool,
    pub pause_typing: bool,
    pub saved_settings: String,
    pub mode: Mode,
    pub menu: Option<OpenMenu>,
    pub input: Input,
    pub find: Input,
    pub replacing: bool,
    pub replace: Input,
    pub replace_focus: bool,
    pub find_case: bool,
    pub find_count: Option<usize>,
    find_origin: Pos,
    pub message: Option<(String, Instant)>,
    pub hits: Vec<(Rect, Target)>,
    pub hover: Option<Target>,
    drag: Option<Drag>,
    meter_drag: Option<(Meter, u16)>,
    mouse: (u16, u16),
    last_click: Option<(Instant, u16, u16, u8)>,
    pub scroll_y: usize,
    pub scroll_sub: usize,
    pub scroll_x: usize,
    pub widest: Option<usize>,
    pub follow: bool,
    pub center: bool,
    pub layout: Layout,
    pub last_typed: Option<Instant>,
    pub last_frame: Instant,
    pub quit: bool,
    pub clipboard: String,
    pub cut_buffer: String,
    cutting: bool,
    cut_append: bool,
    pub dialog_focus: usize,
    pub language: String,
}

impl App {
    pub fn new(path: Option<PathBuf>) -> App {
        let mut app = App {
            doc: Doc::empty(),
            hl: Highlight::new(),
            browser: None,
            file_view: FileView::List,
            show_hidden: false,
            theme: Theme::default_theme(),
            colors: Theme::default_theme().colors(),
            theme_name: String::new(),
            themes: Vec::new(),
            picker: Picker::default(),
            editor: ThemeEditor::default(),
            hl_pending: false,
            caret: None,
            status_caret: None,
            repaint: false,
            caret_shape: CaretShape::Line,
            nav: false,
            blink_speed: DEFAULT_BLINK,
            caret_shape_dirty: true,
            cursor_color_sent: None,
            caret_painted: false,
            last_input: Instant::now(),
            caret_was_on: true,
            last_scroll: None,
            name_box: None,
            name_drag: false,
            backdrop: Backdrop::new(),
            layer: Vec::new(),
            layer_key: None,
            transparent: false,
            line_numbers: true,
            soft_wrap: false,
            pause_typing: true,
            saved_settings: String::new(),
            mode: Mode::Edit,
            menu: None,
            input: Input::default(),
            find: Input::default(),
            replacing: false,
            replace: Input::default(),
            replace_focus: false,
            find_case: false,
            find_count: None,
            find_origin: Pos::default(),
            message: None,
            hits: Vec::new(),
            hover: None,
            drag: None,
            meter_drag: None,
            mouse: (0, 0),
            last_click: None,
            scroll_y: 0,
            scroll_sub: 0,
            scroll_x: 0,
            widest: None,
            follow: true,
            center: false,
            layout: Layout { area: Rect::default(), edit: Rect::default(), gutter: 0, text: Rect::default(), bar: None, status: 0 },
            last_typed: None,
            last_frame: Instant::now(),
            quit: false,
            clipboard: String::new(),
            cut_buffer: String::new(),
            cutting: false,
            cut_append: false,
            dialog_focus: 0,
            language: "auto".to_string(),
        };
        app.load_settings();
        themes::ensure_dir();
        app.themes = themes::all();
        if let Some(t) = app.themes.iter().find(|t| t.name == app.theme_name).cloned() {
            app.set_theme(t);
        }
        app.refresh_colors();
        if let Some(p) = path {
            app.load(&p);
        }
        app
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.message = Some((s.into(), Instant::now()));
    }

    pub fn message_text(&self) -> Option<&str> {
        self.message.as_ref().filter(|(_, at)| at.elapsed() < MESSAGE_FOR).map(|(m, _)| m.as_str())
    }

    fn animating(&self) -> bool {
        self.backdrop.animating()
    }

    fn blink(&self) -> u128 {
        u128::from(BLINK_HALF_MS[(self.blink_speed.clamp(1, 10) - 1) as usize])
    }

    pub fn caret_on(&self) -> bool {
        (self.last_input.elapsed().as_millis() / self.blink()).is_multiple_of(2)
    }

    pub fn poke_caret(&mut self) {
        self.last_input = Instant::now();
    }

    fn until_blink(&self) -> Duration {
        let b = self.blink();
        let into = self.last_input.elapsed().as_millis() % b;
        Duration::from_millis((b - into) as u64 + 1)
    }

    pub fn wait(&self) -> Duration {
        let mut wait = Duration::from_secs(5);
        if self.caret.is_some() {
            wait = wait.min(self.until_blink());
        }
        if self.hl_pending {
            return Duration::from_millis(1);
        }
        if self.animating() {
            wait = wait.min(background::FRAME.saturating_sub(self.last_frame.elapsed()));
        }
        if let Some(t) = self.last_typed.filter(|_| self.pause_typing && self.backdrop.animating()) {
            let left = TYPING_QUIET.saturating_sub(t.elapsed());
            if !left.is_zero() {
                wait = wait.min(left + Duration::from_millis(5));
            }
        }
        if let Some((_, at)) = &self.message {
            let left = MESSAGE_FOR.saturating_sub(at.elapsed());
            if !left.is_zero() {
                wait = wait.min(left + Duration::from_millis(5));
            }
        }
        if self.drag.is_some() && self.mouse_outside_text() {
            wait = wait.min(Duration::from_millis(40));
        }
        if let Some(t) = self.last_scroll {
            wait = wait.min(SETTLE.saturating_sub(t.elapsed()) + Duration::from_millis(2));
        }
        wait
    }

    pub fn tick(&mut self) -> bool {
        let mut redraw = self.hl_pending;
        let on = self.caret_on();
        if on != self.caret_was_on {
            self.caret_was_on = on;
            redraw |= self.caret.is_some();
        }
        let now = Instant::now();
        if self.last_scroll.is_some_and(|t| t.elapsed() >= SETTLE) {
            self.last_scroll = None;
            self.repaint = true;
            redraw = true;
        }
        let dt = now.duration_since(self.last_frame);
        if dt >= background::FRAME {
            if self.animating() {
                redraw |= self.backdrop.advance(dt.as_secs_f32());
            }
            self.last_frame = now;
        }
        if matches!(self.drag, Some(Drag::Select | Drag::Words(..) | Drag::Lines(_))) && self.mouse_outside_text() {
            let (x, y) = self.mouse;
            self.drag_to(x, y);
            redraw = true;
        }
        if self.message.as_ref().is_some_and(|(_, at)| at.elapsed() >= MESSAGE_FOR) {
            self.message = None;
            redraw = true;
        }
        if self.last_typed.is_some_and(|t| t.elapsed() >= TYPING_QUIET) {
            self.last_typed = None;
            redraw |= self.backdrop.animating();
        }
        redraw
    }

    fn mouse_outside_text(&self) -> bool {
        let t = self.layout.text;
        let (_, y) = self.mouse;
        y < t.y || y >= t.y + t.height
    }

    fn remember_place(&self) {
        if let Some(p) = self.doc.path.as_deref().filter(|p| p.is_file()) {
            places::remember(p, self.doc.cursor);
        }
    }

    pub(crate) fn load(&mut self, path: &Path) {
        match document::open(path) {
            Ok(document::Opened { doc, valid_utf8: clean }) => {
                self.remember_place();
                self.doc = doc;
                self.after_doc_change();
                if let Some(at) = places::recall(path) {
                    self.doc.cursor = self.doc.clamp(at);
                    self.center = true;
                }
                if !clean {
                    self.say(t("not valid UTF-8: odd bytes are shown as \u{FFFD} and will be saved that way"));
                }
            }
            Err(e) => self.say(tf!("couldn't open {name}: {e}", name = path.display(), e = e)),
        }
    }

    fn settings(&self, theme: String) -> Settings {
        Settings {
            background: self.backdrop.kind,
            levels: self.backdrop.levels,
            line_numbers: self.line_numbers,
            soft_wrap: self.soft_wrap,
            pause_while_typing: self.pause_typing,
            theme,
            transparent: self.transparent,
            file_view: self.file_view,
            show_hidden_files: self.show_hidden,
            cursor: self.caret_shape,
            cursor_blink: self.blink_speed,
            language: self.language.clone(),
        }
    }

    fn load_settings(&mut self) {
        let Some(text) = settings_file::read() else { return };
        let s = settings_file::parse(&text, self.settings(self.theme_name.clone()));
        self.backdrop.kind = s.background;
        self.backdrop.levels = s.levels;
        self.line_numbers = s.line_numbers;
        self.soft_wrap = s.soft_wrap;
        self.pause_typing = s.pause_while_typing;
        self.theme_name = s.theme;
        self.transparent = s.transparent;
        self.file_view = s.file_view;
        self.show_hidden = s.show_hidden_files;
        self.caret_shape = s.cursor;
        self.blink_speed = s.cursor_blink;
        self.language = s.language;
        self.saved_settings = text;
    }

    pub(crate) fn save_settings(&mut self) {
        let text = settings_file::render(&self.settings(self.theme.name.clone()));
        if text != self.saved_settings && settings_file::write(&text) {
            self.saved_settings = text;
        }
    }

    pub(crate) fn doc_name(&self) -> String {
        self.doc.file_name().unwrap_or_else(|| t("untitled"))
    }

    fn after_doc_change(&mut self) {
        self.widest = None;
        let first = self.doc.lines.first().cloned().unwrap_or_default();
        self.hl.detect(self.doc.path.as_deref(), &first);
        self.doc.first_changed = usize::MAX;
        self.scroll_y = 0;
        self.scroll_sub = 0;
        self.scroll_x = 0;
        self.follow = true;
    }

    fn save(&mut self) -> bool {
        if self.doc.path.is_none() {
            self.start_prompt(PromptKind::SaveAs);
            return false;
        }
        match document::save(&mut self.doc) {
            Ok(()) => {
                self.say(tf!("saved {name}", name = self.doc_name()));
                true
            }
            Err(e) => {
                self.say(tf!("couldn't save: {e}", e = e));
                false
            }
        }
    }

    pub(crate) fn start_prompt(&mut self, kind: PromptKind) {
        self.mode = Mode::Prompt(kind);
        let start = match kind {
            PromptKind::Goto | PromptKind::RenameTheme => String::new(),
            PromptKind::SaveAs => self.doc.path.as_ref().map_or_else(paths::cwd_prefix, |p| paths::contract(&p.to_string_lossy())),
        };
        self.input.set(&start);
    }

    fn submit_prompt(&mut self, kind: PromptKind) {
        let text = self.input.text.trim().to_string();
        self.mode = Mode::Edit;
        if text.is_empty() {
            return;
        }
        match kind {
            PromptKind::RenameTheme => self.rename_theme(&text),
            PromptKind::Goto => match text.parse::<usize>() {
                Ok(n) => {
                    let line = n.max(1) - 1;
                    self.doc.move_to(Pos::new(line, 0), false);
                    self.follow = true;
                    self.center_cursor();
                }
                Err(_) => self.say(t("type a line number")),
            },
            PromptKind::SaveAs => {
                let path = PathBuf::from(paths::expand(&text));
                if path.symlink_metadata().is_ok() {
                    self.say(tf!("{name} already exists", name = text));
                    self.mode = Mode::Prompt(PromptKind::SaveAs);
                    return;
                }
                self.doc.path = Some(path);
                if self.save() {
                    let first = self.doc.lines.first().cloned().unwrap_or_default();
                    self.hl.detect(self.doc.path.as_deref(), &first);
                    self.doc.first_changed = usize::MAX;
                }
            }
        }
    }

    fn complete_path(&mut self) {
        let typed = paths::expand(&self.input.text);
        let (dir, stem) = match typed.rfind(paths::is_sep) {
            Some(i) => (typed[..=i].to_string(), typed[i + 1..].to_string()),
            None => (String::new(), typed.clone()),
        };
        let Some(names) = listing::completions(if dir.is_empty() { "." } else { &dir }, &stem) else { return };
        let Some(first) = names.first() else { return };
        let mut common = first.name.clone();
        for n in &names[1..] {
            while !n.name.starts_with(&common) {
                common.pop();
            }
        }
        let mut done = if typed.contains(paths::is_sep) { format!("{dir}{common}") } else { common.clone() };
        if names.len() == 1 && names[0].is_dir {
            done.push(std::path::MAIN_SEPARATOR);
        }
        if names.len() > 1 && common == stem {
            let list: Vec<&str> = names.iter().take(8).map(|n| n.name.as_str()).collect();
            self.say(format!("{}{}", list.join("  "), if names.len() > 8 { "  …" } else { "" }));
        }
        self.input.set(&paths::contract(&done));
    }

    pub fn menu_items(&self, index: usize) -> Vec<MenuItem> {
        let b = &self.backdrop;
        match index {
            0 => vec![
                MenuItem::new("New", "Ctrl+Shift+N", Action::New),
                MenuItem::new("Open…", "Ctrl+O", Action::Open),
                MenuItem::sep(),
                MenuItem::new("Save", "Ctrl+S", Action::Save),
                MenuItem::new("Save As…", "F12", Action::SaveAs),
                MenuItem::sep(),
                MenuItem::new("Quit", "Ctrl+Q", Action::Quit),
            ],
            1 => vec![
                MenuItem::new("Undo", "Ctrl+Z", Action::Undo),
                MenuItem::new("Redo", "Ctrl+R", Action::Redo),
                MenuItem::sep(),
                MenuItem::new("Cut", "Ctrl+X", Action::Cut),
                MenuItem::new("Copy", "Ctrl+C", Action::Copy),
                MenuItem::new("Paste", "Ctrl+V", Action::Paste),
                MenuItem::new("Cut Line", "Ctrl+K", Action::CutLine),
                MenuItem::new("Uncut", "Ctrl+U", Action::Uncut),
                MenuItem::new("Select All", "Ctrl+A", Action::SelectAll),
                MenuItem::sep(),
                MenuItem::heading("[ Navigation ]"),
                MenuItem::check("WASD", "F4", Action::ToggleNav, self.nav),
                MenuItem::info(t("Esc to Exit")),
                MenuItem::sep(),
                MenuItem::new("Indent", "Tab", Action::Indent),
                MenuItem::new("Outdent", "Shift+Tab", Action::Outdent),
                MenuItem::sep(),
                MenuItem::new("Find…", "Ctrl+F", Action::Find),
                MenuItem::new("Find Next", "F3", Action::FindNext),
                MenuItem::new("Find Previous", "Shift+F3", Action::FindPrev),
                MenuItem::new("Replace…", "Ctrl+H", Action::Replace),
                MenuItem::new("Go to Line…", "Ctrl+G", Action::GotoLine),
            ],
            2 => vec![
                MenuItem::check("Line Numbers", "", Action::ToggleLineNumbers, self.line_numbers),
                MenuItem::check("Soft Wrap", "", Action::ToggleWrap, self.soft_wrap),
                MenuItem::check("Enable Opacity", "", Action::ToggleTransparent, self.transparent),
                MenuItem::sep(),
                MenuItem::heading("[ Cursor ]"),
                MenuItem::check("Line", "", Action::SetCaret(CaretShape::Line), self.caret_shape == CaretShape::Line),
                MenuItem::check("Block", "", Action::SetCaret(CaretShape::Block), self.caret_shape == CaretShape::Block),
                MenuItem::check("Underscore", "", Action::SetCaret(CaretShape::Underscore), self.caret_shape == CaretShape::Underscore),
                MenuItem::meter("Speed", Meter::Blink),
                MenuItem::new("Slower", "F10", Action::BlinkSlower),
                MenuItem::new("Faster", "F11", Action::BlinkFaster),
                MenuItem::sep(),
                MenuItem::heading("[ File View ]"),
                MenuItem::check("Icon View", "", Action::SetFileView(FileView::Icon), self.file_view == FileView::Icon),
                MenuItem::check("List View", "", Action::SetFileView(FileView::List), self.file_view == FileView::List),
                MenuItem::check("Column View", "", Action::SetFileView(FileView::Column), self.file_view == FileView::Column),
                MenuItem::sep(),
                MenuItem::new("Next Background", "F5", Action::CycleBackground),
                MenuItem::new("Brighter Background", "F7", Action::Brighter),
                MenuItem::new("Fainter Background", "F6", Action::Fainter),
            ],
            4 => [
                MenuItem::check("Off", "", Action::Background(Kind::Off), b.kind == Kind::Off),
            ]
            .into_iter()
            .chain(background::SKY_LABELS.iter().enumerate().map(|(i, label)| {
                let k = Kind::Galaxy(i as u8);
                MenuItem::check(*label, "", Action::Background(k), b.kind == k)
            }))
            .chain([
                MenuItem::new("Next Background", "F5", Action::CycleBackground),
                MenuItem::sep(),
                MenuItem::meter("Intensity", Meter::Intensity),
                MenuItem::new("Brighter", "F7", Action::Brighter),
                MenuItem::new("Fainter", "F6", Action::Fainter),
                MenuItem::sep(),
                MenuItem::meter("Speed", Meter::Speed),
                MenuItem::new("Faster", "F9", Action::Faster),
                MenuItem::new("Slower", "F8", Action::Slower),
            ])
            .collect(),
            3 => {
                let custom = self.theme.custom;
                let maybe = |label: &str, a: Action| MenuItem { action: custom.then_some(a), ..MenuItem::new(label, "", Action::ChooseTheme) };
                vec![
                    MenuItem::new("Choose Theme…", "Ctrl+T", Action::ChooseTheme),
                    MenuItem::new("Edit Theme Colors…", "", Action::EditTheme),
                    MenuItem::sep(),
                    maybe("Rename Theme…", Action::RenameTheme),
                    maybe("Delete Theme…", Action::DeleteTheme),
                    MenuItem::sep(),
                    MenuItem::info(format!("  {}", self.theme.name)),
                ]
            }
            _ => Vec::new(),
        }
    }

    pub fn open_menu(&mut self, index: usize, pressed: bool) {
        if index == ABOUT_MENU {
            self.menu = None;
            self.mode = Mode::About;
            return;
        }
        let items = self.menu_items(index);
        self.menu = Some(OpenMenu { index, items, hover: None, pressed });
    }

    fn refresh_menu(&mut self) {
        if let Some(m) = &self.menu {
            let (index, hover, pressed) = (m.index, m.hover, m.pressed);
            self.menu = Some(OpenMenu { index, items: self.menu_items(index), hover, pressed });
        }
    }

    fn menu_step(&mut self, down: bool) {
        let Some(m) = self.menu.as_mut() else { return };
        let n = m.items.len();
        if n == 0 {
            return;
        }
        let mut i = m.hover.unwrap_or(if down { n - 1 } else { 0 });
        for _ in 0..n {
            i = if down { (i + 1) % n } else { (i + n - 1) % n };
            if m.items[i].action.is_some() {
                m.hover = Some(i);
                return;
            }
        }
    }

    pub fn level(&self, m: Meter) -> u8 {
        match m {
            Meter::Intensity => self.backdrop.intensity(),
            Meter::Speed => self.backdrop.speed(),
            Meter::Blink => self.blink_speed,
        }
    }

    fn set_level(&mut self, m: Meter, v: u8) -> u8 {
        let v = v.clamp(1, background::LEVELS);
        if self.level(m) != v {
            match m {
                Meter::Intensity => self.backdrop.set_intensity(v),
                Meter::Speed => self.backdrop.set_speed(v),
                Meter::Blink => self.blink_speed = v,
            }
            self.refresh_menu();
        }
        v
    }

    fn step_level(&mut self, m: Meter, up: bool) -> u8 {
        let v = self.level(m);
        let v = self.set_level(m, if up { v + 1 } else { v.saturating_sub(1) });
        self.save_settings();
        v
    }

    fn run_menu_item(&mut self, i: usize) {
        let action = self.menu.as_ref().and_then(|m| m.items.get(i)).and_then(|it| it.action.clone());
        if let Some(a) = action {
            let keep = a.keeps_menu();
            if !keep {
                self.menu = None;
            }
            self.run(a);
            if keep {
                self.refresh_menu();
            }
        }
    }

    pub fn run(&mut self, a: Action) {
        match a {
            Action::New => self.guard(After::New),
            Action::Open => self.guard(After::Open),
            Action::Quit => self.guard(After::Quit),
            Action::Save => {
                self.save();
            }
            Action::SaveAs => self.start_prompt(PromptKind::SaveAs),
            Action::Undo => {
                if !self.doc.undo() {
                    self.say(t("nothing to undo"));
                }
                self.follow = true;
            }
            Action::Redo => {
                if !self.doc.redo() {
                    self.say(t("nothing to redo"));
                }
                self.follow = true;
            }
            Action::Cut => {
                let t = self.doc.selected_text().unwrap_or_else(|| self.whole_line());
                self.copy_out(&t);
                if self.doc.selection().is_some() {
                    self.doc.delete_selection();
                } else {
                    self.cut_line();
                }
                self.typed();
            }
            Action::Copy => {
                let text = self.doc.selected_text().unwrap_or_else(|| self.whole_line());
                self.copy_out(&text);
                self.say(t(if self.doc.selection().is_some() { "copied" } else { "copied the line" }));
            }
            Action::Paste => {
                let text = clipboard::paste().unwrap_or_else(|| self.clipboard.clone());
                if !text.is_empty() {
                    self.paste_text(&text);
                }
            }
            Action::SelectAll => self.doc.select_all(),
            Action::Indent => {
                self.doc.indent_lines(false);
                self.typed();
            }
            Action::Outdent => {
                self.doc.indent_lines(true);
                self.typed();
            }
            Action::Find => self.start_find(),
            Action::FindNext => self.find_step(true),
            Action::FindPrev => self.find_step(false),
            Action::Replace => self.start_replace(),
            Action::GotoLine => self.start_prompt(PromptKind::Goto),
            Action::ToggleLineNumbers => {
                self.line_numbers = !self.line_numbers;
                self.save_settings();
            }
            Action::ToggleWrap => {
                self.soft_wrap = !self.soft_wrap;
                self.scroll_x = 0;
                self.scroll_sub = 0;
                self.doc.want_col = None;
                self.follow = true;
                self.save_settings();
            }
            Action::ToggleTransparent => {
                self.transparent = !self.transparent;
                self.refresh_colors();
                self.save_settings();
            }
            Action::SetFileView(v) => {
                self.file_view = v;
                if let Some(b) = self.browser.as_mut() {
                    b.set_view(v);
                }
                self.save_settings();
            }
            Action::SetCaret(c) => {
                self.caret_shape = c;
                self.caret_shape_dirty = true;
                self.save_settings();
            }
            Action::BlinkFaster | Action::BlinkSlower => {
                self.step_level(Meter::Blink, a == Action::BlinkFaster);
            }
            Action::Background(k) => {
                self.backdrop.kind = k;
                self.say(tf!("background: {name}", name = t(k.name())));
                self.save_settings();
            }
            Action::CycleBackground => {
                let k = self.backdrop.kind.next();
                self.run(Action::Background(k));
            }
            Action::Brighter | Action::Fainter => {
                let v = self.step_level(Meter::Intensity, a == Action::Brighter);
                if self.backdrop.kind == Kind::Off {
                    self.say(tf!("intensity {v}/10 (background is off: F5 turns it on)", v = v));
                } else {
                    self.say(tf!("intensity {v}", v = meter(v)));
                }
            }
            Action::Faster | Action::Slower => {
                let v = self.step_level(Meter::Speed, a == Action::Faster);
                self.say(tf!("speed {v}", v = meter(v)));
            }
            Action::CutLine => self.cut_line_to_buffer(),
            Action::ToggleNav => self.set_nav(!self.nav),
            Action::Repaint => self.repaint = true,
            Action::Uncut => {
                if self.cut_buffer.is_empty() {
                    self.say(t("nothing cut yet (Ctrl+K cuts a line)"));
                } else {
                    let t = self.cut_buffer.clone();
                    self.doc.insert(&t);
                    self.doc.break_group();
                    self.typed();
                }
            }
            Action::PageUp | Action::PageDown => {
                let page = self.layout.text.height.max(2) as isize - 1;
                let d = if a == Action::PageUp { -page } else { page };
                self.vert(d, false);
                self.scroll_by(d);
                self.follow = true;
            }
            Action::ChooseTheme => self.open_picker(),
            Action::EditTheme => self.open_editor(),
            Action::RenameTheme => {
                self.mode = Mode::Prompt(PromptKind::RenameTheme);
                let n = self.theme.name.clone();
                self.input.set(&n);
            }
            Action::DeleteTheme => {
                self.mode = Mode::ConfirmDelete;
                self.dialog_focus = 1;
            }
            Action::Help => self.mode = Mode::Help,
        }
    }

    fn guard(&mut self, after: After) {
        if self.doc.needs_save(self.doc.path.as_ref().is_some_and(|p| p.exists())) {
            self.mode = Mode::Confirm(after);
            self.dialog_focus = 0;
        } else {
            self.finish(after);
        }
    }

    fn finish(&mut self, after: After) {
        self.mode = Mode::Edit;
        if after != After::Open {
            self.remember_place();
        }
        match after {
            After::Quit => self.quit = true,
            After::New => {
                self.doc = Doc::empty();
                self.after_doc_change();
            }
            After::Open => self.open_browser(),
        }
    }

    fn confirm(&mut self, choice: usize) {
        let Mode::Confirm(after) = self.mode else { return };
        match choice {
            0 => {
                self.mode = Mode::Edit;
                if self.save() {
                    self.finish(after);
                }
            }
            1 => self.finish(after),
            _ => self.mode = Mode::Edit,
        }
    }

    fn cut_line_to_buffer(&mut self) {
        let text = if let Some(t) = self.doc.selected_text() {
            self.doc.delete_selection();
            t
        } else {
            let l = self.doc.cursor.line;
            let last = l + 1 >= self.doc.lines.len();
            let t = self.doc.lines[l].clone() + "\n";
            if last && self.doc.lines[l].is_empty() && self.doc.lines.len() == 1 {
                return;
            }
            if last {
                let len = self.doc.line_len(l);
                self.doc.replace_range(Pos::new(l, 0), Pos::new(l, len), "");
                self.doc.cursor = Pos::new(l, 0);
            } else {
                self.cut_line();
            }
            t
        };
        if self.cut_append {
            self.cut_buffer.push_str(&text);
        } else {
            self.cut_buffer = text;
        }
        self.cutting = true;
        let all = self.cut_buffer.clone();
        self.copy_out(&all);
        self.typed();
    }

    pub fn set_nav(&mut self, on: bool) {
        self.nav = on;
        self.caret_shape_dirty = true;
        self.doc.break_group();
    }

    fn nav_key(&mut self, k: &KeyEvent) -> bool {
        if k.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return false;
        }
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        let d = &mut self.doc;
        match k.code {
            KeyCode::Esc => self.set_nav(false),
            KeyCode::Char(c) => {
                let extend = shift || c.is_ascii_uppercase();
                match c.to_ascii_lowercase() {
                    'w' => self.vert(-1, extend),
                    's' => self.vert(1, extend),
                    'a' => {
                        let p = d.left_of(d.cursor);
                        d.move_to(p, extend);
                    }
                    'd' => {
                        let p = d.right_of(d.cursor);
                        d.move_to(p, extend);
                    }
                    'q' => {
                        let p = d.word_left_of(d.cursor);
                        d.move_to(p, extend);
                    }
                    'e' => {
                        let p = d.word_right_of(d.cursor);
                        d.move_to(p, extend);
                    }
                    _ => {}
                }
            }
            KeyCode::Enter | KeyCode::Backspace | KeyCode::Delete | KeyCode::Tab | KeyCode::BackTab => {}
            _ => return false,
        }
        true
    }

    fn whole_line(&self) -> String {
        format!("{}\n", self.doc.lines[self.doc.cursor.line])
    }

    fn cut_line(&mut self) {
        let l = self.doc.cursor.line;
        let (a, b) = if l + 1 < self.doc.lines.len() {
            (Pos::new(l, 0), Pos::new(l + 1, 0))
        } else if l > 0 {
            (Pos::new(l - 1, self.doc.line_len(l - 1)), Pos::new(l, self.doc.line_len(l)))
        } else {
            (Pos::new(0, 0), Pos::new(0, self.doc.line_len(0)))
        };
        self.doc.replace_range(a, b, "");
        let line = self.doc.cursor.line.min(self.doc.lines.len() - 1);
        self.doc.cursor = Pos::new(line, 0);
    }

    fn copy_out(&mut self, t: &str) {
        self.clipboard = t.to_string();
        clipboard::copy(t);
    }

    pub fn paste_text(&mut self, text: &str) {
        match self.mode {
            Mode::Find if self.replace_focus => self.replace.insert(text.lines().next().unwrap_or("")),
            Mode::Find => {
                self.find.insert(text.lines().next().unwrap_or(""));
                self.find_live();
            }
            Mode::Prompt(_) => self.input.insert(text.lines().next().unwrap_or("")),
            Mode::Edit => {
                self.doc.insert(text);
                self.doc.break_group();
                self.typed();
            }
            _ => {}
        }
    }

    fn typed(&mut self) {
        self.follow = true;
        self.last_typed = Some(Instant::now());
    }

    fn start_find(&mut self) {
        if let Some(t) = self.doc.selected_text().filter(|t| !t.contains('\n')) {
            self.find.set(&t);
        } else {
            self.find.cur = char_len(&self.find.text);
        }
        self.find_origin = self.doc.selection().map_or(self.doc.cursor, |(a, _)| a);
        self.mode = Mode::Find;
        self.replacing = false;
        self.replace_focus = false;
        self.count_matches();
    }

    fn start_replace(&mut self) {
        if self.mode != Mode::Find {
            self.start_find();
        }
        self.replacing = true;
        self.replace_focus = false;
    }

    fn replace_one(&mut self) {
        if self.find.text.is_empty() {
            return;
        }
        let on_match = self.doc.selection().filter(|&(a, b)| a.line == b.line && self.matches_in(&self.doc.lines[a.line]).contains(&(a.col, b.col)));
        if let Some((a, b)) = on_match {
            let with = self.replace.text.clone();
            self.doc.replace_range(a, b, &with);
            self.typed();
        }
        self.find_step(true);
        self.count_matches();
    }

    fn replace_all(&mut self) {
        if self.find.text.is_empty() {
            return;
        }
        let with = &self.replace.text;
        let (mut changed, mut n) = (Vec::new(), 0);
        for (i, line) in self.doc.lines.iter().enumerate() {
            let found = self.matches_in(line);
            if found.is_empty() {
                continue;
            }
            n += found.len();
            let mut out = String::with_capacity(line.len());
            let mut last = 0;
            for (s, e) in found {
                out.push_str(&line[last..text::byte_at(line, s)]);
                out.push_str(with);
                last = text::byte_at(line, e);
            }
            out.push_str(&line[last..]);
            changed.push((i, out));
        }
        if n == 0 {
            self.say(tf!("\"{text}\" not found", text = self.find.text));
            return;
        }
        self.doc.set_lines(changed);
        self.typed();
        self.count_matches();
        self.say(tf!("replaced {n}", n = n));
    }

    fn find_live(&mut self) {
        self.count_matches();
        if self.find.text.is_empty() {
            self.doc.anchor = None;
            return;
        }
        if let Some((a, b)) = self.search(self.find_origin, true) {
            self.select(a, b);
        }
    }

    fn find_step(&mut self, forward: bool) {
        if self.find.text.is_empty() {
            self.start_find();
            return;
        }
        let from = match (self.doc.selection(), forward) {
            (Some((_, b)), true) => b,
            (Some((a, _)), false) => a,
            (None, _) => self.doc.cursor,
        };
        match self.search(from, forward) {
            Some((a, b)) => {
                if (forward && a < from) || (!forward && a > from) {
                    self.say(t("search wrapped around"));
                }
                self.select(a, b);
            }
            None => self.say(tf!("\"{text}\" not found", text = self.find.text)),
        }
    }

    fn select(&mut self, a: Pos, b: Pos) {
        self.doc.anchor = Some(a);
        self.doc.cursor = b;
        self.doc.break_group();
        self.follow = true;
    }

    fn fold(&self, c: char) -> char {
        if self.find_case {
            c
        } else {
            c.to_lowercase().next().unwrap_or(c)
        }
    }

    fn needle(&self) -> Vec<char> {
        self.find.text.chars().map(|c| self.fold(c)).collect()
    }

    pub fn matches_in(&self, line: &str) -> Vec<(usize, usize)> {
        let needle = self.needle();
        if needle.is_empty() {
            return Vec::new();
        }
        let hay: Vec<char> = line.chars().map(|c| self.fold(c)).collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i + needle.len() <= hay.len() {
            if hay[i..i + needle.len()] == needle[..] {
                out.push((i, i + needle.len()));
                i += needle.len();
            } else {
                i += 1;
            }
        }
        out
    }

    fn search(&self, from: Pos, forward: bool) -> Option<(Pos, Pos)> {
        let n = self.doc.lines.len();
        if self.find.text.is_empty() {
            return None;
        }
        let hit = |line: usize, found: Option<(usize, usize)>| found.map(|(s, e)| (Pos::new(line, s), Pos::new(line, e)));
        let here = self.matches_in(&self.doc.lines[from.line]);
        if forward {
            if let Some(r) = hit(from.line, here.iter().copied().find(|&(s, _)| s >= from.col)) {
                return Some(r);
            }
            for k in 1..n {
                let line = (from.line + k) % n;
                if let Some(r) = hit(line, self.matches_in(&self.doc.lines[line]).first().copied()) {
                    return Some(r);
                }
            }
            hit(from.line, here.first().copied())
        } else {
            if let Some(r) = hit(from.line, here.iter().rev().copied().find(|&(s, _)| s < from.col)) {
                return Some(r);
            }
            for k in 1..n {
                let line = (from.line + n - k) % n;
                if let Some(r) = hit(line, self.matches_in(&self.doc.lines[line]).last().copied()) {
                    return Some(r);
                }
            }
            hit(from.line, here.last().copied())
        }
    }

    fn count_matches(&mut self) {
        self.find_count = if self.find.text.is_empty() || self.doc.lines.len() > 200_000 {
            None
        } else {
            Some(self.doc.lines.iter().map(|l| self.matches_in(l).len()).sum())
        };
    }

    pub fn on_key(&mut self, k: KeyEvent) {
        let is_cut = k.modifiers.contains(KeyModifiers::CONTROL) && matches!(k.code, KeyCode::Char('k' | 'K'));
        let was_cutting = std::mem::take(&mut self.cutting);
        self.cut_append = is_cut && was_cutting;
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);

        if self.menu.is_some() {
            self.menu_key(k);
            return;
        }
        match self.mode {
            Mode::Browser => {
                self.browser_key(k);
                return;
            }
            Mode::RenameFile => {
                match k.code {
                    KeyCode::Esc => self.mode = Mode::Edit,
                    KeyCode::Enter => self.rename_file(),
                    _ => {
                        self.input.key(&k);
                    }
                }
                return;
            }
            Mode::StatusEdit(col) => {
                match k.code {
                    KeyCode::Esc => self.mode = Mode::Edit,
                    KeyCode::Enter => self.status_jump(col),
                    KeyCode::Char(c) if !c.is_ascii_digit() => {}
                    _ => {
                        self.input.key(&k);
                    }
                }
                return;
            }
            Mode::ThemePicker => {
                self.picker_key(k);
                return;
            }
            Mode::ThemeEditor => {
                self.editor_key(k);
                return;
            }
            Mode::ConfirmDelete => {
                match k.code {
                    KeyCode::Enter if self.dialog_focus == 0 => self.delete_theme(),
                    KeyCode::Char('d' | 'D') => self.delete_theme(),
                    KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::BackTab => self.dialog_focus = 1 - self.dialog_focus.min(1),
                    _ => self.mode = Mode::Edit,
                }
                return;
            }
            Mode::Help | Mode::About => {
                self.mode = Mode::Edit;
                return;
            }
            Mode::Confirm(_) => {
                match k.code {
                    KeyCode::Char('y' | 'Y') => self.confirm(0),
                    KeyCode::Char('n' | 'N') => self.confirm(1),
                    KeyCode::Esc | KeyCode::Char('c' | 'C') => self.confirm(2),
                    KeyCode::Left | KeyCode::BackTab => self.dialog_focus = (self.dialog_focus + 2) % 3,
                    KeyCode::Right | KeyCode::Tab => self.dialog_focus = (self.dialog_focus + 1) % 3,
                    KeyCode::Enter => self.confirm(self.dialog_focus),
                    _ => {}
                }
                return;
            }
            Mode::Prompt(kind) => {
                match k.code {
                    KeyCode::Esc => self.mode = Mode::Edit,
                    KeyCode::Enter => self.submit_prompt(kind),
                    KeyCode::Tab if kind == PromptKind::SaveAs => self.complete_path(),
                    _ => {
                        if kind == PromptKind::Goto && matches!(k.code, KeyCode::Char(c) if !c.is_ascii_digit()) {
                            return;
                        }
                        self.input.key(&k);
                    }
                }
                return;
            }
            _ => {}
        }

        if let Some(a) = shortcut(&k).filter(|a| !(self.mode == Mode::Find && *a == Action::Uncut)) {
            self.run(a);
            return;
        }

        if self.mode == Mode::Find {
            let alt = k.modifiers.contains(KeyModifiers::ALT);
            match k.code {
                KeyCode::Esc => self.mode = Mode::Edit,
                KeyCode::Tab | KeyCode::BackTab if self.replacing => self.replace_focus = !self.replace_focus,
                KeyCode::Enter if self.replace_focus && alt => self.replace_all(),
                KeyCode::Enter if self.replace_focus => self.replace_one(),
                KeyCode::Enter | KeyCode::Down => self.find_step(!shift),
                KeyCode::Up => self.find_step(false),
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::ALT) => {
                    self.find_case = !self.find_case;
                    self.find_live();
                }
                _ if self.replace_focus => {
                    self.replace.key(&k);
                }
                _ => {
                    if self.find.key(&k) {
                        self.find_live();
                    }
                }
            }
            return;
        }

        if self.nav && self.nav_key(&k) {
            self.follow = true;
            return;
        }

        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let word = ctrl || alt;
        let page = self.layout.text.height.max(2) as isize - 1;
        let d = &mut self.doc;
        match k.code {
            KeyCode::Esc => {
                d.anchor = None;
            }
            KeyCode::F(2) => self.open_menu(0, false),
            KeyCode::Left if word => {
                let p = d.word_left_of(d.cursor);
                d.move_to(p, shift);
            }
            KeyCode::Right if word => {
                let p = d.word_right_of(d.cursor);
                d.move_to(p, shift);
            }
            KeyCode::Char('b') if alt => {
                let p = d.word_left_of(d.cursor);
                d.move_to(p, false);
            }
            KeyCode::Char('f') if alt => {
                let p = d.word_right_of(d.cursor);
                d.move_to(p, false);
            }
            KeyCode::Left => {
                let p = match d.selection() {
                    Some((a, _)) if !shift => a,
                    _ => d.left_of(d.cursor),
                };
                d.move_to(p, shift);
            }
            KeyCode::Right => {
                let p = match d.selection() {
                    Some((_, b)) if !shift => b,
                    _ => d.right_of(d.cursor),
                };
                d.move_to(p, shift);
            }
            KeyCode::Up if ctrl => self.scroll_by(-1),
            KeyCode::Down if ctrl => self.scroll_by(1),
            KeyCode::Up => self.vert(-1, shift),
            KeyCode::Down => self.vert(1, shift),
            KeyCode::PageUp => {
                self.vert(-page, shift);
                self.scroll_by(-page);
            }
            KeyCode::PageDown => {
                self.vert(page, shift);
                self.scroll_by(page);
            }
            KeyCode::Home if ctrl => d.move_to(Pos::new(0, 0), shift),
            KeyCode::End if ctrl => {
                let last = d.lines.len() - 1;
                let p = Pos::new(last, d.line_len(last));
                d.move_to(p, shift);
            }
            KeyCode::Home => d.home(shift),
            KeyCode::End => d.end(shift),
            KeyCode::Backspace => {
                d.backspace(word);
                self.typed();
            }
            KeyCode::Delete => {
                d.delete_forward(word);
                self.typed();
            }
            KeyCode::Enter => {
                d.newline();
                self.typed();
            }
            KeyCode::Tab => {
                if d.selection().is_some_and(|(a, b)| a.line != b.line) {
                    d.indent_lines(false);
                } else {
                    let col = text::display_col(&d.lines[d.cursor.line], d.cursor.col);
                    d.insert(&" ".repeat(text::TAB - col % text::TAB));
                }
                self.typed();
            }
            KeyCode::BackTab => {
                d.indent_lines(true);
                self.typed();
            }
            KeyCode::Char(c) if !ctrl && !alt => {
                d.insert(&c.to_string());
                self.typed();
            }
            _ => return,
        }
        self.follow = true;
    }

    fn menu_key(&mut self, k: KeyEvent) {
        let index = self.menu.as_ref().map_or(0, |m| m.index);
        match k.code {
            KeyCode::Esc | KeyCode::F(2) => self.menu = None,
            KeyCode::Left | KeyCode::Right => {
                let n = ABOUT_MENU + 1;
                let next = if k.code == KeyCode::Left { (index + n - 1) % n } else { (index + 1) % n };
                if next == ABOUT_MENU {
                    self.menu = Some(OpenMenu { index: next, items: Vec::new(), hover: None, pressed: false });
                } else {
                    self.open_menu(next, false);
                    self.menu_step(true);
                }
            }
            KeyCode::Down | KeyCode::Enter | KeyCode::Char(' ') if index == ABOUT_MENU => self.open_menu(ABOUT_MENU, false),
            KeyCode::Up => self.menu_step(false),
            KeyCode::Down => self.menu_step(true),
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(i) = self.menu.as_ref().and_then(|m| m.hover) {
                    self.run_menu_item(i);
                }
            }
            _ => {
                if let Some(a) = shortcut(&k) {
                    if a.keeps_menu() {
                        self.run(a);
                        self.refresh_menu();
                    } else {
                        self.menu = None;
                        self.run(a);
                    }
                }
            }
        }
    }

    pub fn max_scroll_x(&self) -> usize {
        if self.soft_wrap {
            return 0;
        }
        (self.widest.unwrap_or(0) + 1).saturating_sub(self.layout.text.width as usize)
    }

    pub fn widest_line(&mut self) -> usize {
        if let Some(w) = self.widest {
            return w;
        }
        let mut w = 0;
        for l in &self.doc.lines {
            if l.len() * text::TAB > w {
                w = w.max(text::display_col(l, char_len(l)));
            }
        }
        self.widest = Some(w);
        w
    }

    pub fn max_scroll(&self) -> usize {
        let len = self.doc.lines.len();
        let h = self.layout.text.height as usize;
        (len.saturating_sub(h) + h / 2).min(len.saturating_sub(1))
    }

    pub fn rows(&self, line: usize) -> Vec<(usize, usize, usize)> {
        if !self.soft_wrap {
            return vec![(0, 0, 0)];
        }
        text::wrap_rows(&self.doc.lines[line], (self.layout.text.width as usize).saturating_sub(1))
    }

    fn scroll_by(&mut self, d: isize) {
        if !self.soft_wrap {
            self.scroll_y = (self.scroll_y as isize + d).clamp(0, self.max_scroll() as isize) as usize;
            return;
        }
        let max = self.max_scroll();
        for _ in 0..d.unsigned_abs() {
            if d > 0 {
                if self.scroll_sub + 1 < self.rows(self.scroll_y).len() {
                    self.scroll_sub += 1;
                } else if self.scroll_y < max {
                    (self.scroll_y, self.scroll_sub) = (self.scroll_y + 1, 0);
                }
            } else if self.scroll_sub > 0 {
                self.scroll_sub -= 1;
            } else if self.scroll_y > 0 {
                self.scroll_y -= 1;
                self.scroll_sub = self.rows(self.scroll_y).len() - 1;
            }
        }
    }

    fn top_above(&mut self, mut line: usize, mut row: usize, k: usize) {
        for _ in 0..k {
            if row > 0 {
                row -= 1;
            } else if line > 0 {
                line -= 1;
                row = self.rows(line).len() - 1;
            }
        }
        (self.scroll_y, self.scroll_sub) = (line, row);
    }

    fn vert(&mut self, delta: isize, extend: bool) {
        if !self.soft_wrap {
            self.doc.move_vert(delta, extend);
            return;
        }
        let c = self.doc.cursor;
        let (n, mut line) = (self.doc.lines.len(), c.line);
        let mut rows = self.rows(line);
        let mut row = text::row_of(&rows, c.col);
        let want = self.doc.want_col.unwrap_or_else(|| text::display_col(&self.doc.lines[line], c.col) - rows[row].1);
        let mut end = None;
        for _ in 0..delta.unsigned_abs() {
            if delta < 0 && row > 0 {
                row -= 1;
            } else if delta < 0 && line > 0 {
                line -= 1;
                rows = self.rows(line);
                row = rows.len() - 1;
            } else if delta < 0 {
                end = Some(Pos::new(0, 0));
                break;
            } else if row + 1 < rows.len() {
                row += 1;
            } else if line + 1 < n {
                line += 1;
                rows = self.rows(line);
                row = 0;
            } else {
                end = Some(Pos::new(line, self.doc.line_len(line)));
                break;
            }
        }
        let p = end.unwrap_or_else(|| self.col_in_row(line, &rows, row, want));
        self.doc.move_to(p, extend);
        self.doc.want_col = Some(want);
    }

    fn col_in_row(&self, line: usize, rows: &[(usize, usize, usize)], row: usize, x: usize) -> Pos {
        let col = col_at_display(&self.doc.lines[line], rows[row].1 + x);
        let last = rows.get(row + 1).map_or(self.doc.line_len(line), |r| r.0.saturating_sub(1).max(rows[row].0));
        Pos::new(line, col.clamp(rows[row].0, last))
    }

    pub(crate) fn center_cursor(&mut self) {
        let h = self.layout.text.height as usize;
        if self.soft_wrap {
            let c = self.doc.cursor;
            let row = text::row_of(&self.rows(c.line), c.col);
            self.top_above(c.line, row, h / 2);
        } else {
            self.scroll_y = self.doc.cursor.line.saturating_sub(h / 2).min(self.max_scroll());
        }
        self.follow = true;
    }

    pub fn reveal_cursor(&mut self) {
        let t = self.layout.text;
        let (h, w) = (t.height as usize, t.width as usize);
        if h == 0 || w == 0 {
            return;
        }
        let c = self.doc.cursor;
        if self.soft_wrap {
            self.scroll_x = 0;
            let row = text::row_of(&self.rows(c.line), c.col);
            if (c.line, row) < (self.scroll_y, self.scroll_sub) {
                (self.scroll_y, self.scroll_sub) = (c.line, row);
                return;
            }
            let (mut l, mut sub, mut below) = (self.scroll_y, self.scroll_sub, 0);
            while l < c.line && below < h {
                below += self.rows(l).len() - sub;
                (l, sub) = (l + 1, 0);
            }
            if l == c.line {
                below += row - sub;
            }
            if below >= h {
                self.top_above(c.line, row, h - 1);
            }
            return;
        }
        if c.line < self.scroll_y {
            self.scroll_y = c.line;
        } else if c.line >= self.scroll_y + h {
            self.scroll_y = c.line + 1 - h;
        }
        let x = text::display_col(&self.doc.lines[c.line], c.col);
        let margin = (w / 6).min(8);
        if x < self.scroll_x {
            self.scroll_x = x.saturating_sub(margin);
        } else if x >= self.scroll_x + w {
            self.scroll_x = (x + margin + 1).saturating_sub(w);
        }
    }

    pub fn thumb(&self) -> (u16, u16) {
        let h = self.layout.text.height as usize;
        let max = self.max_scroll();
        if h == 0 {
            return (0, 0);
        }
        let content = max + h;
        let len = (h * h / content.max(1)).clamp(1, h);
        let room = h - len;
        let top = (self.scroll_y.min(max) * room + max / 2).checked_div(max).unwrap_or(0);
        (top as u16, len as u16)
    }

    fn scroll_to_thumb(&mut self, top: isize) {
        let h = self.layout.text.height as isize;
        let (_, len) = self.thumb();
        let room = (h - len as isize).max(1);
        let max = self.max_scroll() as isize;
        let top = top.clamp(0, room);
        self.scroll_y = ((top * max + room / 2) / room).clamp(0, max) as usize;
        self.scroll_sub = 0;
    }

    fn hit(&self, x: u16, y: u16) -> Option<Target> {
        self.hits.iter().rev().find(|(r, _)| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height).map(|(_, t)| *t)
    }

    fn pos_at(&self, x: u16, y: u16) -> Pos {
        let t = self.layout.text;
        let row = y as isize - t.y as isize;
        if self.soft_wrap {
            let (mut line, mut sub) = (self.scroll_y, self.scroll_sub);
            let mut rows = self.rows(line);
            for _ in 0..row.max(0) {
                if sub + 1 < rows.len() {
                    sub += 1;
                } else if line + 1 < self.doc.lines.len() {
                    (line, sub) = (line + 1, 0);
                    rows = self.rows(line);
                } else {
                    return Pos::new(line, self.doc.line_len(line));
                }
            }
            let dx = if row < 0 { 0 } else { (x as isize - t.x as isize).max(0) as usize };
            return self.col_in_row(line, &rows, sub, dx);
        }
        let line = (self.scroll_y as isize + row).clamp(0, self.doc.lines.len() as isize - 1) as usize;
        if row < 0 {
            return Pos::new(line, 0);
        }
        if row >= t.height as isize && line == self.doc.lines.len() - 1 {
            return Pos::new(line, self.doc.line_len(line));
        }
        let dx = (x as isize - t.x as isize).max(0) as usize + self.scroll_x;
        Pos::new(line, col_at_display(&self.doc.lines[line], dx))
    }

    pub fn on_mouse(&mut self, m: MouseEvent) -> bool {
        let target = self.hit(m.column, m.row);
        self.mouse = (m.column, m.row);
        let shift = m.modifiers.contains(KeyModifiers::SHIFT);
        if m.kind == MouseEventKind::Moved {
            let before = (self.hover, self.menu.as_ref().map(|m| (m.index, m.hover)));
            self.hover = target;
            if let Some(menu) = self.menu.as_mut() {
                match target {
                    Some(Target::MenuItem(i)) => menu.hover = Some(i),
                    Some(Target::Menu(i)) if i != menu.index && i != ABOUT_MENU => {
                        self.open_menu(i, false);
                    }
                    Some(Target::MenuBox) => {}
                    _ => menu.hover = None,
                }
            }
            return before != (self.hover, self.menu.as_ref().map(|m| (m.index, m.hover)));
        }
        if let MouseEventKind::Down(_) = m.kind {
            self.cutting = false;
        }
        match m.kind {
            MouseEventKind::Down(button) => self.mouse_down(button, target, m.column, m.row, shift),
            MouseEventKind::Drag(MouseButton::Left) => {
                self.hover = target;
                if self.name_drag && self.mode == Mode::RenameFile {
                    let at = self.name_index(m.column);
                    self.input.move_to(at, true);
                    return true;
                }
                if let Some((meter, x0)) = self.meter_drag {
                    let v = (i32::from(m.column) - i32::from(x0) + 1).clamp(1, i32::from(background::LEVELS)) as u8;
                    self.set_level(meter, v);
                    return true;
                }
                if let Some(menu) = self.menu.as_mut() {
                    match target {
                        Some(Target::MenuItem(i)) => menu.hover = Some(i),
                        Some(Target::Menu(i)) if i != menu.index && i != ABOUT_MENU => self.open_menu(i, true),
                        _ => menu.hover = None,
                    }
                    return true;
                }
                self.drag_to(m.column, m.row);
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if self.meter_drag.take().is_some() {
                    self.save_settings();
                }
                self.name_drag = false;
                if let Some(menu) = &self.menu {
                    if menu.pressed {
                        if let Some(Target::MenuItem(i)) = target {
                            self.run_menu_item(i);
                        }
                    }
                    if let Some(menu) = self.menu.as_mut() {
                        menu.pressed = false;
                    }
                }
                self.drag = None;
                self.doc.break_group();
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if self.mode == Mode::Browser && self.menu.is_none() => {
                self.browser_wheel(if m.kind == MouseEventKind::ScrollUp { -1 } else { 1 });
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if self.mode == Mode::ThemePicker => {
                self.picker_scroll(if m.kind == MouseEventKind::ScrollUp { -3 } else { 3 });
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if self.menu.is_none() && self.mode != Mode::Help => {
                let d = if m.kind == MouseEventKind::ScrollUp { -1 } else { 1 };
                if shift {
                    self.scroll_x = ((self.scroll_x as isize + d * 6).max(0) as usize).min(self.max_scroll_x());
                } else {
                    self.scroll_by(d * WHEEL_LINES as isize);
                }
                self.follow = false;
                self.last_scroll = Some(Instant::now());
                if self.drag.is_some() {
                    self.drag_to(m.column, m.row);
                }
            }
            MouseEventKind::ScrollLeft => self.scroll_x = self.scroll_x.saturating_sub(6),
            MouseEventKind::ScrollRight => self.scroll_x = (self.scroll_x + 6).min(self.max_scroll_x()),
            _ => {}
        }
        true
    }

    pub(crate) fn click_count(&mut self, x: u16, y: u16) -> u8 {
        let now = Instant::now();
        let n = match self.last_click {
            Some((t, lx, ly, n)) if now.duration_since(t) < DOUBLE_CLICK && (lx, ly) == (x, y) => n % 3 + 1,
            _ => 1,
        };
        self.last_click = Some((now, x, y, n));
        n
    }

    fn mouse_down(&mut self, button: MouseButton, target: Option<Target>, x: u16, y: u16, shift: bool) {
        if self.menu.is_some() {
            match target {
                Some(Target::MenuItem(i)) if button == MouseButton::Left => self.run_menu_item(i),
                Some(Target::Menu(i)) if button == MouseButton::Left => {
                    if i != ABOUT_MENU && self.menu.as_ref().is_some_and(|m| m.index == i) {
                        self.menu = None;
                    } else {
                        self.open_menu(i, true);
                    }
                }
                Some(Target::MeterCell(m, v)) if button == MouseButton::Left => {
                    self.set_level(m, v);
                    self.meter_drag = Some((m, x + 1 - u16::from(v)));
                }
                Some(Target::MenuItem(_) | Target::MenuBox | Target::MeterCell(..)) => {}
                _ => self.menu = None,
            }
            return;
        }
        if button != MouseButton::Left {
            return;
        }
        if self.mode == Mode::RenameFile {
            if target == Some(Target::StatusName) {
                let at = self.name_index(x);
                match self.click_count(x, y) {
                    2 => self.input.select_word(at),
                    3 => self.input.select_all(),
                    _ => {
                        self.input.move_to(at, shift);
                        self.name_drag = true;
                    }
                }
                return;
            }
            self.mode = Mode::Edit;
            if !matches!(target, Some(Target::Text | Target::Gutter)) {
                return;
            }
        }
        if let Mode::StatusEdit(col) = self.mode {
            match target {
                Some(Target::StatusLn) if col => self.status_edit(false),
                Some(Target::StatusCol) if !col => self.status_edit(true),
                Some(Target::StatusLn | Target::StatusCol) => {}
                _ => self.mode = Mode::Edit,
            }
            if self.mode == Mode::Edit && matches!(target, Some(Target::Text | Target::Gutter)) {
            } else {
                return;
            }
        }
        match self.mode {
            Mode::Browser => {
                let double = self.click_count(x, y) >= 2;
                self.browser_click(target, double);
                return;
            }
            Mode::ThemePicker => {
                let double = self.click_count(x, y) >= 2;
                self.picker_click(target, double);
                return;
            }
            Mode::ThemeEditor => {
                self.editor_click(target);
                return;
            }
            Mode::ConfirmDelete => {
                match target {
                    Some(Target::Button(0)) => self.delete_theme(),
                    Some(Target::Dialog) => {}
                    _ => self.mode = Mode::Edit,
                }
                return;
            }
            Mode::Help | Mode::About => {
                self.mode = Mode::Edit;
                return;
            }
            Mode::Confirm(_) => {
                if let Some(Target::Button(i)) = target {
                    self.confirm(i);
                }
                return;
            }
            _ => {}
        }
        match target {
            Some(Target::Menu(i)) => self.open_menu(i, true),
            Some(Target::StatusName) => {
                self.click_count(x, y);
                self.mode = Mode::RenameFile;
                let n = self.doc.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.input.set(&n);
            }
            Some(Target::StatusHelp) => self.mode = Mode::Help,
            Some(Target::StatusLn) => self.status_edit(false),
            Some(Target::StatusCol) => self.status_edit(true),
            Some(Target::BarToggle) => {
                self.find_case = !self.find_case;
                self.find_live();
            }
            Some(Target::BarPrev) => self.find_step(false),
            Some(Target::BarNext) => self.find_step(true),
            Some(Target::BarClose) => self.mode = Mode::Edit,
            Some(Target::BarInput) => self.replace_focus = false,
            Some(Target::ReplaceInput) => self.replace_focus = true,
            Some(Target::ReplaceOne) => self.replace_one(),
            Some(Target::ReplaceAll) => self.replace_all(),
            Some(Target::Thumb) => {
                let (top, _) = self.thumb();
                let grab = y.saturating_sub(self.layout.text.y + top);
                self.drag = Some(Drag::Thumb(grab));
            }
            Some(Target::Track) => {
                let (_, len) = self.thumb();
                let row = y as isize - self.layout.text.y as isize;
                self.scroll_to_thumb(row - len as isize / 2);
                self.follow = false;
                self.drag = Some(Drag::Thumb(len / 2));
            }
            Some(Target::Gutter) => {
                let line = self.pos_at(x, y).line;
                self.select_lines(line, line, shift);
                self.drag = Some(Drag::Lines(if shift { self.doc.anchor.map_or(line, |a| a.line) } else { line }));
            }
            Some(Target::Text) => {
                if self.mode == Mode::Prompt(PromptKind::Goto) {
                    self.mode = Mode::Edit;
                }
                let p = self.pos_at(x, y);
                match self.click_count(x, y) {
                    2 => {
                        let (a, b) = self.doc.word_at(p);
                        self.select(a, b);
                        self.drag = Some(Drag::Words(a, b));
                    }
                    3 => {
                        self.select_lines(p.line, p.line, false);
                        self.drag = Some(Drag::Lines(p.line));
                    }
                    _ => {
                        self.doc.move_to(p, shift);
                        if !shift {
                            self.doc.anchor = Some(p);
                        }
                        self.drag = Some(Drag::Select);
                    }
                }
                self.follow = false;
            }
            _ => {}
        }
    }

    fn rename_file(&mut self) {
        let name = self.input.text.trim().to_string();
        self.mode = Mode::Edit;
        let current = self.doc.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        if current.as_deref() == Some(name.as_str()) || name.is_empty() {
            return;
        }
        let bad: &[char] = if cfg!(windows) { &['/', '\\', ':', '*', '?', '"', '<', '>', '|'] } else { &['/'] };
        if name.contains(bad) || name == "." || name == ".." {
            self.say(tf!("{name} isn't a valid file name", name = name));
            self.mode = Mode::RenameFile;
            return;
        }
        let dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .filter(|d| !d.as_os_str().is_empty())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let target = dir.join(&name);
        if target.symlink_metadata().is_ok() {
            self.say(tf!("{name} already exists", name = name));
            self.mode = Mode::RenameFile;
            return;
        }
        let on_disk = self.doc.path.clone().filter(|p| p.exists());
        if let Some(old) = &on_disk {
            if let Err(e) = document::rename(old, &target) {
                self.say(tf!("couldn't rename: {e}", e = e));
                self.mode = Mode::RenameFile;
                return;
            }
            self.say(tf!("renamed to {name}", name = name));
        }
        let was_on_disk = on_disk.is_some();
        self.doc.path = Some(target);
        let first = self.doc.lines.first().cloned().unwrap_or_default();
        self.hl.detect(self.doc.path.as_deref(), &first);
        self.doc.first_changed = usize::MAX;
        if !was_on_disk {
            match document::save(&mut self.doc) {
                Ok(()) => self.say(tf!("saved {name}", name = name)),
                Err(e) => self.say(tf!("couldn't save {name}: {e}", name = name, e = e)),
            }
        }
    }

    fn name_index(&self, x: u16) -> usize {
        let (x0, start) = self.name_box.unwrap_or((1, 0));
        let mut at = start;
        let mut cx = x0;
        for ch in self.input.text.chars().skip(start) {
            let w = text::char_width(ch) as u16;
            if x < cx + w.div_ceil(2).max(1) && x < cx + w {
                break;
            }
            cx += w;
            at += 1;
        }
        at
    }

    fn status_edit(&mut self, col: bool) {
        self.mode = Mode::StatusEdit(col);
        self.input.set("");
    }

    fn status_jump(&mut self, col: bool) {
        self.mode = Mode::Edit;
        let Ok(n) = self.input.text.trim().parse::<usize>() else { return };
        let n = n.max(1) - 1;
        if col {
            let line = self.doc.cursor.line;
            let c = col_at_display(&self.doc.lines[line], n);
            self.doc.move_to(Pos::new(line, c), false);
        } else {
            let line = n.min(self.doc.lines.len() - 1);
            self.doc.move_to(Pos::new(line, 0), false);
            if line < self.scroll_y || line >= self.scroll_y + self.layout.text.height as usize {
                self.center_cursor();
            }
        }
        self.follow = true;
    }

    fn select_lines(&mut self, from: usize, to: usize, extend: bool) {
        let from = if extend { self.doc.anchor.map_or(from, |a| a.line) } else { from };
        let (a, b) = (from.min(to), from.max(to));
        let end = if b + 1 < self.doc.lines.len() { Pos::new(b + 1, 0) } else { Pos::new(b, self.doc.line_len(b)) };
        if to < from {
            self.doc.anchor = Some(if from + 1 < self.doc.lines.len() { Pos::new(from + 1, 0) } else { Pos::new(from, self.doc.line_len(from)) });
            self.doc.cursor = Pos::new(a, 0);
        } else {
            self.doc.anchor = Some(Pos::new(a, 0));
            self.doc.cursor = end;
        }
        self.doc.want_col = None;
        self.doc.break_group();
    }

    fn drag_to(&mut self, x: u16, y: u16) {
        let t = self.layout.text;
        if matches!(self.drag, Some(Drag::Select | Drag::Words(..) | Drag::Lines(_))) {
            if y < t.y {
                self.scroll_by(-1);
            } else if y >= t.y + t.height {
                self.scroll_by(1);
            }
            if x < t.x && self.scroll_x > 0 {
                self.scroll_x -= 1;
            } else if x >= t.x + t.width {
                self.scroll_x = (self.scroll_x + 1).min(self.max_scroll_x());
            }
        }
        match self.drag {
            Some(Drag::Select) => {
                let p = self.pos_at(x, y);
                self.doc.cursor = p;
                self.doc.want_col = None;
            }
            Some(Drag::Words(a, b)) => {
                let p = self.pos_at(x, y);
                let (wa, wb) = self.doc.word_at(p);
                if p < a {
                    self.doc.anchor = Some(b);
                    self.doc.cursor = wa;
                } else {
                    self.doc.anchor = Some(a);
                    self.doc.cursor = wb.max(b);
                }
            }
            Some(Drag::Lines(start)) => {
                let line = self.pos_at(x, y).line;
                self.select_lines(start, line, false);
            }
            Some(Drag::Thumb(grab)) => {
                let row = y as isize - t.y as isize - grab as isize;
                self.scroll_to_thumb(row);
                self.follow = false;
            }
            None => {}
        }
    }
}

fn meter(v: u8) -> String {
    let v = v.clamp(1, background::LEVELS) as usize;
    format!("{}{} {v:>2}", "▮".repeat(v), "▯".repeat(background::LEVELS as usize - v))
}

fn shortcut(k: &KeyEvent) -> Option<Action> {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let shift = k.modifiers.contains(KeyModifiers::SHIFT);
    if ctrl {
        let c = match k.code {
            KeyCode::Char(c) => c.to_ascii_lowercase(),
            _ => return None,
        };
        return Some(match c {
            'n' if shift => Action::New,
            'n' => Action::PageDown,
            'b' => Action::PageUp,
            'r' | 'y' => Action::Redo,
            'k' => Action::CutLine,
            'u' => Action::Uncut,
            'o' => Action::Open,
            's' if shift => Action::SaveAs,
            's' => Action::Save,
            'q' => Action::Quit,
            'z' if shift => Action::Redo,
            'z' => Action::Undo,
            'x' => Action::Cut,
            'c' => Action::Copy,
            'v' => Action::Paste,
            'a' => Action::SelectAll,
            'f' => Action::Find,
            'g' => Action::GotoLine,
            'h' => Action::Replace,
            't' => Action::ChooseTheme,
            'l' => Action::Repaint,
            _ => return None,
        });
    }
    Some(match k.code {
        KeyCode::F(1) => Action::Help,
        KeyCode::F(3) if shift => Action::FindPrev,
        KeyCode::F(3) => Action::FindNext,
        KeyCode::F(4) => Action::ToggleNav,
        KeyCode::F(5) => Action::CycleBackground,
        KeyCode::F(6) => Action::Fainter,
        KeyCode::F(7) => Action::Brighter,
        KeyCode::F(8) => Action::Slower,
        KeyCode::F(9) => Action::Faster,
        KeyCode::F(10) => Action::BlinkSlower,
        KeyCode::F(11) => Action::BlinkFaster,
        KeyCode::F(12) => Action::SaveAs,
        _ => return None,
    })
}
