//! Folders that disappear, move or lock while a copy or move runs (another program deletes the destination, renames
//! the source, makes the destination read-only): the run ends with errors instead of hanging or panicking, nothing is
//! lost, and the outcome does not claim what did not arrive.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::print_stderr)]

use std::{
    cell::Cell,
    collections::BTreeSet,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

mod common;

use common::scratch;
use mykrut_core::{CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, run_copy_with};

/// Larger than one copy chunk, so every file sends a progress event of its own.
const BIG: usize = (4 << 20) + 4096;
const FILES: u8 = 5;

fn contents(seed: u8) -> Vec<u8> {
    (0..BIG)
        .map(|i| (i as u8).wrapping_mul(29).wrapping_add(seed))
        .collect()
}

fn folder(root: &Path) -> PathBuf {
    let d = root.join("d");
    fs::create_dir_all(&d).unwrap();
    for i in 0..FILES {
        fs::write(d.join(format!("f{i}.bin")), contents(i)).unwrap();
    }
    d
}

/// Runs `op` of `src` into `dest`; `once` runs a single time when the first file is done.
fn run_with_event(src: &Path, dest: &Path, op: Op, once: impl Fn()) -> CopyOutcome {
    let fired = Cell::new(false);
    run_copy_with(
        &[src.to_path_buf()],
        dest,
        op,
        &CancelFlag::new(),
        &PauseFlag::new(),
        |_| Conflict::KeepBoth,
        |p| {
            if p.files_done >= 1 && !fired.replace(true) {
                once();
            }
        },
    )
}

/// The names of the files `f*.bin` below `dir` (recursively) whose contents are whole.
fn whole_files(dir: &Path) -> BTreeSet<String> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let seed: u8 = name.strip_prefix('f')?.strip_suffix(".bin")?.parse().ok()?;
            (fs::read(e.path()).ok()? == contents(seed)).then_some(name)
        })
        .collect()
}

fn every_name() -> BTreeSet<String> {
    (0..FILES).map(|i| format!("f{i}.bin")).collect()
}

#[test]
fn a_destination_folder_deleted_during_a_copy_ends_the_run_with_errors() {
    let root = scratch("vanish-dest");
    let src = folder(&root);
    let dest = root.join("dest");
    fs::create_dir_all(&dest).unwrap();
    let copied = dest.join("d");
    let outcome = run_with_event(&src, &dest, Op::Copy, || fs::remove_dir_all(&copied).unwrap());
    eprintln!("{outcome:?}");
    assert_eq!(
        outcome.errors.len(),
        1,
        "one error for the lost folder: {:?}",
        outcome.errors
    );
    assert_eq!(outcome.errors[0].path, copied);
    assert!(!copied.exists(), "not created again");
    assert_eq!(whole_files(&src), every_name(), "the source is untouched");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_source_folder_renamed_during_a_cross_fs_move_loses_nothing() {
    let shm = Path::new("/dev/shm");
    let root = scratch("vanish-src");
    let src = folder(&root);
    let dest = common::scratch_in(shm, "mykrut-vanish");
    let renamed = root.join("renamed");
    let outcome = run_with_event(&src, &dest, Op::Move, || fs::rename(&src, &renamed).unwrap());
    eprintln!("{outcome:?}");
    let moved = whole_files(&dest);
    let kept = whole_files(&renamed);
    eprintln!("moved {moved:?} kept {kept:?}");
    assert_eq!(&moved | &kept, every_name(), "every file is somewhere whole");
    assert_eq!(
        outcome.errors.len(),
        1,
        "one error for the moved source: {:?}",
        outcome.errors
    );
    assert_eq!(outcome.errors[0].path, src);
    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(&dest).unwrap();
}

#[test]
fn a_destination_folder_replaced_by_a_file_during_a_copy_is_not_written_through() {
    let root = scratch("vanish-replace");
    let src = folder(&root);
    let dest = root.join("dest");
    fs::create_dir_all(&dest).unwrap();
    let copied = dest.join("d");
    let outcome = run_with_event(&src, &dest, Op::Copy, || {
        fs::remove_dir_all(&copied).unwrap();
        fs::write(&copied, b"someone else's file").unwrap();
    });
    eprintln!("{outcome:?}");
    assert_eq!(outcome.errors.len(), 1, "{:?}", outcome.errors);
    assert_eq!(
        fs::read(&copied).unwrap(),
        b"someone else's file",
        "the other program's file is kept"
    );
    assert_eq!(whole_files(&src), every_name());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_merge_target_deleted_during_a_move_keeps_the_rest_of_the_source() {
    let root = scratch("vanish-merge");
    let src = folder(&root);
    let dest = root.join("dest");
    let target = dest.join("d");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("there-before.txt"), b"old").unwrap();
    let outcome = run_with_event(&src, &dest, Op::Move, || fs::remove_dir_all(&target).unwrap());
    eprintln!("{outcome:?}");
    let kept = whole_files(&src);
    assert!(
        !kept.is_empty(),
        "the event came after the first file, so files were left"
    );
    assert_eq!(outcome.errors.len(), 1, "{:?}", outcome.errors);
    assert_eq!(outcome.errors[0].path, target);
    assert!(
        outcome.dests.is_empty(),
        "the source folder stays, so it is not claimed as moved"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_destination_folder_made_read_only_during_a_copy_gives_one_error() {
    let root = scratch("vanish-readonly");
    let src = folder(&root);
    let dest = root.join("dest");
    fs::create_dir_all(&dest).unwrap();
    let copied = dest.join("d");
    let outcome = run_with_event(&src, &dest, Op::Copy, || {
        fs::set_permissions(&copied, fs::Permissions::from_mode(0o555)).unwrap();
    });
    eprintln!("{outcome:?}");
    fs::set_permissions(&copied, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(outcome.errors.len(), 1, "{:?}", outcome.errors);
    assert_eq!(outcome.errors[0].path, copied, "the locked folder, not each file");
    assert_eq!(whole_files(&src), every_name());
    fs::remove_dir_all(&root).unwrap();
}
