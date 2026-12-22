use std::{
    borrow::Cow,
    fs::{FileTimes, Metadata},
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use tracing::{debug, warn};

use super::{
    CancelFlag, Conflict, CopyError, Op, PauseFlag, Progress, ProgressEmitter,
    data::COPY_CHUNK,
    tree::{HardLinks, first_mount_point, removable, remove_recursive, remove_tree_forcing_own_folders},
    xattrs,
};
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
    pub(super) hard_links: HardLinks,
    /// The largest file the destination file system can hold, when it has such a limit (FAT).
    pub(super) max_file_len: Option<u64>,
}

impl<R: FnMut(&Path) -> Conflict> RunState<R> {
    /// Resolve `dest` against an existing entry. Returns `Some(final_dest)` to
    /// proceed (possibly a renamed path, or the same path after removing what
    /// was there), or `None` to skip this entry. Directory-into-directory is a
    /// silent merge and never reaches here.
    ///
    /// When `dest` is the source itself (pasted into its own folder, or reached through a symlinked folder) the
    /// resolver is not asked: replacing it would delete the only copy, so a copy keeps both and a move skips.
    fn resolve_dest(&mut self, dest: &Path, same_entry: bool, src_is_dir: bool) -> Result<Option<Target>, FileOpError> {
        let mut answer = match (same_entry, self.op) {
            (false, _) => (self.resolver)(dest),
            (true, Op::Copy) => Conflict::KeepBoth,
            (true, Op::Move) => Conflict::Skip,
        };
        let mut dest = Cow::Borrowed(dest);
        loop {
            return match answer {
                Conflict::RenameTo(name) => {
                    let renamed = renamed_in_place(&dest, &name)?;
                    if std::fs::symlink_metadata(&renamed).is_err() {
                        return Ok(Some(Target {
                            path: renamed,
                            replace: false,
                        }));
                    }
                    answer = (self.resolver)(&renamed);
                    dest = Cow::Owned(renamed);
                    continue;
                }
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
                    Ok(Some(Target {
                        path: unique_destination(parent, dest.file_name().unwrap_or_default()),
                        replace: false,
                    }))
                }
                Conflict::Overwrite => {
                    let dest_is_dir = std::fs::symlink_metadata(&dest).is_ok_and(|m| m.file_type().is_dir());
                    // rename replaces a file but not a folder, so only folders go away before the new data is in place
                    let replace = !src_is_dir && !dest_is_dir;
                    if !replace {
                        remove_recursive(&dest)?;
                    }
                    Ok(Some(Target {
                        path: dest.into_owned(),
                        replace,
                    }))
                }
            };
        }
    }

    /// Block while paused, returning early if cancelled. Cheap when not paused.
    pub(super) fn wait_if_paused(&self) {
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
        refuse_special(src, &meta)?;

        // Resolve a pre-existing destination. Directory-into-existing-directory
        // is a silent merge (children get resolved individually as we recurse);
        // anything else consults the resolver (Replace / Skip / Keep both).
        let dest_meta = std::fs::symlink_metadata(dest).ok();
        let same_entry = dest_meta.as_ref().is_some_and(|d| is_same_entry(&meta, d));
        let dest_is_dir = dest_meta.as_ref().is_some_and(|m| m.file_type().is_dir());
        let merge_dirs = !same_entry && dest_is_dir && ft.is_dir() && !ft.is_symlink();
        let target = if dest_meta.is_some() && !merge_dirs {
            match self.resolve_dest(dest, same_entry, ft.is_dir())? {
                Some(t) => t,
                None => return Ok(None),
            }
        } else {
            Target {
                path: dest.to_path_buf(),
                replace: false,
            }
        };
        self.copy_to(src, &meta, &target, emitter)
    }

    /// Copies `src` to an already resolved destination. A replaced file is written under a temporary name first and
    /// renamed over the old one at the end, so a failed or cancelled copy leaves the old file intact.
    fn copy_to<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        meta: &Metadata,
        target: &Target,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<Option<PathBuf>, FileOpError> {
        refuse_special(src, meta)?;
        let ft = meta.file_type();
        let dest = target.path.as_path();
        let part;
        let write_to = if target.replace {
            part = part_path(dest);
            part.as_path()
        } else {
            dest
        };

        if ft.is_symlink() {
            Self::copy_symlink(src, write_to)?;
            if target.replace {
                finish_replace(write_to, dest)?;
            }
            self.files_done += 1;
            self.emit(emitter, src, false);
            return Ok(Some(dest.to_path_buf()));
        }

        if ft.is_dir() {
            let created = match std::fs::create_dir(dest) {
                Ok(()) => true,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && dest.is_dir() => false,
                Err(e) => return Err(creation_error(e, dest)),
            };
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
            // after the children, so a read-only source folder does not refuse them; a merged folder keeps its own
            if created {
                keep_folder_metadata(src, dest, meta);
            }
            return Ok(Some(dest.to_path_buf()));
        }

        if self.max_file_len.is_some_and(|max| meta.len() > max) {
            return Err(FileOpError::TooLargeForTarget(src.to_path_buf()));
        }
        if self.hard_links.link_again(meta, write_to) {
            self.bytes_done += meta.len();
        } else {
            if !self.copy_file_chunked(src, write_to, meta, emitter)? {
                return Ok(None);
            }
            self.hard_links.remember(meta, dest);
        }
        if target.replace {
            finish_replace(write_to, dest)?;
        }
        self.files_done += 1;
        // a burst of small files stays within the throttle (one message each would flood the UI), a large one shows
        self.emit(emitter, src, meta.len() >= COPY_CHUNK);
        Ok(Some(dest.to_path_buf()))
    }

    /// Copies the data in chunks (see `data.rs`). Returns `false` when cancelled; the partial file is
    /// removed then, and on a read or write error too.
    fn copy_file_chunked<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        dest: &Path,
        meta: &Metadata,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<bool, FileOpError> {
        let input = std::fs::File::open(src)?;
        // O_EXCL: the destination was resolved before (a free name or a temporary one), so a symlink that raced into
        // place is refused instead of written through.
        let mut output = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)
            .map_err(|e| creation_error(e, dest))?;
        let (done_before, total_before) = (self.bytes_done, self.bytes_total);
        let copied = self.copy_data(&input, &mut output, src, emitter);
        // a file that grew or shrank since the prescan: the total follows what was really copied, so the progress
        // neither passes the end nor stops short of it
        let counted = self.bytes_done - done_before;
        self.bytes_total = (total_before + counted).saturating_sub(meta.len()).max(self.bytes_done);
        if !matches!(copied, Ok(true)) {
            // a cancelled or truncated file under the final name would look like a finished copy
            drop(output);
            let _ = std::fs::remove_file(dest);
            return copied.map_err(|e| {
                if e.raw_os_error() == Some(libc::EFBIG) {
                    FileOpError::TooLargeForTarget(src.to_path_buf())
                } else {
                    e.into()
                }
            });
        }
        xattrs::copy(&input, &output);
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
        std::os::unix::fs::symlink(target, dest).map_err(|e| creation_error(e, dest))?;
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
        let mut replace = false;
        let dest_buf;
        let dest: &Path = if dest_meta.is_some() {
            if src_is_dir && dest_is_dir && !same_entry {
                return self.merge_moved_folder(src, dest, emitter);
            }
            match self.resolve_dest(dest, same_entry, src_is_dir)? {
                Some(t) => {
                    replace = t.replace;
                    dest_buf = t.path;
                    &dest_buf
                }
                None => return Ok(None),
            }
        } else {
            dest
        };

        match rename(src, dest, replace) {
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
                self.emit(emitter, src, false);
                Ok(Some(dest.to_path_buf()))
            }
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
                debug!("EXDEV fallback to copy+remove");
                if !removable(src, &src_meta) {
                    return Err(FileOpError::SourceNotRemovable(src.to_path_buf()));
                }
                if src_is_dir {
                    refuse_mount_point_inside(src)?;
                }
                let errors_before = self.errors.len();
                let target = Target {
                    path: dest.to_path_buf(),
                    replace,
                };
                let copied = self.copy_to(src, &src_meta, &target, emitter)?;
                // a folder copy stops between children on a cancel and still answers Some; a file answers Some only
                // when it is complete, so a cancel that came after its last byte still finishes its move
                let cancelled_folder = src_is_dir && self.cancel.is_cancelled();
                if cancelled_folder && copied.is_some() {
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
            Err(e) => Err(e.into()),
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
            if self.cancel.is_cancelled() {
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
                warn!(path = %child_src.display(), ?err, "skip");
                self.errors.push(CopyError {
                    path: child_src,
                    message: err.to_string(),
                });
            }
        }
        match std::fs::remove_dir(src) {
            Ok(()) => Ok(Some(dest.to_path_buf())),
            Err(err) if err.raw_os_error() == Some(libc::ENOTEMPTY) => Ok(None),
            Err(err) => Err(err.into()),
        }
    }

    pub(super) fn emit<F: FnMut(Progress)>(&self, emitter: &mut ProgressEmitter<F>, current: &Path, force: bool) {
        emitter.maybe_emit(force, || Progress {
            op: self.op,
            current: current.to_path_buf(),
            files_done: self.files_done,
            files_total: self.files_total,
            bytes_done: self.bytes_done,
            bytes_total: self.bytes_total,
        });
    }
}

