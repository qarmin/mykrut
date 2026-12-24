//! Taking files out of the recently used list (Nautilus: "Remove from Recent", "Clear Recent History"); the files
//! themselves stay.

use std::path::PathBuf;

use zelazo::app::Task;

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecentMsg {
    ForgetSelected,
    /// Asks before `Clear`: the list belongs to the whole desktop.
    AskClear,
    Clear,
    /// The list was rewritten without these files (`None`: without any local file).
    Forgotten(Result<Option<Vec<PathBuf>>, String>),
}

impl FileManager {
    pub(crate) fn in_recent(&self) -> bool {
        self.collection() == Some(crate::search::Collection::Recent)
    }

    pub(crate) fn apply_recent(&mut self, msg: RecentMsg) -> Task<Msg> {
        self.menu = None;
        let forget = match msg {
            RecentMsg::ForgetSelected => Some(self.tab().selected_paths()),
            RecentMsg::AskClear => {
                self.start_dialog(crate::model::Dialog::ConfirmClearRecent, String::new());
                return Task::none();
            }
            RecentMsg::Clear => None,
            RecentMsg::Forgotten(done) => {
                self.recent_forgotten(done);
                return Task::none();
            }
        };
        if !self.in_recent() || forget.as_ref().is_some_and(Vec::is_empty) {
            return Task::none();
        }
        Task::run(move || {
            let Some(list) = mykrut_core::recent::list_path() else {
                return Msg::Recent(RecentMsg::Forgotten(Ok(forget)));
            };
            let result = match &forget {
                Some(paths) => mykrut_core::recent::forget(&list, |p| paths.iter().any(|f| f == p)),
                None => mykrut_core::recent::forget(&list, |_| true),
            };
            Msg::Recent(RecentMsg::Forgotten(result.map(|_| forget).map_err(|e| e.to_string())))
        })
    }

    fn recent_forgotten(&mut self, done: Result<Option<Vec<PathBuf>>, String>) {
        let forgotten = match done {
            Ok(forgotten) => forgotten,
            Err(e) => {
                self.status_note = Some(crate::i18n::trf(
                    "Could not change the recent files: {error}",
                    &[("error", &e)],
                ));
                return;
            }
        };
        if !self.in_recent() {
            return;
        }
        let shown = self.shown();
        let tab = self.tab_mut();
        match &forgotten {
            Some(paths) => tab.all.retain(|e| !paths.contains(&e.path)),
            None => tab.all.clear(),
        }
        tab.selected.clear();
        tab.rebuild(&shown);
        self.status_note = Some(match forgotten.map(|p| p.len()) {
            Some(n) => crate::i18n::trn(
                n as u64,
                "Removed {n} file from the recent files",
                "Removed {n} files from the recent files",
                &[],
            ),
            None => tr("Cleared the recent files").to_owned(),
        });
    }
}
