//! Copy and move on real folders below the workspace `tmp/test_out/`: folders into themselves, the same file reached
//! through another path, cancel inside a large file, metadata, symlinks, special and unreadable files.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::{
    cell::RefCell,
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime},
};

use mykrut_core::{CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, Progress, run_copy, run_copy_with};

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

/// A folder `d` with `a.txt` and `sub/b.txt`.
fn sample_folder(root: &Path) -> PathBuf {
    let d = root.join("d");
    fs::create_dir_all(d.join("sub")).unwrap();
    fs::write(d.join("a.txt"), b"alpha").unwrap();
    fs::write(d.join("sub/b.txt"), b"beta").unwrap();
    d
}

#[test]
fn a_folder_is_not_copied_or_moved_into_itself_or_its_child() {
    let root = scratch("into-itself");
    let d = sample_folder(&root);
    for (dest, op) in [
        (d.clone(), Op::Copy),
        (d.join("sub"), Op::Copy),
        (d.join("sub"), Op::Move),
    ] {
        let out = with(std::slice::from_ref(&d), &dest, op, &Conflict::KeepBoth);
        assert_eq!(
            (out.succeeded, out.errors.len()),
            (0, 1),
            "{op:?} into {dest:?}: {out:?}"
        );
    }
    assert_eq!(names(&d), ["a.txt", "sub"]);
    assert_eq!(names(&d.join("sub")), ["b.txt"]);
}

#[test]
fn pasting_a_folder_into_its_own_parent_copies_beside_it_and_moving_does_nothing() {
    let root = scratch("own-parent");
    let d = sample_folder(&root);
    let out = with(std::slice::from_ref(&d), &root, Op::Copy, &Conflict::Overwrite);
    assert_eq!(out.succeeded, 1, "{out:?}");
    assert_eq!(names(&root), ["d", "d (1)"]);
    assert_eq!(
        names(&d),
        ["a.txt", "sub"],
        "the original gained no copies of its own files"
    );
    assert_eq!(fs::read(root.join("d (1)/sub/b.txt")).unwrap(), b"beta");

    for answer in [Conflict::Skip, Conflict::Overwrite, Conflict::KeepBoth] {
        let out = with(std::slice::from_ref(&d), &root, Op::Move, &answer);
        assert_eq!(out.succeeded, 0, "{answer:?}: {out:?}");
        assert_eq!(names(&d), ["a.txt", "sub"], "{answer:?} lost the folder");
        assert_eq!(fs::read(d.join("sub/b.txt")).unwrap(), b"beta");
    }
}

#[test]
fn overwriting_the_same_file_reached_through_a_symlinked_folder_keeps_it() {
    let root = scratch("same-file");
    let d = sample_folder(&root);
    let link = root.join("link");
    symlink(&d, &link).unwrap();
    for op in [Op::Copy, Op::Move] {
        with(&[d.join("a.txt")], &link, op, &Conflict::Overwrite);
        assert_eq!(fs::read(d.join("a.txt")).unwrap(), b"alpha", "{op:?}");
    }
    with(std::slice::from_ref(&d), &root, Op::Move, &Conflict::Overwrite);
    with(&[link.join("sub")], &d, Op::Move, &Conflict::Overwrite);
    assert_eq!(fs::read(d.join("sub/b.txt")).unwrap(), b"beta");
}

#[test]
fn cancel_inside_a_large_file_leaves_no_partial_file_and_no_success() {
    let root = scratch("cancel-big");
    let src = root.join("big.bin");
    fs::write(&src, vec![7u8; 32 << 20]).unwrap();
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    let cancel = CancelFlag::new();
    let out = run_copy(std::slice::from_ref(&src), &dest, Op::Copy, &cancel, |p| {
        if p.bytes_done > 0 && p.bytes_done < p.bytes_total {
            cancel.cancel();
        }
    });
    assert!(out.cancelled);
    assert_eq!(out.succeeded, 0, "{out:?}");
    assert!(out.dests.is_empty());
    assert_eq!(names(&dest), Vec::<String>::new());
}

#[test]
fn a_copy_keeps_contents_mode_and_modification_time() {
    let root = scratch("meta");
    let src = root.join("tool.sh");
    let data: Vec<u8> = (0..(5u32 << 20) + 123).map(|i| (i % 251) as u8).collect();
    fs::write(&src, &data).unwrap();
    fs::set_permissions(&src, fs::Permissions::from_mode(0o750)).unwrap();
    let mtime = SystemTime::UNIX_EPOCH + Duration::from_hours(400_000);
    fs::File::options()
        .write(true)
        .open(&src)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    let last = RefCell::new(None::<Progress>);
    let out = run_copy(std::slice::from_ref(&src), &dest, Op::Copy, &CancelFlag::new(), |p| {
        *last.borrow_mut() = Some(p);
    });
    assert_eq!(out.succeeded, 1, "{out:?}");
    let copy = dest.join("tool.sh");
    assert!(fs::read(&copy).unwrap() == data);
    let meta = fs::metadata(&copy).unwrap();
    assert_eq!(meta.mode() & 0o777, 0o750);
    assert_eq!(meta.modified().unwrap(), mtime);
    let last = last.into_inner().unwrap();
    assert_eq!((last.bytes_done, last.files_done), (data.len() as u64, 1));
}

