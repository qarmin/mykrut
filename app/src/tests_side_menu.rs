//! The menus of the sidebar entries, through the real right click.

use std::fs;

use crate::{
    devices::Device,
    menu::Action,
    model::{Dialog, FileManager, Msg},
    side_menu::{DeviceCommand, SideEntry},
    tests::{fixture, harness},
};

type H = zelazo::test::Harness<FileManager>;

fn right_click(h: &mut H, key: &str) {
    let place = h.rect(key).unwrap();
    h.context_click(zelazo::test::Selector::Point(place.x + 20.0, place.y + 12.0))
        .unwrap();
    h.settle();
    assert!(h.app().menu.is_some(), "a right click on {key} opens its menu");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

fn stick(mount: &std::path::Path) -> Device {
    Device {
        device: "/dev/sdb1".into(),
        name: "Stick".into(),
        mount: Some(mount.to_path_buf()),
        can_eject: true,
        ..Device::default()
    }
}

#[test]
fn a_mounted_device_opens_in_a_new_tab_from_its_menu() {
    let dir = fixture("device-menu");
    let other = fixture("device-menu-other");
    let mut h = harness(&other);
    h.send(Msg::DevicesListed(vec![stick(&dir)]));
    h.settle();
    assert!(h.rect("unmount-0").is_err(), "one button per device");
    h.rect("eject-0").unwrap();
    right_click(&mut h, "place-2000");
    h.click(zelazo::test::Find::text("Open in new tab")).unwrap();
    h.settle();
    assert_eq!(h.app().tabs.len(), 2);
    assert_eq!(h.app().tab().current, dir);
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&other).unwrap();
}

