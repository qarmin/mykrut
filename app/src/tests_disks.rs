//! Which file systems of a machine the sidebar lists, on samples of `UDisks2` objects.

use std::collections::HashMap;

use zbus::{OwnedVariant, Variant};

use crate::{
    devices::{Device, DeviceKind},
    side_menu::DeviceCommand,
    udisks::{self, Interfaces, Objects, Props},
};

const GB: u64 = 1 << 30;
const EFI: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";
const LINUX_DATA: &str = "0fc63daf-8483-4772-8e79-3d69d8477de4";
const PREFIX: &str = "org.freedesktop.UDisks2";

fn variant(value: Variant<'_>) -> OwnedVariant {
    OwnedVariant::try_from(value).unwrap()
}

fn text(value: &str) -> OwnedVariant {
    variant(value.to_owned().into())
}

/// An object of a block device while its interfaces are put together.
struct Sample {
    name: &'static str,
    block: Props,
    others: HashMap<&'static str, Props>,
}

/// A partition of an internal disk, as `UDisks2` describes it: a system device unless told otherwise.
fn internal(name: &'static str, size: u64) -> Sample {
    let device = format!("/dev/{name}\0").into_bytes();
    let block = Props::from([
        ("Device".to_owned(), variant(device.into())),
        ("Size".to_owned(), variant(size.into())),
        ("HintSystem".to_owned(), variant(true.into())),
        ("HintIgnore".to_owned(), variant(false.into())),
    ]);
    Sample {
        name,
        block,
        others: HashMap::new(),
    }
}

impl Sample {
    fn block(mut self, name: &str, value: &str) -> Self {
        self.block.insert(name.to_owned(), text(value));
        self
    }

    fn with(mut self, interface: &'static str, props: Props) -> Self {
        self.others.insert(interface, props);
        self
    }

    fn partition(self, kind: &str) -> Self {
        self.with("Partition", Props::from([("Type".to_owned(), text(kind))]))
    }

    fn filesystem(self, mounts: &[&str]) -> Self {
        let points: Vec<Vec<u8>> = mounts.iter().map(|m| format!("{m}\0").into_bytes()).collect();
        self.with(
            "Filesystem",
            Props::from([("MountPoints".to_owned(), variant(points.into()))]),
        )
    }
}

fn listed(samples: impl IntoIterator<Item = Sample>) -> Vec<Device> {
    let objects: Objects = samples
        .into_iter()
        .map(|sample| {
            let mut interfaces: Interfaces = sample
                .others
                .into_iter()
                .map(|(name, props)| (format!("{PREFIX}.{name}"), props))
                .collect();
            interfaces.insert(format!("{PREFIX}.Block"), sample.block);
            (
                format!("/org/freedesktop/UDisks2/block_devices/{}", sample.name),
                interfaces,
            )
        })
        .collect();
    udisks::list_from(&objects)
}

/// Name and mount point of each device, in the order of the sidebar.
fn shown(samples: impl IntoIterator<Item = Sample>) -> Vec<(String, Option<String>)> {
    listed(samples)
        .into_iter()
        .map(|d| (d.name, d.mount.map(|mount| mount.display().to_string())))
        .collect()
}

fn entry(name: &str, mount: Option<&str>) -> (String, Option<String>) {
    (name.to_owned(), mount.map(str::to_owned))
}

#[test]
fn a_usual_machine_lists_its_own_disks_and_nothing_of_the_system() {
    let machine = [
        internal("nvme0n1p1", GB / 2).partition(EFI).filesystem(&["/boot/efi"]),
        internal("nvme0n1p2", GB).partition(LINUX_DATA).filesystem(&["/boot"]),
        internal("nvme0n1p3", 300 * GB).filesystem(&["/"]),
        internal("nvme0n1p4", 16 * GB).block("IdUsage", "other"),
        internal("sda1", 900 * GB).filesystem(&["/home/me/Projekty"]),
        internal("sda2", 900 * GB)
            .block("IdLabel", "Archive")
            .filesystem(&["/data"]),
        internal("sdb1", GB / 2).partition(EFI).filesystem(&[]),
        internal("sdb2", GB / 2).filesystem(&[]),
        internal("sdb3", 200 * GB).block("IdLabel", "Windows").filesystem(&[]),
        internal("loop3", GB / 8)
            .with("Loop", Props::new())
            .filesystem(&["/snap/core22/1"]),
        internal("loop4", 3 * GB).with("Loop", Props::new()).filesystem(&[]),
    ];
    assert_eq!(
        shown(machine),
        [
            entry("Archive", Some("/data")),
            entry("Projekty", Some("/home/me/Projekty")),
            entry("Windows", None),
        ]
    );
}

#[test]
fn a_partition_without_a_name_is_named_by_its_size() {
    assert_eq!(
        shown([internal("sdb1", 500 * GB).filesystem(&[])]),
        [entry("500 GB volume", None)]
    );
}

#[test]
fn a_disk_mounted_in_several_places_is_listed_once() {
    let system = internal("sda1", 300 * GB)
        .block("IdType", "btrfs")
        .filesystem(&["/home", "/", "/var/log"]);
    assert_eq!(shown([system]), []);
    let bound = internal("sdb1", 300 * GB).filesystem(&["/srv/share/music", "/data"]);
    assert_eq!(shown([bound]), [entry("data", Some("/data"))]);
    let user = internal("sdb1", 300 * GB).filesystem(&["/srv", "/run/media/me/Disk"]);
    assert_eq!(shown([user]), [entry("Disk", Some("/run/media/me/Disk"))]);
}

#[test]
fn a_file_system_over_two_disks_is_listed_once_and_as_mounted() {
    let part = |name, mounts: &[&str]| {
        internal(name, 300 * GB)
            .block("IdType", "btrfs")
            .block("IdUUID", "one-id")
            .block("IdLabel", "Pool")
            .filesystem(mounts)
    };
    let mounted = [part("sda1", &[]), part("sdb1", &["/pool"])];
    assert_eq!(shown(mounted), [entry("Pool", Some("/pool"))]);
    assert_eq!(shown([part("sda1", &[]), part("sdb1", &[])]), [entry("Pool", None)]);
    assert_eq!(shown([part("sda1", &["/"]), part("sdb1", &[])]), []);
}

#[test]
fn a_locked_internal_volume_is_listed_until_it_is_unlocked() {
    let vault = || internal("sdc1", 300 * GB).block("IdLabel", "Vault");
    let locked = listed([vault().with("Encrypted", Props::new())]);
    assert_eq!(locked.len(), 1);
    assert!(locked[0].locked);
    assert_eq!(locked[0].kind, DeviceKind::Internal);
    let clear = zbus::OwnedObjectPath::try_from("/org/freedesktop/UDisks2/block_devices/dm_2d0").unwrap();
    let encrypted = Props::from([("CleartextDevice".to_owned(), variant(clear.into()))]);
    assert_eq!(shown([vault().with("Encrypted", encrypted)]), []);
}

#[test]
fn a_disk_the_system_mounted_has_no_button_that_unmounts_it() {
    let button = |mount: &str| {
        let devices = listed([internal("sda1", 300 * GB).filesystem(&[mount])]);
        DeviceCommand::main(&devices[0])
    };
    assert_eq!(button("/home/me/Projekty"), None);
    assert_eq!(button("/run/media/me/Disk"), Some(DeviceCommand::Unmount));
}
