use std::time::{Duration, Instant};

use zelazo_app::{Key, Modifiers, Task};

use crate::model::{FileManager, Msg};
use crate::view::ROW_HEIGHT;

const TYPEAHEAD_RESET: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    First,
    Last,
    PageUp(usize),
    PageDown(usize),
}

pub struct TypeAhead {
    pub buffer: String,
    pub at: Instant,
}

impl FileManager {
    pub(crate) fn shortcut(&mut self, key: Key, modifiers: Modifiers, page: usize) -> Task<Msg> {
        if self.dialog.is_some() || self.transfer.is_some() {
            return Task::none();
        }
        match (key, modifiers.ctrl) {
            (Key::Delete, _) if modifiers.shift => self.apply(Msg::AskDelete),
            (Key::Delete, false) => self.trash_selected(),
            (Key::F(2), _) => self.apply(Msg::StartRename),
            (Key::F(5), _) => self.load(),
            (Key::Enter, false) => self.open_selected(),
            (Key::Backspace, false) => self.apply(Msg::Up),
            (Key::Up, false) => self.step(Step::Up, modifiers),
            (Key::Down, false) => self.step(Step::Down, modifiers),
            (Key::Home, false) => self.step(Step::First, modifiers),
            (Key::End, false) => self.step(Step::Last, modifiers),
            (Key::PageUp, false) => self.step(Step::PageUp(page), modifiers),
            (Key::PageDown, false) => self.step(Step::PageDown(page), modifiers),
            (Key::Up, true) => self.move_cursor(Step::Up),
            (Key::Down, true) => self.move_cursor(Step::Down),
            (Key::Space, true) => {
                if let Some(row) = self.cursor {
                    self.select_row(row, Modifiers::CTRL);
                }
                Task::none()
            }
            (Key::Escape, _) => {
                self.editing_path = false;
                self.menu = None;
                self.selected.clear();
                Task::none()
            }
            (Key::Char('a'), true) => self.apply(Msg::SelectAll),
            (Key::Char('c'), true) => self.apply(Msg::Copy),
            (Key::Char('x'), true) => self.apply(Msg::Cut),
            (Key::Char('v'), true) => self.apply(Msg::Paste),
            (Key::Char('h'), true) => self.apply(Msg::ShowHidden(!self.show_hidden)),
            (Key::Char('n'), true) if modifiers.shift => self.apply(Msg::StartNewFolder),
            (Key::Char(c), false) if !c.is_control() => self.type_ahead(c),
            _ => Task::none(),
        }
    }

    fn target_row(&self, step: Step) -> Option<usize> {
        let last = self.entries.len().checked_sub(1)?;
        let from = self.cursor;
        Some(match (step, from) {
            (Step::First, _) => 0,
            (Step::Last, _) => last,
            (Step::Down | Step::PageDown(_), None) => 0,
            (Step::Up | Step::PageUp(_), None) => last,
            (Step::Up, Some(row)) => row.saturating_sub(1),
            (Step::Down, Some(row)) => (row + 1).min(last),
            (Step::PageUp(n), Some(row)) => row.saturating_sub(n),
            (Step::PageDown(n), Some(row)) => (row + n).min(last),
        })
    }

    fn step(&mut self, step: Step, modifiers: Modifiers) -> Task<Msg> {
        if let Some(row) = self.target_row(step) {
            self.select_row_keyboard(row, modifiers.shift);
        }
        Task::none()
    }

    fn move_cursor(&mut self, step: Step) -> Task<Msg> {
        if let Some(row) = self.target_row(step) {
            self.cursor = Some(row);
            self.reveal += 1;
        }
        Task::none()
    }

    pub(crate) fn select_row_keyboard(&mut self, row: usize, extend: bool) {
        self.select_row(row, if extend { Modifiers::SHIFT } else { Modifiers::NONE });
        self.cursor = Some(row);
        self.reveal += 1;
    }

    fn type_ahead(&mut self, c: char) -> Task<Msg> {
        let now = Instant::now();
        let mut state = self.type_ahead.take().filter(|t| now.duration_since(t.at) < TYPEAHEAD_RESET).unwrap_or(TypeAhead {
            buffer: String::new(),
            at: now,
        });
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
        Task::none()
    }

    /// Scroll offset that brings `row` into a viewport of `height` currently scrolled to `scroll`.
    pub fn reveal_offset(row: usize, scroll: f64, height: f32) -> f64 {
        let top = row as f64 * f64::from(ROW_HEIGHT);
        let bottom = top + f64::from(ROW_HEIGHT);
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
        assert_eq!(FileManager::reveal_offset(1, 0.0, 280.0), 0.0);
        assert_eq!(FileManager::reveal_offset(20, 0.0, 280.0), 20.0 * 28.0 + 28.0 - 280.0);
        assert_eq!(FileManager::reveal_offset(2, 300.0, 280.0), 56.0);
    }
}
