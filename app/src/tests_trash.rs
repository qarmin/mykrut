//! Working inside the trash: items there are restored or deleted for good, and nothing else happens to them.

use std::{
    fs,
    path::{Path, PathBuf},
};

use mykrut_core::trash_io;
use zelazo::app::{Key, Modifiers};

use crate::{
    model::Dialog,
    tests::{fixture, harness, wait_for},
    tests_ops::{go, select_by_name},
};

/// Puts a file into the trash of the tests; the item and its info file.
fn trashed(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    fs::write(dir.join(name), name).unwrap();
    mykrut_core::file_ops::move_to_trash([dir.join(name)]).unwrap();
    let info = trash_io::trash_info_dir().unwrap().join(format!("{name}.trashinfo"));
    (trash_io::trash_files_dir().unwrap().join(name), info)
}

#[test]
fn delete_in_the_trash_asks_and_deletes_for_good_with_the_info_file() {
    let _guard = crate::tests::trash_lock();
    let dir = fixture("trash-delete");
    let mut h = harness(&dir);
    let (item, info) = trashed(&dir, "delete-me-for-good.txt");
    assert!(item.exists() && info.exists());
    go(&mut h, &trash_io::trash_files_dir().unwrap());
    select_by_name(&mut h, "delete-me-for-good.txt");
    h.press_key(Key::Delete, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().dialog, Some(Dialog::ConfirmDelete(vec![item.clone()])));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "the delete", |app| {
        app.dialog.is_none() && app.deleting.is_empty()
    });
    assert!(!item.exists() && !info.exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn items_of_the_trash_are_not_cut_renamed_or_joined_by_new_files() {
    let _guard = crate::tests::trash_lock();
    let dir = fixture("trash-off");
    let mut h = harness(&dir);
    let (item, info) = trashed(&dir, "leave-me-alone.txt");
    go(&mut h, &trash_io::trash_files_dir().unwrap());
    select_by_name(&mut h, "leave-me-alone.txt");
    for (key, modifiers) in [
        (Key::Char('x'), Modifiers::CTRL),
        (Key::Char('v'), Modifiers::CTRL),
        (Key::Char('m'), Modifiers::CTRL),
        (Key::Char('n'), Modifiers::CTRL),
        (Key::F(2), Modifiers::NONE),
    ] {
        h.press_key(key, modifiers).unwrap();
        h.settle();
        assert_eq!(h.app().dialog, None, "{key:?}");
        assert_eq!(
            h.app().status_note.as_deref(),
            Some("Items in the trash can only be restored or deleted"),
            "{key:?}"
        );
    }
    trash_io::restore(&item).unwrap();
    assert!(!info.exists());
    fs::remove_dir_all(&dir).unwrap();
}
