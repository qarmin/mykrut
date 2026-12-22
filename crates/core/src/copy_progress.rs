//! Copy/move with byte-level progress reporting and cancellation.
//!
//! API: caller passes a `CancelFlag` (cheap to clone, can be stored in UI state)
//! and a closure that receives `Progress` snapshots. The closure runs on the
//! worker thread - usually it just pushes to a channel that the UI drains.
//!
//! For large operations a pre-scan computes total bytes + file count so the UI
//! can display a real percentage. The pre-scan itself respects the cancel flag.

use std::{
    borrow::Cow,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use tracing::{debug, info, warn};

mod data;
mod folder;
mod moving;
mod quick_move;
mod run_state;
mod space;
mod sparse;
#[cfg(test)]
mod tests;
pub(crate) mod tree;
mod xattrs;

use run_state::RunState;

use crate::file_ops::FileOpError;

/// Shared cancellation token. Worker checks this between files (and between
/// 64 KiB chunks inside a file).
#[derive(Clone, Default, Debug)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub fn reset(&self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Shared pause token. The worker spins (sleeping) while this is set, so the
/// user can hold a long copy without cancelling it. Cancellation always wins
/// over pause.
#[derive(Clone, Default, Debug)]
pub struct PauseFlag(Arc<AtomicBool>);

impl PauseFlag {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub fn set_paused(&self, paused: bool) {
        self.0.store(paused, Ordering::Release);
    }

    pub fn is_paused(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// How to resolve a destination that already exists. The app maps these to a
/// Replace / Skip / Keep-both dialog; `unique_destination` implements Keep-both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// Remove the existing destination, then write the source in its place.
    Overwrite,
    /// Leave the existing destination untouched; don't copy this source.
    Skip,
    /// Copy alongside under a " (1)"-style unique name.
    KeepBoth,
    /// Copy under this name in the same folder (the Rename field of Nautilus' and Nemo's dialog); a name that is taken
    /// too is asked about again, an invalid one (empty, `.`, `..`, with a `/`) fails this item.
    RenameTo(std::ffi::OsString),
    /// Abort the whole operation.
    Cancel,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub op: Op,
    pub current: PathBuf,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Copy,
    Move,
}

/// A single source path that could not be fully copied/moved.
#[derive(Clone, Debug)]
pub struct CopyError {
    pub path: PathBuf,
    pub message: String,
}

/// Result of a copy/move run. The operation is resilient: an error on one
/// entry is recorded here and the rest of the batch still proceeds, so callers
/// can show a Nemo-style "these items could not be copied" summary instead of
/// failing the whole operation.
#[derive(Clone, Debug, Default)]
pub struct CopyOutcome {
    /// Top-level paths processed without error.
    pub succeeded: u64,
    /// Per-path failures (path + human-readable reason).
    pub errors: Vec<CopyError>,
    /// True if the user cancelled before the batch finished.
    pub cancelled: bool,
    /// Top-level paths skipped on the user's request (conflict → Skip).
    pub skipped: u64,
    /// (source, final destination) for each top-level entry that succeeded.
    /// Final destination reflects conflict resolution (unique name / overwrite),
    /// so callers (e.g. undo) can reverse the operation precisely.
    pub dests: Vec<(PathBuf, PathBuf)>,
}

/// Throttle wrapper - only emits at most ~30 events per second so the channel
/// + UI thread don't drown in updates when copying tons of small files.
pub(crate) struct ProgressEmitter<F> {
    inner: F,
    last_emit: Instant,
    min_gap: Duration,
}

impl<F> ProgressEmitter<F> {
    pub(crate) fn new(inner: F) -> Self {
        Self {
            inner,
            last_emit: long_ago(),
            min_gap: Duration::from_millis(33),
        }
    }

    /// The next event goes out at once, whenever the last one went.
    fn open_gap(&mut self) {
        self.last_emit = long_ago();
    }

    pub(crate) fn maybe_emit<T>(&mut self, force: bool, progress: impl FnOnce() -> T)
    where
        F: FnMut(T),
    {
        let now = Instant::now();
        if force || now.duration_since(self.last_emit) >= self.min_gap {
            (self.inner)(progress());
            self.last_emit = now;
        }
    }
}

fn long_ago() -> Instant {
    Instant::now()
        .checked_sub(Duration::from_secs(1))
        .unwrap_or_else(Instant::now)
}

/// What an entry (from its `lstat`) adds to the totals as one item, the bytes it copies: the copy counts every regular
/// file and symlink as done (a link with no bytes) and refuses special files, so the totals count the same.
fn counted_len(is_file: bool, is_symlink: bool, len: u64) -> Option<u64> {
    if is_file {
        Some(len)
    } else if is_symlink {
        Some(0)
    } else {
        None
    }
}

/// Pre-scan: walk every source path recursively to compute totals.
/// Returns (`files_total`, `bytes_total`). Respects `cancel`.
///
/// Unreadable entries (permission denied, races, etc.) are skipped and logged
/// rather than aborting the scan - the totals are only used to drive the
/// progress bar, and the copy phase reports per-item failures itself. A single
/// unreadable sub-directory must not turn the whole copy into a no-op.
pub fn prescan(srcs: &[PathBuf], cancel: &CancelFlag) -> (u64, u64) {
    prescan_counting(srcs, cancel, |_, _, _| {})
}

/// [`prescan`] that tells `counted(path, files, bytes)` the totals so far after every file it counts, so a walk of a
/// huge tree on a cold cache shows that it is working.
fn prescan_counting(srcs: &[PathBuf], cancel: &CancelFlag, mut counted: impl FnMut(&Path, u64, u64)) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    for src in srcs {
        if cancel.is_cancelled() {
            return (files, bytes);
        }
        let meta = match std::fs::symlink_metadata(src) {
            Ok(m) => m,
            Err(err) => {
                warn!(path = %src.display(), ?err, "prescan: skipping unreadable source");
                continue;
            }
        };
        let ft = meta.file_type();
        if ft.is_dir() && !ft.is_symlink() {
            for entry in walkdir::WalkDir::new(src).follow_links(false) {
                if cancel.is_cancelled() {
                    return (files, bytes);
                }
                let entry = match entry {
                    Ok(e) => e,
                    Err(err) => {
                        debug!(?err, "prescan: skipping unreadable entry");
                        continue;
                    }
                };
                match entry.metadata() {
                    Ok(m) => {
                        if let Some(len) = counted_len(m.is_file(), m.is_symlink(), m.len()) {
                            files += 1;
                            bytes += len;
                            counted(entry.path(), files, bytes);
                        }
                    }
                    Err(err) => debug!(?err, "prescan: metadata read failed"),
                }
            }
        } else if let Some(len) = counted_len(meta.is_file(), meta.is_symlink(), meta.len()) {
            files += 1;
            bytes += len;
            counted(src, files, bytes);
        }
    }
    (files, bytes)
}

/// A folder copied into itself or one of its subfolders would recurse until the path is too long (or the stack
/// overflows); a move there cannot work either.
fn refuse_into_itself(src: &Path, dest_dir: &Path) -> Result<(), FileOpError> {
    let is_real_dir = std::fs::symlink_metadata(src).is_ok_and(|m| m.file_type().is_dir());
    if !is_real_dir {
        return Ok(());
    }
    match (std::fs::canonicalize(src), std::fs::canonicalize(dest_dir)) {
        (Ok(src), Ok(dest)) if dest.starts_with(&src) => Err(FileOpError::IntoItself(src)),
        _ => Ok(()),
    }
}

/// Copy or move multiple paths into `dest_dir` with progress + cancellation.
///
/// On name collisions, picks a unique name via `unique_destination` (the
/// historic "keep both" behaviour). For interactive Replace/Skip/Keep-both
/// resolution use [`run_with`].
///
/// On EXDEV (cross-FS) during move, falls back to copy+remove for that path.
///
/// Resilient: a failure on one entry is recorded in the returned
/// [`CopyOutcome`] and the rest of the batch still proceeds.
pub fn run<F>(srcs: &[PathBuf], dest_dir: &Path, op: Op, cancel: &CancelFlag, on_progress: F) -> CopyOutcome
where
    F: FnMut(Progress),
{
    run_with(
        srcs,
        dest_dir,
        op,
        cancel,
        &PauseFlag::new(),
        |_| Conflict::KeepBoth,
        on_progress,
    )
}

/// Like [`run`] but with pause support and an interactive conflict `resolver`.
///
/// `resolver(existing_dest)` is called whenever a destination already exists and
/// isn't a directory-into-directory merge (those merge silently). It runs on the
/// worker thread and may block (e.g. waiting on a dialog). Returning
/// [`Conflict::Cancel`] aborts the whole batch.
pub fn run_with<F, R>(
    srcs: &[PathBuf],
    dest_dir: &Path,
    op: Op,
    cancel: &CancelFlag,
    pause: &PauseFlag,
    resolver: R,
    on_progress: F,
) -> CopyOutcome
where
    F: FnMut(Progress),
    R: FnMut(&Path) -> Conflict,
{
    run_items(
        srcs,
        dest_dir,
        |src| src.file_name().map(|name| dest_dir.join(name)),
        op,
        cancel,
        pause,
        resolver,
        on_progress,
    )
}

/// Like [`run_with`] for one source going to exactly `dest`, under a name of its own (a trashed item going back
/// under its original name).
pub fn run_to<F, R>(
    src: &Path,
    dest: &Path,
    op: Op,
    cancel: &CancelFlag,
    pause: &PauseFlag,
    resolver: R,
    on_progress: F,
) -> CopyOutcome
where
    F: FnMut(Progress),
    R: FnMut(&Path) -> Conflict,
{
    let dest_dir = dest.parent().unwrap_or(dest);
    run_items(
        &[src.to_path_buf()],
        dest_dir,
        |_| Some(dest.to_path_buf()),
        op,
        cancel,
        pause,
        resolver,
        on_progress,
    )
}

#[expect(clippy::too_many_arguments, reason = "the shared body of run_with and run_to")]
fn run_items<F, R>(
    srcs: &[PathBuf],
    dest_dir: &Path,
    dest_of: impl Fn(&Path) -> Option<PathBuf>,
    op: Op,
    cancel: &CancelFlag,
    pause: &PauseFlag,
    resolver: R,
    on_progress: F,
) -> CopyOutcome
where
    F: FnMut(Progress),
    R: FnMut(&Path) -> Conflict,
{
    let quick = match op {
        Op::Move => quick_move::rename_free(srcs, dest_dir, &dest_of, cancel),
        Op::Copy => vec![None; srcs.len()],
    };
    let renamed = quick.iter().filter(|q| q.is_some()).count() as u64;
    let rest: Cow<'_, [PathBuf]> = if renamed == 0 {
        Cow::Borrowed(srcs)
    } else {
        srcs.iter()
            .zip(&quick)
            .filter(|(_, q)| q.is_none())
            .map(|(s, _)| s.clone())
            .collect()
    };
    let mut emitter = ProgressEmitter::new(on_progress);
    // while counting, nothing is done yet and the totals grow: the UI shows the walk instead of a frozen 0 of 0
    let (files_total, bytes_total) = prescan_counting(&rest, cancel, |path, files, bytes| {
        emitter.maybe_emit(false, || Progress {
            op,
            current: path.to_path_buf(),
            files_done: renamed,
            files_total: files + renamed,
            bytes_done: 0,
            bytes_total: bytes,
        });
    });
    info!(
        files_total,
        bytes_total,
        op = ?op,
        dest = %dest_dir.display(),
        "copy/move begin"
    );

    if let Some((needed, free)) = space::shortfall(&rest, dest_dir, op, bytes_total, cancel) {
        warn!(needed, free, dest = %dest_dir.display(), "not enough space");
        return CopyOutcome {
            succeeded: 0,
            errors: vec![CopyError {
                path: dest_dir.to_path_buf(),
                message: format!(
                    "not enough free space: {} needed, {} free",
                    space::human(needed),
                    space::human(free)
                ),
            }],
            cancelled: false,
            skipped: 0,
            dests: Vec::new(),
        };
    }

    // the first event with the final totals is not held back by the last one of the count
    emitter.open_gap();
    let mut state = RunState {
        op,
        cancel: cancel.clone(),
        pause: pause.clone(),
        resolver,
        // a renamed folder counts as one item: walking it to count its files is what the rename spared
        files_total: files_total + renamed,
        bytes_total,
        files_done: renamed,
        bytes_done: 0,
        errors: Vec::new(),
        skipped: 0,
        hard_links: tree::HardLinks::default(),
        max_file_len: space::max_file_len(dest_dir),
    };

    let mut count = 0u64;
    let mut cancelled = false;
    let mut dests: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (src, quick) in srcs.iter().zip(quick) {
        if let Some(dest) = quick {
            count += 1;
            dests.push((src.clone(), dest));
            continue;
        }
        if cancel.is_cancelled() {
            warn!("cancelled");
            cancelled = true;
            break;
        }
        // copy_entry/move_entry resolve any collision via the resolver (default = keep-both → unique name).
        let Some(dest) = dest_of(src) else {
            continue;
        };

        let res = match refuse_into_itself(src, dest_dir) {
            Err(err) => Err(err),
            Ok(()) => match op {
                Op::Copy => state.copy_entry(src, &dest, &mut emitter),
                Op::Move => state.move_entry(src, &dest, &mut emitter),
            },
        };

        match res {
            Ok(Some(final_dest)) => {
                count += 1;
                dests.push((src.clone(), final_dest));
            }
            // Skipped on the user's request (conflict → Skip) - not an error.
            Ok(None) => {}
            Err(err) => {
                warn!(path = %src.display(), ?err, "skip");
                state.errors.push(CopyError {
                    path: src.clone(),
                    message: err.to_string(),
                });
            }
        }
    }

    if cancel.is_cancelled() {
        cancelled = true;
    }
    // Files that changed size between the prescan and their copy, skipped ones and failed ones leave the prescan
    // total off; a finished run ends at its end.
    let bytes_total = if cancelled { state.bytes_total } else { state.bytes_done };
    emitter.maybe_emit(true, || Progress {
        op,
        current: PathBuf::new(),
        files_done: state.files_done,
        files_total: state.files_total,
        bytes_done: state.bytes_done,
        bytes_total,
    });
    let errors = std::mem::take(&mut state.errors);
    let skipped = state.skipped;
    info!(count, errors = errors.len(), cancelled, skipped, "copy/move done");
    CopyOutcome {
        succeeded: count,
        errors,
        cancelled,
        skipped,
        dests,
    }
}
