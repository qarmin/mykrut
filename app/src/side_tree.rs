//! The folder tree the sidebar shows instead of the places (Nemo's Tree sidebar): Home and File System as roots,
//! subfolders listed on workers when a folder is expanded, the current folder revealed and selected.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    time::Duration,
};

use zelazo::{
    app::Task,
    behavior::{TypeAhead, starts_with},
    widgets::{TreeInput, TreeRow},
};

use crate::{
    devices::{Device, DeviceIcon},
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
    pub const ALL: [Self; 2] = [Self::Places, Self::Tree];

    pub fn label(self) -> &'static str {
        match self {
            Self::Places => tr("Places"),
            Self::Tree => tr("Tree"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Places => "location",
            Self::Tree => "folder-tree",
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
    /// Something was made, removed or renamed in a watched folder.
    Changed(PathBuf),
    /// The changed folders are to be read again.
    ReadChanged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    name: OsString,
    label: String,
    folded: Box<str>,
    hidden: bool,
}

pub const TREE_KEY: &str = "side-tree";
pub const TREE_ROW: f32 = crate::places::ENTRY_HEIGHT;
/// The switch between the places and the tree at the bottom of the sidebar.
pub const MODES_KEY: &str = "sidebar-modes";
/// Changes that come together are read once.
const CHANGES_TIMER: &str = "tree-changes";
const CHANGES_TOGETHER: Duration = Duration::from_millis(300);

#[derive(Debug, Default)]
pub struct SideTree {
    pub mode: SidebarMode,
    roots: Vec<(String, PathBuf)>,
    /// The mounted devices, roots after the standard ones.
    devices: Vec<TreeDevice>,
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
    changed: BTreeSet<PathBuf>,
    /// Other folders may be expanded than the watcher knows of.
    unwatched: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TreeDevice {
    name: String,
    mount: PathBuf,
    icon: DeviceIcon,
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

    /// The mounted ones of `devices` become roots, except those that are one already.
    fn set_devices(&mut self, devices: &[Device], hidden: bool) {
        let mounted = devices.iter().filter_map(|device| {
            let mount = device.mount.clone()?;
            (!self.roots.iter().any(|(_, root)| *root == mount)).then(|| TreeDevice {
                name: device.name.clone(),
                mount,
                icon: device.icon,
            })
        });
        let mounted: Vec<_> = mounted.collect();
        if mounted != self.devices {
            self.devices = mounted;
            self.flatten(hidden);
        }
    }

    fn all_roots(&self) -> impl DoubleEndedIterator<Item = (&str, &Path)> {
        let devices = self.devices.iter().map(|d| (d.name.as_str(), d.mount.as_path()));
        let own = self.roots.iter().map(|(name, path)| (name.as_str(), path.as_path()));
        own.chain(devices)
    }

    /// The expanded folders whose changes show in the tree.
    pub fn to_watch(&self) -> impl Iterator<Item = &PathBuf> {
        let shown = (self.mode == SidebarMode::Tree).then_some(&self.paths);
        shown.into_iter().flatten().filter(|path| self.expanded.contains(*path))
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

    /// Changes when the selected row is to be scrolled to.
    pub fn reveal(&self) -> u64 {
        self.reveal
    }

    /// The icon of the device mounted at `folder`.
    pub fn device_icon(&self, folder: &Path) -> Option<DeviceIcon> {
        let device = self.devices.iter().find(|device| device.mount == folder)?;
        Some(device.icon)
    }

    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    fn list(&mut self, path: &Path) -> Task<Msg> {
        if !self.pending.insert(path.to_path_buf()) {
            return Task::none();
        }
        crate::apart::run(path.to_path_buf(), |path| {
            Msg::Tree(TreeMsg::Listed(path.to_path_buf(), list_subfolders(path)))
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
            .all_roots()
            .map(|(_, path)| path)
            .filter(|root| current.starts_with(root))
            .max_by_key(|root| root.components().count())
            .map(Path::to_path_buf)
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

    /// Follows the active folder: reveals it when it changed, lists it again when it was reloaded. `None` while a
    /// list of files from many folders is shown, which is no place in the tree.
    fn follow(&mut self, current: Option<&Path>, listing: u64, hidden: bool) -> Task<Msg> {
        if self.mode != SidebarMode::Tree {
            return Task::none();
        }
        let Some(current) = current else {
            self.selected = None;
            if self.followed.take().is_some() {
                self.flatten(hidden);
            }
            return Task::none();
        };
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
            .all_roots()
            .rev()
            .map(|(name, path)| (name.to_owned(), path.to_path_buf(), 0))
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
                        .map(|k| (k.label.clone(), path.join(&k.name), depth + 1)),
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
        self.unwatched = true;
    }

    /// The subfolders of `folder` as they are now; what was known below one that is gone would show again under a new
    /// one of the same name.
    fn listed(&mut self, folder: PathBuf, children: Vec<Child>) {
        let names: HashSet<&OsStr> = children.iter().map(|child| child.name.as_os_str()).collect();
        let roots = self.all_roots().map(|(_, root)| root);
        // Home lies below File System, and stays whatever is read there
        let inner: Vec<PathBuf> = roots
            .filter(|root| *root != folder && root.starts_with(&folder))
            .map(Path::to_path_buf)
            .collect();
        let stays = |path: &PathBuf| {
            let below = path.strip_prefix(&folder).ok().and_then(|rest| rest.iter().next());
            below.is_none_or(|first| names.contains(first)) || inner.iter().any(|root| path.starts_with(root))
        };
        self.expanded.retain(stays);
        self.children.retain(|path, _| stays(path));
        self.children.insert(folder, children);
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
            let name = entry.file_name();
            let label = name.to_string_lossy().into_owned();
            Child {
                folded: crate::natural::fold(&label),
                hidden: label.starts_with('.'),
                label,
                name,
            }
        })
        .collect();
    children.sort_by(|a, b| crate::natural::cmp(&a.folded, &b.folded, &a.label, &b.label));
    Some(children)
}

impl FileManager {
    /// Called after every message: keeps the tree on the active folder.
    pub(crate) fn follow_tree(&mut self) -> Task<Msg> {
        let (tab, hidden) = (self.tabs.get(self.active), self.show_hidden);
        let Some(tab) = tab else {
            return Task::none();
        };
        let current = tab.collection().is_none().then_some(tab.current.as_path());
        let task = self.side_tree.follow(current, tab.listing_token, hidden);
        if std::mem::take(&mut self.side_tree.unwatched) {
            self.sync_watch();
        }
        task
    }

    pub(crate) fn tree_devices(&mut self) {
        self.side_tree.set_devices(&self.devices, self.show_hidden);
    }

    /// The tree's own part of the folders the watcher reports; the open folder is read again with its files.
    fn read_changed(&mut self) -> Task<Msg> {
        let open = self.tab().current.clone();
        let tree = &mut self.side_tree;
        let watched: HashSet<PathBuf> = tree.to_watch().cloned().collect();
        let changed = std::mem::take(&mut tree.changed).into_iter();
        let changed = changed.filter(|path| *path != open && watched.contains(path));
        let (busy, ready): (BTreeSet<_>, _) = changed.partition(|path| tree.pending.contains(path));
        let mut tasks: Vec<_> = ready.iter().map(|path| tree.list(path)).collect();
        if !busy.is_empty() {
            tree.changed = busy;
            tasks.push(Task::timer(
                CHANGES_TIMER,
                CHANGES_TOGETHER,
                Msg::Tree(TreeMsg::ReadChanged),
            ));
        }
        Task::batch(tasks)
    }

    pub(crate) fn apply_tree(&mut self, msg: TreeMsg) -> Task<Msg> {
        let hidden = self.show_hidden;
        let tree = &mut self.side_tree;
        match msg {
            TreeMsg::Mode(mode) => {
                tree.mode = mode;
                tree.followed = None;
                tree.unwatched = true;
                self.persist();
                return self.follow_tree();
            }
            TreeMsg::Menu { row, at } => {
                self.tree_menu(row, at);
                return self.find_menu_icons();
            }
            TreeMsg::Listed(path, children) => {
                tree.pending.remove(&path);
                tree.listed(path, children.unwrap_or_default());
                tree.flatten(hidden);
            }
            TreeMsg::Changed(folder) => {
                if self.auto_refresh && tree.to_watch().any(|path| *path == folder) {
                    let scheduled = !tree.changed.is_empty();
                    tree.changed.insert(folder);
                    if !scheduled {
                        let read = Msg::Tree(TreeMsg::ReadChanged);
                        return Task::timer(CHANGES_TIMER, CHANGES_TOGETHER, read);
                    }
                }
                return Task::keep_view();
            }
            TreeMsg::ReadChanged => return self.read_changed(),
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
                        // read again: nothing told of changes while it was folded
                        tree.expanded.insert(path.clone());
                        tree.list(&path)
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
                if path == self.tab().current && self.collection().is_none() {
                    return expand;
                }
                return Task::batch([expand, self.tab_mut().navigate(path, true)]);
            }
        }
        Task::none()
    }
}
