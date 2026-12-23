use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use mykrut_core::FileEntry;

/// What the status bar needs to know of a selected item without finding it in the listing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picked {
    /// 0 for a folder: its size is not counted.
    pub bytes: u64,
    pub dir: bool,
}

impl Picked {
    pub fn of(entry: &FileEntry) -> Self {
        let dir = entry.is_dir();
        Self {
            bytes: if dir { 0 } else { entry.size },
            dir,
        }
    }
}

/// Selected paths with their sizes and kinds, so the status bar never has to scan the whole listing.
#[derive(Debug, Default)]
pub struct Selection {
    items: HashMap<PathBuf, Picked>,
    /// Item counts of selected folders, read once per folder while the listing stays: the view asks every frame.
    folder_counts: Mutex<HashMap<PathBuf, usize>>,
    /// Counts the picks, so an operation can tell at its end whether something else was picked since its start.
    picks: u64,
    picks_at_mark: Option<u64>,
}

impl Selection {
    pub fn contains(&self, path: &Path) -> bool {
        self.items.contains_key(path)
    }

    pub fn insert(&mut self, path: PathBuf, picked: Picked) {
        self.picks += 1;
        self.items.insert(path, picked);
    }

    pub fn remove(&mut self, path: &Path) -> bool {
        self.picks += 1;
        self.items.remove(path).is_some()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Remembers the state for [`Self::untouched`].
    pub fn mark(&mut self) {
        self.picks_at_mark = Some(self.picks);
    }

    /// Nothing is selected, or only what already was at the last [`Self::mark`].
    pub fn untouched(&self) -> bool {
        self.items.is_empty() || self.picks_at_mark == Some(self.picks)
    }

    /// Forgets the folder item counts, after the folder was listed again.
    pub fn forget_counts(&self) {
        self.folder_counts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn bytes(&self) -> u64 {
        self.items.values().map(|p| p.bytes).sum()
    }

    pub fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.items.keys()
    }

    pub fn folders(&self) -> impl Iterator<Item = &PathBuf> {
        self.items.iter().filter(|(_, p)| p.dir).map(|(path, _)| path)
    }

    pub fn folder_count(&self) -> usize {
        self.items.values().filter(|p| p.dir).count()
    }

    /// The only selected item, if exactly one is selected.
    pub fn single(&self) -> Option<(&PathBuf, Picked)> {
        let mut items = self.items.iter();
        match (items.next(), items.next()) {
            (Some((path, picked)), None) => Some((path, *picked)),
            _ => None,
        }
    }

    /// How many items the selected folders hold together (each folder is read once and remembered).
    pub fn items_in_folders(&self) -> usize {
        let mut counts = self.folder_counts.lock().unwrap_or_else(PoisonError::into_inner);
        self.folders()
            .map(|dir| {
                *counts
                    .entry(dir.clone())
                    .or_insert_with(|| std::fs::read_dir(dir).map_or(0, Iterator::count))
            })
            .sum()
    }

    pub fn to_vec(&self) -> Vec<(PathBuf, Picked)> {
        self.items.iter().map(|(p, b)| (p.clone(), *b)).collect()
    }

    pub fn retain(&mut self, keep: impl Fn(&Path) -> bool) {
        self.items.retain(|p, _| keep(p));
    }
}

impl crate::tab::Tab {
    /// Selects exactly the shown entries whose name matches, as Nemo and Nautilus do; without any the selection stays.
    /// Returns how many matched.
    pub fn select_matching(&mut self, pattern: &mykrut_core::NamePattern) -> usize {
        let hits: Vec<(PathBuf, Picked)> = self
            .entries()
            .filter(|e| pattern.matches(e.name()))
            .map(|e| (e.path.clone(), Picked::of(e)))
            .collect();
        let count = hits.len();
        if count > 0 {
            self.selected.clear();
        }
        for (path, picked) in hits {
            self.selected.insert(path, picked);
        }
        count
    }

    /// Selects exactly the shown entries that were not selected.
    pub fn invert_selection(&mut self) {
        let flipped: Vec<(PathBuf, Picked)> = self
            .entries()
            .filter(|e| !self.selected.contains(&e.path))
            .map(|e| (e.path.clone(), Picked::of(e)))
            .collect();
        self.selected.clear();
        for (path, picked) in flipped {
            self.selected.insert(path, picked);
        }
        self.anchor = None;
    }
}
