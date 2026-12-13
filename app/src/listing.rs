use std::cmp::Ordering;

use lexical_sort::natural_lexical_cmp;
use mykrut_core::FileEntry;
use rayon::slice::ParallelSliceMut;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
    Kind,
}

/// How a folder is ordered: by what, and whether reversed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            key: SortKey::Name,
            descending: false,
        }
    }
}

impl Sort {
    /// What a click on the header of `key` does: the same key again reverses, another key starts ascending.
    pub fn clicked(self, key: SortKey) -> Self {
        if self.key == key {
            Self {
                descending: !self.descending,
                ..self
            }
        } else {
            Self { key, descending: false }
        }
    }

    pub fn from_indexes(key: u8, order: u8) -> Self {
        Self {
            key: SortKey::from_index(key),
            descending: order == 1,
        }
    }

    pub fn indexes(self) -> (u8, u8) {
        (self.key.index(), u8::from(self.descending))
    }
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

fn compare(a: &FileEntry, b: &FileEntry, key: SortKey, descending: bool) -> Ordering {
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
}

/// Indices into `all` of the entries to show: directories first, then by the key, ties by natural name order.
pub fn arrange(all: &[FileEntry], show_hidden: bool, key: SortKey, descending: bool) -> Vec<u32> {
    let mut order: Vec<u32> = (0..all.len() as u32)
        .filter(|&i| show_hidden || all.get(i as usize).is_some_and(|e| !e.is_hidden))
        .collect();
    order.par_sort_by(|&a, &b| match (all.get(a as usize), all.get(b as usize)) {
        (Some(x), Some(y)) => compare(x, y, key, descending),
        _ => Ordering::Equal,
    });
    order
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, time::SystemTime};

    use mykrut_core::{FileType, Permissions};

    use super::*;

    fn names_of<'a>(v: &'a [FileEntry], order: &[u32]) -> Vec<&'a str> {
        order
            .iter()
            .filter_map(|&i| v.get(i as usize))
            .map(FileEntry::name)
            .collect()
    }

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
        let v = vec![entry("b10", false, 1), entry("b2", false, 1), entry("z", true, 1)];
        let names = names_of(&v, &arrange(&v, true, SortKey::Name, false));
        assert_eq!(names, ["z", "b2", "b10"]);
    }

    #[test]
    fn size_sort_descending_keeps_directories_first() {
        let v = vec![entry("a", false, 1), entry("b", false, 9), entry("d", true, 0)];
        let names = names_of(&v, &arrange(&v, true, SortKey::Size, true));
        assert_eq!(names, ["d", "b", "a"]);
    }

    #[test]
    fn hidden_files_are_filtered() {
        let v = vec![entry(".x", false, 1), entry("y", false, 1)];
        assert_eq!(arrange(&v, false, SortKey::Name, false).len(), 1);
        assert_eq!(arrange(&v, true, SortKey::Name, false).len(), 2);
    }

    #[test]
    fn name_descending_reverses_files_but_not_directory_priority() {
        let v = vec![entry("a", false, 1), entry("c", false, 1), entry("b", true, 1)];
        let names = names_of(&v, &arrange(&v, true, SortKey::Name, true));
        assert_eq!(names, ["b", "c", "a"]);
    }

    #[test]
    fn modified_sort_orders_by_mtime_then_name() {
        let mut old = entry("z", false, 1);
        old.mtime = SystemTime::UNIX_EPOCH;
        let mut new = entry("a", false, 1);
        new.mtime = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(10);
        let v = vec![new, old];
        assert_eq!(names_of(&v, &arrange(&v, true, SortKey::Modified, false)), ["z", "a"]);
        assert_eq!(names_of(&v, &arrange(&v, true, SortKey::Modified, true)), ["a", "z"]);
    }
}
