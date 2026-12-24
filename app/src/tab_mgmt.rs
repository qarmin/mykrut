use std::path::PathBuf;

use zelazo::app::Task;

use crate::{model::FileManager, msg::Msg, tab::Tab};

/// How many closed tabs Ctrl+Shift+T can bring back.
const MAX_CLOSED_TABS: usize = 20;

/// What a closed tab leaves behind to be reopened: its place in the strip, folder, history.
#[derive(Clone, Debug)]
pub struct ClosedTab {
    index: usize,
    pub current: PathBuf,
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
}

impl FileManager {
    pub(crate) fn apply_tabs(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::NewTab => {
                self.new_tab();
                return self.tab_mut().load();
            }
            Msg::OtherPane => {
                if let Some(other) = self.other_pane() {
                    self.set_active(other);
                    return Task::focus(crate::key_focus::pane_key(other));
                }
            }
            // the window goes with its last tab, as in Nemo
            Msg::CloseTab(_) if self.tabs.len() == 1 => return self.apply(Msg::Quit),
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
                let step = if forward { 1 } else { n - 1 };
                let other = self.other_pane();
                // the active pane goes through the tabs the other one does not show; with none left it is the other's turn
                let next = std::iter::successors(Some(self.active), |tab| Some((tab + step) % n))
                    .skip(1)
                    .take(n - 1)
                    .find(|tab| Some(*tab) != other);
                self.set_active(next.or(other).unwrap_or(self.active));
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
        if self.split.is_some() {
            self.close_split();
            return Task::none();
        }
        let (left, right) = (self.active, self.active + 1);
        let tab = self.copy_of_tab();
        self.split_tab = Some(tab.id);
        self.insert_tab(right, tab);
        self.split = Some([left, right]);
        self.tabs.get_mut(right).map_or_else(Task::none, Tab::load)
    }

    /// The active pane stays; the other one closes unless both show tabs that were open before the split.
    fn close_split(&mut self) {
        let made = self.split_tab.take();
        let extra = self.other_pane().filter(|_| {
            let shown = self.split.into_iter().flatten().filter_map(|i| self.tabs.get(i));
            made.is_some_and(|made| shown.into_iter().any(|tab| tab.id == made))
        });
        self.split = None;
        if let Some(extra) = extra {
            self.close_tab(extra);
        }
    }

    pub(crate) fn other_pane(&self) -> Option<usize> {
        let pair = self.split?;
        pair.into_iter().find(|&t| t != self.active)
    }

    /// A copy of the active tab beside it, which becomes the active one (in its pane while the view is split).
    pub(crate) fn new_tab(&mut self) {
        let at = self.active + 1;
        let tab = self.copy_of_tab();
        self.insert_tab(at, tab);
        self.set_active(at);
    }

    fn copy_of_tab(&mut self) -> Tab {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        self.tab().duplicate(id)
    }

    /// The active tab and the panes keep pointing at the same tabs.
    fn insert_tab(&mut self, at: usize, tab: Tab) {
        let moved = |i: usize| if i >= at { i + 1 } else { i };
        self.tabs.insert(at, tab);
        self.active = moved(self.active);
        self.split = self.split.map(|pair| pair.map(moved));
    }

    /// Each folder in a new tab, the last of them shown.
    pub(crate) fn open_in_tabs(&mut self, folders: Vec<PathBuf>) -> Task<Msg> {
        let loads = folders.into_iter().map(|path| {
            self.new_tab();
            self.tab_mut().navigate(path, false)
        });
        Task::batch(loads.collect::<Vec<_>>())
    }

    /// A tab on `path` right after the active one, which stays active (a middle click on a folder, like Nautilus and
    /// Nemo).
    pub(crate) fn open_in_background_tab(&mut self, path: PathBuf) -> Task<Msg> {
        if crate::search::Collection::at(&path).is_some() {
            return Task::none();
        }
        let at = self.active + 1;
        let tab = self.copy_of_tab();
        self.insert_tab(at, tab);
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
            let beside = self.other_pane().filter(|_| index == self.active);
            let kept = self.split.take().filter(|pair| !pair.contains(&index));
            self.split = kept.map(|pair| pair.map(|i| if i > index { i - 1 } else { i }));
            let tab = self.tabs.remove(index);
            if self.closed_tabs.len() == MAX_CLOSED_TABS {
                self.closed_tabs.remove(0);
            }
            self.closed_tabs.push(ClosedTab {
                index,
                current: tab.current,
                back: tab.back,
                forward: tab.forward,
            });
            let next = beside.unwrap_or(self.active);
            self.active = if next > index || next >= self.tabs.len() {
                next.saturating_sub(1)
            } else {
                next
            };
        }
    }

    /// Reopens the tab closed last at its old place in the strip, with its history.
    pub(crate) fn reopen_tab(&mut self) -> Task<Msg> {
        let Some(closed) = self.closed_tabs.pop() else {
            return Task::none();
        };
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let mut tab = Tab::new(id, closed.current);
        tab.back = closed.back;
        tab.forward = closed.forward;
        let index = closed.index.min(self.tabs.len());
        self.insert_tab(index, tab);
        self.set_active(index);
        self.tab_mut().load()
    }
}
