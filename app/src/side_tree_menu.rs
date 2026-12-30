//! What the folder tree does besides navigating: a context menu on a row (Nemo's tree offers the same entries) and
//! dragged files dropped on a row.

use std::path::{Path, PathBuf};

use mykrut_core::copy_progress::Op;
use zelazo::{
    app::{Element, Task, ViewCx},
    ir::{BORDER_WIDTH, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Position, Size},
};

use crate::{
    i18n::tr,
    menu::{Action, Group},
    model::{FileManager, MenuState, Msg},
    side_tree::{TREE_KEY, TREE_ROW, TreeMsg},
};

const BOX_KEY: &str = "side-tree-box";
const DROP_KEY: &str = "side-tree-drop";

/// The menu of a folder wherever it is shown outside the listing (a place, a bookmark, a tree row, a crumb, a mounted
/// device); the entries act on that folder, not on the selection in the files pane.
const FOLDER_ACTIONS: [Action; 11] = [
    Action::Open,
    Action::NewTab,
    Action::NewWindow,
    Action::OpenInTerminal,
    Action::Copy,
    Action::PasteInto,
    Action::CopyPath,
    Action::AddBookmark,
    Action::Star,
    Action::Group(Group::FolderIcon),
    Action::Properties,
];

/// The row at `y` in the tree's own coordinates, scrolled by `scroll_y`.
fn row_at(y: f32, scroll_y: f64, row_height: f32) -> Option<usize> {
    let at = ((f64::from(y - BORDER_WIDTH) + scroll_y) / f64::from(row_height)).floor();
    (at >= 0.0).then_some(at as usize)
}

/// `more` above the entry `before`.
pub fn insert_before(actions: &mut Vec<Action>, before: Action, more: &[Action]) {
    let at = actions.iter().position(|a| *a == before).unwrap_or(actions.len());
    actions.splice(at..at, more.iter().copied());
}

