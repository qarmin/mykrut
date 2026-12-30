//! The menu of the Back and Forward buttons (right click), listing the folders a step can go to, like Nautilus,
//! Nemo and cosmic-files.

use std::path::{Path, PathBuf};

use zelazo::app::{Element, Task, ViewCx};

use crate::{
    i18n::tr,
    menu::Action,
    model::{FileManager, MenuState, Msg},
    search::Collection,
    tab::Tab,
};

/// More steps than this are left out of the menu, so it stays within the window.
pub const MAX_STEPS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Back,
    Forward,
}

impl Tab {
    /// The folders `direction` leads to, the nearest first.
    pub fn history(&self, direction: Direction) -> impl Iterator<Item = &PathBuf> {
        let stack = match direction {
            Direction::Back => &self.back,
            Direction::Forward => &self.forward,
        };
        stack.iter().rev()
    }

    /// Where `steps` entries back or forward lead; the places passed over go to the history on the other side.
    fn step_places(&mut self, direction: Direction, steps: usize) -> Option<PathBuf> {
        let available = self.history(direction).count();
        if steps == 0 || steps > available {
            return None;
        }
        let mut at = self.place();
        for _ in 0..steps {
            let (take, give) = match direction {
                Direction::Back => (&mut self.back, &mut self.forward),
                Direction::Forward => (&mut self.forward, &mut self.back),
            };
            if let Some(next) = take.pop() {
                give.push(std::mem::replace(&mut at, next));
            }
        }
        Some(at)
    }
}

impl FileManager {
    /// Back or Forward, by several steps from their menu. A search is no place of its own: Back leaves it.
    pub(crate) fn go_history(&mut self, direction: Direction, steps: usize) -> Task<Msg> {
        let Some(target) = self.tab_mut().step_places(direction, steps) else {
            return Task::none();
        };
        match Collection::at(&target) {
            Some(kind) => self.show_collection(kind),
            None => self.tab_mut().return_into(target),
        }
    }

    /// The menu of the active tab's Back or Forward button at the window point `(x, y)`.
    pub(crate) fn open_history_menu(&mut self, x: f32, y: f32, direction: Direction) {
        let history: Vec<String> = self
            .tab()
            .history(direction)
            .take(MAX_STEPS)
            .map(|path| self.folder_label(path))
            .collect();
        if history.is_empty() {
            return;
        }
        self.menu = Some(MenuState {
            at: (x, y),
            actions: (1..=history.len())
                .filter_map(|steps| u8::try_from(steps).ok())
                .map(|steps| Action::History(direction, steps))
                .collect(),
            history,
            ..MenuState::default()
        });
    }

    /// A place's own name (Home, Trash), else the folder's name.
    fn folder_label(&self, path: &Path) -> String {
        if let Some(list) = Collection::at(path) {
            return list.place().to_owned();
        }
        self.places.iter().find(|place| place.path == path).map_or_else(
            || {
                path.file_name()
                    .map_or_else(|| "/".to_owned(), |n| n.to_string_lossy().into_owned())
            },
            |place| place.name.clone(),
        )
    }

    pub(crate) fn history_picked(&mut self, direction: Direction, steps: u8) -> Task<Msg> {
        self.go_history(direction, usize::from(steps))
    }
}

impl FileManager {
    /// A middle click on `button` opens `target` in a background tab.
    pub(crate) fn opens_tab(&self, cx: &ViewCx, button: Element<Msg>, target: Option<PathBuf>) -> Element<Msg> {
        match target {
            Some(path) => self.passed_by_tab(
                cx,
                button.on_middle_press(move |_| Msg::OpenInBackgroundTab(path.clone())),
            ),
            None => button,
        }
    }

    /// The Back or Forward button, with its history menu on right click and a background tab on middle click (Nautilus,
    /// Nemo).
    pub(crate) fn step_button(&self, cx: &ViewCx, direction: Direction) -> Element<Msg> {
        let nearest = self.tab().history(direction).next().cloned();
        let leaves_search = direction == Direction::Back && self.tab().is_search();
        let enabled = nearest.is_some() || leaves_search;
        let (name, tip, msg) = match direction {
            Direction::Back => ("back", tr("Back"), Msg::Back),
            Direction::Forward => ("forward", tr("Forward"), Msg::Forward),
        };
        let button = self.icon_button(cx, name, name, tip, enabled, msg);
        let Some(nearest) = nearest else {
            return button;
        };
        let button = button
            .on_middle_press(move |_| Msg::OpenInBackgroundTab(nearest.clone()))
            .on_context_menu(move |p| Msg::HistoryMenu(p.window_x, p.window_y, direction));
        self.passed_by_tab(cx, button)
    }
}
