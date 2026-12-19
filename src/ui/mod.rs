mod browser;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

use crate::app::{App, LayerKey, Layout, Meter, Mode, NameBox, PromptKind, StatusField, Target, MENUS, METER_LABEL};
use crate::domain::background::LEVELS;
use crate::domain::text::{cluster_width, clusters, display_col};
use crate::i18n::t;
use crate::domain::theme::Colors;

type Palette = Colors;

fn rgb(c: u32) -> Color {
    if c == crate::domain::theme::TERMINAL_BG {
        return Color::Reset;
    }
    Color::Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub(crate) fn set(buf: &mut Buffer, x: u16, y: u16, ch: char, fg: u32, bg: u32) {
    let ch = if ch.is_control() { '·' } else { ch };
    if let Some(cell) = buf.cell_mut((x, y)) {
        cell.set_char(ch).set_fg(rgb(fg)).set_bg(rgb(bg));
    }
}

pub(crate) fn set_cluster(buf: &mut Buffer, x: u16, y: u16, g: &str, fg: u32, bg: u32) {
    let mut cs = g.chars();
    match (cs.next(), cs.next()) {
        (Some(c), None) => set(buf, x, y, c, fg, bg),
        (Some(c), Some(_)) if !c.is_control() => {
            let clean: String = g.chars().filter(|c| !c.is_control()).collect();
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_symbol(&clean).set_fg(rgb(fg)).set_bg(rgb(bg));
            }
        }
        _ => set(buf, x, y, '·', fg, bg),
    }
}

pub(crate) fn fill(buf: &mut Buffer, r: Rect, fg: u32, bg: u32) {
    let r = r.intersection(buf.area);
    for y in r.y..r.y + r.height {
        for x in r.x..r.x + r.width {
            set(buf, x, y, ' ', fg, bg);
        }
    }
}

pub(crate) fn put(buf: &mut Buffer, x: u16, y: u16, s: &str, fg: u32, bg: u32, max: u16) -> u16 {
    let mut used = 0u16;
    for (_, _, g) in clusters(s) {
        let w = cluster_width(g, used as usize) as u16;
        if used + w > max || x + used >= buf.area.width {
            break;
        }
        set_cluster(buf, x + used, y, g, fg, bg);
        if w == 2 {
            if let Some(c) = buf.cell_mut((x + used + 1, y)) {
                c.reset();
                c.set_bg(rgb(bg));
            }
        }
        used += w;
    }
    used
}

pub(crate) fn put_right(buf: &mut Buffer, right: u16, y: u16, s: &str, fg: u32, bg: u32) -> u16 {
    let w = s.width() as u16;
    let x = right.saturating_sub(w);
    put(buf, x, y, s, fg, bg, w);
    x
}

pub fn menu_title_x(index: usize) -> u16 {
    2 + MENUS.iter().take(index).map(|m| t(m).width() as u16 + 3).sum::<u16>()
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.hits.clear();
    let (fg, bg) = (app.colors.fg, app.colors.bg);
    let buf = f.buffer_mut();
    fill(buf, area, fg, bg);
    if area.width < 20 || area.height < 5 {
        put(buf, 0, 0, &t("window too small"), fg, bg, area.width);
        app.caret = None;
        return;
    }
    app.caret = draw_all(buf, app, area);
    app.caret_painted = false;
    let block = app.nav || app.caret_shape == crate::domain::settings::CaretShape::Block;
    if let (Some((x, y)), Some(c), true) = (app.caret, app.theme.cursor_color(), block) {
        app.caret_painted = true;
        if app.caret_on() {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_fg(rgb(app.theme.bg)).set_bg(rgb(c));
            }
        }
    }
}

fn draw_all(buf: &mut Buffer, app: &mut App, area: Rect) -> Option<(u16, u16)> {
    let p = app.colors.clone();
    let p = &p;
    let bar_h = match app.mode {
        Mode::Find if app.replacing => 2,
        Mode::Find | Mode::Prompt(_) => 1,
        _ => 0,
    };
    let status = area.height - 1;
    let edit_h = area.height - 2 - bar_h;
    let digits = app.doc.lines.len().to_string().len().max(3) as u16;
    let gutter = if app.line_numbers { digits + 2 } else { 1 };
    let edit = Rect { x: 0, y: 1, width: area.width, height: edit_h };
    let text = Rect { x: gutter, y: 1, width: area.width.saturating_sub(gutter + 1), height: edit_h };
    app.layout = Layout { area, edit, gutter, text, bar: (bar_h > 0).then_some(status - bar_h), status };

    if app.doc.first_changed != usize::MAX {
        app.widest = None;
    }
    app.widest_line();
    if std::mem::take(&mut app.center) {
        app.center_cursor();
    }
    if app.follow {
        app.reveal_cursor();
        app.follow = false;
    }
    app.scroll_y = app.scroll_y.min(app.max_scroll());
    app.scroll_sub = app.scroll_sub.min(app.rows(app.scroll_y).len() - 1);
    app.scroll_x = app.scroll_x.min(app.max_scroll_x());

    if app.doc.first_changed != usize::MAX {
        app.hl.invalidate(app.doc.first_changed);
        app.doc.first_changed = usize::MAX;
    }
    app.hl_pending = app.hl.ensure(&app.doc.lines, app.scroll_y, app.scroll_y + edit_h as usize);

    let layer_w = area.width - 1;
    app.backdrop.resize(layer_w as usize, (area.height - 2) as usize);
    let dim: f32 = 1.0;
    let b = &app.backdrop;
    let key = LayerKey { stamp: b.stamp, kind: b.kind, intensity: b.intensity(), dim: dim.to_bits(), see_through: app.see_through() };
    let mut layer = std::mem::take(&mut app.layer);
    if app.layer_key != Some(key) {
        app.backdrop.transparent = app.see_through();
        app.backdrop.layer(app.theme.bg, dim, &mut layer);
        app.layer_key = Some(key);
    }

    let mut cursor = draw_text(buf, app, p, &layer, layer_w);
    app.layer = layer;
    draw_scrollbar(buf, app, p);
    draw_status(buf, app, p);
    if let Some(y) = app.layout.bar {
        cursor = draw_bar(buf, app, p, y);
    }
    draw_menu_bar(buf, app, p);
    if app.menu.is_some() {
        draw_menu(buf, app, p);
        let view_menu = app.menu.as_ref().is_some_and(|m| m.index == 2);
        let covered = |(x, y): (u16, u16)| app.hits.iter().any(|(r, t)| *t == Target::MenuBox && x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height);
        if !view_menu || cursor.is_some_and(covered) {
            cursor = None;
        }
    }
    match app.mode {
        Mode::Help => {
            draw_help(buf, app, p);
            cursor = None;
        }
        Mode::About => {
            draw_about(buf, app, p);
            cursor = None;
        }
        Mode::Confirm(_) => {
            draw_confirm(buf, app, p);
            cursor = None;
        }
        Mode::ConfirmDelete => {
            draw_confirm_delete(buf, app, p);
            cursor = None;
        }
        Mode::StatusEdit(_) | Mode::RenameFile => cursor = app.status_caret,
        Mode::Browser => cursor = browser::draw(buf, app, p),
        Mode::ThemePicker => cursor = Some(draw_picker(buf, app, p)),
        Mode::ThemeEditor => cursor = draw_editor(buf, app, p),
        _ => {}
    }
    cursor
}

