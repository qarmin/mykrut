use std::{
    os::unix::fs::PermissionsExt,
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
            });
        let first: Vec<std::fs::DirEntry> = dents.by_ref().take(head).collect();
        let mut entries = Self::stat_all(&first);
        let rest: Vec<std::fs::DirEntry> = dents.collect();
        if !rest.is_empty() {
            on_chunk(entries.clone());
            let mut chunks = rest.chunks(head.max(1) * CHUNK_FACTOR).peekable();
            while let Some(chunk) = chunks.next() {
                let stated = Self::stat_all(chunk);
                if chunks.peek().is_some() {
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
    fn stat_all(dents: &[std::fs::DirEntry]) -> Vec<FileEntry> {
        dents
            .par_iter()
            .filter_map(|dent| match Self::entry_from_std_dirent(dent) {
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

    fn entry_from_std_dirent(dent: &std::fs::DirEntry) -> Result<FileEntry> {
        let lstat = dent.metadata()?;
        Ok(Self::entry_from_metadata(
            dent.path(),
            dent.file_name().to_string_lossy().into_owned(),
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
        }
    }
}

/// Above this many entries a listing does not read file headers to find the type of extensionless files.
const SNIFF_LIMIT: usize = 5_000;
/// Chunks after the head are this many times bigger than the head.
const CHUNK_FACTOR: usize = 5;

fn mime_for(path: &Path, ft: FileType, sniff_content: bool) -> Option<String> {
    if ft == FileType::Directory {
        return Some("inode/directory".to_string());
    }
    if let Some(m) = mime_guess::from_path(path).first() {
        return Some(m.essence_str().to_string());
    }
    if sniff_content && ft == FileType::Regular {
        return sniff(path);
    }
    None
}

/// Extensionless files are recognised by their magic bytes (a file named "C" that is a zip is an archive).
fn sniff(path: &Path) -> Option<String> {
    infer::get_from_path(path)
        .ok()
        .flatten()
        .map(|kind| kind.mime_type().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_with(count: usize) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mykrut-stream-{count}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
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
    fn a_huge_folder_reports_the_middle_chunks() {
        let dir = folder_with(130);
        let mut chunks = Vec::new();
        let all = LocalFs::list_streaming(&dir, 10, |chunk| chunks.push(chunk.len())).unwrap();
        assert_eq!(
            chunks,
            vec![10, 50, 50],
            "head, two middle chunks, the last 20 come with the result"
        );
        assert_eq!(all.len(), 130);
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
