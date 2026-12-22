//! Starred files (Nautilus "Starred", Nemo "Favorites"): paths kept in `starred.toml` next to the bookmarks, shown
//! together by the Starred entry of the sidebar.
//!
//! Missing or malformed files load as empty; a path that is not UTF-8 cannot be starred (TOML strings).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zelazo::app::Task;

use crate::{
    listing::SortKey,
    model::{FileManager, Msg},
    search::Collection,
    undo::UndoOp,
};

const FILE_NAME: &str = "starred.toml";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarredStore {
    #[serde(default)]
    paths: Vec<String>,
}

impl StarredStore {
    pub fn contains(&self, path: &Path) -> bool {
        path.to_str().is_some_and(|p| self.paths.iter().any(|s| s == p))
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.paths.iter().map(PathBuf::from).collect()
    }

    /// Stars or unstars `paths`; how many changed.
    pub fn set(&mut self, paths: &[PathBuf], star: bool) -> usize {
        let before = self.paths.len();
        let names = paths.iter().filter_map(|p| p.to_str());
        if star {
            for name in names {
                if !self.paths.iter().any(|s| s == name) {
                    self.paths.push(name.to_owned());
                }
            }
            self.paths.len() - before
        } else {
            let names: Vec<&str> = names.collect();
            self.paths.retain(|s| !names.contains(&s.as_str()));
            before - self.paths.len()
        }
    }

    /// Follows a rename or move of a starred file or of a folder holding starred files.
    pub fn moved(&mut self, from: &Path, to: &Path) -> bool {
        let mut changed = false;
        for stored in &mut self.paths {
            let Ok(inside) = Path::new(stored.as_str()).strip_prefix(from) else {
                continue;
            };
            // Path::join("") would add a trailing slash.
            let new = if inside.as_os_str().is_empty() {
                to.to_path_buf()
            } else {
                to.join(inside)
            };
            if let Some(new) = new.to_str() {
                *stored = new.to_owned();
                changed = true;
            }
        }
        changed
    }
}

fn file() -> Option<PathBuf> {
    crate::bookmarks::config_dir().map(|d| d.join(FILE_NAME))
}

pub fn load() -> StarredStore {
    let Some(text) = file().and_then(|path| std::fs::read_to_string(path).ok()) else {
        return StarredStore::default();
    };
    toml::from_str(&text).unwrap_or_else(|err| {
        tracing::warn!(?err, "malformed {FILE_NAME}, starting empty");
        StarredStore::default()
    })
}

fn save(store: &StarredStore) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("no XDG config dir"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = toml::to_string_pretty(store).map_err(std::io::Error::other)?;
    crate::fs_atomic::write_atomic(&path, text.as_bytes())
}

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
        if let Err(e) = save(&self.starred) {
            self.status_note = Some(crate::i18n::trf(
                "Could not save the starred files: {error}",
                &[("error", &e.to_string())],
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
        if self.starred.paths.is_empty() || !follow(&mut self.starred, op, undone) {
            return;
        }
        if let Err(e) = save(&self.starred) {
            tracing::warn!(error = %e, "could not save the starred files");
        }
    }
}

fn follow(store: &mut StarredStore, op: &UndoOp, undone: bool) -> bool {
    let step = |store: &mut StarredStore, from: &Path, to: &Path| {
        if undone {
            store.moved(to, from)
        } else {
            store.moved(from, to)
        }
    };
    match op {
        UndoOp::Rename { from, to } => step(store, from, to),
        UndoOp::Move { pairs } => pairs
            .iter()
            .fold(false, |changed, (from, to)| step(store, from, to) | changed),
        UndoOp::Batch(ops) => ops
            .iter()
            .fold(false, |changed, op| follow(store, op, undone) | changed),
        UndoOp::Create { .. } | UndoOp::Trash { .. } | UndoOp::Copy { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starring_twice_keeps_one_entry_and_unstarring_removes_it() {
        let mut store = StarredStore::default();
        let a = PathBuf::from("/a/b.txt");
        assert_eq!(store.set(&[a.clone(), a.clone()], true), 1);
        assert!(store.contains(&a));
        assert_eq!(store.set(std::slice::from_ref(&a), true), 0);
        assert_eq!(store.set(std::slice::from_ref(&a), false), 1);
        assert!(!store.contains(&a));
    }

    #[test]
    fn a_moved_folder_takes_the_stars_inside_along() {
        let mut store = StarredStore::default();
        store.set(
            &[
                PathBuf::from("/x/dir/f"),
                PathBuf::from("/x/dirt"),
                PathBuf::from("/x/dir"),
            ],
            true,
        );
        assert!(store.moved(Path::new("/x/dir"), Path::new("/y/new")));
        let moved = store.paths.clone();
        assert_eq!(moved, ["/y/new/f", "/x/dirt", "/y/new"]);
    }
}
