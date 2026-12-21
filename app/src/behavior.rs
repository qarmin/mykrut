//! Preferences of how items open and how a folder is ordered, and the click that opens in single-click mode.

use zelazo::app::Task;

use crate::{
    listing::Shown,
    model::{FileManager, Msg},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Behavior {
    /// A plain click opens an item (Nemo and cosmic-files option); Ctrl and Shift clicks still only select.
    pub single_click: bool,
    pub folders_first: bool,
    pub scripts: crate::script_prompt::ScriptAction,
}

impl Behavior {
    pub fn from_settings(settings: &crate::settings::PersistedSettings) -> Self {
        Self {
            single_click: settings.single_click,
            folders_first: settings.folders_first,
            scripts: crate::script_prompt::ScriptAction::from_index(settings.executable_scripts),
        }
    }
}

impl FileManager {
    pub fn shown(&self) -> Shown {
        Shown {
            hidden: self.show_hidden,
            folders_first: self.behavior.folders_first,
        }
    }

    pub(crate) fn apply_behavior(&mut self, msg: &Msg) -> Task<Msg> {
        match *msg {
            Msg::SetSingleClick(on) => {
                self.behavior.single_click = on;
                self.persist();
            }
            Msg::SetFoldersFirst(on) => {
                self.behavior.folders_first = on;
                self.rebuild_all();
                self.persist();
                return self.pump_thumbnails();
            }
            Msg::RowClick(row) if self.behavior.single_click && self.plain_press => {
                self.plain_press = false;
                return self.open_entry(row);
            }
            _ => {}
        }
        Task::none()
    }
}
