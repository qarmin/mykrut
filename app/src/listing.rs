use std::cmp::Ordering;

use lexical_sort::natural_lexical_cmp;
use mykrut_core::FileEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
    Kind,
}

impl SortKey {
    pub const ALL: [Self; 4] = [Self::Name, Self::Size, Self::Modified, Self::Kind];

    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or(Self::Name)
    }

    pub fn index(self) -> u8 {
        match self {
            Self::Name => 0,
            Self::Size => 1,
            Self::Modified => 2,
            Self::Kind => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Size => "Size",
            Self::Modified => "Modified",
            Self::Kind => "Type",
        }
    }
}

/// Directories first, then by the key; ties fall back to the natural name order.
pub fn sort(entries: &mut [FileEntry], key: SortKey, descending: bool) {
    entries.sort_by(|a, b| {
        let dirs = b.is_dir().cmp(&a.is_dir());
        if dirs != Ordering::Equal {
            return dirs;
        }
        let primary = match key {
            SortKey::Name => Ordering::Equal,
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Modified => a.mtime.cmp(&b.mtime),
            SortKey::Kind => a.mime.cmp(&b.mime),
        };
        let primary = if descending { primary.reverse() } else { primary };
        let by_name = natural_lexical_cmp(a.name(), b.name());
        primary.then(if descending && key == SortKey::Name {
            by_name.reverse()
        } else {
            by_name
        })
    });
}

pub fn visible(all: &[FileEntry], show_hidden: bool) -> Vec<FileEntry> {
    all.iter().filter(|e| show_hidden || !e.is_hidden).cloned().collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::SystemTime;

    use mykrut_core::{FileType, Permissions};

    use super::*;

    fn entry(name: &str, dir: bool, size: u64) -> FileEntry {
        FileEntry {
            path: PathBuf::from(name),
            display_name: name.to_owned(),
            file_type: if dir { FileType::Directory } else { FileType::Regular },
            mime: None,
            size,
            mtime: SystemTime::UNIX_EPOCH,
            permissions: Permissions::default(),
            is_hidden: name.starts_with('.'),
            is_symlink: false,
        }
    }

    #[test]
    fn directories_come_first_and_names_are_natural() {
        let mut v = vec![entry("b10", false, 1), entry("b2", false, 1), entry("z", true, 1)];
        sort(&mut v, SortKey::Name, false);
        let names: Vec<_> = v.iter().map(FileEntry::name).collect();
        assert_eq!(names, ["z", "b2", "b10"]);
    }

    #[test]
    fn size_sort_descending_keeps_directories_first() {
        let mut v = vec![entry("a", false, 1), entry("b", false, 9), entry("d", true, 0)];
        sort(&mut v, SortKey::Size, true);
        let names: Vec<_> = v.iter().map(FileEntry::name).collect();
        assert_eq!(names, ["d", "b", "a"]);
    }

    #[test]
    fn hidden_files_are_filtered() {
        let v = vec![entry(".x", false, 1), entry("y", false, 1)];
        assert_eq!(visible(&v, false).len(), 1);
        assert_eq!(visible(&v, true).len(), 2);
    }
}