fn draw_text(buf: &mut Buffer, app: &mut App, p: &Palette, layer: &[crate::domain::background::Cell], layer_w: u16) -> Option<(u16, u16)> {
    let Layout { edit, text, gutter, .. } = app.layout;
    app.hits.push((Rect { x: 0, y: edit.y, width: gutter, height: edit.height }, Target::Gutter));
    app.hits.push((text, Target::Text));
    let theme_bg = app.theme.bg;
    let sel = app.doc.selection();
    let bg_on = app.backdrop.kind != crate::domain::background::Kind::Off;
    let finding = app.mode == Mode::Find && !app.find.text.is_empty();
    let cur = app.doc.cursor;
    let mut cursor = None;
    let mut screen = Vec::with_capacity(edit.height as usize);
    let (mut l, mut sub) = (app.scroll_y, app.scroll_sub);
    while screen.len() < edit.height as usize && l < app.doc.lines.len() {
        let rows = app.rows(l);
        for (i, &start) in rows.iter().enumerate().skip(sub) {
            if screen.len() < edit.height as usize {
                screen.push((l, start, rows.get(i + 1).map_or(usize::MAX, |r| r.0), i == 0));
            }
        }
        (l, sub) = (l + 1, 0);
    }

    for r in 0..edit.height {
        let y = edit.y + r;
        let row = &layer[(r as usize * layer_w as usize).min(layer.len())..];
        for x in 0..layer_w {
            if let Some(c) = row.get(x as usize) {
                let ch = c.ch;
                let cb = if c.bg == theme_bg { p.bg } else { c.bg };
                set(buf, x, y, ch, c.fg, cb);
            }
        }
        let Some(&(line_no, (c0, d0, b0), c1, first_row)) = screen.get(r as usize) else { continue };
        let bg_at = |buf: &Buffer, x: u16| buf.cell((x, y)).map_or(p.bg, |c| match c.bg {
            Color::Rgb(r, g, b) => u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b),
            _ => p.bg,
        });

        if app.line_numbers && first_row {
            let n = (line_no + 1).to_string();
            let fg = if line_no == cur.line { p.fg } else { p.line_no };
            let x0 = gutter - 1 - n.len() as u16;
            for (i, ch) in n.chars().enumerate() {
                let x = x0 + i as u16;
                let b = bg_at(buf, x);
                set(buf, x, y, ch, fg, b);
            }
        }

        let line = &app.doc.lines[line_no];
        let spans = app.hl.spans_for(line_no);
        let (sel_from, sel_to, sel_eol) = match sel {
            Some((a, b)) if a.line <= line_no && line_no <= b.line => {
                let from = if a.line == line_no { a.col } else { 0 };
                let to = if b.line == line_no { b.col } else { usize::MAX };
                (from, to, b.line > line_no)
            }
            _ => (1, 0, false),
        };
        let found = if finding { app.matches_in(line) } else { Vec::new() };
        let is_blank = |c: char| c == ' ' || c == '\t';
        let (text_from, text_to) = match line.chars().position(|c| !is_blank(c)) {
            Some(first) if bg_on => (first, line.chars().count() - line.chars().rev().position(|c| !is_blank(c)).unwrap_or(0)),
            None if bg_on => (usize::MAX, 0),
            _ => (0, usize::MAX),
        };

        let last_row = c1 == usize::MAX;
        let shift = if app.soft_wrap { d0 } else { app.scroll_x };
        let mut dc = d0;
        let mut span_i = 0;
        let right = shift + text.width as usize;
        for (ci, bi, g) in clusters(&line[b0..]) {
            let (ci, bi) = (ci + c0, bi + b0);
            if ci >= c1 {
                break;
            }
            let ch = g.chars().next().unwrap_or(' ');
            let w = cluster_width(g, dc);
            let start = dc;
            dc += w;
            if dc <= shift {
                continue;
            }
            if start >= right {
                break;
            }
            while span_i < spans.len() && spans[span_i].1 <= bi {
                span_i += 1;
            }
            let fg = spans.get(span_i).filter(|s| s.0 <= bi).map_or(p.syntax[0], |s| p.syntax[s.2 as usize % p.syntax.len()]);
            let special = if ci >= sel_from && ci < sel_to {
                Some(p.sel)
            } else if found.iter().any(|&(s, e)| ci >= s && ci < e) {
                Some(p.found)
            } else {
                None
            };
            let blank = ch == ' ' || ch == '\t';
            if blank && special.is_none() && (ci < text_from || ci >= text_to) {
                continue;
            }
            for k in 0..w {
                let d = start + k;
                if d < shift || d >= right {
                    continue;
                }
                let x = text.x + (d - shift) as u16;
                let b = special.unwrap_or(p.bg);
                if blank {
                    set(buf, x, y, ' ', fg, b);
                    continue;
                }
                if k == 0 {
                    if w == 2 && d + 1 >= right {
                        set(buf, x, y, ' ', fg, b);
                    } else {
                        set_cluster(buf, x, y, g, fg, b);
                    }
                } else if let Some(c) = buf.cell_mut((x, y)) {
                    c.reset();
                    c.set_bg(rgb(b));
                }
            }
        }
        if text_from < text_to && text_to != usize::MAX {
            let (first, last) = (display_col(line, text_from), display_col(line, text_to));
            let char_at = |d: usize| {
                let mut at = 0;
                for (i, _, g) in clusters(line) {
                    let w = cluster_width(g, at);
                    if d < at + w {
                        return i;
                    }
                    at += w;
                }
                line.chars().count() + (d - at)
            };
            for d in (first.saturating_sub(3)..first).chain(last..last + 3) {
                let i = char_at(d);
                let marked = (i >= sel_from && i < sel_to) || found.iter().any(|&(s, e)| i >= s && i < e);
                if !marked && i >= c0 && (i < c1 || last_row) && d >= shift && d < right {
                    set(buf, text.x + (d - shift) as u16, y, ' ', p.fg, p.bg);
                }
            }
        }
        if sel_eol && last_row {
            let d = dc;
            if d >= shift && d < right {
                let x = text.x + (d - shift) as u16;
                set(buf, x, y, ' ', p.fg, p.sel);
            }
        }
        if line_no == cur.line && app.mode == Mode::Edit && cur.col >= c0 && (cur.col < c1 || last_row) {
            let d = display_col(line, cur.col);
            if d >= shift && d < right {
                cursor = Some((text.x + (d - shift) as u16, y));
            }
        }
    }
    cursor
}

