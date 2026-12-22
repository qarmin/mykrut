//! The messages that start an operation on the selection: rename, extract, compress, make links.

use zelazo::app::Task;

use crate::model::{Dialog, FileManager, Msg};

impl FileManager {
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
                    tab.reveal += 1;
                    return self.start_name_dialog(Dialog::Rename(path), name, is_dir);
                }
                [_, _, ..] => {
                    let paths = self.tab().selected_paths();
                    self.start_bulk_rename(paths);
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
                let paths = self.tab().selected_paths();
                if !paths.is_empty() {
                    let name = match paths.as_slice() {
                        [single] => crate::archive::default_archive_name(single),
                        _ => "archive.zip".to_owned(),
                    };
                    self.compress_password.clear();
                    return self.start_name_dialog(Dialog::Compress(paths), name, false);
                }
            }
            Msg::StartBulkRename => {
                let paths = self.tab().selected_paths();
                if paths.len() >= 2 {
                    self.start_bulk_rename(paths);
                }
            }
            _ => {}
        }
        Task::none()
    }
}
