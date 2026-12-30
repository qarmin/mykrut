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
