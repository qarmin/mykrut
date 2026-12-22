//! Whole-tree helpers of the copy engine: removing trees and keeping hard links together.

use std::{
    collections::HashMap,
    fs::Metadata,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

use walkdir::os::unix::MetadataExt as _;

/// Owner read, write and search: what removing the children of a folder needs.
const OWNER_RWX: u32 = 0o700;

pub(super) fn remove_recursive(p: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(p)?;
    if meta.file_type().is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}

/// The first folder below `root` that is on another file system than `root`. Moving such a tree by copy and delete
/// would copy the mounted file system and then empty it, so the move is refused instead.
pub(super) fn first_mount_point(root: &Path) -> Option<PathBuf> {
    let root_dev = std::fs::symlink_metadata(root).ok()?.dev();
    walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
        .filter(|entry| entry.file_type().is_dir())
        .find(|entry| entry.metadata().is_ok_and(|meta| meta.dev() != root_dev))
        .map(walkdir::DirEntry::into_path)
}

/// Whether the user may remove `p` from its folder: the folder is writable and searchable for them, and in a
/// sticky folder (`/tmp`) they own the folder or the entry. A move to another file system checks this before it
/// copies, so a source that would stay does not end up in both places.
pub(super) fn removable(p: &Path, meta: &Metadata) -> bool {
    let Some(parent) = p.parent().map(|parent| {
        if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        }
    }) else {
        return false;
    };
    let Ok(parent_c) = crate::no_replace::c_path(parent) else {
        return false;
    };
    // SAFETY: a NUL-terminated path alive for the call; AT_EACCESS checks with the effective ids, as unlink does.
    let writable = unsafe {
        libc::faccessat(
            libc::AT_FDCWD,
            parent_c.as_ptr(),
            libc::W_OK | libc::X_OK,
            libc::AT_EACCESS,
        )
    } == 0;
    if !writable {
        return false;
    }
    let Ok(parent_meta) = std::fs::metadata(parent) else {
        return false;
    };
    // SAFETY: geteuid has no preconditions.
    let me = unsafe { libc::geteuid() };
    parent_meta.mode() & libc::S_ISVTX == 0 || me == 0 || parent_meta.uid() == me || meta.uid() == me
}

/// Removes a tree the user moved or deleted. A rename on one file system moves read-only folders with their contents
/// and the user asked for the tree to go, so read-only folders of the user's own are made writable first instead of
/// failing half-way (a Go module cache, an unpacked archive of read-only folders).
pub(crate) fn remove_tree_forcing_own_folders(p: &Path) -> std::io::Result<()> {
    match remove_recursive(p) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            make_folders_writable(p);
            remove_recursive(p)
        }
        other => other,
    }
}

pub(crate) fn make_folders_writable(root: &Path) {
    // walkdir yields a folder before it reads it, so a folder fixed here can be entered right after
    for entry in walkdir::WalkDir::new(root).follow_links(false).into_iter().flatten() {
        if entry.file_type().is_dir()
            && let Ok(meta) = std::fs::symlink_metadata(entry.path())
        {
            let mode = meta.permissions().mode();
            if mode & OWNER_RWX != OWNER_RWX {
                let _ = std::fs::set_permissions(entry.path(), std::fs::Permissions::from_mode(mode | OWNER_RWX));
            }
        }
    }
}

/// Files with several names in the copied set are written once and linked again, like `cp -a`.
#[derive(Default)]
pub(super) struct HardLinks {
    first_copy: HashMap<(u64, u64), PathBuf>,
}

impl HardLinks {
    /// Links `dest` to the copy of an already copied name of the same file. `false` when there is none yet or the
    /// link failed (another file system), and the data has to be copied.
    pub(super) fn link_again(&self, meta: &Metadata, dest: &Path) -> bool {
        if meta.nlink() < 2 {
            return false;
        }
        self.first_copy
            .get(&(meta.dev(), meta.ino()))
            .is_some_and(|first| std::fs::hard_link(first, dest).is_ok())
    }

    pub(super) fn remember(&mut self, meta: &Metadata, copied_to: &Path) {
        if meta.nlink() >= 2 {
            self.first_copy
                .entry((meta.dev(), meta.ino()))
                .or_insert_with(|| copied_to.to_path_buf());
        }
    }
}
