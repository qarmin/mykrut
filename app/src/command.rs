//! What the menu bar and the keyboard can ask for, and the names of it in `shortcuts.toml`.

use zelazo::app::{Key, KeyChord, Modifiers};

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

    /// The keys the command has without the user's shortcuts, as the menus show them.
    pub const fn built_in_keys(self) -> Option<&'static str> {
        Some(match self {
            Self::NewWindow => "Ctrl+N",
            Self::NewTab => "Ctrl+T",
            Self::NewFolder => "Ctrl+Shift+N",
            Self::Properties => "Ctrl+I",
            Self::CloseTab => "Ctrl+W",
            Self::ReopenTab => "Ctrl+Shift+T",
            Self::Quit => "Ctrl+Q",
            Self::Undo => "Ctrl+Z",
            Self::Redo => "Ctrl+Y",
            Self::Cut => "Ctrl+X",
            Self::Copy => "Ctrl+C",
            Self::Paste => "Ctrl+V",
            Self::MakeLink => "Ctrl+M",
            Self::CopyPath => "Ctrl+Shift+C",
            Self::SelectAll => "Ctrl+A",
            Self::SelectMatching => "Ctrl+S",
            Self::InvertSelection => "Ctrl+Shift+I",
            Self::Rename => "F2",
            Self::Trash => "Del",
            Self::Settings => "Ctrl+,",
            Self::Refresh => "F5",
            Self::ShowHidden => "Ctrl+H",
            Self::ListView => "Ctrl+2",
            Self::GridView => "Ctrl+1",
            Self::CompactView => "Ctrl+3",
            Self::ToggleSplit => "F3",
            Self::DetailsPane => "F11",
            Self::Sidebar => "F9",
            Self::Preview => "Space",
            Self::ZoomIn => "Ctrl++",
            Self::ZoomOut => "Ctrl+-",
            Self::ZoomReset => "Ctrl+0",
            Self::Back => "Alt+Left",
            Self::Forward => "Alt+Right",
            Self::Up => "Alt+Up",
            Self::Home => "Alt+Home",
            Self::Location => "Ctrl+L",
            Self::Search => "Ctrl+F",
            Self::AddBookmark => "Ctrl+D",
            Self::KeyboardShortcuts => "F1",
            _ => return None,
        })
    }
}

/// Built-in keys of `nav.rs` that no menu bar command shows, and what they do.
const OTHER_KEYS: &[(&str, &str)] = &[
    ("F6", "Other pane"),
    ("Shift+F5", "Copy to the other pane"),
    ("Shift+F6", "Move to the other pane"),
    ("Shift+Del", "Delete permanently"),
    ("F10", "Menu bar"),
    ("Shift+F10", "Context menu"),
    ("Ctrl+Tab", "Next tab"),
    ("Ctrl+Shift+Tab", "Previous tab"),
    ("Ctrl+PageDown", "Next tab"),
    ("Ctrl+PageUp", "Previous tab"),
    ("Ctrl+Shift+PageDown", "Move the tab right"),
    ("Ctrl+Shift+PageUp", "Move the tab left"),
    ("Ctrl+Enter", "Open in new tab"),
    ("Shift+Enter", "Open in new window"),
    ("Alt+Enter", "Properties"),
    ("Ctrl+G", "List or icons"),
    ("Ctrl+R", "Refresh"),
    ("Ctrl+Shift+Z", "Redo"),
    ("Ctrl+Space", "Select or unselect"),
    ("Ctrl+Up", "Move without selecting"),
    ("Ctrl+Down", "Move without selecting"),
];

/// What `chord` does without being the key of a command.
pub fn other_use(chord: KeyChord) -> Option<&'static str> {
    if let Key::Char('1'..='9') = chord.key
        && chord.modifiers
            == (Modifiers {
                alt: true,
                ..Modifiers::NONE
            })
    {
        return Some("Go to a tab");
    }
    let known = OTHER_KEYS.iter().find(|(keys, _)| keys.parse() == Ok(chord));
    known.map(|(_, what)| *what)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_key_can_be_read_and_has_one_use() {
        let commands = Command::bindable().filter_map(Command::built_in_keys);
        let mut chords: Vec<KeyChord> = commands
            .chain(OTHER_KEYS.iter().map(|(keys, _)| *keys))
            .map(|keys| keys.parse().unwrap_or_else(|e| panic!("{keys}: {e:?}")))
            .collect();
        let all = chords.len();
        chords.sort_by_key(ToString::to_string);
        chords.dedup();
        assert_eq!(chords.len(), all);
    }
}
