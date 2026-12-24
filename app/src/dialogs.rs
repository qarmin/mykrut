use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::Justify,
    widgets::{ElementExt, button, dialog, muted, row, text_input},
};

use crate::{
    archive::ArchiveFormat,
    dialog_fit::dismissable,
    i18n::{tr, trf, trn},
    model::{Dialog, FileManager, Msg},
    password_dialog::PasswordKind,
    text_fields::FieldMenu,
    view::fill,
};

/// The text field of the one-line dialogs (rename, new folder, pattern, ...).
pub(crate) const NAME_FIELD: &str = "dialog-name";
/// The password of a new archive.
pub(crate) const COMPRESS_PASSWORD: &str = "compress-password";
const PATTERN_HINT: &str =
    "Wildcards * and ?, classes such as [0-9]; several patterns separated by ; (case is ignored)";

/// The buttons at the bottom of a dialog, at its end like in GTK, the one that does what the dialog asks last; those that
/// do not fit (long words of a translation) go to a second line.
pub(crate) fn footer(cx: &ViewCx, key: &str, buttons: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
    row(cx, key, Space::Sm, buttons).map_node(|mut n| {
        n.layout.justify = Justify::End;
        n.layout.wrap = true;
        n
    })
}

/// Longest name in bytes that Linux file systems take.
const NAME_MAX_BYTES: usize = 255;

/// What is worth telling about a name being typed for a new or renamed item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameHint {
    Slash,
    Reserved,
    TooLong,
    /// An item of that name is already in the folder (a folder when `true`), as Nautilus warns while typing.
    Exists(bool),
    Hidden,
    /// Ends in `~`, which marks a backup file and hides it like a dot does.
    Backup,
}

impl NameHint {
    /// `existing` tells whether the folder already holds an item named so: `Some(is_dir)` when it does.
    pub(crate) fn of(name: &str, existing: impl FnOnce(&str) -> Option<bool>) -> Option<Self> {
        if name.contains('/') {
            Some(Self::Slash)
        } else if name == "." || name == ".." {
            Some(Self::Reserved)
        } else if name.len() > NAME_MAX_BYTES {
            Some(Self::TooLong)
        } else if let Some(is_dir) = existing(name) {
            Some(Self::Exists(is_dir))
        } else if name.starts_with('.') {
            Some(Self::Hidden)
        } else if name.ends_with(crate::hidden_list::BACKUP_SUFFIX) {
            Some(Self::Backup)
        } else {
            None
        }
    }

    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Slash => tr("A name cannot contain '/'."),
            Self::Reserved => tr("'.' and '..' cannot be used as a name."),
            Self::TooLong => tr("The name is too long."),
            Self::Exists(true) => tr("A folder with that name already exists."),
            Self::Exists(false) => tr("A file with that name already exists."),
            Self::Hidden => tr("Names starting with a dot are hidden."),
            Self::Backup => tr("Names ending with '~' are backup files and are hidden."),
        }
    }

    /// The name cannot be used: the OK button waits for another one.
    pub(crate) fn blocks(self) -> bool {
        !matches!(self, Self::Hidden | Self::Backup)
    }
}

impl FileManager {
    /// What to tell about the name typed in `dialog` for an item of the current folder; `own` is the item being
    /// renamed, whose own name is no clash. The listing is asked, not the disk, so typing never waits on a slow mount.
    pub(crate) fn name_hint(&self, dialog: &Dialog) -> Option<NameHint> {
        let own = match dialog {
            Dialog::Rename(path) => Some(path.as_path()),
            Dialog::NewFolder | Dialog::NewFile | Dialog::NewFromTemplate(_) | Dialog::NewFolderWith(_) => None,
            _ => return None,
        };
        let name = self.dialog_text.trim();
        NameHint::of(name, |name| {
            let current = &self.tab().current;
            self.tab()
                .all
                .iter()
                .find(|e| e.name() == name && Some(e.path.as_path()) != own && e.path.parent() == Some(current))
                .map(mykrut_core::FileEntry::is_dir)
        })
    }
}

