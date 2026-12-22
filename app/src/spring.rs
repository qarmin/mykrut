//! Spring-loaded folders and tabs: dragged files that rest on a folder open it, on a tab label bring that tab to the
//! front, so files can be dropped deeper without letting go.

use std::time::Duration;

use zelazo::app::Task;

use crate::model::{FileManager, Msg};

/// How long dragged files rest on a folder or tab before it opens; GTK and macOS use about the same.
const SPRING_DELAY: Duration = Duration::from_millis(700);
const TIMER: &str = "spring";

/// The message that opens what the files rest on, once they have rested there; a newer target replaces it.
pub fn wait(msg: Msg) -> Task<Msg> {
    Task::timer(TIMER, SPRING_DELAY, msg)
}

impl FileManager {
    pub(crate) fn spring_open(&mut self, tab: usize, row: usize) -> Task<Msg> {
        if !self.drag_files || self.drop_target != Some((tab, row)) || tab >= self.tabs.len() {
            return Task::none();
        }
        let Some(folder) = self
            .tab_at(tab)
            .entry(row)
            .filter(|e| e.is_dir() && !self.drag_paths.contains(&e.path))
            .map(|e| e.path.clone())
        else {
            return Task::none();
        };
        self.drop_target = None;
        if tab != self.active {
            self.set_active(tab);
        }
        self.apply(Msg::Go(folder))
    }

    pub(crate) fn spring_tab(&mut self, tab: usize) {
        if self.drag_files && self.drop_tab == Some(tab) && tab != self.active && tab < self.tabs.len() {
            self.drop_tab = None;
            self.set_active(tab);
        }
    }
}