#[test]
fn a_device_menu_acts_on_its_device_after_the_list_changed_under_it() {
    let dir = fixture("device-menu-moved");
    let mut h = harness(&dir);
    h.send(Msg::DevicesListed(vec![stick(&dir.join("sub"))]));
    h.settle();
    right_click(&mut h, "place-2000");
    let entry = Some(SideEntry::Device("/dev/sdb1".to_owned()));
    assert_eq!(h.app().menu.as_ref().unwrap().side, entry);
    let vault = Device {
        device: "/dev/sda1".into(),
        name: "Vault".into(),
        locked: true,
        ..Device::default()
    };
    h.send(Msg::DevicesListed(vec![vault, stick(&dir.join("sub"))]));
    h.send(Msg::MenuPick(0));
    h.settle();
    assert_eq!(h.app().dialog, None, "not the locked one that took the first place");
    assert_eq!(h.app().tab().current, dir.join("sub"));

    right_click(&mut h, "place-2001");
    h.send(Msg::DevicesListed(Vec::new()));
    h.send(Msg::MenuPick(0));
    h.settle();
    assert_eq!(
        h.app().tab().current,
        dir.join("sub"),
        "an unplugged device does nothing"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_locked_volume_asks_for_its_passphrase_from_the_menu() {
    let dir = fixture("device-menu-locked");
    let mut h = harness(&dir);
    h.send(Msg::DevicesListed(vec![Device {
        device: "/dev/sdc1".into(),
        name: "Vault".into(),
        locked: true,
        ..Device::default()
    }]));
    h.settle();
    right_click(&mut h, "place-2000");
    assert_eq!(
        h.app().menu.as_ref().unwrap().actions,
        [Action::Device(DeviceCommand::Unlock)]
    );
    h.click(zelazo::test::Find::text("Unlock...")).unwrap();
    h.settle();
    assert!(matches!(
        h.app().dialog,
        Some(Dialog::UnlockDevice { retry: false, .. })
    ));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_place_has_the_folder_menu_and_the_trash_asks_before_emptying() {
    let dir = fixture("place-menu");
    let mut h = harness(&dir);
    right_click(&mut h, "place-0");
    let home = h.app().places.first().unwrap().path.clone();
    let menu = h.app().menu.clone().unwrap();
    assert_eq!(menu.side, Some(SideEntry::Place(home)));
    assert!(menu.actions.contains(&Action::Properties) && !menu.actions.contains(&Action::Trash));
    h.key(zelazo::app::Key::Escape).unwrap();
    h.settle();

    let trash = h.app().places.iter().position(|p| p.icon == "trash").unwrap();
    right_click(&mut h, &format!("place-{trash}"));
    assert_eq!(h.app().dialog, None);
    h.click(zelazo::test::Find::text("Empty trash")).unwrap();
    h.settle();
    assert_eq!(h.app().dialog, Some(Dialog::ConfirmEmptyTrash));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_saved_server_is_forgotten_from_its_menu() {
    let dir = fixture("server-menu");
    crate::tests::isolate_cache();
    let mut store = crate::servers::ServerStore::default();
    store.remember("smb://nas/share");
    crate::servers::save(&store).unwrap();
    let mut h = harness(&dir);
    h.settle();
    right_click(&mut h, "place-1500");
    h.click(zelazo::test::Find::text("Forget")).unwrap();
    h.settle();
    assert!(h.app().servers.entries.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tabs_inside_an_unmounted_disk_go_home_and_the_others_stay() {
    let dir = fixture("released");
    let home = dirs::home_dir().unwrap();
    let mut h = harness(&dir);
    let mount = dir.join("sub");
    h.send(Msg::DevicesListed(vec![stick(&mount)]));
    h.send(Msg::OpenInBackgroundTab(mount.clone()));
    h.settle();
    assert_eq!(h.app().tabs[1].current, mount);
    h.send(Msg::DeviceReleased {
        mounts: vec![mount],
        note: "Unmounted Stick".into(),
    });
    h.settle();
    let app = h.app();
    assert_eq!((&app.tabs[0].current, &app.tabs[1].current), (&dir, &home));
    assert!(app.tabs[1].back.is_empty(), "Back does not lead to the unmounted disk");
    assert!(app.status().contains("Unmounted Stick"));
}

#[test]
fn a_disk_pulled_out_sends_its_tab_home_but_a_mount_folder_that_stays_does_not() {
    let dir = fixture("pulled-out");
    let mount = dir.join("sub");
    let mut h = harness(&mount);
    h.send(Msg::DevicesListed(vec![stick(&mount)]));
    h.send(Msg::DevicesListed(Vec::new()));
    h.settle();
    assert_eq!(h.app().tab().current, mount, "the folder itself is still there");
    h.send(Msg::DevicesListed(vec![stick(&mount)]));
    std::fs::remove_dir_all(&mount).unwrap();
    h.send(Msg::DevicesListed(Vec::new()));
    h.settle();
    assert_eq!(h.app().tab().current, dirs::home_dir().unwrap());
}

#[test]
fn a_folder_of_a_device_is_called_by_the_name_of_the_device() {
    let dir = fixture("device-crumbs");
    let deep = dir.join("sub/deep");
    std::fs::create_dir_all(&deep).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::DevicesListed(vec![stick(&dir.join("sub"))]));
    h.send(Msg::Go(deep));
    h.settle();
    let depth = dir.join("sub").components().count();
    let crumb = |h: &mut H, index: usize| h.text(format!("crumb-{index}-label").as_str());
    assert_eq!(crumb(&mut h, depth - 1).as_deref(), Some("Stick"));
    assert_eq!(crumb(&mut h, depth).as_deref(), Some("deep"));
    h.rect(format!("crumb-{}", depth - 2).as_str()).unwrap_err();
    h.click(format!("crumb-{}", depth - 1).as_str()).unwrap();
    h.send(Msg::NewTab);
    h.settle();
    assert_eq!(h.app().tab().current, dir.join("sub"));
    assert_eq!(h.text("tab-0-label").as_deref(), Some("Stick"));
    assert_eq!(h.app().window_title, "Stick - mykrut");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A bookmark, a place, a crumb and a mounted device are folders first: what one offers, all do.
#[test]
fn a_folder_has_the_same_entries_wherever_it_is_shown() {
    let dir = fixture("folder-menus");
    let mut h = harness(&dir);
    let bookmarked = dir.join("sub");
    h.send(Msg::CrumbMenu(50.0, 50.0, dir.clone()));
    let base = h.app().menu.as_ref().unwrap().actions.clone();
    assert!(base.contains(&Action::AddBookmark));
    h.send(Msg::CrumbMenu(50.0, 50.0, bookmarked.clone()));
    h.send(Msg::MenuPick(
        base.iter().position(|a| *a == Action::AddBookmark).unwrap(),
    ));
    h.send(Msg::DevicesListed(vec![stick(&dir.join("sub"))]));
    let entries = [
        SideEntry::Bookmark(bookmarked.clone()),
        SideEntry::Device("/dev/sdb1".to_owned()),
        SideEntry::Place(bookmarked),
    ];
    for entry in entries {
        h.send(Msg::SideMenu(50.0, 50.0, entry.clone()));
        h.settle();
        let actions = h.app().menu.as_ref().unwrap().actions.clone();
        for action in &base {
            let left_out = match action {
                Action::AddBookmark => true,
                Action::Group(_) => matches!(entry, SideEntry::Device(_)),
                _ => false,
            };
            assert_eq!(actions.contains(action), !left_out, "{entry:?} {action:?}");
        }
        assert_eq!(actions.last(), Some(&Action::Properties));
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn menus_of_folders_outside_the_files_show_no_keys_that_act_on_the_selection() {
    let dir = fixture("side-menu-keys");
    let mut h = harness(&dir);
    let keys = |h: &mut H| -> Vec<String> {
        (0..h.app().menu.as_ref().unwrap().actions.len())
            .filter_map(|i| h.text(format!("context-menu-item-{i}-shortcut").as_str()))
            .collect()
    };
    right_click(&mut h, "place-0");
    assert_eq!(keys(&mut h), Vec::<String>::new());
    h.send(Msg::CrumbMenu(200.0, 100.0, dir.join("sub")));
    h.settle();
    assert_eq!(keys(&mut h), Vec::<String>::new());
    h.send(Msg::OpenMenu(300.0, 200.0, Some(0)));
    h.settle();
    assert!(keys(&mut h).contains(&"Ctrl+C".to_owned()));
    fs::remove_dir_all(&dir).unwrap();
}
