//! The menu bar (File, Edit, View, Go, Bookmarks, Help): every entry is a [`Command`] that sends the message its shortcut
//! sends, so the bar only shows what the keyboard already does.

use std::path::PathBuf;

use zelazo::{
    app::{Element, Task, ViewCx},
    widgets::{Menu, MenuBarInput, MenuItem, menu_bar},
};

use crate::{
    i18n::{tr, trf},
    menu_icons::{tinted, with_icon},
    model::{FileManager, Msg},
    side_tree::{SidebarMode, TreeMsg},
    tab::ViewMode,
};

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
const IDS: &[(Command, &str)] = &[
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

const BAR_KEY: &str = "menubar";
/// Pixels one Ctrl+plus step zooms by, as the keyboard does.
const ZOOM_STEP: i32 = 16;

const FILE: &[Command] = &[
    Command::NewWindow,
    Command::NewTab,
    Command::NewFolder,
    Command::NewFile,
    Command::ConnectServer,
    Command::Properties,
    Command::CloseTab,
    Command::ReopenTab,
    Command::Quit,
];
pub(crate) const EDIT: &[Command] = &[
    Command::Undo,
    Command::Redo,
    Command::Cut,
    Command::Copy,
    Command::Paste,
    Command::PasteLinks,
    Command::CopyTo,
    Command::MoveTo,
    Command::MakeLink,
    Command::Duplicate,
    Command::CopyPath,
    Command::SelectAll,
    Command::SelectMatching,
    Command::InvertSelection,
    Command::Rename,
    Command::Trash,
    Command::Settings,
];
const VIEW: &[Command] = &[
    Command::Refresh,
    Command::ShowHidden,
    Command::ListView,
    Command::GridView,
    Command::CompactView,
    Command::ToggleSplit,
    Command::DetailsPane,
    Command::Sidebar,
    Command::FolderTree,
    Command::Preview,
    Command::ZoomIn,
    Command::ZoomOut,
    Command::ZoomReset,
];
const GO: &[Command] = &[
    Command::Back,
    Command::Forward,
    Command::Up,
    Command::Home,
    Command::Location,
    Command::Search,
    Command::Recent,
    Command::Starred,
    Command::Network,
    Command::Transfers,
];
const HELP: &[Command] = &[Command::KeyboardShortcuts, Command::About];
const TITLES: [&str; 6] = ["File", "Edit", "View", "Go", "Bookmarks", "Help"];

impl Command {
    /// The commands `shortcuts.toml` can bind, in menu order.
    pub fn bindable() -> impl Iterator<Item = Self> {
        IDS.iter().map(|(command, _)| *command)
    }

    pub fn id(self) -> Option<&'static str> {
        IDS.iter().find(|(command, _)| *command == self).map(|(_, id)| *id)
    }

    /// The keys the command has without the user's shortcuts.
    pub(crate) fn built_in_keys(self, app: &FileManager) -> Option<String> {
        self.item_with(app, None).shortcut
    }

    pub fn from_id(id: &str) -> Option<Self> {
        IDS.iter()
            .find(|(_, name)| *name == id.trim())
            .map(|(command, _)| *command)
    }

    pub(crate) fn item(self, app: &FileManager) -> MenuItem {
        self.item_with(app, app.keymap.chord_for(self))
    }

    fn item_with(self, app: &FileManager, own: Option<String>) -> MenuItem {
        let step_label = |verb: &'static str, step: &'static str, op: Option<&crate::undo::UndoOp>| match op {
            Some(op) => trf(step, &[("step", tr(op.what()))]),
            None => tr(verb).to_owned(),
        };
        let undo_label = step_label("Undo", "Undo {step}", app.undo_stack.last());
        let redo_label = step_label("Redo", "Redo {step}", app.redo_stack.last());
        let (label, keys): (&str, &str) = match self {
            Self::NewWindow => (tr("New window"), ""),
            Self::NewTab => (tr("New tab"), "Ctrl+T"),
            Self::NewFolder => (tr("New folder"), "Ctrl+Shift+N"),
            Self::NewFile => (tr("New file"), "Ctrl+N"),
            Self::ConnectServer => (tr("Connect to server..."), ""),
            Self::Properties => (tr("Properties"), "Ctrl+I"),
            Self::CloseTab => (tr("Close tab"), "Ctrl+W"),
            Self::ReopenTab => (tr("Reopen closed tab"), "Ctrl+Shift+T"),
            Self::Quit => (tr("Quit"), "Ctrl+Q"),
            Self::Undo => (undo_label.as_str(), "Ctrl+Z"),
            Self::Redo => (redo_label.as_str(), "Ctrl+Y"),
            Self::Cut => (tr("Cut"), "Ctrl+X"),
            Self::Copy => (tr("Copy"), "Ctrl+C"),
            Self::Paste => (tr("Paste"), "Ctrl+V"),
            Self::PasteLinks => (tr("Paste as link"), ""),
            Self::CopyTo => (tr("Copy to..."), ""),
            Self::MoveTo => (tr("Move to..."), ""),
            Self::MakeLink => (tr("Make link"), "Ctrl+M"),
            Self::Duplicate => (tr("Duplicate"), ""),
            Self::CopyPath => (tr("Copy path"), "Ctrl+Shift+C"),
            Self::SelectAll => (tr("Select all"), "Ctrl+A"),
            Self::SelectMatching => (tr("Select items matching..."), "Ctrl+S"),
            Self::InvertSelection => (tr("Invert selection"), "Ctrl+Shift+I"),
            Self::Rename => (tr("Rename"), "F2"),
            Self::Trash => (tr("Move to trash"), "Del"),
            Self::Settings => (tr("Preferences"), "Ctrl+,"),
            Self::Refresh => (tr("Refresh"), "F5"),
            Self::ShowHidden => (
                if app.show_hidden {
                    tr("Hide hidden files")
                } else {
                    tr("Show hidden files")
                },
                "Ctrl+H",
            ),
            Self::ListView => (tr("List"), ""),
            Self::GridView => (tr("Icons"), ""),
            Self::CompactView => (tr("Compact"), ""),
            Self::ToggleSplit => (tr("Split view"), "F3"),
            Self::DetailsPane => (
                if app.show_details {
                    tr("Hide details pane")
                } else {
                    tr("Show details pane")
                },
                "F11",
            ),
            Self::Sidebar => (
                if app.show_sidebar {
                    tr("Hide sidebar")
                } else {
                    tr("Show sidebar")
                },
                "F9",
            ),
            Self::FolderTree => (
                if app.side_tree.mode == SidebarMode::Tree {
                    tr("Show places in sidebar")
                } else {
                    tr("Show folder tree in sidebar")
                },
                "",
            ),
            Self::Preview => (tr("Quick preview"), "Space"),
            Self::ZoomIn => (tr("Zoom in"), "Ctrl++"),
            Self::ZoomOut => (tr("Zoom out"), "Ctrl+-"),
            Self::ZoomReset => (tr("Normal size"), "Ctrl+0"),
            Self::Back => (tr("Back"), "Alt+Left"),
            Self::Forward => (tr("Forward"), "Alt+Right"),
            Self::Up => (tr("Open parent"), "Alt+Up"),
            Self::Home => (tr("Home"), "Alt+Home"),
            Self::Location => (tr("Location..."), "Ctrl+L"),
            Self::Search => (tr("Search"), "Ctrl+F"),
            Self::Recent => (tr("Recent files"), ""),
            Self::Starred => (tr("Starred files"), ""),
            Self::Network => (tr("Network"), ""),
            Self::Transfers => (tr("Finished transfers"), ""),
            Self::AddBookmark => (tr("Add bookmark"), "Ctrl+D"),
            Self::KeyboardShortcuts => (tr("Keyboard shortcuts"), "F1"),
            Self::About => (tr("About mykrut"), ""),
            Self::Bookmark(index) => {
                let name = app.bookmarks.entries.get(index).map_or("", |b| b.name.as_str());
                return MenuItem::new(name);
            }
        };
        let item = MenuItem::new(label);
        let item = match own {
            Some(own) => item.shortcut(own),
            None if keys.is_empty() => item,
            None => item.shortcut(keys),
        };
        let first_of_group = matches!(
            self,
            Self::Properties
                | Self::Cut
                | Self::SelectAll
                | Self::Rename
                | Self::Settings
                | Self::ListView
                | Self::Quit
        ) || matches!(self, Self::ZoomIn | Self::Location | Self::Recent | Self::Bookmark(0));
        let item = if first_of_group { item.divided() } else { item };
        item.disabled(match self {
            Self::Rename => self_count(app) != 1,
            Self::Trash | Self::Cut | Self::Copy | Self::CopyTo | Self::MoveTo | Self::MakeLink | Self::Properties => {
                self_count(app) == 0
            }
            Self::Duplicate => self_count(app) == 0 || !app.can_duplicate(),
            Self::Paste => !app.can_paste(),
            Self::PasteLinks => !app.can_paste_links(),
            Self::CloseTab => app.tabs.len() < 2,
            Self::ReopenTab => app.closed_tabs.is_empty(),
            Self::Transfers => app.transfer_history.is_empty(),
            Self::Undo => app.undo_stack.is_empty(),
            Self::Redo => app.redo_stack.is_empty(),
            _ => false,
        })
    }

    pub fn msg(self, app: &FileManager) -> Msg {
        match self {
            Self::NewWindow => Msg::OpenInNewWindow,
            Self::NewTab => Msg::NewTab,
            Self::NewFolder => Msg::StartNewFolder,
            Self::NewFile => Msg::StartNewFile,
            Self::ConnectServer => Msg::StartConnect,
            Self::Properties => Msg::ShowProperties,
            Self::CloseTab => Msg::CloseTab(app.active),
            Self::ReopenTab => Msg::ReopenTab,
            Self::Undo => Msg::Undo,
            Self::Redo => Msg::Redo,
            Self::Cut => Msg::Cut,
            Self::Copy => Msg::Copy,
            Self::Paste => Msg::Paste,
            Self::PasteLinks => Msg::PasteLinks,
            Self::CopyTo => Msg::Pick(crate::folder_pick::PickMsg::Start(mykrut_core::copy_progress::Op::Copy)),
            Self::MoveTo => Msg::Pick(crate::folder_pick::PickMsg::Start(mykrut_core::copy_progress::Op::Move)),
            Self::MakeLink => Msg::MakeLink,
            Self::Duplicate => Msg::Duplicate,
            Self::CopyPath => Msg::CopyPath,
            Self::SelectAll => Msg::SelectAll,
            Self::SelectMatching => Msg::StartSelectPattern,
            Self::InvertSelection => Msg::InvertSelection,
            Self::Rename => Msg::StartRename,
            Self::Trash => Msg::TrashSelected,
            Self::Settings => Msg::OpenSettings,
            Self::Refresh => Msg::Refresh,
            Self::ShowHidden => Msg::ShowHidden(!app.show_hidden),
            Self::ListView => Msg::SetViewMode(ViewMode::List),
            Self::GridView => Msg::SetViewMode(ViewMode::Grid),
            Self::CompactView => Msg::SetViewMode(ViewMode::Compact),
            Self::ToggleSplit => Msg::ToggleSplit,
            Self::DetailsPane => Msg::ToggleDetails,
            Self::Sidebar => Msg::ToggleSidebar,
            Self::Quit => Msg::Quit,
            Self::FolderTree => Msg::Tree(TreeMsg::Mode(match app.side_tree.mode {
                SidebarMode::Tree => SidebarMode::Places,
                SidebarMode::Places => SidebarMode::Tree,
            })),
            Self::Preview => Msg::TogglePreview,
            Self::ZoomIn => Msg::Zoom(ZOOM_STEP),
            Self::ZoomOut => Msg::Zoom(-ZOOM_STEP),
            Self::ZoomReset => Msg::ZoomReset,
            Self::Back => Msg::Back,
            Self::Forward => Msg::Forward,
            Self::Up => Msg::Up,
            Self::Home => Msg::Home,
            Self::Location => Msg::EditPath,
            Self::Search => Msg::SearchOpen,
            Self::Recent => Msg::ShowRecent,
            Self::Starred => Msg::ShowStarred,
            Self::Network => Msg::StartNetwork,
            Self::Transfers => Msg::ShowTransferHistory,
            Self::AddBookmark => Msg::AddBookmark,
            Self::KeyboardShortcuts => Msg::OpenSettingsAt(crate::settings_ui::SettingsPage::Shortcuts),
            Self::About => Msg::ShowAbout,
            Self::Bookmark(index) => app
                .bookmarks
                .entries
                .get(index)
                .map_or(Msg::Nop, |b| Msg::Go(PathBuf::from(&b.path))),
        }
    }
}

