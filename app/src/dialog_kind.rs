//! What is open over the files: the dialog, and the context menu with what its entries need.

use std::path::PathBuf;

use crate::menu::Action;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    NewFolder,
    /// A new folder that takes these items.
    NewFolderWith(Vec<PathBuf>),
    NewFile,
    /// A new document as a copy of this template.
    NewFromTemplate(PathBuf),
    SelectPattern,
    ConfirmEmptyTrash,
    ConfirmClearRecent,
    /// Closing the window would stop what is running.
    ConfirmLeave,
    ConfirmOpen {
        files: Vec<PathBuf>,
        folders: Vec<PathBuf>,
    },
    /// Opening an executable script asks whether to run it.
    RunScript(PathBuf),
    ServerLogin(Box<crate::server_login::ServerLogin>),
    ServerQuestion(Box<crate::server_login::ServerQuestion>),
    Rename(PathBuf),
    ConfirmDelete(Vec<PathBuf>),
    /// These did not go to the trash because of `why`; asks whether to delete them for good.
    TrashFailed {
        paths: Vec<PathBuf>,
        why: String,
    },
    BulkRename(Vec<PathBuf>),
    Compress(Vec<PathBuf>),
    ExtractPassword {
        archives: Vec<PathBuf>,
        retry: bool,
        into: Option<PathBuf>,
    },
    ConnectServer,
    EditServer(String),
    MissingBookmark(PathBuf),
    RenameBookmark(PathBuf),
    /// `device` as it was listed when it was asked for.
    UnlockDevice {
        device: Box<crate::devices::Device>,
        open_in: crate::open_in::OpenIn,
        retry: bool,
    },
    Network(crate::network::NetworkState),
    TransferHistory,
    About,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuState {
    pub at: (f32, f32),
    pub actions: Vec<Action>,
    pub default_app: Option<String>,
    /// The sidebar entry the menu was opened on; its entries act on it instead of the selection.
    pub side: Option<crate::side_menu::SideEntry>,
    /// The folder of the sidebar tree row a menu was opened on; its entries act on it instead of the selection.
    pub folder: Option<PathBuf>,
    /// Every selected item is an archive; worked out when the menu opens, which needs the entries (MIME types).
    pub all_archives: bool,
    /// Actions defined by `.nemo_action` files that apply to the selection, with their labels, by index.
    pub user_actions: Vec<crate::user_actions_ui::Offered>,
    /// Templates offered by the `NewFromTemplate` entries, by index.
    pub templates: Vec<PathBuf>,
    /// Scripts offered by the `RunScript` entries, by index.
    pub scripts: crate::script_menu::ScriptTree,
    /// Applications offered by the `OpenWithApp` entries, by index.
    pub apps: Vec<crate::default_app::DesktopApp>,
    /// The entries [`Group::Copying`] and [`Group::Marking`] hold, those that apply to the selection.
    pub copying: Vec<Action>,
    pub marking: Vec<Action>,
    /// The open submenus, as `MenuInput::Open` gave them.
    pub open: Vec<usize>,
    /// The items of an Alt drop the menu asks about.
    pub dropped: Option<crate::drop_op::Dropped>,
    /// Opened from the keyboard: drawn under that item of the active pane instead of at `at`.
    pub key: Option<crate::key_menu::KeyMenu>,
    /// The names of the folders offered by the `History` entries, the nearest first.
    pub history: Vec<String>,
}
