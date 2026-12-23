//! Helpers for browsing & restoring the XDG Trash without re-implementing it.
//!
//! For listing we just call `LocalFs::list` on `$XDG_DATA_HOME/Trash/files`
//! (the on-disk content is exactly what should be shown). The added value here
//! is detecting "this file is in the trash" + restoring it to its original
//! location via the matching `.trashinfo` sidecar.

use std::{
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use thiserror::Error;
use tracing::{info, warn};

use crate::{
    copy_progress::CopyError,
    trash_cans::{self, TrashCan},
};

#[derive(Debug, Error)]
pub enum TrashError {
    #[error("no XDG data dir")]
    NoDataDir,
    #[error("no file name")]
    NoFileName,
    #[error("read {}: {source}", path.display())]
    ReadInfo {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("no Path= line in {}", .0.display())]
    NoPathLine(PathBuf),
    #[error("list trash: {0}")]
    List(#[source] trash::Error),
    #[error("not found in trash: {}", .0.display())]
    NotInTrash(PathBuf),
    #[error("original parent gone: {}", .0.display())]
    ParentGone(PathBuf),
    #[error("destination exists: {}", .0.display())]
    DestinationExists(PathBuf),
    #[error("rename {} to {}: {source}", from.display(), to.display())]
    Rename {
        from: PathBuf,
        to: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("move {} back to {} (another file system): {}: {}", from.display(), to.display(), error.path.display(), error.message())]
    MoveBack {
        from: PathBuf,
        to: PathBuf,
        error: CopyError,
    },
}

pub type Result<T> = std::result::Result<T, TrashError>;

pub fn trash_root() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("Trash"))
}

pub fn trash_files_dir() -> Option<PathBuf> {
    Some(trash_root()?.join("files"))
}

pub fn trash_info_dir() -> Option<PathBuf> {
    Some(trash_root()?.join("info"))
}

/// The `files/` folders of every trash can of this user (home first, then those of mounted volumes).
pub fn trash_files_dirs() -> Vec<PathBuf> {
    trash_cans::all().iter().map(TrashCan::files).collect()
}

/// Whether `p` is inside a trash can, the home one or one of a volume.
pub fn is_in_trash(p: &Path) -> bool {
    p.ancestors().any(|a| TrashCan::of_item(a).is_some())
}

/// The sidecar of a top-level trashed item and the can it belongs to.
fn info_of(trashed: &Path) -> Result<(TrashCan, PathBuf)> {
    let name = trashed.file_name().ok_or(TrashError::NoFileName)?;
    let can = TrashCan::of_item(trashed).ok_or_else(|| TrashError::NotInTrash(trashed.to_path_buf()))?;
    let info = can.info().join(info_name(name));
    Ok((can, info))
}

/// Parse the `.trashinfo` sidecar that XDG Trash spec writes next to every
/// deleted item. Returns the original path on success.
pub fn original_path_for(trashed: &Path) -> Result<PathBuf> {
    let (can, info_path) = info_of(trashed)?;

    let text = std::fs::read_to_string(&info_path).map_err(|source| TrashError::ReadInfo {
        path: info_path.clone(),
        source,
    })?;

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Path=") {
            // Spec says URL-encoded. Most desktop apps just escape '%'.
            return Ok(can.resolve(url_decode(rest)));
        }
    }
    Err(TrashError::NoPathLine(info_path))
}

/// The `DeletionDate=` of the `.trashinfo` sidecar of a trashed item (written in local time).
pub fn deletion_time(trashed: &Path) -> Option<SystemTime> {
    let text = std::fs::read_to_string(info_of(trashed).ok()?.1).ok()?;
    let stamp = text.lines().find_map(|l| l.strip_prefix("DeletionDate="))?;
    parse_local_timestamp(stamp.trim())
}

/// Replaces the modification time of top-level trashed entries with the time they were deleted.
/// Runs on every folder listing, so the can is looked up once per parent folder, not per entry.
pub fn apply_deletion_times(entries: &mut [crate::FileEntry]) {
    let mut last: Option<(Vec<u8>, bool)> = None;
    for entry in entries {
        let bytes = entry.path.as_os_str().as_bytes();
        let parent = bytes
            .iter()
            .rposition(|&b| b == b'/')
            .map_or(&[][..], |slash| bytes.get(..slash).unwrap_or_default());
        let in_can = match &last {
            Some((p, in_can)) if p.as_slice() == parent => *in_can,
            _ => {
                let in_can = TrashCan::of_item(&entry.path).is_some();
                last = Some((parent.to_vec(), in_can));
                in_can
            }
        };
        if in_can && let Some(time) = deletion_time(&entry.path) {
            entry.mtime = time;
        }
    }
}

