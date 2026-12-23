//! Icons of the menu entries. Not every entry has one: only where a picture says what the entry does.

use zelazo::{
    app::{Element, Task},
    ir::{CheckState, Node, Primitive, Role, Token, tokens::color},
    svg::{Ink, SvgSource},
    widgets::MenuItem,
};

use crate::{
    command::Command,
    drop_op::DropPick,
    folder_color::FolderColor,
    menu_entries::{Action, Group},
    model::{FileManager, Msg},
    side_menu::ServerCommand,
    tab_menu::TabCommand,
};

const FOLDER: &str = "folder";
const CHECK: &str = "check";

/// The side the menus of zelazo draw an icon at.
const ICON_PX: u32 = 16;

/// `item` with the bundled monochrome icon `name`.
pub fn with_icon(item: MenuItem, name: Option<&'static str>) -> MenuItem {
    match name {
        Some(name) => item.icon(crate::icons::mono_source(name, ICON_PX)),
        None => item,
    }
}

/// `item` with a check mark while `on`, for a menu of things that are on or off or of which one is chosen.
pub fn ticked(item: MenuItem, on: bool) -> MenuItem {
    with_icon(item, on.then_some(CHECK))
}

/// The icons of a built menu in the color of their labels: a menu takes only the source of an icon, and an image
/// without a color of its own is drawn white. A menu item has no state of its own either, so the ticked ones get it here.
pub fn tinted<Msg>(menu: Element<Msg>) -> Element<Msg> {
    menu.map_node(|mut node| {
        tint(&mut node, color::ON_SURFACE);
        node
    })
}

fn tint(node: &mut Node, ink: &'static str) {
    let ink = if node.role == Role::MenuItem && node.state.disabled {
        color::ON_SURFACE_MUTED
    } else {
        ink
    };
    if node.role == Role::MenuItem && is_ticked(node) {
        node.state.checked = Some(CheckState::On);
    }
    if let Primitive::Image(source) = &node.kind
        && node.style.foreground.is_none()
        && source.name().parse::<SvgSource>().is_ok_and(|svg| svg.ink == Ink::Mask)
    {
        node.style.foreground = Some(Token::new(ink));
    }
    for child in &mut node.children {
        tint(child, ink);
    }
}

fn is_ticked(node: &Node) -> bool {
    let check = crate::icons::mono_source(CHECK, ICON_PX);
    let is_check = |child: &Node| matches!(&child.kind, Primitive::Image(source) if source.name() == check);
    node.children
        .iter()
        .any(|child| is_check(child) || child.children.iter().any(is_check))
}

/// The icon of an application or a Nemo action by the name in its file.
pub fn app_icon(icon: Option<&str>) -> String {
    crate::icons::app_source(icon, ICON_PX)
}

/// A colored folder, not tinted like the other icons: it shows the color the entry gives.
pub fn folder_sample(color: Option<FolderColor>) -> String {
    match color {
        Some(color) => crate::icons::painted_source(FOLDER, color, ICON_PX),
        None => crate::icons::colored_source(FOLDER, ICON_PX),
    }
}

impl FileManager {
    /// Looks for the icons of the applications and actions in the menu just opened.
    pub(crate) fn find_menu_icons(&self) -> Task<Msg> {
        let Some(menu) = &self.menu else {
            return Task::none();
        };
        let apps = crate::openwith::app_icons(&menu.apps);
        let actions = menu
            .user_actions
            .iter()
            .filter_map(|offered| offered.action.icon.clone());
        crate::openwith::find_icons(apps.into_iter().chain(actions).collect())
    }
}

