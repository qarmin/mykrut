//! `--choose file|files|folder`: mykrut as a file chooser for scripts and portal backends that run a program to pick
//! files (xdg-desktop-portal-termfilechooser and the like). A bar above the status bar says what to choose; Open (or
//! opening a file) prints the chosen paths on stdout, one per line, and quits; Cancel or closing the window prints
//! nothing and exits with an error. The save mode lives in `chooser_save.rs`.

use std::{
    path::{Path, PathBuf},
    str::FromStr,
    sync::{Arc, Mutex},
};

use zelazo::{
    app::{Element, Space, Task, ViewCx},
    widgets::{button, column, muted, row},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    tab_status::count_items,
    view::fill,
};

pub const CHOOSER_ACCEPT: &str = "chooser-accept";
pub const CHOOSER_CANCEL: &str = "chooser-cancel";
pub const CHOOSER_PICKED: &str = "chooser-picked";
pub const CHOOSER_FILTER: &str = "chooser-filter";
pub const CHOOSER_NEW_FOLDER: &str = "chooser-new-folder";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChooseMode {
    File,
    Files,
    Folder,
    /// A name for a file to write, in the folder shown.
    Save,
}

impl FromStr for ChooseMode {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        match text {
            "file" => Ok(Self::File),
            "files" => Ok(Self::Files),
            "folder" => Ok(Self::Folder),
            "save" => Ok(Self::Save),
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
    /// The name typed in save mode.
    pub name: String,
    /// A path of a file already there that the next Save replaces, set by the first Save.
    pub replace: Option<PathBuf>,
    /// Only files matching it are listed (`--choose-filter`), with the pattern as typed for the bar.
    pub filter: Option<Arc<mykrut_core::NamePattern>>,
    pub filter_text: String,
}

impl Chooser {
    /// Lists only the files matching `pattern` (globs separated by `;`); `false` when it holds no glob.
    pub fn set_filter(&mut self, pattern: &str) -> bool {
        self.filter = mykrut_core::NamePattern::parse(pattern).map(Arc::new);
        pattern.trim().clone_into(&mut self.filter_text);
        self.filter.is_some()
    }

    pub fn new(mode: ChooseMode) -> Self {
        Self {
            mode,
            chosen: Arc::default(),
            name: String::new(),
            replace: None,
            filter: None,
            filter_text: String::new(),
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
        if chooser.mode == ChooseMode::Save {
            return Vec::new();
        }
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

    /// Opening files while choosing: in a file chooser they are the choice, in a folder chooser nothing happens, in
    /// a save chooser the first one lends its name. `None` when the window is no chooser.
    pub(crate) fn chooser_opened(&mut self, files: &[PathBuf]) -> Option<Task<Msg>> {
        let mode = self.chooser.as_ref()?.mode;
        Some(match (mode, files) {
            (ChooseMode::Folder, _) | (_, []) => Task::none(),
            (ChooseMode::Save, [first, ..]) => {
                self.save_take_name(first);
                Task::none()
            }
            (ChooseMode::File, [first, ..]) => self.choose(vec![first.clone()]),
            (ChooseMode::Files, _) => self.choose(files.to_vec()),
        })
    }

    /// Enter on several selected items while choosing: what Open would take, so a selection with folders in it
    /// waits; a save chooser takes the first file's name. `None` when the window is no chooser.
    pub(crate) fn chooser_opened_many(&mut self, files: &[PathBuf]) -> Option<Task<Msg>> {
        let mode = self.chooser.as_ref()?.mode;
        Some(match mode {
            ChooseMode::Save => self.chooser_opened(files).unwrap_or_else(Task::none),
            ChooseMode::Folder => Task::none(),
            ChooseMode::File | ChooseMode::Files => match self.chooser_pick().as_slice() {
                [] => Task::none(),
                picked => self.choose(picked.to_vec()),
            },
        })
    }

    pub(crate) fn choose(&self, paths: Vec<PathBuf>) -> Task<Msg> {
        if let Some(chooser) = &self.chooser
            && let Ok(mut chosen) = chooser.chosen.lock()
        {
            *chosen = Some(paths);
        }
        Task::quit()
    }

    pub(crate) fn apply_chooser(&mut self, msg: &Msg) -> Task<Msg> {
        match msg {
            Msg::ChooserAccept if self.chooser.as_ref().is_some_and(|c| c.mode == ChooseMode::Save) => {
                self.save_accept()
            }
            Msg::ChooserName(text) => {
                self.save_name_edited(text);
                Task::none()
            }
            Msg::ChooserFocus => Task::focus(crate::chooser_save::CHOOSER_NAME),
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
            ChooseMode::Save => (tr("Save as"), tr("Save")),
        };
        let (middle, note, ready) = if chooser.mode == ChooseMode::Save {
            let (field, note) = self.save_fields(cx);
            (field, note, self.save_ready())
        } else {
            let picked = self.chooser_pick();
            let names = match picked.as_slice() {
                [] => String::new(),
                [one] => display_name(one),
                many => count_items(many.len()),
            };
            (muted(CHOOSER_PICKED, names).ellipsis(), None, !picked.is_empty())
        };
        let accept = button(cx, CHOOSER_ACCEPT, ok.to_owned()).primary().disabled(!ready);
        let accept = if ready {
            accept.on_press(Msg::ChooserAccept)
        } else {
            accept.build()
        };
        let mut items = vec![Element::text("chooser-title", what.to_owned())];
        if chooser.filter.is_some() {
            items.push(muted(CHOOSER_FILTER, chooser.filter_text.clone()));
        }
        items.push(fill(middle));
        if matches!(chooser.mode, ChooseMode::Save | ChooseMode::Folder) {
            items.push(
                button(cx, CHOOSER_NEW_FOLDER, tr("New folder"))
                    .ghost()
                    .on_press(Msg::StartNewFolder),
            );
        }
        items.push(
            button(cx, CHOOSER_CANCEL, tr("Cancel"))
                .ghost()
                .on_press(Msg::ChooserCancel),
        );
        items.push(accept);
        let bar = row(cx, "chooser-bar", Space::Md, items);
        // over the bar, because beside it the name would have no room in a narrow window
        Some(match note {
            Some(note) => column(cx, "chooser-noted", Space::Xs, [note, bar]),
            None => bar,
        })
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
        assert_eq!("save".parse(), Ok(ChooseMode::Save));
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