/// `<name>.trashinfo`, kept byte for byte for names that are not UTF-8.
fn info_name(name: &std::ffi::OsStr) -> std::ffi::OsString {
    let mut bytes = name.as_bytes().to_vec();
    bytes.extend_from_slice(b".trashinfo");
    std::ffi::OsString::from_vec(bytes)
}

fn parse_local_timestamp(stamp: &str) -> Option<SystemTime> {
    let (date, time) = stamp.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i32>().ok());
    let mut t = time.split(':').map(|p| p.parse::<i32>().ok());
    // SAFETY: `libc::tm` is plain old data, all-zero is a valid value.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = d.next()?? - 1900;
    tm.tm_mon = d.next()?? - 1;
    tm.tm_mday = d.next()??;
    tm.tm_hour = t.next()??;
    tm.tm_min = t.next()??;
    tm.tm_sec = t.next().flatten().unwrap_or(0);
    tm.tm_isdst = -1;
    // SAFETY: `tm` is a valid, initialised struct that mktime may normalise in place.
    let secs = unsafe { libc::mktime(&raw mut tm) };
    u64::try_from(secs)
        .ok()
        .map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s))
}

#[expect(
    clippy::indexing_slicing,
    reason = "every access is bounds-checked: `bytes[i]` by the `while i < len` guard, \
              `bytes[i + 1]`/`bytes[i + 2]` by the `i + 2 < len` check"
)]
/// Decodes to raw bytes: a file name need not be UTF-8, and a lossy conversion would restore to another path.
fn url_decode(s: &str) -> PathBuf {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = hex(bytes[i + 1]);
            let lo = hex(bytes[i + 2]);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    PathBuf::from(std::ffi::OsString::from_vec(out))
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Permanently delete every item currently in the trash. Returns how many
/// top-level items were purged. Uses the `trash` crate's freedesktop-aware
/// listing so it covers per-volume trash cans, not just the home one.
///
/// Purges one item at a time: a bad entry (a stale `.trashinfo` sidecar whose file is already gone, a file that
/// cannot be removed) is logged and skipped so the rest of the trash still gets emptied.
pub fn empty_trash() -> Result<usize> {
    let items = trash::os_limited::list().map_err(TrashError::List)?;
    let mut count = 0;
    for item in items {
        match purge(Path::new(&item.id)) {
            Ok(()) => count += 1,
            Err(e) => warn!(name = %item.name.to_string_lossy(), ?e, "could not purge trash item, skipping"),
        }
    }
    info!(count, "emptied trash");
    Ok(count)
}

/// Removes a trashed item and then its `.trashinfo`. The `trash` crate's `purge_all` stops inside a read-only
/// folder (a trashed Go module cache), so folders go through the removal that makes the user's folders writable.
fn purge(info_file: &Path) -> std::io::Result<()> {
    let (Some(can), Some(stem)) = (info_file.parent().and_then(Path::parent), info_file.file_stem()) else {
        return Err(std::io::Error::other("trash info file outside a trash can"));
    };
    let file = can.join("files").join(stem);
    match std::fs::symlink_metadata(&file) {
        Ok(meta) if meta.is_dir() => crate::copy_progress::tree::remove_tree_forcing_own_folders(&file)?,
        Ok(_) => std::fs::remove_file(&file)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    std::fs::remove_file(info_file)
}

/// Restore the most-recently-trashed item whose original location was `orig`.
/// Used to undo a "move to trash": we only know the original path, so we scan
/// the trash for a match. Picks the newest if several share the path.
pub fn restore_by_original(orig: &Path) -> Result<()> {
    let items = trash::os_limited::list().map_err(TrashError::List)?;
    // The trash crate records the folder with symlinks resolved, while the caller knows the path it browsed.
    let resolved = orig
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        .zip(orig.file_name())
        .map(|(parent, name)| parent.join(name));
    let mut matches: Vec<trash::TrashItem> = items
        .into_iter()
        .filter(|it| {
            let original = it.original_path();
            original == orig || resolved.as_deref() == Some(original.as_path())
        })
        .collect();
    if matches.is_empty() {
        return Err(TrashError::NotInTrash(orig.to_path_buf()));
    }
    // The deletion date has whole seconds; the info file's own time orders items trashed within one second.
    matches.sort_by_cached_key(|it| {
        let written = std::fs::metadata(&it.id).and_then(|meta| meta.modified()).ok();
        (it.time_deleted, written)
    });
    let newest = matches.pop().expect("non-empty checked above");
    // Own restore rather than trash::os_limited::restore_all: that one renames only, so an item the trash crate
    // copied into the home trash from another file system could not come back.
    let trashed = trashed_of_info(Path::new(&newest.id)).ok_or_else(|| TrashError::NotInTrash(orig.to_path_buf()))?;
    if let Some(parent) = orig.parent() {
        std::fs::create_dir_all(parent).map_err(|source| TrashError::Rename {
            from: trashed.clone(),
            to: orig.to_path_buf(),
            source,
        })?;
    }
    restore(&trashed)?;
    info!(orig = %orig.display(), "restored from trash (undo)");
    Ok(())
}

/// `<can>/info/<name>.trashinfo` -> `<can>/files/<name>`.
fn trashed_of_info(info: &Path) -> Option<PathBuf> {
    let name = info.file_name()?.as_bytes().strip_suffix(b".trashinfo")?;
    let can = info.parent()?.parent()?;
    Some(can.join("files").join(std::ffi::OsStr::from_bytes(name)))
}

/// Restore one file from the trash. Reads its `.trashinfo` to discover the
/// original path, renames the trashed file back, deletes the sidecar.
/// If the original parent no longer exists, returns an error and leaves files alone.
pub fn restore(trashed: &Path) -> Result<PathBuf> {
    let orig = original_path_for(trashed)?;
    if let Some(parent) = orig.parent()
        && !parent.exists()
    {
        return Err(TrashError::ParentGone(parent.to_path_buf()));
    }
    // `symlink_metadata` (not `exists`) so a dangling symlink at the original
    // path is still treated as occupied - restoring over it would clobber.
    if std::fs::symlink_metadata(&orig).is_ok() {
        return Err(TrashError::DestinationExists(orig));
    }

    match crate::rename_no_replace(trashed, &orig) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(TrashError::DestinationExists(orig)),
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => move_back_across_file_systems(trashed, &orig)?,
        Err(source) => {
            return Err(TrashError::Rename {
                from: trashed.to_path_buf(),
                to: orig,
                source,
            });
        }
    }

    // Delete the sidecar. If it fails, log but don't fail the restore.
    if let Ok((_, info_path)) = info_of(trashed)
        && let Err(e) = std::fs::remove_file(&info_path)
    {
        warn!(?e, info_path = %info_path.display(), "could not remove trashinfo sidecar");
    }

    info!(trashed = %trashed.display(), restored = %orig.display(), "restore");
    Ok(orig)
}

/// A home trash holds items from other file systems when their volume had no usable trash can.
fn move_back_across_file_systems(trashed: &Path, orig: &Path) -> Result<()> {
    use crate::copy_progress::{CancelFlag, Conflict, Op, PauseFlag, run_to};
    let outcome = run_to(
        trashed,
        orig,
        Op::Move,
        &CancelFlag::new(),
        &PauseFlag::new(),
        |_| Conflict::Skip,
        |_| {},
    );
    if outcome.skipped > 0 {
        return Err(TrashError::DestinationExists(orig.to_path_buf()));
    }
    if let Some(error) = outcome.errors.into_iter().next() {
        return Err(TrashError::MoveBack {
            from: trashed.to_path_buf(),
            to: orig.to_path_buf(),
            error,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletion_timestamps_parse_and_order() {
        let a = parse_local_timestamp("2024-03-05T10:00:00").expect("valid");
        let b = parse_local_timestamp("2024-03-05T10:00:30").expect("valid");
        assert_eq!(b.duration_since(a).expect("later").as_secs(), 30);
        assert!(parse_local_timestamp("garbage").is_none());
    }

    #[test]
    fn url_decode_basic() {
        assert_eq!(url_decode("hello%20world"), Path::new("hello world"));
        assert_eq!(url_decode("plain"), Path::new("plain"));
        assert_eq!(
            url_decode("/home/user/Documents%2Ffile.txt"),
            Path::new("/home/user/Documents/file.txt")
        );
        assert_eq!(url_decode("/tmp/%FF.txt").as_os_str().as_bytes(), b"/tmp/\xFF.txt");
        assert_eq!(
            info_name(std::ffi::OsStr::from_bytes(b"\xFF")).as_bytes(),
            b"\xFF.trashinfo"
        );
    }

    #[test]
    fn url_decode_unknown_escape_left_intact() {
        assert_eq!(url_decode("a%XYb"), Path::new("a%XYb"));
    }
}
