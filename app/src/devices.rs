use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use mykrut_core::disk_space::{self, DiskSpace};
use tracing::{info, warn};
use zelazo::app::{Inbox, Task};

use crate::{
    device_error::DeviceError,
    model::{Dialog, FileManager, Msg},
    udisks,
};

const DEBOUNCE: Duration = Duration::from_millis(250);
const USB_BUS_DIR: &str = "/dev/bus/usb";
const USB_SETTLE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeviceKind {
    #[default]
    Removable,
    Internal,
    Network,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceIcon {
    #[default]
    Disk,
    Phone,
    Server,
}

impl DeviceIcon {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Disk => "disk-removable",
            Self::Phone => "phone",
            Self::Server => "server",
        }
    }
}

/// gvfs URI schemes of phones and cameras.
pub const PHONE_SCHEMES: [&str; 2] = ["mtp", "gphoto2"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    /// `/dev/sdb1`, `gvfs:<path>` or `mock:<name>`.
    pub device: String,
    /// The `UDisks2` object path of the block device and of its drive.
    pub object: Option<String>,
    pub drive: Option<String>,
    pub name: String,
    pub mount: Option<PathBuf>,
    pub size: u64,
    pub space: Option<DiskSpace>,
    pub kind: DeviceKind,
    pub icon: DeviceIcon,
    pub can_eject: bool,
    /// An encrypted volume that needs its passphrase before it can be mounted.
    pub locked: bool,
    /// The `UDisks2` object of the encrypted volume this cleartext device was unlocked from.
    pub crypto_backing: Option<String>,
}

/// "`mtp:host=Pixel_7`" or "smb-share:server=nas,share=pub": a mount made by gvfs (phones, network shares).
fn gvfs_name(dir_name: &str) -> String {
    let (scheme, params) = dir_name.split_once(':').unwrap_or((dir_name, ""));
    let param = |key: &str| {
        params
            .split(',')
            .find_map(|p| p.strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.replace('_', " "))
    };
    match scheme {
        "smb-share" => format!(
            "{} on {}",
            param("share").unwrap_or_default(),
            param("server").unwrap_or_default()
        ),
        phone if PHONE_SCHEMES.contains(&phone) => format!(
            "{} ({})",
            param("host").unwrap_or_else(|| dir_name.to_owned()),
            scheme.to_uppercase()
        ),
        other => format!(
            "{} ({other})",
            param("host")
                .or_else(|| param("server"))
                .unwrap_or_else(|| dir_name.to_owned())
        ),
    }
}

