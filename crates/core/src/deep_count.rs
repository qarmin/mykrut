//! Size and item counts of a folder tree for the properties dialog.

use std::{
    collections::HashSet,
    os::unix::fs::MetadataExt,
    path::Path,
    time::{Duration, Instant},
};

use tracing::debug;

use crate::copy_progress::CancelFlag;

const EMIT_EVERY: Duration = Duration::from_millis(120);

/// Running totals streamed from [`deep_count`] while it walks a tree.
#[derive(Clone, Copy, Debug, Default)]
pub struct DeepCountStats {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    /// Folders that could not be listed and entries whose metadata could not be read (Nautilus says "some contents
    /// unreadable"); the totals leave out what is below them.
    pub unreadable: u64,
}

/// Recursive size and file/folder count of a directory, with cancellation and live progress, like Nautilus counts:
///
/// - Symlinks are not followed.
/// - Folders on another file system than `root` (mounts, `/proc` and `/sys` below `/`) are counted but not entered:
///   pseudo file systems report bogus sizes (`/proc/kcore` is about 128 TB) and a mounted disk is not part of the folder.
/// - A file with several hard links in the tree is counted once, files and bytes.
/// - Walks in parallel using jwalk (which sits on top of rayon); entries that cannot be read are logged, skipped and
///   counted in `unreadable`.
/// - `progress` is invoked at most every 120 ms with the running totals.
///
/// The root directory itself is not counted as a folder; only its descendants.
pub fn deep_count(root: &Path, cancel: &CancelFlag, progress: impl Fn(DeepCountStats) + Send + Sync) -> DeepCountStats {
    let mut stats = DeepCountStats::default();
    let mut last_emit = Instant::now();
    let mut linked: HashSet<(u64, u64)> = HashSet::new();
    let root_dev = std::fs::symlink_metadata(root).map(|m| m.dev()).ok();

    let walk = jwalk::WalkDir::new(root)
        .follow_links(false)
        .skip_hidden(false)
        .process_read_dir(move |_, _, (), children| {
            let Some(root_dev) = root_dev else { return };
            for child in children.iter_mut().flatten() {
                if child.file_type.is_dir() && child.metadata().is_ok_and(|m| m.dev() != root_dev) {
                    child.read_children = None;
                }
            }
        });

    for entry in walk {
        if cancel.is_cancelled() {
            break;
        }
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                stats.unreadable += 1;
                debug!(?err, "deep-count skipped entry");
                continue;
            }
        };
        if entry.depth() == 0 {
            continue;
        }
        let ft = entry.file_type();
        if ft.is_dir() {
            stats.folders += 1;
            if entry
                .read_children
                .as_ref()
                .is_some_and(|children| children.error().is_some())
            {
                stats.unreadable += 1;
            }
        } else if ft.is_file() {
            match entry.metadata() {
                Ok(m) if m.nlink() > 1 && !linked.insert((m.dev(), m.ino())) => {}
                Ok(m) => {
                    stats.files += 1;
                    stats.bytes += m.len();
                }
                Err(err) => {
                    stats.files += 1;
                    stats.unreadable += 1;
                    debug!(?err, path = %entry.path().display(), "metadata read failed");
                }
            }
        }
        if last_emit.elapsed() >= EMIT_EVERY {
            progress(stats);
            last_emit = Instant::now();
        }
    }
    stats
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn counts_files_folders_and_bytes_and_a_hard_linked_file_once() {
        let dir = crate::test_support::scratch_dir("deep");
        fs::create_dir_all(dir.join("a/b")).unwrap();
        fs::write(dir.join("a/one.bin"), [0_u8; 100]).unwrap();
        fs::write(dir.join("a/b/two.bin"), [0_u8; 50]).unwrap();
        fs::hard_link(dir.join("a/one.bin"), dir.join("a/b/again.bin")).unwrap();
        std::os::unix::fs::symlink(dir.join("a"), dir.join("link")).unwrap();
        let stats = deep_count(&dir, &CancelFlag::new(), |_| {});
        assert_eq!(
            (stats.files, stats.folders, stats.bytes, stats.unreadable),
            (2, 2, 150, 0)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_that_cannot_be_listed_is_counted_and_reported_unreadable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::test_support::scratch_dir("deep-locked");
        fs::create_dir_all(dir.join("locked/inner")).unwrap();
        fs::write(dir.join("locked/inner/hidden.bin"), [0_u8; 10]).unwrap();
        fs::write(dir.join("open.bin"), [0_u8; 7]).unwrap();
        fs::set_permissions(dir.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
        let listable = fs::read_dir(dir.join("locked")).is_ok();
        let stats = deep_count(&dir, &CancelFlag::new(), |_| {});
        fs::set_permissions(dir.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_dir_all(&dir);
        if listable {
            return; // root reads any folder
        }
        assert_eq!((stats.files, stats.folders, stats.bytes), (1, 1, 7), "{stats:?}");
        assert_eq!(stats.unreadable, 1, "{stats:?}");
    }
}
