use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Input, Mode, Target};
use crate::domain::theme::Colors;
use crate::i18n::t;
use crate::ui::{button, centered, draw_input, fill, frame_box, put, put_right, set};

const CAP: usize = 10_000;
const ICON_W: u16 = 16;
const ICON_H: u16 = 4;
const COLUMN_W: u16 = 28;
pub const CURRENT: usize = usize::MAX - 1;
pub const PREVIEW: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileView {
    Icon,
    List,
    Column,
}

impl FileView {
    pub fn name(self) -> &'static str {
        match self {
            FileView::Icon => "icon",
            FileView::List => "list",
            FileView::Column => "column",
        }
    }
    pub fn parse(s: &str) -> Option<FileView> {
        match s {
            "icon" => Some(FileView::Icon),
            "list" => Some(FileView::List),
            "column" => Some(FileView::Column),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
    Kind,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_link: bool,
    pub is_exec: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

impl Entry {
    fn kind(&self) -> String {
        if self.is_dir {
            return t("Folder");
        }
        match Path::new(&self.name).extension().and_then(|e| e.to_str()) {
            Some(e) => tf!("{name} file", name = e.to_uppercase()),
            None => t("File"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub dir: PathBuf,
    pub all: Vec<Entry>,
    pub shown: Vec<Entry>,
    pub more: usize,
    pub error: Option<String>,
    pub selected: usize,
    pub offset: usize,
}

pub fn read_listing(dir: &Path, hidden: bool, sort: (SortKey, bool)) -> Listing {
    let mut l = Listing { dir: dir.to_path_buf(), ..Listing::default() };
    match std::fs::read_dir(dir) {
        Ok(rd) => {
            for e in rd.flatten() {
                if l.all.len() >= CAP {
                    l.more += 1;
                    continue;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if !hidden && name.starts_with('.') {
                    continue;
                }
                let path = e.path();
                let link = e.file_type().is_ok_and(|t| t.is_symlink());
                let meta = std::fs::metadata(&path).ok();
                l.all.push(Entry {
                    name,
                    is_dir: meta.as_ref().is_some_and(std::fs::Metadata::is_dir),
                    is_link: link,
                    is_exec: meta.as_ref().is_some_and(|m| m.is_file() && is_executable(m)),
                    size: meta.as_ref().map_or(0, std::fs::Metadata::len),
                    modified: meta.and_then(|m| m.modified().ok()),
                    path,
                });
            }
        }
        Err(e) => l.error = Some(match e.kind() {
            std::io::ErrorKind::PermissionDenied => t("no permission to open this folder"),
            _ => tf!("can't open this folder: {e}", e = e),
        }),
    }
    sort_entries(&mut l.all, sort);
    l.shown = l.all.clone();
    l
}

fn sort_entries(v: &mut [Entry], (key, asc): (SortKey, bool)) {
    v.sort_by(|a, b| {
        let dirs = b.is_dir.cmp(&a.is_dir);
        let by = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Kind => a.kind().cmp(&b.kind()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        };
        dirs.then(if asc { by } else { by.reverse() })
    });
}

pub struct Browser {
    pub view: FileView,
    pub cur: Listing,
    pub parents: Vec<Listing>,
    pub preview: Option<Listing>,
    pub filter: Input,
    pub hidden: bool,
    pub sort: (SortKey, bool),
    pub rows: usize,
    pub per_row: usize,
    pub binary_ok: Option<PathBuf>,
    pub note: Option<String>,
}

impl Browser {
    pub fn new(dir: PathBuf, view: FileView, hidden: bool) -> Browser {
        let mut b = Browser {
            view,
            cur: Listing::default(),
            parents: Vec::new(),
            preview: None,
            filter: Input::default(),
            hidden,
            sort: (SortKey::Name, true),
            rows: 10,
            per_row: 1,
            binary_ok: None,
            note: None,
        };
        b.go(dir, None);
        b
    }

    fn go(&mut self, dir: PathBuf, select: Option<&Path>) {
        let listing = read_listing(&dir, self.hidden, self.sort);
        if let (Some(err), false) = (&listing.error, self.cur.dir.as_os_str().is_empty()) {
            let name = dir.file_name().map_or_else(|| dir.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
            self.note = Some(format!("{name}: {err}"));
            return;
        }
        self.filter = Input::default();
        self.note = None;
        self.cur = listing;
        if let Some(sel) = select {
            if let Some(i) = self.cur.shown.iter().position(|e| e.path == sel) {
                self.cur.selected = i;
            }
        }
        self.refresh_parents();
        self.refresh_preview();
        self.reveal();
    }

    fn refresh_parents(&mut self) {
        if self.view != FileView::Column {
            self.parents.clear();
            return;
        }
        let dir = &self.cur.dir;
        let chain: Vec<&Path> = dir.ancestors().collect();
        self.parents = chain
            .windows(2)
            .rev()
            .map(|w| {
                let (child, parent) = (w[0], w[1]);
                let mut l = read_listing(parent, self.hidden, self.sort);
                l.selected = l.shown.iter().position(|e| e.path == child).unwrap_or(0);
                l
            })
            .collect();
    }

    fn refresh_preview(&mut self) {
        self.preview = match (self.view, self.selected()) {
            (FileView::Column, Some(e)) if e.is_dir => Some(read_listing(&e.path, self.hidden, self.sort)),
            _ => None,
        };
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.cur.shown.get(self.cur.selected)
    }

    fn apply_filter(&mut self) {
        let f = self.filter.text.to_lowercase();
        self.cur.shown = self.cur.all.iter().filter(|e| e.name.to_lowercase().contains(&f)).cloned().collect();
        self.cur.selected = 0;
        self.cur.offset = 0;
        self.refresh_preview();
    }

    pub fn set_view(&mut self, v: FileView) {
        self.view = v;
        self.refresh_parents();
        self.refresh_preview();
        self.reveal();
    }

    fn set_sort(&mut self, key: SortKey) {
        self.sort = if self.sort.0 == key { (key, !self.sort.1) } else { (key, true) };
        let sel = self.selected().map(|e| e.path.clone());
        sort_entries(&mut self.cur.all, self.sort);
        sort_entries(&mut self.cur.shown, self.sort);
        if let Some(p) = sel {
            self.cur.selected = self.cur.shown.iter().position(|e| e.path == p).unwrap_or(0);
        }
        self.reveal();
    }

    pub fn toggle_hidden(&mut self) {
        self.hidden = !self.hidden;
        let sel = self.selected().map(|e| e.path.clone());
        let dir = self.cur.dir.clone();
        self.go(dir, sel.as_deref());
    }

    pub fn up(&mut self) {
        let dir = self.cur.dir.clone();
        if let Some(parent) = dir.parent() {
            self.go(parent.to_path_buf(), Some(&dir));
        }
    }

    fn select(&mut self, i: usize) {
        if self.cur.shown.is_empty() {
            return;
        }
        let i = i.min(self.cur.shown.len() - 1);
        if i != self.cur.selected {
            self.cur.selected = i;
            self.binary_ok = None;
            self.note = None;
            self.refresh_preview();
        }
        self.reveal();
    }

    fn reveal(&mut self) {
        let (row, rows) = match self.view {
            FileView::Icon => (self.cur.selected / self.per_row.max(1), self.rows.max(1)),
            _ => (self.cur.selected, self.rows.max(1)),
        };
        let off = &mut self.cur.offset;
        if row < *off {
            *off = row;
        } else if row >= *off + rows {
            *off = row + 1 - rows;
        }
    }

    pub fn scroll(&mut self, by: isize) {
        let total = match self.view {
            FileView::Icon => self.cur.shown.len().div_ceil(self.per_row.max(1)),
            _ => self.cur.shown.len(),
        };
        let max = total.saturating_sub(self.rows);
        self.cur.offset = (self.cur.offset as isize + by).clamp(0, max as isize) as usize;
    }
}

#[cfg(unix)]
fn is_executable(m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    false
}

fn root_dir() -> PathBuf {
    std::env::current_dir().ok().and_then(|d| d.ancestors().last().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from(std::path::MAIN_SEPARATOR_STR))
}

fn looks_binary(path: &Path) -> bool {
    if !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return false;
    }
    let mut buf = [0u8; 8192];
    let Ok(n) = std::fs::File::open(path).and_then(|mut f| f.read(&mut buf)) else { return false };
    let s = &buf[..n];
    let controls = s.iter().filter(|&&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0c)).count();
    s.contains(&0) || controls * 20 > s.len() || std::str::from_utf8(s).err().is_some_and(|e| e.error_len().is_some())
}

fn human_size(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

fn when(time: Option<SystemTime>) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let Some(time) = time else { return "--".into() };
    let secs = time.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let ago = SystemTime::now().duration_since(time).map_or(0, |d| d.as_secs());
    if ago < 60 {
        return t("just now");
    }
    if ago < 3600 {
        return tf!("{n} min ago", n = ago / 60);
    }
    if ago < 86_400 {
        return tf!("{n} h ago", n = ago / 3600);
    }
    let days = secs.div_euclid(86_400);
    let (y, m, d) = civil(days);
    format!("{d} {} {y}", t(MONTHS[(m - 1) as usize]))
}

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

impl App {
    pub fn open_browser(&mut self) {
        let file_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| {
                let abs = if p.is_absolute() { p.clone() } else { std::env::current_dir().ok()?.join(p) };
                abs.parent().map(Path::to_path_buf)
            })
            .filter(|d| d.is_dir());
        let dir = file_dir.clone().or_else(|| std::env::current_dir().ok()).unwrap_or_else(root_dir);
        let mut b = Browser::new(dir, self.file_view, self.show_hidden);
        if let (Some(name), true) = (self.doc.path.as_ref().and_then(|p| p.file_name()), file_dir.is_some()) {
            if let Some(i) = b.cur.shown.iter().position(|e| e.path.file_name() == Some(name)) {
                b.select(i);
            }
        }
        self.browser = Some(b);
        self.mode = Mode::Browser;
    }

    fn browser_close(&mut self) {
        if let Some(b) = &self.browser {
            self.show_hidden = b.hidden;
        }
        self.browser = None;
        self.mode = Mode::Edit;
    }

    fn browser_activate(&mut self) {
        let Some(b) = self.browser.as_mut() else { return };
        let Some(e) = b.selected().cloned() else { return };
        if e.is_dir {
            b.go(e.path.clone(), None);
            return;
        }
        if looks_binary(&e.path) && b.binary_ok.as_deref() != Some(e.path.as_path()) {
            b.note = Some(tf!("{name} looks like a binary file; open it again to edit anyway", name = e.name));
            b.binary_ok = Some(e.path.clone());
            return;
        }
        self.browser_close();
        self.load(&e.path);
    }

    pub fn browser_key(&mut self, k: KeyEvent) {
        let Some(b) = self.browser.as_mut() else { return };
        let sel = b.cur.selected;
        let per = b.per_row.max(1);
        let page = b.rows.max(1) * if b.view == FileView::Icon { per } else { 1 };
        match k.code {
            KeyCode::Esc if !b.filter.text.is_empty() => {
                b.filter = Input::default();
                b.apply_filter();
            }
            KeyCode::Esc => self.browser_close(),
            KeyCode::Enter => self.browser_activate(),
            KeyCode::Up if b.view == FileView::Icon => b.select(sel.saturating_sub(per)),
            KeyCode::Down if b.view == FileView::Icon => b.select(sel + per),
            KeyCode::Left if b.view == FileView::Icon => b.select(sel.saturating_sub(1)),
            KeyCode::Right if b.view == FileView::Icon => b.select(sel + 1),
            KeyCode::Left if b.view == FileView::Column => b.up(),
            KeyCode::Right if b.view == FileView::Column => {
                if b.selected().is_some_and(|e| e.is_dir) {
                    self.browser_activate();
                }
            }
            KeyCode::Up => b.select(sel.saturating_sub(1)),
            KeyCode::Down => b.select(sel + 1),
            KeyCode::PageUp => b.select(sel.saturating_sub(page)),
            KeyCode::PageDown => b.select(sel + page),
            KeyCode::Home => b.select(0),
            KeyCode::End => b.select(usize::MAX),
            KeyCode::Backspace if b.filter.text.is_empty() => b.up(),
            _ => {
                if k.modifiers.contains(KeyModifiers::CONTROL) {
                    return;
                }
                if b.filter.key(&k) {
                    b.apply_filter();
                }
            }
        }
    }

    pub fn browser_click(&mut self, target: Option<Target>, double: bool) {
        let Some(b) = self.browser.as_mut() else { return };
        match target {
            Some(Target::BrowserItem(col, i)) => {
                if col == PREVIEW {
                    if let Some(p) = b.preview.as_ref().and_then(|l| l.shown.get(i)).map(|e| e.path.clone()) {
                        let dir = b.selected().map(|e| e.path.clone());
                        if let Some(dir) = dir {
                            b.go(dir, Some(&p));
                            if double {
                                self.browser_activate();
                            }
                        }
                    }
                } else if col < b.parents.len() {
                    let (dir, p) = (b.parents[col].dir.clone(), b.parents[col].shown.get(i).map(|e| e.path.clone()));
                    b.go(dir, p.as_deref());
                    if double {
                        self.browser_activate();
                    }
                } else {
                    b.select(i);
                    let is_dir = b.selected().is_some_and(|e| e.is_dir);
                    if (is_dir && b.view != FileView::Column) || double {
                        self.browser_activate();
                    }
                }
            }
            Some(Target::BrowserCrumb(i)) => {
                let target: Option<PathBuf> = b.cur.dir.ancestors().collect::<Vec<_>>().into_iter().rev().nth(i).map(Path::to_path_buf);
                if let Some(t) = target {
                    let from = b.cur.dir.clone();
                    b.go(t, Some(&from));
                }
            }
            Some(Target::BrowserUp) => b.up(),
            Some(Target::BrowserHeader(key)) => b.set_sort(key),
            Some(Target::BrowserView(v)) => {
                b.set_view(v);
                self.file_view = v;
                crate::store::settings_file::save(self);
            }
            Some(Target::BrowserHidden) => {
                b.toggle_hidden();
                self.show_hidden = b.hidden;
                crate::store::settings_file::save(self);
            }
            Some(Target::BrowserOpen) => self.browser_activate(),
            Some(Target::Dialog | Target::BrowserBody | Target::BrowserFilter) => {}
            _ => self.browser_close(),
        }
    }

    pub fn browser_wheel(&mut self, by: isize) {
        if let Some(b) = self.browser.as_mut() {
            b.scroll(by);
        }
    }
}

fn entry_color(e: &Entry, p: &Colors) -> u32 {
    if e.is_link {
        p.link
    } else if e.is_dir {
        p.folder
    } else if e.is_exec {
        p.exec
    } else if e.name.starts_with('.') {
        p.line_no
    } else {
        p.fg
    }
}

pub fn draw(buf: &mut Buffer, app: &mut App, p: &Colors) -> Option<(u16, u16)> {
    let area = app.layout.area;
    let r = centered(area, area.width.saturating_sub(6).max(40), area.height.saturating_sub(3).max(12));
    frame_box(buf, r, p);
    app.hits.push((r, Target::Dialog));
    let title = &t(" Open ");
    put(buf, r.x + (r.width - title.width() as u16) / 2, r.y, title, p.fg, p.panel, r.width);
    let (ix, iw) = (r.x + 2, r.width - 4);
    let b = app.browser.as_ref()?;
    let view = b.view;
    let hidden = b.hidden;

    let ty = r.y + 1;
    let mut x = ix;
    x += button(buf, app, p, (x, ty), " ↑ ", Target::BrowserUp, false) + 1;
    let views = [(t(" Icons "), FileView::Icon), (t(" List "), FileView::List), (t(" Columns "), FileView::Column)];
    let views_w: u16 = views.iter().map(|(l, _)| l.width() as u16 + 1).sum::<u16>() + 6;
    let crumbs_room = (ix + iw).saturating_sub(x + views_w + 1);
    draw_crumbs(buf, app, p, x, ty, crumbs_room);
    let mut vx = ix + iw - views_w + 1;
    for (label, v) in views {
        vx += button(buf, app, p, (vx, ty), &label, Target::BrowserView(v), view == v) + 1;
    }
    button(buf, app, p, (vx, ty), " .* ", Target::BrowserHidden, hidden);

    let fy = r.y + 2;
    put(buf, ix, fy, &t("Filter"), p.dim, p.panel, 7);
    let b = app.browser.as_ref()?;
    let caret = draw_input(buf, ix + 7, fy, iw.min(40).saturating_sub(7), &b.filter, p);
    app.hits.push((Rect { x: ix + 7, y: fy, width: iw.min(40).saturating_sub(7), height: 1 }, Target::BrowserFilter));
    let count = match (b.cur.shown.len(), b.cur.more) {
        (n, 0) => tf!("{n} items", n = n),
        (n, m) => tf!("{n} items (+{m} not shown)", n = n, m = m),
    };
    put_right(buf, ix + iw, fy, &count, p.dim, p.panel);

    let body = Rect { x: ix, y: r.y + 4, width: iw, height: r.height.saturating_sub(7) };
    app.hits.push((body, Target::BrowserBody));
    match view {
        FileView::Icon => draw_icons(buf, app, p, body),
        FileView::List => draw_list(buf, app, p, body),
        FileView::Column => draw_columns(buf, app, p, body),
    }

    let by = r.y + r.height - 2;
    let b = app.browser.as_ref()?;
    let msg = b.cur.error.clone().or_else(|| b.note.clone()).unwrap_or_else(|| t("Single Click Folders • Double Click Files to Open"));
    let warn = b.cur.error.is_some() || b.note.is_some();
    let cancel = &t(" Cancel ");
    let open = &t(" Open ");
    let cx = ix + iw - cancel.width() as u16;
    let ox = cx - open.width() as u16 - 2;
    put(buf, ix, by, &msg, if warn { p.accent_hi } else { p.dim }, p.panel, ox.saturating_sub(ix + 1));
    button(buf, app, p, (ox, by), open, Target::BrowserOpen, true);
    button(buf, app, p, (cx, by), cancel, Target::BrowserCancel, false);
    Some(caret)
}

fn draw_crumbs(buf: &mut Buffer, app: &mut App, p: &Colors, x: u16, y: u16, room: u16) {
    let Some(b) = app.browser.as_ref() else { return };
    let parts: Vec<String> = b
        .cur
        .dir
        .ancestors()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|a| a.file_name().map_or_else(|| a.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned()))
        .collect();
    let widths: Vec<u16> = parts.iter().map(|s| s.width() as u16 + 3).collect();
    let mut first = 0;
    while first + 1 < parts.len() && widths[first..].iter().sum::<u16>() + 2 > room {
        first += 1;
    }
    let mut cx = x;
    if first > 0 {
        cx += put(buf, cx, y, "… ", p.dim, p.panel, 2);
    }
    let last = parts.len() - 1;
    for (i, part) in parts.iter().enumerate().skip(first) {
        let label = format!(" {part} ");
        let w = (label.width() as u16).min((x + room).saturating_sub(cx));
        if w == 0 {
            break;
        }
        let t = Target::BrowserCrumb(i);
        let hot = app.hover == Some(t);
        let (fg, bg) = if hot { (p.accent_fg, p.accent) } else if i == last { (p.fg, p.raised) } else { (p.fg, p.panel) };
        put(buf, cx, y, &label, fg, bg, w);
        app.hits.push((Rect { x: cx, y, width: w, height: 1 }, t));
        cx += w;
        if i != last && cx < x + room {
            cx += put(buf, cx, y, "›", p.dim, p.panel, 1);
        }
    }
}

fn row_colors(app: &App, p: &Colors, t: Target, selected: bool) -> (u32, u32) {
    if selected {
        (p.sel_fg, p.list_sel)
    } else if app.hover == Some(t) {
        (p.fg, p.raised)
    } else {
        (p.fg, p.panel)
    }
}

fn entry_name(e: &Entry) -> String {
    let mut s = e.name.clone();
    if e.is_dir {
        s.push('/');
    }
    if e.is_link {
        s.push_str(" ↗");
    }
    s
}

fn draw_scrollbar(buf: &mut Buffer, p: &Colors, x: u16, y: u16, h: u16, total: usize, offset: usize) {
    if total <= h as usize || h == 0 {
        return;
    }
    let len = ((h as usize * h as usize) / total).clamp(1, h as usize) as u16;
    let top = ((offset * (h - len) as usize) / (total - h as usize).max(1)) as u16;
    for r in 0..h {
        let on = r >= top && r < top + len;
        set(buf, x, y + r, if on { '█' } else { '│' }, if on { p.frame } else { p.raised }, p.panel);
    }
}

fn draw_list(buf: &mut Buffer, app: &mut App, p: &Colors, body: Rect) {
    let Some(b) = app.browser.as_mut() else { return };
    let w = body.width.saturating_sub(1);
    let (size_w, date_w, kind_w) = (10u16, 14u16, 14u16);
    let name_w = w.saturating_sub(size_w + date_w + kind_w + 3);
    b.rows = body.height.saturating_sub(1) as usize;
    let sort = b.sort;
    let headers = [(t("Name"), SortKey::Name, body.x, name_w), (t("Size"), SortKey::Size, body.x + name_w + 1, size_w), (t("Modified"), SortKey::Modified, body.x + name_w + size_w + 2, date_w), (t("Kind"), SortKey::Kind, body.x + name_w + size_w + date_w + 3, kind_w)];
    for (label, key, x, cw) in headers {
        let arrow = if sort.0 == key { if sort.1 { " ▲" } else { " ▼" } } else { "" };
        let t = Target::BrowserHeader(key);
        let hot = app.hover == Some(t);
        let (fg, bg) = if hot { (p.accent_fg, p.accent) } else { (p.dim, p.panel) };
        fill(buf, Rect { x, y: body.y, width: cw, height: 1 }, fg, bg);
        put(buf, x + 1, body.y, &format!("{label}{arrow}"), fg, bg, cw.saturating_sub(1));
        app.hits.push((Rect { x, y: body.y, width: cw, height: 1 }, t));
    }
    let Some(b) = app.browser.as_ref() else { return };
    let (off, sel) = (b.cur.offset, b.cur.selected);
    let items: Vec<Entry> = b.cur.shown.iter().skip(off).take(body.height.saturating_sub(1) as usize).cloned().collect();
    let total = b.cur.shown.len();
    for (k, e) in items.iter().enumerate() {
        let i = off + k;
        let y = body.y + 1 + k as u16;
        let t = Target::BrowserItem(CURRENT, i);
        let (fg, bg) = row_colors(app, p, t, i == sel);
        let row = Rect { x: body.x, y, width: w, height: 1 };
        fill(buf, row, fg, bg);
        let name_fg = if i == sel { fg } else { entry_color(e, p) };
        put(buf, body.x + 1, y, &entry_name(e), name_fg, bg, name_w.saturating_sub(1));
        let size = if e.is_dir { "--".to_string() } else { human_size(e.size) };
        put_right(buf, body.x + name_w + size_w, y, &size, fg, bg);
        put(buf, body.x + name_w + size_w + 3, y, &when(e.modified), fg, bg, date_w - 1);
        put(buf, body.x + name_w + size_w + date_w + 4, y, &e.kind(), fg, bg, kind_w - 1);
        app.hits.push((row, t));
    }
    draw_scrollbar(buf, p, body.x + w, body.y + 1, body.height.saturating_sub(1), total, off);
}

fn draw_icons(buf: &mut Buffer, app: &mut App, p: &Colors, body: Rect) {
    let Some(b) = app.browser.as_mut() else { return };
    let w = body.width.saturating_sub(1);
    let per = (w / ICON_W).max(1) as usize;
    let rows = (body.height / ICON_H).max(1) as usize;
    b.per_row = per;
    b.rows = rows;
    let (off, sel) = (b.cur.offset, b.cur.selected);
    let total_rows = b.cur.shown.len().div_ceil(per);
    let items: Vec<(usize, Entry)> = b.cur.shown.iter().enumerate().skip(off * per).take(rows * per).map(|(i, e)| (i, e.clone())).collect();
    for (i, e) in items {
        let k = i - off * per;
        let (cx, cy) = (body.x + (k % per) as u16 * ICON_W, body.y + (k / per) as u16 * ICON_H);
        let cell = Rect { x: cx, y: cy, width: ICON_W - 1, height: ICON_H - 1 };
        let t = Target::BrowserItem(CURRENT, i);
        let (fg, bg) = row_colors(app, p, t, i == sel);
        fill(buf, cell, fg, bg);
        let icon_x = cx + (ICON_W - 1 - 6) / 2;
        if e.is_dir {
            let c = if i == sel { fg } else { entry_color(&e, p) };
            put(buf, icon_x, cy, "▗▄▖   ", c, bg, 6);
            put(buf, icon_x, cy + 1, "▐████▌", c, bg, 6);
        } else {
            let c = if i == sel { fg } else { entry_color(&e, p) };
            let ext: String = Path::new(&e.name).extension().and_then(|x| x.to_str()).unwrap_or("").chars().take(3).collect();
            put(buf, icon_x, cy, " ▛▀▀▜ ", c, bg, 6);
            put(buf, icon_x, cy + 1, &format!(" ▌{:<3}", ext.to_uppercase()), c, bg, 6);
        }
        let mut name = entry_name(&e);
        let max = (ICON_W - 2) as usize;
        if name.width() > max {
            name = format!("{}…", name.chars().take(max - 1).collect::<String>());
        }
        put(buf, cx + (ICON_W - 1).saturating_sub(name.width() as u16) / 2, cy + 2, &name, fg, bg, ICON_W - 1);
        app.hits.push((cell, t));
    }
    draw_scrollbar(buf, p, body.x + w, body.y, body.height, total_rows * ICON_H as usize, off * ICON_H as usize);
}

fn draw_column(buf: &mut Buffer, app: &mut App, p: &Colors, l: &Listing, col: usize, area: Rect) {
    let Rect { x, width, .. } = area;
    let body = area;
    let active = col == CURRENT;
    let h = body.height as usize;
    let off = if active { l.offset } else { l.selected.saturating_sub(h.saturating_sub(1)) };
    for (k, e) in l.shown.iter().skip(off).take(h).enumerate() {
        let i = off + k;
        let y = body.y + k as u16;
        let t = Target::BrowserItem(col, i);
        let on_path = i == l.selected && col != PREVIEW;
        let (fg, bg) = if on_path && active {
            (p.sel_fg, p.list_sel)
        } else if on_path || app.hover == Some(t) {
            (p.fg, p.raised)
        } else {
            (p.fg, p.panel)
        };
        let row = Rect { x, y, width: width - 1, height: 1 };
        fill(buf, row, fg, bg);
        let name_fg = if on_path && active { fg } else { entry_color(e, p) };
        put(buf, x + 1, y, &e.name, name_fg, bg, width.saturating_sub(4));
        if e.is_dir {
            put(buf, x + width - 3, y, "›", fg, bg, 1);
        }
        app.hits.push((row, t));
    }
    if let Some(err) = &l.error {
        put(buf, x + 1, body.y, err, p.accent_hi, p.panel, width.saturating_sub(2));
    } else if l.shown.is_empty() {
        put(buf, x + 1, body.y, &t("empty"), p.dim, p.panel, width.saturating_sub(2));
    }
    for r in 0..body.height {
        set(buf, x + width - 1, body.y + r, '│', p.raised, p.panel);
    }
}

fn draw_columns(buf: &mut Buffer, app: &mut App, p: &Colors, body: Rect) {
    let Some(mut b) = app.browser.take() else { return };
    b.rows = body.height as usize;
    let fits = (body.width / COLUMN_W).max(1) as usize;
    let mut cols: Vec<(&Listing, usize)> = b.parents.iter().enumerate().map(|(i, l)| (l, i)).collect();
    cols.push((&b.cur, CURRENT));
    if let Some(pv) = &b.preview {
        cols.push((pv, PREVIEW));
    }
    let skip = cols.len().saturating_sub(fits);
    for (k, (l, col)) in cols.into_iter().skip(skip).enumerate() {
        let x = body.x + k as u16 * COLUMN_W;
        let width = if k + 1 == fits { body.width - k as u16 * COLUMN_W } else { COLUMN_W };
        draw_column(buf, app, p, l, col, Rect { x, width: width.min(body.x + body.width - x), ..body });
    }
    app.browser = Some(b);
}

#[cfg(test)]
mod tests {
    #[test]
    fn spots_binary_files() {
        assert!(super::looks_binary(std::path::Path::new("src/galaxy_bg.bin")));
        assert!(!super::looks_binary(std::path::Path::new("src/browser.rs")));
    }
}
