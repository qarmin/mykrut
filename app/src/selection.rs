use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Selected paths with their sizes, so the status bar never has to scan the whole listing.
#[derive(Debug, Default)]
pub struct Selection {
    items: HashMap<PathBuf, u64>,
}

impl Selection {
    pub fn contains(&self, path: &Path) -> bool {
        self.items.contains_key(path)
    }

    pub fn insert(&mut self, path: PathBuf, bytes: u64) {
        self.items.insert(path, bytes);
    }

    pub fn remove(&mut self, path: &Path) -> bool {
        self.items.remove(path).is_some()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn bytes(&self) -> u64 {
        self.items.values().sum()
    }

    pub fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.items.keys()
    }

    pub fn to_vec(&self) -> Vec<(PathBuf, u64)> {
        self.items.iter().map(|(p, b)| (p.clone(), *b)).collect()
    }

    pub fn retain(&mut self, keep: impl Fn(&Path) -> bool) {
        self.items.retain(|p, _| keep(p));
    }
}
