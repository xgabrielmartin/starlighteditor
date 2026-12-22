use std::io::{self, stdout, BufWriter, Write};
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event,
    KeyEventKind, MouseEvent, MouseEventKind, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::{cursor, execute, queue};
use crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate, disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::app;
use crate::domain::settings::CaretShape;
use crate::ui;

pub(crate) fn run(app: &mut app::App) -> anyhow::Result<()> {
    enable_raw_mode()?;
    let mut enhanced = false;
    let result = session(app, &mut enhanced);
    restore_terminal(enhanced);
    result
}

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
    event_loop(&mut terminal, app)
}

fn draw(terminal: &mut Terminal<CrosstermBackend<BufWriter<io::Stdout>>>, app: &mut app::App) -> anyhow::Result<()> {
    let started = std::time::Instant::now();
    queue!(terminal.backend_mut(), BeginSynchronizedUpdate, cursor::Hide)?;
    if std::mem::take(&mut app.caret_shape_dirty) {
        let shape = if app.nav { CaretShape::Block } else { app.caret_shape };
        let style = match shape {
            CaretShape::Line => cursor::SetCursorStyle::SteadyBar,
            CaretShape::Block => cursor::SetCursorStyle::SteadyBlock,
            CaretShape::Underscore => cursor::SetCursorStyle::SteadyUnderScore,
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
        let size = terminal.size()?;
        terminal.resize(ratatui::layout::Rect::new(0, 0, size.width, size.height))?;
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

fn event_loop(terminal: &mut Terminal<CrosstermBackend<BufWriter<io::Stdout>>>, app: &mut app::App) -> anyhow::Result<()> {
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
