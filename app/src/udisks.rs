//! `UDisks2` over the system bus: the list of filesystems from `GetManagedObjects`, mount, unmount, eject and a signal
//! watcher that replaces polling. `list_from` is pure so the classification is tested without a bus.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use futures_lite::StreamExt;
use tracing::debug;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant, message::Type};

use crate::{
    device_error::DeviceError,
    devices::{Device, DeviceIcon, DeviceKind},
};

const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const LOOP: &str = "org.freedesktop.UDisks2.Loop";
const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
const USER_MOUNTS: [&str; 3] = ["/media", "/run/media", "/mnt"];
const MOUNT_RETRIES: usize = 15;
/// An unmounted internal partition below it is one of the system (boot, recovery), not a place for files.
const INTERNAL_DATA_LEAST: u64 = 2 << 30;
/// Where the boot loader and packages mount what nobody opens.
const SYSTEM_MOUNTS: [&str; 5] = ["/boot", "/efi", "/snap", "/var/lib/snapd", "/var/snap"];
/// Partition types nobody opens: EFI, extended boot loader, Windows recovery, EFI on an MBR disk.
const SYSTEM_PARTITIONS: [&str; 4] = [
    "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
    "bc13c2ff-59e6-4262-a352-b275fd6f7172",
    "de94bba4-06d1-4d40-a16a-bfd50179d6ac",
    "0xef",
];
/// File systems that span several disks, each of which `UDisks2` shows with the same id.
const SPANNING: &str = "btrfs";

pub type Props = HashMap<String, OwnedVariant>;
pub type Interfaces = HashMap<String, Props>;
pub type Objects = HashMap<String, Interfaces>;

fn prop<T: TryFrom<OwnedVariant>>(props: &Props, name: &str) -> Option<T> {
    props.get(name)?.try_clone().ok()?.try_into().ok()
}

fn text(props: &Props, name: &str) -> String {
    prop::<String>(props, name).unwrap_or_default()
}

fn byte_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes.split(|&b| b == 0).next().unwrap_or_default()).into_owned()
}

fn mount_points(props: &Props) -> Vec<PathBuf> {
    prop::<Vec<Vec<u8>>>(props, "MountPoints")
        .unwrap_or_default()
        .iter()
        .map(|p| PathBuf::from(byte_string(p)))
        .collect()
}

pub fn block_on<T>(future: impl std::future::Future<Output = T>) -> Result<T, DeviceError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map(|runtime| runtime.block_on(future))
        .map_err(|e| DeviceError::Other(e.to_string()))
}

pub async fn system_connection() -> Result<Connection, DeviceError> {
    // a test (the explorer clicks everywhere) never lists, unmounts or ejects a disk of the machine it runs on
    if cfg!(test) {
        return Err(DeviceError::MockMode);
    }
    Ok(Connection::system().await?)
}

/// The device was mounted by the user (or for them) and not by the system at its start.
pub fn is_user_mount(mount: &Path) -> bool {
    USER_MOUNTS.iter().any(|prefix| mount.starts_with(prefix))
}

/// The one place to open a file system at that is mounted at several (subvolumes, bind mounts).
fn main_mount(mounts: &[PathBuf]) -> Option<&PathBuf> {
    mounts
        .iter()
        .min_by_key(|mount| (!is_user_mount(mount), mount.components().count()))
}

/// The other disks of a file system that spans several: of each only the mounted one, or the first, is listed.
fn is_other_part(path: &str, interfaces: &Interfaces, objects: &Objects) -> bool {
    let id = |interfaces: &Interfaces| {
        let block = interfaces.get(BLOCK)?;
        (text(block, "IdType") == SPANNING)
            .then(|| text(block, "IdUUID"))
            .filter(|id| !id.is_empty())
    };
    let rank = |path: &str, interfaces: &Interfaces| {
        let unmounted = interfaces.get(FILESYSTEM).is_none_or(|fs| mount_points(fs).is_empty());
        (unmounted, path.to_owned())
    };
    let Some(own) = id(interfaces) else {
        return false;
    };
    objects
        .iter()
        .any(|(other, parts)| id(parts).is_some_and(|id| id == own) && rank(other, parts) < rank(path, interfaces))
}

/// Classifies the managed objects into the devices the sidebar shows: every file system wherever it is mounted, and the
/// partitions that can be mounted. The one mounted at `/` is left out, because the sidebar has it as "File System", and
/// what only the system uses.
pub fn list_from(objects: &Objects) -> Vec<Device> {
    let mut devices: Vec<Device> = objects
        .iter()
        .filter(|(path, interfaces)| !is_other_part(path, interfaces, objects))
        .filter_map(|(path, interfaces)| device_of(path, interfaces, objects))
        .collect();
    devices.sort_by(|a, b| (a.kind, a.name.to_lowercase(), &a.device).cmp(&(b.kind, b.name.to_lowercase(), &b.device)));
    devices
}

