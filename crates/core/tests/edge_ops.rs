//! Copy and move against unusual destinations on real folders below the workspace `tmp/test_out/`: a destination
//! name that is a symlink (to a file, dangling, to a folder), a file over a folder of the same name and back, names
//! at the length limit, a read-only destination, and a move to another file system (`/dev/shm`) of a tree with an
//! unreadable folder.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::print_stderr)]

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
};

mod common;

use mykrut_core::{CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, run_copy_with};

const NAME_MAX: usize = 255;

use common::{scratch, scratch_in};

fn with(srcs: &[PathBuf], dest: &Path, op: Op, answer: &Conflict) -> CopyOutcome {
    run_copy_with(
        srcs,
        dest,
        op,
        &CancelFlag::new(),
        &PauseFlag::new(),
        |_| answer.clone(),
        |_| {},
    )
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

#[test]
fn overwriting_a_symlink_to_another_file_replaces_the_link_and_leaves_its_target() {
    let root = scratch("over-link");
    let src = root.join("src");
    let dest = root.join("dest");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dest).unwrap();
    fs::write(src.join("a.txt"), b"new").unwrap();
    fs::write(root.join("precious.txt"), b"keep me").unwrap();
    symlink(root.join("precious.txt"), dest.join("a.txt")).unwrap();
    for op in [Op::Copy, Op::Move] {
        let out = with(&[src.join("a.txt")], &dest, op, &Conflict::Overwrite);
        assert_eq!((out.succeeded, out.errors.len()), (1, 0), "{op:?}: {out:?}");
        assert_eq!(fs::read(root.join("precious.txt")).unwrap(), b"keep me", "{op:?}");
        assert!(!is_symlink(&dest.join("a.txt")), "{op:?}");
        assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"new", "{op:?}");
        fs::remove_file(dest.join("a.txt")).unwrap();
        symlink(root.join("precious.txt"), dest.join("a.txt")).unwrap();
        if op == Op::Move {
            break;
        }
    }
}

#[test]
fn overwriting_a_dangling_symlink_creates_nothing_where_it_points() {
    let root = scratch("over-dangling");
    let src = root.join("src");
    let dest = root.join("dest");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dest).unwrap();
    fs::write(src.join("a.txt"), b"new").unwrap();
    symlink(root.join("nowhere.txt"), dest.join("a.txt")).unwrap();
    let out = with(&[src.join("a.txt")], &dest, Op::Copy, &Conflict::Overwrite);
    assert_eq!((out.succeeded, out.errors.len()), (1, 0), "{out:?}");
    assert!(!root.join("nowhere.txt").exists());
    assert!(!is_symlink(&dest.join("a.txt")));
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"new");
}

#[test]
fn a_folder_over_a_symlink_to_a_folder_does_not_merge_into_the_link_target() {
    let root = scratch("over-dir-link");
    let src = root.join("src");
    let dest = root.join("dest");
    let elsewhere = root.join("elsewhere");
    fs::create_dir_all(src.join("d")).unwrap();
    fs::create_dir_all(&dest).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(src.join("d/new.txt"), b"new").unwrap();
    symlink(&elsewhere, dest.join("d")).unwrap();
    let out = with(&[src.join("d")], &dest, Op::Copy, &Conflict::Overwrite);
    assert_eq!((out.succeeded, out.errors.len()), (1, 0), "{out:?}");
    assert!(
        names(&elsewhere).is_empty(),
        "the link's target got {:?}",
        names(&elsewhere)
    );
    assert!(!is_symlink(&dest.join("d")));
    assert_eq!(fs::read(dest.join("d/new.txt")).unwrap(), b"new");
}

#[test]
fn a_file_over_a_folder_of_the_same_name_and_a_folder_over_a_file() {
    let root = scratch("kind-swap");
    let src = root.join("src");
    let dest = root.join("dest");
    fs::create_dir_all(src.join("folder")).unwrap();
    fs::write(src.join("folder/inner.txt"), b"inner").unwrap();
    fs::write(src.join("file"), b"file").unwrap();
    fs::create_dir_all(dest.join("file")).unwrap();
    fs::write(dest.join("file/old.txt"), b"old").unwrap();
    fs::write(dest.join("folder"), b"plain").unwrap();

    let out = with(
        &[src.join("file"), src.join("folder")],
        &dest,
        Op::Copy,
        &Conflict::KeepBoth,
    );
    assert_eq!((out.succeeded, out.errors.len()), (2, 0), "{out:?}");
    assert_eq!(names(&dest), ["file", "file (1)", "folder", "folder (1)"]);
    assert_eq!(fs::read(dest.join("file/old.txt")).unwrap(), b"old");
    assert_eq!(fs::read(dest.join("folder")).unwrap(), b"plain");

    let out = with(
        &[src.join("file"), src.join("folder")],
        &dest,
        Op::Copy,
        &Conflict::Overwrite,
    );
    assert_eq!((out.succeeded, out.errors.len()), (2, 0), "{out:?}");
    assert_eq!(fs::read(dest.join("file")).unwrap(), b"file");
    assert_eq!(fs::read(dest.join("folder/inner.txt")).unwrap(), b"inner");
}