fn draw_scrollbar(buf: &mut Buffer, app: &mut App, p: &Palette) {
    let t = app.layout.text;
    let x = app.layout.area.width - 1;
    let (top, len) = app.thumb();
    let hot = matches!(app.hover, Some(Target::Thumb));
    for r in 0..t.height {
        let on = r >= top && r < top + len;
        let (ch, fg, bg) = if on { (' ', p.fg, if hot { p.accent } else { p.frame }) } else { ('│', p.raised, p.panel) };
        set(buf, x, t.y + r, ch, fg, bg);
    }
    app.hits.push((Rect { x, y: t.y, width: 1, height: t.height }, Target::Track));
    app.hits.push((Rect { x, y: t.y + top, width: 1, height: len }, Target::Thumb));
}

fn draw_status(buf: &mut Buffer, app: &mut App, p: &Palette) {
    let y = app.layout.status;
    let w = app.layout.area.width;
    fill(buf, Rect { x: 0, y, width: w, height: 1 }, p.fg, p.panel);
    let c = app.doc.cursor;
    let col = display_col(&app.doc.lines[c.line], c.col) + 1;
    let mut right = w - 1;
    let hot = app.hover == Some(Target::StatusHelp);
    let (hf, hb) = if hot { (p.accent_fg, p.accent) } else { (p.dim, p.panel) };
    let hx = put_right(buf, right, y, &t(" F1 Help "), hf, hb);
    app.hits.push((Rect { x: hx, y, width: right - hx, height: 1 }, Target::StatusHelp));
    right = hx;
    right = right.saturating_sub(3);
    if app.nav {
        right = put_right(buf, right, y, &t(" NAV "), p.accent_fg, p.accent).saturating_sub(2);
    }
    let mut caret = None;
    for (label, value, target, field) in [(format!(", {} ", t("Col")), col, Target::StatusCol, StatusField::Column), (format!("{} ", t("Ln")), c.line + 1, Target::StatusLn, StatusField::Line)] {
        let editing = app.mode == Mode::StatusEdit(field);
        let text = value.to_string();
        let w = if editing { (app.input.text.width() as u16 + 2).max(6) } else { text.width() as u16 };
        let x = right.saturating_sub(w);
        if editing {
            caret = Some(draw_input(buf, x, y, w, &app.input, p));
        } else {
            let hot = app.hover == Some(target);
            let (fg, bg) = if hot { (p.accent_fg, p.accent) } else { (p.fg, p.panel) };
            put(buf, x, y, &text, fg, bg, w);
        }
        app.hits.push((Rect { x, y, width: w, height: 1 }, target));
        right = put_right(buf, x, y, &label, p.dim, p.panel);
    }
    app.status_caret = caret;
    let room = right.saturating_sub(2);
    let left_end = {
        let name = app.doc_name();
        let (used, name_w) = if app.mode == Mode::RenameFile {
            let w = (app.input.text.width() as u16 + 3).clamp(4, room.max(4));
            let (caret, start) = draw_input_at(buf, 0, y, w, &app.input, p);
            app.status_caret = Some(caret);
            app.name_box = Some(NameBox { x: 1, start });
            (w, w)
        } else {
            let hot = app.hover == Some(Target::StatusName);
            let (fg, bg) = if hot { (p.accent_fg, p.accent) } else { (p.fg, p.panel) };
            let w = put(buf, 1, y, &name, fg, bg, room);
            (1 + w, w + 1)
        };
        app.hits.push((Rect { x: 0, y, width: name_w + 1, height: 1 }, Target::StatusName));
        let dirty = if app.doc.dirty { " ●" } else { "" };
        let (more, color) = match app.message_text() {
            Some(m) => (format!("  {m}"), p.accent_hi),
            None => (format!("{dirty}  {}", t(app.hl.name())), p.dim),
        };
        used + put(buf, used, y, &more, color, p.panel, room.saturating_sub(used))
    };
    draw_path(buf, app, p, y, left_end + 3, right.saturating_sub(3));
}

