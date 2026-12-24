use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use mykrut_core::FileEntry;
use zelazo::app::Task;

use crate::{
    dir_counts::count_entries,
    model::{FileManager, Msg},
};

/// Folders whose items the status bar counts, each of which is read for it.
pub const COUNTED_FOLDERS: usize = 20;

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
    /// Item counts of selected folders, read once per folder while the listing stays; `None` while a worker counts.
    folder_counts: HashMap<PathBuf, Option<usize>>,
    /// The picks and the number of items at the last [`Self::uncounted_folders`]: with many selected, looking again takes long.
    asked_at: Option<(u64, usize)>,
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

    /// Forgets the folder item counts, after the folder was listed again or hidden files were shown or hidden.
    pub fn forget_counts(&mut self) {
        self.folder_counts.clear();
        self.asked_at = None;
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

    /// How many items the selected folders hold together, once all of them are counted.
    pub fn items_in_folders(&self) -> Option<usize> {
        self.folders()
            .map(|dir| self.folder_counts.get(dir).copied().flatten())
            .sum()
    }

    /// The selected folders nobody counts yet; from now on they are being counted. None when there are too many.
    fn uncounted_folders(&mut self) -> Vec<PathBuf> {
        let now = Some((self.picks, self.items.len()));
        if std::mem::replace(&mut self.asked_at, now) == now || self.folder_count() > COUNTED_FOLDERS {
            return Vec::new();
        }
        let folders: Vec<PathBuf> = self
            .folders()
            .filter(|dir| !self.folder_counts.contains_key(*dir))
            .cloned()
            .collect();
        self.folder_counts.extend(folders.iter().map(|dir| (dir.clone(), None)));
        folders
    }

    pub fn to_vec(&self) -> Vec<(PathBuf, Picked)> {
        self.items.iter().map(|(p, b)| (p.clone(), *b)).collect()
    }

    pub fn retain(&mut self, keep: impl Fn(&Path) -> bool) {
        self.items.retain(|p, _| keep(p));
    }
}

impl FileManager {
    /// Counts what is in the selected folders on a worker: reading a folder of a dead server never ends.
    pub(crate) fn count_in_selected(&mut self) -> Task<Msg> {
        let hidden = self.show_hidden;
        Task::batch(self.tabs.iter_mut().filter_map(|tab| {
            let folders = tab.selected.uncounted_folders();
            let (tab, token) = (tab.id, tab.listing_token);
            let first = folders.first()?.clone();
            Some(crate::apart::run(first, move |_| Msg::SelectedCounted {
                tab,
                token,
                hidden,
                counts: folders
                    .into_iter()
                    .map(|dir| (count_entries(&dir, hidden).unwrap_or(0) as usize, dir))
                    .collect(),
            }))
        }))
    }

    pub(crate) fn selected_counted(&mut self, id: u64, token: u64, hidden: bool, counts: Vec<(usize, PathBuf)>) {
        // counts of an earlier listing, or of the other choice of hidden files, were forgotten
        if hidden != self.show_hidden {
            return;
        }
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id && tab.listing_token == token)
        {
            let counted = counts.into_iter().map(|(count, dir)| (dir, Some(count)));
            tab.selected.folder_counts.extend(counted);
        }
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
