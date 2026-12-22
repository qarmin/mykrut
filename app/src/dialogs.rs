use zelazo::{
    app::{Element, Key, Space, Task, ViewCx},
    widgets::{ElementExt, button, dialog, muted, row, text_input},
};

use crate::{
    archive::ArchiveFormat,
    i18n::{tr, trf, trn},
    model::{Dialog, FileManager, Msg},
};

/// The text field of the one-line dialogs (rename, new folder, pattern, ...).
pub(crate) const NAME_FIELD: &str = "dialog-name";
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
            Self::Slash => tr("A name cannot contain '/'."),
            Self::Reserved => tr("'.' and '..' cannot be used as a name."),
            Self::Hidden => tr("Names starting with a dot are hidden."),
        }
    }
}

/// What to tell about `name` typed for a new or renamed item, if anything.
pub(crate) fn name_hint(name: &str) -> Option<&'static str> {
    NameHint::of(name).map(NameHint::text)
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
                button(cx, "dialog-cancel", tr("Cancel"))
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
                let text = trn(
                    paths.len() as u64,
                    "Permanently delete {n} item? This cannot be undone.",
                    "Permanently delete {n} items? This cannot be undone.",
                    &[],
                );
                return Self::confirm_view(cx, tr("Delete permanently"), text, tr("Delete"), true);
            }
            Dialog::MissingBookmark(path) => {
                let text = trf(
                    "The bookmarked folder {folder} cannot be opened. Remove the bookmark?",
                    &[("folder", &path.display().to_string())],
                );
                return Self::confirm_view(cx, tr("Bookmark unavailable"), text, tr("Remove bookmark"), true);
            }
            Dialog::ConfirmEmptyTrash => {
                return Self::confirm_view(
                    cx,
                    tr("Empty trash"),
                    tr("Permanently delete everything in the trash?").to_owned(),
                    tr("Empty trash"),
                    true,
                );
            }
            Dialog::Network(state) => return Self::network_view(cx, state),
            Dialog::TransferHistory => return self.transfer_history_view(cx),
            Dialog::RunScript(path) => return Self::script_dialog(cx, path),
            Dialog::ConfirmOpen(paths) => {
                return Self::confirm_view(
                    cx,
                    tr("Open files"),
                    trn(
                        paths.len() as u64,
                        "Open {n} file at once?",
                        "Open {n} files at once?",
                        &[],
                    ),
                    tr("Open"),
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
            Dialog::ExtractPassword { archives, retry, .. } => {
                let name = archives
                    .first()
                    .and_then(|p| p.file_name())
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                return self.password_dialog(cx, &name, *retry, PasswordKind::Archive);
            }
            Dialog::NewFolder => tr("New folder"),
            Dialog::NewFolderWith(_) => tr("New folder with selection"),
            Dialog::NewFile => tr("New file"),
            Dialog::NewFromTemplate(_) => tr("New document"),
            Dialog::SelectPattern => tr("Select items matching"),
            Dialog::ConnectServer => tr("Connect to server"),
            Dialog::Compress(_) => tr("Compress"),
            Dialog::RenameBookmark(_) => tr("Rename bookmark"),
            _ => tr("Rename"),
        };
        let label = match dialog_kind {
            Dialog::ConnectServer => tr("Address"),
            Dialog::SelectPattern => tr("Pattern"),
            _ => tr("Name"),
        };
        let field = text_input(cx, NAME_FIELD, label, self.dialog_text.clone())
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", tr("OK")).primary().on_press(Msg::DialogOk),
            ],
        );
        let mut body = vec![field, buttons];
        if matches!(dialog_kind, Dialog::Compress(_)) {
            body.splice(1..1, self.compress_options(cx));
        } else if *dialog_kind == Dialog::SelectPattern {
            body.insert(1, muted("dialog-pattern-hint", tr(PATTERN_HINT)));
        } else if let Some(hint) = NameHint::of(&self.dialog_text)
            .filter(|_| !matches!(dialog_kind, Dialog::ConnectServer | Dialog::RenameBookmark(_)))
        {
            body.insert(1, muted("dialog-name-hint", hint.text()));
        }
        dismissable(dialog(cx, "dialog", title, body), Msg::DialogCancel)
    }

    fn edit_server_view(&self, cx: &ViewCx, uri: &str) -> Element<Msg> {
        let field = text_input(cx, NAME_FIELD, tr("Name"), self.dialog_text.clone())
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-forget", tr("Forget"))
                    .danger()
                    .on_press(Msg::RemoveServer(uri.to_owned())),
                button(cx, "dialog-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", tr("Save")).primary().on_press(Msg::DialogOk),
            ],
        );
        dismissable(
            dialog(
                cx,
                "dialog",
                tr("Edit server"),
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
                    tr("Password (optional)"),
                    self.compress_password.clone(),
                )
                .masked(true)
                .placeholder(tr("Password (optional)"))
                .build()
                .on_input(Msg::CompressPassword),
            );
        }
        options
    }

    fn password_dialog(&self, cx: &ViewCx, host: &str, retry: bool, kind: PasswordKind) -> Element<Msg> {
        let field = text_input(cx, NAME_FIELD, tr("Password"), self.dialog_text.clone())
            .masked(true)
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let hint = match (kind, retry) {
            (PasswordKind::Archive | PasswordKind::Disk, true) => tr("Wrong password, try again."),
            (PasswordKind::Archive, false) => tr("This archive is encrypted."),
            (PasswordKind::Disk, false) => tr("This volume is encrypted."),
            (PasswordKind::Remote, true) => tr("Could not connect, check the password."),
            (PasswordKind::Remote, false) => tr("Anonymous access was refused."),
        };
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(
                    cx,
                    "dialog-ok",
                    match kind {
                        PasswordKind::Archive => tr("Extract"),
                        PasswordKind::Disk => tr("Unlock"),
                        PasswordKind::Remote => tr("Connect"),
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
                tr("Password required"),
                [muted("dialog-hint", hint), field, buttons],
            ),
            Msg::DialogCancel,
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

/// Chars of `name` before its extension (all of a folder's name, and of a name whose only dot starts it), the part
/// a rename selects first like every file manager does.
pub(crate) fn stem_chars(name: &str, is_dir: bool) -> usize {
    let stem = match name.rfind('.') {
        Some(dot) if dot > 0 && !is_dir => name.get(..dot).unwrap_or(name),
        _ => name,
    };
    stem.chars().count()
}

/// Focuses the name field of the dialog being opened with its first `chars` selected.
pub(crate) fn select_name(chars: usize) -> Task<Msg> {
    Task::batch([Task::focus(NAME_FIELD), Task::select_text(NAME_FIELD, 0, chars)])
}

#[cfg(test)]
mod stem_tests {
    use super::stem_chars;

    #[test]
    fn the_stem_leaves_out_the_extension_of_files_only() {
        assert_eq!(stem_chars("report.final.pdf", false), 12);
        assert_eq!(stem_chars("zażółć.txt", false), 6);
        assert_eq!(stem_chars(".bashrc", false), 7);
        assert_eq!(stem_chars("photos.2024", true), 11);
        assert_eq!(stem_chars("README", false), 6);
    }
}