fn draw_path(buf: &mut Buffer, app: &App, p: &Palette, y: u16, from: u16, to: u16) {
    let Some(path) = &app.doc.path else { return };
    if to <= from + 4 {
        return;
    }
    let abs = if path.is_absolute() { path.clone() } else { std::env::current_dir().map_or_else(|_| path.clone(), |d| d.join(path)) };
    let full = abs.to_string_lossy().into_owned();
    let room = ((to - from) as usize).min(app.layout.area.width as usize / 2);
    let mut text = full.clone();
    if text.width() > room {
        if let Some(home) = crate::store::paths::home() {
            if let Some(rest) = full.strip_prefix(&home) {
                text = format!("~{rest}");
            }
        }
    }
    if text.width() > room {
        let sep = std::path::MAIN_SEPARATOR;
        let parts: Vec<&str> = text.split(crate::store::paths::is_sep).collect();
        let mut tail = String::new();
        for part in parts.iter().rev() {
            let next = if tail.is_empty() { part.to_string() } else { format!("{part}{sep}{tail}") };
            if next.width() + 4 > room {
                break;
            }
            tail = next;
        }
        text = if tail.is_empty() {
            let keep: String = text.chars().rev().take(room.saturating_sub(3)).collect::<Vec<_>>().into_iter().rev().collect();
            format!("...{keep}")
        } else {
            format!("...{sep}{tail}")
        };
    }
    let w = text.width() as u16;
    let centre = (app.layout.area.width.saturating_sub(w)) / 2;
    let x = centre.clamp(from, to - w);
    put(buf, x, y, &text, p.fg, p.panel, w);
}

pub(crate) fn draw_input(buf: &mut Buffer, x: u16, y: u16, w: u16, input: &crate::domain::input::Input, p: &Palette) -> (u16, u16) {
    draw_input_at(buf, x, y, w, input, p).0
}

pub(crate) fn draw_input_at(buf: &mut Buffer, x: u16, y: u16, w: u16, input: &crate::domain::input::Input, p: &Palette) -> ((u16, u16), usize) {
    fill(buf, Rect { x, y, width: w, height: 1 }, p.fg, p.raised);
    let room = w.saturating_sub(2) as usize;
    let start = input.cur.saturating_sub(room);
    let sel = input.selection();
    let mut cx = x + 1;
    for (i, _, g) in clusters(&input.text).skip_while(|&(i, _, _)| i < start) {
        let cw = cluster_width(g, 0) as u16;
        if cx + cw > x + 1 + room as u16 {
            break;
        }
        let selected = sel.is_some_and(|(a, b)| i >= a && i < b);
        let (fg, bg) = if selected { (p.sel_fg, p.list_sel) } else { (p.fg, p.raised) };
        set_cluster(buf, cx, y, g, fg, bg);
        if cw == 2 {
            if let Some(c) = buf.cell_mut((cx + 1, y)) {
                c.reset();
                c.set_bg(rgb(bg));
            }
        }
        cx += cw;
    }
    let before: String = input.text.chars().skip(start).take(input.cur - start).collect();
    ((x + 1 + before.width() as u16, y), start)
}

