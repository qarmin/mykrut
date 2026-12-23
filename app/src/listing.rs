use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use mykrut_core::FileEntry;
use rayon::{
    iter::{IndexedParallelIterator, IntoParallelRefIterator, ParallelExtend, ParallelIterator},
    slice::ParallelSliceMut,
};

use crate::natural;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
    Kind,
    Permissions,
    Owner,
    Group,
    Starred,
    /// The folder a trashed item came from; only the trash has the column.
    Origin,
    Created,
    Accessed,
}

/// rwx for owner, group and others plus setuid, setgid and sticky; the file type bits above are left out.
const PERMISSION_BITS: u32 = 0o7777;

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
    /// In [`Self::index`] order, which the settings file keeps.
    pub const ALL: [Self; 11] = [
        Self::Name,
        Self::Size,
        Self::Modified,
        Self::Kind,
        Self::Permissions,
        Self::Owner,
        Self::Group,
        Self::Starred,
        Self::Origin,
        Self::Created,
        Self::Accessed,
    ];
    /// The keys offered in the empty-space menu; the others are picked from the header of their optional column.
    pub const MENU: [Self; 4] = [Self::Name, Self::Size, Self::Modified, Self::Kind];

    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or(Self::Name)
    }

    pub fn index(self) -> u8 {
        match self {
            Self::Name => 0,
            Self::Size => 1,
            Self::Modified => 2,
            Self::Kind => 3,
            Self::Permissions => 4,
            Self::Owner => 5,
            Self::Group => 6,
            Self::Starred => 7,
            Self::Origin => 8,
            Self::Created => 9,
            Self::Accessed => 10,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => crate::i18n::tr("Name"),
            Self::Size => crate::i18n::tr("Size"),
            Self::Modified => crate::i18n::tr("Modified"),
            Self::Kind => crate::i18n::tr("Type"),
            Self::Permissions => crate::i18n::tr("Permissions"),
            Self::Owner => crate::i18n::tr("Owner"),
            Self::Group => crate::i18n::tr("Group"),
            Self::Starred => crate::i18n::tr("Starred"),
            Self::Origin => crate::i18n::tr("Location"),
            Self::Created => crate::i18n::tr("Created"),
            Self::Accessed => crate::i18n::tr("Accessed"),
        }
    }
}

/// Which entries a listing shows and whether folders are grouped before files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub hidden: bool,
    pub folders_first: bool,
    /// The starred paths, read only when sorting by [`SortKey::Starred`].
    pub starred: Option<Arc<HashSet<PathBuf>>>,
    /// The items listed above all others whatever the order; only a plain folder listing has them.
    pub pinned: Option<Arc<HashSet<PathBuf>>>,
    /// Trashed item -> its original path, read only when sorting by [`SortKey::Origin`]; an item missing from it is
    /// placed by its own folder (search results).
    pub origins: Option<Arc<HashMap<PathBuf, PathBuf>>>,
    /// Folder -> how many items it holds, read only when sorting by [`SortKey::Size`]; a folder missing from it counts as
    /// smaller than an empty one.
    pub folder_items: Option<Arc<HashMap<PathBuf, u32>>>,
    /// Only the files whose names match are shown (folders always are): the filter of a file chooser.
    pub only: Option<Arc<mykrut_core::NamePattern>>,
}

/// An entry with the folded form of its name, see [`natural`].
struct Keyed<'a> {
    entry: &'a FileEntry,
    folded: &'a str,
    starred: bool,
    pinned: bool,
    /// Only for a folder when sorting by [`SortKey::Size`].
    items: Option<u32>,
    /// The readable type name (the MIME type without one), only when sorting by [`SortKey::Kind`].
    kind: Option<Arc<str>>,
    /// The folded original (or own) folder, only when sorting by [`SortKey::Origin`].
    origin: Option<Box<str>>,
}

/// The folded names of `all`, see [`natural::fold`].
pub fn folded_names(all: &[FileEntry]) -> Vec<Box<str>> {
    all.par_iter().map(|entry| natural::fold(entry.name())).collect()
}