#[test]
fn symlinks_are_copied_as_links_also_dangling_ones() {
    let root = scratch("links");
    let d = root.join("d");
    fs::create_dir(&d).unwrap();
    fs::write(d.join("target.txt"), b"t").unwrap();
    symlink("target.txt", d.join("rel")).unwrap();
    symlink("missing", d.join("dangling")).unwrap();
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    let out = with(std::slice::from_ref(&d), &dest, Op::Copy, &Conflict::KeepBoth);
    assert!(out.errors.is_empty(), "{out:?}");
    assert_eq!(fs::read_link(dest.join("d/rel")).unwrap(), Path::new("target.txt"));
    assert_eq!(fs::read_link(dest.join("d/dangling")).unwrap(), Path::new("missing"));
    assert_eq!(fs::read(dest.join("d/rel")).unwrap(), b"t");
}

#[test]
fn special_and_unreadable_files_fail_alone_without_blocking() {
    let root = scratch("special");
    let d = root.join("d");
    fs::create_dir(&d).unwrap();
    fs::write(d.join("ok.txt"), b"ok").unwrap();
    let fifo = std::ffi::CString::new(d.join("pipe").into_os_string().into_encoded_bytes()).unwrap();
    // SAFETY: a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o644) }, 0);
    let locked = d.join("locked.txt");
    fs::write(&locked, b"secret").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let readable_anyway = fs::File::open(&locked).is_ok();
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();

    let out = with(std::slice::from_ref(&d), &dest, Op::Copy, &Conflict::KeepBoth);

    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(fs::read(dest.join("d/ok.txt")).unwrap(), b"ok");
    assert!(!dest.join("d/pipe").exists());
    let failed: Vec<&Path> = out.errors.iter().map(|e| e.path.as_path()).collect();
    assert!(failed.contains(&d.join("pipe").as_path()), "{out:?}");
    if !readable_anyway {
        assert!(failed.contains(&locked.as_path()), "{out:?}");
    }
}

#[test]
fn a_move_that_fails_in_part_keeps_the_source_tree() {
    let root = scratch("partial-move");
    let d = sample_folder(&root);
    let dest = root.join("out");
    fs::create_dir_all(dest.join("d/sub")).unwrap();
    // The merge cannot write into a read-only folder, so `sub/b.txt` fails and nothing of the source may be deleted.
    fs::set_permissions(dest.join("d/sub"), fs::Permissions::from_mode(0o555)).unwrap();
    let writable_anyway = fs::write(dest.join("d/sub/probe"), b"").is_ok();
    let out = with(std::slice::from_ref(&d), &dest, Op::Move, &Conflict::KeepBoth);
    fs::set_permissions(dest.join("d/sub"), fs::Permissions::from_mode(0o755)).unwrap();
    if writable_anyway {
        return;
    }
    assert!(!out.errors.is_empty(), "{out:?}");
    assert_eq!(fs::read(d.join("sub/b.txt")).unwrap(), b"beta");
}

#[test]
fn moving_into_an_existing_folder_merges_and_removes_the_source() {
    let root = scratch("merge-move");
    let d = sample_folder(&root);
    let dest = root.join("out");
    fs::create_dir_all(dest.join("d/sub")).unwrap();
    fs::write(dest.join("d/sub/c.txt"), b"gamma").unwrap();
    let out = with(std::slice::from_ref(&d), &dest, Op::Move, &Conflict::KeepBoth);
    assert_eq!((out.succeeded, out.errors.len()), (1, 0), "{out:?}");
    assert!(!d.exists());
    assert_eq!(names(&dest.join("d/sub")), ["b.txt", "c.txt"]);
}

