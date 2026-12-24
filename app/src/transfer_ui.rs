//! Copies and moves that run side by side: a panel above the status bar with one entry each, and the question about
//! an existing file for the first one that asks.

use mykrut_core::{Conflict, copy_progress::Op};
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::{Dimension, Overflow},
    widgets::{ElementExt, button, checkbox, column, dialog_with_width, muted, progress_bar, row, text_input},
};

use crate::{
    format_util::human_size,
    i18n::tr,
    model::{Dialog, FileManager, Msg},
    text_fields::FieldMenu,
    transfer::{Finished, HISTORY_LEN, Transfer, summary_text},
    undo_op::UndoOp,
    view::fill,
};

const PANEL: &str = "transfers";
/// Two entries and the head of the third; the others are scrolled to, so that the files keep their room.
const PANEL_HEIGHT: f32 = 160.0;
const CONFLICT_NAME: &str = "conflict-name";
/// Wide enough for the four answers in one line.
const CONFLICT_WIDTH: f32 = 420.0;

impl FileManager {
    fn transfer_mut(&mut self, id: u64) -> Option<&mut Transfer> {
        self.transfers.iter_mut().find(|t| t.id == id)
    }

    /// The transfer whose question about an existing file is the next one; the others wait for theirs.
    pub(crate) fn conflicting(&self) -> Option<&Transfer> {
        self.transfers.iter().find(|t| t.conflict.is_some())
    }

