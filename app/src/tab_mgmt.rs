use std::path::PathBuf;

use zelazo::app::Task;

use crate::{
    model::FileManager,
    msg::Msg,
    tab::{Tab, ViewMode},
};

/// How many closed tabs Ctrl+Shift+T can bring back.
const MAX_CLOSED_TABS: usize = 20;

/// What a closed tab leaves behind to be reopened: its place in the strip, folder, history and view.
#[derive(Clone, Debug)]
pub struct ClosedTab {
    index: usize,
    current: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    mode: ViewMode,
}

impl FileManager {
    pub(crate) fn apply_tabs(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::NewTab => {
                self.split = None;
                self.new_tab();
                return self.tab_mut().load();
            }
            Msg::CloseTab(index) => self.close_tab(index),
            Msg::TabMenu(x, y, index) => self.open_tab_menu(x, y, index),
            Msg::ReopenTab => return self.reopen_tab(),
            Msg::OpenInBackgroundTab(path) => return self.open_in_background_tab(path),
            Msg::MiddleClickRow(index) => {
                let folder = self.tab().entry(index).filter(|e| e.is_dir()).map(|e| e.path.clone());
                if let Some(path) = folder {
                    return self.open_in_background_tab(path);
                }
            }
            Msg::SelectTab(index) => {
                if index < self.tabs.len() {
                    self.set_active(index);
                }
            }
            Msg::MoveTab { from, to } => self.move_tab(from, to),
            Msg::CycleTab(forward) => {
                let n = self.tabs.len();
                let next = match self.other_pane() {
                    Some(other) => other,
                    None if forward => (self.active + 1) % n,
                    None => (self.active + n - 1) % n,
                };
                self.set_active(next);
            }
            Msg::TabWheel(scale) => {
                let notches = self.tab_wheel.turn(scale);
                for _ in 0..notches.unsigned_abs() {
                    let _ = self.apply_tabs(Msg::CycleTab(notches < 0));
                }
            }
            Msg::ToggleSplit => return self.toggle_split(),
            _ => {}
        }
        Task::none()
    }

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

    /// A tab on `path` right after the active one, which stays active (a middle click on a folder, like Nautilus and
    /// Nemo).
    pub(crate) fn open_in_background_tab(&mut self, path: PathBuf) -> Task<Msg> {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let at = self.active + 1;
        let tab = self.tab().duplicate(id);
        self.tabs.insert(at, tab);
        self.split = self.split.map(|pair| pair.map(|i| if i >= at { i + 1 } else { i }));
        self.tabs
            .get_mut(at)
            .map_or_else(Task::none, |tab| tab.navigate(path, false))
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
            let tab = self.tabs.remove(index);
            if self.closed_tabs.len() == MAX_CLOSED_TABS {
                self.closed_tabs.remove(0);
            }
            self.closed_tabs.push(ClosedTab {
                index,
                current: tab.current,
                back: tab.back,
                forward: tab.forward,
                mode: tab.mode,
            });
            if self.active > index || self.active >= self.tabs.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
    }

    /// Reopens the tab closed last at its old place in the strip, with its history and view.
    pub(crate) fn reopen_tab(&mut self) -> Task<Msg> {
        let Some(closed) = self.closed_tabs.pop() else {
            return Task::none();
        };
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let mut tab = Tab::new(id, closed.current);
        tab.back = closed.back;
        tab.forward = closed.forward;
        tab.mode = closed.mode;
        let index = closed.index.min(self.tabs.len());
        self.split = None;
        self.tabs.insert(index, tab);
        self.active = index;
        self.tab_mut().load()
    }
}