fn device_of(path: &str, interfaces: &Interfaces, objects: &Objects) -> Option<Device> {
    let block = interfaces.get(BLOCK)?;
    let locked = interfaces.contains_key(ENCRYPTED) && !interfaces.contains_key(FILESYSTEM);
    let unlocked = interfaces
        .get(ENCRYPTED)
        .and_then(|e| prop::<OwnedObjectPath>(e, "CleartextDevice"))
        .is_some_and(|p| p.as_str() != "/");
    if locked && unlocked {
        // its cleartext device is listed instead, as the one to open, unmount and lock
        return None;
    }
    let backing = prop::<OwnedObjectPath>(block, "CryptoBackingDevice")
        .map(|p| p.as_str().to_owned())
        .filter(|p| p != "/");
    let no_props = Props::new();
    let filesystem = interfaces.get(FILESYSTEM).or(locked.then_some(&no_props))?;
    if prop::<bool>(block, "HintIgnore").unwrap_or(false) {
        return None;
    }
    let drive_of = |block: &Props| {
        prop::<OwnedObjectPath>(block, "Drive")
            .map(|p| p.as_str().to_owned())
            .filter(|p| p != "/")
    };
    let drive_path = drive_of(block).or_else(|| {
        backing
            .as_ref()
            .and_then(|b| objects.get(b))
            .and_then(|i| i.get(BLOCK))
            .and_then(drive_of)
    });
    let drive = drive_path
        .as_ref()
        .and_then(|p| objects.get(p))
        .and_then(|i| i.get(DRIVE));
    let removable = drive.is_some_and(|d| prop::<bool>(d, "Removable").unwrap_or(false));
    let mounts = mount_points(filesystem);
    if mounts.iter().any(|mount| mount == Path::new("/")) {
        return None;
    }
    let mount = main_mount(&mounts).cloned();
    let size = prop::<u64>(block, "Size").unwrap_or(0);
    let is_loop = interfaces.contains_key(LOOP);
    let system_partition = interfaces
        .get(PARTITION)
        .map(|partition| text(partition, "Type").to_lowercase())
        .is_some_and(|kind| SYSTEM_PARTITIONS.contains(&kind.as_str()));
    let shown = match &mount {
        Some(mount) if is_user_mount(mount) => true,
        Some(mount) => !is_loop && !SYSTEM_MOUNTS.iter().any(|prefix| mount.starts_with(prefix)),
        None => removable || (!is_loop && !system_partition && size >= INTERNAL_DATA_LEAST),
    };
    if !shown {
        return None;
    }
    let device = byte_string(&prop::<Vec<u8>>(block, "Device").unwrap_or_default());
    let label = text(block, "IdLabel");
    // the model names the drive, which says little about one of the partitions of an internal disk
    let unnamed = if removable {
        drive.map_or_default(vendor_model)
    } else {
        mount
            .as_deref()
            .and_then(Path::file_name)
            .map_or_else(|| volume_name(size), |name| name.to_string_lossy().into_owned())
    };
    let name = [label, text(block, "HintName"), unnamed]
        .into_iter()
        .find(|n| !n.trim().is_empty())
        .unwrap_or_else(|| device.rsplit('/').next().unwrap_or(&device).to_owned());
    Some(Device {
        device,
        object: Some(path.to_owned()),
        drive: drive_path,
        name,
        mount,
        size,
        space: None,
        kind: if removable {
            DeviceKind::Removable
        } else {
            DeviceKind::Internal
        },
        can_eject: drive.is_some_and(|d| {
            removable
                && (prop::<bool>(d, "Ejectable").unwrap_or(false) || prop::<bool>(d, "CanPowerOff").unwrap_or(false))
        }),
        locked,
        crypto_backing: backing,
        icon: DeviceIcon::Disk,
    })
}

fn volume_name(size: u64) -> String {
    if size == 0 {
        return String::new();
    }
    crate::i18n::trf("{size} volume", &[("size", &crate::format_util::human_size(size))])
}

fn vendor_model(drive: &Props) -> String {
    format!("{} {}", text(drive, "Vendor"), text(drive, "Model"))
        .trim()
        .to_owned()
}

pub async fn list(connection: &Connection) -> Result<Vec<Device>, DeviceError> {
    let proxy = zbus::fdo::ObjectManagerProxy::builder(connection)
        .destination(SERVICE)
        .path(ROOT)
        .build()
        .await?;
    let managed = proxy.get_managed_objects().await.map_err(zbus::Error::from)?;
    let objects: Objects = managed
        .into_iter()
        .map(|(path, interfaces)| {
            let interfaces = interfaces
                .into_iter()
                .map(|(name, props)| (name.as_str().to_owned(), props))
                .collect();
            (path.as_str().to_owned(), interfaces)
        })
        .collect();
    Ok(list_from(&objects))
}

