//! Moving an entry: a rename where it can, a merge child by child into an existing folder, and a copy followed by
//! removing the source across file systems.

use std::path::{Path, PathBuf};

use tracing::{debug, warn};

use super::{
    Conflict, CopyError, Progress, ProgressEmitter, counted_len,
    journal::Journal,
    run_state::{RunState, Target, is_same_entry, rename, settle_aside},
    tree::{first_mount_point, removable},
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
                self.note_moved(src, &target);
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
                if src_is_dir {
                    return self.move_folder_by_copy(src, &src_meta, &target, emitter);
                }
                // a cancel that came after its last byte still finishes the move of a file
                let copied = self.copy_to(src, &src_meta, &target, emitter)?;
                if copied.is_some() {
                    std::fs::remove_file(src)?;
                    self.note_moved(src, &target);
                }
                Ok(copied)
            }
            Err(e) => {
                settle_aside(target.aside.as_deref(), dest, false);
                Err(e.into())
            }
        }
    }

    fn note_moved(&mut self, src: &Path, target: &Target) {
        self.made.push((src.to_path_buf(), target.path.clone()));
        if target.replaces() {
            self.replaced.push(target.path.clone());
        }
    }

    /// Moves a folder to another file system: a copy, then the source goes, both only as far as the copy went, since
    /// other programs may change the two folders meanwhile.
    fn move_folder_by_copy<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        src_meta: &std::fs::Metadata,
        target: &Target,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<Option<PathBuf>, FileOpError> {
        let (errors_before, skipped_before) = (self.errors.len(), self.skipped);
        self.journal = Some(Journal::default());
        let copied = self.copy_to(src, src_meta, target, emitter);
        let journal = self.journal.take().unwrap_or_default();
        let Some(dest) = copied? else {
            return Ok(None);
        };
        if self.cancel.is_cancelled() {
            warn!(path = %src.display(), "move cancelled, source kept");
            // with an entry moved aside, the copy already gave its place back to it
            if target.aside.is_none() {
                journal.roll_back();
            }
            return Ok(None);
        }
        // per-child errors are collected rather than returned, so a grown count means a part of the tree was not
        // copied; the source stays whole then
        if self.errors.len() != errors_before {
            warn!(path = %src.display(), "copy incomplete, source kept");
            return Ok(None);
        }
        journal.remove_sources()?;
        if std::fs::symlink_metadata(src).is_err() {
            self.note_moved(src, target);
            return Ok(Some(dest));
        }
        let left = journal.left();
        self.made.extend(left.files);
        self.merged.extend(left.folders.into_iter().rev());
        Ok((self.skipped == skipped_before).then_some(dest))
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
                    self.errors.push(CopyError::new(src.to_path_buf(), err));
                    continue;
                }
            };
            let child_src = entry.path();
            if let Err(err) = self.move_entry(&child_src, &dest.join(entry.file_name()), emitter) {
                if let Some(lost) = super::folder::lost_folder(&err, src, dest) {
                    self.record_lost(lost);
                    return Ok(None);
                }
                self.record(child_src, err);
            }
        }
        match std::fs::remove_dir(src) {
            Ok(()) => {
                self.merged.push((src.to_path_buf(), dest.to_path_buf()));
                Ok(Some(dest.to_path_buf()))
            }
            Err(err) if err.raw_os_error() == Some(libc::ENOTEMPTY) => Ok(None),
            Err(err) => Err(err.into()),
        }
    }
}

fn refuse_mount_point_inside(src: &Path) -> Result<(), FileOpError> {
    first_mount_point(src).map_or(Ok(()), |m| Err(FileOpError::MountPointInside(m)))
}
