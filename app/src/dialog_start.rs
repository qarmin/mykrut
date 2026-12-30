//! The messages that start an operation on the selection: rename, extract, compress, make links.

use std::time::Duration;

use zelazo::app::Task;

use crate::model::{Dialog, FileManager, Msg};

/// How long a question that comes by itself waits before it looks again whether the user is done with another dialog.
pub const DIALOG_WAIT: Duration = Duration::from_millis(500);

/// Background work ended with a question. Put over an open dialog it would lose what is typed there, and take the Enter
/// meant for it, which in the one of [`Msg::TrashFailed`] deletes files for good.
const fn asks_by_itself(msg: &Msg) -> bool {
    matches!(
        msg,
        Msg::TrashFailed(_) | Msg::ExtractNeedsPassword { .. } | Msg::UnlockRefused { .. }
    )
}

impl FileManager {
    pub(crate) fn has_to_wait(&self, msg: &Msg) -> bool {
        asks_by_itself(msg) && (self.in_dialog() || self.conflicting().is_some())
    }

    /// The user is busy with something over the files that was opened on purpose.
    pub(crate) fn in_dialog(&self) -> bool {
        self.dialog.is_some()
            || self.settings_open
            || self.properties.is_some()
            || self.preview.is_some()
            || self.open_with.is_some()
            || self.folder_pick.is_some()
    }

    pub(crate) fn apply_start(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::StartRename => match self.tab().selected_entries().as_slice() {
                [entry] => {
                    let (path, name) = (entry.path.clone(), entry.name().to_owned());
                    let is_dir = entry.is_dir();
                    let tab = self.tab_mut();
                    // the popover hangs under the row, so the row is scrolled into view first
                    let row = tab.entries().position(|e| e.path == path);
                    tab.cursor = row;
                    tab.show_cursor();
                    return self.start_name_dialog(Dialog::Rename(path), name, is_dir);
                }
                [_, _, ..] => {
                    let paths = self.tab().selected_paths();
                    return self.start_bulk_rename(paths);
                }
                [] => {}
            },
            Msg::Extract => {
                let archives = self.selected_archives();
                return self.extract_task(archives, None, None);
            }
            Msg::ExtractNeedsPassword { archives, retry, into } => {
                self.status_note = None;
                self.start_dialog(Dialog::ExtractPassword { archives, retry, into }, String::new());
            }
            Msg::MakeLink => return self.make_links_task(),
            Msg::StartCompress => {
                let paths = self.tab().selected_tops();
                if !paths.is_empty() {
                    let name = crate::archive::default_archive_name(&paths);
                    self.compress_password.clear();
                    return self.start_name_dialog(Dialog::Compress(paths), name, false);
                }
            }
            Msg::StartBulkRename => {
                let paths = self.tab().selected_paths();
                if paths.len() >= 2 {
                    return self.start_bulk_rename(paths);
                }
            }
            _ => {}
        }
        Task::none()
    }
}
