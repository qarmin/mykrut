//! Starred files (Nautilus "Starred", Nemo "Favorites"): paths kept in `starred.toml`, shown together by the Starred
//! entry of the sidebar.

use std::path::PathBuf;

use zelazo::app::Task;

use crate::{
    listing::SortKey,
    model::{FileManager, Msg},
    search::Collection,
    undo::UndoOp,
};

pub const FILE_NAME: &str = "starred.toml";

impl FileManager {
    /// Whether every selected item is starred, so the menu offers to unstar them.
    pub(crate) fn selection_starred(&self) -> bool {
        let selected = self.tab().selected_entries();
        !selected.is_empty() && selected.iter().all(|e| self.starred.contains(&e.path))
    }

    pub(crate) fn apply_star(&mut self, star: bool) -> Task<Msg> {
        let paths = self.tab().selected_paths();
        self.star_paths(&paths, star)
    }

    pub(crate) fn star_paths(&mut self, paths: &[PathBuf], star: bool) -> Task<Msg> {
        self.menu = None;
        let changed = self.starred.set(paths, star);
        if changed == 0 {
            return Task::none();
        }
        if let Err(e) = self.starred.save(FILE_NAME) {
            self.status_note = Some(crate::i18n::trf(
                "Could not save the starred files: {error}",
                &[("error", &crate::errors::io(&e))],
            ));
            return Task::none();
        }
        if !star && self.collection() == Some(Collection::Starred) {
            let shown = self.shown();
            let starred = self.starred.clone();
            let tab = self.tab_mut();
            tab.all.retain(|e| starred.contains(&e.path));
            tab.selected.clear();
            tab.rebuild(&shown);
        } else if self.tabs.iter().any(|t| t.sort.key == SortKey::Starred) {
            self.rebuild_all();
        }
        let (one, other) = if star {
            ("Starred {n} item", "Starred {n} items")
        } else {
            ("Unstarred {n} item", "Unstarred {n} items")
        };
        self.status_note = Some(crate::i18n::trn(changed as u64, one, other, &[]));
        Task::none()
    }

    /// Keeps the stars of items an operation renamed or moved (`undone`: the operation was reversed).
    pub(crate) fn follow_stars(&mut self, op: &UndoOp, undone: bool) {
        if !self.starred.follow(op, undone) {
            return;
        }
        if let Err(e) = self.starred.save(FILE_NAME) {
            tracing::warn!(error = %e, "could not save the starred files");
        }
    }
}
