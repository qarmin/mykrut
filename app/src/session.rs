//! Reopening the tabs of the last session at start (cosmic-files' "Restore session"), a Behavior setting.

use std::path::PathBuf;

use zelazo::app::Task;

use crate::{model::FileManager, msg::Msg, settings::PersistedSettings, tab::Tab};

/// Tabs written to the settings; more than this many are not worth restoring.
const MAX_TABS: usize = 30;

/// The open tabs by folder, the active one and the two panes of a split view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub tabs: Vec<PathBuf>,
    pub active: usize,
    pub split: Option<[usize; 2]>,
}

impl Session {
    pub fn from_settings(settings: &PersistedSettings) -> Self {
        Self {
            tabs: settings.session_tabs.iter().map(PathBuf::from).collect(),
            active: settings.session_active,
            split: settings.session_split,
        }
    }

    fn write_to(&self, settings: &mut PersistedSettings) {
        settings.session_tabs = self.tabs.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        settings.session_active = self.active;
        settings.session_split = self.split;
    }

    /// The tabs whose folder still exists, with the active tab and the split mapped onto what is left.
    fn existing(&self) -> Self {
        let mounts = crate::mount_table::MountTable::read();
        // whether a server still has its folder is known when it answers
        let there = |path: &PathBuf| mounts.on_server(path) || path.is_dir();
        let kept: Vec<usize> = (0..self.tabs.len().min(MAX_TABS))
            .filter(|&i| self.tabs.get(i).is_some_and(there))
            .collect();
        let new_index = |old: usize| kept.iter().position(|&k| k == old);
        Self {
            tabs: kept.iter().filter_map(|&i| self.tabs.get(i).cloned()).collect(),
            active: new_index(self.active).unwrap_or(0),
            split: self
                .split
                .and_then(|[a, b]| Some([new_index(a)?, new_index(b)?]))
                .filter(|[a, b]| a != b),
        }
    }
}

impl FileManager {
    fn session_now(&self) -> Session {
        Session {
            tabs: self.tabs.iter().take(MAX_TABS).map(|t| t.current.clone()).collect(),
            active: self.active,
            split: self.split,
        }
    }

    /// What the settings should hold: the open tabs, or nothing while the setting is off.
    pub(crate) fn wanted_session(&self) -> Session {
        if self.behavior.restore_tabs {
            self.session_now()
        } else {
            Session::default()
        }
    }

    /// Called at start when no folder was named: opens the saved tabs if the setting asks for it, else loads the
    /// folder the window starts in.
    pub(crate) fn restore_session(&mut self) -> Task<Msg> {
        if !self.behavior.restore_tabs {
            return self.tab_mut().load();
        }
        let saved = self.saved_session.existing();
        if saved.tabs.is_empty() {
            return self.tab_mut().load();
        }
        self.tabs = saved
            .tabs
            .iter()
            .map(|path| {
                let id = self.next_tab_id;
                self.next_tab_id += 1;
                Tab::new(id, path.clone())
            })
            .collect();
        self.active = saved.active.min(self.tabs.len().saturating_sub(1));
        self.split = saved.split;
        self.split_tab = saved
            .split
            .and_then(|[_, right]| self.tabs.get(right))
            .map(|tab| tab.id);
        Task::batch(self.tabs.iter_mut().map(Tab::load).collect::<Vec<_>>())
    }

    /// Puts the open tabs into `settings` when they changed since the last save; the window timer calls it.
    pub(crate) fn save_session(&mut self, settings: &mut PersistedSettings) {
        let now = self.wanted_session();
        if now != self.saved_session {
            now.write_to(settings);
            self.saved_session = now;
        }
    }

    pub(crate) fn set_restore_tabs(&mut self, on: bool) {
        self.behavior.restore_tabs = on;
        let mut settings = crate::settings::load();
        settings.restore_tabs = on;
        self.save_session(&mut settings);
        if let Err(e) = crate::settings::save(&settings) {
            tracing::warn!(error = %e, "could not save the session setting");
        }
    }
}