#[test]
fn a_copied_folder_keeps_mode_and_time_even_read_only_and_a_merged_one_keeps_its_own() {
    let root = scratch("folder-meta");
    let src = root.join("ro");
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join("sub/a.txt"), b"a").unwrap();
    let mtime = SystemTime::UNIX_EPOCH + Duration::from_hours(300_000);
    fs::File::open(src.join("sub")).unwrap().set_modified(mtime).unwrap();
    fs::set_permissions(src.join("sub"), fs::Permissions::from_mode(0o555)).unwrap();
    fs::set_permissions(&src, fs::Permissions::from_mode(0o750)).unwrap();
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();

    let out = with(std::slice::from_ref(&src), &dest, Op::Copy, &Conflict::Skip);

    assert_eq!(out.succeeded, 1, "{out:?}");
    assert!(out.errors.is_empty(), "{out:?}");
    assert_eq!(fs::read(dest.join("ro/sub/a.txt")).unwrap(), b"a");
    let sub = fs::metadata(dest.join("ro/sub")).unwrap();
    assert_eq!(sub.mode() & 0o777, 0o555);
    assert_eq!(sub.modified().unwrap(), mtime);
    assert_eq!(fs::metadata(dest.join("ro")).unwrap().mode() & 0o777, 0o750);

    let merged = root.join("merged");
    fs::create_dir_all(merged.join("ro")).unwrap();
    fs::set_permissions(merged.join("ro"), fs::Permissions::from_mode(0o700)).unwrap();
    let out = with(std::slice::from_ref(&src), &merged, Op::Copy, &Conflict::Skip);
    assert!(out.errors.is_empty(), "{out:?}");
    assert_eq!(fs::metadata(merged.join("ro")).unwrap().mode() & 0o777, 0o700);

    for dir in [src.join("sub"), dest.join("ro/sub"), merged.join("ro/sub")] {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn a_sparse_file_keeps_its_holes_and_reports_its_whole_length() {
    use std::io::{Seek, SeekFrom, Write};
    const LEN: u64 = 64 << 20;
    let root = scratch("sparse");
    let src = root.join("disk.img");
    let mut file = fs::File::create(&src).unwrap();
    file.set_len(LEN).unwrap();
    file.seek(SeekFrom::Start(16 << 20)).unwrap();
    file.write_all(&vec![3u8; 1 << 20]).unwrap();
    file.seek(SeekFrom::Start(LEN - 4096 * 3)).unwrap();
    file.write_all(&[9u8; 4096]).unwrap();
    drop(file);
    let allocated = |p: &Path| fs::metadata(p).unwrap().blocks() * 512;
    if allocated(&src) >= LEN / 2 {
        // the file system of tmp/ has no holes; nothing to check
        return;
    }
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    let last = RefCell::new(None::<Progress>);
    let out = run_copy(std::slice::from_ref(&src), &dest, Op::Copy, &CancelFlag::new(), |p| {
        *last.borrow_mut() = Some(p);
    });
    assert_eq!(out.succeeded, 1, "{out:?}");
    let copy = dest.join("disk.img");
    assert!(fs::read(&copy).unwrap() == fs::read(&src).unwrap());
    assert!(allocated(&copy) < LEN / 2, "copy allocated {} bytes", allocated(&copy));
    assert_eq!(last.into_inner().unwrap().bytes_done, LEN);
}

#[test]
fn hard_links_inside_a_copied_folder_stay_one_file() {
    let root = scratch("hard-links");
    let d = root.join("d");
    fs::create_dir_all(d.join("sub")).unwrap();
    fs::write(d.join("a.bin"), vec![1u8; 10_000]).unwrap();
    fs::hard_link(d.join("a.bin"), d.join("sub/b.bin")).unwrap();
    fs::write(d.join("lonely.txt"), b"one").unwrap();
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    let last = RefCell::new(None::<Progress>);
    let out = run_copy_with(
        std::slice::from_ref(&d),
        &dest,
        Op::Copy,
        &CancelFlag::new(),
        &PauseFlag::new(),
        |_| Conflict::Skip,
        |p| *last.borrow_mut() = Some(p),
    );
    assert_eq!((out.succeeded, out.errors.len()), (1, 0), "{out:?}");
    let a = fs::metadata(dest.join("d/a.bin")).unwrap();
    let b = fs::metadata(dest.join("d/sub/b.bin")).unwrap();
    assert_eq!((a.ino(), a.nlink()), (b.ino(), 2), "copied as one file with two names");
    assert_eq!(fs::metadata(dest.join("d/lonely.txt")).unwrap().nlink(), 1);
    let last = last.into_inner().unwrap();
    assert_eq!((last.files_done, last.bytes_done), (3, last.bytes_total));
}

#[test]
fn keep_both_keeps_the_bytes_of_a_name_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    let root = scratch("odd-keep-both");
    let src = root.join(std::ffi::OsStr::from_bytes(b"caf\xe9.txt"));
    fs::write(&src, b"x").unwrap();
    let out = with(std::slice::from_ref(&src), &root, Op::Copy, &Conflict::KeepBoth);
    assert_eq!((out.succeeded, out.errors.len()), (1, 0), "{out:?}");
    assert!(root.join(std::ffi::OsStr::from_bytes(b"caf\xe9 (1).txt")).exists());
}

