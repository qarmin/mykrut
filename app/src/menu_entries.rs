//! The entries of the context menus: what each does, its label, and which entries a menu starts from.

use zelazo::{app::KeyChord, widgets::MenuItem};

use crate::{
    command::Command,
    folder_color::FolderColor,
    i18n::{tr, trf},
    keymap::Keymap,
    listing::{Sort, SortKey},
    menu_icons::with_icon,
    model::MenuState,
};

/// What the selection allows, for the enabled state and the wording of the entries.
#[derive(Clone, Copy)]
pub(crate) struct ItemContext<'a> {
    /// Tells the keys the user gave to the commands.
    pub keymap: &'a Keymap,
    pub can_paste: bool,
    pub can_paste_links: bool,
    pub single: bool,
    pub all_archives: bool,
    /// How many items are selected when all of them are folders, else 0.
    pub folders: usize,
    pub sort: Sort,
    pub columns: [bool; crate::columns::COUNT],
    /// Every selected item is starred.
    pub starred: bool,
    /// Every selected item is pinned to the top of its folder.
    pub pinned: bool,
    /// The color all the folders of the menu share, `None` when they differ.
    pub color: Option<Option<FolderColor>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    OpenWith,
    Rename,
    Trash,
    Copy,
    Cut,
    CopyTo,
    MoveTo,
    Paste,
    PasteInto,
    PasteLinks,
    NewFolder,
    NewFolderWith,
    NewFile,
    Refresh,
    Properties,
    /// Properties of the folder shown, from the empty-space menu.
    FolderProperties,
    AddBookmark,
    Star,
    /// Pins the selection above the rest of its folder, or unpins it (Nemo).
    Pin,
    /// Gives the folders this color, or their default look back.
    Paint(Option<FolderColor>),
    /// Chooses a picture as the icon of the folders.
    FolderPicture,
    NewTab,
    NewWindow,
    BulkRename,
    Extract,
    ExtractTo,
    Compress,
    OpenTerminal,
    /// Open terminal in the single selected folder.
    OpenInTerminal,
    OpenAsRoot,
    EmptyTrash,
    MountImage,
    SetWallpaper,
    OpenLocation,
    Restore,
    DeletePermanently,
    CopyPath,
    MakeLink,
    Duplicate,
    SortBy(SortKey),
    ToggleColumn(crate::columns::Column),
    DefaultColumns,
    RemoveBookmark,
    RenameBookmark,
    MoveBookmarkUp,
    MoveBookmarkDown,
    SelectAll,
    SelectMatching,
    InvertSelection,
    ForgetRecent,
    ClearRecent,
    /// The template at this index of `MenuState::templates`.
    NewFromTemplate(u8),
    /// The script at this index of `MenuState::scripts.scripts`.
    RunScript(u8),
    /// The action at this index of `MenuState::user_actions`.
    RunUserAction(u8),
    /// The application at this index of `MenuState::apps`.
    OpenWithApp(u8),
    /// The Open with dialog, at the end of the Open with submenu.
    OtherApplication,
    /// Shows the scripts folder, at the end of the Scripts submenu (Nautilus "Open Scripts Folder").
    OpenScriptsFolder,
    /// The menu of a saved server in the sidebar.
    Server(crate::side_menu::ServerCommand),
    /// The menu of a device in the sidebar.
    Device(crate::side_menu::DeviceCommand),
    /// A command of the menu of the tab at this index.
    Tab(crate::tab_menu::TabCommand, u16),
    /// The folder this many steps back or forward, from the menu of the Back or Forward button.
    History(crate::history_menu::Direction, u8),
    /// An entry of the menu an Alt drop opens.
    Drop(crate::drop_op::DropPick),
    /// Opens a submenu instead of acting.
    Group(Group),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// The applications that declare the type of the selection, then "Other application...".
    OpenWith,
    SortBy,
    /// One entry per template of the templates folder (Nautilus "New Document").
    NewDocument,
    /// The colors a folder can get (Nemo on Linux Mint), then a picture (Nemo and Nautilus, in Properties).
    FolderIcon,
    /// Copy to, Move to and the other ways to have the selection somewhere else: rarer than Copy and Cut.
    Copying,
    /// Star, Pin and Add to bookmarks.
    Marking,
    Scripts,
    /// A subfolder of the scripts folder: the folder at this index of `MenuState::scripts.folders`.
    ScriptFolder(u8),
}

