//! What the menu bar and the keyboard can ask for, and the names of it in `shortcuts.toml`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    NewWindow,
    NewTab,
    NewFolder,
    NewFile,
    ConnectServer,
    Properties,
    CloseTab,
    ReopenTab,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    PasteLinks,
    CopyTo,
    MoveTo,
    MakeLink,
    Duplicate,
    CopyPath,
    SelectAll,
    SelectMatching,
    InvertSelection,
    Rename,
    Trash,
    Settings,
    Refresh,
    ShowHidden,
    ListView,
    GridView,
    CompactView,
    ToggleSplit,
    DetailsPane,
    Sidebar,
    Quit,
    FolderTree,
    Preview,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Back,
    Forward,
    Up,
    Home,
    Location,
    Search,
    Recent,
    Starred,
    Network,
    Transfers,
    AddBookmark,
    KeyboardShortcuts,
    About,
    /// The bookmark at this index of the bookmark store.
    Bookmark(usize),
}

/// The names commands have in `shortcuts.toml`.
pub(crate) const IDS: &[(Command, &str)] = &[
    (Command::NewWindow, "new-window"),
    (Command::NewTab, "new-tab"),
    (Command::NewFolder, "new-folder"),
    (Command::NewFile, "new-file"),
    (Command::ConnectServer, "connect-server"),
    (Command::Properties, "properties"),
    (Command::CloseTab, "close-tab"),
    (Command::ReopenTab, "reopen-tab"),
    (Command::Undo, "undo"),
    (Command::Redo, "redo"),
    (Command::Cut, "cut"),
    (Command::Copy, "copy"),
    (Command::Paste, "paste"),
    (Command::PasteLinks, "paste-links"),
    (Command::CopyTo, "copy-to"),
    (Command::MoveTo, "move-to"),
    (Command::MakeLink, "make-link"),
    (Command::Duplicate, "duplicate"),
    (Command::CopyPath, "copy-path"),
    (Command::SelectAll, "select-all"),
    (Command::SelectMatching, "select-matching"),
    (Command::InvertSelection, "invert-selection"),
    (Command::Rename, "rename"),
    (Command::Trash, "trash"),
    (Command::Settings, "preferences"),
    (Command::Refresh, "refresh"),
    (Command::ShowHidden, "show-hidden"),
    (Command::ListView, "list-view"),
    (Command::GridView, "grid-view"),
    (Command::CompactView, "compact-view"),
    (Command::ToggleSplit, "split-view"),
    (Command::DetailsPane, "details-pane"),
    (Command::Sidebar, "sidebar"),
    (Command::Quit, "quit"),
    (Command::FolderTree, "folder-tree"),
    (Command::Preview, "preview"),
    (Command::ZoomIn, "zoom-in"),
    (Command::ZoomOut, "zoom-out"),
    (Command::ZoomReset, "zoom-reset"),
    (Command::Back, "back"),
    (Command::Forward, "forward"),
    (Command::Up, "up"),
    (Command::Home, "home"),
    (Command::Location, "location"),
    (Command::Search, "search"),
    (Command::Recent, "recent"),
    (Command::Starred, "starred"),
    (Command::Network, "network"),
    (Command::Transfers, "transfers"),
    (Command::AddBookmark, "add-bookmark"),
    (Command::KeyboardShortcuts, "keyboard-shortcuts"),
    (Command::About, "about"),
];

impl Command {
    /// The commands `shortcuts.toml` can bind, in menu order.
    pub fn bindable() -> impl Iterator<Item = Self> {
        IDS.iter().map(|(command, _)| *command)
    }

    pub fn id(self) -> Option<&'static str> {
        IDS.iter().find(|(command, _)| *command == self).map(|(_, id)| *id)
    }

    pub fn from_id(id: &str) -> Option<Self> {
        IDS.iter()
            .find(|(_, name)| *name == id.trim())
            .map(|(command, _)| *command)
    }
}
