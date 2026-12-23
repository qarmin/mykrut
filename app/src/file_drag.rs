//! Dragged files inside the window: the label that follows the pointer, what they are over and what the release does.
//! They go only to a target under the pointer (a folder, the other pane, a tab, a sidebar entry), anywhere else the
//! release does nothing, and Escape ends the drag.

use std::path::PathBuf;

use zelazo::app::{Element, Modifiers, Task};

use crate::{
    band::{Band, BandLayout},
    band_edge::Edge,
    drop_op::DropOp,
    model::{FileManager, Msg},
    pointer::Pull,
};

const GHOST_ICON: u32 = 16;

impl FileManager {
    /// The first step of a drag of files: from here on the selected files are the dragged ones.
    fn start_file_drag(&mut self) {
        self.drag_files = true;
        self.drag_out = crate::drag_out::OutDrag::Inside;
        self.drag_paths = self.tab().selected_paths();
        self.drag_folders = self.tab().selected.folder_count() > 0;
        self.drag_from = self.tab().current.clone();
        self.drag_pointer = None;
    }

    /// A step of the pointer with files held; the task is there when the drag went on outside the window.
    pub(crate) fn file_drag_step(
        &mut self,
        at: (f32, f32),
        delta: (f32, f32),
        list: (BandLayout, Edge),
        held: Modifiers,
        local: (f32, f32),
    ) -> Option<Task<Msg>> {
        if !self.drag_files {
            self.start_file_drag();
        }
        self.drag_op = DropOp::from_held(held);
        let window = self
            .drag_pointer
            .map_or((self.drag_origin.0 + local.0, self.drag_origin.1 + local.1), |p| {
                (p.0 + delta.0, p.1 + delta.1)
            });
        self.drag_pointer = Some(window);
        if let Some(task) = self.drag_out_step(window) {
            return Some(task);
        }
        self.drag_ghost = Some(at);
        self.status_note = Some(self.drag_op.note(self.drag_paths.len()));
        self.mark_own_folder(at, list);
        None
    }

    /// Marks the folder of the pane the files come from that lies at `at` in its content. Worked out from the place
    /// and not from hovering, since the rows move under a resting pointer while the list scrolls.
    pub(crate) fn mark_own_folder(&mut self, at: (f32, f32), (layout, edge): (BandLayout, Edge)) {
        let active = self.active;
        let own = self.folder_at(at, layout, edge).map(|row| (active, row));
        if own.is_some() || self.drop_target.is_some_and(|(tab, _)| tab == active) {
            self.drop_target = own;
        }
    }

    fn folder_at(&self, at: (f32, f32), layout: BandLayout, edge: Edge) -> Option<usize> {
        if !edge.shows(at) {
            return None;
        }
        let spot = Band {
            origin: at,
            cur: at,
            layout,
        };
        spot.hits(self.tab().len())
            .first()
            .copied()
            .filter(|&row| self.dest_in((self.active, row), &self.drag_paths).is_some())
    }

    /// The folder in this row of a tab, unless it is one of the `dragged` items.
    fn dest_in(&self, (tab, row): (usize, usize), dragged: &[PathBuf]) -> Option<PathBuf> {
        self.tabs
            .get(tab)?
            .entry(row)
            .filter(|e| e.is_dir() && !dragged.contains(&e.path))
            .map(|e| e.path.clone())
    }

    /// The files were let go at `at` in the content of their pane, `window` in the window: moved on the same device,
    /// copied otherwise, when something there takes them.
    pub(crate) fn file_drag_dropped(
        &mut self,
        at: (f32, f32),
        list: (BandLayout, Edge),
        held: Modifiers,
        window: (f32, f32),
    ) -> Task<Msg> {
        if self.drag_files {
            self.mark_own_folder(at, list);
        }
        let paths = std::mem::take(&mut self.drag_paths);
        let over_bookmarks = self.drop_bookmark;
        let folder_of = |tab: usize| self.tabs.get(tab).map(|t| t.current.clone());
        let dest = self
            .drop_place
            .clone()
            .or_else(|| self.drop_tab.filter(|&tab| tab != self.active).and_then(folder_of))
            .or_else(|| self.drop_target.and_then(|target| self.dest_in(target, &paths)))
            .or_else(|| self.drop_pane.filter(|&tab| tab != self.active).and_then(folder_of));
        let dragged = self.drag_files;
        self.end_file_drag();
        self.press.pull = Pull::Nothing;
        self.band = None;
        self.band_edge_stop();
        match dest {
            _ if !dragged => Task::none(),
            _ if over_bookmarks => {
                self.bookmark_dropped(&paths);
                Task::none()
            }
            Some(dest) => self.drop_into(paths, dest, held, window),
            None => Task::none(),
        }
    }

    /// Forgets a drag of files wherever it stands; the files stay where they are.
    pub(crate) fn end_file_drag(&mut self) {
        if std::mem::take(&mut self.drag_files) {
            self.status_note = None;
            self.band_edge_stop();
        }
        self.drag_out = crate::drag_out::OutDrag::Inside;
        self.drag_op = DropOp::Auto;
        self.drag_paths.clear();
        self.drag_ghost = None;
        self.drag_pointer = None;
        self.drop_target = None;
        self.drop_pane = None;
        self.drop_tab = None;
        self.drop_place = None;
        self.drop_bookmark = false;
    }

    /// Escape while files are dragged: the drag is over although the button is still held.
    pub(crate) fn cancel_file_drag(&mut self) {
        self.end_file_drag();
        self.press.pull = Pull::Nothing;
    }

    /// The ghost of the files being dragged out of pane `ti`, when they are.
    pub(crate) fn drag_ghost_for(&self, ti: usize) -> Option<Element<Msg>> {
        let at = self.drag_ghost.filter(|_| self.drag_files && ti == self.active)?;
        let tab = self.tab_at(ti);
        let first = self
            .drag_paths
            .first()
            .and_then(|path| tab.entries().find(|e| &e.path == path));
        let icon =
            first.map(|entry| crate::icons::for_entry("drag-ghost-icon", entry, GHOST_ICON, self.marks(&entry.path)));
        let text = match (self.drag_paths.as_slice(), first) {
            ([_], Some(entry)) => self
                .drag_op
                .ghost_label_one(&crate::format_util::display_name(entry.name())),
            _ => self.drag_op.ghost_label(self.drag_paths.len()),
        };
        Some(crate::band::ghost(at, icon, text))
    }
}
