//! Trash and permanent delete on real folders below the workspace `tmp/test_out/`, with `XDG_DATA_HOME` pointing
//! there too, so the user's own trash is never touched.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::{
    ffi::OsStr,
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
};

use mykrut_core::{
    file_ops::{delete_permanently, move_to_trash},
    trash_io::{self, Cans, TrashError},
};

fn root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test_out/core_trash");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root.canonicalize().unwrap()
}

fn trashed(name: &OsStr) -> PathBuf {
    trash_io::trash_files_dir().unwrap().join(name)
}

// One test, so the environment is set before anything else in this binary reads it.
#[tokio::test]
async fn trash_restore_and_delete() {
    let root = root();
    // SAFETY: the only test of this binary sets it first, on a single-threaded runtime, before anything reads the environment.
    unsafe { std::env::set_var("XDG_DATA_HOME", root.join("data")) };
    let work = root.join("work");
    fs::create_dir_all(&work).unwrap();

    trash_and_restore_keeps_content(&work);
    one_refused_item_does_not_keep_the_others_out_of_the_trash(&work);
    restore_makes_a_lost_folder_again(&work);
    restore_refuses_an_occupied_place(&work);
    odd_names_come_back_byte_for_byte(&work);
    a_name_at_the_length_limit_goes_to_the_trash_and_back(&work);
    undo_finds_the_item_by_its_original_path(&work);
    undo_takes_the_newest_of_two_trashed_from_one_path(&work);
    trashing_a_symlink_trashes_the_link_not_its_target(&work);
    undo_finds_an_item_trashed_through_a_symlinked_folder(&work);
    items_from_another_file_system_come_back(&root);
    delete_removes_a_link_not_its_target(&work).await;
    a_permanent_delete_in_the_trash_leaves_no_info_file(&work);
    emptying_tells_what_stayed(&work);
    empty_trash_removes_everything(&work);
    a_volume_trash_resolves_relative_paths_and_restores(&root);
}

fn one_refused_item_does_not_keep_the_others_out_of_the_trash(work: &Path) {
    let locked = work.join("locked");
    fs::create_dir(&locked).unwrap();
    let paths = [work.join("before"), locked.join("stays"), work.join("after")];
    for path in &paths {
        fs::write(path, b"x").unwrap();
    }
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    let (trashed, refused) = mykrut_core::trash_each(paths.to_vec());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(trashed, [paths[0].clone(), paths[2].clone()]);
    assert_eq!(refused.iter().map(|(path, _)| path).collect::<Vec<_>>(), [&paths[1]]);
    assert!(paths[1].exists() && !paths[0].exists() && !paths[2].exists());
}

fn a_volume_trash_resolves_relative_paths_and_restores(root: &Path) {
    let vol = root.join("vol");
    // SAFETY: getuid has no preconditions.
    let can = vol.join(format!(".Trash-{}", unsafe { libc::getuid() }));
    fs::create_dir_all(can.join("files")).unwrap();
    fs::create_dir_all(can.join("info")).unwrap();
    fs::create_dir_all(vol.join("docs")).unwrap();
    let item = can.join("files/report%.txt");
    fs::write(&item, b"report").unwrap();
    fs::write(
        can.join("info/report%.txt.trashinfo"),
        "[Trash Info]\nPath=docs/report%25.txt\nDeletionDate=2024-03-05T10:00:00\n",
    )
    .unwrap();

    assert!(trash_io::is_in_trash(&item));
    assert!(!trash_io::is_in_trash(&vol.join("docs")));
    assert!(trash_io::deletion_time(&item).is_some());
    fs::write(vol.join("docs/plain.txt"), b"plain").unwrap();
    let mut entries = mykrut_core::LocalFs::list_sync(&vol.join("docs")).unwrap();
    entries.extend(mykrut_core::LocalFs::list_sync(&can.join("files")).unwrap());
    let before: Vec<_> = entries.iter().map(|e| e.mtime).collect();
    trash_io::apply_trash_info(&mut entries);
    for (entry, old) in entries.iter().zip(before) {
        let expected = if entry.path == item {
            trash_io::deletion_time(&item).unwrap()
        } else {
            old
        };
        assert_eq!(entry.mtime, expected, "{}", entry.path.display());
    }
    fs::remove_file(vol.join("docs/plain.txt")).unwrap();
    assert_eq!(
        trash_io::original_path_for(&item).unwrap(),
        vol.join("docs/report%.txt")
    );
    assert_eq!(trash_io::restore(&item).unwrap(), vol.join("docs/report%.txt"));
    assert_eq!(fs::read(vol.join("docs/report%.txt")).unwrap(), b"report");
    assert!(!can.join("info/report%.txt.trashinfo").exists());
}