impl Group {
    const fn members(self) -> &'static [Action] {
        match self {
            Self::Copying => &[
                Action::CopyTo,
                Action::MoveTo,
                Action::MakeLink,
                Action::Duplicate,
                Action::CopyPath,
            ],
            Self::Marking => &[Action::Star, Action::Pin, Action::AddBookmark],
            _ => &[],
        }
    }

    /// Takes the members of this group out of `actions` and puts the group in place of the first one; what the group
    /// holds then. A single member stays where it is: a submenu with one entry only costs a click.
    pub fn fold(self, actions: &mut Vec<Action>) -> Vec<Action> {
        let is_member = |action: &Action| self.members().contains(action);
        let held: Vec<Action> = actions.iter().copied().filter(is_member).collect();
        let Some(first) = actions.iter().position(is_member).filter(|_| held.len() > 1) else {
            return Vec::new();
        };
        actions.retain(|action| !is_member(action));
        actions.insert(first, Action::Group(self));
        held
    }

    pub fn children(self, menu: &MenuState) -> Vec<Action> {
        match self {
            Self::OpenWith => (0..menu.apps.len())
                .map(|i| Action::OpenWithApp(i as u8))
                .chain([Action::OtherApplication])
                .collect(),
            Self::SortBy => SortKey::MENU.map(Action::SortBy).to_vec(),
            Self::FolderIcon => [None]
                .into_iter()
                .chain(FolderColor::ALL.map(Some))
                .map(Action::Paint)
                .chain([Action::FolderPicture])
                .collect(),
            Self::Copying => menu.copying.clone(),
            Self::Marking => menu.marking.clone(),
            Self::NewDocument => (0..menu.templates.len())
                .map(|i| Action::NewFromTemplate(i as u8))
                .collect(),
            Self::Scripts => {
                let mut children = Self::script_folder(menu, 0);
                children.push(Action::OpenScriptsFolder);
                children
            }
            Self::ScriptFolder(index) => Self::script_folder(menu, usize::from(index)),
        }
    }

    /// The subfolders of a scripts folder first, then its scripts.
    fn script_folder(menu: &MenuState, index: usize) -> Vec<Action> {
        menu.scripts.folders.get(index).map_or_else(Vec::new, |folder| {
            let folders = folder.folders.iter().map(|&i| Action::Group(Self::ScriptFolder(i)));
            folders
                .chain(folder.scripts.iter().map(|&i| Action::RunScript(i)))
                .collect()
        })
    }

    fn label(self, menu: &MenuState) -> String {
        match self {
            Self::OpenWith => tr("Open with").to_owned(),
            Self::SortBy => tr("Sort by").to_owned(),
            Self::NewDocument => tr("New document").to_owned(),
            Self::FolderIcon => tr("Folder icon").to_owned(),
            Self::Copying => tr("Copy or move").to_owned(),
            Self::Marking => tr("Star or pin").to_owned(),
            Self::Scripts => tr("Scripts").to_owned(),
            Self::ScriptFolder(index) => menu
                .scripts
                .folders
                .get(usize::from(index))
                .map_or_else(String::new, |folder| folder.name.clone()),
        }
    }
}

impl Action {
    /// The menu bar command that does the same.
    fn command(self) -> Option<Command> {
        Some(match self {
            Self::Rename | Self::BulkRename => Command::Rename,
            Self::Trash => Command::Trash,
            Self::Copy => Command::Copy,
            Self::Cut => Command::Cut,
            Self::Paste => Command::Paste,
            Self::PasteLinks => Command::PasteLinks,
            Self::CopyTo => Command::CopyTo,
            Self::MoveTo => Command::MoveTo,
            Self::NewFolder => Command::NewFolder,
            Self::NewFile => Command::NewFile,
            Self::Refresh => Command::Refresh,
            Self::Properties => Command::Properties,
            Self::CopyPath => Command::CopyPath,
            Self::MakeLink => Command::MakeLink,
            Self::Duplicate => Command::Duplicate,
            Self::SelectAll => Command::SelectAll,
            Self::SelectMatching => Command::SelectMatching,
            Self::InvertSelection => Command::InvertSelection,
            _ => return None,
        })
    }

    /// [`Self::item`] with its icon.
    pub(crate) fn entry(self, ctx: &ItemContext, menu: &MenuState) -> MenuItem {
        let mut item = self.item(ctx, menu);
        // the keys act on what is selected in the files, not on the folder this menu is about
        let elsewhere = menu.folder.is_some() || menu.side.is_some();
        item.shortcut = match item.shortcut {
            keys if elsewhere => keys.filter(|keys| keys.parse::<KeyChord>().is_err()),
            Some(keys) => ctx.keymap.shown(keys, self.command()),
            None => self.command().and_then(|command| ctx.keymap.chord_for(command)),
        };
        if item.icon.is_some() {
            item
        } else {
            with_icon(item, self.icon())
        }
    }

