use std::{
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
    fn resolve_dest(&mut self, dest: &Path) -> Result<Option<PathBuf>, FileOpError> {
        match (self.resolver)(dest) {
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

        // Resolve a pre-existing destination. Directory-into-existing-directory
        // is a silent merge (children get resolved individually as we recurse);
        // anything else consults the resolver (Replace / Skip / Keep both).
        let dest_meta = std::fs::symlink_metadata(dest).ok();
        let dest_is_dir = dest_meta.as_ref().is_some_and(|m| m.file_type().is_dir());
        let merge_dirs = dest_is_dir && ft.is_dir() && !ft.is_symlink();
        let dest_buf;
        let dest: &Path = if dest_meta.is_some() && !merge_dirs {
            match self.resolve_dest(dest)? {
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

        self.copy_file_chunked(src, dest, meta.len(), emitter)?;
        self.files_done += 1;
        self.emit(emitter, src.to_path_buf(), true);
        Ok(Some(dest.to_path_buf()))
    }

    fn copy_file_chunked<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        dest: &Path,
        size: u64,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<(), FileOpError> {
        use std::io::{Read, Write};

        let mut input = std::fs::File::open(src)?;
        // `create_new` (O_CREAT|O_EXCL) rather than `create`: by here the
        // destination has already been resolved (kept-both → unique name, or
        // overwrite → existing removed), so it must not exist. This also refuses
        // to follow/truncate a symlink that raced into place at `dest`, keeping
        // the write inside `dest_dir`.
        let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(dest)?;
        // Permissions are restored after the data copy (see set_permissions
        // below); the freshly created file starts at the process umask.
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            self.wait_if_paused();
            if self.cancel.is_cancelled() {
                drop(output);
                let _ = std::fs::remove_file(dest);
                return Ok(());
            }
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            #[expect(
                clippy::indexing_slicing,
                reason = "`n` is the byte count from read(), always <= buf.len()"
            )]
            output.write_all(&buf[..n])?;
            self.bytes_done += n as u64;
            self.emit(emitter, src.to_path_buf(), false);
        }
        output.flush()?;
        drop(output);
        // Preserve permissions (best effort).
        if let Ok(meta) = std::fs::metadata(src) {
            let _ = std::fs::set_permissions(dest, meta.permissions());
        }
        debug!(src = %src.display(), dest = %dest.display(), size, "file copied");
        Ok(())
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
        let src_is_dir = std::fs::symlink_metadata(src).is_ok_and(|m| m.file_type().is_dir());
        let dest_meta = std::fs::symlink_metadata(dest).ok();
        let dest_is_dir = dest_meta.as_ref().is_some_and(|m| m.file_type().is_dir());
        let dest_buf;
        let dest: &Path = if dest_meta.is_some() {
            if src_is_dir && dest_is_dir {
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
            match self.resolve_dest(dest)? {
                Some(d) => {
                    dest_buf = d;
                    &dest_buf
                }
                None => return Ok(None),
            }
        } else {
            dest
        };

        // EXDEV = 18 on Linux + macOS + BSD; rename across mounts fails with this.
        const EXDEV: i32 = 18;
        match std::fs::rename(src, dest) {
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
            Err(e) if matches!(e.raw_os_error(), Some(c) if c == EXDEV) => {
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

fn remove_recursive(p: &Path) -> Result<(), std::io::Error> {
    let meta = std::fs::symlink_metadata(p)?;
    if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}