fn trash_and_restore_keeps_content(work: &Path) {
    let file = work.join("note.txt");
    fs::write(&file, b"hello").unwrap();
    let dir = work.join("folder");
    fs::create_dir_all(dir.join("inner")).unwrap();
    fs::write(dir.join("inner/deep.txt"), b"deep").unwrap();

    assert_eq!(move_to_trash([&file, &dir]).unwrap(), 2);
    assert!(!file.exists() && !dir.exists());
    let in_trash = trashed(OsStr::new("note.txt"));
    assert!(trash_io::is_in_trash(&in_trash));
    assert_eq!(trash_io::original_path_for(&in_trash).unwrap(), file);
    assert!(trash_io::deletion_time(&in_trash).is_some());

    assert_eq!(trash_io::restore(&in_trash).unwrap(), file);
    assert_eq!(fs::read(&file).unwrap(), b"hello");
    assert_eq!(trash_io::restore(&trashed(OsStr::new("folder"))).unwrap(), dir);
    assert_eq!(fs::read(dir.join("inner/deep.txt")).unwrap(), b"deep");
    assert!(
        trash_io::original_path_for(&in_trash).is_err(),
        "the sidecar went with the restore"
    );
}

fn restore_makes_a_lost_folder_again(work: &Path) {
    let folder = work.join("gone/deeper");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("lonely.txt");
    fs::write(&file, b"hello").unwrap();
    move_to_trash([&file]).unwrap();
    fs::remove_dir_all(work.join("gone")).unwrap();
    assert_eq!(trash_io::restore(&trashed(OsStr::new("lonely.txt"))).unwrap(), file);
    assert_eq!(fs::read(&file).unwrap(), b"hello");
}

fn restore_refuses_an_occupied_place(work: &Path) {
    let file = work.join("taken.txt");
    fs::write(&file, b"old").unwrap();
    move_to_trash([&file]).unwrap();
    fs::write(&file, b"new").unwrap();
    let in_trash = trashed(OsStr::new("taken.txt"));
    assert!(matches!(
        trash_io::restore(&in_trash),
        Err(TrashError::DestinationExists(_))
    ));
    assert_eq!(fs::read(&file).unwrap(), b"new", "the new file is kept");
    assert_eq!(
        fs::read(&in_trash).unwrap(),
        b"old",
        "the trashed one stays in the trash"
    );
}

fn odd_names_come_back_byte_for_byte(work: &Path) {
    let name = OsStr::from_bytes(b"100% sure #1 \xff\xfe .txt");
    let file = work.join(name);
    fs::write(&file, b"odd").unwrap();
    move_to_trash([&file]).unwrap();
    assert!(!file.exists());
    let in_trash = trashed(name);
    assert_eq!(trash_io::original_path_for(&in_trash).unwrap(), file);
    assert_eq!(trash_io::restore(&in_trash).unwrap(), file);
    assert_eq!(fs::read(&file).unwrap(), b"odd");
}

fn a_name_at_the_length_limit_goes_to_the_trash_and_back(work: &Path) {
    let name = format!("{}.txt", "n".repeat(251));
    let file = work.join(&name);
    let twin = work.join("twin");
    fs::create_dir_all(&twin).unwrap();
    fs::write(&file, b"long").unwrap();
    fs::write(twin.join(&name), b"twin").unwrap();
    move_to_trash([&file, &twin.join(&name)]).unwrap();
    assert!(!file.exists());
    trash_io::restore_by_original(&file).unwrap();
    trash_io::restore_by_original(&twin.join(&name)).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"long");
    assert_eq!(fs::read(twin.join(&name)).unwrap(), b"twin");
}

