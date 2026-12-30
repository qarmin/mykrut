//! Source files that another program turns into something else while a copy runs (a pipe, a link, a folder): each
//! is copied as what it is when its turn comes (a pipe is refused, not waited on), never as the file it was.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::print_stderr)]

use std::{
    cell::RefCell,
    ffi::CString,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

mod common;

use common::scratch;
use mykrut_core::{CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, run_copy_with};

/// Larger than one copy chunk, so every file sends a progress event of its own.
const BIG: usize = (4 << 20) + 4096;
const FILES: u8 = 5;
/// Far longer than the copy of a few megabytes takes: past it the copy hangs.
const HANG: Duration = Duration::from_secs(30);
const SECRET: &[u8] = b"a file outside the copied folder";

fn folder(root: &Path) -> PathBuf {
    let d = root.join("d");
    fs::create_dir_all(&d).unwrap();
    for i in 0..FILES {
        fs::write(d.join(format!("f{i}.bin")), vec![i; BIG]).unwrap();
    }
    d
}

/// Copies `src` into `dest` on another thread; when the first file is done, `change` gets the first source file not
/// copied yet. Panics when the copy does not end.
fn copy_changing(src: &Path, dest: &Path, change: fn(&Path)) -> (CopyOutcome, PathBuf) {
    let (src, dest) = (src.to_path_buf(), dest.to_path_buf());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let changed = RefCell::new(None);
        let copied = dest.join("d");
        let outcome = run_copy_with(
            std::slice::from_ref(&src),
            &dest,
            Op::Copy,
            &CancelFlag::new(),
            &PauseFlag::new(),
            |_| Conflict::KeepBoth,
            |p| {
                if p.files_done >= 1 && changed.borrow().is_none() {
                    let next = (0..FILES)
                        .map(|i| format!("f{i}.bin"))
                        .find(|name| !copied.join(name).exists())
                        .unwrap();
                    let path = src.join(next);
                    change(&path);
                    *changed.borrow_mut() = Some(path);
                }
            },
        );
        tx.send((outcome, changed.take().unwrap())).unwrap();
    });
    rx.recv_timeout(HANG).expect("the copy hangs")
}

/// Runs the copy with `change` and returns its outcome, the changed source and its name in the copy.
fn run(name: &str, change: fn(&Path)) -> (CopyOutcome, PathBuf, PathBuf, PathBuf) {
    let root = scratch(name);
    let src = folder(&root);
    let dest = root.join("dest");
    fs::create_dir_all(&dest).unwrap();
    fs::write(root.join("secret.txt"), SECRET).unwrap();
    let (outcome, changed) = copy_changing(&src, &dest, change);
    eprintln!("{outcome:?}");
    let copied = dest.join("d").join(changed.file_name().unwrap());
    let others = fs::read_dir(dest.join("d"))
        .unwrap()
        .filter(|e| e.as_ref().unwrap().path() != copied)
        .count();
    assert_eq!(others, usize::from(FILES) - 1, "the other files are copied");
    (outcome, changed, copied, root)
}

#[test]
fn a_source_file_replaced_by_a_pipe_is_not_waited_on() {
    let (outcome, changed, copied, root) = run("morph-fifo", |path| {
        fs::remove_file(path).unwrap();
        let c = CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    });
    assert_eq!(outcome.errors.len(), 1, "{:?}", outcome.errors);
    assert_eq!(outcome.errors[0].path, changed);
    assert!(fs::symlink_metadata(&copied).is_err(), "nothing under its name");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_source_file_replaced_by_a_link_is_copied_as_the_link() {
    let (outcome, _, copied, root) = run("morph-link", |path| {
        fs::remove_file(path).unwrap();
        std::os::unix::fs::symlink(path.parent().unwrap().parent().unwrap().join("secret.txt"), path).unwrap();
    });
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert!(fs::symlink_metadata(&copied).unwrap().file_type().is_symlink());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_source_file_replaced_by_a_folder_is_copied_as_the_folder() {
    let (outcome, _, copied, root) = run("morph-dir", |path| {
        fs::remove_file(path).unwrap();
        fs::create_dir(path).unwrap();
        fs::write(path.join("inside.txt"), SECRET).unwrap();
    });
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert_eq!(fs::read(copied.join("inside.txt")).unwrap(), SECRET);
    fs::remove_dir_all(&root).unwrap();
}
