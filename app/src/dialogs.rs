use mykrut_core::copy_progress::Op;
use mykrut_core::Conflict;
use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_widgets::{ElementExt, MenuItem, button, context_menu, dialog, muted, progress_bar, row, text_input};

use crate::format_util::human_size;
use crate::model::{Dialog, FileManager, Msg};
use crate::transfer::Transfer;

/// Escape anywhere inside the modal sends `msg`.
pub fn dismissable(backdrop: Element<Msg>, msg: Msg) -> Element<Msg> {
    backdrop.on_key(move |key, _| (key == Key::Escape).then(|| msg.clone()))
}

impl FileManager {
    pub(crate) fn context_menu(&self, cx: &ViewCx) -> Element<Msg> {
        let Some(menu) = &self.menu else { return Element::container("no-menu") };
        let can_paste = self.clipboard.is_some();
        let items: Vec<MenuItem> = if menu.on_row {
            let single = self.tab().selected.len() == 1;
            vec![
                MenuItem::new("Open"),
                MenuItem::new("Rename").disabled(!single).shortcut("F2"),
                MenuItem::new("Move to trash").shortcut("Del"),
                MenuItem::new("Copy").shortcut("Ctrl+C").divided(),
                MenuItem::new("Cut").shortcut("Ctrl+X"),
                MenuItem::new("Paste").disabled(!can_paste).shortcut("Ctrl+V"),
                MenuItem::new("New folder").divided(),
                MenuItem::new("Refresh"),
                MenuItem::new("Properties").shortcut("Ctrl+I").divided(),
            ]
        } else {
            vec![MenuItem::new("Paste").shortcut("Ctrl+V"), MenuItem::new("New folder"), MenuItem::new("Refresh")]
        };
        context_menu(cx, "context-menu", menu.at, items, Msg::MenuPick, Msg::CloseMenu)
    }

    pub(crate) fn dialog(&self, cx: &ViewCx, dialog_kind: &Dialog) -> Element<Msg> {
        if let Dialog::ConfirmDelete(paths) = dialog_kind {
            let text = format!("Permanently delete {} item(s)? This cannot be undone.", paths.len());
            let buttons = row(
                cx,
                "dialog-buttons",
                Space::Sm,
                [
                    button(cx, "dialog-cancel", "Cancel").ghost().on_press(Msg::DialogCancel),
                    button(cx, "dialog-ok", "Delete").danger().on_press(Msg::DialogOk),
                ],
            );
            return dismissable(dialog(cx, "dialog", "Delete permanently", [muted("dialog-text", text), buttons]), Msg::DialogCancel);
        }
        let title = if matches!(dialog_kind, Dialog::NewFolder) { "New folder" } else { "Rename" };
        let field = text_input(cx, "dialog-name", "Name", self.dialog_text.clone())
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-cancel", "Cancel").ghost().on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", "OK").primary().on_press(Msg::DialogOk),
            ],
        );
        dismissable(dialog(cx, "dialog", title, [field, buttons]), Msg::DialogCancel)
    }

    pub(crate) fn transfer_dialog(cx: &ViewCx, transfer: &Transfer) -> Element<Msg> {
        let verb = if transfer.op == Op::Copy { "Copying" } else { "Moving" };
        if let Some(existing) = &transfer.conflict {
            let name = existing.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let text = format!("\"{name}\" already exists in the destination.");
            let choice = |key: &str, label: &str, c: Conflict, remember: bool| {
                button(cx, key, label.to_owned()).secondary().on_press(Msg::ConflictAnswer(c, remember))
            };
            let buttons = row(
                cx,
                "conflict-buttons",
                Space::Sm,
                [
                    choice("conflict-replace", "Replace", Conflict::Overwrite, false),
                    choice("conflict-skip", "Skip", Conflict::Skip, false),
                    choice("conflict-both", "Keep both", Conflict::KeepBoth, false),
                ],
            );
            let all = row(
                cx,
                "conflict-all",
                Space::Sm,
                [
                    choice("conflict-replace-all", "Replace all", Conflict::Overwrite, true),
                    choice("conflict-skip-all", "Skip all", Conflict::Skip, true),
                    button(cx, "conflict-cancel", "Cancel").danger().on_press(Msg::TransferCancel),
                ],
            );
            return dismissable(dialog(cx, "transfer", "File exists", [muted("conflict-text", text), buttons, all]), Msg::TransferCancel);
        }
        let p = &transfer.progress;
        let current = p.current.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let detail = format!(
            "{} of {} files, {} of {}",
            p.files_done,
            p.files_total,
            human_size(p.bytes_done),
            human_size(p.bytes_total)
        );
        let buttons = row(
            cx,
            "transfer-buttons",
            Space::Sm,
            [
                button(cx, "transfer-pause", if transfer.paused { "Resume" } else { "Pause" })
                    .secondary()
                    .on_press(Msg::TransferPause),
                button(cx, "transfer-cancel", "Cancel").danger().on_press(Msg::TransferCancel),
            ],
        );
        dismissable(
            dialog(
                cx,
                "transfer",
                verb,
                [muted("transfer-current", current), progress_bar("transfer-bar", verb, p.fraction()), muted("transfer-detail", detail), buttons],
            ),
            Msg::TransferCancel,
        )
    }
}
