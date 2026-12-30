use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use mykrut_core::disk_space::{self, DiskSpace};
use tracing::{info, warn};
use zelazo::app::{Inbox, Task};

use crate::{
    device_error::DeviceError,
    gio,
    gvfs::MountName,
    i18n::trf,
    model::{Dialog, FileManager, Msg},
    open_in::OpenIn,
    udisks,
};

const DEBOUNCE: Duration = Duration::from_millis(250);
const USB_BUS_DIR: &str = "/dev/bus/usb";
const USB_SETTLE: Duration = Duration::from_secs(2);
/// A listing asked for while one is still being made waits for it.
const LISTING_AGAIN: Duration = Duration::from_secs(1);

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
    let mount = MountName::parse(dir_name);
    let field = |key: &str| mount.field(key).unwrap_or_default().to_owned();
    let host = || {
        mount
            .field("host")
            .or_else(|| mount.field("server"))
            .unwrap_or(dir_name)
    };
    match mount.kind {
        "smb-share" => crate::remote_uri::share_name(&field("share"), &field("server")),
        phone if PHONE_SCHEMES.contains(&phone) => {
            format!("{} ({})", host().replace('_', " "), phone.to_uppercase())
        }
        other => format!("{} ({other})", host()),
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
            Device {
                device: format!("gvfs:{}", entry.path().display()),
                name: gvfs_name(&dir_name),
                mount: Some(entry.path()),
                kind: DeviceKind::Network,
                icon: if PHONE_SCHEMES.contains(&MountName::parse(&dir_name).kind) {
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
    if cfg!(test) {
        return Vec::new();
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

/// Calls `plugged` when something is plugged in or out; programs that only look at the USB devices do not count.
fn watch_usb(folder: &Path, plugged: impl Fn() + Send + 'static) -> Option<notify::RecommendedWatcher> {
    use notify::Watcher;
    let report = move |event: notify::Result<notify::Event>| {
        if event.is_ok_and(|e| crate::watcher::changes_listing(e.kind)) {
            plugged();
        }
    };
    let mut watcher = notify::recommended_watcher(report).ok()?;
    watcher.watch(folder, notify::RecursiveMode::Recursive).ok()?;
    Some(watcher)
}

/// Watches `UDisks2`, gvfs and the USB devices and tells the application when the list may have changed; runs on threads
/// of its own for the life of the process.
fn start_watching(inbox: Inbox<Msg>) {
    let spawned = std::thread::Builder::new()
        .name("devices-watch".to_owned())
        .spawn(move || {
            let notify = |inbox: &Inbox<Msg>| inbox.send(Msg::DevicesChanged);
            let gvfs_inbox = inbox.clone();
            crate::gvfs_watch::start(move || notify(&gvfs_inbox));
            let usb_inbox = inbox.clone();
            let _usb_watch = watch_usb(Path::new(USB_BUS_DIR), move || {
                notify(&usb_inbox);
                let later = usb_inbox.clone();
                // gvfs adds the phone's volume a moment after the USB device node appears
                std::thread::spawn(move || {
                    std::thread::sleep(USB_SETTLE);
                    notify(&later);
                });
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
    let out = gio::output(&["mount", "-u", path], gio::SERVER_LIMIT)?;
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

    pub(crate) fn unlock(&self, device: Box<Device>, open_in: OpenIn, password: String) {
        self.run_waiting(move || match unlock_device(&device, &password) {
            Ok(folder) => Msg::DeviceMounted {
                name: device.name,
                folder,
                open_in,
            },
            Err(DeviceError::WrongPassphrase) => Msg::UnlockRefused { device, open_in },
            Err(e) => Msg::Finished(Err(e.text())),
        });
    }

    /// The passphrase typed for a disk must not go to another one plugged in at its place.
    fn drop_unlock_of_gone_device(&mut self) {
        if let Some(Dialog::UnlockDevice { device, .. }) = &self.dialog
            && !self.devices.contains(device)
        {
            self.error = Some(trf("{device} is gone", &[("device", &device.name)]));
            self.dialog = None;
            self.dialog_text.clear();
        }
    }

    /// Reads the list again after a change made here, which gvfs may tell late.
    pub(crate) fn devices_changed(&self) -> Task<Msg> {
        if self.devices_watched {
            Task::timer("devices", DEBOUNCE, Msg::DevicesTick)
        } else {
            Task::none()
        }
    }

    pub(crate) fn apply_devices(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::DevicesTick => {
                if !self.devices_watched && !crate::mock::is_mock() {
                    self.devices_watched = true;
                    start_watching(self.inbox.clone());
                }
                if self.devices_listing {
                    return Task::timer("devices", LISTING_AGAIN, Msg::DevicesTick);
                }
                self.devices_listing = true;
                self.run_waiting(|| Msg::DevicesListed(list_devices()));
            }
            Msg::DevicesChanged => return Task::timer("devices", DEBOUNCE, Msg::DevicesTick),
            Msg::DevicesListed(devices) => {
                self.devices_listing = false;
                let gone: Vec<PathBuf> = std::mem::replace(&mut self.devices, devices)
                    .into_iter()
                    .filter_map(|old| old.mount)
                    .filter(|mount| !self.devices.iter().any(|d| d.mount.as_ref() == Some(mount)) && !mount.is_dir())
                    .collect();
                self.tree_devices();
                self.drop_unlock_of_gone_device();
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
                    let dialog = Dialog::UnlockDevice {
                        device: Box::new(device),
                        open_in: self.this_tab(),
                        retry: false,
                    };
                    self.start_dialog(dialog, String::new());
                    return Task::none();
                }
                // a phone can take seconds to mount over MTP
                self.status_note = Some(trf("Mounting {device}...", &[("device", &device.name)]));
                let open_in = self.this_tab();
                self.run_waiting(move || match mount_device(&device) {
                    Ok(folder) => Msg::DeviceMounted {
                        name: device.name,
                        folder,
                        open_in,
                    },
                    Err(e) => Msg::Finished(Err(e.text())),
                });
            }
            Msg::MountDevice(index) => {
                let Some(device) = self.devices.get(index).cloned() else {
                    return Task::none();
                };
                self.status_note = Some(trf("Mounting {device}...", &[("device", &device.name)]));
                self.run_waiting(move || {
                    Msg::Finished(
                        mount_device(&device)
                            .map(|_| trf("Mounted {device}", &[("device", &device.name)]))
                            .map_err(|e| e.text()),
                    )
                });
            }
            Msg::MountImage => {
                let image = match self.tab().selected_entries().as_slice() {
                    [only] if is_disk_image(&only.path) => only.path.clone(),
                    _ => return Task::none(),
                };
                let open_in = self.this_tab();
                self.run_waiting(move || match mount_image(&image) {
                    Ok(folder) => Msg::DeviceMounted {
                        name: crate::tab::folder_title(&image),
                        folder,
                        open_in,
                    },
                    Err(e) => Msg::Finished(Err(e.text())),
                });
            }
            Msg::UnlockRefused { device, open_in } => {
                let dialog = Dialog::UnlockDevice {
                    device,
                    open_in,
                    retry: true,
                };
                self.start_dialog(dialog, String::new());
                self.drop_unlock_of_gone_device();
            }
            Msg::DeviceMounted { name, folder, open_in } => {
                self.status_note = None;
                let open = self.open_in(&open_in, folder, &name);
                return Task::batch([open, self.devices_changed()]);
            }
            Msg::UnmountDevice(index) => {
                let Some(device) = self.devices.get(index).cloned() else {
                    return Task::none();
                };
                self.run_waiting(move || match unmount_device(&device) {
                    Ok(()) => Msg::DeviceReleased {
                        note: trf(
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
                self.run_waiting(move || match eject_device(&device, &siblings) {
                    Ok(()) => Msg::DeviceReleased {
                        note: trf("{device} can be removed", &[("device", &device.name)]),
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
        assert_eq!(
            gvfs_name("smb-share:server=nas,share=my_big%20files"),
            "my_big files on nas"
        );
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

    #[test]
    fn a_program_that_only_looks_at_the_devices_is_no_change() {
        let root = crate::tests::test_root().join(format!("mykrut-usb-{}", std::process::id()));
        std::fs::create_dir_all(root.join("001")).unwrap();
        std::fs::write(root.join("001/002"), "x").unwrap();
        let (sender, seen) = std::sync::mpsc::channel();
        let _watch = watch_usb(&root, move || sender.send(()).unwrap_or_default()).unwrap();
        for _ in 0..3 {
            std::fs::read_dir(root.join("001")).unwrap().count();
            std::fs::read(root.join("001/002")).unwrap();
        }
        assert!(seen.recv_timeout(Duration::from_millis(500)).is_err());
        std::fs::write(root.join("001/003"), "x").unwrap();
        seen.recv_timeout(Duration::from_secs(20)).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
    }
}
