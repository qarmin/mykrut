//! Closing the window while files are copied, packed or deleted: it asks, then stops the work and waits until every
//! operation has removed its unfinished file. A step being undone or redone cannot be stopped and is waited for.

use zelazo::app::Task;

use crate::{
    archive_jobs::ArchiveMsg,
    i18n::tr,
    model::{Dialog, FileManager, Msg},
};

impl FileManager {
    fn is_working(&self) -> bool {
        !self.transfers.is_empty()
            || !self.archive_jobs.is_empty()
            || !self.deleting.is_empty()
            || self.undo_queue.is_running()
    }

    /// The window waits for the work it stopped; closing it once more does not.
    pub(crate) fn leave(&mut self) -> Task<Msg> {
        if self.leaving || !self.is_working() {
            return Task::quit();
        }
        self.start_dialog(Dialog::ConfirmLeave, String::new());
        Task::none()
    }

    pub(crate) fn leave_confirmed(&mut self) -> Task<Msg> {
        self.leaving = true;
        self.undo_queue.forget_waiting();
        for transfer in &mut self.transfers {
            transfer.cancel();
        }
        let jobs: Vec<u64> = self
            .archive_jobs
            .iter()
            .map(crate::archive_jobs::ArchiveJob::id)
            .collect();
        // these only raise a flag, so there is no task to keep
        for id in jobs {
            drop(self.apply_archive(ArchiveMsg::Cancel(id)));
        }
        drop(self.apply_deleting(Msg::CancelDelete));
        self.status_note = Some(tr("Stopping...").to_owned());
        self.left()
    }

    /// Closes the window once the last operation has ended.
    pub(crate) fn left(&self) -> Task<Msg> {
        if self.leaving && !self.is_working() {
            Task::quit()
        } else {
            Task::none()
        }
    }

    /// What closing the window by its frame or the window manager sends instead, when there is work to stop.
    pub(crate) fn asks_before_leaving(&self) -> Option<Msg> {
        (self.is_working() && !self.leaving).then_some(Msg::Quit)
    }
}
