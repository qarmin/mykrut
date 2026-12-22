//! Folders with symlink loops and special files deep inside: copy, move, count and delete finish, copy links as links,
//! fail only the special file and keep the progress within its totals.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::print_stderr)]

use std::{
    cell::RefCell,
    fs,
    os::unix::fs::{FileTypeExt, MetadataExt, symlink},
    path::{Path, PathBuf},
};

mod common;

use common::{scratch, scratch_in};
use mykrut_core::{
    CancelFlag, DeleteProgress, Op, Progress, deep_count, delete_progress::delete_with_progress, run_copy,
};

fn mkfifo(path: &Path) {
    let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
}

/// `d/a.txt`, `d/sub/deep/b.txt`, `d/sub/up -> ..` (a loop back to `d`), `d/self -> self`, `d/sub/deep/pipe` (a FIFO).
fn looped_folder(root: &Path) -> PathBuf {
    let d = root.join("d");
    fs::create_dir_all(d.join("sub/deep")).unwrap();
    fs::write(d.join("a.txt"), b"alpha").unwrap();
    fs::write(d.join("sub/deep/b.txt"), b"beta").unwrap();
    symlink("..", d.join("sub/up")).unwrap();
    symlink("self", d.join("self")).unwrap();
    mkfifo(&d.join("sub/deep/pipe"));
    d
}

fn copy_recording(src: &Path, dest: &Path, op: Op) -> (mykrut_core::CopyOutcome, Vec<Progress>) {
    let events = RefCell::new(Vec::new());
    let out = run_copy(&[src.to_path_buf()], dest, op, &CancelFlag::new(), |p| {
        events.borrow_mut().push(p);
    });
    (out, events.into_inner())
}

fn assert_within_totals(events: &[Progress]) {
    for p in events {
        assert!(p.files_done <= p.files_total, "{p:?}");
        assert!(p.bytes_done <= p.bytes_total, "{p:?}");
    }
}

#[test]
fn a_copy_of_a_looped_folder_copies_the_links_and_fails_only_the_fifo() {
    let root = scratch("loop-copy");
    let d = looped_folder(&root);
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();

    let (out, events) = copy_recording(&d, &dest, Op::Copy);

    let failed: Vec<&Path> = out.errors.iter().map(|e| e.path.as_path()).collect();
    assert_eq!(failed, [d.join("sub/deep/pipe").as_path()], "{out:?}");
    assert_eq!(fs::read(dest.join("d/a.txt")).unwrap(), b"alpha");
    assert_eq!(fs::read(dest.join("d/sub/deep/b.txt")).unwrap(), b"beta");
    assert_eq!(fs::read_link(dest.join("d/sub/up")).unwrap(), Path::new(".."));
    assert_eq!(fs::read_link(dest.join("d/self")).unwrap(), Path::new("self"));
    assert!(!dest.join("d/sub/deep/pipe").exists());
    assert_within_totals(&events);
    // the two files and the two links; the refused FIFO is in neither count
    let last = events.last().unwrap();
    assert_eq!(
        (last.files_done, last.files_total, last.bytes_done),
        (4, 4, 9),
        "{last:?}"
    );
    // the source is untouched
    assert!(
        fs::symlink_metadata(d.join("sub/deep/pipe"))
            .unwrap()
            .file_type()
            .is_fifo()
    );
}

#[test]
fn counting_and_deleting_a_looped_folder_do_not_follow_the_loops() {
    let root = scratch("loop-count");
    let d = looped_folder(&root);
    let stats = deep_count(&d, &CancelFlag::new(), |_| {});
    // a.txt and b.txt (Properties counts regular files); sub and deep
    assert_eq!((stats.files, stats.folders, stats.unreadable), (2, 2, 0), "{stats:?}");

    let events = RefCell::new(Vec::<DeleteProgress>::new());
    let out = delete_with_progress(std::slice::from_ref(&d), &CancelFlag::new(), |p| {
        events.borrow_mut().push(p);
    });
    assert!(out.errors.is_empty(), "{out:?}");
    assert!(!fs::exists(&d).unwrap());
    assert!(fs::read_dir(&root).unwrap().next().is_none());
}

/// A move to another file system copies and deletes; the FIFO cannot be copied, so the source must stay whole.
#[test]
fn a_move_across_file_systems_of_a_folder_with_a_fifo_keeps_the_source() {
    let root = scratch("loop-xmove");
    let shm = Path::new("/dev/shm");
    if !fs::metadata(shm).is_ok_and(|m| m.dev() != fs::metadata(&root).unwrap().dev()) {
        eprintln!("skipped: /dev/shm is not another file system");
        return;
    }
    let other = scratch_in(shm, "mykrut-loop");
    let d = looped_folder(&root);

    let (out, events) = copy_recording(&d, &other, Op::Move);

    assert!(!out.errors.is_empty(), "{out:?}");
    assert!(out.dests.is_empty(), "{out:?}");
    assert_eq!(fs::read(d.join("a.txt")).unwrap(), b"alpha");
    assert_eq!(fs::read(d.join("sub/deep/b.txt")).unwrap(), b"beta");
    assert!(
        fs::symlink_metadata(d.join("sub/deep/pipe"))
            .unwrap()
            .file_type()
            .is_fifo()
    );
    assert_eq!(fs::read_link(d.join("sub/up")).unwrap(), Path::new(".."));
    assert_within_totals(&events);
    fs::remove_dir_all(&other).unwrap();
}
