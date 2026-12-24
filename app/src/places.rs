use std::path::{Path, PathBuf};

use mykrut_core::disk_space::DiskSpace;
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::{Dimension, Edges, FlexDirection, LayoutStyle, Node, Overflow, TextAlign, Token, tokens::typography},
    widgets::{button, column, muted, row},
};

use crate::{
    devices::{Device, DeviceKind},
    i18n::tr,
    icons,
    model::{FileManager, Msg},
    palette::{SIDEBAR, sidebar_entry_fill},
    search::Collection,
    side_menu::{DeviceCommand, SideEntry},
    view::{fill, fixed},
};

/// Keeps the eject buttons and usage bars clear of the scroll bar drawn over the right edge.
const SCROLL_BAR_ROOM: f32 = zelazo::layout::SCROLL_BAR + 6.0;

/// A place is as high as a row of the file list, so the names on both sides of the divider keep one rhythm.
pub const ENTRY_HEIGHT: f32 = crate::view::ROW_HEIGHT;
const ENTRY_PADDING_Y: f32 = 3.0;
const ENTRY_GAP: f32 = 2.0;
const TITLE_TOP: f32 = 8.0;
pub const PLACE_ICON: u32 = 20;

/// `node` (a button) in the look of a place.
pub fn as_entry(cx: &ViewCx, mut node: Node, active: bool) -> Node {
    node.state.selected = active;
    node.style.fill = Some(sidebar_entry_fill(active));
    node.layout.min_size.height = Dimension::Px(ENTRY_HEIGHT);
    node.layout.padding = Edges::symmetric(ENTRY_PADDING_Y, cx.space(Space::Sm));
    node
}

/// The heading of a group of places, over the icons of the group.
fn section_title(cx: &ViewCx, key: &str, title: &str) -> Element<Msg> {
    muted(key, title.to_owned()).map_node(|mut node| {
        node.style.typography = Some(Token::new(typography::CAPTION));
        node.layout.padding = Edges {
            top: TITLE_TOP,
            ..Edges::symmetric(ENTRY_GAP, cx.space(Space::Sm))
        };
        node
    })
}

const TRASH_ICON: &str = "trash";
/// The trash place while the trash holds something, like `user-trash-full` in Nautilus and Nemo.
const TRASH_FULL_ICON: &str = "trash-full";
const RECENT_ICON: &str = "recent";
/// Sidebar key index of the Recent entry (places count from 0, bookmarks from 1000, servers and network near 1500).
const RECENT_PLACE: usize = 1497;
const STARRED_ICON: &str = "starred";
const STARRED_PLACE: usize = 1496;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
    pub icon: &'static str,
}

/// Home, the XDG user directories that exist, the trash and the filesystem root.
pub fn standard_places() -> Vec<Place> {
    let candidates = [
        (tr("Home"), dirs::home_dir(), "folder-home"),
        (tr("Desktop"), dirs::desktop_dir(), "folder-desktop"),
        (tr("Documents"), dirs::document_dir(), "folder-documents"),
        (tr("Downloads"), dirs::download_dir(), "folder-downloads"),
        (tr("Music"), dirs::audio_dir(), "folder-music"),
        (tr("Pictures"), dirs::picture_dir(), "folder-pictures"),
        (tr("Videos"), dirs::video_dir(), "folder-videos"),
    ];
    let mut places: Vec<Place> = candidates
        .into_iter()
        .filter_map(|(name, path, icon)| {
            Some(Place {
                name: name.to_owned(),
                path: path.filter(|p| p.is_dir())?,
                icon,
            })
        })
        .collect();
    if let Some(trash) = mykrut_core::trash_io::trash_files_dir() {
        places.push(Place {
            name: tr("Trash").to_owned(),
            path: trash,
            icon: TRASH_ICON,
        });
    }
    places.push(Place {
        name: tr("File System").to_owned(),
        path: fs_root(),
        icon: "folder",
    });
    places
}

/// Whether the home trash holds anything (the trash cans of other volumes are not looked at: this runs on a timer).
pub fn trash_has_items() -> bool {
    mykrut_core::trash_io::trash_files_dir()
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .is_some_and(|mut entries| entries.next().is_some())
}