#[test]
fn keep_both_of_a_name_at_the_length_limit_shortens_it_instead_of_failing() {
    let root = scratch("long-name");
    let src = root.join("src");
    let dest = root.join("dest");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dest).unwrap();
    let long = format!("{}.txt", "x".repeat(NAME_MAX - 4));
    fs::write(src.join(&long), b"one").unwrap();
    fs::write(dest.join(&long), b"old").unwrap();
    let out = with(&[src.join(&long)], &dest, Op::Copy, &Conflict::KeepBoth);
    assert_eq!((out.succeeded, out.errors.len()), (1, 0), "{out:?}");
    assert_eq!(fs::read(dest.join(&long)).unwrap(), b"old");
    let made = &out.dests[0].1;
    assert_ne!(made, &dest.join(&long));
    assert!(made.file_name().unwrap().len() <= NAME_MAX);
    assert!(made.to_string_lossy().ends_with(".txt"), "{made:?}");
    assert_eq!(fs::read(made).unwrap(), b"one");
}

#[test]
fn overwriting_a_name_at_the_length_limit_replaces_it() {
    let root = scratch("long-overwrite");
    let src = root.join("src");
    let dest = root.join("dest");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dest).unwrap();
    let long = format!("{}.txt", "y".repeat(NAME_MAX - 4));
    for op in [Op::Copy, Op::Move] {
        fs::write(src.join(&long), b"new").unwrap();
        fs::write(dest.join(&long), b"old").unwrap();
        let out = with(&[src.join(&long)], &dest, op, &Conflict::Overwrite);
        assert_eq!((out.succeeded, out.errors.len()), (1, 0), "{op:?}: {out:?}");
        assert_eq!(fs::read(dest.join(&long)).unwrap(), b"new", "{op:?}");
        assert_eq!(
            names(&dest),
            std::slice::from_ref(&long),
            "{op:?}: a temporary file stayed"
        );
    }
}

#[test]
fn a_copy_into_a_read_only_folder_fails_and_leaves_no_partial_file() {
    let root = scratch("read-only-dest");
    let src = root.join("src");
    let dest = root.join("dest");
    fs::create_dir_all(src.join("d")).unwrap();
    fs::write(src.join("d/a.txt"), b"alpha").unwrap();
    fs::write(src.join("b.txt"), b"beta").unwrap();
    fs::create_dir_all(&dest).unwrap();
    fs::set_permissions(&dest, fs::Permissions::from_mode(0o555)).unwrap();
    let writable_anyway = fs::write(dest.join("probe"), b"").is_ok();
    let out = with(
        &[src.join("d"), src.join("b.txt")],
        &dest,
        Op::Move,
        &Conflict::KeepBoth,
    );
    let left = names(&dest);
    fs::set_permissions(&dest, fs::Permissions::from_mode(0o755)).unwrap();
    if writable_anyway {
        return;
    }
    assert_eq!((out.succeeded, out.errors.len()), (0, 2), "{out:?}");
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(fs::read(src.join("d/a.txt")).unwrap(), b"alpha");
    assert_eq!(fs::read(src.join("b.txt")).unwrap(), b"beta");
}

/// `/dev/shm` when it is another file system than the workspace, else `None` (the test has nothing to check).
fn other_file_system(near: &Path) -> Option<PathBuf> {
    let shm = Path::new("/dev/shm");
    let other = fs::metadata(shm).is_ok_and(|m| m.dev() != fs::metadata(near).unwrap().dev());
    other.then(|| scratch_in(shm, "mykrut-edge"))
}

