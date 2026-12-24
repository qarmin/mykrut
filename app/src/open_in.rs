//! Where the folder of a disk or server opens that takes a while to mount: in the tab it was asked for in, if that tab
//! still shows what it showed then. A tab the user went on with is left alone.

use std::path::{Component, Path, PathBuf};

use zelazo::app::Task;

use crate::{
    i18n::trf,
    model::{FileManager, Msg},
    tab::Tab,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenIn {
    tab: u64,
    showing: PathBuf,
}

/// What is at a typed path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Folder,
    Item,
    Nothing,
}

impl Found {
    pub fn at(path: &Path) -> Self {
        if path.is_dir() {
            Self::Folder
        } else if path.symlink_metadata().is_ok() {
            Self::Item
        } else {
            Self::Nothing
        }
    }
}

/// `path` without `.`, `..` and doubled slashes, as the path bar and everything kept by folder need it. Above a link is
/// the folder the link is in, as in a shell.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            part => plain.push(part),
        }
    }
    plain
}

impl FileManager {
    /// The folder or file a text of the location field stands for, also as a `file://` address or relative to the
    /// folder shown.
    pub(crate) fn typed_path(&self, text: &str) -> PathBuf {
        let text = self.path_to_open(text);
        let text = text.trim();
        let path = zelazo::app::path_of_uri(text).unwrap_or_else(|| PathBuf::from(text));
        plain(&self.tab().current.join(path))
    }

    pub(crate) fn this_tab(&self) -> OpenIn {
        OpenIn {
            tab: self.tab().id,
            showing: self.tab().place(),
        }
    }

    fn tab_waiting_as(&mut self, target: &OpenIn) -> Option<&mut Tab> {
        self.tabs
            .iter_mut()
            .find(|tab| tab.id == target.tab && tab.place() == target.showing)
    }

    /// Opens a typed folder, or the folder of a typed file with the file selected.
    pub(crate) fn path_checked(&mut self, path: PathBuf, found: Found, target: &OpenIn) -> Task<Msg> {
        let Some(tab) = self.tab_waiting_as(target) else {
            return Task::none();
        };
        match (found, path.parent()) {
            (Found::Folder, _) => return tab.navigate(path, true),
            (Found::Item, Some(parent)) => {
                let task = tab.navigate(parent.to_path_buf(), true);
                tab.locate = vec![path];
                return task;
            }
            _ => {}
        }
        self.error = Some(trf(
            "There is nothing at {path}",
            &[("path", &path.display().to_string())],
        ));
        Task::none()
    }

    /// Opens `folder`, or only says that `name` is there now.
    pub(crate) fn open_in(&mut self, target: &OpenIn, folder: PathBuf, name: &str) -> Task<Msg> {
        if let Some(tab) = self.tab_waiting_as(target) {
            return tab.navigate(folder, true);
        }
        self.status_note = Some(trf("Mounted {device}", &[("device", name)]));
        Task::none()
    }
}
