//! A picture or text on the clipboard pasted into a folder becomes a file, as in Nautilus and cosmic-files.

use std::{
    io::Write as _,
    path::{Path, PathBuf},
};

use zelazo::app::Task;

use crate::{
    i18n::{tr, trf},
    model::{FileManager, Msg},
    undo_op::UndoOp,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardKind {
    Files,
    Image,
    Text,
}

/// The names of the new files before `(1)` and the like are added on a clash.
const PASTED_TEXT_NAME: &str = "Pasted text.txt";
const PASTED_IMAGE_STEM: &str = "Pasted image";

/// The picture formats asked of the clipboard, in order of preference, with the extension of the file each becomes.
const IMAGE_TYPES: [(&str, &str); 5] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/webp", "webp"),
    ("image/gif", "gif"),
    ("image/bmp", "bmp"),
];
pub const IMAGE_MIMES: [&str; 5] = [
    IMAGE_TYPES[0].0,
    IMAGE_TYPES[1].0,
    IMAGE_TYPES[2].0,
    IMAGE_TYPES[3].0,
    IMAGE_TYPES[4].0,
];

fn image_extension(mime: &str) -> &'static str {
    IMAGE_TYPES
        .iter()
        .find(|(m, _)| *m == mime)
        .map_or(IMAGE_TYPES[0].1, |(_, ext)| ext)
}

fn write_new(dest: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let path = mykrut_core::unique_destination(dest, name);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| crate::errors::io_at(&path, &e))?;
    if let Err(e) = file.write_all(bytes) {
        // a part of a picture on a full disk is of no use
        let _ = std::fs::remove_file(&path);
        return Err(crate::errors::io_at(&path, &e));
    }
    Ok(path)
}

/// What the system clipboard held when a menu last opened: Paste is offered for files and text copied elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemClipboard {
    pub files: bool,
    pub image: bool,
    pub text: bool,
}

impl FileManager {
    /// Paste has something to paste: files copied in mykrut, or files or text the system clipboard held when the
    /// menu opened.
    pub(crate) fn can_paste(&self) -> bool {
        self.clipboard.is_some()
            || self.system_clipboard.files
            || self.system_clipboard.image
            || self.system_clipboard.text
    }

    /// Asks the system clipboard what it holds, for the enabled state of Paste in a menu that is opening.
    pub(crate) fn probe_clipboard(&mut self) -> Task<Msg> {
        self.system_clipboard = SystemClipboard::default();
        if crate::mock::is_mock() {
            return Task::none();
        }
        Task::batch([
            Task::read_clipboard_files(|c| Msg::ClipboardProbed(ClipboardKind::Files, !c.files.is_empty())),
            Task::read_clipboard_data(IMAGE_MIMES, |d| Msg::ClipboardProbed(ClipboardKind::Image, d.is_some())),
            Task::read_clipboard(|t| Msg::ClipboardProbed(ClipboardKind::Text, t.is_some_and(|t| !t.is_empty()))),
        ])
    }

    pub(crate) fn clipboard_probed(&mut self, kind: ClipboardKind, held: bool) {
        match kind {
            ClipboardKind::Files => self.system_clipboard.files = held,
            ClipboardKind::Image => self.system_clipboard.image = held,
            ClipboardKind::Text => self.system_clipboard.text = held,
        }
    }

    /// The system clipboard held no files or picture: its text, if any, goes into a new file in `dest`.
    pub(crate) fn paste_text_into(&mut self, dest: PathBuf, text: Option<String>) -> Task<Msg> {
        // Without the files, but nothing or our own list of paths there: the clipboard gave out less than was put on it.
        let text = text.filter(|t| !t.is_empty() && !self.clipboard.is_text_of_held(t));
        let Some(text) = text else {
            if !self.paste_held(dest) {
                self.status_note = Some(tr("Nothing to paste").to_owned());
            }
            return Task::none();
        };
        self.clipboard.clear();
        self.mark_selections();
        paste_new_file(
            dest,
            tr(PASTED_TEXT_NAME).to_owned(),
            text.into_bytes(),
            "Pasted the text as {name}",
        )
    }
}

/// The system clipboard held a picture and no files: it goes into a new file in `dest`.
pub(crate) fn paste_image_into(dest: PathBuf, data: zelazo::app::ClipboardData) -> Task<Msg> {
    let name = format!("{}.{}", tr(PASTED_IMAGE_STEM), image_extension(&data.mime));
    paste_new_file(dest, name, data.bytes, "Pasted the image as {name}")
}

/// Writes `bytes` as a new file `name` in `dest` (`name (1)` on a clash), undoable; `note` names it.
fn paste_new_file(dest: PathBuf, name: String, bytes: Vec<u8>, note: &'static str) -> Task<Msg> {
    if crate::mock::outside_sandbox(&dest) {
        return Task::none();
    }
    Task::run(move || {
        if let Err(e) = crate::mock_chaos::gate("file operation") {
            return Msg::Finished(Err(e));
        }
        match write_new(&dest, &name, &bytes) {
            Ok(path) => {
                let name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                Msg::Done {
                    note: trf(note, &[("name", &name)]),
                    op: Some(UndoOp::Create { path }),
                }
            }
            Err(e) => Msg::Finished(Err(e)),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_paste_does_not_overwrite_the_first() {
        let dir = crate::tests::test_root().join(format!("mykrut-pasted-twice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = write_new(&dir, PASTED_TEXT_NAME, b"one").unwrap();
        let second = write_new(&dir, PASTED_TEXT_NAME, b"two").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "two");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_picture_type_gives_its_extension_and_an_unknown_one_png() {
        assert_eq!(image_extension("image/jpeg"), "jpg");
        assert_eq!(image_extension("image/x-unknown"), "png");
    }
}