/// The root of the file system, or of the sandbox in mock mode.
pub fn fs_root() -> PathBuf {
    crate::mock::root().map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

pub fn root_space() -> Option<DiskSpace> {
    mykrut_core::disk_space::query(&fs_root()).filter(|s| s.total > 0)
}

/// The sidebar column, with the places or the folder tree.
pub const SIDEBAR_KEY: &str = "sidebar";
/// What scrolls in the sidebar: the entries, or the tree.
pub const PLACES_KEY: &str = "places";

/// One click must not flood the desktop with windows.
const MAX_NEW_WINDOWS: usize = 8;

/// The icon of a sidebar entry; only folders have a look of their own.
pub(crate) struct PlaceIcon<'a> {
    pub(crate) name: &'a str,
    pub(crate) look: icons::Look<'a>,
}

impl<'a> From<&'a str> for PlaceIcon<'a> {
    fn from(name: &'a str) -> Self {
        Self {
            name,
            look: icons::Look::default(),
        }
    }
}

impl FileManager {
    /// Sidebar entry `index` showing where it leads on hover: a long label is cut, and two bookmarks may share a name.
    pub(crate) fn place_tip(&self, cx: &ViewCx, index: usize, entry: Element<Msg>, path: &Path) -> Element<Msg> {
        let home = dirs::home_dir();
        let text = crate::location_column::home_text(path, home.as_deref());
        self.hint(cx, &format!("place-{index}"), entry, text)
    }