    pub(crate) fn item(self, ctx: &ItemContext, menu: &MenuState) -> MenuItem {
        let default_app = menu.default_app.as_deref();
        let ItemContext {
            can_paste,
            can_paste_links,
            single,
            all_archives,
            folders,
            sort,
            columns,
            starred,
            pinned,
            color,
            keymap: _,
        } = *ctx;
        match self {
            Self::Open => MenuItem::new(default_app.map_or_else(
                || tr("Open").to_owned(),
                |name| trf("Open with {app}", &[("app", name)]),
            )),
            Self::OpenWith => MenuItem::new(tr("Open with...")),
            Self::OpenWithApp(index) => MenuItem::new(
                menu.apps
                    .get(usize::from(index))
                    .map_or_else(String::new, |app| app.name.clone()),
            )
            .icon(crate::menu_icons::app_icon(
                menu.apps.get(usize::from(index)).and_then(|app| app.icon.as_deref()),
            )),
            Self::OtherApplication => MenuItem::new(tr("Other application...")).divided(),
            Self::OpenScriptsFolder => MenuItem::new(tr("Open scripts folder")).divided(),
            Self::Rename => MenuItem::new(tr("Rename")).disabled(!single).shortcut("F2").divided(),
            Self::Trash => MenuItem::new(tr("Move to trash"))
                .shortcut("Del")
                .divided()
                .destructive(),
            Self::Copy => MenuItem::new(tr("Copy")).shortcut("Ctrl+C").divided(),
            Self::Cut => MenuItem::new(tr("Cut")).shortcut("Ctrl+X"),
            Self::CopyTo => MenuItem::new(tr("Copy to...")),
            Self::MoveTo => MenuItem::new(tr("Move to...")),
            Self::Paste => MenuItem::new(tr("Paste")).disabled(!can_paste).shortcut("Ctrl+V"),
            Self::PasteLinks => MenuItem::new(tr("Paste as link")).disabled(!can_paste_links),
            Self::PasteInto => MenuItem::new(tr("Paste into folder")).disabled(!can_paste),
            Self::NewFolder => MenuItem::new(tr("New folder")).divided().shortcut("Ctrl+Shift+N"),
            Self::NewFolderWith => MenuItem::new(tr("New folder with selection...")),
            Self::NewFile => MenuItem::new(tr("New file")),
            Self::Refresh => MenuItem::new(tr("Refresh")),
            Self::Properties => MenuItem::new(tr("Properties")).shortcut("Ctrl+I").divided(),
            Self::FolderProperties => MenuItem::new(tr("Properties")).divided(),
            Self::AddBookmark => MenuItem::new(tr("Add to bookmarks")).disabled(!single),
            Self::Star => MenuItem::new(if starred { tr("Unstar") } else { tr("Star") }),
            Self::Pin => MenuItem::new(if pinned { tr("Unpin") } else { tr("Pin to top") }),
            Self::Paint(paint) => {
                let label = tr(paint.map_or("Default icon", FolderColor::label));
                let item = MenuItem::new(label);
                let item = if color == Some(paint) {
                    item.shortcut(tr("Current"))
                } else {
                    item
                };
                item.icon(crate::menu_icons::folder_sample(paint))
            }
            Self::FolderPicture => MenuItem::new(tr("Picture...")).divided(),
            Self::NewTab => MenuItem::new(if folders > 1 {
                tr("Open in new tabs")
            } else {
                tr("Open in new tab")
            })
            .disabled(folders == 0),
            Self::NewWindow => MenuItem::new(if folders > 1 {
                tr("Open in new windows")
            } else {
                tr("Open in new window")
            }),
            Self::CopyPath => MenuItem::new(if single { tr("Copy path") } else { tr("Copy paths") }),
            Self::MakeLink => MenuItem::new(if single { tr("Make link") } else { tr("Make links") }),
            Self::Duplicate => MenuItem::new(tr("Duplicate")),
            Self::Extract => MenuItem::new(tr("Extract here")).disabled(!all_archives),
            Self::ExtractTo => MenuItem::new(tr("Extract to...")).disabled(!all_archives),
            Self::Compress => MenuItem::new(tr("Compress...")),
            Self::OpenTerminal => MenuItem::new(tr("Open terminal here")).divided(),
            Self::OpenInTerminal => MenuItem::new(tr("Open in terminal")),
            Self::OpenAsRoot => MenuItem::new(tr("Open as root")),
            Self::Restore => MenuItem::new(tr("Restore")),
            Self::DeletePermanently => MenuItem::new(tr("Delete permanently..."))
                .shortcut("Shift+Del")
                .destructive(),
            Self::EmptyTrash => MenuItem::new(tr("Empty trash")).divided().destructive(),
            Self::MountImage => MenuItem::new(tr("Mount disk image")),
            Self::SetWallpaper => MenuItem::new(tr("Set as wallpaper")),
            Self::OpenLocation => MenuItem::new(tr("Open item location")).disabled(!single),
            Self::RenameBookmark => MenuItem::new(tr("Rename...")).divided(),
            Self::MoveBookmarkUp => MenuItem::new(tr("Move up")),
            Self::MoveBookmarkDown => MenuItem::new(tr("Move down")),
            Self::RemoveBookmark => MenuItem::new(tr("Remove bookmark")).divided().destructive(),
            Self::ForgetRecent => MenuItem::new(tr("Remove from recent")),
            Self::ClearRecent => MenuItem::new(tr("Clear recent files")).destructive(),
            Self::SelectAll => MenuItem::new(tr("Select all")).shortcut("Ctrl+A").divided(),
            Self::SelectMatching => MenuItem::new(tr("Select items matching...")).shortcut("Ctrl+S"),
            Self::InvertSelection => MenuItem::new(tr("Invert selection")).shortcut("Ctrl+Shift+I"),
            Self::NewFromTemplate(index) => {
                let name = menu
                    .templates
                    .get(usize::from(index))
                    .and_then(|t| t.file_stem())
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                MenuItem::new(name)
            }
            Self::RunScript(index) => {
                let name = menu
                    .scripts
                    .scripts
                    .get(usize::from(index))
                    .map_or_else(String::new, |s| mykrut_core::scripts::label(s));
                MenuItem::new(name)
            }
            Self::RunUserAction(index) => {
                let Some(offered) = menu.user_actions.get(usize::from(index)) else {
                    return MenuItem::new(String::new());
                };
                let mut item = MenuItem::new(offered.label.clone());
                if let Some(icon) = &offered.action.icon {
                    item = item.icon(crate::menu_icons::app_icon(Some(icon)));
                }
                if index == 0 { item.divided() } else { item }
            }
            Self::SortBy(key) => {
                let item = crate::menu_icons::ticked(MenuItem::new(key.label()), sort.key == key);
                if sort.key != key {
                    return item;
                }
                item.shortcut(if sort.descending {
                    tr("Descending")
                } else {
                    tr("Ascending")
                })
            }
            Self::Group(group) => {
                let children = group.children(menu).into_iter().map(|child| child.entry(ctx, menu));
                let item = MenuItem::new(group.label(menu)).submenu(children);
                match group {
                    Group::SortBy | Group::Scripts => item.divided(),
                    Group::NewDocument
                    | Group::OpenWith
                    | Group::FolderIcon
                    | Group::Copying
                    | Group::Marking
                    | Group::ScriptFolder(_) => item,
                }
            }
            Self::ToggleColumn(column) => crate::columns::menu_item(column, columns),
            Self::DefaultColumns => MenuItem::new(tr("Default columns")).divided(),
            Self::Tab(command, _) => command.item(),
            Self::Server(command) => command.item(),
            Self::Device(command) => command.item(),
            Self::History(_, steps) => menu
                .history
                .get(usize::from(steps).saturating_sub(1))
                .map_or_else(|| MenuItem::new(String::new()), |name| MenuItem::new(name.clone())),
            Self::Drop(pick) => pick.item(),
            Self::BulkRename => MenuItem::new(tr("Bulk rename..."))
                .disabled(single)
                .shortcut("F2")
                .divided(),
        }
    }
}

