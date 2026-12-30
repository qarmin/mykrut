//! Moving a folder to another file system (`/dev/shm`) while something else changes it: only what was copied leaves
//! the source, and a cancel takes back only what the move wrote.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::print_stderr)]

use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

mod common;

use common::{scratch, scratch_in};
use mykrut_core::{CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, run_copy_with};

/// Larger than one copy chunk, so every file sends a progress event of its own.
const BIG: usize = (4 << 20) + 4096;
const FILES: u8 = 4;

struct Places {
    root: PathBuf,
    /// The folder to move.
    src: PathBuf,
    far: PathBuf,
    /// Where it goes.
    dest: PathBuf,
}

impl Places {
    fn new(name: &str) -> Option<Self> {
        let root = scratch(name);
        let shm = Path::new("/dev/shm");
        if !fs::metadata(shm).is_ok_and(|m| m.dev() != fs::metadata(&root).unwrap().dev()) {
            eprintln!("skipped: /dev/shm is not another file system");
            return None;
        }
        let far = scratch_in(shm, "mykrut-across");
        let src = root.join("d");
        fs::create_dir_all(src.join("sub")).unwrap();
        for i in 0..FILES {
            fs::write(src.join(format!("f{i}.bin")), vec![i; BIG]).unwrap();
        }
        fs::write(src.join("sub/small.txt"), "small").unwrap();
        let dest = far.join("d");
        Some(Self { root, src, far, dest })
    }

    fn big_names() -> impl Iterator<Item = String> {
        (0..FILES).map(|i| format!("f{i}.bin"))
    }

    /// Moves the folder and calls `once` after the first of its big files.
    fn move_with(&self, answer: &Conflict, once: impl Fn(&CancelFlag)) -> CopyOutcome {
        let cancel = CancelFlag::new();
        let mut called = false;
        run_copy_with(
            std::slice::from_ref(&self.src),
            &self.far,
            Op::Move,
            &cancel,
            &PauseFlag::new(),
            |_| answer.clone(),
            |_| {
                if !called && Self::big_names().any(|name| self.dest.join(name).exists()) {
                    called = true;
                    once(&cancel);
                }
            },
        )
    }

    fn remove(self) {
        let _ = fs::remove_dir_all(self.far);
        let _ = fs::remove_dir_all(self.root);
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_file_skipped_in_a_conflict_stays_in_the_source() {
    let Some(places) = Places::new("across-skip") else {
        return;
    };
    let taken = std::cell::RefCell::new(String::new());
    let out = places.move_with(&Conflict::Skip, |_| {
        let free = Places::big_names()
            .find(|name| !places.dest.join(name).exists())
            .unwrap();
        fs::write(places.dest.join(&free), "theirs").unwrap();
        *taken.borrow_mut() = free;
    });
    let taken = taken.into_inner();
    assert_eq!((out.skipped, out.errors.len()), (1, 0), "{out:?}");
    assert_eq!(
        names(&places.src),
        std::slice::from_ref(&taken),
        "only the skipped file stays"
    );
    assert_eq!(fs::read(places.src.join(&taken)).unwrap().len(), BIG);
    assert_eq!(fs::read(places.dest.join(&taken)).unwrap(), b"theirs");
    assert_eq!(fs::read(places.dest.join("sub/small.txt")).unwrap(), b"small");
    places.remove();
}

#[test]
fn a_file_that_arrives_in_the_source_during_the_move_stays_there() {
    let Some(places) = Places::new("across-late") else {
        return;
    };
    let out = places.move_with(&Conflict::KeepBoth, |_| {
        fs::write(places.src.join("late.txt"), "late").unwrap();
    });
    assert!(out.errors.is_empty(), "{out:?}");
    assert_eq!(names(&places.src), ["late.txt"]);
    assert_eq!(names(&places.dest), ["f0.bin", "f1.bin", "f2.bin", "f3.bin", "sub"]);
    places.remove();
}

#[test]
fn a_cancelled_move_takes_back_only_what_it_wrote() {
    let Some(places) = Places::new("across-cancel") else {
        return;
    };
    let out = places.move_with(&Conflict::KeepBoth, |cancel| {
        fs::write(places.dest.join("theirs.txt"), "theirs").unwrap();
        cancel.cancel();
    });
    assert!(out.cancelled && out.dests.is_empty(), "{out:?}");
    assert_eq!(names(&places.dest), ["theirs.txt"]);
    assert_eq!(names(&places.src), ["f0.bin", "f1.bin", "f2.bin", "f3.bin", "sub"]);
    places.remove();
}
