use std::{fs, sync::Arc};

use mykrut_core::FileEntry;
use zelazo::test::Harness;

use crate::{
    listing::{self, SortKey},
    model::{FileManager, Msg},
    screens::Preview,
    tests::{fixture, harness},
};

const FILES: usize = 60;

fn big_folder(name: &str) -> (std::path::PathBuf, Harness<FileManager>, Vec<FileEntry>) {
    let dir = fixture(name);
    for i in 0..FILES {
        fs::write(
            dir.join(format!("file {} {i}.{}", (i * 37) % 23, ["txt", "png", "md"][i % 3])),
            b"x",
        )
        .unwrap();
        if i % 9 == 0 {
            fs::create_dir(dir.join(format!("dir {i}"))).unwrap();
        }
    }
    let h = harness(&dir);
    let full = h.app().tab().all.clone();
    (dir, h, full)
}

fn stream(h: &mut Harness<FileManager>, chunks: &[&[FileEntry]], full: Vec<FileEntry>) {
    h.send(Msg::Preview(Preview::Loading));
    h.settle();
    let (tab, token) = (h.app().tab().id, h.app().tab().listing_token);
    for chunk in chunks {
        h.send(Msg::ListedChunk {
            tab,
            token,
            entries: Arc::new(chunk.to_vec()),
        });
        h.settle();
    }
    h.send(Msg::Listed {
        tab,
        token,
        result: Ok(Arc::new(full)),
        free_space: None,
    });
    h.settle();
}

fn names(h: &Harness<FileManager>) -> Vec<String> {
    h.app().tab().entries().map(|e| e.name().to_owned()).collect()
}

fn expected(h: &Harness<FileManager>, full: &[FileEntry], key: SortKey) -> Vec<String> {
    listing::arrange(full, &h.app().shown(), key, false)
        .into_iter()
        .filter_map(|i| full.get(i as usize))
        .map(|e| e.name().to_owned())
        .collect()
}

#[test]
fn a_streamed_listing_ends_in_the_same_order_as_one_sort_and_keeps_only_its_tail_to_merge() {
    let (dir, mut h, full) = big_folder("stream-merge");
    let (head, rest) = full.split_at(10);
    let (middle, _) = rest.split_at(20);
    stream(&mut h, &[head, middle], full.clone());
    assert!(!h.app().tab().loading && !h.app().tab().partial);
    assert!(
        h.app().tab().folded.is_empty(),
        "the folded names are dropped once the listing is complete"
    );
    assert_eq!(names(&h), expected(&h, &full, SortKey::Name));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_type_sniffed_only_in_the_complete_listing_still_sorts_by_type() {
    let (dir, mut h, mut full) = big_folder("stream-kind");
    h.send(Msg::SortBy(SortKey::Kind));
    h.settle();
    let head: Vec<FileEntry> = full
        .iter()
        .take(30)
        .cloned()
        .map(|mut e| {
            e.mime = None;
            e
        })
        .collect();
    if let Some(last) = full.last_mut() {
        last.mime = Some("application/zip");
    }
    stream(&mut h, &[&head], full.clone());
    assert_eq!(names(&h), expected(&h, &full, SortKey::Kind));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_listing_that_changed_under_its_chunks_is_sorted_again() {
    let (dir, mut h, full) = big_folder("stream-changed");
    let mut reversed = full.clone();
    reversed.reverse();
    let head: Vec<FileEntry> = full.iter().take(25).cloned().collect();
    stream(&mut h, &[&head], reversed.clone());
    assert_eq!(names(&h), expected(&h, &reversed, SortKey::Name));
    assert_eq!(h.app().tab().len(), full.iter().filter(|e| !e.is_hidden).count());
    fs::remove_dir_all(&dir).unwrap();
}
