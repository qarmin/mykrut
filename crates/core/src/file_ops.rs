use std::{
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use thiserror::Error;
use tokio::fs;
use tracing::{info, warn};

use crate::copy_progress::human;

/// The longest file name, in bytes, of Linux file systems (ext4, btrfs, xfs, tmpfs).
const NAME_MAX: usize = 255;
/// What stands before the last extension of a compressed `tar`.
const DOUBLE_START: &[u8] = b".tar";

#[derive(Debug, Error)]
pub enum FileOpError {
    #[error("path exists at destination: {0}")]
    DestExists(PathBuf),
    #[error("invalid name (empty, '.', '..', or contains '/' or a NUL byte): {0}")]
    InvalidName(String),
    #[error("the name is longer than the 255 bytes file systems allow: {0}")]
    NameTooLong(String),
    #[error("source path is gone: {0}")]
    SourceGone(PathBuf),
    #[error("a folder cannot be copied or moved into itself: {0}")]
    IntoItself(PathBuf),
    #[error("special file (pipe, socket or device) not copied: {0}")]
    SpecialFile(PathBuf),
    #[error("the target file system does not allow this name (FAT and exFAT refuse \\ : * ? \" < > |): {0}")]
    NameNotAllowed(PathBuf),
    #[error("a mounted file system inside a folder is not moved to another file system (unmount it first): {0}")]
    MountPointInside(PathBuf),
    #[error("the file is too large for the target file system (FAT holds files below 4 GiB): {0}")]
    TooLargeForTarget(PathBuf),
    #[error(
        "the source cannot be removed from its folder (read-only, or another user's in a sticky folder), so it is not moved: {0}"
    )]
    SourceNotRemovable(PathBuf),
    #[error("the destination is full, so the rest was not copied (stopped at {0})")]
    DestinationFull(PathBuf),
    #[error("the folder was removed or moved away during the copy, so the rest of it was not copied: {0}")]
    FolderGone(PathBuf),
    #[error("the folder became read-only during the copy, so the rest of it was not copied: {0}")]
    FolderNotWritable(PathBuf),
    #[error("the file became a link, a pipe or a folder during the copy, so it was not copied: {0}")]
    ChangedDuringCopy(PathBuf),
    #[error("not enough free space: {} needed, {} free", human(*needed), human(*free))]
    NotEnoughSpace { needed: u64, free: u64 },
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("trash: {0}")]
    Trash(#[from] trash::Error),
    #[error("walkdir: {0}")]
    Walk(#[from] walkdir::Error),
}

impl FileOpError {
    /// The system error behind this one, wherever it was wrapped.
    pub fn system(&self) -> Option<&std::io::Error> {
        match self {
            Self::Io(e) | Self::Trash(trash::Error::FileSystem { source: e, .. }) => Some(e),
            Self::Walk(e) => e.io_error(),
            _ => None,
        }
    }
}

/// Move a list of paths to the OS trash.
///
/// `trash` crate handles XDG Trash spec on Linux (separate trash per volume,
/// .trashinfo metadata) and platform equivalents on macOS/Windows.
pub fn move_to_trash<P, I>(paths: I) -> Result<usize, FileOpError>
where
    P: AsRef<Path>,
    I: IntoIterator<Item = P>,
{
    let paths: Vec<PathBuf> = paths.into_iter().map(|p| p.as_ref().to_path_buf()).collect();
    let count = paths.len();
    info!(count, "move_to_trash");
    trash::delete_all(&paths)?;
    Ok(count)
}

/// Moves what it can to the trash; the paths it took and those it did not with the reason.
pub fn trash_each(paths: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<(PathBuf, FileOpError)>) {
    let (mut trashed, mut refused) = (Vec::new(), Vec::new());
    let mut rest = paths;
    while !rest.is_empty() {
        let Err(err) = trash::delete_all(&rest) else {
            trashed.append(&mut rest);
            break;
        };
        // they go one after the other, so the first one still there is the one refused
        let at = rest.iter().position(|p| std::fs::symlink_metadata(p).is_ok());
        let mut after = rest.split_off(at.unwrap_or(rest.len()));
        trashed.append(&mut rest);
        if after.is_empty() {
            break;
        }
        let path = after.remove(0);
        warn!(path = %path.display(), ?err, "not taken by the trash");
        refused.push((path, err.into()));
        rest = after;
    }
    (trashed, refused)
}

/// Whether the folder around `path` lets the user take it out, so a delete can work where the trash did not.
pub fn can_remove(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| crate::copy_progress::removable(path, &meta))
}