fn draw_bar(buf: &mut Buffer, app: &mut App, p: &Palette, y: u16) -> Option<(u16, u16)> {
    let w = app.layout.area.width;
    fill(buf, Rect { x: 0, y, width: w, height: 1 }, p.fg, p.panel);
    match app.mode {
        Mode::Find => {
            let (find, replace) = (t(" Find "), t(" Replace "));
            let label_w = if app.replacing { find.width().max(replace.width()) } else { find.width() };
            let mut x = put(buf, 0, y, &find, p.dim, p.panel, w).max(label_w as u16);
            let tail = 34u16;
            let field = w.saturating_sub(x + tail).clamp(10, 50);
            let mut cur = draw_input(buf, x, y, field, &app.find, p);
            app.hits.push((Rect { x, y, width: field, height: 1 }, Target::BarInput));
            let button = |buf: &mut Buffer, app: &mut App, x: u16, y: u16, s: &str, t: Target, on: bool| -> u16 {
                let hot = app.hover == Some(t);
                let (fg, bg) = if on || hot { (p.accent_fg, p.accent) } else { (p.fg, p.raised) };
                let used = put(buf, x, y, s, fg, bg, w.saturating_sub(x));
                app.hits.push((Rect { x, y, width: used, height: 1 }, t));
                used + 1
            };
            if app.replacing {
                let y2 = y + 1;
                fill(buf, Rect { x: 0, y: y2, width: w, height: 1 }, p.fg, p.panel);
                let x2 = put(buf, 0, y2, &replace, p.dim, p.panel, w).max(label_w as u16);
                let rcur = draw_input(buf, x2, y2, field, &app.replace, p);
                app.hits.push((Rect { x: x2, y: y2, width: field, height: 1 }, Target::ReplaceInput));
                let bx = x2 + field + 1;
                let bx = bx + button(buf, app, bx, y2, &replace, Target::ReplaceOne, false);
                button(buf, app, bx, y2, &t(" All "), Target::ReplaceAll, false);
                if app.replace_focus {
                    cur = rcur;
                }
            }
            x += field + 1;
            x += button(buf, app, x, y, " Aa ", Target::BarToggle, app.find_case);
            x += button(buf, app, x, y, " ↑ ", Target::BarPrev, false);
            x += button(buf, app, x, y, " ↓ ", Target::BarNext, false);
            let count = match app.find_count {
                Some(0) => t(" no matches"),
                Some(1) => t(" 1 match"),
                Some(n) => tf!(" {n} matches", n = n),
                None => String::new(),
            };
            put(buf, x, y, &count, p.dim, p.panel, w.saturating_sub(x + 4));
            let hot = app.hover == Some(Target::BarClose);
            put(buf, w - 4, y, " ✕ ", if hot { p.accent_fg } else { p.fg }, if hot { p.accent } else { p.raised }, 3);
            app.hits.push((Rect { x: w - 4, y, width: 3, height: 1 }, Target::BarClose));
            Some(cur)
        }
        Mode::Prompt(kind) => {
            let (label, hint) = match kind {
                PromptKind::SaveAs => (" Save as ", "  Tab completes · Enter saves · Esc cancels "),
                PromptKind::Goto => (" Go to line ", "  Enter goes · Esc cancels "),
                PromptKind::RenameTheme => (" Rename theme ", "  Enter renames · Esc cancels "),
            };
            let (label, hint) = (t(label), t(hint));
            let x = put(buf, 0, y, &label, p.dim, p.panel, w);
            let hint_w = (hint.width() as u16).min(w / 3);
            let field = w.saturating_sub(x + hint_w + 1).max(8);
            let cur = draw_input(buf, x, y, field, &app.input, p);
            put(buf, x + field, y, &hint, p.dim, p.panel, w.saturating_sub(x + field));
            Some(cur)
        }
        _ => None,
    }
}

fn draw_menu_bar(buf: &mut Buffer, app: &mut App, p: &Palette) {
    let w = app.layout.area.width;
    fill(buf, Rect { x: 0, y: 0, width: w, height: 1 }, p.fg, p.panel);
    let open = app.menu.as_ref().map(|m| m.index);
    for (i, name) in MENUS.iter().enumerate() {
        let name = &t(name);
        let x = menu_title_x(i);
        let rect = Rect { x: x - 1, y: 0, width: name.width() as u16 + 2, height: 1 };
        let hovered = app.hover == Some(Target::Menu(i));
        let (fg, bg) = if open == Some(i) {
            (p.accent_fg, p.accent)
        } else if hovered {
            (p.fg, p.raised)
        } else {
            (p.fg, p.panel)
        };
        fill(buf, rect, fg, bg);
        put(buf, x, 0, name, fg, bg, rect.width);
        app.hits.push((rect, Target::Menu(i)));
    }
}

pub(crate) fn frame_box(buf: &mut Buffer, r: Rect, p: &Palette) {
    fill(buf, r, p.fg, p.panel);
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.width - 1, r.y + r.height - 1);
    for x in x0..=x1 {
        set(buf, x, y0, '─', p.frame, p.panel);
        set(buf, x, y1, '─', p.frame, p.panel);
    }
    for y in y0..=y1 {
        set(buf, x0, y, '│', p.frame, p.panel);
        set(buf, x1, y, '│', p.frame, p.panel);
    }
    set(buf, x0, y0, '┌', p.frame, p.panel);
    set(buf, x1, y0, '┐', p.frame, p.panel);
    set(buf, x0, y1, '└', p.frame, p.panel);
    set(buf, x1, y1, '┘', p.frame, p.panel);
}

fn draw_menu(buf: &mut Buffer, app: &mut App, p: &Palette) {
    let Some(menu) = app.menu.as_ref().filter(|m| !m.items.is_empty()) else { return };
    let area = app.layout.area;
    let label_w = menu.items.iter().map(|i| if i.meter.is_some() { 2 + meter_label(&menu.items) + 13 } else { i.label.width() + 2 }).max().unwrap_or(4) as u16;
    let key_w = menu.items.iter().map(|i| i.key.width()).max().unwrap_or(0) as u16;
    let width = (label_w + key_w + 5).min(area.width);
    let height = (menu.items.len() as u16 + 2).min(area.height - 1);
    let x = (menu_title_x(menu.index) - 1).min(area.width - width);
    let rect = Rect { x, y: 1, width, height };
    frame_box(buf, rect, p);
    let items = menu.items.clone();
    let hover = menu.hover;
    app.hits.push((rect, Target::MenuBox));
    for (i, item) in items.iter().enumerate() {
        let y = rect.y + 1 + i as u16;
        if y >= rect.y + rect.height - 1 {
            break;
        }
        let row = Rect { x: rect.x + 1, y, width: rect.width - 2, height: 1 };
        if item.is_sep() {
            for cx in rect.x..rect.x + rect.width {
                set(buf, cx, y, '─', p.frame, p.panel);
            }
            set(buf, rect.x, y, '├', p.frame, p.panel);
            set(buf, rect.x + rect.width - 1, y, '┤', p.frame, p.panel);
            continue;
        }
        if item.heading {
            let tw = item.label.width() as u16;
            put(buf, row.x + row.width.saturating_sub(tw) / 2, y, &item.label, p.dim, p.panel, row.width);
            continue;
        }
        if let Some(m) = item.meter {
            draw_meter(buf, app, p, row, m, &item.label, meter_label(&items));
            continue;
        }
        let enabled = item.action.is_some();
        let (fg, bg) = if hover == Some(i) && enabled {
            (p.accent_fg, p.accent)
        } else if enabled {
            (p.fg, p.panel)
        } else {
            (p.dim, p.panel)
        };
        fill(buf, row, fg, bg);
        let check = if item.checked == Some(true) { "✓ " } else { "  " };
        put(buf, row.x, y, &format!("{check}{}", item.label), fg, bg, row.width.saturating_sub(key_w + 1));
        if !item.key.is_empty() {
            put_right(buf, row.x + row.width - 1, y, item.key, if hover == Some(i) { fg } else { p.dim }, bg);
        }
        if enabled {
            app.hits.push((row, Target::MenuItem(i)));
        }
    }
}

