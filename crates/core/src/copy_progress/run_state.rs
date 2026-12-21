use std::{
    fs::{FileTimes, Metadata},
    io::Read,
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
    time::Duration,
};

use tracing::{debug, warn};

use super::{CancelFlag, Conflict, CopyError, Op, PauseFlag, Progress, ProgressEmitter};
use crate::file_ops::{FileOpError, unique_destination};

pub(super) struct RunState<R> {
    pub(super) op: Op,
    pub(super) cancel: CancelFlag,
    pub(super) pause: PauseFlag,
    pub(super) resolver: R,
    pub(super) files_total: u64,
    pub(super) bytes_total: u64,
    pub(super) files_done: u64,
    pub(super) bytes_done: u64,
    /// Failures encountered while recursing into directories (the top-level
    /// loop in `run` records its own; this collects deeper ones).
    pub(super) errors: Vec<CopyError>,
    /// Count of entries skipped via [`Conflict::Skip`].
    pub(super) skipped: u64,
}

impl<R: FnMut(&Path) -> Conflict> RunState<R> {
    /// Resolve `dest` against an existing entry. Returns `Some(final_dest)` to
    /// proceed (possibly a renamed path, or the same path after removing what
    /// was there), or `None` to skip this entry. Directory-into-directory is a
    /// silent merge and never reaches here.
    ///
    /// When `dest` is the source itself (pasted into its own folder, or reached through a symlinked folder) the
    /// resolver is not asked: replacing it would delete the only copy, so a copy keeps both and a move skips.
    fn resolve_dest(&mut self, dest: &Path, same_entry: bool) -> Result<Option<PathBuf>, FileOpError> {
        let answer = match (same_entry, self.op) {
            (false, _) => (self.resolver)(dest),
            (true, Op::Copy) => Conflict::KeepBoth,
            (true, Op::Move) => Conflict::Skip,
        };
        match answer {
            Conflict::Skip => {
                self.skipped += 1;
                Ok(None)
            }
            Conflict::Cancel => {
                self.cancel.cancel();
                Ok(None)
            }
            Conflict::KeepBoth => {
                let parent = dest.parent().unwrap_or_else(|| Path::new("."));
                let name = dest
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                Ok(Some(unique_destination(parent, &name)))
            }
            Conflict::Overwrite => {
                remove_recursive(dest)?;
                Ok(Some(dest.to_path_buf()))
            }
        }
    }

    /// Block while paused, returning early if cancelled. Cheap when not paused.
    fn wait_if_paused(&self) {
        while self.pause.is_paused() && !self.cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Returns the final destination written on success, or `None` if the entry
    /// was skipped (conflict → Skip, or cancelled).
    pub(super) fn copy_entry<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        dest: &Path,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<Option<PathBuf>, FileOpError> {
        self.wait_if_paused();
        if self.cancel.is_cancelled() {
            return Ok(None);
        }
        let meta = std::fs::symlink_metadata(src)?;
        let ft = meta.file_type();
        // Opening a pipe blocks until a writer comes and a device never ends, so neither is read like a file.
        if ft.is_fifo() || ft.is_socket() || ft.is_block_device() || ft.is_char_device() {
            return Err(FileOpError::SpecialFile(src.to_path_buf()));
        }

        // Resolve a pre-existing destination. Directory-into-existing-directory
        // is a silent merge (children get resolved individually as we recurse);
        // anything else consults the resolver (Replace / Skip / Keep both).
        let dest_meta = std::fs::symlink_metadata(dest).ok();
        let same_entry = dest_meta.as_ref().is_some_and(|d| is_same_entry(&meta, d));
        let dest_is_dir = dest_meta.as_ref().is_some_and(|m| m.file_type().is_dir());
        let merge_dirs = !same_entry && dest_is_dir && ft.is_dir() && !ft.is_symlink();
        let dest_buf;
        let dest: &Path = if dest_meta.is_some() && !merge_dirs {
            match self.resolve_dest(dest, same_entry)? {
                Some(d) => {
                    dest_buf = d;
                    &dest_buf
                }
                None => return Ok(None),
            }
        } else {
            dest
        };

        if ft.is_symlink() {
            Self::copy_symlink(src, dest)?;
            self.files_done += 1;
            // Force on file boundary so the UI count stays accurate even for fast tiny files.
            self.emit(emitter, src.to_path_buf(), true);
            return Ok(Some(dest.to_path_buf()));
        }

        if ft.is_dir() {
            std::fs::create_dir_all(dest)?;
            for entry in std::fs::read_dir(src)? {
                let entry = match entry {
                    Ok(e) => e,
                    Err(err) => {
                        warn!(dir = %src.display(), ?err, "skip unreadable child");
                        self.errors.push(CopyError {
                            path: src.to_path_buf(),
                            message: err.to_string(),
                        });
                        continue;
                    }
                };
                let child_src = entry.path();
                let child_dest = dest.join(entry.file_name());
                if self.cancel.is_cancelled() {
                    return Ok(Some(dest.to_path_buf()));
                }
                // Record the failure and keep going with the siblings instead
                // of aborting the whole directory on the first bad child.
                if let Err(err) = self.copy_entry(&child_src, &child_dest, emitter) {
                    warn!(path = %child_src.display(), ?err, "skip");
                    self.errors.push(CopyError {
                        path: child_src,
                        message: err.to_string(),
                    });
                }
            }
            return Ok(Some(dest.to_path_buf()));
        }

        if !self.copy_file_chunked(src, dest, &meta, emitter)? {
            return Ok(None);
        }
        self.files_done += 1;
        self.emit(emitter, src.to_path_buf(), true);
        Ok(Some(dest.to_path_buf()))
    }

    /// Copies the data in chunks through `std::io::copy`, which uses `copy_file_range` (in-kernel, reflinks on
    /// btrfs and XFS) and falls back to reading and writing. Returns `false` when cancelled; the partial file is
    /// removed then.
    fn copy_file_chunked<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        dest: &Path,
        meta: &Metadata,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<bool, FileOpError> {
        let input = std::fs::File::open(src)?;
        // `create_new` (O_CREAT|O_EXCL) rather than `create`: by here the
        // destination has already been resolved (kept-both → unique name, or
        // overwrite → existing removed), so it must not exist. This also refuses
        // to follow/truncate a symlink that raced into place at `dest`, keeping
        // the write inside `dest_dir`.
        let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(dest)?;
        loop {
            self.wait_if_paused();
            if self.cancel.is_cancelled() {
                drop(output);
                let _ = std::fs::remove_file(dest);
                return Ok(false);
            }
            let n = std::io::copy(&mut (&input).take(COPY_CHUNK), &mut output)?;
            if n == 0 {
                break;
            }
            self.bytes_done += n;
            self.emit(emitter, src.to_path_buf(), false);
        }
        // Best effort, like `cp -p`: mode and times of the source (the file starts at the process umask).
        let _ = output.set_permissions(meta.permissions());
        if let (Ok(accessed), Ok(modified)) = (meta.accessed(), meta.modified()) {
            let _ = output.set_times(FileTimes::new().set_accessed(accessed).set_modified(modified));
        }
        debug!(src = %src.display(), dest = %dest.display(), size = meta.len(), "file copied");
        Ok(true)
    }

    fn copy_symlink(src: &Path, dest: &Path) -> Result<(), FileOpError> {
        let target = std::fs::read_link(src)?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, dest)?;
        #[cfg(windows)]
        {
            let _ = target;
            return Err(FileOpError::Io(std::io::Error::new(
                std::io::ErrorKind::Other,
                "symlink copy not implemented on Windows",
            )));
        }
        Ok(())
    }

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
        let dest_buf;
        let dest: &Path = if dest_meta.is_some() {
            if src_is_dir && dest_is_dir && !same_entry {
                // Directory merge: rename can't merge into an existing dir, so
                // copy (resolving each child) then drop the source on success.
                let errors_before = self.errors.len();
                self.copy_entry(src, dest, emitter)?;
                if !self.cancel.is_cancelled() && self.errors.len() == errors_before {
                    remove_recursive(src)?;
                    return Ok(Some(dest.to_path_buf()));
                }
                return Ok(None);
            }
            match self.resolve_dest(dest, same_entry)? {
                Some(d) => {
                    dest_buf = d;
                    &dest_buf
                }
                None => return Ok(None),
            }
        } else {
            dest
        };

