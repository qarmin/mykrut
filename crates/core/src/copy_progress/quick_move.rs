//! A move within one file system is a rename; trying that first spares the prescan of the moved trees (a folder of a
//! million files moves at once instead of after walking it) and the free space check.

use std::path::{Path, PathBuf};

use tracing::debug;

use super::{CancelFlag, refuse_into_itself, run_state::rename};

/// Renames every source whose destination name is free, as `move_entry` would without a conflict. Returns the
/// destination of each source renamed, in the order of `srcs`; `None` (a taken name, another file system, an error)
/// is left to the full path, which reports it.
pub(super) fn rename_free(
    srcs: &[PathBuf],
    dest_dir: &Path,
    dest_of: &impl Fn(&Path) -> Option<PathBuf>,
    cancel: &CancelFlag,
) -> Vec<Option<PathBuf>> {
    srcs.iter()
        .map(|src| {
            if cancel.is_cancelled() {
                return None;
            }
            let dest = dest_of(src)?;
            refuse_into_itself(src, dest_dir).ok()?;
            match rename(src, &dest, false) {
                Ok(()) => Some(dest),
                Err(err) => {
                    debug!(src = %src.display(), %err, "not renamed at once");
                    None
                }
            }
        })
        .collect()
}
