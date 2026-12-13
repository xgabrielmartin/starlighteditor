#[macro_use]
mod i18n;
mod app;
mod bg;
mod browser;
mod clip;
mod doc;
mod settings;
mod syntax;
mod theme;
mod theme_ui;
mod ui;

#[cfg(test)]
pub static TEST_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

use std::io::{self, stdout, BufWriter, Write};
use std::path::PathBuf;
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event,
    KeyEventKind, MouseEvent, MouseEventKind, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::{cursor, execute, queue};
use crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate, disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

fn restore_terminal(enhanced: bool) {
    let _ = disable_raw_mode();
    if enhanced {
        let _ = execute!(stdout(), PopKeyboardEnhancementFlags);
    }
    let _ = execute!(
        stdout(),
        crossterm::style::Print("\x1b]112\x07"),
        DisableBracketedPaste,
        DisableMouseCapture,
        LeaveAlternateScreen,
        cursor::SetCursorStyle::DefaultUserShape,
        cursor::Show
    );
}

pub fn start() -> anyhow::Result<()> {
    i18n::init(&settings::language());
    let arg = std::env::args().nth(1);
    match arg.as_deref() {
        Some("-h" | "--help") => {
            println!("{}", i18n::t("usage: se [FILE]\n\nStarlight Editor, a terminal text editor. Press F1 inside for keys.\n(`sedit` works the same as `se`.)"));
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("Starlight Editor (se) {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    let mut app = app::App::new(arg.map(PathBuf::from));

    enable_raw_mode()?;
    let mut enhanced = false;
    let result = session(&mut app, &mut enhanced);
    restore_terminal(enhanced);
    result
}

fn session(app: &mut app::App, enhanced_out: &mut bool) -> anyhow::Result<()> {
    execute!(stdout(), EnterAlternateScreen, EnableMouseCapture, crossterm::terminal::SetTitle("Starlight Editor"))?;
    let _ = execute!(stdout(), EnableBracketedPaste);
    let enhanced = crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false)
        && execute!(stdout(), PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)).is_ok();
    *enhanced_out = enhanced;
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal(enhanced);
        default_hook(info);
    }));

    let out = BufWriter::with_capacity(1 << 20, stdout());
    let mut terminal = Terminal::new(CrosstermBackend::new(out))?;
    run(&mut terminal, app)
}

fn draw(terminal: &mut Terminal<CrosstermBackend<BufWriter<io::Stdout>>>, app: &mut app::App) -> anyhow::Result<()> {
    let started = std::time::Instant::now();
    queue!(terminal.backend_mut(), BeginSynchronizedUpdate, cursor::Hide)?;
    if std::mem::take(&mut app.caret_shape_dirty) {
        let shape = if app.nav { app::CaretShape::Block } else { app.caret_shape };
        let style = match shape {
            app::CaretShape::Line => cursor::SetCursorStyle::SteadyBar,
            app::CaretShape::Block => cursor::SetCursorStyle::SteadyBlock,
            app::CaretShape::Underscore => cursor::SetCursorStyle::SteadyUnderScore,
        };
        queue!(terminal.backend_mut(), style)?;
    }
    let want = app.theme.cursor_color();
    if want != app.cursor_color_sent {
        match want {
            Some(c) => queue!(terminal.backend_mut(), crossterm::style::Print(format!("\x1b]12;#{c:06x}\x07")))?,
            None => queue!(terminal.backend_mut(), crossterm::style::Print("\x1b]112\x07"))?,
        }
        app.cursor_color_sent = want;
    }
    if std::mem::take(&mut app.repaint) {
        terminal.clear()?;
    }
    terminal.draw(|f| ui::draw(f, app))?;
    let out = terminal.backend_mut();
    if let Some((x, y)) = app.caret {
        queue!(out, cursor::MoveTo(x, y))?;
        if app.caret_on() && !app.caret_painted {
            queue!(out, cursor::Show)?;
        }
    }
    queue!(out, EndSynchronizedUpdate)?;
    let drawn = started.elapsed();
    out.flush()?;
    trace(format_args!("frame draw {:.2}ms total {:.2}ms", drawn.as_secs_f64() * 1e3, started.elapsed().as_secs_f64() * 1e3));
    Ok(())
}

