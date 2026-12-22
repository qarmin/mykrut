use std::{
    collections::HashSet,
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use mykrut_core::{FileEntry, LocalFs, disk_space::DiskSpace};
use zelazo::app::{Modifiers, Task};

use crate::{
    i18n::{tr, trf, trn},
    listing::{self, Sort},
    model::Msg,
    search::Search,
    selection::{Picked, Selection},
};

const TYPEAHEAD_RESET: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    List,
    Grid,
    /// Small icons with the name beside them, in as many columns as fit.
    Compact,
}

impl ViewMode {
    const ALL: [Self; 3] = [Self::List, Self::Grid, Self::Compact];

    /// The `view_mode` of the settings file: 0 list, 1 grid, 2 compact; anything else is a list.
    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn index(self) -> u8 {
        self as u8
    }

    /// The mode Ctrl+G and the view button switch to: list and grid in turn, the compact view back to the list.
    pub fn toggled(self) -> Self {
        match self {
            Self::List => Self::Grid,
            Self::Grid | Self::Compact => Self::List,
        }
    }

    /// Cells in lines (grid and compact), not one row per item.
    pub fn is_cells(self) -> bool {
        self != Self::List
    }

    /// The toolbar icon of this mode.
    pub fn icon(self) -> &'static str {
        match self {
            Self::List => "view-list",
            Self::Grid => "view-grid-medium",
            Self::Compact => "view-compact",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
    First,
    Last,
    PageUp(usize),
    PageDown(usize),
}

pub struct TypeAhead {
    pub buffer: String,
    pub at: Instant,
}

/// One browsing context: a folder, its history, listing and selection.
pub struct Tab {
    pub id: u64,
    pub current: PathBuf,
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
    pub all: Vec<FileEntry>,
    pub order: Vec<u32>,
    pub folders: usize,
    pub selected: Selection,
    pub anchor: Option<usize>,
    pub cursor: Option<usize>,
    pub reveal: u64,
    /// The offset a rubber band held at the edge scrolled to; it wins over revealing the cursor until the band ends.
    pub edge_scroll: Option<f64>,
    /// How this folder is ordered: its own choice, else the default.
    pub sort: Sort,
    /// A path to select once the listing being loaded has it (the target of "open item location").
    pub locate: Option<PathBuf>,
    /// The items a grid shows, reported by the view; drives which thumbnails are loaded.
    pub visible: std::ops::Range<usize>,
    pub loading: bool,
    /// Only the head of a big folder is in `all` so far.
    pub partial: bool,
    pub error: Option<String>,
    pub path_text: String,
    pub editing_path: bool,
    pub listing_token: u64,
    pub free_space: Option<DiskSpace>,
    pub type_ahead: Option<TypeAhead>,
    pub mode: ViewMode,
    pub search: Option<Search>,
}

/// How many entries of a big folder are shown before the rest has been read.
const HEAD: usize = 2000;
const COUNTED_FOLDERS: usize = 20;

impl Tab {
    pub fn new(id: u64, path: PathBuf) -> Self {
        Self {
            id,
            path_text: path.display().to_string(),
            current: path,
            back: Vec::new(),
            forward: Vec::new(),
            all: Vec::new(),
            order: Vec::new(),
            folders: 0,
            selected: Selection::default(),
            anchor: None,
            cursor: None,
            reveal: 0,
            edge_scroll: None,
            sort: Sort::default(),
            locate: None,
            visible: 0..0,
            loading: false,
            partial: false,
            error: None,
            editing_path: false,
            listing_token: 0,
            free_space: None,
            type_ahead: None,
            mode: ViewMode::List,
            search: None,
        }
    }

    /// A new tab on the same folder, without its listing.
    pub fn duplicate(&self, id: u64) -> Self {
        let mut tab = Self::new(id, self.current.clone());
        tab.mode = self.mode;
        tab
    }

    pub fn title(&self) -> String {
        self.current
            .file_name()
            .map_or_else(|| "/".to_owned(), |n| n.to_string_lossy().into_owned())
    }

