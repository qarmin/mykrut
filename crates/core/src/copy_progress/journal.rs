//! What moving a folder by copy wrote, file by file: only these are removed from the source afterwards, and only
//! these go away again when the move is cancelled, whatever else arrived in either folder meanwhile.

use std::{
    ffi::OsString,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use tracing::warn;

use super::tree::make_folders_writable;

struct CopiedFolder {
    src: PathBuf,
    dest: PathBuf,
    /// False when it was there already.
    created: bool,
}

struct CopiedFile {
    /// Its folder by position, which keeps the entry small: a moved tree can hold a million files.
    folder: usize,
    name: OsString,
    /// The name at the destination when it is another one.
    dest_name: Option<OsString>,
    /// It took the place of another file, which is gone.
    replaced: bool,
}

#[derive(Default)]
pub(super) struct Journal {
    /// A folder comes after the one it is in.
    folders: Vec<CopiedFolder>,
    files: Vec<CopiedFile>,
}

/// (source, destination) of what left the source.
#[derive(Default)]
pub(super) struct Left {
    pub(super) files: Vec<(PathBuf, PathBuf)>,
    pub(super) folders: Vec<(PathBuf, PathBuf)>,
}

impl Journal {
    /// Returns the position of the folder for its files.
    pub(super) fn folder(&mut self, src: &Path, dest: &Path, created: bool) -> usize {
        self.folders.push(CopiedFolder {
            src: src.to_path_buf(),
            dest: dest.to_path_buf(),
            created,
        });
        self.folders.len() - 1
    }

    pub(super) fn file(&mut self, folder: usize, src: &Path, dest: &Path, replaced: bool) {
        let name = src.file_name().unwrap_or_default().to_owned();
        let dest_name = dest.file_name().filter(|n| *n != name).map(ToOwned::to_owned);
        self.files.push(CopiedFile {
            folder,
            name,
            dest_name,
            replaced,
        });
    }

    fn pair(&self, file: &CopiedFile) -> Option<(PathBuf, PathBuf)> {
        let folder = self.folders.get(file.folder)?;
        let dest_name = file.dest_name.as_ref().unwrap_or(&file.name);
        Some((folder.src.join(&file.name), folder.dest.join(dest_name)))
    }

    /// Removes the copied files and then every folder that is empty from the source.
    pub(super) fn remove_sources(&self) -> std::io::Result<()> {
        let Some(root) = self.folders.first() else {
            return Ok(());
        };
        forcing_own_folders(&root.src, || {
            for (src, _) in self.files.iter().filter_map(|file| self.pair(file)) {
                gone(std::fs::remove_file(src))?;
            }
            self.folders.iter().rev().try_for_each(|f| emptied(&f.src))
        })
    }

    /// Removes from the destination what was written there; a file that replaced another one stays, as nothing else
    /// is left of the two.
    pub(super) fn roll_back(&self) {
        let Some(root) = self.folders.first() else {
            return;
        };
        let undone = forcing_own_folders(&root.dest, || {
            for (_, dest) in self
                .files
                .iter()
                .filter(|file| !file.replaced)
                .filter_map(|file| self.pair(file))
            {
                gone(std::fs::remove_file(dest))?;
            }
            let mut created = self.folders.iter().rev().filter(|f| f.created);
            created.try_for_each(|f| emptied(&f.dest))
        });
        if let Err(err) = undone {
            warn!(dest = %root.dest.display(), ?err, "cancelled move: partial copy not removed");
        }
    }

    /// What is gone from the source after `remove_sources`.
    pub(super) fn left(&self) -> Left {
        let gone = |(src, _): &(PathBuf, PathBuf)| std::fs::symlink_metadata(src).is_err();
        Left {
            files: self.files.iter().filter_map(|f| self.pair(f)).filter(gone).collect(),
            folders: self
                .folders
                .iter()
                .map(|f| (f.src.clone(), f.dest.clone()))
                .filter(gone)
                .collect(),
        }
    }
}

fn gone(removed: std::io::Result<()>) -> std::io::Result<()> {
    removed.or_else(|err| {
        if err.kind() == ErrorKind::NotFound {
            Ok(())
        } else {
            Err(err)
        }
    })
}

/// Removes `folder` when nothing is left in it.
fn emptied(folder: &Path) -> std::io::Result<()> {
    gone(std::fs::remove_dir(folder)).or_else(|err| {
        if err.kind() == ErrorKind::DirectoryNotEmpty {
            Ok(())
        } else {
            Err(err)
        }
    })
}

/// A read-only folder of the user's own is made writable, as `remove_tree_forcing_own_folders` does.
fn forcing_own_folders(root: &Path, remove: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    remove().or_else(|err| {
        if err.kind() != ErrorKind::PermissionDenied {
            return Err(err);
        }
        make_folders_writable(root);
        remove()
    })
}
