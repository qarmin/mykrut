use mykrut_core::{Conflict, copy_progress::Op};
use zelazo::{
    app::{Element, Key, Space, ViewCx},
    widgets::{ElementExt, button, dialog, muted, progress_bar, row, text_input},
};

use crate::{
    archive::ArchiveFormat,
    format_util::human_size,
    model::{Dialog, FileManager, Msg},
    transfer::Transfer,
};

const PATTERN_HINT: &str =
    "Wildcards * and ?, classes such as [0-9]; several patterns separated by ; (case is ignored)";

/// Escape anywhere inside the modal sends `msg`.
pub fn dismissable(backdrop: Element<Msg>, msg: Msg) -> Element<Msg> {
    backdrop.on_key(move |key, _| (key == Key::Escape).then(|| msg.clone()))
}

/// What is worth telling about a name being typed for a new or renamed item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NameHint {
    Slash,
    Reserved,
    Hidden,
}

impl NameHint {
    fn of(name: &str) -> Option<Self> {
        if name.contains('/') {
            Some(Self::Slash)
        } else if name == "." || name == ".." {
            Some(Self::Reserved)
        } else if name.starts_with('.') {
            Some(Self::Hidden)
        } else {
            None
        }
    }

    fn text(self) -> &'static str {
        match self {
            Self::Slash => "A name cannot contain '/'.",
            Self::Reserved => "'.' and '..' cannot be used as a name.",
            Self::Hidden => "Names starting with a dot are hidden.",
        }
    }
}

#[derive(Clone, Copy)]
enum PasswordKind {
    Archive,
    Disk,
    Remote,
}

