//! Menu entries from `.nemo_action` files (core `user_actions`): which apply to the selection, and running one.

use std::path::PathBuf;

use mykrut_core::user_actions::{self, Scene, Target, UserAction};

use crate::{devices::DeviceKind, model::FileManager};

const OWN_ACTIONS_SUBDIR: &str = "mykrut/actions";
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
        let removable: Vec<PathBuf> = self
            .devices
            .iter()
            .filter(|device| device.kind == DeviceKind::Removable)
            .filter_map(|device| device.mount.clone())
            .collect();
        let desktop = dirs::desktop_dir();
        let scene = Scene {
            selected: &targets,
            current: &self.tab().current,
            desktop: desktop.as_deref(),
            removable: &removable,
        };
        user_actions::load(&self.action_dirs, Some(crate::i18n::current().code()))
            .into_iter()
            .filter(|a| a.applies(&scene))
            .take(MAX_USER_ACTIONS)
            .map(|action| Offered {
                label: action.label(&scene),
                paths: entries.iter().map(|e| e.path.clone()).collect(),
                action,
            })
            .collect()
    }

    pub(crate) fn run_user_action(&mut self, offered: &Offered) {
        let started = offered
            .action
            .command(&offered.paths, &self.tab().current)
            .is_some_and(|command| {
                if offered.action.terminal {
                    crate::spawn::run_command_in_terminal(&command)
                } else {
                    crate::spawn::run_command(command, &offered.label)
                }
            });
        self.status_note = Some(if started {
            crate::i18n::trf("Started {app}", &[("app", &offered.label)])
        } else {
            crate::i18n::trf("Could not start {app}", &[("app", &offered.label)])
        });
    }
}
