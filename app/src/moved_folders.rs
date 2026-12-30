//! Tabs, bookmarks, the remembered looks of folders and the files copied or cut go along when mykrut renames or moves a folder, or takes that
//! back, as Nemo follows the file itself.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{bookmarks::BookmarkStore, model::FileManager, tab::Tab, undo_op::UndoOp};

type Relocate<'a> = &'a dyn Fn(&Path) -> Option<PathBuf>;

fn follow(path: &mut PathBuf, relocate: Relocate<'_>) -> bool {
    relocate(path).map(|new| *path = new).is_some()
}

impl Tab {
    fn follow(&mut self, relocate: Relocate<'_>) {
        for path in self.back.iter_mut().chain(&mut self.forward) {
            follow(path, relocate);
        }
        if !follow(&mut self.current, relocate) {
            follow(&mut self.trail, relocate);
            return;
        }
        // a deeper folder of the old line may have stayed behind
        if !follow(&mut self.trail, relocate) || !self.trail.starts_with(&self.current) {
            self.trail = self.current.clone();
        }
        self.path_text = self.current.display().to_string();
        if self.search.is_some() {
            return;
        }
        for path in &mut self.expanded {
            follow(path, relocate);
        }
        for entry in &mut self.all {
            follow(&mut entry.path, relocate);
        }
        for (path, picked) in self.selected.to_vec() {
            if let Some(new) = relocate(&path) {
                self.selected.remove(&path);
                self.selected.insert(new, picked);
            }
        }
    }
}

impl BookmarkStore {
    /// Whether any bookmark changed; one named after its folder is renamed with it.
    fn follow(&mut self, relocate: Relocate<'_>) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            let old = Path::new(&entry.path);
            let Some(new) = relocate(old) else {
                continue;
            };
            let Some(path) = new.to_str() else {
                continue;
            };
            let named_after_it = old.file_name().is_some_and(|name| name == entry.name.as_str());
            if let Some(name) = new.file_name().filter(|_| named_after_it) {
                entry.name = name.to_string_lossy().into_owned();
            }
            entry.path = path.to_owned();
            changed = true;
        }
        changed
    }
}

fn follow_keys<V>(map: &mut HashMap<PathBuf, V>, relocate: Relocate<'_>) -> bool {
    let moved: Vec<(PathBuf, PathBuf)> = map
        .keys()
        .filter_map(|old| relocate(old).map(|new| (old.clone(), new)))
        .collect();
    let looks: Vec<(PathBuf, V)> = moved
        .into_iter()
        .filter_map(|(old, new)| map.remove(&old).map(|look| (new, look)))
        .collect();
    let changed = !looks.is_empty();
    map.extend(looks);
    changed
}

impl FileManager {
    pub(crate) fn follow_folders(&mut self, op: &UndoOp, undone: bool) {
        let relocate = |path: &Path| op.relocated(path, undone);
        for tab in &mut self.tabs {
            tab.follow(&relocate);
        }
        for tab in &mut self.closed_tabs {
            for path in std::iter::once(&mut tab.current)
                .chain(&mut tab.back)
                .chain(&mut tab.forward)
            {
                follow(path, &relocate);
            }
        }
        self.clipboard.follow(relocate);
        if self.bookmarks.follow(&relocate) {
            self.save_bookmarks();
        }
        let sorts = follow_keys(&mut self.folder_sorts, &relocate);
        let views = follow_keys(&mut self.folder_views, &relocate);
        if sorts || views {
            self.persist();
        }
    }
}