#[cfg(test)]
thread_local! {
    /// Makes every rename on this thread fail as if across file systems, to test the copy-and-delete path.
    pub(super) static FORCE_EXDEV: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Without `replace` the destination was free when the conflict was resolved, so anything there now appeared
/// meanwhile and is kept.
pub(super) fn rename(src: &Path, dest: &Path, replace: bool) -> std::io::Result<()> {
    #[cfg(test)]
    if FORCE_EXDEV.get() {
        return Err(std::io::Error::from_raw_os_error(libc::EXDEV));
    }
    if replace {
        std::fs::rename(src, dest)
    } else {
        crate::rename_no_replace(src, dest)
    }
}

/// Where a conflict sends an entry; `replace` means a file is there and is replaced only once the new one is
/// complete.
struct Target {
    path: PathBuf,
    replace: bool,
}

/// `dest` with its file name replaced by the one the user typed.
fn renamed_in_place(dest: &Path, name: &std::ffi::OsStr) -> Result<PathBuf, FileOpError> {
    use std::os::unix::ffi::OsStrExt;
    if name.is_empty() || name == "." || name == ".." || name.as_bytes().contains(&b'/') {
        return Err(FileOpError::InvalidName(name.to_string_lossy().into_owned()));
    }
    Ok(dest.parent().unwrap_or_else(|| Path::new(".")).join(name))
}

/// Best effort, like `cp -p`: times and extended attributes first, since the source's mode may forbid opening the
/// folder or writing its attributes.
fn keep_folder_metadata(src: &Path, dest: &Path, meta: &Metadata) {
    if let Ok(dir) = std::fs::File::open(dest) {
        if let Ok(src_dir) = std::fs::File::open(src) {
            xattrs::copy(&src_dir, &dir);
        }
        if let (Ok(accessed), Ok(modified)) = (meta.accessed(), meta.modified()) {
            let _ = dir.set_times(FileTimes::new().set_accessed(accessed).set_modified(modified));
        }
    }
    let _ = std::fs::set_permissions(dest, meta.permissions());
}

/// Opening a pipe blocks until a writer comes and a device never ends, so neither is read like a file.
fn refuse_mount_point_inside(src: &Path) -> Result<(), FileOpError> {
    first_mount_point(src).map_or(Ok(()), |m| Err(FileOpError::MountPointInside(m)))
}

fn refuse_special(src: &Path, meta: &Metadata) -> Result<(), FileOpError> {
    let ft = meta.file_type();
    if ft.is_fifo() || ft.is_socket() || ft.is_block_device() || ft.is_char_device() {
        return Err(FileOpError::SpecialFile(src.to_path_buf()));
    }
    Ok(())
}

/// Creating an entry fails with EINVAL only for a name the file system cannot store (FAT, exFAT, NTFS via ntfs3).
fn creation_error(e: std::io::Error, dest: &Path) -> FileOpError {
    if e.raw_os_error() == Some(libc::EINVAL) {
        FileOpError::NameNotAllowed(dest.to_path_buf())
    } else {
        e.into()
    }
}

/// A hidden name beside `dest` for the data that replaces it.
fn part_path(dest: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut name = std::ffi::OsString::from(".");
    name.push(dest.file_name().unwrap_or_default());
    name.push(format!(".mykrut-part-{}-{n}", std::process::id()));
    dest.with_file_name(name)
}

fn finish_replace(part: &Path, dest: &Path) -> std::io::Result<()> {
    std::fs::rename(part, dest).inspect_err(|_| {
        let _ = std::fs::remove_file(part);
    })
}

fn is_same_entry(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_einval_on_create_means_a_refused_name() {
        let dest = Path::new("/mnt/stick/a:b");
        let refused = creation_error(std::io::Error::from_raw_os_error(libc::EINVAL), dest);
        assert!(matches!(refused, FileOpError::NameNotAllowed(p) if p == dest));
        let denied = creation_error(std::io::Error::from_raw_os_error(libc::EACCES), dest);
        assert!(matches!(denied, FileOpError::Io(_)));
    }
}