        match rename(src, dest) {
            Ok(()) => {
                // Same-FS rename is instant - bump counts approximately.
                let meta = std::fs::symlink_metadata(dest)?;
                if meta.is_dir() {
                    // Count files inside the moved dir for accurate totals.
                    if let Ok(walked) = walkdir::WalkDir::new(dest)
                        .into_iter()
                        .filter_map(Result::ok)
                        .filter(|e| e.metadata().is_ok_and(|m| m.is_file()))
                        .try_fold((0u64, 0u64), |(f, b), e| {
                            let m = e.metadata()?;
                            Ok::<_, walkdir::Error>((f + 1, b + m.len()))
                        })
                    {
                        self.files_done += walked.0;
                        self.bytes_done += walked.1;
                    }
                } else {
                    self.files_done += 1;
                    self.bytes_done += meta.len();
                }
                self.emit(emitter, src.to_path_buf(), false);
                Ok(Some(dest.to_path_buf()))
            }
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
                debug!("EXDEV fallback to copy+remove");
                let errors_before = self.errors.len();
                self.copy_entry(src, dest, emitter)?;
                // Delete the source ONLY if the copy fully succeeded and was not
                // cancelled. copy_entry now collects per-child errors instead of
                // returning Err, so a grown error count means part of the tree
                // failed to copy - removing the source would lose that data.
                if self.cancel.is_cancelled() || self.errors.len() != errors_before {
                    warn!(path = %src.display(), "EXDEV move: copy incomplete, source kept");
                    Ok(None)
                } else {
                    remove_recursive(src)?;
                    Ok(Some(dest.to_path_buf()))
                }
            }
            Err(e) => Err(e.into()),
        }
    }

    fn emit<F: FnMut(Progress)>(&self, emitter: &mut ProgressEmitter<F>, current: PathBuf, force: bool) {
        emitter.maybe_emit(
            Progress {
                op: self.op,
                current,
                files_done: self.files_done,
                files_total: self.files_total,
                bytes_done: self.bytes_done,
                bytes_total: self.bytes_total,
            },
            force,
        );
    }
}

#[cfg(test)]
thread_local! {
    /// Makes every rename on this thread fail as if across file systems, to test the copy-and-delete path.
    pub(super) static FORCE_EXDEV: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn rename(src: &Path, dest: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    if FORCE_EXDEV.get() {
        return Err(std::io::Error::from_raw_os_error(libc::EXDEV));
    }
    // a conflict was resolved before (Overwrite removed the destination), so anything there now appeared meanwhile
    crate::rename_no_replace(src, dest)
}

/// Bytes per `std::io::copy` call: small enough for cancel and progress to answer within a moment on a slow disk.
const COPY_CHUNK: u64 = 4 << 20;

fn is_same_entry(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev() && a.ino() == b.ino()
}

fn remove_recursive(p: &Path) -> Result<(), std::io::Error> {
    let meta = std::fs::symlink_metadata(p)?;
    if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}
