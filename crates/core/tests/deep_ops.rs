//! A folder nested about 2000 levels deep (short names, the whole path still under `PATH_MAX`) copied, moved to
//! another file system, counted and deleted on a thread with the 2 MiB stack of `std::thread::spawn`, where the app
//! runs its transfers: a recursion per level must not overflow it.
#![allow(clippy::unwrap_used, clippy::print_stderr)]

mod common;

use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use common::{scratch, scratch_in};
use mykrut_core::{CancelFlag, Op, deep_count, delete_with_progress, run_copy};

/// The stack of a thread from `std::thread::spawn` (unless `RUST_MIN_STACK` says otherwise).
const SPAWN_STACK: usize = 2 << 20;
/// Path bytes below the scratch folder: two per level ("d/").
const PATH_BUDGET: usize = 3900;

/// `d/d/.../d/leaf.txt` as deep as fits below `root` within `PATH_MAX`.
fn deep_tree(root: &Path) -> (PathBuf, usize) {
    let levels = (PATH_BUDGET - root.as_os_str().len()) / 2;
    let mut deepest = root.to_path_buf();
    for _ in 0..levels {
        deepest.push("d");
    }
    fs::create_dir_all(&deepest).unwrap();
    fs::write(deepest.join("leaf.txt"), b"bottom").unwrap();
    (root.join("d"), levels)
}

fn on_small_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(SPAWN_STACK)
        .spawn(work)
        .unwrap()
        .join()
        .unwrap()
}

fn leaf_of(top: &Path, levels: usize) -> PathBuf {
    let mut leaf = top.to_path_buf();
    for _ in 1..levels {
        leaf.push("d");
    }
    leaf.join("leaf.txt")
}

#[test]
fn a_very_deep_folder_is_copied_counted_and_deleted_on_a_spawned_threads_stack() {
    let root = scratch("deep");
    let (src, levels) = deep_tree(&root.join("src").tap_mkdir());
    let dest = root.join("dest").tap_mkdir();

    let (from, to) = (src, dest.clone());
    let out = on_small_stack(move || run_copy(&[from], &to, Op::Copy, &CancelFlag::new(), |_| {}));
    assert!(out.errors.is_empty() && out.succeeded == 1, "{out:?}");
    assert_eq!(fs::read(leaf_of(&dest.join("d"), levels)).unwrap(), b"bottom");

    let top = dest.join("d");
    let stats = on_small_stack(move || deep_count(&top, &CancelFlag::new(), |_| {}));
    assert_eq!(stats.files, 1, "{stats:?}");

    let gone = vec![dest.join("d")];
    let deleted = on_small_stack(move || delete_with_progress(&gone, &CancelFlag::new(), |_| {}));
    assert!(deleted.errors.is_empty(), "{deleted:?}");
    assert!(!dest.join("d").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_very_deep_folder_moves_to_another_file_system_on_a_spawned_threads_stack() {
    let root = scratch("deep-move");
    let shm = Path::new("/dev/shm");
    if !fs::metadata(shm).is_ok_and(|m| m.dev() != fs::metadata(&root).unwrap().dev()) {
        eprintln!("skipped: /dev/shm is not another file system");
        return;
    }
    let far = scratch_in(shm, "mykrut-deep");
    // the same depth on both sides, so the copy stays under PATH_MAX where the longer root is
    let budget_root = if far.as_os_str().len() > root.as_os_str().len() {
        &far
    } else {
        &root
    };
    let levels = (PATH_BUDGET - budget_root.as_os_str().len()) / 2 - 2;
    let src_root = root.join("s").tap_mkdir();
    let mut deepest = src_root.clone();
    for _ in 0..levels {
        deepest.push("d");
    }
    fs::create_dir_all(&deepest).unwrap();
    fs::write(deepest.join("leaf.txt"), b"bottom").unwrap();

    let (from, to) = (src_root.join("d"), far.clone());
    let out = on_small_stack(move || run_copy(&[from], &to, Op::Move, &CancelFlag::new(), |_| {}));
    let landed = fs::read(leaf_of(&far.join("d"), levels));
    let _ = fs::remove_dir_all(&far);
    assert!(out.errors.is_empty() && out.succeeded == 1, "{out:?}");
    assert_eq!(landed.unwrap(), b"bottom");
    assert!(!src_root.join("d").exists());
    let _ = fs::remove_dir_all(&root);
}

trait TapMkdir {
    fn tap_mkdir(self) -> Self;
}

impl TapMkdir for PathBuf {
    fn tap_mkdir(self) -> Self {
        fs::create_dir_all(&self).unwrap();
        self
    }
}