    pub(crate) fn place_button<'a>(
        cx: &ViewCx,
        index: usize,
        name: &str,
        icon: impl Into<PlaceIcon<'a>>,
        active: bool,
        press: Msg,
        context: Option<SideEntry>,
    ) -> Element<Msg> {
        let key = format!("place-{index}");
        let icon = icon.into();
        let b = button(cx, &key, name.to_owned())
            .align(TextAlign::Start)
            .ellipsis()
            .ghost();
        let middle = match &press {
            Msg::Go(path) => Some(Msg::OpenInBackgroundTab(path.clone())),
            _ => None,
        };
        let b = b
            .with_icon(icons::folder(format!("{key}-icon"), icon.name, icon.look, PLACE_ICON))
            .on_press(press)
            .map_node(|node| as_entry(cx, node, active));
        let b = match middle {
            Some(msg) => b.on_middle_press(move |_| msg.clone()),
            None => b,
        };
        match context {
            Some(entry) => b.on_context_menu(move |p| Msg::SideMenu(p.window_x, p.window_y, entry.clone())),
            None => b,
        }
    }

    fn device_item(&self, cx: &ViewCx, i: usize, d: &Device, current: &std::path::Path) -> Element<Msg> {
        let active = self.collection().is_none() && d.mount.as_deref().is_some_and(|m| current.starts_with(m));
        let entry = SideEntry::Device(d.device.clone());
        let menu_open = self.side_menu_open(&entry);
        let main = Self::place_button(
            cx,
            2000 + i,
            &d.name,
            d.icon.name(),
            active,
            Msg::OpenDevice(i),
            Some(entry),
        );
        let main = crate::place_drop::landing_border(main, menu_open);
        let main = match d.space {
            Some(space) => crate::usage_bar::with_usage(main, &format!("device-{i}-usage"), space),
            None => main,
        };
        let main = match &d.mount {
            Some(mount) => self.place_tip(cx, 2000 + i, self.drop_spot(main, mount), mount),
            None => self.hint(cx, &format!("place-{}", 2000 + i), main, d.name.clone()),
        };
        let mut line = vec![fill(main)];
        if let Some(command) = DeviceCommand::main(d) {
            let (key, icon) = command.button();
            line.push(self.icon_button(
                cx,
                &format!("{key}-{i}"),
                icon,
                tr(command.label()),
                true,
                command.message(i),
            ));
        }
        row(cx, &format!("device-{i}"), Space::Xs, line)
    }

    pub(crate) fn sidebar(&self, cx: &ViewCx) -> Element<Msg> {
        let current = &self.tab().current;
        let collection = self.collection();
        if self.side_tree.mode == crate::side_tree::SidebarMode::Tree {
            let tree = column(cx, PLACES_KEY, Space::Xs, [self.tree_sidebar(cx)]);
            let tree = crate::palette::surface(tree, SIDEBAR, Edges::all(cx.space(Space::Sm)));
            return self.sidebar_frame(cx, tree, Overflow::Clip);
        }
        let mut items: Vec<Element<Msg>> = Vec::new();
        let root = fs_root();
        for (i, p) in self.places.iter().enumerate() {
            let entry = if p.icon == TRASH_ICON {
                SideEntry::Trash(p.path.clone())
            } else {
                SideEntry::Place(p.path.clone())
            };
            let menu_open = self.side_menu_open(&entry);
            let place = Self::place_button(
                cx,
                i,
                &p.name,
                PlaceIcon {
                    name: if p.icon == TRASH_ICON && self.trash_full {
                        TRASH_FULL_ICON
                    } else {
                        p.icon
                    },
                    look: self.folder_look(&p.path),
                },
                &p.path == current && collection.is_none(),
                Msg::Go(p.path.clone()),
                Some(entry),
            );
            let place = crate::place_drop::landing_border(place, menu_open);
            let place = match self.root_space {
                Some(space) if p.path == root => crate::usage_bar::with_usage(place, "root-usage", space),
                _ => place,
            };
            let place = self.drop_spot(place, &p.path);
            // the trash folder's real path says nothing to the user
            items.push(if p.icon == TRASH_ICON {
                place
            } else {
                self.place_tip(cx, i, place, &p.path)
            });
            if i == 0 {
                for (key, name, icon, kind, msg) in [
                    (
                        RECENT_PLACE,
                        tr("Recent"),
                        RECENT_ICON,
                        Collection::Recent,
                        Msg::ShowRecent,
                    ),
                    (
                        STARRED_PLACE,
                        tr("Starred"),
                        STARRED_ICON,
                        Collection::Starred,
                        Msg::ShowStarred,
                    ),
                ] {
                    items.push(Self::place_button(
                        cx,
                        key,
                        name,
                        icon,
                        collection == Some(kind),
                        msg,
                        None,
                    ));
                }
            }
        }
        let dragging_folders = self.dragging_folders();
        let gtk_bookmarks = self.gtk_bookmark_items(cx);
        if !self.bookmarks.entries.is_empty() || !gtk_bookmarks.is_empty() || dragging_folders {
            items.push(section_title(cx, "bookmarks-title", tr("Bookmarks")));
            if dragging_folders {
                items.push(self.new_bookmark_slot(cx));
            }
            for (i, b) in self.bookmarks.entries.iter().enumerate() {
                let path = PathBuf::from(&b.path);
                let entry = SideEntry::Bookmark(path.clone());
                let menu_open = self.side_menu_open(&entry);
                let bookmark = Self::place_button(
                    cx,
                    crate::bookmark_drag::FIRST_BOOKMARK_PLACE + i,
                    &b.name,
                    PlaceIcon {
                        name: "folder",
                        look: self.folder_look(&path),
                    },
                    &path == current && collection.is_none(),
                    Msg::Go(path.clone()),
                    Some(entry),
                );
                let bookmark = crate::place_drop::landing_border(bookmark, menu_open);
                let bookmark = self.draggable_bookmark(cx, i, self.drop_spot(bookmark, &path));
                items.push(self.place_tip(cx, crate::bookmark_drag::FIRST_BOOKMARK_PLACE + i, bookmark, &path));
            }
            items.extend(gtk_bookmarks);
        }
        items.push(section_title(cx, "servers-title", tr("Servers")));
        for (i, server) in self.servers.entries.iter().enumerate() {
            let side = SideEntry::Server(server.uri.clone());
            let menu_open = self.side_menu_open(&side);
            let entry = Self::place_button(
                cx,
                1500 + i,
                &server.name,
                crate::servers::scheme_icon(&server.uri),
                false,
                Msg::RemoteOpen(server.uri.clone()),
                Some(side),
            );
            let entry = crate::place_drop::landing_border(entry, menu_open);
            items.push(self.hint(cx, &format!("place-{}", 1500 + i), entry, server.uri.clone()));
        }
        items.push(Self::place_button(
            cx,
            1498,
            tr("Network"),
            "server",
            false,
            Msg::StartNetwork,
            None,
        ));
        items.push(Self::place_button(
            cx,
            1499,
            tr("Connect to server..."),
            "server",
            false,
            Msg::StartConnect,
            None,
        ));
        for (title_key, title, kinds) in [
            ("computer-title", tr("Computer"), [DeviceKind::Internal].as_slice()),
            (
                "devices-title",
                tr("Devices"),
                [DeviceKind::Removable, DeviceKind::Network].as_slice(),
            ),
        ] {
            let mut shown = self
                .devices
                .iter()
                .enumerate()
                .filter(|(_, d)| kinds.contains(&d.kind))
                .peekable();
            if shown.peek().is_some() {
                items.push(section_title(cx, title_key, title));
            }
            items.extend(shown.map(|(i, d)| self.device_item(cx, i, d, current)));
        }
        let list = column(cx, PLACES_KEY, Space::Xs, items);
        let list = crate::palette::surface(list, SIDEBAR, Edges::all(cx.space(Space::Sm))).map_node(|mut node| {
            node.layout.padding.right = SCROLL_BAR_ROOM;
            node.layout.gap = ENTRY_GAP;
            node
        });
        self.sidebar_frame(cx, list, Overflow::Scroll)
    }

    /// The sidebar column: `content` above the switch of its modes, which stays at the bottom as in Nemo.
    fn sidebar_frame(&self, cx: &ViewCx, content: Element<Msg>, overflow: Overflow) -> Element<Msg> {
        let content = fill(content).map_node(|mut node| {
            node.layout.overflow_y = overflow;
            node
        });
        let sidebar = Element::container(SIDEBAR_KEY)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(content)
            .child(self.sidebar_modes(cx));
        crate::palette::surface(sidebar, SIDEBAR, Edges::all(0.0)).map_node(|mut node| {
            node.layout.size = fixed(self.sidebar_px).size;
            node.layout.size.height = Dimension::Percent(100.0);
            node.layout.shrink = 0.0;
            node.layout.overflow_y = Overflow::Clip;
            node
        })
    }

    pub(crate) fn apply_places(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::AddBookmark => {
                let tab = self.tab();
                let target = match tab.selected_entries().as_slice() {
                    [entry] if entry.is_dir() => entry.path.clone(),
                    _ => tab.current.clone(),
                };
                self.bookmark_folder(&target);
            }
            Msg::RemoveBookmark(path) => {
                self.bookmarks.remove_by_path(&path.display().to_string());
                self.save_bookmarks();
            }
            Msg::OpenInNewTab => {
                let folders = self.selected_folders();
                let mut loads = Vec::new();
                for path in folders {
                    self.new_tab();
                    loads.push(self.tab_mut().navigate(path, false));
                }
                return Task::batch(loads);
            }
            Msg::OpenInNewWindow => {
                self.menu = None;
                let mut folders = self.selected_folders();
                if folders.is_empty() {
                    folders.push(self.tab().current.clone());
                }
                folders.truncate(MAX_NEW_WINDOWS);
                let opened = folders.iter().filter(|f| crate::spawn::open_window(f)).count();
                if opened < folders.len() {
                    self.status_note = Some(tr("Could not open a new window").to_owned());
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// The selected items when every one of them is a folder, else none.
    pub(crate) fn selected_folders(&self) -> Vec<PathBuf> {
        let selected = self.tab().selected_entries();
        if selected.iter().all(|e| e.is_dir()) {
            selected.iter().map(|e| e.path.clone()).collect()
        } else {
            Vec::new()
        }
    }

    pub(crate) fn bookmark_folder(&mut self, target: &Path) {
        let name = target
            .file_name()
            .map_or_else(|| "/".to_owned(), |n| n.to_string_lossy().into_owned());
        self.bookmarks.upsert(&name, target);
        self.save_bookmarks();
        self.status_note = Some(crate::i18n::trf("Bookmarked {name}", &[("name", &name)]));
    }

    pub(crate) fn save_bookmarks(&self) {
        if let Err(e) = crate::bookmarks::save(&self.bookmarks) {
            tracing::warn!(error = %e, "could not save bookmarks");
        }
    }
}
