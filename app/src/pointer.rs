//! Presses, rubber bands and file drags on the panes, and the hover targets of a drag.

use zelazo::app::Task;

use crate::model::{FileManager, Msg};

impl FileManager {
    pub(crate) fn apply_pointer(&mut self, msg: &Msg) -> Task<Msg> {
        match *msg {
            Msg::RowDown { row, modifiers, clicks } => {
                self.menu = None;
                let was_selected = self
                    .tab()
                    .entry(row)
                    .is_some_and(|e| self.tab().selected.contains(&e.path));
                self.tab_mut().select_row(row, modifiers);
                self.begin_press(modifiers.ctrl);
                self.drag_files = was_selected && !modifiers.ctrl && !modifiers.shift;
                if self.drag_files {
                    self.drag_paths = self.tab().selected_paths();
                    self.drag_folders = self.tab().selected.folder_count() > 0;
                    self.drag_from = self.tab().current.clone();
                }
                self.drag_ghost = None;
                let plain = !modifiers.ctrl && !modifiers.shift;
                self.plain_press = plain && clicks == 1;
                if clicks >= 2 && plain && !self.behavior.single_click {
                    return self.open_entry(row);
                }
            }
            Msg::Band {
                at,
                delta,
                layout,
                edge,
            } => {
                if self.drag_files {
                    self.drag_ghost = Some(at);
                    let count = self.drag_paths.len();
                    self.status_note = Some(crate::i18n::trn(
                        count as u64,
                        "Dragging {n} item: release on a folder, the other pane or a sidebar place",
                        "Dragging {n} items: release on a folder, the other pane or a sidebar place",
                        &[],
                    ));
                } else {
                    self.band_step(at, delta, layout);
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
            Msg::TabHover { tab, over } => {
                if over && self.drag_files {
                    self.drop_tab = Some(tab);
                    return crate::spring::wait(Msg::SpringTab(tab));
                } else if self.drop_tab == Some(tab) {
                    self.drop_tab = None;
                }
            }
            Msg::DropOver { tab, row, over } => {
                if over && self.drag_files {
                    self.drop_target = Some((tab, row));
                    return crate::spring::wait(Msg::SpringOpen { tab, row });
                } else if self.drop_target == Some((tab, row)) {
                    self.drop_target = None;
                }
            }
            Msg::SpringOpen { tab, row } => return self.spring_open(tab, row),
            Msg::SpringTab(tab) => self.spring_tab(tab),
            Msg::DragEnd { at, layout, pane_w } => return self.drag_end(at, layout, pane_w),
            Msg::BackgroundDown => {
                self.menu = None;
                self.drag_files = false;
                self.drop_target = None;
                self.begin_press(false);
                self.tab_mut().selected.clear();
            }
            _ => {}
        }
        Task::none()
    }
}