fn undo_finds_the_item_by_its_original_path(work: &Path) {
    let file = work.join("undo.txt");
    fs::write(&file, b"undo").unwrap();
    move_to_trash([&file]).unwrap();
    trash_io::restore_by_original(&file).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"undo");
    assert!(matches!(
        trash_io::restore_by_original(&work.join("never-trashed")),
        Err(TrashError::NotInTrash(_))
    ));
}

/// The deletion date of a `.trashinfo` has whole seconds, so two items trashed from one path within a second tie on
/// it; undo must still bring back the one trashed last.
fn undo_takes_the_newest_of_two_trashed_from_one_path(work: &Path) {
    let file = work.join("twice.txt");
    for content in [b"first", b"later"] {
        fs::write(&file, content).unwrap();
        move_to_trash([&file]).unwrap();
    }
    trash_io::restore_by_original(&file).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"later");
    fs::remove_file(&file).unwrap();
    trash_io::restore_by_original(&file).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"first");
}

fn trashing_a_symlink_trashes_the_link_not_its_target(work: &Path) {
    let target = work.join("link-target");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("inside.txt"), b"kept").unwrap();
    let link = work.join("link-to-folder");
    let dangling = work.join("dangling-link");
    symlink(&target, &link).unwrap();
    symlink(work.join("nowhere"), &dangling).unwrap();
    move_to_trash([&link, &dangling]).unwrap();
    assert_eq!(fs::read(target.join("inside.txt")).unwrap(), b"kept");
    assert!(fs::symlink_metadata(&link).is_err() && fs::symlink_metadata(&dangling).is_err());
    for path in [&link, &dangling] {
        trash_io::restore_by_original(path).unwrap();
        assert!(
            fs::symlink_metadata(path).unwrap().file_type().is_symlink(),
            "{}",
            path.display()
        );
    }
    assert_eq!(fs::read_link(&link).unwrap(), target);
}

fn undo_finds_an_item_trashed_through_a_symlinked_folder(work: &Path) {
    let real = work.join("real-folder");
    fs::create_dir_all(&real).unwrap();
    let via = work.join("via-link");
    symlink(&real, &via).unwrap();
    let file = via.join("through.txt");
    fs::write(&file, b"through").unwrap();
    move_to_trash([&file]).unwrap();
    trash_io::restore_by_original(&file).unwrap();
    assert_eq!(fs::read(real.join("through.txt")).unwrap(), b"through");
}