impl Action {
    pub(crate) fn icon(self) -> Option<&'static str> {
        Some(match self {
            Self::Open | Self::OpenWith | Self::OtherApplication => "open",
            Self::OpenLocation | Self::OpenScriptsFolder => "folder-open",
            Self::NewTab => "tab-new",
            Self::NewWindow => "window-new",
            Self::Rename | Self::BulkRename | Self::RenameBookmark => "rename",
            Self::Trash | Self::EmptyTrash => "trash",
            Self::DeletePermanently => "delete",
            Self::Restore => "undo",
            Self::Copy => "copy",
            Self::Cut => "cut",
            Self::Paste | Self::PasteInto => "paste",
            Self::CopyTo | Self::MoveTo => "copy-to",
            Self::MakeLink | Self::PasteLinks => "link",
            Self::Duplicate => "duplicate",
            Self::NewFolder | Self::NewFolderWith => "folder-new",
            Self::NewFile => "file-new",
            Self::Refresh => "refresh",
            Self::Properties | Self::FolderProperties => "properties",
            Self::AddBookmark => "bookmark",
            Self::Star => "starred",
            Self::Pin => "pinned",
            Self::Extract | Self::ExtractTo => "extract",
            Self::Compress => "archive",
            Self::OpenTerminal | Self::OpenInTerminal => "terminal",
            Self::OpenAsRoot => "shield",
            Self::MountImage => "disk-removable",
            Self::SetWallpaper | Self::FolderPicture => "image",
            Self::SelectAll => "select-all",
            Self::SelectMatching => "search",
            Self::RemoveBookmark | Self::ForgetRecent | Self::ClearRecent => "close",
            Self::MoveBookmarkUp => "sort-up",
            Self::MoveBookmarkDown => "sort-down",
            Self::RunScript(_) => "executable",
            Self::Server(command) => command.icon(),
            Self::Device(command) => command.button().1,
            Self::Tab(command, _) => return command.icon(),
            Self::Drop(pick) => pick.icon(),
            Self::Group(group) => group.icon(),
            Self::CopyPath => "copy-path",
            Self::InvertSelection => "select-invert",
            Self::SortBy(_)
            | Self::Paint(_)
            | Self::ToggleColumn(_)
            | Self::DefaultColumns
            | Self::NewFromTemplate(_)
            | Self::RunUserAction(_)
            | Self::OpenWithApp(_)
            | Self::History(..) => return None,
        })
    }
}

impl Group {
    fn icon(self) -> &'static str {
        match self {
            Self::OpenWith => "open",
            Self::SortBy => "sort",
            Self::NewDocument => "file-new",
            Self::Copying => "copy-to",
            Self::Marking => "starred",
            Self::Scripts => "executable",
            Self::FolderIcon | Self::ScriptFolder(_) => FOLDER,
        }
    }
}

impl ServerCommand {
    fn icon(self) -> &'static str {
        match self {
            Self::Connect => "open",
            Self::Edit => "rename",
            Self::Forget => "close",
        }
    }
}

impl TabCommand {
    fn icon(self) -> Option<&'static str> {
        match self {
            Self::New => Some("tab-new"),
            Self::MoveLeft => Some("back"),
            Self::MoveRight => Some("forward"),
            Self::Close => Some("close"),
            Self::CloseOthers | Self::CloseRight => None,
        }
    }
}

impl DropPick {
    fn icon(self) -> &'static str {
        match self {
            Self::CopyHere => "copy",
            Self::MoveHere => "copy-to",
            Self::LinkHere => "link",
            Self::Cancel => "close",
        }
    }
}

impl Command {
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::NewWindow => "window-new",
            Self::NewTab => "tab-new",
            Self::NewFolder => "folder-new",
            Self::NewFile => "file-new",
            Self::ConnectServer => "server",
            Self::Properties | Self::About => "properties",
            Self::CloseTab => "close",
            Self::Quit => "quit",
            Self::Undo | Self::ReopenTab => "undo",
            Self::Redo => "redo",
            Self::Cut => "cut",
            Self::Copy => "copy",
            Self::Paste => "paste",
            Self::CopyTo | Self::MoveTo => "copy-to",
            Self::MakeLink | Self::PasteLinks => "link",
            Self::Duplicate => "duplicate",
            Self::SelectAll => "select-all",
            Self::SelectMatching | Self::Search => "search",
            Self::Rename => "rename",
            Self::Trash => "trash",
            Self::Settings => "settings",
            Self::Refresh => "refresh",
            Self::ListView => "view-list",
            Self::GridView => "view-grid-medium",
            Self::CompactView => "view-compact",
            Self::ToggleSplit => "view-dual",
            Self::ShowHidden | Self::Preview => "eye",
            Self::ZoomIn => "zoom-in",
            Self::ZoomOut => "zoom-out",
            Self::Back => "back",
            Self::Forward => "forward",
            Self::Up => "up",
            Self::Home => "home",
            Self::Recent => "recent",
            Self::Starred => "starred",
            Self::Network => "network",
            Self::AddBookmark => "bookmark",
            Self::Bookmark(_) => "folder",
            Self::KeyboardShortcuts => "keyboard",
            Self::CopyPath => "copy-path",
            Self::InvertSelection => "select-invert",
            Self::DetailsPane => "panel-right",
            Self::Sidebar => "panel-left",
            Self::FolderTree => "folder-tree",
            Self::ZoomReset => "zoom-reset",
            Self::Location => "location",
            Self::Transfers => "transfers",
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_icon_named_here_is_bundled() {
        let source = include_str!("menu_icons.rs");
        let names = source
            .lines()
            .take_while(|line| !line.contains("cfg(test)"))
            .filter(|line| line.contains("=>"))
            .filter_map(|line| line.split('"').nth(1));
        let missing: Vec<&str> = names
            .filter(|name| {
                let file = format!("m-{name}");
                !crate::icon_files::FILES.iter().any(|(bundled, _)| *bundled == file)
            })
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