    pub fn load(&mut self) -> Task<Msg> {
        self.listing_token += 1;
        self.loading = true;
        self.partial = false;
        self.selected.forget_counts();
        let (token, tab, path) = (self.listing_token, self.id, self.current.clone());
        Task::stream(move |sender| Msg::Listed {
            tab,
            token,
            result: crate::mock_chaos::gate("listing")
                .and_then(|()| {
                    LocalFs::list_streaming(&path, HEAD, |mut chunk| {
                        mykrut_core::trash_io::apply_deletion_times(&mut chunk);
                        sender.send(Msg::ListedChunk {
                            tab,
                            token,
                            entries: Arc::new(chunk),
                        });
                    })
                    .map_err(|e| format!("{e:#}"))
                })
                .map(|mut entries| {
                    mykrut_core::trash_io::apply_deletion_times(&mut entries);
                    entries.extend(crate::trash_view::volume_entries(&path));
                    Arc::new(entries)
                }),
            free_space: mykrut_core::disk_space::query(&path),
        })
    }

    pub fn navigate(&mut self, path: PathBuf, record_history: bool) -> Task<Msg> {
        #[cfg(test)]
        if crate::tests_explore::outside_jail(&path) {
            return Task::none();
        }
        if crate::mock::outside_sandbox(&path) {
            self.error = Some(tr("MOCK mode: cannot leave the sandbox").to_owned());
            return Task::none();
        }
        if record_history && path != self.current {
            self.back.push(std::mem::replace(&mut self.current, path));
            self.forward.clear();
        } else {
            self.current = path;
        }
        self.path_text = self.current.display().to_string();
        self.editing_path = false;
        if let Some(search) = self.search.take() {
            search.generation.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        }
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.error = None;
        self.load()
    }

    pub fn go_back(&mut self) -> Task<Msg> {
        match self.back.pop() {
            Some(prev) => {
                self.forward.push(self.current.clone());
                self.navigate(prev, false)
            }
            None => Task::none(),
        }
    }

    pub fn go_forward(&mut self) -> Task<Msg> {
        match self.forward.pop() {
            Some(next) => {
                self.back.push(self.current.clone());
                self.navigate(next, false)
            }
            None => Task::none(),
        }
    }

    pub fn go_up(&mut self) -> Task<Msg> {
        match self.current.parent().map(Path::to_path_buf) {
            Some(parent) => self.navigate(parent, true),
            None => Task::none(),
        }
    }

    pub fn rebuild(&mut self, shown: listing::Shown) {
        self.order = listing::arrange(&self.all, shown, self.sort.key, self.sort.descending);
        self.folders = self.entries().filter(|e| e.is_dir()).count();
        if !self.selected.is_empty() {
            let present: HashSet<&Path> = self
                .order
                .iter()
                .filter_map(|&i| self.all.get(i as usize))
                .map(|e| e.path.as_path())
                .collect();
            self.selected.retain(|p| present.contains(p));
        }
        self.anchor = None;
        self.cursor = None;
    }

    /// Adds a chunk of a listing being streamed; the order is merged, the cursor and anchor stay on their entries.
    pub fn append(&mut self, entries: &[FileEntry], shown: listing::Shown) {
        let from = self.all.len();
        let entry_at = |row: Option<usize>, order: &[u32]| row.and_then(|r| order.get(r).copied());
        let (cursor, anchor) = (entry_at(self.cursor, &self.order), entry_at(self.anchor, &self.order));
        self.all.extend_from_slice(entries);
        self.order = listing::merge_tail(&self.all, &self.order, from, shown, self.sort.key, self.sort.descending);
        let row_of = |entry: Option<u32>| entry.and_then(|e| self.order.iter().position(|&i| i == e));
        (self.cursor, self.anchor) = (row_of(cursor), row_of(anchor));
        self.folders += entries
            .iter()
            .filter(|e| e.is_dir() && (shown.hidden || !e.is_hidden))
            .count();
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn entry(&self, row: usize) -> Option<&FileEntry> {
        self.all.get(*self.order.get(row)? as usize)
    }

    pub fn entries(&self) -> impl Iterator<Item = &FileEntry> {
        self.order.iter().filter_map(|&i| self.all.get(i as usize))
    }

    pub fn clear_listing(&mut self) {
        self.all.clear();
        self.order.clear();
    }

    pub fn selected_entries(&self) -> Vec<&FileEntry> {
        self.entries().filter(|e| self.selected.contains(&e.path)).collect()
    }

    /// In listing order, so batch operations (bulk rename numbering, copies) are deterministic.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        if self.selected.is_empty() {
            return Vec::new();
        }
        let ordered: Vec<PathBuf> = self
            .entries()
            .filter(|e| self.selected.contains(&e.path))
            .map(|e| e.path.clone())
            .collect();
        if ordered.len() == self.selected.len() {
            ordered
        } else {
            self.selected.paths().cloned().collect()
        }
    }