fn trace(line: std::fmt::Arguments) {
    use std::sync::OnceLock;
    static FILE: OnceLock<Option<std::sync::Mutex<std::fs::File>>> = OnceLock::new();
    let file = FILE.get_or_init(|| {
        let path = std::env::var_os("STARLIGHTEDITOR_TRACE")?;
        std::fs::OpenOptions::new().create(true).append(true).open(path).ok().map(std::sync::Mutex::new)
    });
    if let Some(f) = file {
        if let Ok(mut f) = f.lock() {
            let _ = writeln!(f, "{:?} {line}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() % 100_000);
        }
    }
}

fn run(terminal: &mut Terminal<CrosstermBackend<BufWriter<io::Stdout>>>, app: &mut app::App) -> anyhow::Result<()> {
    let mut redraw = true;
    loop {
        if redraw {
            draw(terminal, app)?;
            redraw = false;
        }
        if app.quit {
            return Ok(());
        }
        if event::poll(app.wait())? {
            let started = std::time::Instant::now();
            loop {
                let ev = event::read()?;
                if app.menu.is_none() && matches!(ev, Event::Key(_) | Event::Paste(_) | Event::Mouse(MouseEvent { kind: MouseEventKind::Down(_) | MouseEventKind::Drag(_) | MouseEventKind::ScrollUp | MouseEventKind::ScrollDown, .. })) {
                    app.poke_caret();
                }
                let handled = match ev {
                    Event::Key(k) if k.kind != KeyEventKind::Release => {
                        app.on_key(k);
                        true
                    }
                    Event::Mouse(m) => app.on_mouse(m),
                    Event::Paste(s) => {
                        app.paste_text(&s);
                        true
                    }
                    Event::Resize(..) => true,
                    _ => false,
                };
                redraw |= handled;
                if app.quit || started.elapsed() >= Duration::from_millis(4) || !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        redraw |= app.tick();
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn rapid_scrolling_keeps_every_line_drawn() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("edit-scroll-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let path = dir.join("long.txt");
        let lines = 500;
        let text: String = (1..=lines).map(|i| format!("line {i} the quick brown fox\n")).collect();
        std::fs::write(&path, text).unwrap();
        let mut app = crate::app::App::new(Some(path));
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let wheel = |kind| MouseEvent { kind, column: 30, row: 10, modifiers: KeyModifiers::NONE };
        for round in 0..600 {
            let kind = if (round / 41) % 2 == 0 { MouseEventKind::ScrollDown } else { MouseEventKind::ScrollUp };
            app.on_mouse(wheel(kind));
            if round % 3 == 0 {
                term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
            }
            let buf = term.backend().buffer().clone();
            let text = app.layout.text;
            for r in 0..text.height {
                let n = app.scroll_y + r as usize;
                if n >= lines || round % 3 != 0 {
                    continue;
                }
                let row: String = (text.x..text.x + text.width).map(|x| buf[(x, text.y + r)].symbol().to_string()).collect();
                assert!(row.starts_with(&format!("line {} the quick", n + 1)), "round {round}, row {r}: {row:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod confirm_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use crate::app::{App, Mode};

    fn app_with_changes(dir: &std::path::Path) -> App {
        std::env::set_var("XDG_CONFIG_HOME", dir);
        let _ = std::fs::remove_file(dir.join("starlighteditor/places"));
        let path = dir.join("note.txt");
        std::fs::write(&path, "old\n").unwrap();
        let mut app = App::new(Some(path));
        app.on_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(matches!(app.mode, Mode::Confirm(_)), "quitting with changes asks first");
        app
    }

    #[test]
    fn save_changes_dialog_answers_to_y_n_c() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("edit-confirm-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let mut app = app_with_changes(&dir);
        app.on_key(KeyEvent::new(KeyCode::Char('C'), KeyModifiers::SHIFT));
        assert!(app.mode == Mode::Edit && !app.quit);
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.mode == Mode::Edit && !app.quit);

        let mut app = app_with_changes(&dir);
        app.on_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
        assert!(app.quit);
        assert_eq!(std::fs::read_to_string(dir.join("note.txt")).unwrap(), "old\n");

        let mut app = app_with_changes(&dir);
        app.on_key(KeyEvent::new(KeyCode::Char('Y'), KeyModifiers::SHIFT));
        assert!(app.quit);
        assert_eq!(std::fs::read_to_string(dir.join("note.txt")).unwrap(), "xold\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod nav_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn wasd_mode_moves_and_never_types() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-nav-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let path = dir.join("n.txt");
        std::fs::write(&path, "one two\nthree\n").unwrap();
        let mut app = crate::app::App::new(Some(path));
        let key = |c: KeyCode, m: KeyModifiers| KeyEvent::new(c, m);
        app.on_key(key(KeyCode::F(4), KeyModifiers::NONE));
        assert!(app.nav);
        for c in "ddx".chars() {
            app.on_key(key(KeyCode::Char(c), KeyModifiers::NONE));
        }
        assert_eq!(app.doc.lines, vec!["one two", "three"], "letters must not type in WASD mode");
        assert_eq!((app.doc.cursor.line, app.doc.cursor.col), (0, 2));
        app.on_key(key(KeyCode::Char('e'), KeyModifiers::NONE));
        assert_eq!(app.doc.cursor.col, 4, "E jumps to the next word");
        app.on_key(key(KeyCode::Char('S'), KeyModifiers::SHIFT));
        assert!(app.doc.selection().is_some(), "Shift+S selects downwards");
        app.on_key(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.nav);
        app.on_key(key(KeyCode::Char('x'), KeyModifiers::NONE));
        assert!(app.doc.dirty, "typing works again after Esc");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod redraw_tests {
    use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn pointer_moves_over_the_same_thing_draw_nothing() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-redraw-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let moved = |column, row| MouseEvent { kind: MouseEventKind::Moved, column, row, modifiers: KeyModifiers::NONE };
        assert!(app.on_mouse(moved(30, 10)), "first move over the text changes the hover");
        assert!(!app.on_mouse(moved(31, 10)), "still over the text: no frame needed");
        assert!(app.on_mouse(moved(3, 0)), "over the File title: it lights up");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod save_as_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use crate::app::App;

    #[test]
    fn save_as_never_overwrites_an_existing_file() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-saveas-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let (original, copy) = (dir.join("example.c"), dir.join("copy.c"));
        std::fs::write(&original, "old\n").unwrap();
        let mut app = App::new(Some(original.clone()));
        app.on_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        let save_as = |app: &mut App, to: &std::path::Path| {
            app.on_key(KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE));
            app.input.set(&to.to_string_lossy());
            app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        };
        save_as(&mut app, &original);
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "old\n", "the existing file is left alone");
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        save_as(&mut app, &copy);
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "xold\n");
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "old\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod replace_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn replace_one_then_all_each_undo_in_one_step() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-replace-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.doc.lines = vec!["cat dog cat".into(), "Cat".into()];
        let key = |app: &mut crate::app::App, c: KeyCode, m: KeyModifiers| app.on_key(KeyEvent::new(c, m));
        key(&mut app, KeyCode::Char('h'), KeyModifiers::CONTROL);
        for c in "cat".chars() {
            key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
        }
        key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
        for c in "owl".chars() {
            key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
        }
        assert_eq!(app.doc.lines[0], "cat dog cat", "typing in the Replace field changes nothing yet");
        key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(app.doc.lines[0], "owl dog cat");
        key(&mut app, KeyCode::Enter, KeyModifiers::ALT);
        assert_eq!(app.doc.lines, vec!["owl dog owl", "owl"], "Replace All ignores case unless Aa is on");
        key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);
        assert_eq!(app.doc.lines, vec!["owl dog cat", "Cat"]);
        key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);
        assert_eq!(app.doc.lines, vec!["cat dog cat", "Cat"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod wrap_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn soft_wrap_shows_long_lines_on_several_rows_and_down_follows_them() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-wrap-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.doc.lines = vec!["alpha beta gamma delta epsilon zeta eta theta".into(), "end".into()];
        app.run(crate::app::Action::ToggleWrap);
        let mut term = Terminal::new(TestBackend::new(30, 12)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let t = app.layout.text;
        let row = |term: &Terminal<TestBackend>, r: u16| -> String {
            let buf = term.backend().buffer();
            (t.x..t.x + t.width).map(|x| buf[(x, t.y + r)].symbol().to_string()).collect::<String>().trim_end().to_string()
        };
        assert_eq!(row(&term, 0), "alpha beta gamma delta");
        assert_eq!(row(&term, 1), "epsilon zeta eta theta");
        assert_eq!(row(&term, 2), "end");
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.doc.cursor.line, 0, "Down goes to the next screen row of the same line");
        assert_eq!(app.doc.cursor.col, 23);
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.doc.cursor.line, 1);
        app.run(crate::app::Action::ToggleWrap);
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        assert!(row(&term, 0).starts_with("alpha beta gamma delta e"), "off again: one row per line");
        assert!(std::fs::read_to_string(dir.join("starlighteditor/settings")).unwrap().contains("soft_wrap=false"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod reopen_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn a_file_reopens_where_the_cursor_was_left() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-reopen-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let path = dir.join("r.txt");
        std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        let mut app = crate::app::App::new(Some(path.clone()));
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(app.quit);
        let app = crate::app::App::new(Some(path));
        assert_eq!((app.doc.cursor.line, app.doc.cursor.col), (2, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod edge_space_tests {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn leading_and_trailing_spaces_show_the_background() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("edge-space-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.line_numbers = false;
        let mut line = " ".repeat(60);
        line += "hello       world";
        line += &" ".repeat(20);
        app.doc.lines = vec![line; 20];
        for (kind, on) in [(crate::bg::Kind::Galaxy(0), true), (crate::bg::Kind::Off, false)] {
            app.backdrop.kind = kind;
            let mut term = Terminal::new(TestBackend::new(110, 24)).unwrap();
            let (mut edge, mut middle, mut pad) = (false, false, false);
            for _ in 0..120 {
                app.backdrop.advance(1.0 / 24.0);
                app.layer_key = None;
                term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
                let buf = term.backend().buffer();
                let x0 = app.layout.text.x;
                for y in app.layout.text.y..app.layout.text.y + app.layout.text.height.min(20) {
                    let at = |c: u16| buf[(x0 + c, y)].symbol() != " ";
                    edge |= (0..57).chain(80..97).any(at);
                    pad |= (57..60).chain(77..80).any(at);
                    middle |= (65..72).any(at);
                }
            }
            assert_eq!(edge, on, "{kind:?}: background in the leading and trailing spaces");
            assert!(!middle, "{kind:?}: spaces between words stay solid");
            assert!(!pad, "{kind:?}: three solid cells either side of the text");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod caret_block_tests {
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;
    use ratatui::Terminal;

    #[test]
    fn starlight_paints_a_teal_block() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("caret-block-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.caret_shape = crate::app::CaretShape::Block;
        app.poke_caret();
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let (x, y) = app.caret.expect("caret");
        assert!(app.caret_painted);
        assert_eq!(term.backend().buffer()[(x, y)].bg, Color::Rgb(0x14, 0xb8, 0xa6));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod script_tests {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn clusters_are_drawn_whole() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("script-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = crate::app::App::new(None);
        app.line_numbers = false;
        app.backdrop.kind = crate::bg::Kind::Off;
        app.doc.lines = vec!["e\u{301}\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}中ที่a".into()];
        let mut term = Terminal::new(TestBackend::new(60, 10)).unwrap();
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        let buf = term.backend().buffer();
        let (x, y) = (app.layout.text.x, app.layout.text.y);
        let cells: Vec<&str> = (0..8).map(|i| buf[(x + i, y)].symbol()).collect();
        assert_eq!(cells[0], "e\u{301}");
        assert_eq!(cells[1], "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}");
        assert_eq!(cells[3], "中");
        assert_eq!(cells[5], "ที่");
        assert_eq!(cells[6], "a");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod menu_key_tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    use crate::app::{App, Mode, ABOUT_MENU};

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn arrows_reach_about_and_enter_opens_it() {
        let _env = crate::TEST_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("starlighteditor-about-test-{}", std::process::id()));
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let mut app = App::new(None);
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        press(&mut app, KeyCode::F(2));
        press(&mut app, KeyCode::Left);
        assert_eq!(app.menu.as_ref().map(|m| m.index), Some(ABOUT_MENU));
        term.draw(|f| crate::ui::draw(f, &mut app)).unwrap();
        press(&mut app, KeyCode::Right);
        assert_eq!(app.menu.as_ref().map(|m| m.index), Some(0));
        for _ in 0..ABOUT_MENU {
            press(&mut app, KeyCode::Right);
        }
        assert_eq!(app.menu.as_ref().map(|m| m.index), Some(ABOUT_MENU));
        press(&mut app, KeyCode::Up);
        assert_eq!(app.mode, Mode::Edit);
        press(&mut app, KeyCode::Enter);
        assert!(app.menu.is_none());
        assert_eq!(app.mode, Mode::About);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