pub fn meter_label(items: &[crate::app::MenuItem]) -> usize {
    items.iter().filter(|i| i.meter.is_some()).map(|i| i.label.width() + 1).max().unwrap_or(0).max(METER_LABEL)
}

fn draw_meter(buf: &mut Buffer, app: &mut App, p: &Palette, row: Rect, m: Meter, label: &str, label_w: usize) {
    let v = app.level(m);
    let hot = match app.hover {
        Some(Target::MeterCell(hm, n)) if hm == m => Some(n),
        _ => None,
    };
    fill(buf, row, p.fg, p.panel);
    put(buf, row.x + 2, row.y, label, p.fg, p.panel, label_w as u16);
    let x0 = row.x + 2 + label_w as u16;
    for n in 1..=LEVELS {
        let x = x0 + u16::from(n - 1);
        let (ch, fg) = match hot {
            Some(h) if n <= h => ('▮', if n <= v { p.accent_hi } else { p.dim }),
            _ if n <= v => ('▮', p.accent_hi),
            _ => ('▯', p.dim),
        };
        let bg = if hot == Some(n) { p.raised } else { p.panel };
        set(buf, x, row.y, ch, fg, bg);
        app.hits.push((Rect { x, y: row.y, width: 1, height: 1 }, Target::MeterCell(m, n)));
    }
    put(buf, x0 + u16::from(LEVELS) + 1, row.y, &format!("{v:>2}"), p.fg, p.panel, 2);
}

pub(crate) fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let (w, h) = (w.min(area.width), h.min(area.height));
    Rect { x: (area.width - w) / 2, y: (area.height - h) / 2, width: w, height: h }
}

fn draw_lines_box(buf: &mut Buffer, app: &mut App, p: &Palette, title: &str, lines: &[(&str, &str)]) {
    let w = lines.iter().map(|(a, b)| a.width() + b.width() + 4).max().unwrap_or(20).max(title.width() + 4) as u16 + 4;
    let r = centered(app.layout.area, w, lines.len() as u16 + 4);
    frame_box(buf, r, p);
    app.hits.push((r, Target::Dialog));
    put(buf, r.x + (r.width - title.width() as u16) / 2, r.y, title, p.fg, p.panel, r.width);
    let key_w = lines.iter().map(|(a, _)| a.width()).max().unwrap_or(0) as u16;
    for (i, (k, v)) in lines.iter().enumerate() {
        let y = r.y + 2 + i as u16;
        if y >= r.y + r.height - 1 {
            break;
        }
        put(buf, r.x + 3, y, k, if v.is_empty() { p.dim } else { p.fg }, p.panel, r.width - 4);
        put(buf, r.x + 5 + key_w, y, v, p.dim, p.panel, r.width.saturating_sub(key_w + 7));
    }
}

fn draw_help(buf: &mut Buffer, app: &mut App, p: &Palette) {
    let lines = [
        ("Ctrl+O / Ctrl+S", "open (file browser), save; F12 save as, Ctrl+Shift+N new"),
        ("Ctrl+Z / Ctrl+R", "undo, redo (Ctrl+Y redoes too)"),
        ("Ctrl+K / Ctrl+U", "cut the line (again: add the next), uncut"),
        ("Ctrl+B / Ctrl+N", "previous page, next page"),
        ("Ctrl+X / C / V", "cut, copy, paste (whole line if nothing selected)"),
        ("Ctrl+A", "select all"),
        ("Ctrl+F, F3, Shift+F3", "find, next, previous"),
        ("Ctrl+H", "replace: Tab switches fields, Enter replaces one, Alt+Enter all"),
        ("Ctrl+G", "go to line"),
        ("Shift+arrows", "select"),
        ("Ctrl/Alt+arrows", "move by word"),
        ("Tab / Shift+Tab", "indent, outdent"),
        ("F2", "open the menus with the keyboard"),
        ("F10 / F11", "cursor blinks slower, faster"),
        ("Ctrl+T", "choose a theme (live preview)"),
        ("F5", "next background: off, Starlight 1-7"),
        ("F6 / F7", "background fainter, brighter"),
        ("F8 / F9", "background slower, faster"),
        ("F4", "WASD mode: W A S D move, Q E by word, Shift selects; Esc or F4 leaves"),
        ("Ctrl+L", "redraw the whole screen"),
        ("Ctrl+Q", "quit"),
        ("", ""),
        ("Mouse", ""),
        ("click, drag", "place the cursor, select"),
        ("double, triple click", "select a word, a line"),
        ("line numbers", "click or drag to select whole lines"),
        ("scrollbar", "click or drag; wheel scrolls (Shift for sideways)"),
    ];
    let lines: Vec<(String, String)> = lines.iter().map(|(k, v)| (t(k), t(v))).collect();
    let lines: Vec<(&str, &str)> = lines.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    draw_lines_box(buf, app, p, &t(" Keys & Mouse "), &lines);
}

