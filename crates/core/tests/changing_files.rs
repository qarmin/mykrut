//! Files that change size while they are copied (a log being written): the copy takes what is there at its end and
//! the progress never passes its total and ends exactly at it.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::{
    cell::RefCell,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
};

use mykrut_core::{CancelFlag, Op, Progress, run_copy};

const MIB: usize = 1024 * 1024;
/// Larger than one copy chunk (4 MiB), so the file changes between two chunks.
const START_LEN: usize = 9 * MIB;
const SMALL_LEN: usize = MIB;

fn scratch(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test_out/core_it");
    fs::create_dir_all(&root).unwrap();
    let dir = root
        .canonicalize()
        .unwrap()
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("dest")).unwrap();
    dir
}

/// Copies a large file `a` and a small file `b`; `change` runs on `a` at the first progress event of the copy (the
/// prescan's events count files and have copied nothing).
fn copy_changing(name: &str, change: impl Fn(&Path)) -> (Vec<Progress>, PathBuf) {
    let dir = scratch(name);
    let a = dir.join("src/a.bin");
    let b = dir.join("src/b.bin");
    fs::write(&a, vec![1u8; START_LEN]).unwrap();
    fs::write(&b, vec![2u8; SMALL_LEN]).unwrap();
    let events = RefCell::new(Vec::new());
    let outcome = run_copy(
        &[a.clone(), b],
        &dir.join("dest"),
        Op::Copy,
        &CancelFlag::new(),
        |p: Progress| {
            if p.bytes_done > 0 && events.borrow().iter().all(|seen: &Progress| seen.bytes_done == 0) {
                change(&a);
            }
            events.borrow_mut().push(p);
        },
    );
    assert_eq!(outcome.succeeded, 2, "{:?}", outcome.errors);
    (events.into_inner(), dir)
}

fn assert_consistent(events: &[Progress], copied: u64) {
    for p in events {
        assert!(p.bytes_done <= p.bytes_total, "{p:?}");
    }
    let last = events.last().unwrap();
    assert_eq!((last.bytes_done, last.bytes_total), (copied, copied));
    let after_a = events.iter().find(|p| p.files_done == 1).unwrap();
    assert_eq!(
        after_a.bytes_total, copied,
        "the total follows a changed file at once: {after_a:?}"
    );
}

#[test]
fn a_file_growing_while_copied_is_copied_whole_and_the_progress_stays_within_its_total() {
    let grown = START_LEN + 4 * MIB;
    let (events, dir) = copy_changing("growing", |a| {
        let mut file = fs::OpenOptions::new().append(true).open(a).unwrap();
        file.write_all(&vec![3u8; grown - START_LEN]).unwrap();
    });
    assert_eq!(fs::metadata(dir.join("dest/a.bin")).unwrap().len(), grown as u64);
    assert_consistent(&events, (grown + SMALL_LEN) as u64);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_file_shrinking_while_copied_ends_the_progress_at_its_end() {
    let shrunk = 5 * MIB;
    let (events, dir) = copy_changing("shrinking", |a| {
        fs::OpenOptions::new()
            .write(true)
            .open(a)
            .unwrap()
            .set_len(shrunk as u64)
            .unwrap();
    });
    assert_eq!(fs::metadata(dir.join("dest/a.bin")).unwrap().len(), shrunk as u64);
    assert_consistent(&events, (shrunk + SMALL_LEN) as u64);
    fs::remove_dir_all(dir).unwrap();
}
