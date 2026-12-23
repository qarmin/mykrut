use std::{path::PathBuf, time::Instant};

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

    /// Selects the rows of the paths a navigation asked to locate that the listing has, and scrolls to the first.
    pub fn select_located(&mut self) {
        let wanted = std::mem::take(&mut self.locate);
        if wanted.is_empty() {
            return;
        }
        let found: Vec<(usize, PathBuf, Picked)> = self
            .entries()
            .enumerate()
            .filter(|(_, e)| wanted.contains(&e.path))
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
        let start = self.cursor.unwrap_or(0);
        let single = state.buffer.chars().count() == 1;
        let skip = usize::from(single && self.cursor.is_some());
        let len = self.len();
        let found = (0..len).map(|offset| (start + skip + offset) % len.max(1)).find(|&i| {
            self.entry(i)
                .is_some_and(|e| e.name().to_lowercase().starts_with(&state.buffer))
        });
        state.found = found.is_some();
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
