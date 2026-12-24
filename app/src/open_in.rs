//! Where the folder of a disk or server opens that takes a while to mount: in the tab it was asked for in, if that tab
//! still shows what it showed then. A tab the user went on with is left alone.

use std::path::PathBuf;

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

impl FileManager {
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

    pub(crate) fn path_checked(&mut self, path: PathBuf, is_dir: bool, target: &OpenIn) -> Task<Msg> {
        let Some(tab) = self.tab_waiting_as(target) else {
            return Task::none();
        };
        if is_dir {
            return tab.navigate(path, true);
        }
        self.error = Some(trf("Not a folder: {path}", &[("path", &path.display().to_string())]));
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
