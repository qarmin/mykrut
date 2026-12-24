//! States the screens of the registry set directly (`Msg::Preview`), never saved to the settings.

use mykrut_core::Op;

use crate::{
    archive_jobs::{ArchiveJob, ArchiveWork},
    model::{Dialog, FileManager},
    network::NetworkState,
    transfer::{ProgressView, Transfer},
};

/// States that normally last a moment or need a failing service; set directly so a screenshot can show them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    Loading,
    Error(crate::errors::ListingFailure),
    Transfers(Vec<ProgressView>),
    /// An archive on its way: what is done with it, its name and the finished percentage.
    Archive(ArchiveWork, String, u8),
    Network(NetworkState),
    /// Finished transfers as if they had run.
    History(Vec<crate::transfer::Finished>),
    /// The icon style without saving it, so the screens rendered after this one keep the saved style.
    IconStyle(crate::icons::IconStyle),
    /// The language without saving it, for the same reason.
    Language(crate::i18n::Language),
    /// The folder tree in the sidebar over these roots, without saving the mode.
    SidebarTree(Vec<(String, std::path::PathBuf)>),
    /// The sidebar shown or hidden without saving it.
    Sidebar(bool),
    /// Scripts from this folder instead of the user's.
    ScriptsDir(std::path::PathBuf),
    /// A finished rename of this file, offered for undo in the status bar.
    UndoOffer(std::path::PathBuf),
    /// The server with this address has not answered yet.
    Connecting(String),
    /// A permanent delete that removed this many entries so far, with no worker.
    Deleting(u64),
    /// The window as a file chooser in this mode.
    Chooser(crate::chooser::ChooseMode),
}

/// Bytes per second the progress screen shows, so its speed and time left are visible.
const PREVIEW_SPEED: f64 = 3_000_000.0;

impl FileManager {
    pub(crate) fn preview(&mut self, preview: Preview) {
        match preview {
            Preview::Loading => {
                let tab = self.tab_mut();
                tab.listing_token += 1;
                tab.clear_listing();
                tab.loading = true;
            }
            Preview::Error(text) => {
                let tab = self.tab_mut();
                tab.clear_listing();
                tab.error = Some(text);
            }
            Preview::History(done) => self.transfer_history = done.into(),
            Preview::IconStyle(style) => {
                self.icon_style = style;
                crate::icons::set_style(style);
            }
            Preview::Language(lang) => {
                crate::i18n::set_language(lang);
                self.places = crate::places::standard_places();
            }
            Preview::SidebarTree(roots) => {
                self.side_tree.set_roots(roots);
                self.side_tree.mode = crate::side_tree::SidebarMode::Tree;
            }
            Preview::ScriptsDir(dir) => self.scripts_dir = Some(dir),
            Preview::Sidebar(shown) => self.show_sidebar = shown,
            Preview::UndoOffer(to) => {
                let from = to.with_file_name("old name.txt");
                self.undo_stack.push(crate::undo_op::UndoOp::Rename { from, to });
                self.undo_offer = true;
            }
            Preview::Network(state) => self.dialog = Some(Dialog::Network(state)),
            Preview::Connecting(uri) => {
                self.wait_for_server(&uri);
            }
            Preview::Deleting(removed) => self.deleting = vec![crate::deleting::Deleting::preview(removed)],
            Preview::Chooser(mode) => self.chooser = Some(crate::chooser::Chooser::new(mode)),
            Preview::Archive(work, label, done) => {
                self.archive_jobs = vec![ArchiveJob::preview(work, label, done)];
            }
            Preview::Transfers(running) => {
                let preview = |(id, progress)| {
                    let mut transfer = Transfer::preview(Op::Copy, progress);
                    transfer.id = id;
                    transfer.meter = mykrut_core::RateMeter::with_speed(PREVIEW_SPEED);
                    transfer.label = format!("{} items to Backup", transfer.progress.files_total);
                    transfer
                };
                self.transfers = (0..).zip(running).map(preview).collect();
            }
        }
    }
}