    /// The transfer whose question is on the screen: it waits until the dialog in use is closed.
    pub(crate) fn asking(&self) -> Option<&Transfer> {
        self.conflicting().filter(|_| !self.in_dialog())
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
                    t.ask(path, *sides);
                }
            }
            Msg::ConflictRenameEdited(id, text) => {
                if let Some(t) = self.transfer_mut(id) {
                    t.rename_to = text;
                }
            }
            Msg::ConflictAnswer(id, choice, remember) => {
                if let Some(t) = self.transfer_mut(id) {
                    t.answer(choice, remember);
                }
            }
            Msg::ConflictForAll(id, on) => {
                if let Some(t) = self.transfer_mut(id) {
                    t.for_all = on;
                }
            }
            Msg::ConflictRename(id) => {
                if let Some(t) = self.transfer_mut(id) {
                    t.renaming = true;
                }
                return Task::focus(CONFLICT_NAME);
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
            first: summary.dests.first().map(|(_, dest)| dest.clone()),
        });
        self.transfer_history.truncate(HISTORY_LEN);
        if op == Op::Move {
            self.clipboard
                .forget_moved(summary.dests.iter().map(|(source, _)| source));
        }
        if let Some(first) = summary.errors.first() {
            self.error = Some(first.clone());
        }
        let result = summary_text(op, summary);
        self.status_note = Some(result.clone());
        let complete = !summary.cancelled && summary.errors.is_empty();
        let label = self
            .transfer_history
            .front()
            .map_or_else(String::new, |f| f.label.clone());
        let notified = self.notify_ended(
            crate::notice::Ended::Transfer(op),
            complete,
            format!("{label}\n{result}"),
        );
        if let Some(undo) = &summary.undo {
            self.record(UndoOp::Transfer(undo.clone()));
        }
        Task::batch([notified, self.reload_all()])
    }

    /// One entry per running transfer and archive, newest last; nothing when none runs.
    pub(crate) fn transfer_panel(&self, cx: &ViewCx) -> Option<Element<Msg>> {
        let transfers = self.transfers.iter().map(|t| Self::transfer_entry(cx, t));
        let entries: Vec<_> = transfers.chain(self.archive_entries(cx)).collect();
        (!entries.is_empty()).then(|| {
            column(cx, PANEL, Space::Sm, entries).map_node(|mut node| {
                node.layout.max_size.height = Dimension::Px(PANEL_HEIGHT);
                node.layout.overflow_y = Overflow::Scroll;
                node
            })
        })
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
                    .secondary()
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
    pub(crate) fn conflict_dialog(&self, cx: &ViewCx, transfer: &Transfer) -> Element<Msg> {
        let id = transfer.id;
        let name = transfer
            .conflict
            .as_ref()
            .and_then(|existing| existing.file_name())
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let text = crate::i18n::trf("\"{name}\" already exists in the destination.", &[("name", &name)]);
        let typed = transfer.rename_to.trim().to_owned();
        let taken = name.clone();
        let fits = move |new: &str| !new.is_empty() && new != taken && mykrut_core::validate_name(new).is_ok();
        let can_rename = fits(&typed);
        let rename = transfer.renaming.then(|| {
            row(
                cx,
                "conflict-rename-row",
                Space::Sm,
                [
                    fill(
                        text_input(cx, CONFLICT_NAME, tr("New name"), transfer.rename_to.clone())
                            .build()
                            .with_menu(cx)
                            .on_input(move |text| Msg::ConflictRenameEdited(id, text))
                            .on_submit(move |text| {
                                if fits(text.trim()) {
                                    Msg::ConflictAnswer(id, Conflict::RenameTo(text.trim().into()), false)
                                } else {
                                    Msg::ConflictRenameEdited(id, text.to_owned())
                                }
                            }),
                    ),
                    button(cx, "conflict-rename", tr("Rename"))
                        .secondary()
                        .disabled(!can_rename)
                        .build()
                        .on_press(Msg::ConflictAnswer(id, Conflict::RenameTo(typed.into()), false)),
                ],
            )
        });
        let merge = transfer.sides.merge;
        let replace = if merge { tr("Merge") } else { tr("Replace") };
        let answer = |c: Conflict| Msg::ConflictAnswer(id, c, transfer.for_all);
        let more_to_come = transfer.several || merge || transfer.progress.files_total > 1;
        let for_all = if more_to_come {
            checkbox(
                cx,
                "conflict-for-all",
                tr("Do the same for the others"),
                transfer.for_all,
            )
            .on_toggle(move |on| Msg::ConflictForAll(id, on))
        } else {
            Element::container("conflict-for-all-none")
        };
        let other_name = (!transfer.renaming).then(|| {
            button(cx, "conflict-other-name", tr("Another name..."))
                .ghost()
                .on_press(Msg::ConflictRename(id))
        });
        let more = row(
            cx,
            "conflict-more",
            Space::Sm,
            [Some(fill(for_all)), other_name].into_iter().flatten(),
        );
        let buttons = crate::dialogs::footer(
            cx,
            "conflict-buttons",
            [
                button(cx, "conflict-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::TransferCancel(id)),
                button(cx, "conflict-skip", tr("Skip"))
                    .secondary()
                    .on_press(answer(Conflict::Skip)),
                button(cx, "conflict-both", tr("Keep both"))
                    .secondary()
                    .on_press(answer(Conflict::KeepBoth)),
                if transfer.sides.loses_folder {
                    button(cx, "conflict-replace", replace).danger()
                } else {
                    button(cx, "conflict-replace", replace).primary()
                }
                .on_press(answer(Conflict::Overwrite)),
            ],
        );
        crate::dialog_fit::dismissable(
            dialog_with_width(
                cx,
                "transfer",
                &crate::conflict_sides::title(&transfer.sides, &name),
                CONFLICT_WIDTH,
                [
                    Some(muted("conflict-what", transfer.label.clone()).ellipsis()),
                    Some(muted("conflict-text", text)),
                    merge.then(|| {
                        muted(
                            "conflict-merge-hint",
                            tr("Files with the same name inside are asked about."),
                        )
                    }),
                    transfer.sides.loses_folder.then(|| {
                        zelazo::widgets::label(
                            "conflict-loss",
                            tr("Replacing it deletes everything in the folder.").to_owned(),
                        )
                    }),
                    crate::conflict_sides::view(self, cx, &transfer.sides),
                    Some(more),
                    rename,
                    Some(buttons),
                ]
                .into_iter()
                .flatten(),
            ),
            Msg::TransferCancel(transfer.id),
        )
    }
}
