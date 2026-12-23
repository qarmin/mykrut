//! The menu of the Back and Forward buttons (right click), listing the folders a step can go to, like Nautilus,
//! Nemo and cosmic-files.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use zelazo::app::{Element, Task, ViewCx};

use crate::{
    i18n::tr,
    menu::Action,
    model::{FileManager, MenuState, Msg},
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

    /// Goes `steps` entries back or forward at once; the folders passed over stay in the history on the other side.
    pub fn go_history(&mut self, direction: Direction, steps: usize) -> Task<Msg> {
        let available = self.history(direction).count();
        if steps == 0 || steps > available {
            return Task::none();
        }
        let from = self.current.clone();
        for _ in 0..steps {
            let (take, give) = match direction {
                Direction::Back => (&mut self.back, &mut self.forward),
                Direction::Forward => (&mut self.forward, &mut self.back),
            };
            if let Some(next) = take.pop() {
                give.push(std::mem::replace(&mut self.current, next));
            }
        }
        let target = std::mem::replace(&mut self.current, from);
        self.navigate(target, false)
    }
}

impl FileManager {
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
        self.places.iter().find(|place| place.path == path).map_or_else(
            || {
                path.file_name()
                    .map_or_else(|| "/".to_owned(), |n| n.to_string_lossy().into_owned())
            },
            |place| place.name.clone(),
        )
    }

    pub(crate) fn history_picked(&mut self, direction: Direction, steps: u8) -> Task<Msg> {
        self.tab_mut().go_history(direction, usize::from(steps))
    }
}

impl FileManager {
    /// A middle click on `button` opens `target` in a background tab.
    pub(crate) fn opens_tab(
        &self,
        cx: &ViewCx,
        button: Element<Msg>,
        target: Option<PathBuf>,
        wrap: impl Fn(Msg) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        match target {
            Some(path) => self.passed_by_tab(
                cx,
                button.on_middle_press(move |_| wrap(Msg::OpenInBackgroundTab(path.clone()))),
            ),
            None => button,
        }
    }

    /// The Back or Forward button of the tab at `ti`, its keys prefixed with `pre`, with its history menu on right
    /// click and a background tab on middle click (Nautilus, Nemo); `wrap` turns a message into one for that tab's pane.
    pub(crate) fn step_button(
        &self,
        cx: &ViewCx,
        ti: usize,
        pre: &str,
        direction: Direction,
        wrap: impl Fn(Msg) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let nearest = self.tab_at(ti).history(direction).next().cloned();
        let (name, tip, msg) = match direction {
            Direction::Back => ("back", tr("Back"), Msg::Back),
            Direction::Forward => ("forward", tr("Forward"), Msg::Forward),
        };
        let button = Self::icon_button(cx, &format!("{pre}{name}"), name, tip, nearest.is_some(), wrap(msg));
        let Some(nearest) = nearest else {
            return button;
        };
        let wrap = Arc::new(wrap);
        let wrap_middle = Arc::clone(&wrap);
        let button = button
            .on_middle_press(move |_| wrap_middle(Msg::OpenInBackgroundTab(nearest.clone())))
            .on_context_menu(move |p| wrap(Msg::HistoryMenu(p.window_x, p.window_y, direction)));
        self.passed_by_tab(cx, button)
    }
}
