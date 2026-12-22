//! Extended attributes travel with copies and moves across file systems, also on read-only files and folders.
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::{
    ffi::CString,
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use mykrut_core::{CancelFlag, Conflict, Op, PauseFlag, run_copy_with};

const ORIGIN: &str = "user.xdg.origin.url";
const TAGS: &str = "user.xdg.tags";
const READ_ONLY_FILE: u32 = 0o444;
const READ_ONLY_DIR: u32 = 0o555;
const OWNER_RWX: u32 = 0o700;

static NEXT: AtomicU64 = AtomicU64::new(0);

fn scratch_in(root: &Path, name: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = root.join(format!("{name}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn scratch(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test_out/core_it");
    fs::create_dir_all(&root).unwrap();
    scratch_in(&root.canonicalize().unwrap(), name)
}

fn c_path(p: &Path) -> CString {
    CString::new(p.as_os_str().as_bytes()).unwrap()
}

fn set(p: &Path, name: &str, value: &[u8]) -> bool {
    let name = CString::new(name).unwrap();
    // SAFETY: NUL-terminated path and name, value pointer and length from one slice.
    unsafe { libc::setxattr(c_path(p).as_ptr(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0) == 0 }
}

fn get(p: &Path, name: &str) -> Option<Vec<u8>> {
    let name = CString::new(name).unwrap();
    let mut buf = vec![0_u8; 4096];
    // SAFETY: NUL-terminated path and name, buffer pointer and its length.
    let n = unsafe { libc::getxattr(c_path(p).as_ptr(), name.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
    buf.truncate(usize::try_from(n).ok()?);
    Some(buf)
}

/// `d/` (read-only, tagged) holding `doc.txt` (read-only, origin + tags); `None` when the file system takes no
/// `user.*` attributes.
fn tagged_tree(root: &Path) -> Option<PathBuf> {
    let d = root.join("d");
    fs::create_dir(&d).unwrap();
    let doc = d.join("doc.txt");
    fs::write(&doc, b"text").unwrap();
    if !set(&doc, ORIGIN, b"https://example.org/doc.txt") {
        return None;
    }
    assert!(set(&doc, TAGS, b"work"));
    assert!(set(&d, TAGS, b"folder"));
    fs::set_permissions(&doc, fs::Permissions::from_mode(READ_ONLY_FILE)).unwrap();
    fs::set_permissions(&d, fs::Permissions::from_mode(READ_ONLY_DIR)).unwrap();
    Some(d)
}

fn assert_tagged(d: &Path) {
    let doc = d.join("doc.txt");
    assert_eq!(get(&doc, ORIGIN).as_deref(), Some(&b"https://example.org/doc.txt"[..]));
    assert_eq!(get(&doc, TAGS).as_deref(), Some(&b"work"[..]));
    assert_eq!(get(d, TAGS).as_deref(), Some(&b"folder"[..]));
    assert_eq!(fs::metadata(&doc).unwrap().mode() & 0o777, READ_ONLY_FILE);
    assert_eq!(fs::metadata(d).unwrap().mode() & 0o777, READ_ONLY_DIR);
}

fn unlock_and_remove(dir: &Path) {
    for p in [dir.join("d"), dir.join("out/d")] {
        let _ = fs::set_permissions(p, fs::Permissions::from_mode(OWNER_RWX));
    }
    let _ = fs::remove_dir_all(dir);
}

fn run(src: &Path, dest: &Path, op: Op) {
    let outcome = run_copy_with(
        &[src.to_path_buf()],
        dest,
        op,
        &CancelFlag::new(),
        &PauseFlag::new(),
        |_| Conflict::Skip,
        |_| {},
    );
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
}

#[test]
fn a_copy_keeps_extended_attributes_of_read_only_files_and_folders() {
    let root = scratch("xattr-copy");
    let Some(d) = tagged_tree(&root) else {
        eprintln!("skipped: no user xattrs on {}", root.display());
        return;
    };
    let out = root.join("out");
    fs::create_dir(&out).unwrap();
    run(&d, &out, Op::Copy);
    assert_tagged(&out.join("d"));
    unlock_and_remove(&root);
}

#[test]
fn a_move_to_another_file_system_keeps_extended_attributes() {
    let root = scratch("xattr-move");
    let shm = Path::new("/dev/shm");
    if fs::metadata(shm).map_or(true, |m| m.dev() == fs::metadata(&root).unwrap().dev()) {
        eprintln!("skipped: /dev/shm is not another file system");
        return;
    }
    let far = scratch_in(shm, "mykrut-xattr-move");
    let Some(d) = tagged_tree(&root) else {
        eprintln!("skipped: no user xattrs on {}", root.display());
        return;
    };
    if !set(&far, TAGS, b"probe") {
        eprintln!("skipped: no user xattrs on /dev/shm");
        unlock_and_remove(&root);
        return;
    }
    let out = far.join("out");
    fs::create_dir(&out).unwrap();
    run(&d, &out, Op::Move);
    assert!(!d.exists());
    assert_tagged(&out.join("d"));
    unlock_and_remove(&far);
    unlock_and_remove(&root);
}
