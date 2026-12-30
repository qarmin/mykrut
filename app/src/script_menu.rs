//! The Scripts submenu: the scripts folder with its subfolders as deeper submenus, like Nautilus and Nemo.

use std::path::{Path, PathBuf};

/// Folders below the scripts folder that still become submenus; deeper ones are left out.
const MAX_DEPTH: usize = 3;

/// One folder of the scripts tree; `folders` index `ScriptTree::folders`, `scripts` index `ScriptTree::scripts`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptFolder {
    pub name: String,
    pub folders: Vec<u8>,
    pub scripts: Vec<u8>,
}

/// Every script reachable in the menu and the folders that group them; folder 0 is the scripts folder itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptTree {
    pub scripts: Vec<PathBuf>,
    pub folders: Vec<ScriptFolder>,
}

impl ScriptTree {
    /// The tree under `dir` with at most `limit` scripts (and as many folders); folders without a script inside are
    /// left out.
    pub fn collect(dir: &Path, limit: usize) -> Self {
        let mut tree = Self::default();
        tree.folders.push(ScriptFolder::default());
        tree.fill(0, dir, 0, limit.min(usize::from(u8::MAX)));
        tree
    }

    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }

    fn fill(&mut self, folder: usize, dir: &Path, depth: usize, limit: usize) {
        if depth < MAX_DEPTH {
            for sub in subfolders(dir) {
                if self.scripts.len() >= limit || self.folders.len() >= limit {
                    break;
                }
                let index = self.folders.len();
                let name = sub
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                self.folders.push(ScriptFolder {
                    name,
                    ..ScriptFolder::default()
                });
                let before = self.scripts.len();
                self.fill(index, &sub, depth + 1, limit);
                if self.scripts.len() == before {
                    self.folders.truncate(index);
                } else if let Some(parent) = self.folders.get_mut(folder) {
                    parent.folders.push(index as u8);
                }
            }
        }
        let room = limit.saturating_sub(self.scripts.len());
        for script in mykrut_core::scripts::list(dir, room) {
            let index = self.scripts.len() as u8;
            self.scripts.push(script);
            if let Some(entry) = self.folders.get_mut(folder) {
                entry.scripts.push(index);
            }
        }
    }
}

/// Visible subfolders of `dir` (symlinks followed), sorted by name.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = read
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::ScriptTree;

    fn script(path: &std::path::Path) {
        fs::write(path, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn subfolders_with_scripts_become_folders_and_empty_ones_are_left_out() {
        let dir = crate::tests::test_root().join(format!("script-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Images/Deep")).unwrap();
        fs::create_dir_all(dir.join("Empty")).unwrap();
        fs::create_dir_all(dir.join(".hidden")).unwrap();
        script(&dir.join("top.sh"));
        script(&dir.join("Images/resize.sh"));
        script(&dir.join("Images/Deep/rotate.sh"));
        script(&dir.join(".hidden/secret.sh"));
        fs::write(dir.join("Empty/readme.txt"), b"x").unwrap();

        let tree = ScriptTree::collect(&dir, 20);
        let names: Vec<&str> = tree.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["", "Images", "Deep"]);
        let root = tree.folders.first().unwrap();
        assert_eq!(root.folders, [1]);
        let top: Vec<_> = root
            .scripts
            .iter()
            .map(|&i| tree.scripts[usize::from(i)].clone())
            .collect();
        assert_eq!(top, [dir.join("top.sh")]);
        assert_eq!(tree.folders[1].folders, [2]);
        assert_eq!(tree.scripts.len(), 3);

        assert_eq!(ScriptTree::collect(&dir, 1).scripts.len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
