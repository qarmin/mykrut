//! The results of a search and the collections follow what is done to their files.

use std::{collections::HashSet, path::PathBuf};

use mykrut_core::{FileEntry, LocalFs};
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

    /// Asks which results are gone after an operation, and which are back after it was undone.
    pub(crate) fn check_results(&self) -> Task<Msg> {
        let there = |path: &PathBuf| path.symlink_metadata().is_ok();
        let checks = self.tabs.iter().filter_map(|tab| {
            let search = tab.search.as_ref()?;
            let paths = |entries: &[FileEntry]| entries.iter().map(|e| e.path.clone()).collect::<Vec<_>>();
            let (id, listed, missing) = (tab.id, paths(&tab.all), paths(&search.gone));
            (listed.len() + missing.len() > 0).then(|| {
                Task::run(move || Msg::ResultsChecked {
                    tab: id,
                    gone: listed.into_iter().filter(|p| !there(p)).collect(),
                    back: missing.into_iter().filter(there).collect(),
                })
            })
        });
        Task::batch(checks)
    }

    pub(crate) fn results_checked(&mut self, tab: u64, gone: &[PathBuf], back: &[PathBuf]) {
        if gone.is_empty() && back.is_empty() {
            return;
        }
        let shown = self.shown();
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab) else {
            return;
        };
        let Some(search) = &mut tab.search else {
            return;
        };
        let (gone, back): (HashSet<&PathBuf>, HashSet<&PathBuf>) = (gone.iter().collect(), back.iter().collect());
        let mut returned: Vec<_> = search.gone.extract_if(.., |e| back.contains(&e.path)).collect();
        returned.retain(|e| !tab.all.iter().any(|listed| listed.path == e.path));
        search.gone.extend(tab.all.extract_if(.., |e| gone.contains(&e.path)));
        if !returned.is_empty() {
            tab.selected.clear();
        }
        for entry in &returned {
            tab.selected.insert(entry.path.clone(), Picked::of(entry));
        }
        tab.all.extend(returned);
        let spot = tab.spot();
        tab.rebuild(&shown);
        tab.return_to(spot);
    }
}
