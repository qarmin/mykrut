//! A set of paths kept in a TOML file next to the bookmarks: the starred and the pinned items.
//!
//! A path that is not UTF-8 cannot be a member (TOML strings).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::undo_op::UndoOp;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathSet {
    #[serde(default)]
    paths: Vec<String>,
}

impl PathSet {
    pub fn contains(&self, path: &Path) -> bool {
        path.to_str().is_some_and(|p| self.paths.iter().any(|s| s == p))
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.paths.iter().map(PathBuf::from).collect()
    }

    /// Adds or takes out `paths`; how many changed.
    pub fn set(&mut self, paths: &[PathBuf], member: bool) -> usize {
        let before = self.paths.len();
        let names = paths.iter().filter_map(|p| p.to_str());
        if member {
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

    /// Follows the items an operation renamed or moved, themselves or with a folder around them.
    pub fn follow(&mut self, op: &UndoOp, undone: bool) -> bool {
        let mut changed = false;
        for stored in &mut self.paths {
            let new = op.relocated(Path::new(stored.as_str()), undone);
            if let Some(new) = new.as_deref().and_then(Path::to_str) {
                *stored = new.to_owned();
                changed = true;
            }
        }
        changed
    }

    /// Missing or malformed files load as empty.
    pub fn load(file_name: &str) -> Self {
        let Some(text) = file(file_name).and_then(|path| std::fs::read_to_string(path).ok()) else {
            return Self::default();
        };
        toml::from_str(&text).unwrap_or_else(|err| {
            tracing::warn!(?err, "malformed {file_name}, starting empty");
            Self::default()
        })
    }

    pub fn save(&self, file_name: &str) -> std::io::Result<()> {
        let path = file(file_name).ok_or_else(|| std::io::Error::other("no XDG config dir"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::fs_atomic::write_atomic(&path, text.as_bytes())
    }
}

fn file(file_name: &str) -> Option<PathBuf> {
    crate::bookmarks::config_dir().map(|d| d.join(file_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starring_twice_keeps_one_entry_and_unstarring_removes_it() {
        let mut store = PathSet::default();
        let a = PathBuf::from("/a/b.txt");
        assert_eq!(store.set(&[a.clone(), a.clone()], true), 1);
        assert!(store.contains(&a));
        assert_eq!(store.set(std::slice::from_ref(&a), true), 0);
        assert_eq!(store.set(std::slice::from_ref(&a), false), 1);
        assert!(!store.contains(&a));
    }

    #[test]
    fn a_moved_folder_takes_the_stars_inside_along() {
        let mut store = PathSet::default();
        store.set(
            &[
                PathBuf::from("/x/dir/f"),
                PathBuf::from("/x/dirt"),
                PathBuf::from("/x/dir"),
            ],
            true,
        );
        let op = UndoOp::Rename {
            from: "/x/dir".into(),
            to: "/y/new".into(),
        };
        assert!(store.follow(&op, false));
        assert_eq!(store.paths, ["/y/new/f", "/x/dirt", "/y/new"]);
        assert!(store.follow(&op, true));
        assert_eq!(store.paths, ["/x/dir/f", "/x/dirt", "/x/dir"]);
    }

    #[test]
    fn a_renumbering_bulk_rename_moves_each_star_once_and_a_chain_of_steps_all_the_way() {
        let rename = |from: &str, to: &str| UndoOp::Rename {
            from: from.into(),
            to: to.into(),
        };
        let mut store = PathSet::default();
        store.set(&["/1".into()], true);
        store.follow(&UndoOp::Batch(vec![rename("/1", "/2"), rename("/2", "/3")]), false);
        assert_eq!(store.paths, ["/2"]);

        let chain = UndoOp::Batch(vec![
            UndoOp::Move {
                pairs: vec![("/2".into(), "/dir/2".into())],
            },
            rename("/dir", "/new"),
        ]);
        store.follow(&chain, false);
        assert_eq!(store.paths, ["/new/2"]);
        store.follow(&chain, true);
        assert_eq!(store.paths, ["/2"]);
    }
}