/// `folded` holds the folded name of every entry of `all`, in the same order.
fn keyed<'a>(all: &'a [FileEntry], folded: &'a [Box<str>], shown: &Shown, key: SortKey) -> Vec<Keyed<'a>> {
    let starred = shown.starred.as_deref().filter(|_| key == SortKey::Starred);
    let origins = shown.origins.as_deref().filter(|_| key == SortKey::Origin);
    let items = shown.folder_items.as_deref().filter(|_| key == SortKey::Size);
    let pinned = shown.pinned.as_deref().filter(|set| !set.is_empty());
    all.par_iter()
        .zip(folded.par_iter())
        .map(|(entry, folded)| Keyed {
            entry,
            folded,
            starred: starred.is_some_and(|set| set.contains(&entry.path)),
            pinned: pinned.is_some_and(|set| set.contains(&entry.path)),
            items: items
                .filter(|_| entry.is_dir())
                .and_then(|map| map.get(&entry.path).copied()),
            kind: entry
                .mime
                .filter(|_| key == SortKey::Kind)
                .map(|mime| crate::mime_names::description(mime).unwrap_or_else(|| Arc::from(mime))),
            origin: origins.map(|map| {
                let path = map.get(&entry.path).unwrap_or(&entry.path);
                natural::fold(&path.parent().unwrap_or(path).to_string_lossy())
            }),
        })
        .collect()
}

fn compare(x: &Keyed, y: &Keyed, folders_first: bool, key: SortKey, descending: bool) -> Ordering {
    let (a, b) = (x.entry, y.entry);
    let pins = y.pinned.cmp(&x.pinned);
    if pins != Ordering::Equal {
        return pins;
    }
    if folders_first {
        let dirs = b.is_dir().cmp(&a.is_dir());
        if dirs != Ordering::Equal {
            return dirs;
        }
    }
    let primary = match key {
        SortKey::Name => Ordering::Equal,
        // folders by their item count and below every file, as in Nautilus: the size of a folder file means nothing
        SortKey::Size => match (a.is_dir(), b.is_dir()) {
            (true, true) => x.items.cmp(&y.items),
            (false, false) => a.size.cmp(&b.size),
            (a_dir, b_dir) => b_dir.cmp(&a_dir),
        },
        SortKey::Modified => a.mtime.cmp(&b.mtime),
        // the names the Type column shows, so equal names sit together
        SortKey::Kind => x.kind.cmp(&y.kind),
        SortKey::Permissions => (a.permissions.mode & PERMISSION_BITS).cmp(&(b.permissions.mode & PERMISSION_BITS)),
        // by id, not name: a name lookup per comparison is too slow for big folders and ids rarely differ in one
        SortKey::Owner => a.permissions.uid.cmp(&b.permissions.uid),
        SortKey::Group => a.permissions.gid.cmp(&b.permissions.gid),
        // ascending puts the starred items first, as Nautilus does on the first click
        SortKey::Starred => y.starred.cmp(&x.starred),
        SortKey::Origin => x.origin.cmp(&y.origin),
        // an unknown birth time sorts as the oldest
        SortKey::Created => a.created.cmp(&b.created),
        SortKey::Accessed => a.accessed.cmp(&b.accessed),
    };
    let primary = if descending { primary.reverse() } else { primary };
    primary
        .then_with(|| {
            let by_name = natural::cmp(x.folded, y.folded, a.name(), b.name());
            if descending && key == SortKey::Name {
                by_name.reverse()
            } else {
                by_name
            }
        })
        // equal names come only from search results and collections: their folders decide, whatever order the walk found
        .then_with(|| a.path.cmp(&b.path))
}

/// Indices into `all` of the entries to show: pinned ones first, then directories first (unless mixed), then by the key, ties by natural name
/// order.
pub fn arrange(all: &[FileEntry], shown: &Shown, key: SortKey, descending: bool) -> Vec<u32> {
    let folded = folded_names(all);
    arrange_keyed(&keyed(all, &folded, shown, key), 0, shown, key, descending)
}

/// [`arrange`] of `keys[from..]`, giving indices into the whole `keys`.
fn arrange_keyed(keys: &[Keyed], from: usize, shown: &Shown, key: SortKey, descending: bool) -> Vec<u32> {
    let mut order: Vec<u32> = (from as u32..keys.len() as u32)
        .filter(|&i| {
            keys.get(i as usize).is_some_and(|k| {
                (shown.hidden || !k.entry.is_hidden)
                    && shown
                        .only
                        .as_ref()
                        .is_none_or(|only| k.entry.is_dir() || only.matches(k.entry.name()))
            })
        })
        .collect();
    order.par_sort_by(|&a, &b| match (keys.get(a as usize), keys.get(b as usize)) {
        (Some(x), Some(y)) => compare(x, y, shown.folders_first, key, descending),
        _ => Ordering::Equal,
    });
    order
}

