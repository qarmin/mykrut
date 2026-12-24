//! Where the folder of a disk or server opens that takes a while to mount: in the tab it was asked for in, if that tab
//! still shows what it showed then. A tab the user went on with is left alone.

use std::path::PathBuf;

use zelazo::app::Task;

use crate::{
    i18n::trf,
    model::{FileManager, Msg},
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

    /// Opens `folder`, or only says that `name` is there now.
    pub(crate) fn open_in(&mut self, target: &OpenIn, folder: PathBuf, name: &str) -> Task<Msg> {
        let tab = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == target.tab && tab.place() == target.showing);
        if let Some(tab) = tab {
            return tab.navigate(folder, true);
        }
        self.status_note = Some(trf("Mounted {device}", &[("device", name)]));
        Task::none()
    }
}
