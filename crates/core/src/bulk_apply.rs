//! Carrying out a bulk rename: every file goes to a temporary name first, so names can be exchanged inside the batch
//! (`a` to `b` and `b` to `a`), and a failure halfway gives every file its old name back instead of leaving some under
//! hidden temporary names.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use thiserror::Error;
use tracing::warn;

#[derive(Debug, Error)]
pub enum BulkApplyError {
    #[error("rename {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{} appeared while renaming", .0.display())]
    Exists(PathBuf),
}

/// The runs of pairs that lie equally deep. A folder and an item inside it cannot be renamed at once, as one name is
/// part of the path of the other: the item comes first in `pairs`, or last when names are given back.
pub fn levels(pairs: &[(PathBuf, PathBuf)]) -> impl DoubleEndedIterator<Item = &[(PathBuf, PathBuf)]> {
    pairs.chunk_by(|(a, _), (b, _)| depth(a) == depth(b))
}

pub fn depth(path: &Path) -> usize {
    path.components().count()
}

/// Renames every `(from, to)` pair, one of the [`levels`] after the other. On an error the files already moved get
/// their original names back (as far as the file system lets them) and the first error is returned.
pub fn apply(pairs: &[(PathBuf, PathBuf)]) -> Result<(), BulkApplyError> {
    for (done, level) in levels(pairs).enumerate() {
        if let Err(err) = apply_level(level) {
            for level in levels(pairs).take(done).collect::<Vec<_>>().into_iter().rev() {
                let back: Vec<_> = level.iter().map(|(from, to)| (to.clone(), from.clone())).collect();
                if let Err(err) = apply_level(&back) {
                    warn!(?err, "bulk rename rollback");
                }
            }
            return Err(err);
        }
    }
    Ok(())
}

fn apply_level(pairs: &[(PathBuf, PathBuf)]) -> Result<(), BulkApplyError> {
    let mut staged: Vec<(&Path, PathBuf, &Path)> = Vec::with_capacity(pairs.len());
    for (from, to) in pairs {
        let temp = temp_beside(from);
        if let Err(source) = crate::rename_no_replace(from, &temp) {
            restore(&staged, 0);
            return Err(BulkApplyError::Io {
                path: from.clone(),
                source,
            });
        }
        staged.push((from, temp, to));
    }
    for (done, (_, temp, to)) in staged.iter().enumerate() {
        // a source of this batch was moved away above, so anything at `to` now came from outside
        let failure = crate::rename_no_replace(temp, to).err().map(|source| {
            if source.kind() == std::io::ErrorKind::AlreadyExists {
                BulkApplyError::Exists(to.to_path_buf())
            } else {
                BulkApplyError::Io {
                    path: to.to_path_buf(),
                    source,
                }
            }
        });
        if let Some(err) = failure {
            restore(&staged, done);
            return Err(err);
        }
    }
    Ok(())
}

/// Puts the first `committed` files back from their new names to their temporary ones, then every temporary name back
/// to the original.
fn restore(staged: &[(&Path, PathBuf, &Path)], committed: usize) {
    for (_, temp, to) in staged.iter().take(committed).rev() {
        if let Err(err) = crate::rename_no_replace(to, temp) {
            warn!(?err, to = %to.display(), "bulk rename rollback");
        }
    }
    for (from, temp, _) in staged.iter().rev() {
        if let Err(err) = crate::rename_no_replace(temp, from) {
            warn!(?err, from = %from.display(), "bulk rename rollback");
        }
    }
}

/// A name in the same folder that nothing uses: unique per process and call, checked against the folder.
fn temp_beside(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let candidate = path.with_file_name(format!(".mykrut-rename-{}-{n}", std::process::id()));
        if std::fs::symlink_metadata(&candidate).is_err() {
            return candidate;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn names_are_exchanged_inside_the_batch() {
        let dir = crate::test_support::scratch_dir("bulk");
        fs::write(dir.join("a"), b"A").unwrap();
        fs::write(dir.join("b"), b"B").unwrap();
        apply(&[(dir.join("a"), dir.join("b")), (dir.join("b"), dir.join("a"))]).unwrap();
        assert_eq!(fs::read(dir.join("a")).unwrap(), b"B");
        assert_eq!(fs::read(dir.join("b")).unwrap(), b"A");
        assert_eq!(names(&dir), ["a", "b"]);
    }

    #[test]
    fn a_failure_halfway_gives_every_file_its_old_name_back() {
        let dir = crate::test_support::scratch_dir("bulk-fail");
        fs::write(dir.join("one"), b"1").unwrap();
        fs::write(dir.join("two"), b"2").unwrap();
        fs::create_dir(dir.join("ro")).unwrap();
        // the second target lies in a folder nobody may write to, so it fails after the first one was renamed
        let pairs = [
            (dir.join("one"), dir.join("uno")),
            (dir.join("two"), dir.join("ro/dos")),
        ];
        fs::set_permissions(dir.join("ro"), fs::Permissions::from_mode(0o555)).unwrap();
        let writable_anyway = fs::write(dir.join("ro/probe"), b"").is_ok();
        let result = apply(&pairs);
        fs::set_permissions(dir.join("ro"), fs::Permissions::from_mode(0o755)).unwrap();
        if writable_anyway {
            return;
        }
        assert!(matches!(result, Err(BulkApplyError::Io { .. })), "{result:?}");
        assert_eq!(names(&dir), ["one", "ro", "two"]);
        assert_eq!(fs::read(dir.join("one")).unwrap(), b"1");
    }

    #[test]
    fn an_item_gets_its_old_name_back_when_the_folder_around_it_cannot_be_renamed() {
        let dir = crate::test_support::scratch_dir("bulk-nested");
        fs::create_dir_all(dir.join("box")).unwrap();
        fs::write(dir.join("box/one"), b"1").unwrap();
        fs::write(dir.join("taken"), b"keep").unwrap();
        let inner = (dir.join("box/one"), dir.join("box/uno"));
        let outer = |to: &str| (dir.join("box"), dir.join(to));
        let result = apply(&[inner.clone(), outer("taken")]);
        assert!(matches!(result, Err(BulkApplyError::Exists(_))), "{result:?}");
        assert_eq!(names(&dir.join("box")), ["one"]);
        apply(&[inner, outer("crate")]).unwrap();
        assert_eq!(names(&dir.join("crate")), ["uno"]);
    }

    #[test]
    fn a_target_that_appears_from_outside_is_not_overwritten() {
        let dir = crate::test_support::scratch_dir("bulk-exists");
        fs::write(dir.join("one"), b"1").unwrap();
        fs::write(dir.join("taken"), b"keep").unwrap();
        let result = apply(&[(dir.join("one"), dir.join("taken"))]);
        assert!(matches!(result, Err(BulkApplyError::Exists(_))), "{result:?}");
        assert_eq!(fs::read(dir.join("taken")).unwrap(), b"keep");
        assert_eq!(names(&dir), ["one", "taken"]);
    }
}