/// Delete a list of paths permanently. Dirs are removed recursively, read-only folders of the user's own included.
pub async fn delete_permanently<P, I>(paths: I) -> Result<usize, FileOpError>
where
    P: AsRef<Path>,
    I: IntoIterator<Item = P>,
{
    let mut count = 0;
    for p in paths {
        let p = p.as_ref();
        let meta = match fs::symlink_metadata(p).await {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                warn!(path = %p.display(), "already gone");
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        if meta.file_type().is_dir() {
            let dir = p.to_path_buf();
            tokio::task::spawn_blocking(move || crate::copy_progress::tree::remove_tree_forcing_own_folders(&dir))
                .await
                .map_err(std::io::Error::other)??;
        } else {
            fs::remove_file(p).await?;
        }
        info!(path = %p.display(), "deleted");
        count += 1;
    }
    Ok(count)
}

/// Validate a candidate new file name (no '/', not empty, not "." or "..").
pub fn validate_name(name: &str) -> Result<(), FileOpError> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return Err(FileOpError::InvalidName(name.to_string()));
    }
    if name.len() > NAME_MAX {
        return Err(FileOpError::NameTooLong(name.to_string()));
    }
    Ok(())
}

/// Rename `src` to a new name inside the same directory.
/// Returns the new absolute path.
pub async fn rename_in_place(src: &Path, new_name: &str) -> Result<PathBuf, FileOpError> {
    validate_name(new_name)?;
    let parent = src.parent().ok_or_else(|| FileOpError::SourceGone(src.to_path_buf()))?;
    let dest = parent.join(new_name);
    if dest == src {
        return Ok(dest);
    }
    let case_change = match fs::symlink_metadata(&dest).await {
        Ok(existing) if is_case_change_of_itself(src, &existing, new_name).await => true,
        Ok(_) => return Err(FileOpError::DestExists(dest)),
        Err(_) => false,
    };
    if case_change {
        fs::rename(src, &dest).await?;
    } else {
        let (from, to) = (src.to_path_buf(), dest.clone());
        match tokio::task::spawn_blocking(move || crate::rename_no_replace(&from, &to)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(FileOpError::DestExists(dest)),
            Ok(Err(e)) => return Err(e.into()),
            Err(join) => return Err(std::io::Error::other(join).into()),
        }
    }
    info!(from = %src.display(), to = %dest.display(), "rename");
    Ok(dest)
}

/// On a case-insensitive file system (FAT or exFAT on a USB stick) `report.PDF` finds `report.pdf` itself, which
/// is not a conflict; a hard link under another name is the same file too, but stays one.
async fn is_case_change_of_itself(src: &Path, existing: &std::fs::Metadata, new_name: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(own) = fs::symlink_metadata(src).await else {
        return false;
    };
    let same_name_ignoring_case = src
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_lowercase() == new_name.to_lowercase());
    own.dev() == existing.dev() && own.ino() == existing.ino() && same_name_ignoring_case
}

/// Create a new directory inside `parent`. Picks a unique name if `name` exists
/// (suffix " (1)", " (2)", …). Returns the absolute path of the created dir.
pub async fn create_directory(parent: &Path, name: &str) -> Result<PathBuf, FileOpError> {
    validate_name(name)?;
    let dest = unique_folder_destination(parent, name);
    fs::create_dir(&dest).await?;
    info!(parent = %parent.display(), name = %name, dest = %dest.display(), "mkdir");
    Ok(dest)
}

/// Set the Unix permission bits (low 12 bits: rwx + setuid/setgid/sticky) of a
/// file or directory. Other bits of the mode are preserved.
pub fn set_permissions(path: &Path, mode: u32) -> Result<(), FileOpError> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::symlink_metadata(path)?;
    let mut perms = meta.permissions();
    // Keep the file-type / high bits; replace only the low 12 permission bits.
    let new_mode = (perms.mode() & !0o7777) | (mode & 0o7777);
    perms.set_mode(new_mode);
    std::fs::set_permissions(path, perms)?;
    info!(path = %path.display(), mode = format!("{:o}", mode & 0o7777), "chmod");
    Ok(())
}

/// Produce a unique destination filename inside `dest_dir` for `src_name`.
/// Strategy: `name.ext`, `name (1).ext`, `name (2).ext`, ... Names that are not UTF-8 keep their bytes.
pub fn unique_destination(dest_dir: &Path, src_name: impl AsRef<std::ffi::OsStr>) -> PathBuf {
    first_free(dest_dir, src_name.as_ref(), split_double)
}