async fn call(
    connection: &Connection,
    path: &str,
    interface: &str,
    method: &str,
) -> Result<zbus::Message, DeviceError> {
    let options: HashMap<&str, Variant<'_>> = HashMap::new();
    Ok(connection
        .call_method(Some(SERVICE), path, Some(interface), method, &(options,))
        .await?)
}

/// Attaches a disk image as a read-only loop device and mounts it; the new block object can take a moment to get its
/// filesystem interface, so the mount is retried.
pub async fn mount_image(connection: &Connection, image: &std::path::Path) -> Result<PathBuf, DeviceError> {
    let file = std::fs::File::open(image).map_err(|e| DeviceError::Other(crate::errors::io_at(image, &e)))?;
    let options = HashMap::from([("read-only", Variant::from(true))]);
    let reply = connection
        .call_method(
            Some(SERVICE),
            format!("{ROOT}/Manager"),
            Some("org.freedesktop.UDisks2.Manager"),
            "LoopSetup",
            &(zbus::Fd::from(&file), options),
        )
        .await?;
    let block: OwnedObjectPath = reply.body().deserialize()?;
    mount_with_retries(connection, block.as_str()).await
}

async fn mount_with_retries(connection: &Connection, block: &str) -> Result<PathBuf, DeviceError> {
    let mut last = DeviceError::NotADevice;
    for _ in 0..MOUNT_RETRIES {
        match mount(connection, block).await {
            Ok(path) => return Ok(path),
            Err(e) => last = e,
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Err(last)
}

pub async fn mount(connection: &Connection, block: &str) -> Result<PathBuf, DeviceError> {
    let reply = call(connection, block, FILESYSTEM, "Mount").await?;
    let path: String = reply.body().deserialize()?;
    Ok(PathBuf::from(path))
}

/// Unlocks an encrypted volume and mounts the cleartext device that appears; a wrong passphrase is [`DeviceError::WrongPassphrase`].
pub async fn unlock_and_mount(connection: &Connection, block: &str, passphrase: &str) -> Result<PathBuf, DeviceError> {
    let options: HashMap<&str, Variant<'_>> = HashMap::new();
    let reply = connection
        .call_method(Some(SERVICE), block, Some(ENCRYPTED), "Unlock", &(passphrase, options))
        .await
        .map_err(|e| match DeviceError::from(e) {
            DeviceError::Other(text) if is_wrong_passphrase(&text) => DeviceError::WrongPassphrase,
            other => other,
        })?;
    let cleartext: OwnedObjectPath = reply.body().deserialize()?;
    mount_with_retries(connection, cleartext.as_str()).await
}

/// cryptsetup reports a wrong passphrase as EPERM ("Operation not permitted"), older versions say so in words.
pub(crate) fn is_wrong_passphrase(text: &str) -> bool {
    let text = text.to_lowercase();
    ["passphrase", "operation not permitted", "incorrect"]
        .iter()
        .any(|m| text.contains(m))
}

pub async fn unmount(connection: &Connection, block: &str) -> Result<(), DeviceError> {
    call(connection, block, FILESYSTEM, "Unmount").await.map(|_| ())
}

/// Unmounts `device` and locks its encrypted volume when it is the cleartext of one, like Nautilus and Nemo do.
pub async fn unmount_and_lock(connection: &Connection, device: &Device) -> Result<(), DeviceError> {
    let block = device.object.as_deref().ok_or(DeviceError::NotADevice)?;
    if device.mount.is_some() {
        unmount(connection, block).await?;
    }
    match &device.crypto_backing {
        Some(backing) => call(connection, backing, ENCRYPTED, "Lock").await.map(|_| ()),
        None => Ok(()),
    }
}

/// Ejects the drive, or powers it off when it cannot eject (a USB stick); the caller unmounts its filesystems first.
pub async fn eject(connection: &Connection, drive: &str) -> Result<(), DeviceError> {
    match call(connection, drive, DRIVE, "Eject").await {
        Ok(_) => Ok(()),
        Err(_) => call(connection, drive, DRIVE, "PowerOff").await.map(|_| ()),
    }
}

/// Waits for `UDisks2` signals that can change the list (objects added or removed, mount points or media changed) and
/// calls `changed` for each; returns when the bus connection ends.
pub async fn watch(connection: &Connection, changed: &(dyn Fn() + Sync)) -> Result<(), DeviceError> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)
        .path_namespace(ROOT)
        .build()?;
    let mut signals = MessageStream::for_match_rule(rule, connection, None).await?;
    while let Some(signal) = signals.next().await {
        match signal {
            Ok(_) => changed(),
            Err(e) => return Err(e.into()),
        }
    }
    debug!("UDisks2 signal stream ended");
    Ok(())
}

pub const RECONNECT: Duration = Duration::from_secs(30);
