//! Text on the clipboard pasted into a folder becomes a file, as in Nautilus and cosmic-files.

use std::{
    io::Write as _,
    path::{Path, PathBuf},
};

use zelazo::app::Task;

use crate::{
    i18n::{tr, trf},
    model::{FileManager, Msg},
    undo::UndoOp,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardKind {
    Files,
    Text,
}

/// The name of the new file before `(1)` and the like are added on a clash.
const PASTED_TEXT_NAME: &str = "Pasted text.txt";

fn write_new(dest: &Path, text: &str) -> Result<PathBuf, String> {
    let path = mykrut_core::unique_destination(dest, tr(PASTED_TEXT_NAME));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// What the system clipboard held when a menu last opened: Paste is offered for files and text copied elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemClipboard {
    pub files: bool,
    pub text: bool,
}

impl FileManager {
    /// Paste has something to paste: files copied in mykrut, or files or text the system clipboard held when the
    /// menu opened.
    pub(crate) fn can_paste(&self) -> bool {
        self.clipboard.is_some() || self.system_clipboard.files || self.system_clipboard.text
    }

    /// Asks the system clipboard what it holds, for the enabled state of Paste in a menu that is opening.
    pub(crate) fn probe_clipboard(&mut self) -> Task<Msg> {
        self.system_clipboard = SystemClipboard::default();
        if crate::mock::is_mock() {
            return Task::none();
        }
        Task::batch([
            Task::read_clipboard_files(|c| Msg::ClipboardProbed(ClipboardKind::Files, !c.files.is_empty())),
            Task::read_clipboard(|t| Msg::ClipboardProbed(ClipboardKind::Text, t.is_some_and(|t| !t.is_empty()))),
        ])
    }

    pub(crate) fn clipboard_probed(&mut self, kind: ClipboardKind, held: bool) {
        match kind {
            ClipboardKind::Files => self.system_clipboard.files = held,
            ClipboardKind::Text => self.system_clipboard.text = held,
        }
    }

    /// The system clipboard held no files: its text, if any, goes into a new file in `dest`.
    pub(crate) fn paste_text_into(&mut self, dest: PathBuf, text: Option<String>) -> Task<Msg> {
        let Some(text) = text.filter(|t| !t.is_empty()) else {
            self.status_note = Some(tr("Nothing to paste").to_owned());
            return Task::none();
        };
        if crate::mock::outside_sandbox(&dest) {
            return Task::none();
        }
        Task::run(move || {
            if let Err(e) = crate::mock_chaos::gate("file operation") {
                return Msg::Finished(Err(e));
            }
            match write_new(&dest, &text) {
                Ok(path) => {
                    let name = path
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    Msg::Done {
                        note: trf("Pasted the text as {name}", &[("name", &name)]),
                        op: Some(UndoOp::Create { path }),
                    }
                }
                Err(e) => Msg::Finished(Err(e)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_paste_does_not_overwrite_the_first() {
        let dir = crate::tests::test_root().join(format!("mykrut-pasted-twice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = write_new(&dir, "one").unwrap();
        let second = write_new(&dir, "two").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "two");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
