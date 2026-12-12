use std::fs;

use crate::model::Msg;
use crate::tests::{fixture, harness, wait_for};

#[test]
fn the_mount_image_entry_appears_only_for_a_disk_image() {
    use crate::menu::Action;
    let dir = fixture("mount-image-menu");
    fs::write(dir.join("disk.iso"), b"x").unwrap();
    let mut h = harness(&dir);
    h.settle();
    let row_of = |h: &zelazo::test::Harness<crate::model::FileManager>, name: &str| {
        (0..h.app().tab().len())
            .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
            .unwrap()
    };
    for (name, expected) in [("disk.iso", true), ("a.txt", false)] {
        let row = row_of(&h, name);
        h.send(Msg::OpenMenu(120.0, 120.0, Some(row)));
        h.settle();
        let has = h.app().menu.as_ref().unwrap().actions.contains(&Action::MountImage);
        assert_eq!(has, expected, "{name}");
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        h.send(Msg::CloseMenu);
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn opening_a_locked_volume_asks_for_its_passphrase_and_a_wrong_one_asks_again() {
    use crate::devices::Device;
    use crate::model::Dialog;
    let dir = fixture("locked");
    let mut h = harness(&dir);
    let locked = Device {
        device: "/dev/sdc1".into(),
        name: "Vault".into(),
        locked: true,
        ..Device::default()
    };
    h.send(Msg::DevicesListed(vec![locked]));
    h.send(Msg::OpenDevice(0));
    h.settle();
    assert_eq!(h.app().dialog, Some(Dialog::UnlockDevice { index: 0, retry: false }));
    h.rect("dialog-ok").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::UnlockNeedsPassword { index: 0, retry: true });
    h.settle();
    assert_eq!(h.app().dialog, Some(Dialog::UnlockDevice { index: 0, retry: true }));
    h.send(Msg::DialogInput("secret".into()));
    h.send(Msg::DialogOk);
    wait_for(&mut h, "the error of a device without a block object", |app| app.error.is_some());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragging_a_tab_onto_another_reorders_the_strip_and_keeps_the_active_tab() {
    let dir = fixture("tab-reorder");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::NewTab);
    h.settle();
    h.rect("tab-0").unwrap();
    let ids: Vec<u64> = h.app().tabs.iter().map(|t| t.id).collect();
    h.send(Msg::SelectTab(0));
    h.settle();
    h.drag("tab-0", "tab-2").unwrap();
    h.settle();
    let after: Vec<u64> = h.app().tabs.iter().map(|t| t.id).collect();
    assert_eq!(after, [ids[1], ids[2], ids[0]]);
    assert_eq!(h.app().tab().id, ids[0], "the dragged tab is still the active one");
    assert_eq!(h.app().active, 2);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn moving_a_tab_keeps_the_split_panes_on_their_tabs() {
    let dir = fixture("tab-reorder-split");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::ToggleSplit);
    h.settle();
    let before: Vec<u64> = h.app().split.unwrap().iter().map(|&i| h.app().tabs[i].id).collect();
    h.send(Msg::MoveTab { from: 0, to: 1 });
    h.settle();
    let after: Vec<u64> = h.app().split.unwrap().iter().map(|&i| h.app().tabs[i].id).collect();
    assert_eq!(before, after);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn opening_a_bookmark_of_a_deleted_folder_offers_to_remove_it() {
    use crate::model::Dialog;
    let dir = fixture("missing-bookmark");
    let gone = dir.join("gone");
    fs::create_dir_all(&gone).unwrap();
    let mut h = harness(&dir);
    h.settle();
    let row = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "gone"))
        .unwrap();
    h.send(Msg::RowDown {
        row,
        modifiers: zelazo::app::Modifiers::NONE,
        clicks: 1,
    });
    h.send(Msg::AddBookmark);
    h.settle();
    assert_eq!(h.app().bookmarks.entries.len(), 1);
    fs::remove_dir(&gone).unwrap();
    h.send(Msg::Go(gone.clone()));
    wait_for(&mut h, "the dialog", |app| app.dialog.is_some());
    assert_eq!(h.app().dialog, Some(Dialog::MissingBookmark(gone)));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-ok").unwrap();
    h.settle();
    assert!(h.app().bookmarks.entries.is_empty());
    h.send(Msg::Go(dir.join("nowhere")));
    h.settle();
    assert!(h.app().dialog.is_none(), "an unbookmarked missing folder only shows the error");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_d_bookmarks_the_current_folder() {
    let dir = fixture("ctrl-d");
    let mut h = harness(&dir);
    h.settle();
    h.press_key(zelazo::app::Key::Char('d'), zelazo::app::Modifiers::CTRL).unwrap();
    h.settle();
    assert_eq!(h.app().bookmarks.entries.len(), 1);
    assert_eq!(h.app().bookmarks.entries[0].path, dir.display().to_string());
    fs::remove_dir_all(&dir).unwrap();
}
