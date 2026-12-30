//! Items the trash did not take (no room for it, a disk without one): like Nautilus and Nemo, mykrut asks whether to
//! delete them for good, unless that could not work either.

use std::path::PathBuf;

use zelazo::app::Task;

use crate::{
    model::{Dialog, FileManager, Msg},
    undo_op::UndoOp,
};

/// How a move to the trash ended that did not take everything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashFailure {
    pub left: Vec<PathBuf>,
    /// What went to the trash before the failure.
    pub trashed: Vec<PathBuf>,
    pub why: String,
}

impl FileManager {
    pub(crate) fn trash_failed(&mut self, failure: TrashFailure) -> Task<Msg> {
        let TrashFailure { left, trashed, why } = failure;
        if !trashed.is_empty() {
            self.record(UndoOp::Trash { paths: trashed });
        }
        self.status_note = None;
        if !left.is_empty() && left.iter().all(|p| mykrut_core::file_ops::can_remove(p)) {
            self.dialog = Some(Dialog::TrashFailed { paths: left, why });
        } else {
            self.error = Some(why);
        }
        self.reload_all()
    }
}