    pub fn in_trash(&self) -> bool {
        crate::trash_view::contains(&self.current)
    }

    pub fn can_go_up(&self) -> bool {
        self.current.parent().is_some()
    }

    /// What is selected, files apart from folders; folders also say how many items they hold, for up to
    /// `COUNTED_FOLDERS` of them (each one is a directory read).
    fn selection_summary(&self) -> Option<String> {
        use crate::format_util::human_size;
        if self.selected.is_empty() {
            return None;
        }
        let dirs = self.selected.folder_count();
        let files = self.selected.len() - dirs;
        let bytes = human_size(self.selected.bytes());
        let inside = (dirs <= COUNTED_FOLDERS).then(|| {
            let count = self.selected.items_in_folders();
            trn(count as u64, "containing {n} item", "containing {n} items", &[])
        });
        let name = |path: &Path| {
            path.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        };
        let selected = |what: &str| trf("{what} selected", &[("what", what)]);
        let text = match (self.selected.single(), dirs, files) {
            (Some((path, picked)), _, _) if !picked.dir => format!("{} ({bytes})", selected(&name(path))),
            (Some((path, _)), _, _) => match inside {
                Some(inside) => format!("{} ({inside})", selected(&name(path))),
                None => selected(&name(path)),
            },
            (None, dirs, 0) => {
                let head = selected(&count_folders(dirs));
                inside.map_or(head.clone(), |inside| format!("{head} ({inside})"))
            }
            (None, 0, files) => format!("{} ({bytes})", selected(&count_files(files))),
            (None, dirs, files) => {
                let head = selected(&count_folders(dirs));
                let head = inside.map_or(head.clone(), |inside| format!("{head} ({inside})"));
                format!("{head}, {} ({bytes})", count_files(files))
            }
        };
        Some(text)
    }

    pub fn status(&self) -> String {
        if let Some(error) = &self.error {
            return error.clone();
        }
        if self.loading {
            let folder = self.current.display().to_string();
            if self.partial {
                return trn(
                    self.all.len() as u64,
                    "Loading {folder} ({n} item so far)...",
                    "Loading {folder} ({n} items so far)...",
                    &[("folder", &folder)],
                );
            }
            return trf("Loading {folder}...", &[("folder", &folder)]);
        }
        let folders = self.folders;
        let files = self.len() - folders;
        let mut text = format!("{}, {}", count_folders(folders), count_files(files));
        if let Some(summary) = self.selection_summary() {
            let _ = write!(text, " | {summary}");
        }
        text
    }

    pub fn select_row(&mut self, row: usize, modifiers: Modifiers) {
        let Some((path, bytes)) = self.entry(row).map(|e| (e.path.clone(), Picked::of(e))) else {
            return;
        };
        self.cursor = Some(row);
        if modifiers.shift {
            let anchor = self.anchor.unwrap_or(row);
            let (lo, hi) = (anchor.min(row), anchor.max(row));
            if !modifiers.ctrl {
                self.selected.clear();
            }
            let range: Vec<(PathBuf, Picked)> = self
                .entries()
                .skip(lo)
                .take(hi - lo + 1)
                .map(|e| (e.path.clone(), Picked::of(e)))
                .collect();
            for (p, b) in range {
                self.selected.insert(p, b);
            }
        } else if modifiers.ctrl {
            if !self.selected.remove(&path) {
                self.selected.insert(path, bytes);
            }
            self.anchor = Some(row);
        } else {
            self.selected.clear();
            self.selected.insert(path, bytes);
            self.anchor = Some(row);
        }
    }

    /// Selects the row of the path a navigation asked to locate, if the listing has it.
    pub fn select_located(&mut self) {
        let Some(path) = self.locate.take() else {
            return;
        };
        let row = self.entries().position(|e| e.path == path);
        if let Some(row) = row {
            self.select_row_keyboard(row, false);
        }
    }

