use std::{
    borrow::Cow,
    fs::{FileTimes, Metadata},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{FileTypeExt, MetadataExt},
        io::IntoRawFd,
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use tracing::{debug, warn};

use super::{
    CancelFlag, Conflict, CopyError, Op, PauseFlag, Progress, ProgressEmitter,
    data::COPY_CHUNK,
    folder::{Folder, Step},
    journal::Journal,
    tree::{HardLinks, remove_tree_forcing_own_folders},
    xattrs,
};
use crate::file_ops::{FileOpError, unique_destination, unique_folder_destination};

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
    /// The destination ran out of space (or quota): the run stops, as every following file would fail the same way.
    pub(super) full: bool,
    /// The folder of the entry being copied.
    pub(super) parent: Parent,
    /// Kept while a folder moves by copy.
    pub(super) journal: Option<Journal>,
    /// See the fields of `CopyOutcome`.
    pub(super) made: Vec<(PathBuf, PathBuf)>,
    pub(super) merged: Vec<(PathBuf, PathBuf)>,
    pub(super) replaced: Vec<PathBuf>,
}

/// Where the entry being copied belongs.
#[derive(Clone, Copy, Default)]
pub(super) struct Parent {
    /// This run made the folder (or one above it), so what is copied into it needs no mention of its own.
    pub(super) made: bool,
    /// Its position in the journal.
    pub(super) journal: usize,
}