impl FileManager {
    /// The tree with its row menu and, while files are dragged, a drop target over every visible row.
    pub(crate) fn tree_with_targets(&self, cx: &ViewCx, tree: Element<Msg>) -> Element<Msg> {
        let row_height = TREE_ROW;
        let scroll_y = cx.scroll(TREE_KEY).y;
        let tree = crate::view::fill(tree.on_context_menu(move |p| {
            Msg::Tree(TreeMsg::Menu {
                row: row_at(p.y, scroll_y, row_height),
                at: (p.window_x, p.window_y),
            })
        }));
        let mut children = vec![tree];
        if self.press.takes_files() || self.menu_folder().is_some() {
            children.push(self.drop_rows(cx, scroll_y, row_height));
        }
        crate::view::fill(
            Element::container(BOX_KEY)
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    ..LayoutStyle::default()
                })
                .with_children(children),
        )
    }

    /// The folder whose menu is open (a tree row's or a crumb's), outlined in the tree like GTK marks a row with a menu.
    fn menu_folder(&self) -> Option<&Path> {
        self.menu.as_ref().and_then(|m| m.folder.as_deref())
    }

    /// Transparent rows lying over the tree's visible rows, each a drop target for its folder while files are dragged;
    /// the row of an open menu gets the accent outline.
    fn drop_rows(&self, cx: &ViewCx, scroll_y: f64, row_height: f32) -> Element<Msg> {
        let tree = &self.side_tree;
        let viewport = cx.size(TREE_KEY).map_or(0.0, |s| s.height);
        let first = row_at(BORDER_WIDTH, scroll_y, row_height).unwrap_or(0);
        let shown = (viewport / row_height).ceil() as usize + 1;
        let offset = first as f32 * row_height - scroll_y as f32 + BORDER_WIDTH;
        let rows = (first..(first + shown).min(tree.rows().len())).filter_map(|index| {
            let path = tree.path_of(index)?;
            let spot = Element::container(format!("{DROP_KEY}-{index}")).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(row_height),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            });
            let landing =
                self.drag_files && self.drop_place.as_deref() == Some(path) || self.menu_folder() == Some(path);
            let spot = crate::place_drop::landing_border(spot, landing);
            if !self.press.takes_files() {
                return Some(spot);
            }
            let target = path.to_path_buf();
            Some(spot.on_hover(move |over| Msg::PlaceHover {
                path: target.clone(),
                over,
            }))
        });
        let column = Element::container(format!("{DROP_KEY}-rows"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                position: Position::Absolute,
                inset: Edges {
                    top: Some(offset),
                    left: Some(0.0),
                    right: Some(0.0),
                    bottom: None,
                },
                ..LayoutStyle::default()
            })
            .with_children(rows);
        Element::container(DROP_KEY)
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(0.0),
                    left: Some(0.0),
                    right: Some(0.0),
                    bottom: Some(0.0),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(column)
    }

    pub(crate) fn tree_menu(&mut self, row: Option<usize>, at: (f32, f32)) {
        let Some(path) = row.and_then(|row| self.side_tree.path_of(row)).map(Path::to_path_buf) else {
            return;
        };
        let movable = self.may_be_moved(&path);
        self.folder_menu(path, at);
        if let (Some(menu), true) = (&mut self.menu, movable) {
            insert_before(&mut menu.actions, Action::PasteInto, &[Action::Cut]);
            insert_before(&mut menu.actions, Action::Properties, &[Action::Trash]);
        }
    }

    /// Places, mounted devices and what holds the home folder are not to be taken away by a slip in the tree.
    fn may_be_moved(&self, path: &Path) -> bool {
        let holds_home = dirs::home_dir().is_some_and(|home| home.starts_with(path));
        let is_mount = self.devices.iter().any(|d| d.mount.as_deref() == Some(path));
        path.parent().is_some() && !holds_home && !is_mount && !self.places.iter().any(|p| p.path == path)
    }

    /// The entries of [`FOLDER_ACTIONS`] that make sense for `path`.
    pub(crate) fn folder_actions(&self, path: &Path) -> Vec<Action> {
        let mut actions = FOLDER_ACTIONS.to_vec();
        let key = path.display().to_string();
        if self.bookmarks.entries.iter().any(|e| e.path == key) {
            actions.retain(|a| *a != Action::AddBookmark);
        }
        actions
    }

    /// The menu of a folder that is not a row of the listing: a tree row or a breadcrumb.
    pub(crate) fn folder_menu(&mut self, path: PathBuf, at: (f32, f32)) {
        self.menu = Some(MenuState {
            at,
            actions: self.folder_actions(&path),
            folder: Some(path),
            ..MenuState::default()
        });
        self.add_side_actions();
    }

    pub(crate) fn folder_action(&mut self, action: Action, path: PathBuf) -> Task<Msg> {
        match action {
            Action::Open => return self.apply(Msg::Go(path)),
            Action::NewTab => {
                self.new_tab();
                return self.tab_mut().navigate(path, false);
            }
            Action::NewWindow if !crate::spawn::open_window(&path) => {
                self.status_note = Some(tr("Could not open a new window").to_owned());
            }
            Action::Copy | Action::Cut => {
                let op = if action == Action::Cut { Op::Move } else { Op::Copy };
                return self.hold_files(vec![path], op);
            }
            Action::Trash => return Self::trash_paths(vec![path]),
            Action::PasteInto => return self.apply(Msg::PasteInto(path)),
            Action::OpenInTerminal => self.started(crate::spawn::open_terminal(&path)),
            Action::AddBookmark => self.bookmark_folder(&path),
            Action::Star => {
                let star = !self.starred.contains(&path);
                return self.star_paths(&[path], star);
            }
            Action::Paint(color) => return self.paint_folders(&[path], color),
            Action::FolderPicture => {
                return self.apply(Msg::Pick(crate::folder_pick::PickMsg::StartPicture(vec![path])));
            }
            Action::CopyPath => return Task::copy_to_clipboard(path.display().to_string()),
            Action::Properties => self.show_properties_of(&path),
            _ => {}
        }
        Task::none()
    }
}
