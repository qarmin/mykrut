//! Menu entries from `.nemo_action` files (core `user_actions`): which apply to the selection, and running one.

use std::path::{Path, PathBuf};

use mykrut_core::user_actions::{self, MenuPlace, Scene, Target, UserAction};

use crate::{devices::DeviceKind, menu::Action, model::FileManager, side_menu::SideEntry, spawn::StartError};

const OWN_ACTIONS_SUBDIR: &str = "mykrut/actions";
const FOLDER_MIME: &str = "inode/directory";
/// A menu with more entries than this would not fit the window.
const MAX_USER_ACTIONS: usize = 16;

/// mykrut's and Nemo's action folders of the user; the system folders too, except in mock mode and tests, which must
/// not depend on what the machine has installed.
pub fn action_dirs() -> Vec<PathBuf> {
    let data = dirs::data_dir();
    let mut found = user_actions::action_dirs(data.as_deref(), OWN_ACTIONS_SUBDIR);
    if crate::mock::is_mock() || cfg!(test) {
        found.truncate(usize::from(data.is_some()) * 2);
    }
    found
}

/// An action as the open menu offers it: its label and the paths it runs on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub action: UserAction,
    pub label: String,
    pub paths: Vec<PathBuf>,
    /// The folder the items are in.
    pub folder: PathBuf,
}

impl FileManager {
    /// The actions offered for the selection (`on_row`) or for the folder background, with their labels.
    pub(crate) fn applicable_user_actions(&self, on_row: bool) -> Vec<Offered> {
        if self.tab().in_trash() || self.action_dirs.is_empty() {
            return Vec::new();
        }
        let entries = if on_row {
            self.tab().selected_entries()
        } else {
            Vec::new()
        };
        let targets: Vec<Target> = entries
            .iter()
            .map(|e| Target {
                path: &e.path,
                is_dir: e.is_dir(),
                mime: e.mime,
            })
            .collect();
        self.offered(&targets, &self.tab().current, MenuPlace::Files)
    }

    fn offered(&self, selected: &[Target], current: &Path, menu: MenuPlace) -> Vec<Offered> {
        let removable: Vec<PathBuf> = self
            .devices
            .iter()
            .filter(|device| device.kind == DeviceKind::Removable)
            .filter_map(|device| device.mount.clone())
            .collect();
        let desktop = dirs::desktop_dir();
        let scene = Scene {
            selected,
            current,
            desktop: desktop.as_deref(),
            removable: &removable,
            menu,
        };
        user_actions::load(&self.action_dirs, Some(crate::i18n::current().code()))
            .into_iter()
            .filter(|a| a.applies(&scene))
            .take(MAX_USER_ACTIONS)
            .map(|action| Offered {
                label: action.label(&scene),
                paths: selected.iter().map(|t| t.path.to_path_buf()).collect(),
                folder: current.to_path_buf(),
                action,
            })
            .collect()
    }

    /// The folder a menu of the sidebar, the tree or a crumb is about.
    pub(crate) fn menu_path<'a>(&'a self, menu: &'a crate::model::MenuState) -> Option<&'a std::path::PathBuf> {
        menu.folder.as_ref().or(match &menu.side {
            Some(SideEntry::Place(path) | SideEntry::Bookmark(path)) => Some(path),
            Some(SideEntry::Device(id)) => self
                .devices
                .iter()
                .find(|device| device.device == *id)
                .and_then(|device| device.mount.as_ref()),
            Some(SideEntry::Trash(_) | SideEntry::Server(_)) | None => None,
        })
    }

    /// Adds the actions that ask for the sidebar to the menu just opened there, on the folder it belongs to; as in
    /// Nemo that folder is the selected item.
    pub(crate) fn add_side_actions(&mut self) {
        let Some(menu) = &self.menu else {
            return;
        };
        let folder = self.menu_path(menu);
        let Some(folder) = folder.filter(|_| !self.action_dirs.is_empty()) else {
            return;
        };
        let target = Target {
            path: folder,
            is_dir: true,
            mime: Some(FOLDER_MIME),
        };
        let offered = self.offered(&[target], folder.parent().unwrap_or(folder), MenuPlace::Sidebar);
        if let Some(menu) = &mut self.menu {
            let at = menu
                .actions
                .iter()
                .position(|a| matches!(a, Action::Properties | Action::RemoveBookmark))
                .unwrap_or(menu.actions.len());
            let entries = (0..offered.len()).map(|i| Action::RunUserAction(i as u8));
            menu.actions.splice(at..at, entries);
            menu.user_actions = offered;
        }
    }

    pub(crate) fn run_user_action(&mut self, offered: &Offered) {
        let command = offered.action.command(&offered.paths, &offered.folder);
        let started = match command {
            None => Err(StartError::NoProgram),
            Some(command) if offered.action.terminal => crate::spawn::run_command_in_terminal(&command),
            Some(command) => crate::spawn::run_command(command),
        };
        self.started_named(started, &offered.label);
    }
}
