//! Presses, rubber bands and file drags on the panes, and the hover targets of a drag.

use std::path::PathBuf;

use zelazo::app::{Modifiers, Task};

use crate::model::{FileManager, Msg};

/// The pointer has to travel this far with the button held before the press is a drag and no longer a click.
const DRAG_THRESHOLD: f32 = 4.0;

/// What moving the pointer does while the button of the last press is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pull {
    /// Nothing: no press, or one that has done its work (it opened a folder, or Escape ended its drag).
    #[default]
    Nothing,
    /// The selected files go along.
    Files,
    /// A rubber band selects.
    Band,
}

/// The last press on a pane.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Press {
    pub pull: Pull,
    /// The tab and folder it was made in; what it began ends when another folder is shown.
    tab: u64,
    folder: PathBuf,
    /// The item pressed, by row and path; `None` for the empty space.
    item: Option<(usize, PathBuf)>,
    /// The press was on an item already selected: what these keys do to the selection waits for the release, since a
    /// drag takes the selection as it is.
    waiting: Option<Modifiers>,
    travel: (f32, f32),
}

impl Press {
    /// The files under the press can still go along, or do already.
    pub fn takes_files(&self) -> bool {
        self.pull == Pull::Files
    }
}

struct RowPress {
    row: usize,
    modifiers: Modifiers,
    clicks: u8,
    origin: (f32, f32),
    on_item: bool,
}

impl FileManager {
    /// The folder the last press was made in is still the one shown.
    fn press_is_current(&self) -> bool {
        let tab = self.tab();
        self.press.tab == tab.id && self.press.folder == tab.current
    }

    fn begin_press(&mut self, pull: Pull, item: Option<(usize, PathBuf)>, modifiers: Modifiers) {
        let tab = self.tab();
        self.press = Press {
            pull,
            tab: tab.id,
            folder: tab.current.clone(),
            item,
            ..Press::default()
        };
        self.band = None;
        self.band_base = modifiers.ctrl.then(|| self.tab().selected.to_vec());
    }

    fn row_down(&mut self, press: &RowPress) -> Task<Msg> {
        self.menu = None;
        let RowPress { row, modifiers, .. } = *press;
        let Some(path) = self.tab().entry(row).map(|e| e.path.clone()) else {
            return Task::none();
        };
        self.end_file_drag();
        let repeated = press.clicks > 1;
        if repeated && self.press.item.is_some() && !self.press_is_current() {
            // the click before opened the folder this row belongs to: the rest of it is not meant for the row
            self.press.pull = Pull::Nothing;
            self.plain_press = false;
            return Task::none();
        }
        let same_item = self.press.item.as_ref().is_some_and(|(_, pressed)| *pressed == path);
        let plain = !modifiers.ctrl && !modifiers.shift;
        let was_selected = self.tab().selected.contains(&path);
        let waits = was_selected && !modifiers.shift && (modifiers.ctrl || self.tab().selected.len() > 1);
        if !waits {
            self.tab_mut().select_row(row, modifiers);
        }
        let pull = if was_selected || press.on_item {
            Pull::Files
        } else {
            Pull::Band
        };
        self.begin_press(pull, Some((row, path)), modifiers);
        self.press.waiting = waits.then_some(modifiers);
        self.drag_origin = press.origin;
        self.plain_press = plain && !(repeated && same_item);
        if press.clicks == 2 && same_item && plain && !self.behavior.single_click {
            self.press.pull = Pull::Nothing;
            return self.open_entry(row);
        }
        Task::none()
    }

    /// The button was released without a drag: the change of the selection that waited for it is made.
    pub(crate) fn click_ended(&mut self, row: usize) {
        if let Some(modifiers) = self.press.waiting.take()
            && self.press_is_current()
        {
            self.tab_mut().select_row(row, modifiers);
        }
        self.press.pull = Pull::Nothing;
    }

    pub(crate) fn apply_pointer(&mut self, msg: &Msg) -> Task<Msg> {
        match *msg {
            Msg::RowDown {
                row,
                modifiers,
                clicks,
                origin,
                on_item,
            } => {
                return self.row_down(&RowPress {
                    row,
                    modifiers,
                    clicks,
                    origin,
                    on_item,
                });
            }
            Msg::Band {
                at,
                delta,
                layout,
                edge,
                held,
                local,
            } => {
                if self.drag_out_running() {
                    return Task::none();
                }
                if !self.press_is_current() {
                    self.end_file_drag();
                    self.press.pull = Pull::Nothing;
                }
                let travel = &mut self.press.travel;
                *travel = (travel.0 + delta.0, travel.1 + delta.1);
                let travel = *travel;
                let moving = self.drag_files || self.band.is_some();
                if !moving && travel.0.abs().max(travel.1.abs()) < DRAG_THRESHOLD {
                    return Task::none();
                }
                match self.press.pull {
                    Pull::Nothing => return Task::none(),
                    Pull::Files => {
                        if let Some(task) = self.file_drag_step(at, delta, (layout, edge), held, local) {
                            return task;
                        }
                    }
                    Pull::Band => self.band_step(at, travel, layout),
                }
                return self.band_edge_moved(edge, layout);
            }
            Msg::BandEdgeTick => return self.band_edge_tick(),
            Msg::BandEnd => {
                self.band = None;
                self.band_edge_stop();
            }
            Msg::PlaceHover { ref path, over } => self.place_hover(path, over),
            Msg::BookmarkSlotHover(over) => self.bookmark_slot_hover(over),
            Msg::TabHover { tab, over } => self.drop_tab = self.hovered(self.drop_tab, tab, over),
            Msg::DropOver { tab, row, over } => {
                self.drop_target = self.hovered(self.drop_target, (tab, row), over);
            }
            Msg::PaneHover { tab, over } => self.drop_pane = self.hovered(self.drop_pane, tab, over),
            Msg::DragEnd {
                at,
                layout,
                edge,
                held,
                local,
            } => {
                if self.drag_out_running() {
                    self.band = None;
                    return Task::none();
                }
                let pressed = self.press.item.as_ref().map(|(row, _)| *row);
                let clicked = !self.drag_files && self.band.is_none() && self.press.pull != Pull::Nothing;
                if let Some(row) = pressed.filter(|_| clicked) {
                    return self.apply(Msg::RowClick(row));
                }
                let window = self
                    .drag_pointer
                    .take()
                    .unwrap_or((self.drag_origin.0 + local.0, self.drag_origin.1 + local.1));
                return self.file_drag_dropped(at, (layout, edge), held, window);
            }
            Msg::DragOutEnded(outcome) => return self.drag_out_ended(outcome),
            Msg::BackgroundDown(modifiers) => {
                self.menu = None;
                self.end_file_drag();
                if !modifiers.ctrl && !modifiers.shift {
                    self.tab_mut().selected.clear();
                }
                self.begin_press(
                    Pull::Band,
                    None,
                    Modifiers {
                        ctrl: modifiers.ctrl || modifiers.shift,
                        ..modifiers
                    },
                );
            }
            _ => {}
        }
        Task::none()
    }

    /// The drop target after the pointer came onto (`over`) or left `target`; only a press on files looks for one.
    fn hovered<T: PartialEq>(&self, now: Option<T>, target: T, over: bool) -> Option<T> {
        if over && self.press.takes_files() {
            Some(target)
        } else {
            now.filter(|current| over || *current != target)
        }
    }
}
