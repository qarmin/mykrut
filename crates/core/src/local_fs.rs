use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::SystemTime,
};

use rayon::prelude::*;
use thiserror::Error;
use tokio::fs;
use tracing::warn;

use crate::types::{FileEntry, FileType, Location, Permissions};

#[derive(Debug, Error)]
pub enum LocalFsError {
    #[error("Location {0} is not local")]
    NotLocal(String),
    #[error("read_dir({}): {source}", path.display())]
    ReadDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, LocalFsError>;

pub struct LocalFs;

impl LocalFs {
    pub async fn list(loc: &Location) -> Result<Vec<FileEntry>> {
        let path = loc.as_path().ok_or_else(|| LocalFsError::NotLocal(loc.display()))?;

        let mut entries = Vec::new();
        let mut read_dir = fs::read_dir(path).await.map_err(|source| LocalFsError::ReadDir {
            path: path.to_path_buf(),
            source,
        })?;

        while let Some(dent) = read_dir.next_entry().await? {
            match Self::entry_from_dirent(&dent).await {
                Ok(e) => entries.push(e),
                Err(err) => warn!(?err, path = %dent.path().display(), "skip entry"),
            }
        }

        Ok(entries)
    }

    /// Blocking listing for worker threads that have no async runtime.
    ///
    /// One `lstat` per entry (a second `stat` only for symlinks). Content sniffing of extensionless files costs an
    /// open + read each, so it is skipped in huge directories.
    pub fn list_sync(path: &Path) -> Result<Vec<FileEntry>> {
        Self::list_streaming(path, usize::MAX, |_| {})
    }

    /// Like [`Self::list_sync`], but when the folder holds more than `head` entries `on_head` first gets the first
    /// `head` of them as soon as they are read, so a huge or slow (network) folder can be shown while the rest is still
    /// being read. The return value is always the complete listing.
    pub fn list_streaming(
        path: &Path,
        head: usize,
        mut on_chunk: impl FnMut(Vec<FileEntry>),
    ) -> Result<Vec<FileEntry>> {
        let mut dents = std::fs::read_dir(path)
            .map_err(|source| LocalFsError::ReadDir {
                path: path.to_path_buf(),
                source,
            })?
            .filter_map(|d| match d {
                Ok(d) => Some(d),
                Err(err) => {
                    warn!(?err, "skip unreadable entry");
                    None
                }
            })
            .peekable();
        let first: Vec<std::fs::DirEntry> = dents.by_ref().take(head).collect();
        let mut entries = Self::stat_all(path, &first);
        // before reading the remaining names: on a network folder the reading itself is what takes long
        let more = dents.peek().is_some();
        if more {
            on_chunk(entries.clone());
        }
        let rest: Vec<std::fs::DirEntry> = dents.collect();
        if more {
            // growing by doubling left up to twice the listing's size allocated for good
            entries.reserve_exact(rest.len());
            let mut rest = rest.as_slice();
            while !rest.is_empty() {
                // as big as what is listed so far: the consumer merges each chunk into everything before it, so equal
                // chunks would cost it quadratic time in a huge folder
                let size = (head.max(1) * CHUNK_FACTOR).max(entries.len()).min(rest.len());
                let (chunk, after) = rest.split_at(size);
                rest = after;
                let stated = Self::stat_all(path, chunk);
                if !rest.is_empty() {
                    on_chunk(stated.clone());
                }
                entries.extend(stated);
            }
        }
        if entries.len() <= SNIFF_LIMIT {
            for entry in entries
                .iter_mut()
                .filter(|e| e.mime.is_none() && e.file_type == FileType::Regular)
            {
                entry.mime = sniff(&entry.path);
            }
        }
        Ok(entries)
    }

    /// The per-entry lstat dominates; it parallelises well on a warm dentry cache.
    fn stat_all(dir: &Path, dents: &[std::fs::DirEntry]) -> Vec<FileEntry> {
        dents
            .par_iter()
            .filter_map(|dent| match Self::entry_from_std_dirent(dir, dent) {
                Ok(e) => Some(e),
                Err(err) => {
                    warn!(?err, path = %dent.path().display(), "skip entry");
                    None
                }
            })
            .collect()
    }

    /// Builds the entry of a single path (used by search results).
    pub fn entry_for(path: &Path) -> Result<FileEntry> {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let lstat = std::fs::symlink_metadata(path)?;
        let entry = Self::entry_from_metadata(path.to_path_buf(), name, lstat);
        Ok(entry)
    }

    fn entry_from_std_dirent(dir: &Path, dent: &std::fs::DirEntry) -> Result<FileEntry> {
        let lstat = dent.metadata()?;
        let name = dent.file_name();
        Ok(Self::entry_from_metadata(
            exact_join(dir, &name),
            name.to_string_lossy().into_owned(),
            lstat,
        ))
    }