impl<R: FnMut(&Path) -> Conflict> RunState<R> {
    /// Resolve `dest` against an existing entry. Returns `Some(final_dest)` to
    /// proceed (possibly a renamed path, or the same path after removing what
    /// was there), or `None` to skip this entry. Directory-into-directory is a
    /// silent merge and never reaches here.
    ///
    /// When `dest` is the source itself (pasted into its own folder, or reached through a symlinked folder) the
    /// resolver is not asked: replacing it would delete the only copy, so a copy keeps both and a move skips.
    pub(super) fn resolve_dest(
        &mut self,
        dest: &Path,
        same_entry: bool,
        src_is_dir: bool,
    ) -> Result<Option<Target>, FileOpError> {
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
                            aside: None,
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
                    let name = dest.file_name().unwrap_or_default();
                    Ok(Some(Target {
                        path: if src_is_dir {
                            unique_folder_destination(parent, name)
                        } else {
                            unique_destination(parent, name)
                        },
                        replace: false,
                        aside: None,
                    }))
                }
                Conflict::Overwrite => {
                    let dest_is_dir = std::fs::symlink_metadata(&dest).is_ok_and(|m| m.file_type().is_dir());
                    // rename replaces a file but not a folder, so where a folder is involved the old entry is moved
                    // aside, to be deleted once the new one is complete or put back when it fails
                    let replace = !src_is_dir && !dest_is_dir;
                    let aside = if replace { None } else { Some(put_aside(&dest)?) };
                    Ok(Some(Target {
                        path: dest.into_owned(),
                        replace,
                        aside,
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
        match self.copy_entry_step(src, dest, emitter)? {
            Step::Done(dest) => Ok(dest),
            Step::Folder(folder) => Ok(Some(self.copy_folder(folder, emitter))),
        }
    }

    /// [`Self::copy_entry`] that hands a folder back once it is created, for the caller to fill.
    pub(super) fn copy_entry_step<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        dest: &Path,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<Step, FileOpError> {
        self.wait_if_paused();
        if self.cancel.is_cancelled() {
            return Ok(Step::Done(None));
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
                None => return Ok(Step::Done(None)),
            }
        } else {
            Target {
                path: dest.to_path_buf(),
                replace: false,
                aside: None,
            }
        };
        self.copy_to_step(src, &meta, &target, emitter)
    }

    /// Copies `src` to an already resolved destination. A replaced file is written under a temporary name first and
    /// renamed over the old one at the end, so a failed or cancelled copy leaves the old file intact.
    pub(super) fn copy_to<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        meta: &Metadata,
        target: &Target,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<Option<PathBuf>, FileOpError> {
        match self.copy_to_step(src, meta, target, emitter)? {
            Step::Done(dest) => Ok(dest),
            Step::Folder(folder) => Ok(Some(self.copy_folder(folder, emitter))),
        }
    }

    fn copy_to_step<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        meta: &Metadata,
        target: &Target,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<Step, FileOpError> {
        let step = self.copy_to_step_unsettled(src, meta, target, emitter);
        match step {
            // a folder settles what it replaced once its children are copied (`copy_folder`)
            Ok(Step::Folder(mut folder)) => {
                folder.aside.clone_from(&target.aside);
                folder.parent = self.parent;
                if let Some(journal) = &mut self.journal {
                    folder.journal = journal.folder(src, &folder.dest, folder.created);
                }
                if folder.created && folder.aside.is_none() {
                    self.note_copied(src, &folder.dest, false);
                }
                Ok(Step::Folder(folder))
            }
            Ok(Step::Done(done)) => {
                settle_aside(target.aside.as_deref(), &target.path, done.is_some());
                if let Some(dest) = &done {
                    let replaced = target.replaces();
                    if let Some(journal) = &mut self.journal {
                        journal.file(self.parent.journal, src, dest, replaced);
                    }
                    self.note_copied(src, dest, replaced);
                }
                Ok(Step::Done(done))
            }
            Err(err) => {
                settle_aside(target.aside.as_deref(), &target.path, false);
                Err(err)
            }
        }
    }

    /// A finished copy for the undo; what a move brought is noted once its source is gone.
    pub(super) fn note_copied(&mut self, src: &Path, dest: &Path, replaced: bool) {
        if self.op == Op::Move || self.parent.made {
            return;
        }
        if replaced {
            self.replaced.push(dest.to_path_buf());
        } else {
            self.made.push((src.to_path_buf(), dest.to_path_buf()));
        }
    }

    fn copy_to_step_unsettled<F: FnMut(Progress)>(
        &mut self,
        src: &Path,
        meta: &Metadata,
        target: &Target,
        emitter: &mut ProgressEmitter<F>,
    ) -> Result<Step, FileOpError> {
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
            return Ok(Step::Done(Some(dest.to_path_buf())));
        }

        if ft.is_dir() {
            let created = match std::fs::create_dir(dest) {
                Ok(()) => true,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && dest.is_dir() => false,
                Err(e) => return Err(creation_error(e, dest)),
            };
            let errors_before = self.errors.len();
            let children = self.children_of(src)?;
            return Ok(Step::Folder(Box::new(Folder {
                src: src.to_path_buf(),
                dest: dest.to_path_buf(),
                meta: meta.clone(),
                created,
                children,
                aside: None,
                errors_before,
                parent: Parent::default(),
                journal: 0,
            })));
        }

        if self.max_file_len.is_some_and(|max| meta.len() > max) {
            return Err(FileOpError::TooLargeForTarget(src.to_path_buf()));
        }
        if self.hard_links.link_again(meta, write_to) {
            self.bytes_done += meta.len();
        } else {
            if !self.copy_file_chunked(src, write_to, meta, emitter)? {
                return Ok(Step::Done(None));
            }
            self.hard_links.remember(meta, dest);
        }
        if target.replace {
            finish_replace(write_to, dest)?;
        }
        self.files_done += 1;
        // a burst of small files stays within the throttle (one message each would flood the UI), a large one shows
        self.emit(emitter, src, meta.len() >= COPY_CHUNK);
        Ok(Step::Done(Some(dest.to_path_buf())))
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
        let input = super::data::open_source(src)?;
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
        if let Err(err) = close_checked(output) {
            let _ = std::fs::remove_file(dest);
            return Err(err.into());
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
pub(super) struct Target {
    pub(super) path: PathBuf,
    pub(super) replace: bool,
    /// Where the entry this one replaces waits until it is complete.
    pub(super) aside: Option<PathBuf>,
}

impl Target {
    /// An entry that was there goes away for this one.
    pub(super) const fn replaces(&self) -> bool {
        self.replace || self.aside.is_some()
    }
}

/// Network file systems send the last data when the file is closed and report only then that it did not arrive;
/// dropping a `File` hides that, and a move would go on to delete the source.
fn close_checked(file: std::fs::File) -> std::io::Result<()> {
    // SAFETY: the descriptor is owned here and closed once; after EINTR Linux has closed it too.
    if unsafe { libc::close(file.into_raw_fd()) } == 0 {
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    if err.kind() == std::io::ErrorKind::Interrupted {
        Ok(())
    } else {
        Err(err)
    }
}

/// Renames `dest` to a hidden name beside it.
fn put_aside(dest: &Path) -> Result<PathBuf, FileOpError> {
    let aside = part_path(dest);
    std::fs::rename(dest, &aside)?;
    Ok(aside)
}

/// Deletes the entry moved aside for `dest` when the new one is `complete`, else removes what was written at `dest`
/// and puts the old entry back.
pub(super) fn settle_aside(aside: Option<&Path>, dest: &Path, complete: bool) {
    let Some(aside) = aside else {
        return;
    };
    if complete {
        if let Err(err) = remove_tree_forcing_own_folders(aside) {
            warn!(path = %aside.display(), ?err, "replaced entry not removed");
        }
        return;
    }
    if std::fs::symlink_metadata(dest).is_ok()
        && let Err(err) = remove_tree_forcing_own_folders(dest)
    {
        warn!(path = %dest.display(), ?err, "incomplete replacement not removed");
    }
    if let Err(err) = std::fs::rename(aside, dest) {
        warn!(path = %aside.display(), ?err, "replaced entry not put back");
    }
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
pub(super) fn keep_folder_metadata(src: &Path, dest: &Path, meta: &Metadata) {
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

/// The longest file name Linux file systems store, in bytes.
const NAME_MAX: usize = 255;

/// A hidden name beside `dest` for the data that replaces it.
fn part_path(dest: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let suffix = format!(".mykrut-part-{}-{n}", std::process::id());
    // a destination name near the limit is cut, else the temporary name could not be created (ENAMETOOLONG)
    let room = NAME_MAX - 1 - suffix.len();
    let kept = dest.file_name().unwrap_or_default().as_bytes();
    let mut name = b".".to_vec();
    name.extend_from_slice(kept.get(..room).unwrap_or(kept));
    name.extend_from_slice(suffix.as_bytes());
    dest.with_file_name(std::ffi::OsString::from_vec(name))
}

fn finish_replace(part: &Path, dest: &Path) -> std::io::Result<()> {
    std::fs::rename(part, dest).inspect_err(|_| {
        let _ = std::fs::remove_file(part);
    })
}

pub(super) fn is_same_entry(a: &Metadata, b: &Metadata) -> bool {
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
