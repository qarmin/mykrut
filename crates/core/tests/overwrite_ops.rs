//! Replacing existing entries on real folders below the workspace `tmp/test_out/`: the old file survives a cancelled
//! or failed copy, and files, folders and symlinks replace each other.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use mykrut_core::{CancelFlag, Conflict, Op, PauseFlag, run_copy_with};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn scratch(name: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test_out/core_it");
    fs::create_dir_all(&root).unwrap();
    let dir = root
        .canonicalize()
        .unwrap()
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn overwrite(src: &Path, dest_dir: &Path, op: Op) -> mykrut_core::CopyOutcome {
    run_copy_with(
        &[src.to_path_buf()],
        dest_dir,
        op,
        &CancelFlag::new(),
        &PauseFlag::new(),
        |_| Conflict::Overwrite,
        |_| {},
    )
}

#[test]
fn a_cancelled_overwrite_keeps_the_old_file_and_leaves_no_part_file() {
    let root = scratch("ow-cancel");
    let src = root.join("big.bin");
    fs::write(&src, vec![7u8; 32 << 20]).unwrap();
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("big.bin"), b"old").unwrap();
    let cancel = CancelFlag::new();
    let out = run_copy_with(
        std::slice::from_ref(&src),
        &dest,
        Op::Copy,
        &cancel,
        &PauseFlag::new(),
        |_| Conflict::Overwrite,
        |p| {
            if p.bytes_done > 0 && p.bytes_done < p.bytes_total {
                cancel.cancel();
            }
        },
    );
    assert!(out.cancelled, "{out:?}");
    assert_eq!(fs::read(dest.join("big.bin")).unwrap(), b"old");
    assert_eq!(names(&dest), ["big.bin"]);
}

#[test]
fn an_overwrite_from_an_unreadable_source_keeps_the_old_file() {
    let root = scratch("ow-unreadable");
    let src = root.join("locked.txt");
    fs::write(&src, b"secret").unwrap();
    fs::set_permissions(&src, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&src).is_ok() {
        // root reads it anyway; nothing to check
        return;
    }
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("locked.txt"), b"old").unwrap();
    let out = overwrite(&src, &dest, Op::Copy);
    fs::set_permissions(&src, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(out.errors.len(), 1, "{out:?}");
    assert_eq!(fs::read(dest.join("locked.txt")).unwrap(), b"old");
    assert_eq!(names(&dest), ["locked.txt"]);
}

#[test]
fn a_copied_file_replaces_a_file_a_folder_and_a_symlink() {
    let root = scratch("ow-kinds");
    let src = root.join("x");
    fs::write(&src, b"new").unwrap();
    for (kind, make) in [
        ("file", (|p: &Path| fs::write(p, b"old").unwrap()) as fn(&Path)),
        ("folder", |p: &Path| {
            fs::create_dir(p).unwrap();
            fs::write(p.join("inner"), b"old").unwrap();
        }),
        ("symlink", |p: &Path| symlink("/nonexistent-target", p).unwrap()),
    ] {
        let dest = root.join(kind);
        fs::create_dir(&dest).unwrap();
        make(&dest.join("x"));
        let out = overwrite(&src, &dest, Op::Copy);
        assert_eq!(out.succeeded, 1, "{kind}: {out:?}");
        let meta = fs::symlink_metadata(dest.join("x")).unwrap();
        assert!(meta.is_file(), "{kind}");
        assert_eq!(fs::read(dest.join("x")).unwrap(), b"new", "{kind}");
        assert_eq!(names(&dest), ["x"], "{kind}");
    }
}

#[test]
fn a_moved_file_or_folder_replaces_what_is_there() {
    let root = scratch("ow-move");
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();

    let file = root.join("f");
    fs::write(&file, b"new").unwrap();
    fs::write(dest.join("f"), b"old").unwrap();
    let out = overwrite(&file, &dest, Op::Move);
    assert_eq!(out.succeeded, 1, "{out:?}");
    assert_eq!(fs::read(dest.join("f")).unwrap(), b"new");
    assert!(!file.exists());

    let folder = root.join("g");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("inner"), b"new").unwrap();
    fs::write(dest.join("g"), b"old file").unwrap();
    let out = overwrite(&folder, &dest, Op::Move);
    assert_eq!(out.succeeded, 1, "{out:?}");
    assert_eq!(fs::read(dest.join("g/inner")).unwrap(), b"new");
    assert!(!folder.exists());
    assert_eq!(names(&dest), ["f", "g"]);
}

#[test]
fn a_copy_bigger_than_the_free_space_is_refused_before_writing() {
    let root = scratch("no-space");
    let src = root.join("huge.img");
    let free = mykrut_core::disk_space::query(&root).unwrap().free;
    let file = fs::File::create(&src).unwrap();
    // sparse, so it takes no space itself
    if file.set_len(free.saturating_mul(2).max(1 << 30)).is_err() {
        return;
    }
    drop(file);
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    let cancel = CancelFlag::new();
    let out = run_copy_with(
        std::slice::from_ref(&src),
        &dest,
        Op::Copy,
        &cancel,
        &PauseFlag::new(),
        |_| Conflict::Skip,
        |p| {
            if p.bytes_done > 0 {
                cancel.cancel();
            }
        },
    );
    let _ = fs::remove_file(&src);
    if out.errors.is_empty() {
        // a file system that reflinks a copy (btrfs, XFS) needs no space for it
        assert!(out.cancelled || out.succeeded == 1, "{out:?}");
        return;
    }
    assert!(out.errors[0].message.contains("not enough free space"), "{out:?}");
    assert_eq!(names(&dest), Vec::<String>::new());
}
