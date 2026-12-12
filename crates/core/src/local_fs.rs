use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::SystemTime;

use anyhow::{Context, Result};
use rayon::prelude::*;
use tokio::fs;
use tracing::warn;

use crate::types::{FileEntry, FileType, Location, Permissions};

pub struct LocalFs;

impl LocalFs {
    pub async fn list(loc: &Location) -> Result<Vec<FileEntry>> {
        let path = loc
            .as_path()
            .with_context(|| format!("Location {} is not local", loc.display()))?;

        let mut entries = Vec::new();
        let mut read_dir = fs::read_dir(path)
            .await
            .with_context(|| format!("read_dir({})", path.display()))?;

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
        let dents: Vec<std::fs::DirEntry> = std::fs::read_dir(path)
            .with_context(|| format!("read_dir({})", path.display()))?
            .filter_map(|d| match d {
                Ok(d) => Some(d),
                Err(err) => {
                    warn!(?err, "skip unreadable entry");
                    None
                }
            })
            .collect();
        // The per-entry lstat dominates; it parallelises well on a warm dentry cache.
        let mut entries: Vec<FileEntry> = dents
            .par_iter()
            .filter_map(|dent| match Self::entry_from_std_dirent(dent) {
                Ok(e) => Some(e),
                Err(err) => {
                    warn!(?err, path = %dent.path().display(), "skip entry");
                    None
                }
            })
            .collect();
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
