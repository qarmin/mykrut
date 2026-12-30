use mykrut_core::{copy_progress::Op, trash_io::Cans};
use zelazo::app::{ClipboardAction, Task};

use crate::{
    model::{Dialog, FileManager, Msg},
    transfer::{ClipboardJob, Transfer},
};

pub(crate) fn empty_trash_task() -> Task<Msg> {
    // the mock sandbox and the tests have a home can of their own, those of the volumes are the user's
    let cans = if cfg!(test) || crate::mock::is_mock() {
        Cans::Home
    } else {
        Cans::All
    };
    Task::run(move || match mykrut_core::trash_io::empty_trash(cans) {
        Ok(emptied) => Msg::Finished(match emptied.left.first() {
            None => Ok(crate::i18n::trn(
                emptied.count as u64,
                "Trash emptied ({n} item)",
                "Trash emptied ({n} items)",
                &[],
            )),
            Some(first) => Err(crate::i18n::trn(
                emptied.left.len() as u64,
                "{n} item could not be removed from the trash: {first}",
                "{n} items could not be removed from the trash: {first}",
                &[("first", &crate::errors::copy(first))],
            )),
        }),
        Err(e) => Msg::Finished(Err(crate::errors::restoring(&e))),
    })
}

impl FileManager {
    fn set_clipboard(&mut self, op: Op) -> Task<Msg> {
        self.hold_files(self.tab().selected_tops(), op)
    }

    /// Puts `paths` on the clipboard, to be copied or moved by a paste.
    pub(crate) fn hold_files(&mut self, paths: Vec<std::path::PathBuf>, op: Op) -> Task<Msg> {
        if paths.is_empty() {
            return Task::none();
        }
        let (one, other) = if op == Op::Copy {
            ("Copied {n} item", "Copied {n} items")
        } else {
            ("Cut {n} item", "Cut {n} items")
        };
        self.status_note = Some(crate::i18n::trn(paths.len() as u64, one, other, &[]));
        self.clipboard.hold(ClipboardJob {
            paths: paths.clone(),
            op,
        });
        if crate::mock::is_mock() {
            return Task::none();
        }
        match op {
            Op::Copy => Task::copy_files_to_clipboard(paths),
            Op::Move => Task::cut_files_to_clipboard(paths),
        }
    }

    /// Copies go beside the originals, so there must be a folder of their own: not the trash, search results or a
    /// collection.
    pub(crate) fn can_duplicate(&self) -> bool {
        let tab = self.tab();
        !tab.in_trash() && tab.search.is_none()
    }

    /// Files of another program let go over a pane, on the folder at the given row or beside the items.
    fn drop_files(&mut self, (tab, row): (usize, Option<usize>), paths: Vec<std::path::PathBuf>) {
        self.drop_target = None;
        let Some(tab) = self.tabs.get(tab) else {
            return;
        };
        let folder = match row {
            Some(row) => tab.entry(row).filter(|e| e.is_dir()).map(|e| e.path.clone()),
            None => tab.search.is_none().then(|| tab.current.clone()),
        };
        let Some(dest) = folder else {
            self.status_note = Some(crate::i18n::tr("Drop the files on a folder, this list is not one").to_owned());
            return;
        };
        if crate::trash_view::contains(&dest) {
            self.status_note = Some(crate::i18n::tr("Items in the trash can only be restored or deleted").to_owned());
            return;
        }
        // Our own drag out of the window dropped back on it arrives as a file drop too: into the folder
        // the files are already in, it does nothing (as in Nautilus) instead of making copies.
        let here = paths.iter().all(|p| p.parent() == Some(dest.as_path()));
        let into_itself = paths.contains(&dest);
        if !paths.is_empty() && !here && !into_itself && !paths.iter().any(|p| crate::mock::outside_sandbox(p)) {
            self.begin_transfer_to(ClipboardJob { paths, op: Op::Copy }, dest);
        }
    }

    fn begin_transfer(&mut self, job: ClipboardJob) {
        let dest = self.tab().current.clone();
        self.begin_transfer_to(job, dest);
    }

    pub(crate) fn begin_transfer_to(&mut self, job: ClipboardJob, dest: std::path::PathBuf) {
        self.status_note = None;
        self.error = None;
        self.mark_selections();
        self.next_transfer_id += 1;
        let transfer = Transfer::start(self.next_transfer_id, job, dest, self.inbox.clone());
        self.transfers.push(transfer);
    }

    fn paste(&mut self) -> Task<Msg> {
        let dest = self.tab().current.clone();
        self.paste_into(dest)
    }

