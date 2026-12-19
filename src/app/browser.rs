use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::{App, Mode, Target};
use crate::domain::input::Input;
use crate::domain::settings::FileView;
use crate::store::listing::{self, Entry};
use crate::store::paths;
use crate::i18n::t;

const CAP: usize = 10_000;
pub(crate) const CURRENT: usize = usize::MAX - 1;
pub(crate) const PREVIEW: usize = usize::MAX;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SortKey {
    Name,
    Size,
    Modified,
    Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sort {
    pub(crate) key: SortKey,
    pub(crate) ascending: bool,
}

pub(crate) fn entry_kind(e: &Entry) -> String {
    if e.is_dir {
        return t("Folder");
    }
    match Path::new(&e.name).extension().and_then(|e| e.to_str()) {
        Some(e) => tf!("{name} file", name = e.to_uppercase()),
        None => t("File"),
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Listing {
    pub(crate) dir: PathBuf,
    pub(crate) all: Vec<Entry>,
    pub(crate) shown: Vec<Entry>,
    pub(crate) more: usize,
    pub(crate) error: Option<String>,
    pub(crate) selected: usize,
    pub(crate) offset: usize,
}

fn read_listing(dir: &Path, hidden: bool, sort: Sort) -> Listing {
    let mut l = Listing { dir: dir.to_path_buf(), ..Listing::default() };
    match listing::read_dir(dir, hidden, CAP) {
        Ok(contents) => {
            l.all = contents.entries;
            l.more = contents.more;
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

fn sort_entries(v: &mut [Entry], Sort { key, ascending }: Sort) {
    v.sort_by(|a, b| {
        let dirs = b.is_dir.cmp(&a.is_dir);
        let by = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Kind => entry_kind(a).cmp(&entry_kind(b)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        };
        dirs.then(if ascending { by } else { by.reverse() })
    });
}

pub(crate) struct Browser {
    pub(crate) view: FileView,
    pub(crate) cur: Listing,
    pub(crate) parents: Vec<Listing>,
    pub(crate) preview: Option<Listing>,
    pub(crate) filter: Input,
    pub(crate) hidden: bool,
    pub(crate) sort: Sort,
    pub(crate) rows: usize,
    pub(crate) per_row: usize,
    binary_ok: Option<PathBuf>,
    pub(crate) note: Option<String>,
}

impl Browser {
    pub(crate) fn new(dir: PathBuf, view: FileView, hidden: bool) -> Browser {
        let mut b = Browser {
            view,
            cur: Listing::default(),
            parents: Vec::new(),
            preview: None,
            filter: Input::default(),
            hidden,
            sort: Sort { key: SortKey::Name, ascending: true },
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

    pub(crate) fn selected(&self) -> Option<&Entry> {
        self.cur.shown.get(self.cur.selected)
    }

    fn apply_filter(&mut self) {
        let f = self.filter.text.to_lowercase();
        self.cur.shown = self.cur.all.iter().filter(|e| e.name.to_lowercase().contains(&f)).cloned().collect();
        self.cur.selected = 0;
        self.cur.offset = 0;
        self.refresh_preview();
    }

    pub(crate) fn set_view(&mut self, v: FileView) {
        self.view = v;
        self.refresh_parents();
        self.refresh_preview();
        self.reveal();
    }

    fn set_sort(&mut self, key: SortKey) {
        self.sort = Sort { key, ascending: self.sort.key != key || !self.sort.ascending };
        let sel = self.selected().map(|e| e.path.clone());
        sort_entries(&mut self.cur.all, self.sort);
        sort_entries(&mut self.cur.shown, self.sort);
        if let Some(p) = sel {
            self.cur.selected = self.cur.shown.iter().position(|e| e.path == p).unwrap_or(0);
        }
        self.reveal();
    }

    fn toggle_hidden(&mut self) {
        self.hidden = !self.hidden;
        let sel = self.selected().map(|e| e.path.clone());
        let dir = self.cur.dir.clone();
        self.go(dir, sel.as_deref());
    }

    pub(crate) fn up(&mut self) {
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

    pub(crate) fn scroll(&mut self, by: isize) {
        let total = match self.view {
            FileView::Icon => self.cur.shown.len().div_ceil(self.per_row.max(1)),
            _ => self.cur.shown.len(),
        };
        let max = total.saturating_sub(self.rows);
        self.cur.offset = (self.cur.offset as isize + by).clamp(0, max as isize) as usize;
    }
}

impl App {
    pub(crate) fn open_browser(&mut self) {
        let file_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| {
                let abs = if p.is_absolute() { p.clone() } else { std::env::current_dir().ok()?.join(p) };
                abs.parent().map(Path::to_path_buf)
            })
            .filter(|d| d.is_dir());
        let dir = file_dir.clone().or_else(|| std::env::current_dir().ok()).unwrap_or_else(paths::root_dir);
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
        if listing::looks_binary(&e.path) && b.binary_ok.as_deref() != Some(e.path.as_path()) {
            b.note = Some(tf!("{name} looks like a binary file; open it again to edit anyway", name = e.name));
            b.binary_ok = Some(e.path.clone());
            return;
        }
        self.browser_close();
        self.load(&e.path);
    }

    pub(crate) fn browser_key(&mut self, k: KeyEvent) {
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

    pub(crate) fn browser_click(&mut self, target: Option<Target>, double: bool) {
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
                self.save_settings();
            }
            Some(Target::BrowserHidden) => {
                b.toggle_hidden();
                self.show_hidden = b.hidden;
                self.save_settings();
            }
            Some(Target::BrowserOpen) => self.browser_activate(),
            Some(Target::Dialog | Target::BrowserBody | Target::BrowserFilter) => {}
            _ => self.browser_close(),
        }
    }

    pub(crate) fn browser_wheel(&mut self, by: isize) {
        if let Some(b) = self.browser.as_mut() {
            b.scroll(by);
        }
    }
}