/// `order` (already arranged) with the entries `all[from..]` merged in: a chunk of a streamed listing is sorted on its
/// own and merged in linear time instead of sorting the whole growing listing again. `folded` holds the folded names of
/// a prefix of `all` and is extended to all of it, so a growing listing folds every name once.
pub fn merge_tail(
    all: &[FileEntry],
    folded: &mut Vec<Box<str>>,
    order: &[u32],
    from: usize,
    shown: &Shown,
    key: SortKey,
    descending: bool,
) -> Vec<u32> {
    if folded.len() > all.len() {
        folded.clear();
    }
    let missing = all.get(folded.len()..).unwrap_or_default();
    folded.par_extend(missing.par_iter().map(|entry| natural::fold(entry.name())));
    let keys = keyed(all, folded, shown, key);
    let added = arrange_keyed(&keys, from, shown, key, descending);
    if order.is_empty() {
        return added;
    }
    let mut merged = Vec::with_capacity(order.len() + added.len());
    let (mut old, mut new) = (order.iter().copied().peekable(), added.into_iter().peekable());
    while let (Some(&a), Some(&b)) = (old.peek(), new.peek()) {
        let take_new = match (keys.get(a as usize), keys.get(b as usize)) {
            (Some(x), Some(y)) => compare(x, y, shown.folders_first, key, descending) == Ordering::Greater,
            _ => false,
        };
        let next = if take_new { new.next() } else { old.next() };
        merged.extend(next);
    }
    merged.extend(old);
    merged.extend(new);
    merged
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
            created: None,
            accessed: SystemTime::UNIX_EPOCH,
            permissions: Permissions::default(),
            is_hidden: name.starts_with('.'),
            is_symlink: false,
        }
    }

    const ALL: Shown = Shown {
        hidden: true,
        folders_first: true,
        starred: None,
        pinned: None,
        origins: None,
        folder_items: None,
        only: None,
    };
    const VISIBLE: Shown = Shown {
        hidden: false,
        folders_first: true,
        starred: None,
        pinned: None,
        origins: None,
        folder_items: None,
        only: None,
    };
    const MIXED: Shown = Shown {
        hidden: true,
        folders_first: false,
        starred: None,
        pinned: None,
        origins: None,
        folder_items: None,
        only: None,
    };

    #[test]
    fn a_name_filter_keeps_folders_and_the_matching_files() {
        let v = vec![entry("b.png", false, 1), entry("c", true, 1), entry("a.txt", false, 1)];
        let shown = Shown {
            only: mykrut_core::NamePattern::parse("*.png").map(Arc::new),
            ..ALL
        };
        assert_eq!(names_of(&v, &arrange(&v, &shown, SortKey::Name, false)), ["c", "b.png"]);
    }

    #[test]
    fn folders_mix_with_files_when_not_grouped() {
        let v = vec![entry("b", false, 1), entry("c", true, 1), entry("a", true, 1)];
        assert_eq!(
            names_of(&v, &arrange(&v, &MIXED, SortKey::Name, false)),
            ["a", "b", "c"]
        );
    }

    #[test]
    fn directories_come_first_and_names_are_natural() {
        let v = vec![entry("b10", false, 1), entry("b2", false, 1), entry("z", true, 1)];
        let names = names_of(&v, &arrange(&v, &ALL, SortKey::Name, false));
        assert_eq!(names, ["z", "b2", "b10"]);
    }

    #[test]
    fn size_sort_descending_keeps_directories_first() {
        let v = vec![entry("a", false, 1), entry("b", false, 9), entry("d", true, 0)];
        let names = names_of(&v, &arrange(&v, &ALL, SortKey::Size, true));
        assert_eq!(names, ["d", "b", "a"]);
    }

    #[test]
    fn size_sort_orders_folders_by_their_item_count() {
        let v = vec![
            entry("a", true, 9),
            entry("b", true, 1),
            entry("c", true, 5),
            entry("unknown", true, 7),
            entry("empty", false, 0),
        ];
        let counts = [("a", 2), ("b", 30), ("c", 0)].map(|(name, n)| (PathBuf::from(name), n));
        for shown in [ALL, MIXED] {
            let shown = Shown {
                folder_items: Some(Arc::new(HashMap::from(counts.clone()))),
                ..shown
            };
            assert_eq!(
                names_of(&v, &arrange(&v, &shown, SortKey::Size, false)),
                ["unknown", "c", "a", "b", "empty"]
            );
        }
        let shown = Shown {
            folder_items: Some(Arc::new(HashMap::from(counts))),
            ..ALL
        };
        assert_eq!(
            names_of(&v, &arrange(&v, &shown, SortKey::Size, true)),
            ["b", "a", "c", "unknown", "empty"]
        );
    }

    #[test]
    fn hidden_files_are_filtered() {
        let v = vec![entry(".x", false, 1), entry("y", false, 1)];
        assert_eq!(arrange(&v, &VISIBLE, SortKey::Name, false).len(), 1);
        assert_eq!(arrange(&v, &ALL, SortKey::Name, false).len(), 2);
    }

    #[test]
    fn name_descending_reverses_files_but_not_directory_priority() {
        let v = vec![entry("a", false, 1), entry("c", false, 1), entry("b", true, 1)];
        let names = names_of(&v, &arrange(&v, &ALL, SortKey::Name, true));
        assert_eq!(names, ["b", "c", "a"]);
    }

    #[test]
    fn modified_sort_orders_by_mtime_then_name() {
        let mut old = entry("z", false, 1);
        old.mtime = SystemTime::UNIX_EPOCH;
        let mut new = entry("a", false, 1);
        new.mtime = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(10);
        let v = vec![new, old];
        assert_eq!(names_of(&v, &arrange(&v, &ALL, SortKey::Modified, false)), ["z", "a"]);
        assert_eq!(names_of(&v, &arrange(&v, &ALL, SortKey::Modified, true)), ["a", "z"]);
    }

    #[test]
    fn starred_sort_puts_starred_items_first_and_descending_last() {
        let v = vec![
            entry("a", false, 1),
            entry("b", false, 1),
            entry("c", false, 1),
            entry("d", true, 1),
        ];
        let shown = Shown {
            starred: Some(Arc::new(HashSet::from([PathBuf::from("c")]))),
            ..ALL
        };
        assert_eq!(
            names_of(&v, &arrange(&v, &shown, SortKey::Starred, false)),
            ["d", "c", "a", "b"]
        );
        assert_eq!(
            names_of(&v, &arrange(&v, &shown, SortKey::Starred, true)),
            ["d", "a", "b", "c"]
        );
    }

    #[test]
    fn pinned_items_stay_above_folders_and_files_in_either_direction() {
        let v = vec![
            entry("a", false, 1),
            entry("b", true, 1),
            entry("c", false, 1),
            entry("d", false, 1),
        ];
        let shown = Shown {
            pinned: Some(Arc::new(HashSet::from([PathBuf::from("c"), PathBuf::from("d")]))),
            ..ALL
        };
        let sorted = |descending| arrange(&v, &shown, SortKey::Name, descending);
        assert_eq!(names_of(&v, &sorted(false)), ["c", "d", "b", "a"]);
        assert_eq!(names_of(&v, &sorted(true)), ["d", "c", "b", "a"]);
    }

    #[test]
    fn origin_sort_orders_by_the_original_folder_then_by_name() {
        let v = vec![entry("a", false, 1), entry("b", false, 1), entry("c", false, 1)];
        let origins = HashMap::from([
            (PathBuf::from("a"), PathBuf::from("/home/u/Music/a")),
            (PathBuf::from("b"), PathBuf::from("/home/u/Documents/b")),
            (PathBuf::from("c"), PathBuf::from("/home/u/Music/c")),
        ]);
        let shown = Shown {
            origins: Some(Arc::new(origins)),
            ..ALL
        };
        assert_eq!(
            names_of(&v, &arrange(&v, &shown, SortKey::Origin, false)),
            ["b", "a", "c"]
        );
        assert_eq!(
            names_of(&v, &arrange(&v, &shown, SortKey::Origin, true)),
            ["a", "c", "b"]
        );
    }

    #[test]
    fn merging_streamed_chunks_gives_the_same_order_as_one_sort() {
        let v: Vec<FileEntry> = (0..300u64)
            .map(|i| {
                let name = format!("{}f{}", if i % 11 == 0 { "." } else { "" }, (i * 37) % 101);
                let mut e = entry(&name, i % 7 == 0, (i * 13) % 17);
                e.mtime = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs((i * 29) % 23);
                e
            })
            .collect();
        for key in SortKey::ALL {
            for (shown, descending) in [(VISIBLE, false), (ALL, true), (ALL, false), (MIXED, true)] {
                let (mut order, mut folded) = (Vec::new(), Vec::new());
                for (from, end) in [(0, 40), (40, 41), (41, 170), (170, 300)] {
                    order = merge_tail(&v[..end], &mut folded, &order, from, &shown, key, descending);
                }
                assert_eq!(folded, folded_names(&v));
                let whole = arrange(&v, &shown, key, descending);
                assert_eq!(
                    names_of(&v, &order),
                    names_of(&v, &whole),
                    "{key:?} {shown:?} {descending}"
                );
            }
        }
    }
}