    fn paste_into(&mut self, dest: std::path::PathBuf) -> Task<Msg> {
        self.menu = None;
        if crate::mock::is_mock() {
            self.paste_held(dest);
            return Task::none();
        }
        // the system clipboard decides: another program may have copied something since
        Task::read_clipboard_files(move |clipboard| {
            let op = match clipboard.action {
                ClipboardAction::Copy => Op::Copy,
                ClipboardAction::Cut => Op::Move,
            };
            Msg::PasteFilesInto(dest, clipboard.files, op)
        })
    }

    /// Pastes what was copied or cut here; false when there is nothing.
    pub(crate) fn paste_held(&mut self, dest: std::path::PathBuf) -> bool {
        let Some(job) = self.clipboard.take_for_paste() else {
            return false;
        };
        self.begin_transfer_to(job, dest);
        true
    }

    pub(crate) fn apply_transfer(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Copy => return self.set_clipboard(Op::Copy),
            Msg::Cut => return self.set_clipboard(Op::Move),
            Msg::Paste => return self.paste(),
            Msg::ToOtherPane(is_move) => {
                let paths = self.tab().selected_tops();
                if let (Some(other), false) = (self.other_pane(), paths.is_empty()) {
                    let dest = self.tab_at(other).current.clone();
                    let op = if is_move { Op::Move } else { Op::Copy };
                    self.begin_transfer_to(ClipboardJob { paths, op }, dest);
                }
            }
            Msg::FilesOver { tab, row, over } => self.drop_target = row.filter(|_| over).map(|row| (tab, row)),
            Msg::DropFiles { tab, row, paths } => self.drop_files((tab, row), paths),
            Msg::PasteInto(dest) => return self.paste_into(dest),
            Msg::PasteLinks => return self.paste_links(),
            Msg::PasteLinksTo(dest, files) => return self.paste_links_to(dest, files),
            Msg::Duplicate => {
                let paths = self.tab().selected_tops();
                if !paths.is_empty() && self.can_duplicate() {
                    self.begin_transfer(ClipboardJob { paths, op: Op::Copy });
                }
            }
            Msg::PasteFilesInto(dest, paths, _) if paths.is_empty() => {
                return Task::read_clipboard_data(crate::paste_text::IMAGE_MIMES, move |data| {
                    Msg::PasteImageInto(dest, data)
                });
            }
            Msg::PasteImageInto(dest, Some(data)) => {
                self.clipboard.clear();
                self.mark_selections();
                return crate::paste_text::paste_image_into(dest, data);
            }
            Msg::PasteImageInto(dest, None) => {
                return Task::read_clipboard(move |text| Msg::PasteTextInto(dest, text));
            }
            Msg::PasteTextInto(dest, text) => return self.paste_text_into(dest, text),
            Msg::ClipboardProbed(kind, held) => self.clipboard_probed(kind, held),
            Msg::ClipboardSeen(files) => self.clipboard.compare_with_system(&files),
            Msg::PasteFilesInto(dest, paths, op) => {
                self.clipboard.compare_with_system(&paths);
                let paths = self.clipboard.now_at(paths);
                if op == Op::Move {
                    self.clipboard.clear();
                }
                // what is gone meanwhile is reported by the transfer
                self.begin_transfer_to(ClipboardJob { paths, op }, dest);
            }
            Msg::AskDelete => {
                let paths = self.tab().selected_tops();
                if !paths.is_empty() {
                    self.menu = None;
                    self.dialog = Some(Dialog::ConfirmDelete(paths));
                }
            }
            Msg::RestoreSelected => {
                let paths = self.tab().selected_paths();
                return Task::run(move || {
                    if let Err(e) = crate::mock_chaos::gate("restore") {
                        return Msg::Finished(Err(e));
                    }
                    let failed: Vec<String> = paths
                        .iter()
                        .filter_map(|p| {
                            mykrut_core::trash_io::restore(p)
                                .err()
                                .map(|e| crate::errors::restoring_at(p, &e))
                        })
                        .collect();
                    match failed.first() {
                        Some(first) => Msg::Finished(Err(first.clone())),
                        None => Msg::Finished(Ok(crate::i18n::trn(
                            paths.len() as u64,
                            "Restored {n} item",
                            "Restored {n} items",
                            &[],
                        ))),
                    }
                });
            }
            Msg::EmptyTrash => self.dialog = Some(Dialog::ConfirmEmptyTrash),
            Msg::TransferProgress(..)
            | Msg::TransferConflict(..)
            | Msg::ConflictAnswer(..)
            | Msg::ConflictForAll(..)
            | Msg::ConflictRename(_)
            | Msg::ConflictRenameEdited(..)
            | Msg::TransferCancel(_)
            | Msg::TransferPause(_)
            | Msg::TransferDone(..)
            | Msg::ShowTransferHistory
            | Msg::ClearTransferHistory => return self.apply_transfer_event(msg),
            Msg::ShowTransferred(index) => return self.show_transferred(index),
            _ => {}
        }
        Task::none()
    }
}
