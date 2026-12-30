//! Phones and cameras that gvfs sees on USB but has not mounted yet: the volumes of `gio mount -li` with an `mtp://`
//! or `gphoto2://` activation root. Opening one runs `gio mount` and browses its FUSE folder like any gvfs mount.

use std::path::{Path, PathBuf};

use tracing::warn;

use crate::{
    device_error::DeviceError,
    devices::{Device, DeviceIcon, DeviceKind, PHONE_SCHEMES, gvfs_dir},
    gio,
    gio_mount::{GiveUp, Login, MountStop},
};

const VOLUME_HEADER: &str = "Volume(";
const ACTIVATION_ROOT: &str = "activation_root=";
/// `Device::device` of an unmounted gvfs volume: this prefix and its activation URI.
const VOLUME_PREFIX: &str = "gvfs-volume:";

#[derive(Debug, PartialEq, Eq)]
struct Volume {
    name: String,
    uri: String,
}

fn scheme_of(uri: &str) -> Option<&str> {
    uri.split_once("://").map(|(scheme, _)| scheme)
}

/// Volumes in the text of `gio mount -li` whose activation root is a phone or camera.
fn parse_volumes(listing: &str) -> Vec<Volume> {
    let mut found = Vec::new();
    let mut name: Option<&str> = None;
    for line in listing.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix(VOLUME_HEADER) {
            name = rest.split_once("): ").map(|(_, n)| n.trim());
        } else if let (Some(uri), Some(volume)) = (line.strip_prefix(ACTIVATION_ROOT), name)
            && scheme_of(uri).is_some_and(|s| PHONE_SCHEMES.contains(&s))
        {
            found.push(Volume {
                name: volume.to_owned(),
                uri: uri.trim().to_owned(),
            });
            name = None;
        }
    }
    found
}

fn as_device(Volume { name, uri }: Volume) -> Device {
    volume_device(&name, &uri)
}

/// The sidebar entry of an unmounted phone or camera named `name` that `gio mount uri` mounts.
pub fn volume_device(name: &str, uri: &str) -> Device {
    let scheme = scheme_of(uri).unwrap_or_default().to_uppercase();
    Device {
        device: format!("{VOLUME_PREFIX}{uri}"),
        name: format!("{name} ({scheme})"),
        kind: DeviceKind::Removable,
        icon: DeviceIcon::Phone,
        ..Device::default()
    }
}

/// Phones in `listing` that have no FUSE folder below `gvfs_root` yet (mounted ones are listed from that folder).
fn unmounted_in(listing: &str, gvfs_root: &Path) -> Vec<Device> {
    parse_volumes(listing)
        .into_iter()
        .filter(|v| crate::remote_uri::resolve_mounted_in(gvfs_root, &v.uri).is_none())
        .map(as_device)
        .collect()
}

pub fn unmounted() -> Vec<Device> {
    let out = match gio::output(&["mount", "-li"], gio::LOCAL_LIMIT) {
        Ok(out) if out.status.success() => out,
        Ok(out) => {
            warn!(status = %out.status, "gio mount -li failed, unmounted phones are not listed");
            return Vec::new();
        }
        Err(e) => {
            warn!(error = ?e, "no answer of gio, unmounted phones are not listed");
            return Vec::new();
        }
    };
    unmounted_in(&String::from_utf8_lossy(&out.stdout), &gvfs_dir())
}

pub fn volume_uri(device: &Device) -> Option<&str> {
    device.device.strip_prefix(VOLUME_PREFIX)
}

pub fn mount(uri: &str) -> Result<PathBuf, DeviceError> {
    let as_anyone = Login {
        anonymous: true,
        ..Login::default()
    };
    crate::gio_mount::mount(uri, &as_anyone, &GiveUp::default()).map_err(|stop| match stop {
        MountStop::Failed(e) => e,
        MountStop::Login(_) => DeviceError::NotAllowed,
        MountStop::GivenUp => DeviceError::TimedOut,
        MountStop::Question { message, .. } => DeviceError::Other(message),
    })?;
    crate::remote_uri::resolve_mounted(uri).ok_or(DeviceError::MountedWithoutFolder)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = "\
Drive(0): Samsung SSD
  Type: GProxyDrive (GProxyVolumeMonitorUDisks2)
  Volume(0): Data
    Type: GProxyVolume (GProxyVolumeMonitorUDisks2)
    can_mount=1
Volume(0): Pixel 7
  Type: GProxyVolume (GProxyVolumeMonitorMTP)
  ids:
   unix-device: '/dev/bus/usb/001/005'
  activation_root=mtp://Google_Pixel_7_1A2B3C/
  themed icons:  [phone]  [multimedia-player]
  can_mount=1
Volume(1): Canon EOS
  Type: GProxyVolume (GProxyVolumeMonitorGPhoto2)
  activation_root=gphoto2://Canon_Inc._Canon_Digital_Camera/
Volume(2): Share
  activation_root=smb://nas/share/
";

    #[test]
    fn phone_and_camera_volumes_are_read_from_gio() {
        let found = parse_volumes(LISTING);
        assert_eq!(
            found,
            [
                Volume {
                    name: "Pixel 7".to_owned(),
                    uri: "mtp://Google_Pixel_7_1A2B3C/".to_owned()
                },
                Volume {
                    name: "Canon EOS".to_owned(),
                    uri: "gphoto2://Canon_Inc._Canon_Digital_Camera/".to_owned()
                },
            ]
        );
    }

    #[test]
    fn a_phone_with_a_gvfs_folder_is_not_listed_twice() {
        let root = crate::tests::test_root().join(format!("mykrut-phones-{}", std::process::id()));
        std::fs::create_dir_all(root.join("mtp:host=Google_Pixel_7_1A2B3C")).unwrap();
        let found = unmounted_in(LISTING, &root);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Canon EOS (GPHOTO2)");
        assert_eq!(found[0].icon, DeviceIcon::Phone);
        assert_eq!(found[0].mount, None);
        assert_eq!(
            volume_uri(&found[0]),
            Some("gphoto2://Canon_Inc._Canon_Digital_Camera/")
        );
    }
}
