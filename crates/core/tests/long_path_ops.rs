//! A folder whose deepest paths are longer than `PATH_MAX` (4096 bytes): the operations work with whole paths, so they
//! stop at that depth with `ENAMETOOLONG`, and none of them may lose what lies beyond it.
#![allow(clippy::unwrap_used, clippy::print_stderr)]

mod common;

use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use common::{scratch, scratch_in};
use mykrut_core::{CancelFlag, Op, delete_with_progress, run_copy};

const LEVELS_PER_HALF: usize = 15;
const NAME_LEN: usize = 200;
const LEAF: &str = "leaf.txt";

/// A tree `top/<15 long names>/lower/<15 long names>/leaf.txt`, about 6000 bytes deep: each half is made with paths
/// under the limit and the lower half is then renamed into the upper one. Returns the top and the deepest folder of
/// the upper half, where `lower` hangs.
fn long_tree(root: &Path) -> (PathBuf, PathBuf) {
    let chain = |base: &Path| {
        let mut deepest = base.to_path_buf();
        for level in 0..LEVELS_PER_HALF {
            deepest.push(format!("{level:02}{}", "x".repeat(NAME_LEN - 2)));
        }
        fs::create_dir_all(&deepest).unwrap();
        deepest
    };
    let top = root.join("top");
    let upper = chain(&top);
    let lower = root.join("lower");
    fs::write(chain(&lower).join(LEAF), b"bottom").unwrap();
    fs::rename(&lower, upper.join("lower")).unwrap();
    (top, upper)
}

/// Takes the lower half out again (a path under the limit) and reads its leaf.
fn leaf_beyond_the_limit(upper: &Path, root: &Path) -> Vec<u8> {
    let back = root.join("lower-back");
    fs::rename(upper.join("lower"), &back).unwrap();
    let mut leaf = back.clone();
    for level in 0..LEVELS_PER_HALF {
        leaf.push(format!("{level:02}{}", "x".repeat(NAME_LEN - 2)));
    }
    let bytes = fs::read(leaf.join(LEAF)).unwrap();
    fs::rename(&back, upper.join("lower")).unwrap();
    bytes
}

#[test]
fn a_copy_stops_at_the_limit_with_an_error_and_keeps_the_source() {
    let root = scratch("long-copy");
    let (top, upper) = long_tree(&root);
    let dest = root.join("dest");
    fs::create_dir(&dest).unwrap();

    let out = run_copy(std::slice::from_ref(&top), &dest, Op::Copy, &CancelFlag::new(), |_| {});

    assert!(
        out.errors.iter().any(|e| e.message().contains("os error 36")),
        "{:?}",
        out.errors
    );
    assert_eq!(leaf_beyond_the_limit(&upper, &root), b"bottom");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_move_to_another_file_system_that_stops_at_the_limit_keeps_the_whole_source() {
    let root = scratch("long-move");
    let shm = Path::new("/dev/shm");
    if !fs::metadata(shm).is_ok_and(|m| m.dev() != fs::metadata(&root).unwrap().dev()) {
        eprintln!("skipped: /dev/shm is not another file system");
        return;
    }
    let far = scratch_in(shm, "mykrut-long");
    let (top, upper) = long_tree(&root);

    let out = run_copy(std::slice::from_ref(&top), &far, Op::Move, &CancelFlag::new(), |_| {});
    let _ = fs::remove_dir_all(&far);

    assert_eq!(out.succeeded, 0, "{out:?}");
    assert!(out.dests.is_empty(), "{out:?}");
    assert!(!out.errors.is_empty());
    assert_eq!(leaf_beyond_the_limit(&upper, &root), b"bottom");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_delete_that_cannot_reach_beyond_the_limit_says_so() {
    let root = scratch("long-delete");
    let (top, upper) = long_tree(&root);

    let out = delete_with_progress(std::slice::from_ref(&top), &CancelFlag::new(), |_| {});

    assert!(out.deleted.is_empty() && !out.errors.is_empty(), "{out:?}");
    assert_eq!(leaf_beyond_the_limit(&upper, &root), b"bottom");
    fs::remove_dir_all(&root).unwrap();
}
