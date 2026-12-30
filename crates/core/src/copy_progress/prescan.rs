//! What a copy or move will do, counted before it starts: the items and bytes for the progress, and the bytes it
//! really writes for the free space check.

use std::{
    fs::Metadata,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use tracing::{debug, warn};

use super::CancelFlag;

/// `st_blocks` counts 512-byte units whatever the file system's block size.
const BLOCK_UNIT: u64 = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Totals {
    pub files: u64,
    /// The length of every file: what the progress counts, holes included.
    pub bytes: u64,
    /// What the copy writes where holes stay holes: a sparse file only its allocated data.
    pub data: u64,
}

/// What an entry (from its `lstat`) adds to the totals as one item, the bytes it copies: the copy counts every regular
/// file and symlink as done (a link with no bytes) and refuses special files, so the totals count the same.
pub(super) fn counted_len(is_file: bool, is_symlink: bool, len: u64) -> Option<u64> {
    if is_file {
        Some(len)
    } else if is_symlink {
        Some(0)
    } else {
        None
    }
}

/// An entry as the totals see it, from `std` or `walkdir` metadata.
#[derive(Clone, Copy)]
struct Seen {
    is_file: bool,
    is_symlink: bool,
    len: u64,
    blocks: u64,
}

impl Seen {
    fn of(meta: &Metadata) -> Self {
        Self {
            is_file: meta.is_file(),
            is_symlink: meta.is_symlink(),
            len: meta.len(),
            blocks: meta.blocks(),
        }
    }

    fn of_walked(meta: &walkdir::Metadata) -> Self {
        use walkdir::os::unix::MetadataExt as _;
        Self {
            is_file: meta.is_file(),
            is_symlink: meta.is_symlink(),
            len: meta.len(),
            blocks: meta.blocks(),
        }
    }

    /// The bytes a file takes on its disk when that is less than its length: a sparse file (a VM image of 100 GB
    /// with 2 GB of data), which the copy writes with its holes kept.
    fn allocated_len(self) -> u64 {
        if self.is_file {
            self.len.min(self.blocks.saturating_mul(BLOCK_UNIT))
        } else {
            0
        }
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
    let totals = prescan_counting(srcs, cancel, |_, _, _| {});
    (totals.files, totals.bytes)
}

/// [`prescan`] that tells `counted(path, files, bytes)` the totals so far after every file it counts, so a walk of a
/// huge tree on a cold cache shows that it is working.
pub(super) fn prescan_counting(
    srcs: &[PathBuf],
    cancel: &CancelFlag,
    mut counted: impl FnMut(&Path, u64, u64),
) -> Totals {
    let mut totals = Totals::default();
    let mut count = |path: &Path, seen: Seen, totals: &mut Totals| {
        if let Some(len) = counted_len(seen.is_file, seen.is_symlink, seen.len) {
            totals.files += 1;
            totals.bytes += len;
            totals.data += seen.allocated_len();
            counted(path, totals.files, totals.bytes);
        }
    };
    for src in srcs {
        if cancel.is_cancelled() {
            return totals;
        }
        let meta = match std::fs::symlink_metadata(src) {
            Ok(m) => m,
            Err(err) => {
                warn!(path = %src.display(), ?err, "prescan: skipping unreadable source");
                continue;
            }
        };
        let ft = meta.file_type();
        if !ft.is_dir() || ft.is_symlink() {
            count(src, Seen::of(&meta), &mut totals);
            continue;
        }
        for entry in walkdir::WalkDir::new(src).follow_links(false) {
            if cancel.is_cancelled() {
                return totals;
            }
            let entry = match entry {
                Ok(e) => e,
                Err(err) => {
                    debug!(?err, "prescan: skipping unreadable entry");
                    continue;
                }
            };
            match entry.metadata() {
                Ok(m) => count(entry.path(), Seen::of_walked(&m), &mut totals),
                Err(err) => debug!(?err, "prescan: metadata read failed"),
            }
        }
    }
    totals
}