#[test]
fn a_move_to_another_file_system_keeps_what_could_not_be_read_and_removes_the_rest() {
    let root = scratch("cross-fs-unreadable");
    let Some(far) = other_file_system(&root) else {
        eprintln!("skipped: /dev/shm is not another file system");
        return;
    };
    let d = root.join("d");
    fs::create_dir_all(d.join("open")).unwrap();
    fs::create_dir_all(d.join("locked")).unwrap();
    fs::write(d.join("open/a.txt"), b"alpha").unwrap();
    fs::write(d.join("locked/secret.txt"), b"secret").unwrap();
    fs::write(d.join("top.txt"), b"top").unwrap();
    symlink("top.txt", d.join("link")).unwrap();
    fs::set_permissions(d.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
    let readable_anyway = fs::read_dir(d.join("locked")).is_ok();
    let out = with(std::slice::from_ref(&d), &far, Op::Move, &Conflict::KeepBoth);
    fs::set_permissions(d.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
    let copied_open = fs::read(far.join("d/open/a.txt"));
    let link_target = fs::read_link(far.join("d/link"));
    let _ = fs::remove_dir_all(&far);
    assert_eq!(copied_open.unwrap(), b"alpha");
    assert_eq!(link_target.unwrap(), Path::new("top.txt"));
    if readable_anyway {
        assert_eq!((out.succeeded, out.errors.len()), (1, 0), "{out:?}");
        assert!(!d.exists());
        return;
    }
    assert_eq!(out.succeeded, 0, "{out:?}");
    assert!(!out.errors.is_empty(), "{out:?}");
    assert_eq!(fs::read(d.join("locked/secret.txt")).unwrap(), b"secret");
}

#[test]
fn overwriting_a_hard_link_of_the_source_keeps_the_bytes_and_a_move_skips_it_as_the_same_file() {
    let root = scratch("over-hard-link");
    let src = root.join("src");
    let dest = root.join("dest");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dest).unwrap();
    fs::write(src.join("a.txt"), b"alpha").unwrap();
    fs::hard_link(src.join("a.txt"), dest.join("a.txt")).unwrap();
    let out = with(&[src.join("a.txt")], &dest, Op::Copy, &Conflict::Overwrite);
    assert!(out.errors.is_empty(), "{out:?}");
    assert_eq!(fs::read(src.join("a.txt")).unwrap(), b"alpha");
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"alpha");

    let out = with(&[src.join("a.txt")], &dest, Op::Move, &Conflict::Overwrite);
    assert_eq!((out.skipped, out.errors.len()), (1, 0), "{out:?}");
    assert_eq!(fs::read(src.join("a.txt")).unwrap(), b"alpha");
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"alpha");
}

/// A merge that skipped a file must not delete that file with the source folder.
fn skipped_file_of_a_merged_move_stays_in_the_source(root: &Path, far: &Path) {
    let d = root.join("d");
    fs::create_dir_all(d.join("sub")).unwrap();
    fs::write(d.join("a.txt"), b"mine").unwrap();
    fs::write(d.join("sub/b.txt"), b"beta").unwrap();
    fs::create_dir_all(far.join("d")).unwrap();
    fs::write(far.join("d/a.txt"), b"theirs").unwrap();
    let out = with(std::slice::from_ref(&d), far, Op::Move, &Conflict::Skip);
    assert!(out.errors.is_empty(), "{out:?}");
    assert_eq!(fs::read(far.join("d/a.txt")).unwrap(), b"theirs");
    assert_eq!(fs::read(far.join("d/sub/b.txt")).unwrap(), b"beta");
    assert_eq!(
        fs::read(d.join("a.txt")).unwrap(),
        b"mine",
        "the skipped file is gone: {out:?}"
    );
}

#[test]
fn a_merged_move_keeps_skipped_files_on_one_file_system_and_across_two() {
    let root = scratch("merge-skip");
    let near = root.join("near");
    fs::create_dir_all(&near).unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    skipped_file_of_a_merged_move_stays_in_the_source(&src, &near);
    let Some(far) = other_file_system(&root) else {
        eprintln!("skipped: /dev/shm is not another file system");
        return;
    };
    let src2 = root.join("src2");
    fs::create_dir_all(&src2).unwrap();
    skipped_file_of_a_merged_move_stays_in_the_source(&src2, &far);
    let _ = fs::remove_dir_all(&far);
}

#[test]
fn a_move_out_of_a_read_only_folder_to_another_file_system_copies_nothing() {
    let root = scratch("cross-fs-read-only-source");
    let Some(far) = other_file_system(&root) else {
        eprintln!("skipped: /dev/shm is not another file system");
        return;
    };
    let locked = root.join("locked");
    fs::create_dir_all(locked.join("d")).unwrap();
    fs::write(locked.join("a.txt"), b"alpha").unwrap();
    fs::write(locked.join("d/b.txt"), b"beta").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let writable_anyway = fs::write(locked.join("probe"), b"").is_ok();
    let out = with(
        &[locked.join("a.txt"), locked.join("d")],
        &far,
        Op::Move,
        &Conflict::KeepBoth,
    );
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let landed = names(&far);
    let _ = fs::remove_dir_all(&far);
    if writable_anyway {
        return;
    }
    assert_eq!((out.succeeded, out.errors.len()), (0, 2), "{out:?}");
    assert!(landed.is_empty(), "copied although the sources stay: {landed:?}");
    assert_eq!(names(&locked), ["a.txt", "d"]);
}
