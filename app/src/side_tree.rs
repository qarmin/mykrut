//! The folder tree the sidebar shows instead of the places (Nemo's Tree sidebar): Home and File System as roots,
//! subfolders listed on workers when a folder is expanded, the current folder revealed and selected.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use zelazo::{
    app::{Element, Space, Task, ViewCx},
    behavior::{TypeAhead, starts_with},
    ir::{Edges, LayoutStyle, Node, Role, Token, tokens::radius},
    widgets::{TreeInput, TreeRow, button, row, tree_view},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SidebarMode {
    #[default]
    Places,
    Tree,
}

impl SidebarMode {
    const ALL: [Self; 2] = [Self::Places, Self::Tree];

    fn label(self) -> &'static str {
        match self {
            Self::Places => tr("Places"),
            Self::Tree => tr("Tree"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TreeMsg {
    Mode(SidebarMode),
    Input(TreeInput),
    /// The subfolders of a folder, read on a worker; `None` when it could not be read.
    Listed(PathBuf, Option<Vec<Child>>),
    /// A secondary click on the tree: the row under it, if any, and where in the window.
    Menu {
        row: Option<usize>,
        at: (f32, f32),
    },
    /// Dragged files came onto the drop target of a row's folder or left it.
    DropHover(PathBuf, bool),
    /// Dragged files rested on a row's folder long enough to expand it.
    Spring(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    name: String,
    folded: Box<str>,
    hidden: bool,
}

pub const TREE_KEY: &str = "side-tree";
/// Width a row keeps for the disclosure mark and the start of its label when the indent shrinks.
const MARK_AND_LABEL: f32 = 76.0;
const MIN_INDENT: f32 = 2.0;
const TREE_ICON: u32 = crate::places::PLACE_ICON;
pub const TREE_ROW: f32 = crate::places::ENTRY_HEIGHT;
const FOLDER_ICON: &str = "folder";
const MODES_KEY: &str = "sidebar-modes";
/// Height of the tree before the first frame measured the sidebar: enough rows for a tall window.
const FALLBACK_HEIGHT: f32 = 1200.0;

#[derive(Debug, Default)]
pub struct SideTree {
    pub mode: SidebarMode,
    roots: Vec<(String, PathBuf)>,
    /// Subfolders of every folder listed so far, sorted by name.
    children: HashMap<PathBuf, Vec<Child>>,
    pending: HashSet<PathBuf>,
    expanded: HashSet<PathBuf>,
    selected: Option<PathBuf>,
    reveal: u64,
    /// The letters typed so far of a folder's name.
    typing: TypeAhead,
    rows: Vec<TreeRow>,
    paths: Vec<PathBuf>,
    /// The folder, listing and hidden setting the tree last followed, so it reacts only to a change.
    followed: Option<(PathBuf, u64, bool)>,
}

fn standard_roots() -> Vec<(String, PathBuf)> {
    let home = dirs::home_dir().map(|home| (tr("Home").to_owned(), home));
    let root = (tr("File System").to_owned(), crate::places::fs_root());
    home.into_iter().chain([root]).collect()
}

impl SideTree {
    pub fn new(mode: SidebarMode) -> Self {
        Self {
            mode,
            roots: standard_roots(),
            ..Self::default()
        }
    }

    /// Names Home and File System in the language set now.
    pub(crate) fn translate_roots(&mut self, hidden: bool) {
        for (name, path) in standard_roots() {
            if let Some(root) = self.roots.iter_mut().find(|root| root.1 == path) {
                root.0 = name;
            }
        }
        self.flatten(hidden);
    }

    /// Other roots than Home and File System, for the screens and tests that must not list the real disk.
    pub fn set_roots(&mut self, roots: Vec<(String, PathBuf)>) {
        self.roots = roots;
        self.children.clear();
        self.expanded.clear();
        self.followed = None;
    }

    /// The row of the next shown folder whose name starts with the letters typed so far.
    fn typed(&mut self, letter: char, at_ms: u64) -> Option<usize> {
        let current = self.selected_row();
        let rows = &self.rows;
        let starts = |row: usize, typed: &str| rows.get(row).is_some_and(|row| starts_with(&row.label, typed));
        self.typing.letter(letter, at_ms, rows.len(), current, starts)
    }

    pub fn rows(&self) -> &[TreeRow] {
        &self.rows
    }

    pub fn row_of(&self, path: &Path) -> Option<usize> {
        self.paths.iter().position(|p| p == path)
    }

    pub fn selected_row(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.paths.iter().position(|p| p == selected)
    }

    pub fn path_of(&self, row: usize) -> Option<&Path> {
        self.paths.get(row).map(PathBuf::as_path)
    }

    pub(crate) fn expand_row(&mut self, path: &Path, hidden: bool) -> Task<Msg> {
        let task = self.expand(path);
        self.flatten(hidden);
        task
    }

    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    fn list(&mut self, path: &Path) -> Task<Msg> {
        if !self.pending.insert(path.to_path_buf()) {
            return Task::none();
        }
        let path = path.to_path_buf();
        Task::run(move || {
            let children = list_subfolders(&path);
            Msg::Tree(TreeMsg::Listed(path, children))
        })
    }

    fn expand(&mut self, path: &Path) -> Task<Msg> {
        self.expanded.insert(path.to_path_buf());
        if self.children.contains_key(path) {
            Task::none()
        } else {
            self.list(path)
        }
    }

    /// Expands every folder from the root holding `current` down to its parent, lists what is missing and selects it.
    fn reveal_folder(&mut self, current: &Path) -> Task<Msg> {
        let Some(root) = self
            .roots
            .iter()
            .map(|(_, path)| path)
            .filter(|root| current.starts_with(root))
            .max_by_key(|root| root.components().count())
            .cloned()
        else {
            self.selected = None;
            return Task::none();
        };
        let mut jobs = Vec::new();
        let mut folder = root.clone();
        jobs.push(self.expand(&root));
        if let Ok(rest) = current.strip_prefix(&root) {
            let mut parts = rest.components().peekable();
            while let Some(part) = parts.next() {
                if parts.peek().is_none() {
                    break;
                }
                folder.push(part);
                jobs.push(self.expand(&folder));
            }
        }
        self.selected = Some(current.to_path_buf());
        self.reveal += 1;
        Task::batch(jobs)
    }

    /// Follows the active folder: reveals it when it changed, lists it again when it was reloaded.
    fn follow(&mut self, current: &Path, listing: u64, hidden: bool) -> Task<Msg> {
        if self.mode != SidebarMode::Tree {
            return Task::none();
        }
        let before = self.followed.replace((current.to_path_buf(), listing, hidden));
        let task = match &before {
            Some((folder, token, _))
                if folder == current && *token != listing && self.children.contains_key(current) =>
            {
                self.list(current)
            }
            Some((folder, ..)) if folder == current => Task::none(),
            _ => self.reveal_folder(current),
        };
        if before.as_ref() != self.followed.as_ref() {
            self.flatten(hidden);
        }
        task
    }

    fn flatten(&mut self, hidden: bool) {
        let mut rows = Vec::new();
        let mut paths = Vec::new();
        let mut stack: Vec<(String, PathBuf, usize)> = self
            .roots
            .iter()
            .rev()
            .map(|(name, path)| (name.clone(), path.clone(), 0))
            .collect();
        while let Some((label, path, depth)) = stack.pop() {
            let kids = self.children.get(&path);
            let expanded = self.expanded.contains(&path);
            let has_children = kids.is_none_or(|kids| kids.iter().any(|k| hidden || !k.hidden));
            if let (true, Some(kids)) = (expanded, kids) {
                stack.extend(
                    kids.iter()
                        .rev()
                        .filter(|k| hidden || !k.hidden)
                        .map(|k| (k.name.clone(), path.join(&k.name), depth + 1)),
                );
            }
            rows.push(TreeRow {
                id: path.to_string_lossy().into_owned(),
                label,
                depth,
                has_children,
                expanded: expanded && has_children,
            });
            paths.push(path);
        }
        self.rows = rows;
        self.paths = paths;
    }
}

fn list_subfolders(path: &Path) -> Option<Vec<Child>> {
    let mut children: Vec<Child> = std::fs::read_dir(path)
        .ok()?
        .flatten()
        .filter(|entry| {
            entry.file_type().is_ok_and(|t| {
                t.is_dir() || (t.is_symlink() && std::fs::metadata(entry.path()).is_ok_and(|m| m.is_dir()))
            })
        })
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            Child {
                folded: crate::natural::fold(&name),
                hidden: name.starts_with('.'),
                name,
            }
        })
        .collect();
    children.sort_by(|a, b| crate::natural::cmp(&a.folded, &b.folded, &a.name, &b.name));
    Some(children)
}

/// `tree` without its frame, its rows clear on the sidebar like the places; the current folder keeps its fill.
fn on_the_sidebar(tree: Element<Msg>) -> Element<Msg> {
    fn clear_rows(node: &mut Node) {
        if node.role == Role::TreeItem {
            node.style.fill = Some(crate::palette::sidebar_entry_fill(node.state.selected));
            node.style.radius = Some(Token::new(radius::SM));
        } else {
            node.children.iter_mut().for_each(clear_rows);
        }
    }
    tree.map_node(|mut node| {
        node.style.fill = None;
        node.style.border = None;
        node.children.iter_mut().for_each(clear_rows);
        node
    })
}

impl FileManager {
    /// Called after every message: keeps the tree on the active folder.
    pub(crate) fn follow_tree(&mut self) -> Task<Msg> {
        let (current, token) = (self.tab().current.clone(), self.tab().listing_token);
        let hidden = self.show_hidden;
        self.side_tree.follow(&current, token, hidden)
    }

    pub(crate) fn apply_tree(&mut self, msg: TreeMsg) -> Task<Msg> {
        let hidden = self.show_hidden;
        let tree = &mut self.side_tree;
        match msg {
            TreeMsg::Mode(mode) => {
                tree.mode = mode;
                tree.followed = None;
                self.persist();
                return self.follow_tree();
            }
            TreeMsg::Menu { row, at } => {
                self.tree_menu(row, at);
                return self.find_menu_icons();
            }
            TreeMsg::DropHover(path, over) => return self.tree_drop_hover(path, over),
            TreeMsg::Spring(path) => return self.tree_spring(&path),
            TreeMsg::Listed(path, children) => {
                tree.pending.remove(&path);
                tree.children.insert(path, children.unwrap_or_default());
                tree.flatten(hidden);
            }
            TreeMsg::Input(input) => {
                let index = match input {
                    TreeInput::Select(index) | TreeInput::Toggle(index) | TreeInput::Activate(index) => index,
                    TreeInput::Letter { letter, at_ms } => match tree.typed(letter, at_ms) {
                        Some(index) => index,
                        None => return Task::none(),
                    },
                };
                let Some(path) = tree.paths.get(index).cloned() else {
                    return Task::none();
                };
                if let TreeInput::Toggle(_) = input {
                    let task = if tree.expanded.remove(&path) {
                        if tree
                            .selected
                            .as_ref()
                            .is_some_and(|s| s != &path && s.starts_with(&path))
                        {
                            tree.selected = Some(path);
                            tree.reveal += 1;
                        }
                        Task::none()
                    } else {
                        tree.expand(&path)
                    };
                    tree.flatten(hidden);
                    return task;
                }
                let expand = match input {
                    TreeInput::Activate(_) => tree.expand(&path),
                    _ => Task::none(),
                };
                tree.selected = Some(path.clone());
                if matches!(input, TreeInput::Letter { .. }) {
                    tree.reveal += 1;
                }
                tree.flatten(hidden);
                if path == self.tab().current {
                    return expand;
                }
                return Task::batch([expand, self.tab_mut().navigate(path, true)]);
            }
        }
        Task::none()
    }

    pub(crate) fn sidebar_modes(&self, cx: &ViewCx) -> Element<Msg> {
        let buttons = SidebarMode::ALL.iter().enumerate().map(|(i, &mode)| {
            let b = button(cx, format!("{MODES_KEY}-{i}"), mode.label()).ellipsis();
            let b = if self.side_tree.mode == mode {
                b.secondary()
            } else {
                b.ghost()
            };
            crate::view::fill(b.on_press(Msg::Tree(TreeMsg::Mode(mode))))
        });
        row(cx, MODES_KEY, Space::Xs, buttons)
    }

    /// A place's own icon (home, documents, ...) for its folder, the plain folder for the others.
    pub(crate) fn place_icon(&self, path: &Path) -> &'static str {
        self.places
            .iter()
            .find(|place| place.path == path)
            .map_or(FOLDER_ICON, |place| place.icon)
    }

    /// The tree filling the sidebar column `places` below the mode switch.
    pub(crate) fn tree_sidebar(&self, cx: &ViewCx) -> Element<Msg> {
        let tree = &self.side_tree;
        let gap = cx.space(Space::Xs);
        let height = match (cx.size(crate::view::BODY_KEY), cx.size(MODES_KEY)) {
            (Some(all), Some(modes)) => (all.height - modes.height - gap).max(TREE_ROW),
            _ => FALLBACK_HEIGHT,
        };
        let deepest = tree.rows.iter().map(|row| row.depth).max().unwrap_or(0).max(1) as f32;
        // zelazo keeps a row at least as wide as its indent, so deep rows would stick out of a narrow sidebar.
        let room = (self.sidebar_px - MARK_AND_LABEL).max(0.0) / deepest;
        let indent = cx.controls().tree_indent.min(room).max(MIN_INDENT);
        let view = tree_view(cx, TREE_KEY, tr("Folders"), tree.rows(), height)
            .row_height(TREE_ROW)
            .indent(indent)
            .selected(tree.selected_row())
            .reveal_selected(tree.reveal)
            .build_icons(
                |index, _| {
                    let folder = tree.path_of(index).unwrap_or(Path::new(""));
                    let icon = self.folder_icon(format!("{TREE_KEY}-icon-{index}"), folder, TREE_ICON);
                    // the tree puts no gap between the icon and the label
                    Some(
                        Element::container(format!("{TREE_KEY}-iconbox-{index}"))
                            .layout(LayoutStyle {
                                padding: Edges {
                                    right: cx.space(Space::Xs),
                                    ..Edges::all(0.0)
                                },
                                ..LayoutStyle::default()
                            })
                            .child(icon),
                    )
                },
                |input| Msg::Tree(TreeMsg::Input(input)),
            );
        // Filling the column keeps the frame right before the sidebar's height was measured; `height` then only
        // decides how many rows are built.
        self.tree_with_targets(cx, on_the_sidebar(view))
    }
}
