use ratatui::layout::Rect;

use crate::app::{App, LayerKey, Layout, Mode};

impl App {
    pub(crate) fn prepare_frame(&mut self, area: Rect) -> u16 {
        let bar_h = match self.mode {
            Mode::Find if self.replacing => 2,
            Mode::Find | Mode::Prompt(_) => 1,
            _ => 0,
        };
        let status = area.height - 1;
        let edit_h = area.height - 2 - bar_h;
        let digits = self.doc.lines.len().to_string().len().max(3) as u16;
        let gutter = if self.line_numbers { digits + 2 } else { 1 };
        let edit = Rect { x: 0, y: 1, width: area.width, height: edit_h };
        let text = Rect { x: gutter, y: 1, width: area.width.saturating_sub(gutter + 1), height: edit_h };
        self.layout = Layout { area, edit, gutter, text, bar: (bar_h > 0).then_some(status - bar_h), status };

        if self.doc.first_changed != usize::MAX {
            self.widest = None;
        }
        self.widest_line();
        if std::mem::take(&mut self.center) {
            self.center_cursor();
        }
        if self.follow {
            self.reveal_cursor();
            self.follow = false;
        }
        self.scroll_y = self.scroll_y.min(self.max_scroll());
        self.scroll_sub = self.scroll_sub.min(self.rows(self.scroll_y).len() - 1);
        self.scroll_x = self.scroll_x.min(self.max_scroll_x());

        if self.doc.first_changed != usize::MAX {
            self.hl.invalidate(self.doc.first_changed);
            self.doc.first_changed = usize::MAX;
        }
        self.hl_pending = self.hl.ensure(&self.doc.lines, self.scroll_y, self.scroll_y + edit_h as usize);

        let layer_w = area.width - 1;
        self.backdrop.resize(layer_w as usize, (area.height - 2) as usize);
        let dim: f32 = 1.0;
        let b = &self.backdrop;
        let key = LayerKey { stamp: b.stamp, kind: b.kind, intensity: b.intensity(), dim: dim.to_bits(), see_through: self.see_through() };
        if self.layer_key != Some(key) {
            self.backdrop.transparent = self.see_through();
            self.backdrop.layer(self.theme.bg, dim, &mut self.layer);
            self.layer_key = Some(key);
        }
        layer_w
    }
}