#[test]
fn a_pseudo_file_that_reports_no_size_is_copied_with_its_content() {
    let root = scratch("procfs");
    let src = PathBuf::from("/proc/version");
    let expected = fs::read(&src).unwrap();
    assert_eq!(fs::metadata(&src).unwrap().len(), 0, "procfs reports size 0");
    let out = run_copy(std::slice::from_ref(&src), &root, Op::Copy, &CancelFlag::new(), |_| {});
    assert_eq!(out.succeeded, 1, "{out:?}");
    assert_eq!(fs::read(root.join("version")).unwrap(), expected);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn many_small_files_copy_whole_with_few_progress_events() {
    const FILES: usize = 300;
    let root = scratch("small");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for i in 0..FILES {
        fs::write(src.join(format!("f{i}")), format!("content {i}")).unwrap();
    }
    fs::write(src.join("empty"), b"").unwrap();
    fs::create_dir(root.join("out")).unwrap();
    let events = RefCell::new(Vec::<Progress>::new());
    let out = run_copy(
        std::slice::from_ref(&src),
        &root.join("out"),
        Op::Copy,
        &CancelFlag::new(),
        |p| {
            events.borrow_mut().push(p);
        },
    );
    assert_eq!(out.succeeded, 1, "{out:?}");
    for i in 0..FILES {
        let copy = fs::read_to_string(root.join(format!("out/src/f{i}"))).unwrap();
        assert_eq!(copy, format!("content {i}"));
    }
    assert_eq!(fs::read(root.join("out/src/empty")).unwrap(), b"");
    let events = events.into_inner();
    assert!(events.len() < FILES / 10, "throttled, got {} events", events.len());
    assert_eq!(events.last().unwrap().files_done, FILES as u64 + 1);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_move_within_one_file_system_renames_at_once_and_keeps_the_order_of_the_sources() {
    let root = scratch("quick_move");
    let src = root.join("src");
    let locked = src.join("tree/locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("inner.txt"), b"x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    fs::write(src.join("taken.txt"), b"new").unwrap();
    fs::write(src.join("free.txt"), b"free").unwrap();
    let dest = root.join("dest");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("taken.txt"), b"old").unwrap();
    let srcs = [src.join("taken.txt"), src.join("tree"), src.join("free.txt")];
    let last = RefCell::new(None::<Progress>);
    let out = run_copy_with(
        &srcs,
        &dest,
        Op::Move,
        &CancelFlag::new(),
        &PauseFlag::new(),
        |_| Conflict::KeepBoth,
        |p| *last.borrow_mut() = Some(p),
    );
    fs::set_permissions(dest.join("tree/locked"), fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!((out.succeeded, out.errors.len()), (3, 0), "{out:?}");
    let order: Vec<&Path> = out.dests.iter().map(|(s, _)| s.as_path()).collect();
    assert_eq!(order, srcs.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    assert_eq!(fs::read(dest.join("tree/locked/inner.txt")).unwrap(), b"x");
    assert_eq!(fs::read(dest.join("taken.txt")).unwrap(), b"old");
    assert_eq!(fs::read(&out.dests[0].1).unwrap(), b"new");
    let last = last.into_inner().unwrap();
    assert_eq!(
        (last.files_done, last.files_total),
        (3, 3),
        "a renamed folder is one item: {last:?}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_count_before_a_copy_reports_itself_and_a_cancel_there_copies_nothing() {
    const FILES: usize = 50;
    let root = scratch("counting");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for i in 0..FILES {
        fs::write(src.join(format!("f{i}")), b"data").unwrap();
    }
    fs::create_dir(root.join("out")).unwrap();
    let events = RefCell::new(Vec::<Progress>::new());
    let out = run_copy(
        std::slice::from_ref(&src),
        &root.join("out"),
        Op::Copy,
        &CancelFlag::new(),
        |p| events.borrow_mut().push(p),
    );
    assert_eq!(out.succeeded, 1, "{out:?}");
    let events = events.into_inner();
    let first = &events[0];
    assert_eq!((first.files_done, first.bytes_done), (0, 0), "{first:?}");
    assert!(first.files_total >= 1 && first.files_total <= FILES as u64, "{first:?}");
    assert!(events.iter().any(|p| p.files_done > 0 && p.files_total == FILES as u64));

    let cancel = CancelFlag::new();
    let out_dir = root.join("cancelled");
    fs::create_dir(&out_dir).unwrap();
    let out = run_copy(std::slice::from_ref(&src), &out_dir, Op::Copy, &cancel, |_| {
        cancel.cancel();
    });
    assert!(out.cancelled, "{out:?}");
    assert_eq!(fs::read_dir(&out_dir).unwrap().count(), 0);
    let _ = fs::remove_dir_all(&root);
}