pub fn actions_for(on_row: bool, in_trash: bool) -> Vec<Action> {
    use Action::{
        AddBookmark, BulkRename, Compress, Copy, CopyPath, CopyTo, Cut, DeletePermanently, Duplicate, EmptyTrash,
        Extract, ExtractTo, InvertSelection, MakeLink, MoveTo, NewFile, NewFolder, NewFolderWith, NewTab, NewWindow,
        Open, OpenAsRoot, OpenInTerminal, OpenTerminal, OpenWith, Paste, PasteInto, PasteLinks, Pin, Properties,
        Refresh, Rename, Restore, SelectAll, SelectMatching, Star, Trash,
    };
    if on_row && in_trash {
        vec![Restore, DeletePermanently, Copy, CopyPath, Properties]
    } else if on_row {
        vec![
            Open,
            OpenWith,
            NewTab,
            NewWindow,
            OpenInTerminal,
            Copy,
            Cut,
            PasteInto,
            CopyTo,
            MoveTo,
            MakeLink,
            Duplicate,
            CopyPath,
            Rename,
            BulkRename,
            NewFolderWith,
            Extract,
            ExtractTo,
            Compress,
            Star,
            Pin,
            AddBookmark,
            Action::Group(Group::FolderIcon),
            Trash,
            DeletePermanently,
            Properties,
        ]
    } else if in_trash {
        vec![Refresh, EmptyTrash]
    } else {
        let mut actions = vec![
            Paste,
            PasteLinks,
            NewFolder,
            NewFile,
            Refresh,
            SelectAll,
            SelectMatching,
            InvertSelection,
        ];
        actions.push(Action::Group(Group::SortBy));
        actions.extend([NewWindow, OpenTerminal, OpenAsRoot, Action::FolderProperties]);
        actions
    }
}
