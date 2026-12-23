//! Presses, rubber bands and file drags on the panes, and the hover targets of a drag.

use zelazo::app::Task;

use crate::model::{FileManager, Msg};

impl FileManager {
    pub(crate) fn apply_pointer(&mut self, msg: &Msg) -> Task<Msg> {
        match *msg {
            Msg::RowDown {
                row,
                modifiers,
                clicks,
                origin,
                on_item,
            } => {
                self.menu = None;
                let was_selected = self
                    .tab()
                    .entry(row)
                    .is_some_and(|e| self.tab().selected.contains(&e.path));
                self.tab_mut().select_row(row, modifiers);
                self.begin_press(modifiers.ctrl);
                self.drag_files = (was_selected || on_item) && !modifiers.ctrl && !modifiers.shift;
                self.drag_out = crate::drag_out::OutDrag::Inside;
                if self.drag_files {
                    self.drag_paths = self.tab().selected_paths();
                    self.drag_folders = self.tab().selected.folder_count() > 0;
                    self.drag_from = self.tab().current.clone();
                    self.drag_origin = origin;
                    self.drag_pointer = None;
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
                held,
                local,
            } => {
                if self.drag_out_running() {
                    return Task::none();
                }
                if self.drag_files {
                    self.drag_op = crate::drop_op::DropOp::from_held(held);
                    let window = self
                        .drag_pointer
                        .map_or((self.drag_origin.0 + local.0, self.drag_origin.1 + local.1), |p| {
                            (p.0 + delta.0, p.1 + delta.1)
                        });
                    self.drag_pointer = Some(window);
                    if let Some(task) = self.drag_out_step(window) {
                        return task;
                    }
                    self.drag_ghost = Some(at);
                    self.status_note = Some(self.drag_op.note(self.drag_paths.len()));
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
            Msg::DragEnd {
                at,
                layout,
                pane_w,
                held,
                local,
            } => {
                if self.drag_out_running() {
                    self.band = None;
                    return Task::none();
                }
                let window = self
                    .drag_pointer
                    .take()
                    .unwrap_or((self.drag_origin.0 + local.0, self.drag_origin.1 + local.1));
                return self.drag_end(at, layout, pane_w, held, window);
            }
            Msg::DragOutEnded(outcome) => return self.drag_out_ended(outcome),
            Msg::BackgroundDown => {
                self.menu = None;
                self.drag_files = false;
                self.drag_out = crate::drag_out::OutDrag::Inside;
                self.drop_target = None;
                self.begin_press(false);
                self.tab_mut().selected.clear();
            }
            _ => {}
        }
        Task::none()
    }
}
