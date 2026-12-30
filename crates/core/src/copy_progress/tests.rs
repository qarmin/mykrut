use std::fs;

use super::*;

fn tmp() -> PathBuf {
    crate::test_support::scratch_dir("cp")
}

#[test]
fn prescan_counts_recursive() {
    let dir = tmp();
    let sub = dir.join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(dir.join("a.txt"), b"12345").unwrap();
    fs::write(sub.join("b.txt"), b"abc").unwrap();

    let cancel = CancelFlag::new();
    let (files, bytes) = prescan(std::slice::from_ref(&dir), &cancel);
    assert_eq!(files, 2);
    assert_eq!(bytes, 8);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn copy_with_progress_emits_at_least_one_event() {
    let src_dir = tmp();
    let dst_dir = tmp();
    fs::write(src_dir.join("a.txt"), b"hello world").unwrap();

    let cancel = CancelFlag::new();
    let events = std::cell::RefCell::new(Vec::<Progress>::new());
    let outcome = run(&[src_dir.join("a.txt")], &dst_dir, Op::Copy, &cancel, |p| {
        events.borrow_mut().push(p);
    });
    assert_eq!(outcome.succeeded, 1);
    assert!(outcome.errors.is_empty());
    assert!(!events.borrow().is_empty(), "expected ≥1 progress event");
    let last = events.borrow().last().unwrap().clone();
    assert_eq!(last.files_done, 1);
    assert_eq!(last.bytes_done, 11);
    assert!(dst_dir.join("a.txt").exists());

    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn cancel_stops_copy_mid_run() {
    let src_dir = tmp();
    let dst_dir = tmp();
    for i in 0..50 {
        fs::write(src_dir.join(format!("f{i}.txt")), vec![0u8; 8192]).unwrap();
    }

    let cancel = CancelFlag::new();
    let cancel_clone = cancel.clone();
    let copied = std::cell::RefCell::new(0u64);
    let srcs: Vec<PathBuf> = (0..50).map(|i| src_dir.join(format!("f{i}.txt"))).collect();

    let outcome = run(&srcs, &dst_dir, Op::Copy, &cancel, |p| {
        // small files are throttled to a few events a second, so the first event cancels
        *copied.borrow_mut() = p.files_done;
        cancel_clone.cancel();
    });

    assert!(
        outcome.succeeded < 50,
        "expected early termination, got {}",
        outcome.succeeded
    );
    assert!(outcome.cancelled, "outcome should be marked cancelled");
    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn move_same_fs_uses_rename() {
    let src_dir = tmp();
    let dst_dir = tmp();
    // Ensure src and dst are on the same FS (both in /tmp).
    fs::write(src_dir.join("a.txt"), b"hi").unwrap();

    let cancel = CancelFlag::new();
    let outcome = run(&[src_dir.join("a.txt")], &dst_dir, Op::Move, &cancel, |_| {});
    assert_eq!(outcome.succeeded, 1);
    assert!(!src_dir.join("a.txt").exists());
    assert!(dst_dir.join("a.txt").exists());

    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn conflict_skip_keeps_existing() {
    let src_dir = tmp();
    let dst_dir = tmp();
    fs::write(src_dir.join("a.txt"), b"new").unwrap();
    fs::write(dst_dir.join("a.txt"), b"old").unwrap();

    let cancel = CancelFlag::new();
    let outcome = run_with(
        &[src_dir.join("a.txt")],
        &dst_dir,
        Op::Copy,
        &cancel,
        &PauseFlag::new(),
        |_| Conflict::Skip,
        |_| {},
    );
    assert_eq!(outcome.skipped, 1);
    assert_eq!(
        fs::read(dst_dir.join("a.txt")).unwrap(),
        b"old",
        "existing file untouched"
    );
    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn conflict_overwrite_replaces() {
    let src_dir = tmp();
    let dst_dir = tmp();
    fs::write(src_dir.join("a.txt"), b"new").unwrap();
    fs::write(dst_dir.join("a.txt"), b"old").unwrap();

    let cancel = CancelFlag::new();
    run_with(
        &[src_dir.join("a.txt")],
        &dst_dir,
        Op::Copy,
        &cancel,
        &PauseFlag::new(),
        |_| Conflict::Overwrite,
        |_| {},
    );
    assert_eq!(
        fs::read(dst_dir.join("a.txt")).unwrap(),
        b"new",
        "existing file replaced"
    );
    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn conflict_keep_both_makes_unique_name() {
    let src_dir = tmp();
    let dst_dir = tmp();
    fs::write(src_dir.join("a.txt"), b"new").unwrap();
    fs::write(dst_dir.join("a.txt"), b"old").unwrap();

    let cancel = CancelFlag::new();
    run_with(
        &[src_dir.join("a.txt")],
        &dst_dir,
        Op::Copy,
        &cancel,
        &PauseFlag::new(),
        |_| Conflict::KeepBoth,
        |_| {},
    );
    assert_eq!(fs::read(dst_dir.join("a.txt")).unwrap(), b"old", "original kept");
    assert!(dst_dir.join("a (1).txt").exists(), "copy placed under a unique name");
    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn copy_directory_recursive() {
    let src_dir = tmp();
    let dst_dir = tmp();
    let sub = src_dir.join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("f.txt"), b"x").unwrap();
    fs::write(src_dir.join("g.txt"), b"yy").unwrap();

    let cancel = CancelFlag::new();
    let outcome = run(std::slice::from_ref(&src_dir), &dst_dir, Op::Copy, &cancel, |_| {});
    assert_eq!(outcome.succeeded, 1);
    let dest = dst_dir.join(src_dir.file_name().unwrap());
    assert!(dest.join("sub/f.txt").exists());
    assert!(dest.join("g.txt").exists());

    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn a_move_across_file_systems_copies_then_deletes_and_keeps_the_source_on_failure() {
    run_state::FORCE_EXDEV.set(true);
    let src_dir = tmp();
    let dst_dir = tmp();
    let d = src_dir.join("d");
    fs::create_dir_all(d.join("sub")).unwrap();
    fs::write(d.join("a.txt"), b"alpha").unwrap();
    fs::write(d.join("sub/b.txt"), b"beta").unwrap();
    let last = std::cell::RefCell::new(None::<Progress>);
    let outcome = run(std::slice::from_ref(&d), &dst_dir, Op::Move, &CancelFlag::new(), |p| {
        *last.borrow_mut() = Some(p);
    });
    assert_eq!((outcome.succeeded, outcome.errors.len()), (1, 0), "{outcome:?}");
    assert!(!d.exists());
    assert_eq!(fs::read(dst_dir.join("d/sub/b.txt")).unwrap(), b"beta");
    let last = last.into_inner().unwrap();
    assert_eq!((last.files_done, last.bytes_done), (2, 9));

    let e = src_dir.join("e");
    fs::create_dir(&e).unwrap();
    fs::write(e.join("ok.txt"), b"ok").unwrap();
    let pipe = std::ffi::CString::new(e.join("pipe").into_os_string().into_encoded_bytes()).unwrap();
    // SAFETY: a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o644) }, 0);
    let outcome = run(std::slice::from_ref(&e), &dst_dir, Op::Move, &CancelFlag::new(), |_| {});
    assert_eq!(outcome.succeeded, 0, "{outcome:?}");
    assert!(
        e.join("ok.txt").exists() && e.join("pipe").exists(),
        "the source stays when part of it could not be copied"
    );
    run_state::FORCE_EXDEV.set(false);
    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn a_move_across_file_systems_removes_read_only_source_folders() {
    use std::os::unix::fs::PermissionsExt;
    run_state::FORCE_EXDEV.set(true);
    let src_dir = tmp();
    let dst_dir = tmp();
    let d = src_dir.join("d");
    fs::create_dir_all(d.join("ro/deeper")).unwrap();
    fs::write(d.join("ro/deeper/x.txt"), b"x").unwrap();
    fs::write(d.join("ro/y.txt"), b"y").unwrap();
    fs::set_permissions(d.join("ro/deeper"), fs::Permissions::from_mode(0o500)).unwrap();
    fs::set_permissions(d.join("ro"), fs::Permissions::from_mode(0o500)).unwrap();
    let outcome = run(std::slice::from_ref(&d), &dst_dir, Op::Move, &CancelFlag::new(), |_| {});
    run_state::FORCE_EXDEV.set(false);
    assert_eq!((outcome.succeeded, outcome.errors.len()), (1, 0), "{outcome:?}");
    assert!(!d.exists());
    let moved = dst_dir.join("d/ro");
    assert_eq!(fs::read(moved.join("deeper/x.txt")).unwrap(), b"x");
    assert_eq!(
        fs::metadata(&moved).unwrap().permissions().mode() & 0o777,
        0o500,
        "the copy keeps the mode"
    );
    for p in [moved.join("deeper"), moved] {
        fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}

#[test]
fn a_mount_point_inside_a_folder_is_found() {
    let dir = tmp();
    fs::create_dir_all(dir.join("a/b")).unwrap();
    assert_eq!(super::tree::first_mount_point(&dir), None);
    let _ = fs::remove_dir_all(&dir);

    let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let dev_has_mounts = mounts
        .lines()
        .any(|l| l.split(' ').nth(1).is_some_and(|m| m.starts_with("/dev/")));
    if dev_has_mounts {
        let found = super::tree::first_mount_point(Path::new("/dev")).expect("a mount below /dev");
        assert!(found.starts_with("/dev/"), "{found:?}");
    }
}

#[test]
fn a_file_too_large_for_the_target_file_system_is_refused_before_writing_and_the_rest_copied() {
    space::FORCE_MAX_FILE_LEN.set(Some(10));
    let src_dir = tmp();
    let dst_dir = tmp();
    let d = src_dir.join("d");
    fs::create_dir(&d).unwrap();
    fs::write(d.join("big.bin"), [7u8; 11]).unwrap();
    fs::write(d.join("small.bin"), [7u8; 10]).unwrap();
    let outcome = run(std::slice::from_ref(&d), &dst_dir, Op::Copy, &CancelFlag::new(), |_| {});
    space::FORCE_MAX_FILE_LEN.set(None);
    assert_eq!(outcome.errors.len(), 1, "{outcome:?}");
    assert!(outcome.errors[0].path.ends_with("d/big.bin"), "{outcome:?}");
    assert!(outcome.errors[0].message().contains("too large"), "{outcome:?}");
    assert!(!dst_dir.join("d/big.bin").exists());
    assert_eq!(fs::read(dst_dir.join("d/small.bin")).unwrap(), [7u8; 10]);
    let _ = fs::remove_dir_all(&src_dir);
    let _ = fs::remove_dir_all(&dst_dir);
}