fn self_count(app: &FileManager) -> usize {
    app.tab().selected.len()
}

impl FileManager {
    /// The commands of every menu, in the order of [`TITLES`].
    fn bar_commands(&self) -> [Vec<Command>; 6] {
        let bookmarks =
            std::iter::once(Command::AddBookmark).chain((0..self.bookmarks.entries.len()).map(Command::Bookmark));
        [
            FILE.to_vec(),
            EDIT.to_vec(),
            VIEW.to_vec(),
            GO.to_vec(),
            bookmarks.collect(),
            HELP.to_vec(),
        ]
    }

    pub(crate) fn menu_bar(&self, cx: &ViewCx) -> Element<Msg> {
        // Everything `Command::item` reads; the bar is rebuilt only when one of these changes.
        let deps = (
            self.menu_bar_state.open,
            crate::i18n::current(),
            self.show_hidden,
            self.side_tree.mode,
            self_count(self).min(2),
            self.clipboard.is_some(),
            self.tabs.len() < 2,
            self.transfer_history.is_empty(),
            self.undo_stack.last().map(crate::undo::UndoOp::what),
            self.redo_stack.last().map(crate::undo::UndoOp::what),
            self.bookmarks
                .entries
                .iter()
                .map(|b| b.name.as_str())
                .collect::<Vec<_>>(),
        );
        cx.memo(BAR_KEY, &deps, || {
            let menus: Vec<Menu> = TITLES
                .iter()
                .zip(self.bar_commands())
                .map(|(title, commands)| {
                    Menu::new(
                        tr(title),
                        commands.iter().map(|c| with_icon(c.item(self), Some(c.icon()))),
                    )
                })
                .collect();
            tinted(menu_bar(cx, BAR_KEY, &menus, self.menu_bar_state, Msg::MenuBar))
        })
    }

