//! Permanent delete on a worker thread with its progress in the status bar and a Cancel button, so deleting a large
//! tree shows that something happens (Nautilus lists it among its operations).

use std::path::PathBuf;

use mykrut_core::{DeleteOutcome, copy_progress::CancelFlag, delete_with_progress};
use zelazo::app::{Element, Task, ViewCx};

use crate::{
    i18n::{tr, trn},
    model::{FileManager, Msg},
    status_bar::status_button,
};

pub const CANCEL_DELETE_BUTTON: &str = "status-delete-cancel";

/// A permanent delete still running.
pub struct Deleting {
    id: u64,
    pub removed: u64,
    paths: Vec<PathBuf>,
    cancel: CancelFlag,
}

/// How a permanent delete ended, as the UI thread needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteEnd {
    pub deleted: usize,
    pub removed: u64,
    pub cancelled: bool,
    pub errors: Vec<String>,
}

impl Deleting {
    /// A delete with no worker, for the screens registry.
    pub fn preview(removed: u64) -> Self {
        Self {
            id: 0,
            removed,
            paths: Vec::new(),
            cancel: CancelFlag::new(),
        }
    }
}

impl From<DeleteOutcome> for DeleteEnd {
    fn from(outcome: DeleteOutcome) -> Self {
        Self {
            deleted: outcome.deleted.len(),
            removed: outcome.removed,
            cancelled: outcome.cancelled,
            errors: outcome.errors.iter().map(crate::errors::copy).collect(),
        }
    }
}

impl FileManager {
    pub(crate) fn start_delete(&mut self, paths: Vec<PathBuf>) -> Task<Msg> {
        if let Err(e) = crate::mock_chaos::gate("delete") {
            self.error = Some(e);
            return Task::none();
        }
        let cancel = CancelFlag::new();
        self.next_transfer_id += 1;
        let id = self.next_transfer_id;
        self.deleting.push(Deleting {
            id,
            removed: 0,
            paths: paths.clone(),
            cancel: cancel.clone(),
        });
        let inbox = self.inbox.clone();
        std::thread::spawn(move || {
            let live = inbox.clone();
            let outcome = delete_with_progress(&paths, &cancel, move |p| live.send(Msg::DeleteProgress(id, p.removed)));
            inbox.send(Msg::DeleteDone(id, outcome.into()));
        });
        Task::none()
    }

    pub(crate) fn apply_deleting(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::DeleteProgress(id, removed) => {
                if let Some(deleting) = self.deleting.iter_mut().find(|d| d.id == id) {
                    deleting.removed = removed;
                }
                Task::none()
            }
            Msg::CancelDelete => {
                for deleting in &self.deleting {
                    deleting.cancel.cancel();
                }
                Task::none()
            }
            Msg::DeleteDone(id, end) => {
                let at = self.deleting.iter().position(|d| d.id == id);
                if let Some(done) = at.map(|at| self.deleting.remove(at))
                    && !end.cancelled
                    && end.errors.is_empty()
                {
                    self.select_after_deleted(&done.paths);
                }
                let note = end_note(&end);
                self.status_note = Some(note.clone());
                let notified = self.notify_ended(
                    crate::notice::Ended::Delete,
                    !end.cancelled && end.errors.is_empty(),
                    note,
                );
                if let Some(first) = end.errors.first() {
                    self.error = Some(match end.errors.len() {
                        1 => first.clone(),
                        n => trn(
                            n as u64 - 1,
                            "{first} (and {n} more error)",
                            "{first} (and {n} more errors)",
                            &[("first", first)],
                        ),
                    });
                }
                Task::batch([notified, self.reload_all()])
            }
            _ => Task::none(),
        }
    }

    /// "Deleting... 1,234 items removed" while a permanent delete runs.
    pub(crate) fn deleting_text(&self) -> Option<String> {
        let removed = self.deleting.iter().map(|d| d.removed).sum();
        (!self.deleting.is_empty()).then(|| {
            trn(
                removed,
                "Deleting... {count} item removed",
                "Deleting... {count} items removed",
                &[("count", &crate::format_util::grouped_number(removed))],
            )
        })
    }

    /// Cancel for all the running permanent deletes; an empty slot otherwise.
    pub(crate) fn cancel_delete_button(&self, cx: &ViewCx) -> Element<Msg> {
        if self.deleting.is_empty() {
            return Element::container(CANCEL_DELETE_BUTTON);
        }
        status_button(cx, CANCEL_DELETE_BUTTON, tr("Cancel").to_owned(), Msg::CancelDelete)
    }
}

fn end_note(end: &DeleteEnd) -> String {
    if end.cancelled {
        return trn(
            end.removed,
            "Deleting cancelled after {count} item",
            "Deleting cancelled after {count} items",
            &[("count", &crate::format_util::grouped_number(end.removed))],
        );
    }
    trn(end.deleted as u64, "{n} item deleted", "{n} items deleted", &[])
}
