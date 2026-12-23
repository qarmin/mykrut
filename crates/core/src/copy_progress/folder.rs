//! Filling a copied folder with a loop over an explicit stack instead of a recursion per level: a folder nested a
//! few thousand levels deep overflowed the 2 MiB stack of the app's transfer thread and aborted the whole app.
//! Each level keeps its child names rather than an open directory handle, so depth does not run into the open file
//! limit either.

use std::{
    ffi::OsString,
    fs::Metadata,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use tracing::warn;

use super::{
    Conflict, CopyError, Progress, ProgressEmitter,
    run_state::{Parent, RunState, keep_folder_metadata, settle_aside},
};
use crate::file_ops::FileOpError;

/// What one step of a copy left: a finished entry (`None` when skipped or cancelled) or a created folder whose
/// children are still to copy.
pub(super) enum Step {
    Done(Option<PathBuf>),
    Folder(Box<Folder>),
}

pub(super) struct Folder {
    pub(super) src: PathBuf,
    pub(super) dest: PathBuf,
    pub(super) meta: Metadata,
    /// False when the copy merges into a folder that was there, which keeps its own metadata.
    pub(super) created: bool,
    pub(super) children: std::vec::IntoIter<OsString>,
    /// The entry this folder replaces, settled when the folder is done (`settle_aside`).
    pub(super) aside: Option<PathBuf>,
    /// Errors recorded before the folder was read; more by the time it is done mean it is incomplete.
    pub(super) errors_before: usize,
    pub(super) parent: Parent,
    /// Its position in the journal.
    pub(super) journal: usize,
}

/// After `err` from a child of `src` copied or moved into `dest`: the folder that cannot take any more children, so
/// the rest of `src` is skipped with this one error. Another program removed or replaced one of them, or made `dest`
/// read-only (or its file system was remounted read-only).
pub(super) fn lost_folder(err: &FileOpError, src: &Path, dest: &Path) -> Option<FileOpError> {
    let FileOpError::Io(io) = err else {
        return None;
    };
    match io.raw_os_error()? {
        libc::ENOENT | libc::ENOTDIR => [dest, src]
            .into_iter()
            .find(|dir| !std::fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir()))
            .map(|dir| FileOpError::FolderGone(dir.to_path_buf())),
        libc::EACCES | libc::EPERM | libc::EROFS => {
            (!writable(dest)).then(|| FileOpError::FolderNotWritable(dest.to_path_buf()))
        }
        _ => None,
    }
}

fn writable(dir: &Path) -> bool {
    let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
        return true;
    };
    // SAFETY: a valid NUL-terminated path.
    unsafe { libc::access(c.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

impl<R: FnMut(&Path) -> Conflict> RunState<R> {
    /// Cancelled, or the destination is full.
    pub(super) fn stopped(&self) -> bool {
        self.cancel.is_cancelled() || self.full
    }

    /// A failed entry; a full destination is recorded once and stops the run.
    pub(super) fn record(&mut self, path: PathBuf, err: FileOpError) {
        warn!(path = %path.display(), ?err, "skip");
        let full =
            matches!(&err, FileOpError::Io(io) if matches!(io.raw_os_error(), Some(libc::ENOSPC | libc::EDQUOT)));
        if full {
            if !self.full {
                self.full = true;
                let cause = FileOpError::DestinationFull(path.clone());
                self.errors.push(CopyError::new(path, cause));
            }
            return;
        }
        self.errors.push(CopyError::new(path, err));
    }

    /// The one error of a folder `lost_folder` found.
    pub(super) fn record_lost(&mut self, err: FileOpError) {
        let (FileOpError::FolderGone(path) | FileOpError::FolderNotWritable(path)) = &err else {
            return;
        };
        warn!(path = %path.display(), ?err, "rest of the folder skipped");
        let path = path.clone();
        self.errors.push(CopyError::new(path, err));
    }

    /// The names in `src`; an unreadable entry is recorded and left out.
    pub(super) fn children_of(&mut self, src: &Path) -> Result<std::vec::IntoIter<OsString>, FileOpError> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(src)? {
            match entry {
                Ok(entry) => names.push(entry.file_name()),
                Err(err) => {
                    warn!(dir = %src.display(), ?err, "skip unreadable child");
                    self.errors.push(CopyError::new(src.to_path_buf(), err));
                }
            }
        }
        Ok(names.into_iter())
    }

    /// Copies the children of `top` and of every folder below it; a failed child is recorded and its siblings go on.
    /// Returns the destination of `top`, also when cancelled part way.
    pub(super) fn copy_folder<F: FnMut(Progress)>(
        &mut self,
        top: Box<Folder>,
        emitter: &mut ProgressEmitter<F>,
    ) -> PathBuf {
        let top_dest = top.dest.clone();
        let mut stack = vec![top];
        while let Some(folder) = stack.last_mut() {
            if self.stopped() {
                break;
            }
            let Some(name) = folder.children.next() else {
                if let Some(done) = stack.pop() {
                    if done.created {
                        // after the children, so a read-only source folder does not refuse them
                        keep_folder_metadata(&done.src, &done.dest, &done.meta);
                    }
                    let complete = self.errors.len() == done.errors_before;
                    settle_aside(done.aside.as_deref(), &done.dest, complete);
                    if done.aside.is_some() && complete {
                        self.parent = done.parent;
                        self.note_copied(&done.src, &done.dest, true);
                    }
                }
                continue;
            };
            let child_src = folder.src.join(&name);
            let child_dest = folder.dest.join(&name);
            self.parent = Parent {
                made: folder.created || folder.parent.made,
                journal: folder.journal,
            };
            match self.copy_entry_step(&child_src, &child_dest, emitter) {
                Ok(Step::Folder(child)) => stack.push(child),
                Ok(Step::Done(_)) => {}
                Err(err) => match stack
                    .last()
                    .and_then(|folder| lost_folder(&err, &folder.src, &folder.dest))
                {
                    // One error for a folder another program removed or locked, not one per child left in it.
                    Some(lost) => {
                        self.record_lost(lost);
                        if let Some(folder) = stack.last_mut() {
                            folder.children = Vec::new().into_iter();
                        }
                    }
                    None => self.record(child_src, err),
                },
            }
        }
        // cancelled or stopped: the folders left open are incomplete
        for open in stack.iter().rev() {
            settle_aside(open.aside.as_deref(), &open.dest, false);
        }
        top_dest
    }
}