fn draw_about(buf: &mut Buffer, app: &mut App, p: &Palette) {
    let version = tf!("version {v}", v = env!("CARGO_PKG_VERSION"));
    let settings_dir = crate::store::paths::config_dir().map_or_else(String::new, |d| crate::store::paths::contract(&d.to_string_lossy()));
    let lines = ["Starlight Editor se, sedit", version.as_str(), settings_dir.as_str()];
    let w = lines.iter().map(|l| l.width()).max().unwrap_or(10) as u16 + 8;
    let r = centered(app.layout.area, w, lines.len() as u16 + 4);
    frame_box(buf, r, p);
    app.hits.push((r, Target::Dialog));
    for (k, l) in lines.iter().enumerate() {
        put(buf, r.x + (r.width - l.width() as u16) / 2, r.y + 2 + k as u16, l, p.fg, p.panel, r.width - 2);
    }
}

fn draw_confirm(buf: &mut Buffer, app: &mut App, p: &Palette) {
    let q = tf!("Save changes to {name}?", name = app.doc_name());
    draw_question(buf, app, p, &q, &[&t(" Yes "), &t(" No "), &t(" Cancel ")]);
}

fn draw_confirm_delete(buf: &mut Buffer, app: &mut App, p: &Palette) {
    let q = tf!("Delete the theme {name}?", name = app.theme.name);
    draw_question(buf, app, p, &q, &[&t(" Delete "), &t(" Cancel ")]);
}

fn draw_question(buf: &mut Buffer, app: &mut App, p: &Palette, q: &str, buttons: &[&str]) {
    let bw: u16 = buttons.iter().map(|b| b.width() as u16 + 2).sum();
    let w = (q.width() as u16 + 6).max(bw + 4);
    let r = centered(app.layout.area, w, 7);
    frame_box(buf, r, p);
    app.hits.push((r, Target::Dialog));
    put(buf, r.x + (r.width - q.width() as u16) / 2, r.y + 2, q, p.fg, p.panel, r.width - 2);
    let mut x = r.x + (r.width - bw) / 2 + 1;
    for (i, b) in buttons.iter().enumerate() {
        let hot = app.hover == Some(Target::Button(i)) || app.dialog_focus == i;
        let (fg, bg) = if hot { (p.accent_fg, p.accent) } else { (p.fg, p.raised) };
        let used = put(buf, x, r.y + 4, b, fg, bg, r.width);
        app.hits.push((Rect { x, y: r.y + 4, width: used, height: 1 }, Target::Button(i)));
        x += used + 2;
    }
}

pub(crate) fn button(buf: &mut Buffer, app: &mut App, p: &Palette, (x, y): (u16, u16), label: &str, t: Target, primary: bool) -> u16 {
    let hot = app.hover == Some(t);
    let (fg, bg) = if hot || primary { (p.accent_fg, p.accent) } else { (p.fg, p.raised) };
    let used = put(buf, x, y, label, fg, bg, label.width() as u16);
    app.hits.push((Rect { x, y, width: used, height: 1 }, t));
    used
}

fn draw_picker(buf: &mut Buffer, app: &mut App, p: &Palette) -> (u16, u16) {
    let area = app.layout.area;
    let r = centered(area, 72, area.height.saturating_sub(4));
    frame_box(buf, r, p);
    app.hits.push((r, Target::Dialog));
    let title = &t(" Choose Theme ");
    put(buf, r.x + (r.width - title.width() as u16) / 2, r.y, title, p.fg, p.panel, r.width);
    let (ix, iw) = (r.x + 2, r.width - 4);
    let search = t("Search ");
    put(buf, ix, r.y + 1, &search, p.dim, p.panel, search.width() as u16);
    let count = format!("{} of {} themes", app.picker.list.len(), app.themes.len());
    let field = iw.saturating_sub(count.width() as u16 + 9);
    let cursor = draw_input(buf, ix + 7, r.y + 1, field, &app.picker.filter, p);
    put_right(buf, ix + iw, r.y + 1, &count, p.dim, p.panel);

    let list = Rect { x: ix, y: r.y + 3, width: iw, height: r.height.saturating_sub(6) };
    app.picker.height = list.height as usize;
    app.hits.push((list, Target::ThemeList));
    let (sel, off) = (app.picker.selected, app.picker.offset);
    for row in 0..list.height as usize {
        let i = off + row;
        let Some(&ti) = app.picker.list.get(i) else { break };
        let y = list.y + row as u16;
        let rect = Rect { x: list.x, y, width: list.width, height: 1 };
        let (fg, bg) = if i == sel {
            (p.accent_fg, p.accent)
        } else if app.hover == Some(Target::ThemeRow(i)) {
            (p.fg, p.raised)
        } else {
            (p.fg, p.panel)
        };
        fill(buf, rect, fg, bg);
        let t = &app.themes[ti];
        let name = if t.custom { format!("★ {}", t.name) } else { t.name.clone() };
        put(buf, rect.x + 1, y, &name, fg, bg, rect.width.saturating_sub(36));
        let sw = rect.x + rect.width.saturating_sub(34);
        if rect.width >= 40 {
            for (k, c) in std::iter::once(t.bg).chain(t.ansi.iter().copied()).enumerate() {
                let x = sw + k as u16 * 2;
                set(buf, x, y, '█', c, bg);
                set(buf, x + 1, y, '█', c, bg);
            }
        }
        app.hits.push((rect, Target::ThemeRow(i)));
    }
    if app.picker.list.is_empty() {
        put(buf, list.x + 1, list.y, &t("no themes match"), p.dim, p.panel, list.width);
    }
    let by = r.y + r.height - 2;
    put(buf, ix, by, &t("type to filter · ↑↓ preview · Enter keeps"), p.dim, p.panel, iw.saturating_sub(22));
    let cancel = &t(" Cancel ");
    let keep = &t(" Keep ");
    let cx = ix + iw - cancel.width() as u16;
    button(buf, app, p, (cx, by), cancel, Target::ThemeCancel, false);
    button(buf, app, p, (cx - keep.width() as u16 - 2, by), keep, Target::ThemeKeep, true);
    cursor
}

