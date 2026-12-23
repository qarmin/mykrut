//! What a folder is called where it stands alone: a mounted device by the name it has in the sidebar, not by the folder
//! it is mounted in.

use std::path::{Path, PathBuf};

use crate::{
    devices::Device,
    model::FileManager,
    tab::{Tab, folder_title},
};

/// A mounted device: its folder and its name.
pub type NamedRoot = (PathBuf, String);

/// The innermost of `devices` that `path` lies on; the system's own disk is not told apart from the rest of the tree.
fn root_of(devices: &[Device], path: &Path) -> Option<NamedRoot> {
    devices
        .iter()
        .filter_map(|device| Some((device.mount.as_ref()?, &device.name)))
        .filter(|(mount, name)| mount.parent().is_some() && !name.is_empty() && path.starts_with(mount))
        .max_by_key(|(mount, _)| mount.components().count())
        .map(|(mount, name)| (mount.clone(), name.clone()))
}

impl FileManager {
    pub(crate) fn device_root(&self, path: &Path) -> Option<NamedRoot> {
        root_of(&self.devices, path)
    }

    fn device_name(&self, path: &Path) -> Option<String> {
        self.device_root(path)
            .filter(|(mount, _)| mount == path)
            .map(|(_, name)| name)
    }

    pub(crate) fn folder_name(&self, path: &Path) -> String {
        self.device_name(path).unwrap_or_else(|| folder_title(path))
    }

    pub(crate) fn tab_title(&self, tab: &Tab) -> String {
        self.device_name(&tab.current)
            .filter(|_| tab.collection().is_none())
            .unwrap_or_else(|| tab.title())
    }

    pub(crate) fn tab_window_title(&self, tab: &Tab) -> String {
        self.device_name(&tab.current)
            .filter(|_| tab.collection().is_none())
            .unwrap_or_else(|| tab.window_title())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, mount: &str) -> Device {
        Device {
            name: name.to_owned(),
            mount: Some(PathBuf::from(mount)),
            ..Device::default()
        }
    }

    #[test]
    fn a_path_belongs_to_the_innermost_device() {
        let devices = [
            device("System", "/"),
            device("Stick", "/media/me/ABCD"),
            device("Inner", "/media/me/ABCD/inner"),
        ];
        let name = |path: &str| root_of(&devices, Path::new(path)).map(|(_, name)| name);
        assert_eq!(name("/usr/share"), None);
        assert_eq!(name("/media/me/ABCD/photos").as_deref(), Some("Stick"));
        assert_eq!(name("/media/me/ABCD/inner/x").as_deref(), Some("Inner"));
        assert_eq!(name("/media/me/ABCDE"), None);
    }
}
