//! Unlocked encrypted volumes: listed once (as their cleartext device, on the drive of the encrypted one) and locked
//! again when unmounted, against a fake `UDisks2` service like `tests_udisks.rs`.

#![expect(clippy::used_underscore_binding, reason = "zbus interface method of a fake service")]
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use zbus::{OwnedObjectPath, OwnedVariant, interface};

use crate::{
    devices::{Device, DeviceKind},
    tests_udisks::{BLOCK, FakeFilesystem, connect, start_bus},
    udisks::{self, Objects, Props},
};

const VAULT: &str = "/org/freedesktop/UDisks2/block_devices/sdc1";
const CLEARTEXT: &str = "/org/freedesktop/UDisks2/block_devices/dm_2d0";
const STICK: &str = "/org/freedesktop/UDisks2/drives/Stick";

fn variant(v: zbus::Variant<'_>) -> OwnedVariant {
    OwnedVariant::try_from(v).unwrap()
}

fn path(p: &str) -> OwnedVariant {
    variant(OwnedObjectPath::try_from(p).unwrap().into())
}

fn unlocked_vault() -> Objects {
    let mut vault = Props::new();
    vault.insert("Device".into(), variant(b"/dev/sdc1\0".to_vec().into()));
    vault.insert("Drive".into(), path(STICK));
    vault.insert("HintSystem".into(), variant(false.into()));
    let mut encrypted = Props::new();
    encrypted.insert("CleartextDevice".into(), path(CLEARTEXT));
    let mut cleartext = Props::new();
    cleartext.insert("Device".into(), variant(b"/dev/dm-0\0".to_vec().into()));
    cleartext.insert("Drive".into(), path("/"));
    cleartext.insert("CryptoBackingDevice".into(), path(VAULT));
    cleartext.insert("IdLabel".into(), variant("Vault".to_owned().into()));
    cleartext.insert("HintSystem".into(), variant(false.into()));
    let mut filesystem = Props::new();
    filesystem.insert(
        "MountPoints".into(),
        variant(vec![b"/run/media/user/Vault\0".to_vec()].into()),
    );
    let mut drive = Props::new();
    drive.insert("Removable".into(), variant(true.into()));
    drive.insert("Ejectable".into(), variant(true.into()));
    HashMap::from([
        (
            VAULT.to_owned(),
            HashMap::from([
                ("org.freedesktop.UDisks2.Block".to_owned(), vault),
                ("org.freedesktop.UDisks2.Encrypted".to_owned(), encrypted),
            ]),
        ),
        (
            CLEARTEXT.to_owned(),
            HashMap::from([
                ("org.freedesktop.UDisks2.Block".to_owned(), cleartext),
                ("org.freedesktop.UDisks2.Filesystem".to_owned(), filesystem),
            ]),
        ),
        (
            STICK.to_owned(),
            HashMap::from([("org.freedesktop.UDisks2.Drive".to_owned(), drive)]),
        ),
    ])
}

#[test]
fn an_unlocked_volume_is_listed_once_on_the_drive_of_its_encrypted_volume() {
    let devices = udisks::list_from(&unlocked_vault());
    assert_eq!(devices.len(), 1, "{devices:?}");
    let vault = &devices[0];
    assert_eq!(vault.name, "Vault");
    assert!(!vault.locked);
    assert_eq!(vault.crypto_backing.as_deref(), Some(VAULT));
    assert_eq!(vault.drive.as_deref(), Some(STICK));
    assert_eq!(vault.kind, DeviceKind::Removable);
    assert!(vault.can_eject);
}

struct FakeEncrypted {
    locked: Arc<Mutex<bool>>,
}

#[interface(name = "org.freedesktop.UDisks2.Encrypted")]
impl FakeEncrypted {
    fn lock(&self, _options: HashMap<String, OwnedVariant>) {
        *self.locked.lock().unwrap() = true;
    }
}

#[test]
fn unmounting_an_unlocked_volume_locks_it_again() {
    let Some((_bus, address)) = start_bus() else {
        return;
    };
    let mounted = Arc::new(Mutex::new(Some("/run/media/user/Vault".to_owned())));
    let locked = Arc::new(Mutex::new(false));
    let (seen_mounted, seen_locked) = (mounted.clone(), locked.clone());
    udisks::block_on(async move {
        let _service = zbus::connection::Builder::address(address.as_str())
            .name("org.freedesktop.UDisks2")
            .serve_at(VAULT, FakeEncrypted { locked })
            .serve_at(BLOCK, FakeFilesystem { mounted })
            .build()
            .await
            .unwrap();
        let client = connect(&address).await;
        let device = Device {
            object: Some(BLOCK.to_owned()),
            mount: Some("/run/media/user/Vault".into()),
            crypto_backing: Some(VAULT.to_owned()),
            ..Device::default()
        };
        udisks::unmount_and_lock(&client, &device).await.unwrap();
    })
    .unwrap();
    assert_eq!(*seen_mounted.lock().unwrap(), None, "unmounted first");
    assert!(*seen_locked.lock().unwrap(), "then locked");
}

#[test]
fn an_unlocked_volume_that_is_not_mounted_offers_lock_in_the_sidebar() {
    let dir = crate::tests::fixture("lock-button");
    let mut h = crate::tests::harness(&dir);
    let unlocked = Device {
        name: "Vault".into(),
        object: Some(CLEARTEXT.to_owned()),
        crypto_backing: Some(VAULT.to_owned()),
        ..Device::default()
    };
    let mounted = Device {
        mount: Some(dir.clone()),
        ..unlocked.clone()
    };
    h.send(crate::model::Msg::DevicesListed(vec![unlocked, mounted]));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.rect("lock-0").unwrap();
    h.rect("unmount-0").unwrap_err();
    assert!(h.rect("lock-1").is_err(), "a mounted one is locked by Unmount");
    h.rect("unmount-1").unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}
