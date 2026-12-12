use zelazo::app::Task;

use crate::model::FileManager;
use crate::msg::Msg;
use crate::tab::Tab;

impl FileManager {
    pub(crate) fn set_active(&mut self, index: usize) {
        let active = self.active;
        let slot = self
            .split
            .as_mut()
            .filter(|p| !p.contains(&index))
            .and_then(|p| p.iter_mut().find(|t| **t == active));
        if let Some(slot) = slot {
            *slot = index;
        }
        self.active = index;
    }

    pub(crate) fn toggle_split(&mut self) -> Task<Msg> {
        if self.split.take().is_some() {
            return Task::none();
        }
        let left = self.active;
        self.new_tab();
        self.active = left;
        self.split = Some([left, left + 1]);
        self.tabs.get_mut(left + 1).map_or_else(Task::none, Tab::load)
    }

    pub(crate) fn other_pane(&self) -> Option<usize> {
        let pair = self.split?;
        pair.into_iter().find(|&t| t != self.active)
    }

    pub(crate) fn new_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = self.tab().duplicate(id);
        self.tabs.insert(self.active + 1, tab);
        self.active += 1;
    }

    /// Moves a tab to a new place in the strip; the active tab and the split panes keep pointing at the same tabs.
    pub(crate) fn move_tab(&mut self, from: usize, to: usize) {
        if from == to || from >= self.tabs.len() || to >= self.tabs.len() {
            return;
        }
        let active_id = self.tab().id;
        let split_ids = self.split.map(|pair| pair.map(|i| self.tabs.get(i).map(|t| t.id)));
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        let index_of = |id: u64| self.tabs.iter().position(|t| t.id == id);
        self.active = index_of(active_id).unwrap_or(0);
        self.split = split_ids.and_then(|[a, b]| Some([index_of(a?)?, index_of(b?)?]));
    }

    pub(crate) fn close_tab(&mut self, index: usize) {
        if self.tabs.len() > 1 && index < self.tabs.len() {
            self.split = None;
            self.tabs.remove(index);
            if self.active > index || self.active >= self.tabs.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
    }
}
