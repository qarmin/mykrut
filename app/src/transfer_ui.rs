//! Copies and moves that run side by side: a panel above the status bar with one entry each, and the question about
//! an existing file for the first one that asks.

use mykrut_core::{Conflict, copy_progress::Op};
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    widgets::{ElementExt, button, column, dialog, error_text, muted, progress_bar, row, text_input},
};

use crate::{
    format_util::human_size,
    i18n::tr,
    model::{Dialog, FileManager, Msg},
    transfer::{Finished, HISTORY_LEN, Transfer, summary_text},
    undo::UndoOp,
    view::fill,
};

const CONFLICT_NAME: &str = "conflict-name";

impl FileManager {
    fn transfer_mut(&mut self, id: u64) -> Option<&mut Transfer> {
        self.transfers.iter_mut().find(|t| t.id == id)
    }

    /// The transfer whose question about an existing file is shown; the others wait for theirs.
    pub(crate) fn conflicting(&self) -> Option<&Transfer> {
        self.transfers.iter().find(|t| t.conflict.is_some())
    }

    pub(crate) fn apply_transfer_event(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::TransferProgress(id, progress) => {
                if let Some(t) = self.transfer_mut(id) {
                    t.advance(progress);
                }
            }
            Msg::TransferConflict(id, path, sides) => {
                if let Some(t) = self.transfer_mut(id) {
                    t.ask(path, sides);
                }
            }
            Msg::ConflictRenameEdited(text) => {
                if let Some(t) = self.transfers.iter_mut().find(|t| t.conflict.is_some()) {
                    t.rename_to = text;
                }
            }
            Msg::ConflictAnswer(choice, remember) => {
                if let Some(t) = self.transfers.iter_mut().find(|t| t.conflict.is_some()) {
                    t.answer(choice, remember);
                }
            }
            Msg::TransferCancel(id) => {
                if let Some(t) = self.transfer_mut(id) {
                    t.cancel();
                }
            }
            Msg::TransferPause(id) => {
                if let Some(t) = self.transfer_mut(id) {
                    t.toggle_pause();
                }
            }
            Msg::TransferDone(id, summary) => return self.transfer_done(id, &summary),
            Msg::ShowTransferHistory => self.start_dialog(Dialog::TransferHistory, String::new()),
            Msg::ClearTransferHistory => {
                self.transfer_history.clear();
                self.dialog = None;
            }
            _ => {}
        }
        Task::none()
    }

    fn transfer_done(&mut self, id: u64, summary: &crate::transfer::Summary) -> Task<Msg> {
        let Some(at) = self.transfers.iter().position(|t| t.id == id) else {
            return Task::none();
        };
        let transfer = self.transfers.remove(at);
        let op = transfer.op;
        self.transfer_history.push_front(Finished {
            op,
            label: transfer.label,
            result: summary_text(op, summary),
            incomplete: summary.cancelled || !summary.errors.is_empty(),
        });
        self.transfer_history.truncate(HISTORY_LEN);
        if op == Op::Move && !summary.cancelled {
            self.clipboard = None;
        }
        if let Some(first) = summary.errors.first() {
            self.error = Some(first.clone());
        }
        self.status_note = Some(summary_text(op, summary));
        if !summary.dests.is_empty() {
            self.record(if op == Op::Move {
                UndoOp::Move {
                    pairs: summary.dests.clone(),
                }
            } else {
                UndoOp::Copy {
                    dests: summary.dests.iter().map(|(_, d)| d.clone()).collect(),
                }
            });
        }
        self.reload_all()
    }

    /// One entry per running transfer, newest last; nothing when none runs.
    pub(crate) fn transfer_panel(&self, cx: &ViewCx) -> Option<Element<Msg>> {
        if self.transfers.is_empty() {
            return None;
        }
        let entries = self.transfers.iter().map(|t| Self::transfer_entry(cx, t));
        Some(column(cx, "transfers", Space::Sm, entries))
    }

    fn transfer_entry(cx: &ViewCx, transfer: &Transfer) -> Element<Msg> {
        let id = transfer.id;
        let key = |part: &str| format!("transfer-{id}-{part}");
        let verb = if transfer.op == Op::Copy {
            tr("Copying")
        } else {
            tr("Moving")
        };
        let p = &transfer.progress;
        let current = p
            .current
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let mut detail = crate::i18n::trf(
            "{done} of {total} files, {bytes_done} of {bytes_total}",
            &[
                ("done", &p.files_done.to_string()),
                ("total", &p.files_total.to_string()),
                ("bytes_done", &human_size(p.bytes_done)),
                ("bytes_total", &human_size(p.bytes_total)),
            ],
        );
        if let Some(speed) = transfer.speed_text() {
            detail = format!("{detail} - {speed}");
        }
        if !current.is_empty() {
            detail = format!("{detail} - {current}");
        }
        let head = row(
            cx,
            &key("head"),
            Space::Sm,
            [
                fill(muted(&key("label"), format!("{verb} {}", transfer.label)).ellipsis()),
                button(
                    cx,
                    key("pause"),
                    if transfer.paused { tr("Resume") } else { tr("Pause") },
                )
                .secondary()
                .on_press(Msg::TransferPause(id)),
                button(cx, key("cancel"), tr("Cancel"))
                    .danger()
                    .on_press(Msg::TransferCancel(id)),
            ],
        );
        column(
            cx,
            &format!("transfer-{id}"),
            Space::Xs,
            [
                head,
                progress_bar(&key("bar"), verb, p.fraction()),
                muted(&key("detail"), detail).ellipsis(),
            ],
        )
    }

    /// The finished transfers, newest first, each with what went where and how it ended.
    pub(crate) fn transfer_history_view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut body: Vec<Element<Msg>> = if self.transfer_history.is_empty() {
            vec![muted("history-empty", tr("No copies or moves finished yet."))]
        } else {
            self.transfer_history
                .iter()
                .enumerate()
                .map(|(i, done)| {
                    let to = if done.op == Op::Copy { tr("Copy") } else { tr("Move") };
                    let text = format!("{to} {}: {}", done.label, done.result);
                    if done.incomplete {
                        error_text(&format!("history-{i}"), text)
                    } else {
                        muted(&format!("history-{i}"), text)
                    }
                })
                .collect()
        };
        body.push(row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "history-clear", tr("Clear"))
                    .ghost()
                    .disabled(self.transfer_history.is_empty())
                    .on_press(Msg::ClearTransferHistory),
                button(cx, "dialog-cancel", tr("Close"))
                    .primary()
                    .on_press(Msg::DialogCancel),
            ],
        ));
        crate::dialogs::dismissable(dialog(cx, "dialog", tr("Finished transfers"), body), Msg::DialogCancel)
    }

    pub(crate) fn conflict_dialog(cx: &ViewCx, transfer: &Transfer) -> Element<Msg> {
        let name = transfer
            .conflict
            .as_ref()
            .and_then(|existing| existing.file_name())
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let text = crate::i18n::trf("\"{name}\" already exists in the destination.", &[("name", &name)]);
        let typed = transfer.rename_to.trim().to_owned();
        let can_rename = !typed.is_empty() && typed != name && mykrut_core::validate_name(&typed).is_ok();
        let rename = row(
            cx,
            "conflict-rename-row",
            Space::Sm,
            [
                fill(
                    text_input(cx, CONFLICT_NAME, tr("New name"), transfer.rename_to.clone())
                        .build()
                        .on_input(Msg::ConflictRenameEdited)
                        .on_submit(move |text| Msg::ConflictAnswer(Conflict::RenameTo(text.trim().into()), false)),
                ),
                button(cx, "conflict-rename", tr("Rename"))
                    .secondary()
                    .disabled(!can_rename)
                    .build()
                    .on_press(Msg::ConflictAnswer(Conflict::RenameTo(typed.into()), false)),
            ],
        );
        let choice = |key: &str, label: &str, c: Conflict, remember: bool| {
            button(cx, key, label.to_owned())
                .secondary()
                .on_press(Msg::ConflictAnswer(c, remember))
        };
        let buttons = row(
            cx,
            "conflict-buttons",
            Space::Sm,
            [
                choice("conflict-replace", tr("Replace"), Conflict::Overwrite, false),
                choice("conflict-skip", tr("Skip"), Conflict::Skip, false),
                choice("conflict-both", tr("Keep both"), Conflict::KeepBoth, false),
            ],
        );
        let all = row(
            cx,
            "conflict-all",
            Space::Sm,
            [
                choice("conflict-replace-all", tr("Replace all"), Conflict::Overwrite, true),
                choice("conflict-skip-all", tr("Skip all"), Conflict::Skip, true),
                button(cx, "conflict-cancel", tr("Cancel"))
                    .danger()
                    .on_press(Msg::TransferCancel(transfer.id)),
            ],
        );
        crate::dialogs::dismissable(
            dialog(
                cx,
                "transfer",
                tr("File exists"),
                [
                    Some(muted("conflict-what", transfer.label.clone()).ellipsis()),
                    Some(muted("conflict-text", text)),
                    crate::conflict_sides::view(cx, transfer.sides),
                    Some(buttons),
                    Some(rename),
                    Some(all),
                ]
                .into_iter()
                .flatten(),
            ),
            Msg::TransferCancel(transfer.id),
        )
    }
}
