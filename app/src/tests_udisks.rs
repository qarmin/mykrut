//! The `UDisks2` client against a fake `UDisks2` service on a private bus (`dbus-daemon --session`), so mount, unmount,
//! eject and the signal watcher run for real without touching the machine's devices.

#![expect(
    clippy::needless_pass_by_value,
    clippy::unused_self,
    clippy::used_underscore_binding,
    reason = "zbus interface methods of a fake service"
)]
use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use zbus::{Connection, OwnedVariant, interface};

use crate::{devices::DeviceKind, udisks};

const DRIVE: &str = "/org/freedesktop/UDisks2/drives/Stick";
pub(crate) const BLOCK: &str = "/org/freedesktop/UDisks2/block_devices/sdb1";

struct FakeDrive {
    ejected: Arc<Mutex<bool>>,
}

#[interface(name = "org.freedesktop.UDisks2.Drive")]
impl FakeDrive {
    fn eject(&self, _options: HashMap<String, OwnedVariant>) {
        *self.ejected.lock().unwrap() = true;
    }

    #[zbus(property)]
    fn removable(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn ejectable(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn vendor(&self) -> String {
        "Acme".to_owned()
    }

    #[zbus(property)]
    fn model(&self) -> String {
        "Flash".to_owned()
    }
}

struct FakeBlock;

#[interface(name = "org.freedesktop.UDisks2.Block")]
impl FakeBlock {
    #[zbus(property)]
    fn device(&self) -> Vec<u8> {
        b"/dev/sdb1\0".to_vec()
    }

    #[zbus(property)]
    fn id_label(&self) -> String {
        "My Stick".to_owned()
    }

    #[zbus(property)]
    fn size(&self) -> u64 {
        8_000_000_000
    }

    #[zbus(property)]
    fn hint_system(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn hint_ignore(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn drive(&self) -> zbus::OwnedObjectPath {
        zbus::OwnedObjectPath::try_from(DRIVE).unwrap()
    }
}

pub(crate) struct FakeFilesystem {
    pub(crate) mounted: Arc<Mutex<Option<String>>>,
}

#[interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl FakeFilesystem {
    fn mount(&self, _options: HashMap<String, OwnedVariant>) -> String {
        let path = "/run/media/user/My Stick".to_owned();
        *self.mounted.lock().unwrap() = Some(path.clone());
        path
    }

    fn unmount(&self, _options: HashMap<String, OwnedVariant>) {
        *self.mounted.lock().unwrap() = None;
    }

    #[zbus(property)]
    fn mount_points(&self) -> Vec<Vec<u8>> {
        self.mounted
            .lock()
            .unwrap()
            .iter()
            .map(|p| format!("{p}\0").into_bytes())
            .collect()
    }
}

struct FakeManager {
    image: Arc<Mutex<Vec<u8>>>,
}

#[interface(name = "org.freedesktop.UDisks2.Manager")]
impl FakeManager {
    fn loop_setup(&self, fd: zbus::OwnedFd, options: &HashMap<String, OwnedVariant>) -> zbus::OwnedObjectPath {
        use std::os::fd::AsRawFd;
        assert!(options.contains_key("read-only"));
        *self.image.lock().unwrap() = std::fs::read(format!("/proc/self/fd/{}", fd.as_raw_fd())).unwrap();
        zbus::OwnedObjectPath::try_from(BLOCK).unwrap()
    }
}

struct FakeEncrypted;

#[interface(name = "org.freedesktop.UDisks2.Encrypted")]
impl FakeEncrypted {
    fn unlock(
        &self,
        passphrase: &str,
        _options: HashMap<String, OwnedVariant>,
    ) -> zbus::fdo::Result<zbus::OwnedObjectPath> {
        if passphrase == "open sesame" {
            Ok(zbus::OwnedObjectPath::try_from(BLOCK).unwrap())
        } else {
            Err(zbus::fdo::Error::Failed(
                "Error unlocking /dev/sdc1: Failed to activate device: Operation not permitted".to_owned(),
            ))
        }
    }
}

pub(crate) struct Bus(Child);

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(crate) fn start_bus() -> Option<(Bus, String)> {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address"])
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut address = String::new();
    BufReader::new(child.stdout.take()?).read_line(&mut address).ok()?;
    let bus = Bus(child);
    Some((bus, address.trim().to_owned()))
}

pub(crate) async fn connect(address: &str) -> Connection {
    zbus::connection::Builder::address(address).build().await.unwrap()
}

async fn serve(address: &str, mounted: Arc<Mutex<Option<String>>>, ejected: Arc<Mutex<bool>>) -> Connection {
    zbus::connection::Builder::address(address)
        .name("org.freedesktop.UDisks2")
        .serve_at("/org/freedesktop/UDisks2", zbus::fdo::ObjectManager)
        .serve_at(DRIVE, FakeDrive { ejected })
        .serve_at(BLOCK, FakeBlock)
        .serve_at(BLOCK, FakeFilesystem { mounted })
        .build()
        .await
        .unwrap()
}

#[test]
fn lists_mounts_unmounts_and_ejects_through_a_fake_udisks() {
    let Some((_bus, address)) = start_bus() else {
        return;
    };
    let mounted = Arc::new(Mutex::new(None));
    let ejected = Arc::new(Mutex::new(false));
    let seen = Arc::new(AtomicUsize::new(0));
    let watcher_seen = seen.clone();
    let waiting_seen = seen.clone();
    let watch_address = address.clone();
    let (mounted_for_service, ejected_for_service) = (mounted.clone(), ejected.clone());
    udisks::block_on(async move {
        let service = serve(&address, mounted_for_service, ejected_for_service).await;
        let client = connect(&address).await;

        let devices = udisks::list(&client).await.unwrap();
        assert_eq!(devices.len(), 1, "{devices:?}");
        let stick = devices.first().unwrap();
        assert_eq!((stick.name.as_str(), stick.kind), ("My Stick", DeviceKind::Removable));
        assert_eq!(stick.device, "/dev/sdb1");
        assert_eq!(stick.object.as_deref(), Some(BLOCK));
        assert_eq!(stick.drive.as_deref(), Some(DRIVE));
        assert!(stick.can_eject && stick.mount.is_none());

        std::thread::spawn(move || {
            let _ = udisks::block_on(async move {
                let watcher = connect(&watch_address).await;
                udisks::watch(&watcher, &|| {
                    watcher_seen.fetch_add(1, Ordering::SeqCst);
                })
                .await
            });
        });
        tokio::time::sleep(Duration::from_millis(500)).await;

        let path = udisks::mount(&client, BLOCK).await.unwrap();
        assert_eq!(path, std::path::PathBuf::from("/run/media/user/My Stick"));
        let devices = udisks::list(&client).await.unwrap();
        assert_eq!(devices.first().and_then(|d| d.mount.clone()), Some(path));

        service
            .emit_signal(
                None::<&str>,
                BLOCK,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                &(
                    "org.freedesktop.UDisks2.Filesystem",
                    HashMap::<String, zbus::Variant<'_>>::new(),
                    Vec::<String>::new(),
                ),
            )
            .await
            .unwrap();
        for _ in 0..50 {
            if waiting_seen.load(Ordering::SeqCst) > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        udisks::unmount(&client, BLOCK).await.unwrap();
        assert!(mounted.lock().unwrap().is_none());
        udisks::eject(&client, DRIVE).await.unwrap();
        assert!(*ejected.lock().unwrap());
    })
    .unwrap();
    assert!(seen.load(Ordering::SeqCst) > 0, "the watcher must hear a signal");
}

#[test]
fn the_root_is_left_out_and_every_other_mount_is_kept() {
    use crate::udisks::{Interfaces, Objects, Props};
    let variant = |v: zbus::Variant<'_>| OwnedVariant::try_from(v).unwrap();
    let block = |mount: &str, system: bool| -> Interfaces {
        let mut block = Props::new();
        block.insert("Device".into(), variant(b"/dev/nvme0n1p2\0".to_vec().into()));
        block.insert("HintSystem".into(), variant(system.into()));
        block.insert("Size".into(), variant(500_000_000_000_u64.into()));
        block.insert("IdLabel".into(), variant("Data".to_owned().into()));
        let mut fs = Props::new();
        let points: Vec<Vec<u8>> = (!mount.is_empty())
            .then(|| format!("{mount}\0").into_bytes())
            .into_iter()
            .collect();
        fs.insert("MountPoints".into(), variant(points.into()));
        HashMap::from([
            ("org.freedesktop.UDisks2.Block".to_owned(), block),
            ("org.freedesktop.UDisks2.Filesystem".to_owned(), fs),
        ])
    };
    let names = |mount: &str, system: bool| -> Vec<String> {
        let objects: Objects = HashMap::from([(
            "/org/freedesktop/UDisks2/block_devices/x".to_owned(),
            block(mount, system),
        )]);
        udisks::list_from(&objects).into_iter().map(|d| d.name).collect()
    };
    assert!(names("/", true).is_empty());
    assert!(names("/boot/efi", true).is_empty());
    assert_eq!(names("/home", true), ["Data"]);
    assert_eq!(names("/mnt/data", true), ["Data"]);
    assert_eq!(names("", false), ["Data"]);
    assert_eq!(names("", true), ["Data"]);
}

#[test]
fn a_disk_image_is_attached_as_a_loop_device_and_mounted() {
    let Some((_bus, address)) = start_bus() else {
        return;
    };
    let dir = crate::tests::fixture("loop-image");
    let image = dir.join("disk.iso");
    std::fs::write(&image, b"ISO9660").unwrap();
    let (mounted, image_seen) = (Arc::new(Mutex::new(None)), Arc::new(Mutex::new(Vec::new())));
    let seen = image_seen.clone();
    udisks::block_on(async move {
        let _service = zbus::connection::Builder::address(address.as_str())
            .name("org.freedesktop.UDisks2")
            .serve_at("/org/freedesktop/UDisks2", zbus::fdo::ObjectManager)
            .serve_at("/org/freedesktop/UDisks2/Manager", FakeManager { image: seen })
            .serve_at(BLOCK, FakeFilesystem { mounted })
            .build()
            .await
            .unwrap();
        let client = connect(&address).await;
        let path = udisks::mount_image(&client, &image).await.unwrap();
        assert_eq!(path, std::path::PathBuf::from("/run/media/user/My Stick"));
    })
    .unwrap();
    assert_eq!(
        image_seen.lock().unwrap().as_slice(),
        b"ISO9660",
        "the service got a usable file descriptor"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_iso_and_img_files_are_disk_images() {
    use crate::devices::is_disk_image;
    assert!(is_disk_image(std::path::Path::new("a/Debian.ISO")));
    assert!(is_disk_image(std::path::Path::new("disk.img")));
    assert!(!is_disk_image(std::path::Path::new("notes.txt")));
    assert!(!is_disk_image(std::path::Path::new("iso")));
}

#[test]
fn an_encrypted_volume_without_a_filesystem_is_listed_as_locked() {
    use crate::udisks::{Objects, Props};
    let variant = |v: zbus::Variant<'_>| OwnedVariant::try_from(v).unwrap();
    let mut block = Props::new();
    block.insert("Device".into(), variant(b"/dev/sdc1\0".to_vec().into()));
    block.insert("Size".into(), variant(4_000_000_000_u64.into()));
    block.insert("HintSystem".into(), variant(false.into()));
    block.insert("IdLabel".into(), variant("Vault".to_owned().into()));
    let objects: Objects = HashMap::from([(
        "/org/freedesktop/UDisks2/block_devices/sdc1".to_owned(),
        HashMap::from([
            ("org.freedesktop.UDisks2.Block".to_owned(), block),
            ("org.freedesktop.UDisks2.Encrypted".to_owned(), Props::new()),
        ]),
    )]);
    let devices = udisks::list_from(&objects);
    assert_eq!(devices.len(), 1);
    assert!(devices[0].locked && devices[0].mount.is_none());
    assert_eq!(devices[0].name, "Vault");
}

#[test]
fn only_a_wrong_passphrase_is_reported_as_one() {
    assert!(udisks::is_wrong_passphrase(
        "Error unlocking /dev/sdc1: Failed to activate device: Operation not permitted"
    ));
    assert!(!udisks::is_wrong_passphrase("Device is busy"));
}

#[test]
fn an_encrypted_volume_is_unlocked_and_mounted_and_a_wrong_passphrase_is_recognised() {
    let Some((_bus, address)) = start_bus() else {
        return;
    };
    let mounted = Arc::new(Mutex::new(None));
    udisks::block_on(async move {
        let _service = zbus::connection::Builder::address(address.as_str())
            .name("org.freedesktop.UDisks2")
            .serve_at("/org/freedesktop/UDisks2", zbus::fdo::ObjectManager)
            .serve_at("/org/freedesktop/UDisks2/block_devices/sdc1", FakeEncrypted)
            .serve_at(BLOCK, FakeFilesystem { mounted })
            .build()
            .await
            .unwrap();
        let client = connect(&address).await;
        let vault = "/org/freedesktop/UDisks2/block_devices/sdc1";
        let wrong = udisks::unlock_and_mount(&client, vault, "nope").await.unwrap_err();
        assert_eq!(wrong, crate::device_error::DeviceError::WrongPassphrase);
        let path = udisks::unlock_and_mount(&client, vault, "open sesame").await.unwrap();
        assert_eq!(path, std::path::PathBuf::from("/run/media/user/My Stick"));
    })
    .unwrap();
}

struct BusyFilesystem;

#[interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl BusyFilesystem {
    fn unmount(&self, _options: HashMap<String, OwnedVariant>) -> Result<(), FakeError> {
        Err(FakeError::DeviceBusy(
            "Error unmounting /dev/sdb1: target is busy".to_owned(),
        ))
    }

    fn mount(&self, _options: HashMap<String, OwnedVariant>) -> Result<String, FakeError> {
        Err(FakeError::NotAuthorizedDismissed("Not authorized".to_owned()))
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.UDisks2.Error")]
enum FakeError {
    #[zbus(error)]
    Zbus(zbus::Error),
    DeviceBusy(String),
    NotAuthorizedDismissed(String),
}

#[test]
fn refusals_of_udisks_are_told_apart_by_the_name_of_the_error() {
    use crate::device_error::DeviceError;
    let Some((_bus, address)) = start_bus() else {
        return;
    };
    udisks::block_on(async move {
        let _service = zbus::connection::Builder::address(address.as_str())
            .name("org.freedesktop.UDisks2")
            .serve_at(BLOCK, BusyFilesystem)
            .build()
            .await
            .unwrap();
        let client = connect(&address).await;
        assert_eq!(
            udisks::unmount(&client, BLOCK).await.unwrap_err(),
            DeviceError::Busy(Vec::new())
        );
        assert_eq!(udisks::mount(&client, BLOCK).await.unwrap_err(), DeviceError::Dismissed);
    })
    .unwrap();
}