impl FileManager {
    fn confirm_view(cx: &ViewCx, title: &str, text: String, ok: &str, danger: bool) -> Element<Msg> {
        let ok_button = button(cx, "dialog-ok", ok.to_owned());
        let ok_button = if danger {
            ok_button.danger()
        } else {
            ok_button.primary()
        };
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-cancel", "Cancel")
                    .ghost()
                    .on_press(Msg::DialogCancel),
                if danger {
                    ok_button.on_press(Msg::DialogOk).destructive()
                } else {
                    ok_button.on_press(Msg::DialogOk)
                },
            ],
        );
        dismissable(
            dialog(cx, "dialog", title, [muted("dialog-text", text), buttons]),
            Msg::DialogCancel,
        )
    }

    pub(crate) fn dialog(&self, cx: &ViewCx, dialog_kind: &Dialog) -> Element<Msg> {
        match dialog_kind {
            Dialog::ConfirmDelete(paths) => {
                let text = format!("Permanently delete {} item(s)? This cannot be undone.", paths.len());
                return Self::confirm_view(cx, "Delete permanently", text, "Delete", true);
            }
            Dialog::MissingBookmark(path) => {
                let text = format!(
                    "The bookmarked folder {} cannot be opened. Remove the bookmark?",
                    path.display()
                );
                return Self::confirm_view(cx, "Bookmark unavailable", text, "Remove bookmark", true);
            }
            Dialog::ConfirmEmptyTrash => {
                return Self::confirm_view(
                    cx,
                    "Empty trash",
                    "Permanently delete everything in the trash?".to_owned(),
                    "Empty trash",
                    true,
                );
            }
            Dialog::Network(state) => return Self::network_view(cx, state),
            Dialog::ConfirmOpen(paths) => {
                return Self::confirm_view(
                    cx,
                    "Open files",
                    format!("Open {} files at once?", paths.len()),
                    "Open",
                    false,
                );
            }
            _ => {}
        }
        if let Dialog::BulkRename(paths) = dialog_kind {
            return self.bulk_dialog(cx, paths);
        }
        if let Dialog::EditServer(uri) = dialog_kind {
            return self.edit_server_view(cx, uri);
        }
        let title = match dialog_kind {
            Dialog::RemotePassword { uri, retry } => {
                let host = crate::remote::display_authority(uri);
                return self.password_dialog(cx, &host, *retry, PasswordKind::Remote);
            }
            Dialog::UnlockDevice { index, retry } => {
                let name = self.devices.get(*index).map_or_else(String::new, |d| d.name.clone());
                return self.password_dialog(cx, &name, *retry, PasswordKind::Disk);
            }
            Dialog::ExtractPassword { archives, retry } => {
                let name = archives
                    .first()
                    .and_then(|p| p.file_name())
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                return self.password_dialog(cx, &name, *retry, PasswordKind::Archive);
            }
            Dialog::NewFolder => "New folder",
            Dialog::NewFile => "New file",
            Dialog::NewFromTemplate(_) => "New document",
            Dialog::SelectPattern => "Select items matching",
            Dialog::ConnectServer => "Connect to server",
            Dialog::Compress(_) => "Compress",
            _ => "Rename",
        };
        let label = match dialog_kind {
            Dialog::ConnectServer => "Address",
            Dialog::SelectPattern => "Pattern",
            _ => "Name",
        };
        let field = text_input(cx, "dialog-name", label, self.dialog_text.clone())
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-cancel", "Cancel")
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", "OK").primary().on_press(Msg::DialogOk),
            ],
        );
        let mut body = vec![field, buttons];
        if matches!(dialog_kind, Dialog::Compress(_)) {
            body.splice(0..0, self.compress_options(cx));
        } else if *dialog_kind == Dialog::SelectPattern {
            body.insert(1, muted("dialog-pattern-hint", PATTERN_HINT));
        } else if let Some(hint) = NameHint::of(&self.dialog_text).filter(|_| *dialog_kind != Dialog::ConnectServer) {
            body.insert(1, muted("dialog-name-hint", hint.text()));
        }
        dismissable(dialog(cx, "dialog", title, body), Msg::DialogCancel)
    }

    fn edit_server_view(&self, cx: &ViewCx, uri: &str) -> Element<Msg> {
        let field = text_input(cx, "dialog-name", "Name", self.dialog_text.clone())
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-forget", "Forget")
                    .danger()
                    .on_press(Msg::RemoveServer(uri.to_owned())),
                button(cx, "dialog-cancel", "Cancel")
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", "Save").primary().on_press(Msg::DialogOk),
            ],
        );
        dismissable(
            dialog(
                cx,
                "dialog",
                "Edit server",
                [muted("dialog-hint", uri.to_owned()), field, buttons],
            ),
            Msg::DialogCancel,
        )
    }

    fn compress_options(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let chosen = ArchiveFormat::of_name(&self.dialog_text);
        let formats = row(
            cx,
            "compress-formats",
            Space::Xs,
            ArchiveFormat::ALL.map(|format| {
                let id = format!("compress-format{}", format.extension());
                let label = format.extension().trim_start_matches('.');
                let pick = button(cx, &id, label);
                let pick = if format == chosen {
                    pick.primary()
                } else {
                    pick.secondary()
                };
                pick.on_press(Msg::CompressFormat(format))
            }),
        );
        let mut options = vec![formats];
        if chosen.takes_password() {
            options.push(
                text_input(
                    cx,
                    "compress-password",
                    "Password (optional)",
                    self.compress_password.clone(),
                )
                .masked(true)
                .build()
                .on_input(Msg::CompressPassword),
            );
        }
        options
    }

    fn password_dialog(&self, cx: &ViewCx, host: &str, retry: bool, kind: PasswordKind) -> Element<Msg> {
        let field = text_input(cx, "dialog-name", "Password", self.dialog_text.clone())
            .masked(true)
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let hint = match (kind, retry) {
            (PasswordKind::Archive | PasswordKind::Disk, true) => "Wrong password, try again.",
            (PasswordKind::Archive, false) => "This archive is encrypted.",
            (PasswordKind::Disk, false) => "This volume is encrypted.",
            (PasswordKind::Remote, true) => "Could not connect, check the password.",
            (PasswordKind::Remote, false) => "Anonymous access was refused.",
        };
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-cancel", "Cancel")
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(
                    cx,
                    "dialog-ok",
                    match kind {
                        PasswordKind::Archive => "Extract",
                        PasswordKind::Disk => "Unlock",
                        PasswordKind::Remote => "Connect",
                    },
                )
                .primary()
                .on_press(Msg::DialogOk),
            ],
        );
        let hint = if host.is_empty() {
            hint.to_owned()
        } else {
            format!("{host}: {hint}")
        };
        dismissable(
            dialog(
                cx,
                "dialog",
                "Password required",
                [muted("dialog-hint", hint), field, buttons],
            ),
            Msg::DialogCancel,
        )
    }

    pub(crate) fn transfer_dialog(cx: &ViewCx, transfer: &Transfer) -> Element<Msg> {
        let verb = if transfer.op == Op::Copy { "Copying" } else { "Moving" };
        if let Some(existing) = &transfer.conflict {
            let name = existing
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let text = format!("\"{name}\" already exists in the destination.");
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
                    button(cx, "conflict-cancel", "Cancel")
                        .danger()
                        .on_press(Msg::TransferCancel),
                ],
            );
            return dismissable(
                dialog(
                    cx,
                    "transfer",
                    "File exists",
                    [muted("conflict-text", text), buttons, all],
                ),
                Msg::TransferCancel,
            );
        }
        let p = &transfer.progress;
        let current = p
            .current
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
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
                button(cx, "transfer-cancel", "Cancel")
                    .danger()
                    .on_press(Msg::TransferCancel),
            ],
        );
        dismissable(
            dialog(
                cx,
                "transfer",
                verb,
                [
                    muted("transfer-current", current),
                    progress_bar("transfer-bar", verb, p.fraction()),
                    muted("transfer-detail", detail),
                    muted("transfer-speed", transfer.speed_text().unwrap_or_default()),
                    buttons,
                ],
            ),
            Msg::TransferCancel,
        )
    }
}

#[cfg(test)]
mod hint_tests {
    use super::NameHint;

    #[test]
    fn a_name_that_cannot_be_used_or_will_be_hidden_gets_a_hint() {
        assert_eq!(NameHint::of("a/b"), Some(NameHint::Slash));
        assert_eq!(NameHint::of(".."), Some(NameHint::Reserved));
        assert_eq!(NameHint::of(".git"), Some(NameHint::Hidden));
        assert_eq!(NameHint::of("notes.txt"), None);
        assert_eq!(NameHint::of(""), None);
    }
}
