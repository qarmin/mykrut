//! The context menu opened from the keyboard (Shift+F10, like GTK and Qt applications): on the cursor item, or on the
//! folder's background with nothing selected. The model knows no window positions, so the menu is drawn inside the
//! scrolled list of the pane, under the item it belongs to.

use zelazo::app::{Element, Task, ViewCx};

use crate::{
    model::{FileManager, Msg},
    tab::ViewMode,
};

/// How far right of the item's left edge the menu starts, so the item's icon and the start of its name stay visible.
const INDENT: f32 = 32.0;
/// Where a background menu starts from the top left corner of the visible part of the list.
const BACKGROUND_AT: (f32, f32) = (24.0, 8.0);
pub(crate) const FIRST_ITEM: &str = "context-menu-item-0";

/// What a menu opened from the keyboard hangs on, in the active pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyMenu {
    Item(usize),
    Background,
}

impl FileManager {
    pub(crate) fn open_key_menu(&mut self) -> Task<Msg> {
        let tab = self.tab();
        let row = tab
            .cursor
            .filter(|&r| tab.entry(r).is_some_and(|e| tab.selected.contains(&e.path)))
            .or_else(|| (0..tab.len()).find(|&r| tab.entry(r).is_some_and(|e| tab.selected.contains(&e.path))));
        if let Some(row) = row {
            self.tab_mut().cursor = Some(row);
            self.tab_mut().show_cursor();
        }
        let task = self.apply(Msg::OpenMenu(0.0, 0.0, row));
        if let Some(menu) = &mut self.menu {
            menu.key = Some(row.map_or(KeyMenu::Background, KeyMenu::Item));
        }
        // Focus on the first item, as in GTK: Up, Down and Enter work at once.
        Task::batch([task, Task::focus(FIRST_ITEM)])
    }

    /// The menu as a child of the scrolled list of pane `ti` when it was opened from the keyboard there.
    pub(crate) fn key_menu_in(&self, cx: &ViewCx, ti: usize) -> Option<Element<Msg>> {
        let key = self.menu.as_ref()?.key?;
        if ti != self.active {
            return None;
        }
        let at = match key {
            KeyMenu::Item(row) => self.item_bottom_left(cx, ti, row),
            KeyMenu::Background => {
                let list_key = match self.tab_at(ti).mode {
                    ViewMode::List => crate::view::files_key(ti),
                    ViewMode::Grid | ViewMode::Compact => crate::grid_view::grid_key(ti),
                };
                (BACKGROUND_AT.0, cx.scroll(&list_key).y as f32 + BACKGROUND_AT.1)
            }
        };
        Some(self.context_menu_at(cx, at))
    }

    /// The bottom left corner of item `row` in the content of the scrolled list, moved in by [`INDENT`].
    fn item_bottom_left(&self, cx: &ViewCx, ti: usize, row: usize) -> (f32, f32) {
        match self.tab_at(ti).mode {
            ViewMode::List => (INDENT, (row + 1) as f32 * self.row_px),
            ViewMode::Grid | ViewMode::Compact => {
                let cols = self.grid_columns(cx, ti).max(1);
                let cells = self.cells_for(cx, ti);
                let slot = Self::slot_for(cx, ti, cols, cells);
                let (line, col) = (row / cols, row % cols);
                (
                    col as f32 * slot + (slot - cells.width()) / 2.0 + INDENT,
                    (line + 1) as f32 * cells.height(),
                )
            }
        }
    }
}
