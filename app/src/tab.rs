use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mykrut_core::disk_space::DiskSpace;
use mykrut_core::{FileEntry, LocalFs};
use zelazo_app::{Modifiers, Task};

use crate::listing::{self, SortKey};
use crate::model::Msg;
use crate::view::ROW_HEIGHT;

const TYPEAHEAD_RESET: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    List,
    Grid,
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
    pub entries: Vec<FileEntry>,
    pub selected: HashSet<PathBuf>,
    pub anchor: Option<usize>,
    pub cursor: Option<usize>,
    pub reveal: u64,
    pub loading: bool,
    pub error: Option<String>,
    pub path_text: String,
    pub editing_path: bool,
    pub listing_token: u64,
    pub free_space: Option<DiskSpace>,
    pub type_ahead: Option<TypeAhead>,
    pub mode: ViewMode,
}

impl Tab {
    pub fn new(id: u64, path: PathBuf) -> Self {
        Self {
            id,
            path_text: path.display().to_string(),
            current: path,
            back: Vec::new(),
            forward: Vec::new(),
            all: Vec::new(),
            entries: Vec::new(),
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            reveal: 0,
            loading: false,
            error: None,
            editing_path: false,
            listing_token: 0,
            free_space: None,
            type_ahead: None,
            mode: ViewMode::List,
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
        let (token, tab, path) = (self.listing_token, self.id, self.current.clone());
        Task::run(move || Msg::Listed {
            tab,
            token,
            result: LocalFs::list_sync(&path).map(Arc::new).map_err(|e| format!("{e:#}")),
        })
    }

    pub fn navigate(&mut self, path: PathBuf, record_history: bool) -> Task<Msg> {
        if record_history && path != self.current {
            self.back.push(std::mem::replace(&mut self.current, path));
            self.forward.clear();
        } else {
            self.current = path;
        }
        self.path_text = self.current.display().to_string();
        self.editing_path = false;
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

    pub fn rebuild(&mut self, show_hidden: bool, key: SortKey, descending: bool) {
        self.entries = listing::visible(&self.all, show_hidden);
        listing::sort(&mut self.entries, key, descending);
        let present: HashSet<&PathBuf> = self.entries.iter().map(|e| &e.path).collect();
        self.selected.retain(|p| present.contains(p));
        self.anchor = None;
        self.cursor = None;
    }

    pub fn selected_entries(&self) -> Vec<&FileEntry> {
        self.entries.iter().filter(|e| self.selected.contains(&e.path)).collect()
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.selected_entries().iter().map(|e| e.path.clone()).collect()
    }

    pub fn in_trash(&self) -> bool {
        mykrut_core::trash_io::trash_files_dir().is_some_and(|t| self.current.starts_with(t))
    }

    pub fn can_go_up(&self) -> bool {
        self.current.parent().is_some()
    }

    pub fn status(&self) -> String {
        if let Some(error) = &self.error {
            return error.clone();
        }
        if self.loading {
            return format!("Loading {}...", self.current.display());
        }
        let folders = self.entries.iter().filter(|e| e.is_dir()).count();
        let files = self.entries.len() - folders;
        let mut text = format!("{folders} folders, {files} files");
        let chosen = self.selected_entries();
        if !chosen.is_empty() {
            let bytes: u64 = chosen.iter().filter(|e| !e.is_dir()).map(|e| e.size).sum();
            text.push_str(&format!(" | {} selected ({})", chosen.len(), crate::format_util::human_size(bytes)));
        }
        text
    }

    pub fn select_row(&mut self, row: usize, modifiers: Modifiers) {
        let Some(entry) = self.entries.get(row) else { return };
        self.cursor = Some(row);
        if modifiers.shift {
            let anchor = self.anchor.unwrap_or(row);
            let (lo, hi) = (anchor.min(row), anchor.max(row));
            if !modifiers.ctrl {
                self.selected.clear();
            }
            self.selected
                .extend(self.entries.iter().skip(lo).take(hi - lo + 1).map(|e| e.path.clone()));
        } else if modifiers.ctrl {
            let path = entry.path.clone();
            if !self.selected.remove(&path) {
                self.selected.insert(path);
            }
            self.anchor = Some(row);
        } else {
            self.selected.clear();
            self.selected.insert(entry.path.clone());
            self.anchor = Some(row);
        }
    }

    pub fn select_row_keyboard(&mut self, row: usize, extend: bool) {
        self.select_row(row, if extend { Modifiers::SHIFT } else { Modifiers::NONE });
        self.cursor = Some(row);
        self.reveal += 1;
    }

    pub fn select_all(&mut self) {
        self.selected = self.entries.iter().map(|e| e.path.clone()).collect();
    }

    /// `cols` is the number of items per grid row (1 in the list view).
    pub fn target_row(&self, step: Step, cols: usize) -> Option<usize> {
        let last = self.entries.len().checked_sub(1)?;
        let cols = cols.max(1);
        Some(match (step, self.cursor) {
            (Step::First | Step::Down | Step::PageDown(_) | Step::Right, None) | (Step::First, _) => 0,
            (Step::Last, _) => last,
            (Step::Up | Step::PageUp(_) | Step::Left, None) => last,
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
            self.reveal += 1;
        }
    }

    pub fn type_ahead(&mut self, c: char) {
        let now = Instant::now();
        let mut state = self
            .type_ahead
            .take()
            .filter(|t| now.duration_since(t.at) < TYPEAHEAD_RESET)
            .unwrap_or(TypeAhead { buffer: String::new(), at: now });
        state.buffer.extend(c.to_lowercase());
        state.at = now;
        let start = self.cursor.unwrap_or(0);
        let single = state.buffer.chars().count() == 1;
        let skip = usize::from(single && self.cursor.is_some());
        let len = self.entries.len();
        let found = (0..len)
            .map(|offset| (start + skip + offset) % len.max(1))
            .find(|&i| self.entries.get(i).is_some_and(|e| e.name().to_lowercase().starts_with(&state.buffer)));
        self.type_ahead = Some(state);
        if let Some(row) = found {
            self.select_row_keyboard(row, false);
        }
    }

    /// Scroll offset that brings `row` into a viewport of `height` currently scrolled to `scroll`.
    pub fn reveal_offset(row: usize, scroll: f64, height: f32) -> f64 {
        Self::reveal_span(row as f64 * f64::from(ROW_HEIGHT), f64::from(ROW_HEIGHT), scroll, height)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_scrolls_only_when_the_row_is_outside() {
        assert_eq!(Tab::reveal_offset(1, 0.0, 280.0), 0.0);
        assert_eq!(Tab::reveal_offset(20, 0.0, 280.0), 20.0 * 28.0 + 28.0 - 280.0);
        assert_eq!(Tab::reveal_offset(2, 300.0, 280.0), 56.0);
    }
}