/// [`unique_destination`] for a folder, whose name has no extension: `v1.2`, `v1.2 (1)`, ...
pub fn unique_folder_destination(dest_dir: &Path, src_name: impl AsRef<std::ffi::OsStr>) -> PathBuf {
    first_free(dest_dir, src_name.as_ref(), |name| (name, &[]))
}

/// Takes a name apart into its stem and its extension without the dot, which is empty when there is none.
type Split = fn(&[u8]) -> (&[u8], &[u8]);

fn first_free(dest_dir: &Path, src_name: &std::ffi::OsStr, split: Split) -> PathBuf {
    let direct = dest_dir.join(src_name);
    if !path_occupied(&direct) {
        return direct;
    }

    for n in 1..1_000_000 {
        let p = dest_dir.join(std::ffi::OsString::from_vec(numbered_name(
            src_name.as_bytes(),
            n,
            split,
        )));
        if !path_occupied(&p) {
            return p;
        }
    }
    // Pathological fallback - caller will see the dest exists and bail.
    direct
}

/// Is something already at `p`? Uses `symlink_metadata` (not `Path::exists`)
/// so a *dangling* symlink also counts as occupied - otherwise we'd pick its
/// name and a later `File::create`/`rename` would silently write *through* the
/// link to wherever it points (possibly outside `dest_dir`).
fn path_occupied(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// [`split_name`] that keeps `tar.gz` and its like together: `a.tar (1).gz` would no longer open as an archive.
fn split_double(name: &[u8]) -> (&[u8], &[u8]) {
    let (stem, ext) = split_name(name);
    let bare = stem.len().saturating_sub(DOUBLE_START.len());
    match (stem.get(bare..), stem.get(..bare), name.get(bare + 1..)) {
        (Some(start), Some(short), Some(both))
            if !ext.is_empty() && !short.is_empty() && start.eq_ignore_ascii_case(DOUBLE_START) =>
        {
            (short, both)
        }
        _ => (stem, ext),
    }
}

/// `stem (n).ext`, the stem shortened so the name stays within `NAME_MAX` bytes (a long name would otherwise fail
/// with ENAMETOOLONG); a cut never splits a UTF-8 sequence. An extension too long to keep counts as part of the stem.
fn numbered_name(name: &[u8], n: u32, split: Split) -> Vec<u8> {
    let suffix = format!(" ({n})");
    let (stem, ext) = match split(name) {
        (stem, ext) if !ext.is_empty() && suffix.len() + ext.len() + 1 < NAME_MAX => (stem, Some(ext)),
        _ => (name, None),
    };
    let room = NAME_MAX - suffix.len() - ext.map_or(0, |ext| ext.len() + 1);
    let mut cut = stem.len().min(room);
    while cut > 0 && stem.get(cut).is_some_and(|&b| b & 0b1100_0000 == 0b1000_0000) {
        cut -= 1;
    }
    let mut numbered = stem.get(..cut).unwrap_or_default().to_vec();
    numbered.extend_from_slice(suffix.as_bytes());
    if let Some(ext) = ext {
        numbered.push(b'.');
        numbered.extend_from_slice(ext);
    }
    numbered
}

fn split_name(name: &[u8]) -> (&[u8], &[u8]) {
    match name.iter().rposition(|&b| b == b'.') {
        Some(idx) if idx > 0 => (
            name.get(..idx).unwrap_or_default(),
            name.get(idx + 1..).unwrap_or_default(),
        ),
        _ => (name, &[]),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn tmp() -> PathBuf {
        crate::test_support::scratch_dir("ops")
    }

    #[test]
    fn validate_name_rejects_bad() {
        assert!(validate_name("").is_err());
        assert!(validate_name(".").is_err());
        assert!(validate_name("..").is_err());
        assert!(validate_name("a/b").is_err());
        assert!(validate_name("a\0b").is_err());
        assert!(matches!(
            validate_name(&"x".repeat(NAME_MAX + 1)),
            Err(FileOpError::NameTooLong(_))
        ));
        validate_name(&"\u{17c}".repeat(NAME_MAX / 2)).unwrap();
        validate_name("hello.txt").unwrap();
    }

    #[test]
    fn split_name_handles_dotfile() {
        let split = |n: &str| {
            let (stem, ext) = split_name(n.as_bytes());
            (
                String::from_utf8_lossy(stem).into_owned(),
                String::from_utf8_lossy(ext).into_owned(),
            )
        };
        assert_eq!(split("file.txt"), ("file".into(), "txt".into()));
        assert_eq!(split("nofile"), ("nofile".into(), String::new()));
        assert_eq!(split(".hidden"), (".hidden".into(), String::new()));
        assert_eq!(split("a.b.c"), ("a.b".into(), "c".into()));
    }

    #[test]
    fn unique_destination_skips_existing() {
        let dir = tmp();
        fs::write(dir.join("hello.txt"), b"x").unwrap();
        let d = unique_destination(&dir, "hello.txt");
        assert_eq!(d.file_name().unwrap(), "hello (1).txt");

        fs::write(dir.join("hello (1).txt"), b"x").unwrap();
        let d = unique_destination(&dir, "hello.txt");
        assert_eq!(d.file_name().unwrap(), "hello (2).txt");

        let d = unique_destination(&dir, "fresh.txt");
        assert_eq!(d.file_name().unwrap(), "fresh.txt");

        use std::os::unix::ffi::OsStrExt;
        let odd = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
        fs::write(dir.join(odd), b"x").unwrap();
        let d = unique_destination(&dir, odd);
        assert_eq!(d.file_name().unwrap().as_bytes(), b"caf\xe9 (1).txt");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_numbered_name_stays_within_the_limit_and_whole_utf8() {
        let long = format!("{}.txt", "\u{17c}".repeat(200));
        let numbered = String::from_utf8(numbered_name(long.as_bytes(), 12, split_double)).unwrap();
        assert!(numbered.len() <= NAME_MAX, "{}", numbered.len());
        assert!(numbered.ends_with("\u{17c} (12).txt"), "{numbered}");

        let odd_ext = format!("a.{}", "e".repeat(250));
        let numbered = numbered_name(odd_ext.as_bytes(), 3, split_double);
        assert_eq!(numbered.len(), NAME_MAX);
        assert!(numbered.ends_with(b"e (3)"));

        assert_eq!(numbered_name(b"short.tar", 2, split_double), b"short (2).tar");
        assert_eq!(numbered_name(b"pack.tar.gz", 1, split_double), b"pack (1).tar.gz");
        assert_eq!(numbered_name(b".tar.gz", 1, split_double), b".tar (1).gz");
    }

    #[tokio::test]
    async fn delete_permanently_works() {
        let dir = tmp();
        let target = dir.join("doomed.txt");
        fs::write(&target, b"bye").unwrap();
        let n = delete_permanently([&target]).await.unwrap();
        assert_eq!(n, 1);
        assert!(!target.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn delete_permanently_removes_read_only_folders_of_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tmp();
        let locked = dir.join("tree/locked");
        fs::create_dir_all(&locked).unwrap();
        fs::write(locked.join("f.txt"), b"x").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let n = delete_permanently([dir.join("tree")]).await.unwrap();
        assert_eq!(n, 1);
        assert!(!dir.join("tree").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn create_directory_picks_unique_name() {
        let dir = tmp();
        let a = create_directory(&dir, "newfolder").await.unwrap();
        assert!(a.exists() && a.is_dir());
        assert_eq!(a.file_name().unwrap(), "newfolder");

        let b = create_directory(&dir, "newfolder").await.unwrap();
        assert!(b.exists());
        assert_eq!(b.file_name().unwrap(), "newfolder (1)");
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn rename_in_place_works() {
        let dir = tmp();
        let a = dir.join("a.txt");
        fs::write(&a, b"x").unwrap();
        let b = rename_in_place(&a, "b.txt").await.unwrap();
        assert!(b.exists() && !a.exists());
        assert_eq!(b.file_name().unwrap(), "b.txt");
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn rename_rejects_invalid() {
        let dir = tmp();
        let a = dir.join("a.txt");
        fs::write(&a, b"x").unwrap();
        let err = rename_in_place(&a, "..").await.unwrap_err();
        assert!(matches!(err, FileOpError::InvalidName(_)));
        let err = rename_in_place(&a, "x/y").await.unwrap_err();
        assert!(matches!(err, FileOpError::InvalidName(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn rename_onto_another_name_of_the_same_file_is_refused() {
        let dir = tmp();
        let a = dir.join("a.txt");
        fs::write(&a, b"x").unwrap();
        fs::hard_link(&a, dir.join("A.TXT")).unwrap();
        fs::hard_link(&a, dir.join("other.txt")).unwrap();
        // A hard link is the same inode, but only a change of case on a case-insensitive file system may pass.
        let err = rename_in_place(&a, "other.txt").await.unwrap_err();
        assert!(matches!(err, FileOpError::DestExists(_)));
        assert!(is_case_change_of_itself(&a, &fs::metadata(dir.join("A.TXT")).unwrap(), "A.TXT").await);
        assert!(!is_case_change_of_itself(&a, &fs::metadata(dir.join("other.txt")).unwrap(), "other.txt").await);
        let _ = fs::remove_dir_all(&dir);
    }
}
