use std::{collections::HashSet, ffi::OsStr, path::PathBuf, time::Instant};

use zelazo::app::Modifiers;

use crate::{
    selection::Picked,
    tab::{Step, TYPEAHEAD_RESET, Tab, TypeAhead},
};

impl Tab {
    pub fn select_row(&mut self, row: usize, modifiers: Modifiers) {
        let Some((path, bytes)) = self.entry(row).map(|e| (e.path.clone(), Picked::of(e))) else {
            return;
        };
        let before = self.cursor.replace(row);
        if modifiers.shift {
            let anchor = *self.anchor.get_or_insert(before.unwrap_or(row));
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

    /// Selects the rows of the paths a navigation asked to locate that the listing has, and scrolls to the first.
    pub fn select_located(&mut self) {
        let wanted = std::mem::take(&mut self.locate);
        if wanted.is_empty() {
            return;
        }
        let wanted: HashSet<&OsStr> = wanted.iter().map(|p| p.as_os_str()).collect();
        let found: Vec<(usize, PathBuf, Picked)> = self
            .entries()
            .enumerate()
            .filter(|(_, e)| wanted.contains(e.path.as_os_str()))
            .map(|(row, e)| (row, e.path.clone(), Picked::of(e)))
            .collect();
        if let Some((first, ..)) = found.first() {
            self.select_row_keyboard(*first, false);
        }
        for (_, path, picked) in found {
            self.selected.insert(path, picked);
        }
    }

    pub fn select_row_keyboard(&mut self, row: usize, extend: bool) {
        self.select_row(row, if extend { Modifiers::SHIFT } else { Modifiers::NONE });
        self.cursor = Some(row);
        self.show_cursor();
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
            (Step::Up, Some(row)) => row.checked_sub(cols).unwrap_or(row),
            // over a gap of a shorter last grid row the last item is the nearest; in the last row there is nothing below
            (Step::Down, Some(row)) if row / cols == last / cols => row,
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
            self.show_cursor();
        }
    }

    /// A type-ahead name is being typed: the next key goes on with it.
    pub fn typing_ahead(&self) -> bool {
        self.type_ahead
            .as_ref()
            .is_some_and(|t| t.at.elapsed() < TYPEAHEAD_RESET)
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
                found: true,
            });
        state.buffer.extend(c.to_lowercase());
        state.at = now;
        // the first letter goes on from the current item, so pressing it again steps through the names it starts
        let first = usize::from(state.buffer.chars().count() == 1 && self.cursor.is_some());
        let mut found = self.row_starting_with(&state.buffer, first);
        if found.is_none() && is_one_letter_repeated(&state.buffer) {
            found = self.row_starting_with(&c.to_lowercase().to_string(), 1);
        }
        self.show_typed(state, found);
    }

    /// Takes back the last letter of the name being typed; without any left the typing is over.
    pub fn type_ahead_back(&mut self) {
        let Some(mut state) = self.type_ahead.take() else {
            return;
        };
        state.buffer.pop();
        if state.buffer.is_empty() {
            return;
        }
        state.at = Instant::now();
        let found = self.row_starting_with(&state.buffer, 0);
        self.show_typed(state, found);
    }

    /// The first item whose name starts with `prefix`, from `skip` rows below the cursor on and around the end.
    fn row_starting_with(&self, prefix: &str, skip: usize) -> Option<usize> {
        let start = self.cursor.unwrap_or(0) + skip;
        let len = self.len();
        (0..len).map(|offset| (start + offset) % len).find(|&i| {
            self.entry(i)
                .is_some_and(|e| e.name().to_lowercase().starts_with(prefix))
        })
    }

    fn show_typed(&mut self, mut state: TypeAhead, found: Option<usize>) {
        state.found = found.is_some();
        self.type_ahead = Some(state);
        if let Some(row) = found {
            self.select_row_keyboard(row, false);
        }
    }

    /// The offset nearest to `scroll` that shows `size` pixels from `top` on in a view of `height`.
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

fn is_one_letter_repeated(text: &str) -> bool {
    let mut letters = text.chars();
    letters.next().is_some_and(|first| letters.all(|c| c == first))
}
