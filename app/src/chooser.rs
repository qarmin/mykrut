//! `--choose file|files|folder`: mykrut as a file chooser for scripts and portal backends that run a program to pick
//! files (xdg-desktop-portal-termfilechooser and the like). A bar above the status bar says what to choose; Open (or
//! opening a file) prints the chosen paths on stdout, one per line, and quits; Cancel or closing the window prints
//! nothing and exits with an error.

use std::{
    path::{Path, PathBuf},
    str::FromStr,
    sync::{Arc, Mutex},
};

use zelazo::{
    app::{Element, Space, Task, ViewCx},
    widgets::{button, muted, row},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    tab::count_items,
    view::fill,
};

pub const CHOOSER_ACCEPT: &str = "chooser-accept";
pub const CHOOSER_CANCEL: &str = "chooser-cancel";
pub const CHOOSER_PICKED: &str = "chooser-picked";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChooseMode {
    File,
    Files,
    Folder,
}

impl FromStr for ChooseMode {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        match text {
            "file" => Ok(Self::File),
            "files" => Ok(Self::Files),
            "folder" => Ok(Self::Folder),
            _ => Err(()),
        }
    }
}

/// What the command line reads after the window closed: the chosen paths, `None` when nothing was chosen.
pub type Chosen = Arc<Mutex<Option<Vec<PathBuf>>>>;

#[derive(Debug)]
pub struct Chooser {
    pub mode: ChooseMode,
    pub chosen: Chosen,
}

impl Chooser {
    pub fn new(mode: ChooseMode) -> Self {
        Self {
            mode,
            chosen: Arc::default(),
        }
    }
}

impl FileManager {
    /// The paths Open would hand over now: the selected files (exactly one in `File` mode), or in `Folder` mode the
    /// one selected folder, else the folder shown. Empty when the selection does not fit the mode.
    pub(crate) fn chooser_pick(&self) -> Vec<PathBuf> {
        let Some(chooser) = &self.chooser else {
            return Vec::new();
        };
        let tab = self.tab();
        let selected = tab.selected_entries();
        if chooser.mode == ChooseMode::Folder {
            return match selected.as_slice() {
                [only] if only.is_dir() => vec![only.path.clone()],
                [] => vec![tab.current.clone()],
                _ => Vec::new(),
            };
        }
        if selected.iter().any(|e| e.is_dir()) || (chooser.mode == ChooseMode::File && selected.len() != 1) {
            return Vec::new();
        }
        selected.iter().map(|e| e.path.clone()).collect()
    }

    /// Opening files while choosing: in a file chooser they are the choice, in a folder chooser nothing happens.
    /// `None` when the window is no chooser.
    pub(crate) fn chooser_opened(&self, files: &[PathBuf]) -> Option<Task<Msg>> {
        let mode = self.chooser.as_ref()?.mode;
        Some(match (mode, files) {
            (ChooseMode::Folder, _) | (_, []) => Task::none(),
            (ChooseMode::File, [first, ..]) => self.choose(vec![first.clone()]),
            (ChooseMode::Files, _) => self.choose(files.to_vec()),
        })
    }

    fn choose(&self, paths: Vec<PathBuf>) -> Task<Msg> {
        if let Some(chooser) = &self.chooser
            && let Ok(mut chosen) = chooser.chosen.lock()
        {
            *chosen = Some(paths);
        }
        Task::quit()
    }

    pub(crate) fn apply_chooser(&self, msg: &Msg) -> Task<Msg> {
        match msg {
            Msg::ChooserAccept => {
                let picked = self.chooser_pick();
                if picked.is_empty() {
                    return Task::none();
                }
                self.choose(picked)
            }
            Msg::ChooserCancel => Task::quit(),
            _ => Task::none(),
        }
    }

    /// The bar that says what to choose and what is picked, with Cancel and Open.
    pub(crate) fn chooser_bar(&self, cx: &ViewCx) -> Option<Element<Msg>> {
        let chooser = self.chooser.as_ref()?;
        let (what, ok) = match chooser.mode {
            ChooseMode::File => (tr("Choose a file"), tr("Open")),
            ChooseMode::Files => (tr("Choose files"), tr("Open")),
            ChooseMode::Folder => (tr("Choose a folder"), tr("Select")),
        };
        let picked = self.chooser_pick();
        let names = match picked.as_slice() {
            [] => String::new(),
            [one] => display_name(one),
            many => count_items(many.len()),
        };
        let accept = button(cx, CHOOSER_ACCEPT, ok.to_owned())
            .primary()
            .disabled(picked.is_empty());
        let accept = if picked.is_empty() {
            accept.build()
        } else {
            accept.on_press(Msg::ChooserAccept)
        };
        Some(row(
            cx,
            "chooser-bar",
            Space::Md,
            [
                Element::text("chooser-title", what.to_owned()),
                fill(muted(CHOOSER_PICKED, names).ellipsis()),
                button(cx, CHOOSER_CANCEL, tr("Cancel"))
                    .ghost()
                    .on_press(Msg::ChooserCancel),
                accept,
            ],
        ))
    }
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// The chosen paths for stdout, one per line; `None` when nothing was chosen.
pub fn chosen_lines(chosen: &Chosen) -> Option<String> {
    let paths = chosen.lock().ok()?.clone()?;
    Some(
        paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_parse_from_the_command_line() {
        assert_eq!("file".parse(), Ok(ChooseMode::File));
        assert_eq!("files".parse(), Ok(ChooseMode::Files));
        assert_eq!("folder".parse(), Ok(ChooseMode::Folder));
        assert_eq!("dir".parse::<ChooseMode>(), Err(()));
    }

    #[test]
    fn nothing_chosen_prints_nothing() {
        let chosen = Chosen::default();
        assert_eq!(chosen_lines(&chosen), None);
        *chosen.lock().unwrap() = Some(vec![PathBuf::from("/a"), PathBuf::from("/b c")]);
        assert_eq!(chosen_lines(&chosen).as_deref(), Some("/a\n/b c"));
    }
}