const SAMPLES: [&str; 11] = ["plain text", "fn if return", "print()", "String u32", "#[derive]", "count self", "true None", "42 3.14", "\"hello\"", "'\\n' \\d+", "// a note"];

fn draw_editor(buf: &mut Buffer, app: &mut App, p: &Palette) -> Option<(u16, u16)> {
    let area = app.layout.area;
    let rows = crate::app::theme_ui::editor_rows();
    let r = centered(area, 70, rows.len() as u16 + 10);
    frame_box(buf, r, p);
    app.hits.push((r, Target::Dialog));
    let title = format!(" {} · {} ", t("Theme Colors"), app.theme.name);
    put(buf, r.x + (r.width.saturating_sub(title.width() as u16)) / 2, r.y, &title, p.fg, p.panel, r.width - 2);
    let (ix, iw) = (r.x + 2, r.width - 4);
    let mut cursor = None;
    for (i, label) in rows.iter().enumerate() {
        let y = r.y + 2 + i as u16;
        let row = Rect { x: ix, y, width: iw, height: 1 };
        let selected = app.editor.row == i;
        let (fg, bg) = if selected {
            (p.accent_fg, p.accent)
        } else if app.hover == Some(Target::EditorRow(i)) || app.hover == Some(Target::EditorHex(i)) {
            (p.fg, p.raised)
        } else {
            (p.fg, p.panel)
        };
        fill(buf, row, fg, bg);
        put(buf, ix + 1, y, &t(label), fg, bg, 12);
        app.hits.push((row, Target::EditorRow(i)));
        let c = crate::app::theme_ui::row_color(&app.theme, i);
        set(buf, ix + 13, y, '█', c, bg);
        set(buf, ix + 14, y, '█', c, bg);
        let hx = ix + 16;
        match (&app.editor.hex, selected) {
            (Some(input), true) => cursor = Some(draw_input(buf, hx, y, 10, input, p)),
            _ => {
                put(buf, hx + 1, y, &format!("#{c:06x}"), fg, bg, 8);
            }
        }
        app.hits.push((Rect { x: hx, y, width: 10, height: 1 }, Target::EditorHex(i)));
        let sx = ix + 28;
        let sample_w = iw.saturating_sub(29);
        fill(buf, Rect { x: sx, y, width: sample_w, height: 1 }, p.fg, if i == 2 { p.sel } else { p.bg });
        let (text, color) = match i {
            0 => ("background", p.dim),
            1 => ("plain text", p.syntax[0]),
            2 => ("selected text", p.syntax[0]),
            n => (SAMPLES[n - 2], p.syntax[n - 2]),
        };
        put(buf, sx + 1, y, text, color, if i == 2 { p.sel } else { p.bg }, sample_w.saturating_sub(1));
    }
    let py = r.y + 3 + rows.len() as u16;
    put(buf, ix, py, &t("Palette"), p.dim, p.panel, 12);
    let palette: Vec<u32> = std::iter::once(app.theme.bg).chain(std::iter::once(app.theme.fg)).chain(app.theme.ansi.iter().copied()).collect();
    for (k, &c) in palette.iter().enumerate() {
        let x = ix + 9 + k as u16 * 3;
        if x + 2 > ix + iw {
            break;
        }
        let hot = app.hover == Some(Target::Swatch(c));
        set(buf, x, py, if hot { '▐' } else { '█' }, c, p.panel);
        set(buf, x + 1, py, if hot { '▌' } else { '█' }, c, p.panel);
        app.hits.push((Rect { x, y: py, width: 2, height: 1 }, Target::Swatch(c)));
    }
    let hint_y = py + 1;
    put(buf, ix, hint_y, &t("↑↓ row · click a swatch, or Enter to type #hex · Del resets"), p.dim, p.panel, iw);
    let by = r.y + r.height - 2;
    if let Some(input) = &app.editor.naming {
        put(buf, ix, by, &t("Name"), p.dim, p.panel, 5);
        let field = iw.saturating_sub(5 + 9 + 10);
        cursor = Some(draw_input(buf, ix + 5, by, field, input, p));
        app.hits.push((Rect { x: ix + 5, y: by, width: field, height: 1 }, Target::EditorName));
        button(buf, app, p, (ix + iw - 9 - 10, by), &t(" Save "), Target::EditorSaveNew, true);
        button(buf, app, p, (ix + iw - 8, by), &t(" Cancel "), Target::EditorCancel, false);
        return cursor;
    }
    let mut x = ix;
    x += button(buf, app, p, (x, by), &t(" Save as New Theme… "), Target::EditorSaveNew, false) + 2;
    if app.theme.custom {
        x += button(buf, app, p, (x, by), &t(" Save "), Target::EditorSave, true) + 2;
    }
    button(buf, app, p, (x, by), &t(" Reset Row "), Target::EditorReset, false);
    button(buf, app, p, (ix + iw - 8, by), &t(" Cancel "), Target::EditorCancel, false);
    cursor
}

#[cfg(test)]
mod tests {
    #[test]
    fn control_characters_never_reach_the_terminal() {
        let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 8, 1));
        super::put(&mut buf, 0, 0, "a\x1b]\u{9b}\u{7f}\u{7}b", 0, 0, 8);
        let shown: String = (0..7).map(|x| buf[(x, 0)].symbol().to_string()).collect();
        assert_eq!(shown, "a·]···b");
    }
}
