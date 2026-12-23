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
    assert_eq!(h.app().dialog, Some(Dialog::UnlockDevice { index: 0, retry: false }));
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