fn gvfs_mounts(root: &Path) -> Vec<Device> {
    let Ok(read) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found: Vec<Device> = read
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| {
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            let scheme = dir_name.split_once(':').map_or(dir_name.as_str(), |(s, _)| s);
            Device {
                device: format!("gvfs:{}", entry.path().display()),
                name: gvfs_name(&dir_name),
                mount: Some(entry.path()),
                kind: DeviceKind::Network,
                icon: if PHONE_SCHEMES.contains(&scheme) {
                    DeviceIcon::Phone
                } else {
                    DeviceIcon::Server
                },
                ..Device::default()
            }
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn with_usage(mut devices: Vec<Device>) -> Vec<Device> {
    for d in &mut devices {
        d.space = d.mount.as_deref().and_then(disk_space::query).filter(|s| s.total > 0);
    }
    devices
}

pub fn gvfs_dir() -> PathBuf {
    // SAFETY: getuid has no preconditions and cannot fail.
    PathBuf::from(format!("/run/user/{}/gvfs", unsafe { libc::getuid() }))
}

fn list_devices() -> Vec<Device> {
    if crate::mock::is_mock() {
        return crate::mock::devices();
    }
    let listed = udisks::block_on(async { udisks::list(&udisks::system_connection().await?).await }).and_then(|r| r);
    let mut devices = match listed {
        Ok(found) => with_usage(found),
        Err(e) => {
            warn!(error = ?e, "no UDisks2, block devices are not listed");
            Vec::new()
        }
    };
    devices.extend(gvfs_mounts(&gvfs_dir()));
    devices.extend(crate::phones::unmounted());
    devices
}

/// Watches `UDisks2` signals and the gvfs mount directory and tells the application when the list may have changed;
/// runs on its own thread for the life of the process.
fn start_watching(inbox: Inbox<Msg>) {
    let spawned = std::thread::Builder::new()
        .name("devices-watch".to_owned())
        .spawn(move || {
            let notify = |inbox: &Inbox<Msg>| inbox.send(Msg::DevicesChanged);
            let gvfs_inbox = inbox.clone();
            let _gvfs_watch = notify::recommended_watcher(move |_| notify(&gvfs_inbox))
                .ok()
                .and_then(|mut w| {
                    use notify::Watcher;
                    w.watch(&gvfs_dir(), notify::RecursiveMode::NonRecursive)
                        .ok()
                        .map(|()| w)
                });
            let usb_inbox = inbox.clone();
            let _usb_watch = notify::recommended_watcher(move |_| {
                notify(&usb_inbox);
                let later = usb_inbox.clone();
                // gvfs adds the phone's volume a moment after the USB device node appears
                std::thread::spawn(move || {
                    std::thread::sleep(USB_SETTLE);
                    notify(&later);
                });
            })
            .ok()
            .and_then(|mut w| {
                use notify::Watcher;
                w.watch(Path::new(USB_BUS_DIR), notify::RecursiveMode::Recursive)
                    .ok()
                    .map(|()| w)
            });
            loop {
                let watched = udisks::block_on(async {
                    let connection = udisks::system_connection().await?;
                    info!("watching UDisks2");
                    udisks::watch(&connection, &|| notify(&inbox)).await
                });
                if let Err(e) = watched.and_then(|r| r) {
                    warn!(error = ?e, "UDisks2 is not available or its watch ended");
                }
                std::thread::sleep(udisks::RECONNECT);
            }
        });
    if let Err(e) = spawned {
        warn!(error = %e, "cannot start the device watcher");
    }
}

fn gio_unmount(path: &str) -> Result<(), DeviceError> {
    let out = Command::new("gio")
        .args(["mount", "-u", path])
        .output()
        .map_err(|e| DeviceError::from_gio_start(&e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(DeviceError::from_gio(&String::from_utf8_lossy(&out.stderr), path))
    }
}

fn mount_device(device: &Device) -> Result<PathBuf, DeviceError> {
    if crate::mock::is_mock() {
        return Err(DeviceError::MockMode);
    }
    if let Some(uri) = crate::phones::volume_uri(device) {
        return crate::phones::mount(uri);
    }
    let block = device.object.as_deref().ok_or(DeviceError::NotADevice)?;
    udisks::block_on(async { udisks::mount(&udisks::system_connection().await?, block).await })?
}

pub fn is_disk_image(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["iso", "img"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn mount_image(path: &std::path::Path) -> Result<PathBuf, DeviceError> {
    if crate::mock::is_mock() {
        return Err(DeviceError::MockMode);
    }
    udisks::block_on(async { udisks::mount_image(&udisks::system_connection().await?, path).await })?
}

fn unlock_device(device: &Device, passphrase: &str) -> Result<PathBuf, DeviceError> {
    if crate::mock::is_mock() {
        return Err(DeviceError::MockMode);
    }
    let block = device.object.as_deref().ok_or(DeviceError::NotADevice)?;
    udisks::block_on(async { udisks::unlock_and_mount(&udisks::system_connection().await?, block, passphrase).await })?
}

fn unmount_device(device: &Device) -> Result<(), DeviceError> {
    if crate::mock::is_mock() {
        return Err(DeviceError::MockMode);
    }
    match (&device.object, device.device.strip_prefix("gvfs:")) {
        (Some(_), _) => {
            udisks::block_on(async { udisks::unmount_and_lock(&udisks::system_connection().await?, device).await })?
        }
        (None, Some(path)) => gio_unmount(path),
        (None, None) => Err(DeviceError::NotADevice),
    }
}

/// Unmounts every filesystem of the drive (`siblings`), then ejects or powers it off.
fn eject_device(device: &Device, siblings: &[Device]) -> Result<(), DeviceError> {
    if crate::mock::is_mock() {
        return Err(DeviceError::MockMode);
    }
    let drive = device.drive.as_deref().ok_or(DeviceError::NotADevice)?;
    udisks::block_on(async {
        let connection = udisks::system_connection().await?;
        for sibling in siblings.iter().filter(|d| {
            d.drive == device.drive && d.object.is_some() && (d.mount.is_some() || d.crypto_backing.is_some())
        }) {
            udisks::unmount_and_lock(&connection, sibling)
                .await
                .map_err(|e| e.naming_programs(sibling.mount.as_deref()))?;
        }
        udisks::eject(&connection, drive).await
    })?
}

impl FileManager {
    /// Sends every tab inside one of the unmounted folders home, as Nemo and Nautilus do.
    fn leave_folders(&mut self, gone: &[PathBuf]) -> Task<Msg> {
        let inside = |path: &Path| gone.iter().any(|mount| path.starts_with(mount));
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Task::batch(self.tabs.iter_mut().filter(|tab| inside(&tab.current)).map(|tab| {
            tab.back.retain(|path| !inside(path));
            tab.forward.clear();
            tab.navigate(home.clone(), false)
        }))
    }

    pub(crate) fn unlock_task(&self, index: usize, password: String) -> Task<Msg> {
        let Some(device) = self.devices.get(index).cloned() else {
            return Task::none();
        };
        Task::run(move || match unlock_device(&device, &password) {
            Ok(path) => Msg::DeviceMounted(Some(path)),
            Err(DeviceError::WrongPassphrase) => Msg::UnlockNeedsPassword { index, retry: true },
            Err(e) => Msg::Finished(Err(e.text())),
        })
    }

    pub(crate) fn apply_devices(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::DevicesTick => {
                if !self.devices_watched && !crate::mock::is_mock() {
                    self.devices_watched = true;
                    start_watching(self.inbox.clone());
                }
                return Task::run(|| Msg::DevicesListed(list_devices()));
            }
            Msg::DevicesChanged => return Task::timer("devices", DEBOUNCE, Msg::DevicesTick),
            Msg::DevicesListed(devices) => {
                let gone: Vec<PathBuf> = std::mem::replace(&mut self.devices, devices)
                    .into_iter()
                    .filter_map(|old| old.mount)
                    .filter(|mount| !self.devices.iter().any(|d| d.mount.as_ref() == Some(mount)) && !mount.is_dir())
                    .collect();
                return self.leave_folders(&gone);
            }
            Msg::DeviceReleased { mounts, note } => {
                self.status_note = Some(note);
                self.error = None;
                return self.leave_folders(&mounts);
            }
            Msg::OpenDevice(index) => {
                let Some(device) = self.devices.get(index).cloned() else {
                    return Task::none();
                };
                if let Some(mount) = device.mount {
                    return self.tab_mut().navigate(mount, true);
                }
                if device.locked {
                    self.start_dialog(Dialog::UnlockDevice { index, retry: false }, String::new());
                    return Task::none();
                }
                // a phone can take seconds to mount over MTP
                self.status_note = Some(crate::i18n::trf("Mounting {device}...", &[("device", &device.name)]));
                return Task::run(move || match mount_device(&device) {
                    Ok(path) => Msg::DeviceMounted(Some(path)),
                    Err(e) => Msg::Finished(Err(e.text())),
                });
            }
            Msg::MountDevice(index) => {
                let Some(device) = self.devices.get(index).cloned() else {
                    return Task::none();
                };
                self.status_note = Some(crate::i18n::trf("Mounting {device}...", &[("device", &device.name)]));
                return Task::run(move || {
                    Msg::Finished(
                        mount_device(&device)
                            .map(|_| crate::i18n::trf("Mounted {device}", &[("device", &device.name)]))
                            .map_err(|e| e.text()),
                    )
                });
            }
            Msg::MountImage => {
                let image = match self.tab().selected_entries().as_slice() {
                    [only] if is_disk_image(&only.path) => only.path.clone(),
                    _ => return Task::none(),
                };
                return Task::run(move || match mount_image(&image) {
                    Ok(path) => Msg::DeviceMounted(Some(path)),
                    Err(e) => Msg::Finished(Err(e.text())),
                });
            }
            Msg::UnlockNeedsPassword { index, retry } => {
                self.start_dialog(Dialog::UnlockDevice { index, retry }, String::new());
            }
            Msg::DeviceMounted(path) => {
                self.status_note = None;
                return match path {
                    Some(p) => self.tab_mut().navigate(p, true),
                    None => Task::none(),
                };
            }
            Msg::UnmountDevice(index) => {
                let Some(device) = self.devices.get(index).cloned() else {
                    return Task::none();
                };
                return Task::run(move || match unmount_device(&device) {
                    Ok(()) => Msg::DeviceReleased {
                        note: crate::i18n::trf(
                            if device.mount.is_some() {
                                "Unmounted {device}"
                            } else {
                                "Locked {device}"
                            },
                            &[("device", &device.name)],
                        ),
                        mounts: device.mount.into_iter().collect(),
                    },
                    Err(e) => Msg::Finished(Err(e.naming_programs(device.mount.as_deref()).text())),
                });
            }
            Msg::EjectDevice(index) => {
                let Some(device) = self.devices.get(index).cloned() else {
                    return Task::none();
                };
                let siblings = self.devices.clone();
                return Task::run(move || match eject_device(&device, &siblings) {
                    Ok(()) => Msg::DeviceReleased {
                        note: crate::i18n::trf("{device} can be removed", &[("device", &device.name)]),
                        mounts: siblings
                            .into_iter()
                            .filter(|d| d.drive == device.drive)
                            .filter_map(|d| d.mount)
                            .collect(),
                    },
                    Err(e) => Msg::Finished(Err(e.text())),
                });
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gvfs_directories_get_readable_names() {
        assert_eq!(gvfs_name("mtp:host=Google_Pixel_7"), "Google Pixel 7 (MTP)");
        assert_eq!(gvfs_name("smb-share:server=nas,share=public"), "public on nas");
        assert_eq!(gvfs_name("sftp:host=10.0.0.5,user=me"), "10.0.0.5 (sftp)");
        assert_eq!(gvfs_name("weird"), "weird (weird)");
    }

    #[test]
    fn gvfs_mounts_are_listed_without_hidden_entries() {
        let root = crate::tests::test_root().join(format!("mykrut-gvfs-list-{}", std::process::id()));
        std::fs::create_dir_all(root.join("mtp:host=Phone")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        let found = gvfs_mounts(&root);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Phone (MTP)");
        assert!(found[0].device.starts_with("gvfs:"));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
