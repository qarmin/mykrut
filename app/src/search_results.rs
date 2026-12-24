//! The results of a search and the collections follow what is done to their files.

use std::{collections::HashSet, path::PathBuf};

use mykrut_core::LocalFs;
use zelazo::app::Task;

use crate::{
    model::{FileManager, Msg},
    selection::Picked,
    undo_op::UndoOp,
};

impl FileManager {
    /// The files an operation renamed or moved keep their places, under their new names; one that left the folder
    /// searched is no result any more.
    pub(crate) fn follow_results(&mut self, op: &UndoOp, undone: bool) {
        let shown = self.shown();
        for tab in self.tabs.iter_mut().filter(|t| t.search.is_some()) {
            let searched = tab.is_search().then(|| tab.current.clone());
            let mut moved = false;
            for entry in &mut tab.all {
                let Some(now) = op.relocated(&entry.path, undone) else {
                    continue;
                };
                let was_selected = tab.selected.remove(&entry.path);
                if let Ok(new) = LocalFs::entry_for(&now) {
                    let used = entry.mtime;
                    *entry = new;
                    if searched.is_none() {
                        entry.mtime = used;
                    }
                    if was_selected {
                        tab.selected.insert(now, Picked::of(entry));
                    }
                }
                moved = true;
            }
            if moved {
                if let Some(folder) = searched {
                    tab.all.retain(|e| e.path.starts_with(&folder));
                }
                tab.rebuild_keeping_cursor(&shown);
            }
        }
    }

    /// Asks which results are gone after an operation.
    pub(crate) fn check_results(&self) -> Task<Msg> {
        let checks = self.tabs.iter().filter(|t| t.search.is_some() && !t.all.is_empty());
        Task::batch(checks.map(|tab| {
            let id = tab.id;
            let paths: Vec<PathBuf> = tab.all.iter().map(|e| e.path.clone()).collect();
            Task::run(move || Msg::ResultsGone {
                tab: id,
                gone: paths.into_iter().filter(|p| p.symlink_metadata().is_err()).collect(),
            })
        }))
    }

    pub(crate) fn drop_results(&mut self, tab: u64, gone: &[PathBuf]) {
        let shown = self.shown();
        let results = self.tabs.iter_mut().find(|t| t.id == tab && t.search.is_some());
        let Some(tab) = results.filter(|_| !gone.is_empty()) else {
            return;
        };
        let gone: HashSet<&PathBuf> = gone.iter().collect();
        tab.all.retain(|e| !gone.contains(&e.path));
        let spot = tab.spot();
        tab.rebuild(&shown);
        tab.return_to(spot);
    }
}
