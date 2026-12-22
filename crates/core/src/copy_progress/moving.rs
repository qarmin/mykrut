//! Moving an entry: a rename where it can, a merge child by child into an existing folder, and a copy followed by
//! removing the source across file systems.

use std::path::{Path, PathBuf};

use tracing::{debug, warn};

use super::{
    Conflict, CopyError, Progress, ProgressEmitter, counted_len,
    run_state::{RunState, Target, is_same_entry, rename, settle_aside},
    tree::{first_mount_point, removable, remove_tree_forcing_own_folders},
};
use crate::file_ops::FileOpError;

impl<R: FnMut(&Path) -> Conflict> RunState<R> {
    /// Returns the final destination on success, or `None` if skipped.
    pub(super) fn move_entry<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        dest: &Path,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<Option<PathBuf>, FileOpError> {
        self.wait_if_paused();
        if self.cancel.is_cancelled() {
            return Ok(None);
        }

        // Resolve a pre-existing destination before attempting the rename.
        let src_meta = std::fs::symlink_metadata(src)?;
        let src_is_dir = src_meta.file_type().is_dir();
        let dest_meta = std::fs::symlink_metadata(dest).ok();
        let same_entry = dest_meta.as_ref().is_some_and(|d| is_same_entry(&src_meta, d));
        let dest_is_dir = dest_meta.as_ref().is_some_and(|m| m.file_type().is_dir());
        let target = if dest_meta.is_some() {
            if src_is_dir && dest_is_dir && !same_entry {
                return self.merge_moved_folder(src, dest, emitter);
            }
            match self.resolve_dest(dest, same_entry, src_is_dir)? {
                Some(target) => target,
                None => return Ok(None),
            }
        } else {
            Target {
                path: dest.to_path_buf(),
                replace: false,
                aside: None,
            }
        };
        let dest = target.path.as_path();

        match rename(src, dest, target.replace) {
            Ok(()) => {
                settle_aside(target.aside.as_deref(), dest, true);
                // Same-FS rename is instant - bump counts approximately.
                let meta = std::fs::symlink_metadata(dest)?;
                if meta.is_dir() {
                    // Count files inside the moved dir for accurate totals.
                    for len in walkdir::WalkDir::new(dest)
                        .into_iter()
                        .filter_map(Result::ok)
                        .filter_map(|e| {
                            e.metadata()
                                .ok()
                                .and_then(|m| counted_len(m.is_file(), m.is_symlink(), m.len()))
                        })
                    {
                        self.files_done += 1;
                        self.bytes_done += len;
                    }
                } else if let Some(len) = counted_len(meta.is_file(), meta.is_symlink(), meta.len()) {
                    self.files_done += 1;
                    self.bytes_done += len;
                }
                self.emit(emitter, src, false);
                Ok(Some(dest.to_path_buf()))
            }
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
                debug!("EXDEV fallback to copy+remove");
                let refused = if removable(src, &src_meta) {
                    src_is_dir.then(|| refuse_mount_point_inside(src)).transpose().err()
                } else {
                    Some(FileOpError::SourceNotRemovable(src.to_path_buf()))
                };
                if let Some(err) = refused {
                    settle_aside(target.aside.as_deref(), dest, false);
                    return Err(err);
                }
                let errors_before = self.errors.len();
                let copied = self.copy_to(src, &src_meta, &target, emitter)?;
                // a folder copy stops between children on a cancel and still answers Some; a file answers Some only
                // when it is complete, so a cancel that came after its last byte still finishes its move
                let cancelled_folder = src_is_dir && self.cancel.is_cancelled();
                // with an entry moved aside, the copy already gave its place back to it
                if cancelled_folder && copied.is_some() && target.aside.is_none() {
                    // all or nothing: the copied part would duplicate what stays in the source
                    if let Err(err) = remove_tree_forcing_own_folders(dest) {
                        warn!(dest = %dest.display(), ?err, "EXDEV move cancelled: partial copy not removed");
                    }
                }
                // per-child errors are collected rather than returned, so a grown count means a part of the tree
                // was not copied and removing the source would lose it
                if copied.is_none() || cancelled_folder || self.errors.len() != errors_before {
                    warn!(path = %src.display(), "EXDEV move: copy incomplete, source kept");
                    Ok(None)
                } else {
                    remove_tree_forcing_own_folders(src)?;
                    Ok(Some(dest.to_path_buf()))
                }
            }
            Err(e) => {
                settle_aside(target.aside.as_deref(), dest, false);
                Err(e.into())
            }
        }
    }

    /// rename cannot merge into an existing folder, so each child is moved on its own (conflicts resolved one by
    /// one) and the source folder goes away only when nothing stayed in it: a skipped, failed or cancelled child
    /// keeps its folder.
    fn merge_moved_folder<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        dest: &Path,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<Option<PathBuf>, FileOpError> {
        for entry in std::fs::read_dir(src)? {
            if self.stopped() {
                return Ok(None);
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    self.errors.push(CopyError {
                        path: src.to_path_buf(),
                        message: err.to_string(),
                    });
                    continue;
                }
            };
            let child_src = entry.path();
            if let Err(err) = self.move_entry(&child_src, &dest.join(entry.file_name()), emitter) {
                if let Some(gone) = super::folder::vanished_folder(&err, src, dest) {
                    self.record_gone(gone);
                    return Ok(None);
                }
                self.record(child_src, &err);
            }
        }
        match std::fs::remove_dir(src) {
            Ok(()) => Ok(Some(dest.to_path_buf())),
            Err(err) if err.raw_os_error() == Some(libc::ENOTEMPTY) => Ok(None),
            Err(err) => Err(err.into()),
        }
    }
}

fn refuse_mount_point_inside(src: &Path) -> Result<(), FileOpError> {
    first_mount_point(src).map_or(Ok(()), |m| Err(FileOpError::MountPointInside(m)))
}