impl FileManager {
    fn confirm_view(cx: &ViewCx, title: &str, text: String, ok: &str, danger: bool) -> Element<Msg> {
        cx.focus_on_show(if danger { "dialog-cancel" } else { "dialog-ok" });
        let ok_button = button(cx, "dialog-ok", ok.to_owned());
        let ok_button = if danger {
            ok_button.danger()
        } else {
            ok_button.primary()
        };
        let buttons = footer(
            cx,
            "dialog-buttons",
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
            Dialog::TrashFailed { paths, why } => {
                let question = trn(
                    paths.len() as u64,
                    "Delete {n} item permanently instead? This cannot be undone.",
                    "Delete {n} items permanently instead? This cannot be undone.",
                    &[],
                );
                return Self::confirm_view(
                    cx,
                    tr("Cannot move to the trash"),
                    format!("{why}. {question}"),
                    tr("Delete permanently"),
                    true,
                );
            }
            Dialog::MissingBookmark(path) => {
                let text = trf(
                    "The bookmarked folder {folder} cannot be opened. Remove the bookmark?",
                    &[("folder", &path.display().to_string())],
                );
                return Self::confirm_view(cx, tr("Bookmark unavailable"), text, tr("Remove bookmark"), true);
            }
            Dialog::ConfirmClearRecent => {
                return Self::confirm_view(
                    cx,
                    tr("Clear recent files"),
                    tr("The list is shared by all programs of the desktop. The files themselves stay.").to_owned(),
                    tr("Clear list"),
                    true,
                );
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
            Dialog::ConfirmLeave => {
                return Self::confirm_view(
                    cx,
                    tr("Close the window"),
                    tr("Files are still being copied, moved, packed or deleted. Closing the window stops that before it is finished.").to_owned(),
                    tr("Stop and close"),
                    true,
                );
            }
            Dialog::Network(state) => return Self::network_view(cx, state),
            Dialog::TransferHistory => return self.transfer_history_view(cx),
            Dialog::About => return Self::about_view(cx),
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
        if *dialog_kind == Dialog::ConnectServer {
            return self.connect_dialog(cx);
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
            Dialog::Compress(_) => tr("Compress"),
            Dialog::RenameBookmark(_) => tr("Rename bookmark"),
            _ => tr("Rename"),
        };
        let (label, action) = match dialog_kind {
            Dialog::SelectPattern => (tr("Pattern"), tr("Select")),
            Dialog::Compress(_) => (tr("Name"), tr("Compress")),
            Dialog::NewFolder | Dialog::NewFolderWith(_) | Dialog::NewFile | Dialog::NewFromTemplate(_) => {
                (tr("Name"), tr("Create"))
            }
            _ => (tr("Name"), tr("Rename")),
        };
        cx.focus_on_show(NAME_FIELD);
        let field = text_input(cx, NAME_FIELD, label, self.dialog_text.clone())
            .build()
            .with_menu()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let buttons = footer(
            cx,
            "dialog-buttons",
            [
                button(cx, "dialog-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::DialogCancel),
                {
                    let blocked = self.name_hint(dialog_kind).is_some_and(NameHint::blocks)
                        || *dialog_kind == Dialog::SelectPattern
                            && mykrut_core::NamePattern::parse(&self.dialog_text).is_none();
                    let ok = button(cx, "dialog-ok", action).primary().disabled(blocked);
                    if blocked {
                        ok.build()
                    } else {
                        ok.on_press(Msg::DialogOk)
                    }
                },
            ],
        );
        let mut body = vec![field, buttons];
        if matches!(dialog_kind, Dialog::Compress(_)) {
            body.splice(1..1, self.compress_options(cx));
        } else if *dialog_kind == Dialog::SelectPattern {
            body.insert(1, muted("dialog-pattern-hint", tr(PATTERN_HINT)));
        } else if let Some(hint) = self.name_hint(dialog_kind) {
            body.insert(1, muted("dialog-name-hint", hint.text()));
        }
        dismissable(dialog(cx, "dialog", title, body), Msg::DialogCancel)
    }

    fn edit_server_view(&self, cx: &ViewCx, uri: &str) -> Element<Msg> {
        cx.focus_on_show(NAME_FIELD);
        cx.select_on_show(NAME_FIELD);
        let field = text_input(cx, NAME_FIELD, tr("Name"), self.dialog_text.clone())
            .build()
            .with_menu()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let buttons = footer(
            cx,
            "dialog-buttons",
            [
                button(cx, "dialog-forget", tr("Forget"))
                    .danger()
                    .on_press(Msg::RemoveServer(uri.to_owned())),
                fill(Element::container("dialog-buttons-gap")),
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
        // shown for every format, so the dialog does not move under the pointer that picks one
        let hint = if chosen.takes_password() {
            tr("Password (optional)")
        } else {
            tr("No password for this format")
        };
        let password = if chosen.takes_password() {
            self.compress_password.clone()
        } else {
            String::new()
        };
        let password = text_input(cx, COMPRESS_PASSWORD, hint, password)
            .masked(true)
            .placeholder(hint)
            .disabled(!chosen.takes_password())
            .build()
            .with_menu()
            .on_input(Msg::CompressPassword);
        vec![formats, password]
    }
}

#[cfg(test)]
mod hint_tests {
    use super::NameHint;

    #[test]
    fn a_name_that_cannot_be_used_or_will_be_hidden_gets_a_hint() {
        let none = |_: &str| None;
        assert_eq!(NameHint::of("a/b", none), Some(NameHint::Slash));
        assert_eq!(NameHint::of("..", none), Some(NameHint::Reserved));
        assert_eq!(NameHint::of(".git", none), Some(NameHint::Hidden));
        assert_eq!(NameHint::of("notes.txt", none), None);
        assert_eq!(NameHint::of("notes.txt~", none), Some(NameHint::Backup));
        assert_eq!(NameHint::of("", none), None);
        assert_eq!(NameHint::of(&"x".repeat(256), none), Some(NameHint::TooLong));
        assert_eq!(NameHint::of("sub", |_| Some(true)), Some(NameHint::Exists(true)));
        assert!(!NameHint::Hidden.blocks() && !NameHint::Backup.blocks() && NameHint::Exists(false).blocks());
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
