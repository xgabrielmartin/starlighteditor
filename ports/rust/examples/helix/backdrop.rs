use std::time::{Duration, Instant};

use helix_view::graphics::{Color, Rect};
use helix_view::view::ViewPosition;
use helix_view::{Document, Theme};
use tui::buffer::Buffer as Surface;

pub struct Backdrop {
    layer: Option<bgcore::Stars>,
    cells: Vec<bgcore::Cell>,
    size: (usize, usize),
    intensity: u8,
    speed: u8,
    last: Option<Instant>,
    stamp: Option<Instant>,
}

fn env_level(name: &str, default: u8) -> u8 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn rgb(c: u32) -> Color {
    Color::Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

impl Backdrop {
    pub fn from_env() -> Backdrop {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(7, |d| d.as_millis() as u32);
        let layer = std::env::var("STARLIGHT").ok().and_then(|v| v.parse::<u8>().ok()).and_then(|n| {
            let n = n.clamp(1, 7);
            let dir = std::env::var("STARLIGHT_SKIES").unwrap_or_else(|_| "shared/skies".into());
            std::fs::read(format!("{dir}/starlight{n}.bin"))
                .ok()
                .filter(|p| p.len() == bgcore::SKY_BYTES)
                .map(|photo| bgcore::Stars::new(seed, photo, bgcore::sky_flags(n)))
        });
        if layer.is_some() {
            let redraw = helix_event::redraw_requester();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(1000 / 24));
                redraw();
            });
        }
        Backdrop {
            layer,
            cells: Vec::new(),
            size: (0, 0),
            intensity: env_level("STARLIGHT_INTENSITY", 10),
            speed: env_level("STARLIGHT_SPEED", 3),
            last: None,
            stamp: None,
        }
    }

    pub fn draw(&mut self, doc: &Document, offset: ViewPosition, inner: Rect, surface: &mut Surface, theme: &Theme) {
        let Some(layer) = &mut self.layer else { return };
        let screen = surface.area;
        let size = (usize::from(screen.width), usize::from(screen.height));
        let base = match theme.get("ui.background").bg {
            Some(Color::Rgb(r, g, b)) => Some(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)),
            _ => None,
        };
        let now = Instant::now();
        let fresh = self.stamp.is_none_or(|t| now.duration_since(t) > Duration::from_millis(5));
        if fresh || self.size != size {
            if self.size != size {
                self.size = size;
                layer.resize(size.0, size.1);
            }
            let dt = self.last.map_or(0.0, |t| now.duration_since(t).as_secs_f64());
            self.last = Some(now);
            layer.advance(dt, self.speed);
            layer.paint(base.unwrap_or(0), self.intensity, base.is_none(), &mut self.cells);
        }
        self.stamp = Some(now);

        let text = doc.text();
        let first_line = text.char_to_line(offset.anchor.min(text.len_chars()));
        let lines = text.len_lines() - usize::from(text.len_chars() > 0 && text.line(text.len_lines() - 1).len_chars() == 0);
        let blank_bg = theme.get("ui.background").bg.unwrap_or(Color::Reset);
        for row in 0..usize::from(inner.height) {
            let line_idx = first_line + row;
            let (from, to) = if line_idx < lines {
                let line = text.line(line_idx).to_string();
                let (from, to) = bgcore::line_span(line.trim_end_matches(['\n', '\r']), doc.tab_width());
                let shift = offset.horizontal_offset;
                (from.saturating_sub(shift), to.saturating_sub(shift))
            } else {
                (0, 0)
            };
            let y = inner.y + row as u16;
            for col in 0..usize::from(inner.width) {
                if (from..to).contains(&col) {
                    continue;
                }
                let x = inner.x + col as u16;
                let cell = &mut surface[(x, y)];
                if cell.symbol.as_str() != " " || cell.bg != blank_bg {
                    continue;
                }
                let Some(c) = self.cells.get(usize::from(y) * size.0 + usize::from(x)) else { continue };
                if c.ch == ' ' && Some(c.bg) == base {
                    continue;
                }
                let mut buf = [0u8; 4];
                cell.set_symbol(c.ch.encode_utf8(&mut buf));
                cell.set_fg(rgb(c.fg));
                if base != Some(c.bg) {
                    cell.set_bg(rgb(c.bg));
                }
            }
        }
    }
}
