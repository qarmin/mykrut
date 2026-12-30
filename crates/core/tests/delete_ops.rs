//! Permanent delete with progress on real folders below the workspace `tmp/test_out/`.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
};

use mykrut_core::{CancelFlag, delete_with_progress};

fn root(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/test_out/core_delete")
        .join(name);
    if root.exists() {
        make_writable(&root);
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    root.canonicalize().unwrap()
}

fn make_writable(root: &Path) {
    for entry in walkdir::WalkDir::new(root).into_iter().flatten() {
        if entry.file_type().is_dir() {
            let _ = fs::set_permissions(entry.path(), fs::Permissions::from_mode(0o755));
        }
    }
}

/// `folders` folders of `files` files each below `dir`; returns how many entries it made, `dir` included.
fn tree(dir: &Path, folders: usize, files: usize) -> u64 {
    fs::create_dir_all(dir).unwrap();
    for f in 0..folders {
        let sub = dir.join(format!("sub{f}"));
        fs::create_dir(&sub).unwrap();
        for i in 0..files {
            fs::write(sub.join(format!("file{i}")), b"x").unwrap();
        }
    }
    1 + (folders * (files + 1)) as u64
}

#[test]
fn a_large_tree_goes_whole_with_few_progress_events() {
    let root = root("large");
    let big = root.join("big");
    let made = tree(&big, 20, 250);
    let single = root.join("single.txt");
    fs::write(&single, b"one").unwrap();
    let mut events = Vec::new();
    let outcome = delete_with_progress(&[big.clone(), single.clone()], &CancelFlag::new(), |p| events.push(p));
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert!(!outcome.cancelled);
    assert_eq!(outcome.deleted, vec![big.clone(), single.clone()]);
    assert_eq!(outcome.removed, made + 1);
    assert!(!big.exists() && !single.exists());
    assert!(!events.is_empty() && events.len() < 100, "{} events", events.len());
    assert!(events.windows(2).all(|w| w[0].removed < w[1].removed));
}

#[test]
fn cancel_stops_mid_tree_and_leaves_the_later_items() {
    let root = root("cancel");
    let big = root.join("big");
    tree(&big, 10, 200);
    let later = root.join("later.txt");
    fs::write(&later, b"keep").unwrap();
    let cancel = CancelFlag::new();
    let outcome = delete_with_progress(&[big.clone(), later.clone()], &cancel, |_| cancel.cancel());
    assert!(outcome.cancelled);
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert!(outcome.deleted.is_empty());
    assert_eq!(outcome.removed, 1);
    assert!(big.exists() && later.exists());
}

#[test]
fn read_only_and_unreadable_folders_of_the_user_go_too() {
    let root = root("read_only");
    let dir = root.join("locked");
    tree(&dir, 3, 5);
    fs::set_permissions(dir.join("sub0"), fs::Permissions::from_mode(0o500)).unwrap();
    fs::set_permissions(dir.join("sub1"), fs::Permissions::from_mode(0o000)).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    let outcome = delete_with_progress(std::slice::from_ref(&dir), &CancelFlag::new(), |_| {});
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert_eq!(outcome.deleted, vec![dir.clone()]);
    assert!(!dir.exists());
}

#[test]
fn links_go_but_their_targets_stay() {
    let root = root("links");
    let target = root.join("target");
    tree(&target, 1, 3);
    let dir = root.join("dir");
    fs::create_dir(&dir).unwrap();
    symlink(&target, dir.join("to_target")).unwrap();
    symlink(target.join("sub0/file0"), dir.join("to_file")).unwrap();
    let top_link = root.join("top_link");
    symlink(&target, &top_link).unwrap();
    let outcome = delete_with_progress(&[dir.clone(), top_link.clone()], &CancelFlag::new(), |_| {});
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert!(!dir.exists() && fs::symlink_metadata(&top_link).is_err());
    assert_eq!(fs::read_dir(target.join("sub0")).unwrap().count(), 3);
}

#[test]
fn a_failure_is_reported_per_item_and_the_rest_still_goes() {
    let root = root("failure");
    let gone = root.join("never_there");
    let after = root.join("after.txt");
    fs::write(&after, b"x").unwrap();
    let refused = PathBuf::from("/proc/self/status");
    let outcome = delete_with_progress(
        &[gone.clone(), refused.clone(), after.clone()],
        &CancelFlag::new(),
        |_| {},
    );
    assert_eq!(outcome.deleted, vec![gone, after.clone()]);
    assert_eq!(outcome.errors.len(), 1);
    assert_eq!(outcome.errors[0].path, refused);
    assert!(!after.exists());
}

/// Another program swaps a folder not deleted yet for a link to a folder outside (the `rm -rf` race of
/// CVE-2022-21658): the delete removes the link with the rest, never what it points to.
#[test]
fn a_folder_swapped_for_a_link_during_a_delete_keeps_the_link_target() {
    let root = root("swap");
    let outside = root.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("precious.txt"), b"keep").unwrap();
    let mut raced = 0;
    for attempt in 0..20 {
        let doomed = root.join(format!("doomed{attempt}"));
        fs::create_dir(&doomed).unwrap();
        for i in 0..50 {
            fs::write(doomed.join(format!("x{i}")), b"x").unwrap();
        }
        let sub = doomed.join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("sentinel"), b"s").unwrap();
        let mut swapped = false;
        let outcome = delete_with_progress(std::slice::from_ref(&doomed), &CancelFlag::new(), |_| {
            if !swapped && sub.join("sentinel").exists() {
                swapped = true;
                fs::remove_dir_all(&sub).unwrap();
                symlink(&outside, &sub).unwrap();
            }
        });
        raced += usize::from(swapped);
        assert!(
            outside.join("precious.txt").exists(),
            "attempt {attempt}: the link target was emptied ({outcome:?})"
        );
        assert!(outcome.errors.is_empty(), "attempt {attempt}: {:?}", outcome.errors);
        assert!(
            fs::symlink_metadata(&doomed).is_err(),
            "attempt {attempt}: the link went with its folder"
        );
    }
    assert!(raced > 0, "the swap never came before the folder was entered");
    fs::remove_dir_all(&root).unwrap();
}
