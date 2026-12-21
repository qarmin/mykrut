use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use thiserror::Error;
use tokio::fs;
use tracing::{debug, info, warn};

use crate::copy_progress::CancelFlag;

/// Running totals streamed from [`deep_count`] while it walks a tree.
#[derive(Clone, Copy, Debug, Default)]
pub struct DeepCountStats {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
}

#[derive(Debug, Error)]
pub enum FileOpError {
    #[error("path exists at destination: {0}")]
    DestExists(PathBuf),
    #[error("invalid name (contains '/' or empty): {0}")]
    InvalidName(String),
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
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("trash: {0}")]
    Trash(#[from] trash::Error),
    #[error("walkdir: {0}")]
    Walk(#[from] walkdir::Error),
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
    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return Err(FileOpError::InvalidName(name.to_string()));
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
    let dest = unique_destination(parent, name);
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

/// Recursive size + file/folder count for a directory, with cancellation
/// and live progress updates.
///
/// - Symlinks are not followed.
/// - Walks in parallel using jwalk (which sits on top of rayon).
/// - Permission-denied / I/O errors on individual entries are logged and
///   skipped; only the partial counts are returned.
/// - `progress` is invoked at most ~every 120 ms with the running totals.
///
/// The root directory itself is not counted as a folder; only its descendants.
pub fn deep_count(root: &Path, cancel: &CancelFlag, progress: impl Fn(DeepCountStats) + Send + Sync) -> DeepCountStats {
    let mut stats = DeepCountStats::default();
    let mut last_emit = Instant::now();
    let emit_every = Duration::from_millis(120);

    // Skip the pseudo-filesystems mounted under `/` when summing from above
    // them: their files report bogus/huge apparent sizes (e.g. /proc/kcore is
    // ~128 TB) that would wreck a folder total. Pruning at "/" leaves them
    // intact if the user navigates straight into /proc and asks for its size.
    let walk = jwalk::WalkDir::new(root)
        .follow_links(false)
        .skip_hidden(false)
        .process_read_dir(|_, dir, (), children| {
            if dir == Path::new("/") {
                children.retain(|c| {
                    c.as_ref()
                        .map_or(true, |e| !matches!(e.file_name.to_str(), Some("proc" | "sys")))
                });
            }
        });

    for entry in walk {
        if cancel.is_cancelled() {
            break;
        }
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                debug!(?err, "deep-count skipped entry");
                continue;
            }
        };
        // Don't double-count the root itself.
        if entry.depth() == 0 {
            continue;
        }
        let ft = entry.file_type();
        if ft.is_dir() && !ft.is_symlink() {
            stats.folders += 1;
        } else if ft.is_file() {
            stats.files += 1;
            match entry.metadata() {
                Ok(m) => stats.bytes += m.len(),
                Err(err) => debug!(?err, path = %entry.path().display(), "metadata read failed"),
            }
        }
        if last_emit.elapsed() >= emit_every {
            progress(stats);
            last_emit = Instant::now();
        }
    }
    stats
}

/// Produce a unique destination filename inside `dest_dir` for `src_name`.
/// Strategy: `name.ext`, `name (1).ext`, `name (2).ext`, ... Names that are not UTF-8 keep their bytes.
pub fn unique_destination(dest_dir: &Path, src_name: impl AsRef<std::ffi::OsStr>) -> PathBuf {
    let src_name = src_name.as_ref();
    let direct = dest_dir.join(src_name);
    if !path_occupied(&direct) {
        return direct;
    }

    let (stem, ext) = split_name(src_name.as_encoded_bytes());
    for n in 1..1_000_000 {
        let mut candidate = stem.to_vec();
        candidate.extend_from_slice(format!(" ({n})").as_bytes());
        if !ext.is_empty() {
            candidate.push(b'.');
            candidate.extend_from_slice(ext);
        }
        // SAFETY: pieces of an OsStr split at an ASCII '.', joined with ASCII text, stay valid encoded bytes.
        let p = dest_dir.join(unsafe { std::ffi::OsString::from_encoded_bytes_unchecked(candidate) });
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
