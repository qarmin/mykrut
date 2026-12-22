//! Files dragged past the edge of the window go on as a platform drag to another application (a file manager, a mail
//! composer, a browser upload), like Nautilus, Nemo and cosmic-files do.

use zelazo::app::{DragAction, DragOutcome, Task};

use crate::{
    drop_op::DropOp,
    i18n::trn,
    model::{FileManager, Msg},
};

/// Where a drag of files stands with respect to the outside of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutDrag {
    /// Still inside, or it never left.
    #[default]
    Inside,
    /// The platform follows the pointer outside; the window sees no more steps of it until it answers.
    Running,
    /// The platform cannot drag out (Wayland, a headless run): the drag stays a drag inside the window.
    Unsupported,
}

impl DropOp {
    /// The actions offered to the receiver, the one the held keys ask for first; with no key a copy, which never
    /// loses the files whatever the receiver does.
    pub fn offered(self) -> [DragAction; 3] {
        match self {
            Self::Move => [DragAction::Move, DragAction::Copy, DragAction::Link],
            Self::Link => [DragAction::Link, DragAction::Copy, DragAction::Move],
            Self::Auto | Self::Copy | Self::Ask => [DragAction::Copy, DragAction::Move, DragAction::Link],
        }
    }
}

fn outside(window: (f32, f32), size: (u32, u32)) -> bool {
    window.0 < 0.0 || window.1 < 0.0 || window.0 >= size.0 as f32 || window.1 >= size.1 as f32
}

impl FileManager {
    /// A step of a file drag at window point `window`: the first one outside the window starts the platform drag.
    pub(crate) fn drag_out_step(&mut self, window: (f32, f32)) -> Option<Task<Msg>> {
        if self.drag_out != OutDrag::Inside {
            return None;
        }
        let size = (*self
            .window_seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner))?;
        if !outside(window, size) {
            return None;
        }
        self.drag_out = OutDrag::Running;
        self.drag_ghost = None;
        self.drop_target = None;
        self.drop_tab = None;
        self.drop_place = None;
        self.drop_bookmark = false;
        self.band_edge_stop();
        let n = self.drag_paths.len() as u64;
        self.status_note = Some(trn(
            n,
            "Dragging {n} item to another application",
            "Dragging {n} items to another application",
            &[],
        ));
        Some(Task::start_file_drag(
            self.drag_paths.clone(),
            self.drag_op.offered(),
            Msg::DragOutEnded,
        ))
    }

    /// While the platform runs the drag, the window's own steps and release of it are left to the platform.
    pub(crate) fn drag_out_running(&self) -> bool {
        self.drag_out == OutDrag::Running
    }

    pub(crate) fn drag_out_ended(&mut self, outcome: DragOutcome) -> Task<Msg> {
        if outcome == DragOutcome::Unsupported {
            if self.drag_out == OutDrag::Running {
                self.drag_out = OutDrag::Unsupported;
                self.status_note = self.drag_files.then(|| self.drag_op.note(self.drag_paths.len()));
            }
            return Task::none();
        }
        self.drag_out = OutDrag::Inside;
        self.drag_files = false;
        self.drag_ghost = None;
        self.drag_op = DropOp::Auto;
        self.status_note = None;
        let from = std::mem::take(&mut self.drag_from);
        self.drag_paths.clear();
        if outcome != DragOutcome::Dropped(DragAction::Move) {
            return Task::none();
        }
        // The receiver moved the files itself: the folders they left only have to show it.
        Task::batch(
            self.tabs
                .iter_mut()
                .filter(|tab| tab.current == from)
                .map(crate::tab::Tab::load)
                .collect::<Vec<_>>(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_points_past_an_edge_are_outside() {
        let size = (800, 600);
        assert!(!outside((0.0, 0.0), size));
        assert!(!outside((799.0, 599.0), size));
        assert!(outside((-1.0, 10.0), size));
        assert!(outside((10.0, 600.0), size));
        assert!(outside((800.0, 10.0), size));
    }

    #[test]
    fn the_held_keys_choose_the_preferred_action() {
        assert_eq!(DropOp::Auto.offered()[0], DragAction::Copy);
        assert_eq!(DropOp::Move.offered()[0], DragAction::Move);
        assert_eq!(DropOp::Link.offered()[0], DragAction::Link);
    }
}
