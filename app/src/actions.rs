use mykrut_core::copy_progress::Op;
use zelazo::app::Task;

use crate::model::{Dialog, FileManager, Msg};
use crate::transfer::{ClipboardJob, Transfer, parse_clipboard_paths, path_to_uri, summary_text};
use crate::undo::UndoOp;

pub(crate) fn empty_trash_task() -> Task<Msg> {
    Task::run(|| match mykrut_core::trash_io::empty_trash() {
        Ok(n) => Msg::Finished(Ok(format!("Trash emptied ({n} items)"))),
        Err(e) => Msg::Finished(Err(format!("{e:#}"))),
    })
}

impl FileManager {
    fn set_clipboard(&mut self, op: Op) -> Task<Msg> {
        let paths = self.tab().selected_paths();
        if paths.is_empty() {
            return Task::none();
        }
        self.status_note = Some(format!(
            "{} {} item(s)",
            if op == Op::Copy { "Copied" } else { "Cut" },
            paths.len()
        ));
        let text = paths.iter().map(|p| path_to_uri(p)).collect::<Vec<_>>().join("\n");
        self.clipboard = Some(ClipboardJob { paths, op });
        if crate::mock::is_mock() {
            return Task::none();
        }
        Task::copy_to_clipboard(text)
    }

    fn begin_transfer(&mut self, job: ClipboardJob) {
        let dest = self.tab().current.clone();
        self.begin_transfer_to(job, dest);
    }

    pub(crate) fn begin_transfer_to(&mut self, job: ClipboardJob, dest: std::path::PathBuf) {
        self.status_note = None;
        self.transfer = Some(Transfer::start(job, dest, self.inbox.clone()));
    }

    fn paste(&mut self) -> Task<Msg> {
        if self.transfer.is_some() {
            return Task::none();
        }
        if let Some(job) = self.clipboard.clone() {
            self.begin_transfer(job);
            return Task::none();
        }
        if crate::mock::is_mock() {
            return Task::none();
        }
        Task::read_clipboard(Msg::PasteText)
    }

    pub(crate) fn apply_transfer(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Copy => return self.set_clipboard(Op::Copy),
            Msg::Cut => return self.set_clipboard(Op::Move),
            Msg::Paste => return self.paste(),
            Msg::ToOtherPane(is_move) => {
                let paths = self.tab().selected_paths();
                if let (Some(other), false) = (self.other_pane(), paths.is_empty() || self.transfer.is_some()) {
                    let dest = self.tab_at(other).current.clone();
                    let op = if is_move { Op::Move } else { Op::Copy };
                    self.begin_transfer_to(ClipboardJob { paths, op }, dest);
                }
            }
            Msg::DropFiles(paths) => {
                if !paths.is_empty()
                    && !paths.iter().any(|p| crate::mock::outside_sandbox(p))
                    && self.transfer.is_none()
                {
                    self.begin_transfer(ClipboardJob { paths, op: Op::Copy });
                }
            }
            Msg::PasteText(text) => {
                let paths = text.map_or_else(Vec::new, |t| parse_clipboard_paths(&t));
                if !paths.is_empty() && self.transfer.is_none() {
                    self.begin_transfer(ClipboardJob { paths, op: Op::Copy });
                }
            }
            Msg::AskDelete => {
                let paths = self.tab().selected_paths();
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
                                .map(|e| format!("{}: {e:#}", p.display()))
                        })
                        .collect();
                    match failed.first() {
                        Some(first) => Msg::Finished(Err(first.clone())),
                        None => Msg::Finished(Ok(format!("{} restored", paths.len()))),
                    }
                });
            }
            Msg::EmptyTrash => self.dialog = Some(Dialog::ConfirmEmptyTrash),
            Msg::TransferProgress(progress) => {
                if let Some(t) = &mut self.transfer {
                    t.progress = progress;
                }
            }
            Msg::TransferConflict(path) => {
                if let Some(t) = &mut self.transfer {
                    t.conflict = Some(path);
                }
            }
            Msg::ConflictAnswer(choice, remember) => {
                if let Some(t) = &mut self.transfer {
                    t.answer(choice, remember);
                }
            }
            Msg::TransferCancel => {
                if let Some(t) = &mut self.transfer {
                    t.cancel();
                }
            }
            Msg::TransferPause => {
                if let Some(t) = &mut self.transfer {
                    t.toggle_pause();
                }
            }
            Msg::TransferDone(summary) => {
                let op = self.transfer.take().map_or(Op::Copy, |t| t.op);
                if op == Op::Move && !summary.cancelled {
                    self.clipboard = None;
                }
                if let Some(first) = summary.errors.first() {
                    self.error = Some(first.clone());
                }
                self.status_note = Some(summary_text(op, &summary));
                if !summary.dests.is_empty() {
                    self.record(if op == Op::Move {
                        UndoOp::Move { pairs: summary.dests }
                    } else {
                        UndoOp::Copy {
                            dests: summary.dests.iter().map(|(_, d)| d.clone()).collect(),
                        }
                    });
                }
                return self.reload_all();
            }
            _ => {}
        }
        Task::none()
    }
}
