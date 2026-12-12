use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use mykrut_core::disk_space;
use tracing::warn;
use zelazo::app::Task;

use crate::model::{FileManager, Msg};

const POLL: Duration = Duration::from_secs(3);
const MOUNT_PREFIXES: [&str; 3] = ["/media", "/run/media", "/mnt"];
const NOT_USER_FILESYSTEMS: [&str; 5] = ["swap", "crypto_LUKS", "LVM2_member", "linux_raid_member", "zfs_member"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub device: String,
    pub name: String,
    pub mount: Option<PathBuf>,
    pub size: u64,
    pub used_fraction: Option<u32>,
}

/// Decodes the `\xNN` escapes of `lsblk -P` values.
fn unescape(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = (b == b'\\' && bytes.get(i + 1) == Some(&b'x'))
            .then(|| value.get(i + 2..i + 4))
            .flatten();
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                i += 4;
            }
            None => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn fields(line: &str) -> std::collections::HashMap<&str, String> {
    let mut map = std::collections::HashMap::new();
    let mut rest = line;
    while let Some((key, after)) = rest.split_once("=\"") {
        let Some((value, next)) = after
            .split_once("\" ")
            .or_else(|| after.strip_suffix('"').map(|v| (v, "")))
        else {
            break;
        };
        map.insert(key.trim(), unescape(value));
        rest = next;
    }
    map
}

/// User-visible filesystems from `lsblk -bpP -o NAME,LABEL,SIZE,FSTYPE,MOUNTPOINT,RM,HOTPLUG,TYPE`.
pub fn parse_lsblk(text: &str) -> Vec<Device> {
    let mut devices = Vec::new();
    for line in text.lines() {
        let f = fields(line);
        let get = |k: &str| f.get(k).map_or("", String::as_str);
        if !matches!(get("TYPE"), "part" | "disk" | "crypt" | "rom") {
            continue;
        }
        let fstype = get("FSTYPE");
        if fstype.is_empty() || NOT_USER_FILESYSTEMS.contains(&fstype) {
            continue;
        }
        let mount = (!get("MOUNTPOINT").is_empty()).then(|| PathBuf::from(get("MOUNTPOINT")));
        let wanted = match &mount {
            Some(m) => MOUNT_PREFIXES.iter().any(|p| m.starts_with(p)),
            None => get("RM") == "1" || get("HOTPLUG") == "1",
        };
        if !wanted {
            continue;
        }
        let device = get("NAME").to_owned();
        let name = if get("LABEL").is_empty() {
            mount.as_ref().and_then(|m| m.file_name()).map_or_else(
                || device.rsplit('/').next().unwrap_or(&device).to_owned(),
                |n| n.to_string_lossy().into_owned(),
            )
        } else {
            get("LABEL").to_owned()
        };
        devices.push(Device {
            device,
            name,
            mount,
            size: get("SIZE").parse().unwrap_or(0),
            used_fraction: None,
        });
    }
    devices
}

