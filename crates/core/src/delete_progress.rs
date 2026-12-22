//! Permanent delete with progress and cancellation, for trees too large to vanish in one blocking call.
//!
//! Like `rm -rf` it keeps going after an entry it cannot remove and reports the failure per selected item, so one
//! file of another user does not leave the rest of a 100k-file folder in place.

use std::path::{Path, PathBuf};

use tracing::{info, warn};

use crate::copy_progress::{CancelFlag, CopyError, ProgressEmitter, tree::make_folders_writable};

#[derive(Clone, Debug)]
pub struct DeleteProgress {
    /// The entry removed last (file, link or emptied folder).
    pub current: PathBuf,
    /// Entries removed so far, folders included.
    pub removed: u64,
}

#[derive(Clone, Debug, Default)]
pub struct DeleteOutcome {
    /// Selected paths that are gone now (already missing ones included).
    pub deleted: Vec<PathBuf>,
    /// The first failure of each selected path that is still there, partly or whole.
    pub errors: Vec<CopyError>,
    /// Entries removed, folders included.
    pub removed: u64,
    pub cancelled: bool,
}

/// Removes `paths` for good, folders recursively and read-only folders of the user's own included. `on_progress`
/// runs on the calling thread, at most ~30 times per second.
pub fn delete_with_progress<F: FnMut(DeleteProgress)>(
    paths: &[PathBuf],
    cancel: &CancelFlag,
    on_progress: F,
) -> DeleteOutcome {
    let mut run = Run {
        cancel,
        emitter: ProgressEmitter::new(on_progress),
        removed: 0,
        denied: false,
    };
    let mut outcome = DeleteOutcome::default();
    for path in paths {
        if cancel.is_cancelled() {
            break;
        }
        match run.delete_item(path) {
            Ok(()) => outcome.deleted.push(path.clone()),
            Err(e) if cancel.is_cancelled() && e.kind() == std::io::ErrorKind::Interrupted => break,
            Err(e) => {
                warn!(path = %path.display(), %e, "delete failed");
                outcome.errors.push(CopyError {
                    path: path.clone(),
                    message: e.to_string(),
                });
            }
        }
    }
    outcome.removed = run.removed;
    outcome.cancelled = cancel.is_cancelled();
    info!(
        deleted = outcome.deleted.len(),
        errors = outcome.errors.len(),
        removed = outcome.removed,
        cancelled = outcome.cancelled,
        "delete_with_progress"
    );
    outcome
}

struct Run<'a, F> {
    cancel: &'a CancelFlag,
    emitter: ProgressEmitter<F>,
    removed: u64,
    /// A folder could not be read or emptied for lack of permission; the error that ends the walk may be a later
    /// "directory not empty" of its parent.
    denied: bool,
}

impl<F: FnMut(DeleteProgress)> Run<'_, F> {
    fn delete_item(&mut self, path: &Path) -> std::io::Result<()> {
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        if !meta.file_type().is_dir() {
            std::fs::remove_file(path)?;
            self.removed_one(path);
            return Ok(());
        }
        self.denied = false;
        match self.remove_tree(path) {
            Err(_) if self.denied && !self.cancel.is_cancelled() => {
                make_folders_writable(path);
                self.remove_tree(path)
            }
            other => other,
        }
    }

    /// Children before their folder; the first error is returned after the walk removed all it could.
    fn remove_tree(&mut self, root: &Path) -> std::io::Result<()> {
        let mut first_error = None;
        for entry in walkdir::WalkDir::new(root).follow_links(false).contents_first(true) {
            if self.cancel.is_cancelled() {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            let result = match entry {
                Ok(entry) if entry.file_type().is_dir() => {
                    std::fs::remove_dir(entry.path()).map(|()| entry.into_path())
                }
                Ok(entry) => std::fs::remove_file(entry.path()).map(|()| entry.into_path()),
                Err(e) => swapped_for_file(&e).unwrap_or_else(|| Err(e.into())),
            };
            match result {
                Ok(path) => self.removed_one(&path),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    self.denied |= e.kind() == std::io::ErrorKind::PermissionDenied;
                    first_error.get_or_insert(e);
                }
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    fn removed_one(&mut self, path: &Path) {
        self.removed += 1;
        let removed = self.removed;
        self.emitter.maybe_emit(false, || DeleteProgress {
            current: path.to_path_buf(),
            removed,
        });
    }
}

/// A folder that another program swapped for a link or a file after it was listed cannot be entered (walkdir refuses
/// to read it); the entry under its name is removed instead, never what a link points to.
fn swapped_for_file(e: &walkdir::Error) -> Option<std::io::Result<PathBuf>> {
    let path = e.path()?;
    let meta = std::fs::symlink_metadata(path).ok()?;
    (!meta.is_dir()).then(|| std::fs::remove_file(path).map(|()| path.to_path_buf()))
}