/// The trash crate copies an item into the home trash when its volume has no usable trash can; a plain rename
/// cannot bring it back.
fn items_from_another_file_system_come_back(root: &Path) {
    use std::os::unix::fs::MetadataExt;
    let away = PathBuf::from(format!("/dev/shm/mykrut-core-trash-{}", std::process::id()));
    let _ = fs::remove_dir_all(&away);
    if fs::create_dir_all(away.join("docs")).is_err()
        || fs::metadata(&away).unwrap().dev() == fs::metadata(root).unwrap().dev()
    {
        // No second file system at /dev/shm: nothing to check here.
        return;
    }
    let files = trash_io::trash_files_dir().unwrap();
    let info = trash_io::trash_info_dir().unwrap();
    let put = |name: &str, original: &Path| {
        fs::write(
            info.join(format!("{name}.trashinfo")),
            format!(
                "[Trash Info]\nPath={}\nDeletionDate=2024-03-05T10:00:00\n",
                original.display()
            ),
        )
        .unwrap();
        files.join(name)
    };

    let file = put("away.2.txt", &away.join("docs/away.txt"));
    fs::write(&file, b"far").unwrap();
    assert_eq!(trash_io::restore(&file).unwrap(), away.join("docs/away.txt"));
    assert_eq!(fs::read(away.join("docs/away.txt")).unwrap(), b"far");
    assert!(fs::symlink_metadata(&file).is_err(), "the trashed copy is gone");
    assert!(!info.join("away.2.txt.trashinfo").exists());

    let folder = put("tree", &away.join("tree"));
    fs::create_dir_all(folder.join("a")).unwrap();
    fs::write(folder.join("a/leaf.txt"), b"leaf").unwrap();
    trash_io::restore_by_original(&away.join("tree")).unwrap();
    assert_eq!(fs::read(away.join("tree/a/leaf.txt")).unwrap(), b"leaf");
    assert!(!folder.exists());

    let taken = put("taken-away.txt", &away.join("docs/away.txt"));
    fs::write(&taken, b"second").unwrap();
    assert!(matches!(
        trash_io::restore(&taken),
        Err(TrashError::DestinationExists(_))
    ));
    assert_eq!(fs::read(away.join("docs/away.txt")).unwrap(), b"far");

    // the can of that volume, which may be the user's own one
    let kept = away.join("kept.txt");
    fs::write(&kept, b"keep").unwrap();
    move_to_trash([&kept]).unwrap();
    assert!(!kept.exists());
    trash_io::empty_trash(Cans::Home).unwrap();
    trash_io::restore_by_original(&kept).unwrap();
    assert_eq!(fs::read(&kept).unwrap(), b"keep");
    fs::remove_dir_all(&away).unwrap();
}

async fn delete_removes_a_link_not_its_target(work: &Path) {
    let target = work.join("kept");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("precious.txt"), b"keep").unwrap();
    let link = work.join("link-to-kept");
    symlink(&target, &link).unwrap();
    let tree = work.join("tree");
    fs::create_dir_all(tree.join("a/b")).unwrap();
    fs::write(tree.join("a/b/c.txt"), b"c").unwrap();

    let gone = work.join("never-there");
    assert_eq!(delete_permanently([&link, &tree, &gone]).await.unwrap(), 2);
    assert!(fs::symlink_metadata(&link).is_err() && !tree.exists());
    assert_eq!(fs::read(target.join("precious.txt")).unwrap(), b"keep");
}

/// The `files` folder refuses the removal, as one that belongs to somebody else does.
fn emptying_tells_what_stayed(work: &Path) {
    fs::write(work.join("stuck.txt"), b"x").unwrap();
    move_to_trash([work.join("stuck.txt")]).unwrap();
    let files = trash_io::trash_files_dir().unwrap();
    fs::set_permissions(&files, fs::Permissions::from_mode(0o555)).unwrap();
    let emptied = trash_io::empty_trash(Cans::Home).unwrap();
    fs::set_permissions(&files, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        emptied.left.iter().any(|e| e.path == work.join("stuck.txt")),
        "{emptied:?}"
    );
    assert!(trashed(OsStr::new("stuck.txt")).exists());
}

fn a_permanent_delete_in_the_trash_leaves_no_info_file(work: &Path) {
    fs::write(work.join("for-good.txt"), b"x").unwrap();
    move_to_trash([work.join("for-good.txt")]).unwrap();
    let item = trashed(OsStr::new("for-good.txt"));
    let info = trash_io::trash_info_dir().unwrap().join("for-good.txt.trashinfo");
    assert!(item.exists() && info.exists());
    let outcome =
        mykrut_core::delete_with_progress(std::slice::from_ref(&item), &mykrut_core::CancelFlag::new(), |_| {});
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert!(!item.exists() && !info.exists());
}

fn empty_trash_removes_everything(work: &Path) {
    let locked = work.join("modcache/pkg@v1");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("go.mod"), b"module pkg").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    move_to_trash([work.join("modcache")]).unwrap();
    let emptied = trash_io::empty_trash(Cans::Home).unwrap();
    assert!(
        emptied.count >= 1 && emptied.left.is_empty(),
        "taken.txt was still there"
    );
    let left: Vec<_> = fs::read_dir(trash_io::trash_files_dir().unwrap()).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}