/// "mtp:host=Pixel_7" or "smb-share:server=nas,share=pub": a mount made by gvfs (phones, network shares).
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
        "mtp" | "gphoto2" => format!(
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

fn gvfs_mounts(root: &std::path::Path) -> Vec<Device> {
    let Ok(read) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found: Vec<Device> = read
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| {
            let name = gvfs_name(&entry.file_name().to_string_lossy());
            Device {
                device: format!("gvfs:{}", entry.path().display()),
                name,
                mount: Some(entry.path()),
                size: 0,
                used_fraction: None,
            }
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

pub fn used_fraction(mount: &std::path::Path) -> Option<u32> {
    disk_space::query(mount)
        .filter(|s| s.total > 0)
        .map(|s| (100 - (u128::from(s.free) * 100 / u128::from(s.total)).min(100)) as u32)
}

fn with_usage(mut devices: Vec<Device>) -> Vec<Device> {
    for d in &mut devices {
        d.used_fraction = d.mount.as_deref().and_then(used_fraction);
    }
    devices
}

fn list_devices() -> Vec<Device> {
    if crate::mock::is_mock() {
        return crate::mock::devices();
    }
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    let mut devices = list_block_devices();
    devices.extend(gvfs_mounts(&PathBuf::from(format!("/run/user/{uid}/gvfs"))));
    devices
}

fn list_block_devices() -> Vec<Device> {
    let output = Command::new("lsblk")
        .args(["-bpP", "-o", "NAME,LABEL,SIZE,FSTYPE,MOUNTPOINT,RM,HOTPLUG,TYPE"])
        .output();
    match output {
        Ok(out) if out.status.success() => with_usage(parse_lsblk(&String::from_utf8_lossy(&out.stdout))),
        Ok(out) => {
            warn!(status = %out.status, "lsblk failed");
            Vec::new()
        }
        Err(e) => {
            warn!(error = %e, "lsblk not available");
            Vec::new()
        }
    }
}

fn udisks(verb: &str, device: &str) -> Result<String, String> {
    if crate::mock::is_mock() {
        return Err("MOCK mode: mounting devices is disabled".to_owned());
    }
    let mut command = Command::new(if device.starts_with("gvfs:") {
        "gio"
    } else {
        "udisksctl"
    });
    match device.strip_prefix("gvfs:") {
        Some(path) => command.args(["mount", "-u", path]),
        None => command.args([verb, "-b", device]),
    };
    let out = command
        .output()
        .map_err(|e| format!("cannot run {}: {e}", command.get_program().to_string_lossy()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// "Mounted /dev/sdb1 at /run/media/u/LABEL." -> the path.
fn mounted_path(output: &str) -> Option<PathBuf> {
    let (_, tail) = output.trim().split_once(" at ")?;
    Some(PathBuf::from(tail.trim_end_matches('.')))
}

impl FileManager {
    pub(crate) fn apply_devices(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::DevicesTick => {
                return Task::batch([
                    Task::run(|| Msg::DevicesListed(list_devices())),
                    Task::timer("devices", POLL, Msg::DevicesTick),
                ]);
            }
            Msg::DevicesListed(devices) => self.devices = devices,
            Msg::OpenDevice(index) => {
                let Some(device) = self.devices.get(index).cloned() else {
                    return Task::none();
                };
                if let Some(mount) = device.mount {
                    return self.tab_mut().navigate(mount, true);
                }
                return Task::run(move || match udisks("mount", &device.device) {
                    Ok(out) => Msg::DeviceMounted(mounted_path(&out)),
                    Err(e) => Msg::Finished(Err(e)),
                });
            }
            Msg::DeviceMounted(path) => {
                let reload = Task::run(|| Msg::DevicesListed(list_devices()));
                return match path {
                    Some(p) => Task::batch([self.tab_mut().navigate(p, true), reload]),
                    None => reload,
                };
            }
            Msg::UnmountDevice(index) => {
                let Some(device) = self.devices.get(index).cloned() else {
                    return Task::none();
                };
                return Task::run(move || match udisks("unmount", &device.device) {
                    Ok(_) => Msg::Finished(Ok(format!("Unmounted {}", device.name))),
                    Err(e) => Msg::Finished(Err(e)),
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

    const SAMPLE: &str = r#"NAME="/dev/loop0" LABEL="" SIZE="4096" FSTYPE="squashfs" MOUNTPOINT="/snap/x" RM="0" HOTPLUG="0" TYPE="loop"
NAME="/dev/nvme0n1p2" LABEL="" SIZE="1000" FSTYPE="ext4" MOUNTPOINT="/" RM="0" HOTPLUG="0" TYPE="part"
NAME="/dev/sdb1" LABEL="My\x20Stick" SIZE="8000000" FSTYPE="vfat" MOUNTPOINT="/run/media/u/My Stick" RM="1" HOTPLUG="1" TYPE="part"
NAME="/dev/sdc1" LABEL="" SIZE="500" FSTYPE="exfat" MOUNTPOINT="" RM="1" HOTPLUG="1" TYPE="part"
NAME="/dev/sda3" LABEL="" SIZE="500" FSTYPE="ext4" MOUNTPOINT="" RM="0" HOTPLUG="0" TYPE="part"
NAME="/dev/sda4" LABEL="Data" SIZE="900" FSTYPE="ntfs" MOUNTPOINT="/mnt/data" RM="0" HOTPLUG="0" TYPE="part"
NAME="/dev/sda5" LABEL="" SIZE="900" FSTYPE="swap" MOUNTPOINT="[SWAP]" RM="0" HOTPLUG="0" TYPE="part""#;

    #[test]
    fn keeps_removable_and_user_mounts_only() {
        let devices = parse_lsblk(SAMPLE);
        let names: Vec<_> = devices.iter().map(|d| (d.name.as_str(), d.mount.is_some())).collect();
        assert_eq!(names, [("My Stick", true), ("sdc1", false), ("Data", true)]);
        assert_eq!(devices[0].size, 8_000_000);
        assert_eq!(
            devices[0].mount.as_deref(),
            Some(std::path::Path::new("/run/media/u/My Stick"))
        );
    }

    #[test]
    fn gvfs_directories_get_readable_names() {
        assert_eq!(gvfs_name("mtp:host=Google_Pixel_7"), "Google Pixel 7 (MTP)");
        assert_eq!(gvfs_name("smb-share:server=nas,share=public"), "public on nas");
        assert_eq!(gvfs_name("sftp:host=10.0.0.5,user=me"), "10.0.0.5 (sftp)");
        assert_eq!(gvfs_name("weird"), "weird (weird)");
    }

    #[test]
    fn gvfs_mounts_are_listed_without_hidden_entries() {
        let root = std::env::temp_dir().join(format!("mykrut-gvfs-list-{}", std::process::id()));
        std::fs::create_dir_all(root.join("mtp:host=Phone")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        let found = gvfs_mounts(&root);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Phone (MTP)");
        assert!(found[0].device.starts_with("gvfs:"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn mount_output_gives_the_path() {
        assert_eq!(
            mounted_path("Mounted /dev/sdb1 at /run/media/u/X Y.\n"),
            Some(PathBuf::from("/run/media/u/X Y"))
        );
        assert_eq!(mounted_path("nonsense"), None);
    }
}
