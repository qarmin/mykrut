//! The menus of the sidebar entries (Nemo, Nautilus): a place, a bookmark, the trash, a saved server or a device.

use std::path::PathBuf;

use zelazo::{app::Task, widgets::MenuItem};

use crate::{
    devices::{Device, DeviceKind},
    i18n::tr,
    menu::{Action, Group},
    model::{FileManager, MenuState, Msg},
    side_tree_menu::insert_before,
};

/// The sidebar entry a menu acts on, named by what stays the same when the list behind the sidebar is read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SideEntry {
    Place(PathBuf),
    Trash(PathBuf),
    Bookmark(PathBuf),
    /// The address of a saved server.
    Server(String),
    /// `Device::device`.
    Device(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerCommand {
    Connect,
    Edit,
    Forget,
}

impl ServerCommand {
    const ALL: [Self; 3] = [Self::Connect, Self::Edit, Self::Forget];

    pub(crate) fn item(self) -> MenuItem {
        match self {
            Self::Connect => MenuItem::new(tr("Connect")),
            Self::Edit => MenuItem::new(tr("Rename...")).divided(),
            Self::Forget => MenuItem::new(tr("Forget")).destructive(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceCommand {
    /// Mounts without leaving the folder shown; opening the device mounts it and goes there.
    Mount,
    Unlock,
    Unmount,
    Lock,
    Eject,
}

impl DeviceCommand {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Mount => "Mount",
            Self::Unlock => "Unlock...",
            Self::Unmount => "Unmount",
            Self::Lock => "Lock",
            Self::Eject => "Eject",
        }
    }

    /// Key prefix and icon of the button beside the device.
    pub(crate) const fn button(self) -> (&'static str, &'static str) {
        match self {
            Self::Mount => ("mount", "open"),
            Self::Unlock => ("unlock", "lock"),
            Self::Unmount => ("unmount", "close"),
            Self::Lock => ("lock", "lock"),
            Self::Eject => ("eject", "eject"),
        }
    }

    pub(crate) fn item(self) -> MenuItem {
        let item = MenuItem::new(tr(self.label()));
        if self == Self::Unmount { item.divided() } else { item }
    }

    /// The one command shown as a button: what makes the device safe to unplug, else what lets go of it.
    pub(crate) fn main(device: &Device) -> Option<Self> {
        if device.can_eject {
            Some(Self::Eject)
        } else if let Some(mount) = &device.mount {
            // a disk the system mounts at its start is not to be let go by a stray click; its menu can
            let by_system = device.kind == DeviceKind::Internal && !crate::udisks::is_user_mount(mount);
            (!by_system).then_some(Self::Unmount)
        } else {
            device.crypto_backing.is_some().then_some(Self::Lock)
        }
    }

    pub(crate) fn message(self, index: usize) -> Msg {
        match self {
            Self::Mount => Msg::MountDevice(index),
            Self::Unlock => Msg::OpenDevice(index),
            Self::Unmount | Self::Lock => Msg::UnmountDevice(index),
            Self::Eject => Msg::EjectDevice(index),
        }
    }
}

/// `folder` is what the menu of the folder it is mounted at offers.
fn device_actions(device: &Device, folder: Vec<Action>) -> Vec<Action> {
    let mounted = device.mount.is_some();
    let mut actions = if mounted {
        folder
    } else if device.locked {
        vec![]
    } else {
        vec![Action::Open]
    };
    let own: Vec<Action> = [
        (DeviceCommand::Unlock, !mounted && device.locked),
        (DeviceCommand::Mount, !mounted && !device.locked),
        (DeviceCommand::Unmount, mounted),
        (DeviceCommand::Lock, !mounted && device.crypto_backing.is_some()),
        (DeviceCommand::Eject, device.can_eject),
    ]
    .into_iter()
    .filter_map(|(command, offered)| offered.then_some(Action::Device(command)))
    .collect();
    insert_before(&mut actions, Action::Properties, &own);
    actions
}

impl FileManager {
    pub(crate) fn side_menu_open(&self, entry: &SideEntry) -> bool {
        self.menu.as_ref().is_some_and(|m| m.side.as_ref() == Some(entry))
    }

    pub(crate) fn open_side_menu(&mut self, at: (f32, f32), entry: SideEntry) {
        let actions = match &entry {
            SideEntry::Place(path) => {
                self.folder_menu(path.clone(), at);
                if let Some(menu) = &mut self.menu {
                    menu.side = Some(entry);
                }
                return;
            }
            SideEntry::Trash(_) => vec![Action::Open, Action::NewTab, Action::EmptyTrash],
            SideEntry::Bookmark(path) => self.bookmark_actions(path),
            SideEntry::Server(_) => ServerCommand::ALL.map(Action::Server).to_vec(),
            SideEntry::Device(id) => match self.devices.iter().find(|d| d.device == *id) {
                Some(device) => {
                    let mut folder = device
                        .mount
                        .as_deref()
                        .map_or_else(Vec::new, |at| self.folder_actions(at));
                    // the icon of a device tells what it is
                    folder.retain(|a| *a != Action::Group(Group::FolderIcon));
                    device_actions(device, folder)
                }
                None => return,
            },
        };
        self.menu = Some(MenuState {
            at,
            actions,
            side: Some(entry),
            ..MenuState::default()
        });
        self.add_side_actions();
    }

    pub(crate) fn side_action(&mut self, action: Action, entry: SideEntry) -> Task<Msg> {
        match entry {
            SideEntry::Trash(_) if action == Action::EmptyTrash => self.apply(Msg::EmptyTrash),
            SideEntry::Place(path) | SideEntry::Trash(path) => self.folder_action(action, path),
            SideEntry::Bookmark(path) => self.bookmark_action(action, path),
            SideEntry::Server(uri) => match action {
                Action::Server(ServerCommand::Connect) => self.apply(Msg::RemoteOpen(uri)),
                Action::Server(ServerCommand::Edit) => self.apply(Msg::EditServer(uri)),
                Action::Server(ServerCommand::Forget) => self.apply(Msg::RemoveServer(uri)),
                _ => Task::none(),
            },
            SideEntry::Device(id) => {
                // the list may have been read again since the menu opened
                let Some(index) = self.devices.iter().position(|d| d.device == id) else {
                    return Task::none();
                };
                let mount = self.devices.get(index).and_then(|d| d.mount.clone());
                match (action, mount) {
                    (Action::Device(command), _) => self.apply(command.message(index)),
                    (Action::Open, _) => self.apply(Msg::OpenDevice(index)),
                    (_, Some(mount)) => self.folder_action(action, mount),
                    (_, None) => Task::none(),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(mounted: bool, can_eject: bool, unlocked: bool) -> Device {
        Device {
            mount: mounted.then(|| "/media/stick".into()),
            can_eject,
            crypto_backing: unlocked.then(|| "/block/luks".to_owned()),
            ..Device::default()
        }
    }

    #[test]
    fn a_device_has_one_button_and_eject_goes_first() {
        assert_eq!(
            DeviceCommand::main(&device(true, true, true)),
            Some(DeviceCommand::Eject)
        );
        assert_eq!(
            DeviceCommand::main(&device(true, false, true)),
            Some(DeviceCommand::Unmount)
        );
        assert_eq!(
            DeviceCommand::main(&device(false, false, true)),
            Some(DeviceCommand::Lock)
        );
        assert_eq!(DeviceCommand::main(&device(false, false, false)), None);
    }

    #[test]
    fn the_menu_offers_what_the_state_of_the_device_allows() {
        let mounted = device_actions(&device(true, true, false), vec![Action::NewTab, Action::Properties]);
        assert_eq!(mounted.last(), Some(&Action::Properties));
        assert!(mounted.contains(&Action::NewTab) && mounted.contains(&Action::Device(DeviceCommand::Unmount)));
        assert!(!mounted.contains(&Action::Device(DeviceCommand::Mount)));
        assert_eq!(
            device_actions(&device(false, false, false), Vec::new()),
            [Action::Open, Action::Device(DeviceCommand::Mount)]
        );
        let locked = Device {
            locked: true,
            ..Device::default()
        };
        assert_eq!(
            device_actions(&locked, Vec::new()),
            [Action::Device(DeviceCommand::Unlock)]
        );
    }
}
