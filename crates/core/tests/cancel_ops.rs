//! Cancel in the middle of a copy or move on real folders below the workspace `tmp/test_out/` (and `/dev/shm` for
//! another file system): nothing is lost, no truncated file is left under a final name, a folder moved to another
//! file system moves whole or not at all, and the outcome lists exactly what went through so an undo can reverse it.
//! Each test removes its folders when it passes (they hold megabytes).
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::print_stderr)]

use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

mod common;

use mykrut_core::{CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, run_copy_with};

/// Larger than one copy chunk, so every file sends a progress event of its own; small enough for a 64 MB `/dev/shm`
/// shared by tests running at once.
const BIG: usize = (4 << 20) + 4096;

use common::{scratch, scratch_in};

fn other_file_system(near: &Path) -> Option<PathBuf> {
    let shm = Path::new("/dev/shm");
    let other = fs::metadata(shm).is_ok_and(|m| m.dev() != fs::metadata(near).unwrap().dev());
    other.then(|| scratch_in(shm, "mykrut-cancel"))
}

/// Relative path -> contents of every file below `dir`.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(dir).unwrap().to_path_buf(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

fn big(seed: u8) -> Vec<u8> {
    (0..BIG)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

/// A folder `d` of `n` big files and a subfolder with one more.
fn big_folder(root: &Path, n: u8) -> PathBuf {
    let d = root.join("d");
    fs::create_dir_all(d.join("sub")).unwrap();
    for i in 0..n {
        fs::write(d.join(format!("f{i}.bin")), big(i)).unwrap();
    }
    fs::write(d.join("sub/last.bin"), big(n)).unwrap();
    d
}

/// Runs `op` and cancels once `after` files are done.
fn cancelled_after(srcs: &[PathBuf], dest: &Path, op: Op, after: u64) -> CopyOutcome {
    let cancel = CancelFlag::new();
    run_copy_with(
        srcs,
        dest,
        op,
        &cancel,
        &PauseFlag::new(),
        |_| Conflict::KeepBoth,
        |p| {
            if p.files_done >= after {
                cancel.cancel();
            }
        },
    )
}

/// Every file under `dest` is a whole copy of the file of the same relative path in `before`.
fn assert_only_whole_copies(before: &BTreeMap<PathBuf, Vec<u8>>, dest: &Path) {
    for (rel, data) in files(dest) {
        let original = before
            .get(&rel)
            .unwrap_or_else(|| panic!("unexpected {}", rel.display()));
        assert!(data == *original, "{} is not a whole copy", rel.display());
    }
}

#[test]
fn a_cancelled_folder_copy_leaves_only_whole_files() {
    let root = scratch("cancel-copy");
    let d = big_folder(&root, 4);
    let before = files(&d);
    let dest = root.join("dest");
    fs::create_dir_all(&dest).unwrap();
    let out = cancelled_after(std::slice::from_ref(&d), &dest, Op::Copy, 2);
    assert!(out.cancelled, "{out:?}");
    assert_eq!(files(&d), before);
    let copied = files(&dest.join("d"));
    assert!(!copied.is_empty() && copied.len() < before.len(), "{copied:?}");
    assert_only_whole_copies(&before, &dest.join("d"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_cancelled_folder_move_to_another_file_system_keeps_the_whole_source_and_no_partial_copy() {
    let root = scratch("cancel-cross-move");
    let Some(far) = other_file_system(&root) else {
        eprintln!("skipped: /dev/shm is not another file system");
        return;
    };
    let d = big_folder(&root, 4);
    let before = files(&d);
    let out = cancelled_after(std::slice::from_ref(&d), &far, Op::Move, 2);
    let landed = far.join("d").exists();
    let _ = fs::remove_dir_all(&far);
    assert!(out.cancelled, "{out:?}");
    assert!(out.dests.is_empty(), "{out:?}");
    assert_eq!(files(&d), before);
    assert!(!landed, "the partial copy stays beside the whole source");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_move_cancelled_at_a_conflict_of_a_merge_loses_nothing() {
    let root = scratch("cancel-merge");
    let near = root.join("near");
    fs::create_dir_all(&near).unwrap();
    let far = other_file_system(&root);
    for dest in std::iter::once(near).chain(far.clone()) {
        let src = scratch_in(&root, "src");
        let d = src.join("d");
        fs::create_dir_all(&d).unwrap();
        for i in 0..8 {
            fs::write(d.join(format!("f{i}.txt")), format!("mine {i}")).unwrap();
        }
        fs::create_dir_all(dest.join("d")).unwrap();
        fs::write(dest.join("d/f4.txt"), b"theirs").unwrap();
        let out = run_copy_with(
            std::slice::from_ref(&d),
            &dest,
            Op::Move,
            &CancelFlag::new(),
            &PauseFlag::new(),
            |_| Conflict::Cancel,
            |_| {},
        );
        assert!(out.cancelled, "{out:?}");
        assert!(out.dests.is_empty(), "{out:?}");
        assert_eq!(fs::read(dest.join("d/f4.txt")).unwrap(), b"theirs");
        assert_eq!(fs::read(d.join("f4.txt")).unwrap(), b"mine 4");
        let (left, moved) = (files(&d), files(&dest.join("d")));
        for i in 0..8 {
            let rel = PathBuf::from(format!("f{i}.txt"));
            let mine = format!("mine {i}").into_bytes();
            let in_source = left.get(&rel) == Some(&mine);
            let in_dest = moved.get(&rel) == Some(&mine);
            assert!(
                in_source != in_dest || i == 4,
                "f{i}: source {in_source}, dest {in_dest}"
            );
        }
        let _ = fs::remove_dir_all(dest.join("d"));
    }
    if let Some(far) = far {
        let _ = fs::remove_dir_all(far);
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_cancel_between_sources_lists_only_the_moved_ones_for_undo() {
    let root = scratch("cancel-between");
    let Some(far) = other_file_system(&root) else {
        eprintln!("skipped: /dev/shm is not another file system");
        return;
    };
    let srcs: Vec<PathBuf> = (0..4u8)
        .map(|i| {
            let path = root.join(format!("s{i}.bin"));
            fs::write(&path, big(i)).unwrap();
            path
        })
        .collect();
    let out = cancelled_after(&srcs, &far, Op::Move, 2);
    let landed = files(&far);
    let _ = fs::remove_dir_all(&far);
    assert!(out.cancelled, "{out:?}");
    let moved: Vec<&PathBuf> = out.dests.iter().map(|(src, _)| src).collect();
    for src in &srcs {
        let name = PathBuf::from(src.file_name().unwrap());
        let listed = moved.contains(&src);
        assert_eq!(listed, !src.exists(), "{}: {out:?}", src.display());
        assert_eq!(listed, landed.contains_key(&name), "{}: {out:?}", src.display());
    }
    assert_eq!(out.succeeded as usize, moved.len());
    assert!(!moved.is_empty() && moved.len() < srcs.len(), "{out:?}");
    let _ = fs::remove_dir_all(&root);
}

/// A folder moved into a folder of the same name (a merge), cancelled after two files: on the same file system and on
/// another one, every file is whole in exactly one of the two places and the source folder stays while files are left
/// (renames on the same file system are throttled into few progress events, so that merge may finish first).
#[test]
fn a_merged_move_cancelled_midway_keeps_every_file_in_exactly_one_place() {
    let root = scratch("cancel-merge-midway");
    let near = root.join("near");
    fs::create_dir_all(&near).unwrap();
    let far = other_file_system(&root);
    for (dest, crossing) in std::iter::once((near, false)).chain(far.clone().map(|far| (far, true))) {
        let src = scratch_in(&root, "src");
        let d = big_folder(&src, 4);
        let before = files(&d);
        fs::create_dir_all(dest.join("d")).unwrap();
        fs::write(dest.join("d/theirs.txt"), b"theirs").unwrap();

        let out = cancelled_after(std::slice::from_ref(&d), &dest, Op::Move, 2);

        let left = if d.exists() { files(&d) } else { BTreeMap::new() };
        let moved = files(&dest.join("d"));
        let _ = fs::remove_dir_all(dest.join("d"));
        assert_eq!(out.cancelled, !left.is_empty(), "{}: {out:?}", dest.display());
        assert_eq!(
            moved.get(Path::new("theirs.txt")).map(Vec::as_slice),
            Some(&b"theirs"[..])
        );
        for (rel, data) in &before {
            let in_source = left.get(rel) == Some(data);
            let in_dest = moved.get(rel) == Some(data);
            assert!(
                in_source != in_dest,
                "{}: {}: source {in_source}, dest {in_dest}",
                dest.display(),
                rel.display()
            );
        }
        assert_eq!(
            left.len() + moved.len(),
            before.len() + 1,
            "{}: no partial files",
            dest.display()
        );
        assert_eq!(d.is_dir(), !left.is_empty(), "{}", dest.display());
        if crossing {
            assert!(out.cancelled && out.dests.is_empty(), "{out:?}");
        }
    }
    if let Some(far) = far {
        let _ = fs::remove_dir_all(far);
    }
    let _ = fs::remove_dir_all(&root);
}