    /// The key of the first item of an open menu that can be picked.
    pub(crate) fn first_bar_item(&self, menu: usize) -> String {
        let commands = self.bar_commands();
        let first = commands
            .get(menu)
            .and_then(|items| items.iter().position(|command| !command.item(self).disabled));
        format!("{BAR_KEY}-{menu}-menu-item-{}", first.unwrap_or_default())
    }

    pub(crate) fn apply_menu_bar(&mut self, input: MenuBarInput) -> Task<Msg> {
        let opening = self.menu_bar_state.open.is_none();
        let commands = self.bar_commands();
        let picked = self.menu_bar_state.apply(input, commands.len());
        let command = picked.and_then(|(menu, item)| commands.get(menu)?.get(item).copied());
        match command {
            Some(command) => {
                let msg = command.msg(self);
                self.apply(msg)
            }
            None if opening && self.menu_bar_state.open.is_some() => self.probe_clipboard(),
            None => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_has_its_title_and_no_command_is_listed_twice() {
        let all: Vec<Command> = [FILE, EDIT, VIEW, GO, HELP].concat();
        for (i, command) in all.iter().enumerate() {
            assert!(!all.get(i + 1..).unwrap().contains(command), "{command:?} twice");
            assert!(
                IDS.iter().any(|(c, _)| c == command),
                "{command:?} has no shortcuts.toml name"
            );
        }
        assert_eq!(IDS.len(), all.len() + 1, "every menu command and Add bookmark");
    }
}
