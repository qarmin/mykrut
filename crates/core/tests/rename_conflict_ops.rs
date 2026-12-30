//! The Rename answer of a conflict (`Conflict::RenameTo`) on real folders below the workspace `tmp/test_out/`.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::{
    cell::RefCell,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use mykrut_core::{CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, run_copy_with};

fn scratch(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test_out/core_rename_conflict");
    fs::create_dir_all(&root).unwrap();
    let dir = root
        .canonicalize()
        .unwrap()
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("dest")).unwrap();
    fs::write(dir.join("src/a.txt"), b"new").unwrap();
    fs::write(dir.join("dest/a.txt"), b"old").unwrap();
    dir
}

/// Runs `op` of `src/a.txt` into `dest`, answering each asked path from `answers` in turn; returns the asked paths.
fn run(dir: &Path, op: Op, answers: &[Conflict]) -> (CopyOutcome, Vec<PathBuf>) {
    let asked = RefCell::new(Vec::new());
    let outcome = run_copy_with(
        &[dir.join("src/a.txt")],
        &dir.join("dest"),
        op,
        &CancelFlag::new(),
        &PauseFlag::new(),
        |path| {
            let mut asked = asked.borrow_mut();
            asked.push(path.to_path_buf());
            answers[asked.len() - 1].clone()
        },
        |_| {},
    );
    (outcome, asked.into_inner())
}

fn rename_to(name: &str) -> Conflict {
    Conflict::RenameTo(OsString::from(name))
}

#[test]
fn a_copy_or_move_renamed_in_the_conflict_goes_under_the_typed_name_and_the_old_file_stays() {
    for op in [Op::Copy, Op::Move] {
        let dir = scratch(&format!("renamed-{op:?}"));
        let (out, asked) = run(&dir, op, &[rename_to("b.txt")]);
        assert_eq!(out.succeeded, 1, "{out:?}");
        assert_eq!(asked, [dir.join("dest/a.txt")]);
        assert_eq!(out.dests, [(dir.join("src/a.txt"), dir.join("dest/b.txt"))]);
        assert_eq!(fs::read(dir.join("dest/b.txt")).unwrap(), b"new");
        assert_eq!(fs::read(dir.join("dest/a.txt")).unwrap(), b"old");
        assert_eq!(dir.join("src/a.txt").exists(), op == Op::Copy);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_typed_name_that_is_taken_too_is_asked_about_again() {
    let dir = scratch("taken");
    fs::write(dir.join("dest/b.txt"), b"other").unwrap();
    let (out, asked) = run(&dir, Op::Copy, &[rename_to("b.txt"), Conflict::Skip]);
    assert_eq!((out.succeeded, out.skipped), (0, 1), "{out:?}");
    assert_eq!(asked, [dir.join("dest/a.txt"), dir.join("dest/b.txt")]);
    assert_eq!(fs::read(dir.join("dest/b.txt")).unwrap(), b"other");

    let (out, _) = run(&dir, Op::Copy, &[rename_to("b.txt"), rename_to("c.txt")]);
    assert_eq!(out.succeeded, 1, "{out:?}");
    assert_eq!(fs::read(dir.join("dest/c.txt")).unwrap(), b"new");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_invalid_typed_name_fails_the_item_and_writes_nothing() {
    let dir = scratch("invalid");
    for name in ["", "..", "sub/b.txt"] {
        let (out, _) = run(&dir, Op::Move, &[rename_to(name)]);
        assert_eq!((out.succeeded, out.errors.len()), (0, 1), "{name:?}: {out:?}");
    }
    assert_eq!(fs::read_dir(dir.join("dest")).unwrap().count(), 1);
    assert!(dir.join("src/a.txt").exists());
    fs::remove_dir_all(dir).unwrap();
}