    pub fn select_row_keyboard(&mut self, row: usize, extend: bool) {
        self.select_row(row, if extend { Modifiers::SHIFT } else { Modifiers::NONE });
        self.cursor = Some(row);
        self.edge_scroll = None;
        self.reveal += 1;
    }

    pub fn select_all(&mut self) {
        let all: Vec<(PathBuf, Picked)> = self.entries().map(|e| (e.path.clone(), Picked::of(e))).collect();
        self.selected.clear();
        for (p, b) in all {
            self.selected.insert(p, b);
        }
    }

    /// `cols` is the number of items per grid row (1 in the list view).
    pub fn target_row(&self, step: Step, cols: usize) -> Option<usize> {
        let last = self.len().checked_sub(1)?;
        let cols = cols.max(1);
        Some(match (step, self.cursor) {
            (Step::First | Step::Down | Step::PageDown(_) | Step::Right, None) | (Step::First, _) => 0,
            (Step::Last | Step::Up | Step::PageUp(_) | Step::Left, None) | (Step::Last, _) => last,
            (Step::Up, Some(row)) => row.saturating_sub(cols),
            (Step::Down, Some(row)) => (row + cols).min(last),
            (Step::Left, Some(row)) => row.saturating_sub(1),
            (Step::Right, Some(row)) => (row + 1).min(last),
            (Step::PageUp(n), Some(row)) => row.saturating_sub(n),
            (Step::PageDown(n), Some(row)) => (row + n).min(last),
        })
    }

    pub fn step(&mut self, step: Step, extend: bool, cols: usize) {
        if let Some(row) = self.target_row(step, cols) {
            self.select_row_keyboard(row, extend);
        }
    }

    pub fn move_cursor(&mut self, step: Step, cols: usize) {
        if let Some(row) = self.target_row(step, cols) {
            self.cursor = Some(row);
            self.edge_scroll = None;
            self.reveal += 1;
        }
    }

    pub fn type_ahead(&mut self, c: char) {
        let now = Instant::now();
        let mut state = self
            .type_ahead
            .take()
            .filter(|t| now.duration_since(t.at) < TYPEAHEAD_RESET)
            .unwrap_or(TypeAhead {
                buffer: String::new(),
                at: now,
            });
        state.buffer.extend(c.to_lowercase());
        state.at = now;
        let start = self.cursor.unwrap_or(0);
        let single = state.buffer.chars().count() == 1;
        let skip = usize::from(single && self.cursor.is_some());
        let len = self.len();
        let found = (0..len).map(|offset| (start + skip + offset) % len.max(1)).find(|&i| {
            self.entry(i)
                .is_some_and(|e| e.name().to_lowercase().starts_with(&state.buffer))
        });
        self.type_ahead = Some(state);
        if let Some(row) = found {
            self.select_row_keyboard(row, false);
        }
    }

    /// Scroll offset that brings `row` into a viewport of `height` currently scrolled to `scroll`.
    pub fn reveal_offset(row: usize, row_h: f32, scroll: f64, height: f32) -> f64 {
        Self::reveal_span(row as f64 * f64::from(row_h), f64::from(row_h), scroll, height)
    }

    pub fn reveal_span(top: f64, size: f64, scroll: f64, height: f32) -> f64 {
        let bottom = top + size;
        let view = f64::from(height);
        if top < scroll {
            top
        } else if bottom > scroll + view {
            (bottom - view).max(0.0)
        } else {
            scroll
        }
    }
}

pub fn count_folders(n: usize) -> String {
    trn(n as u64, "{n} folder", "{n} folders", &[])
}

pub fn count_files(n: usize) -> String {
    trn(n as u64, "{n} file", "{n} files", &[])
}

pub fn count_items(n: usize) -> String {
    trn(n as u64, "{n} item", "{n} items", &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_scrolls_only_when_the_row_is_outside() {
        assert_eq!(Tab::reveal_offset(1, 28.0, 0.0, 280.0), 0.0);
        assert_eq!(Tab::reveal_offset(20, 28.0, 0.0, 280.0), 20.0 * 28.0 + 28.0 - 280.0);
        assert_eq!(Tab::reveal_offset(2, 28.0, 300.0, 280.0), 56.0);
    }
}