    fn entry_from_metadata(path: std::path::PathBuf, display_name: String, lstat: std::fs::Metadata) -> FileEntry {
        let is_symlink = lstat.file_type().is_symlink();
        let metadata = if is_symlink {
            std::fs::metadata(&path).unwrap_or(lstat)
        } else {
            lstat
        };
        let file_type = if metadata.is_dir() {
            FileType::Directory
        } else if metadata.is_file() {
            FileType::Regular
        } else if is_symlink {
            FileType::Symlink
        } else {
            FileType::Special
        };
        FileEntry {
            permissions: Self::extract_permissions(&metadata),
            size: metadata.len(),
            mtime: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            created: metadata.created().ok(),
            accessed: metadata.accessed().unwrap_or(SystemTime::UNIX_EPOCH),
            mime: mime_for(&path, file_type, false),
            is_hidden: display_name.starts_with('.'),
            path,
            display_name,
            file_type,
            is_symlink,
        }
    }

    async fn entry_from_dirent(dent: &tokio::fs::DirEntry) -> Result<FileEntry> {
        let path = dent.path();
        let display_name = dent.file_name().to_string_lossy().into_owned();

        // Symlink-aware metadata: stat first (follow symlink), fall back to lstat.
        let metadata = match fs::metadata(&path).await {
            Ok(m) => m,
            Err(_) => fs::symlink_metadata(&path).await?,
        };

        let symlink_meta = fs::symlink_metadata(&path).await.ok();
        let is_symlink = symlink_meta.as_ref().is_some_and(|m| m.file_type().is_symlink());

        let file_type = if metadata.is_dir() {
            FileType::Directory
        } else if metadata.is_file() {
            FileType::Regular
        } else if is_symlink {
            FileType::Symlink
        } else {
            FileType::Special
        };

        let permissions = Self::extract_permissions(&metadata);
        let size = metadata.len();
        let mtime = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);

        let mime = mime_for(&path, file_type, true);

        Ok(FileEntry {
            path,
            display_name: display_name.clone(),
            file_type,
            mime,
            size,
            mtime,
            created: metadata.created().ok(),
            accessed: metadata.accessed().unwrap_or(SystemTime::UNIX_EPOCH),
            permissions,
            is_hidden: display_name.starts_with('.'),
            is_symlink,
        })
    }

    fn extract_permissions(meta: &std::fs::Metadata) -> Permissions {
        let mode = meta.permissions().mode();
        let user = (mode >> 6) & 0o7;
        Permissions {
            mode,
            readable: user & 0o4 != 0,
            writable: user & 0o2 != 0,
            executable: user & 0o1 != 0,
            uid: meta.uid(),
            gid: meta.gid(),
        }
    }
}

const DIRECTORY_MIME: &str = "inode/directory";
/// Above this many entries a listing does not read file headers to find the type of extensionless files.
const SNIFF_LIMIT: usize = 5_000;
/// Chunks after the head are at least this many times bigger than the head.
const CHUNK_FACTOR: usize = 5;

/// `dir.join(name)` without the slack of `PathBuf::push`, which grows the buffer by doubling: about 30 bytes a
/// file kept for as long as the listing lives.
#[expect(clippy::pathbuf_init_then_push, reason = "the capacity is the point")]
fn exact_join(dir: &Path, name: &std::ffi::OsStr) -> std::path::PathBuf {
    let mut path = std::path::PathBuf::with_capacity(dir.as_os_str().len() + 1 + name.len());
    path.push(dir);
    path.push(name);
    path
}

fn mime_for(path: &Path, ft: FileType, sniff_content: bool) -> Option<&'static str> {
    if ft == FileType::Directory {
        return Some(DIRECTORY_MIME);
    }
    let by_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(crate::mime_db::mime_by_name);
    if let Some(m) = by_name.or_else(|| mime_guess::from_path(path).first_raw()) {
        return Some(m);
    }
    if sniff_content && ft == FileType::Regular {
        return sniff(path);
    }
    None
}

/// Extensionless files are recognised by their magic bytes (a file named "C" that is a zip is an archive).
fn sniff(path: &Path) -> Option<&'static str> {
    infer::get_from_path(path).ok().flatten().map(|kind| kind.mime_type())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_with(count: usize) -> std::path::PathBuf {
        let dir = crate::test_support::scratch_dir(&format!("stream-{count}"));
        for i in 0..count {
            std::fs::write(dir.join(format!("f{i}.txt")), b"x").unwrap();
        }
        dir
    }

    #[test]
    fn a_big_folder_reports_its_head_first_and_returns_everything() {
        let dir = folder_with(25);
        let mut chunks = Vec::new();
        let all = LocalFs::list_streaming(&dir, 10, |chunk| chunks.push(chunk.len())).unwrap();
        assert_eq!(
            chunks,
            vec![10],
            "the head, then the last chunk is left to the final result"
        );
        assert_eq!(all.len(), 25);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_huge_folder_reports_the_middle_chunks_each_as_big_as_all_before() {
        let dir = folder_with(400);
        let mut chunks = Vec::new();
        let all = LocalFs::list_streaming(&dir, 10, |chunk| chunks.push(chunk.len())).unwrap();
        assert_eq!(
            chunks,
            vec![10, 50, 60, 120],
            "head, middle chunks doubling the listing, the last 160 come with the result"
        );
        assert_eq!(all.len(), 400);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_small_folder_has_no_head_callback() {
        let dir = folder_with(8);
        let mut called = false;
        let all = LocalFs::list_streaming(&dir, 10, |_| called = true).unwrap();
        assert!(!called);
        assert_eq!(all.len(), 8);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
