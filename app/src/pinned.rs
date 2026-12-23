//! Pinned items (Nemo "Pin to top"): paths kept in `pinned.toml`, listed above everything else of their folder whatever
//! it is sorted by.

use zelazo::app::Task;

use crate::{
    i18n::{trf, trn},
    model::{FileManager, Msg},
    undo::UndoOp,
};

pub const FILE_NAME: &str = "pinned.toml";

impl FileManager {
    /// Whether every selected item is pinned, so the menu offers to unpin them.
    pub(crate) fn selection_pinned(&self) -> bool {
        let selected = self.tab().selected_entries();
        !selected.is_empty() && selected.iter().all(|e| self.pinned.contains(&e.path))
    }

    pub(crate) fn pin_selected(&mut self, pin: bool) -> Task<Msg> {
        self.menu = None;
        let paths = self.tab().selected_paths();
        let changed = self.pinned.set(&paths, pin);
        if changed == 0 {
            return Task::none();
        }
        let shown = self.shown();
        for tab in &mut self.tabs {
            tab.rebuild_keeping_cursor(&shown);
        }
        self.status_note = Some(match self.pinned.save(FILE_NAME) {
            Err(e) => trf(
                "Could not save the pinned items: {error}",
                &[("error", &crate::errors::io(&e))],
            ),
            Ok(()) if pin => trn(
                changed as u64,
                "Pinned {n} item to the top",
                "Pinned {n} items to the top",
                &[],
            ),
            Ok(()) => trn(changed as u64, "Unpinned {n} item", "Unpinned {n} items", &[]),
        });
        self.pump_thumbnails()
    }

    /// Keeps the pins of items an operation renamed or moved (`undone`: the operation was reversed).
    pub(crate) fn follow_pins(&mut self, op: &UndoOp, undone: bool) {
        if !self.pinned.follow(op, undone) {
            return;
        }
        if let Err(e) = self.pinned.save(FILE_NAME) {
            tracing::warn!(error = %e, "could not save the pinned items");
        }
    }
}
