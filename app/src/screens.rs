//! Registry of named application states (`mykrut --screen ID --png FILE`): every state worth looking at can be rendered
//! without a window, on the mock sandbox tree, and is checked by the tests in `tests_screens.rs`.

use std::{path::Path, time::Duration};

use mykrut_core::Op;
use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
    widgets::DropdownInput,
};

use crate::{
    model::{Dialog, FileManager, Msg},
    network::{NetworkHost, NetworkState},
    settings_ui::SettingsPage,
    transfer::{ProgressView, Transfer},
};

/// States that normally last a moment or need a failing service; set directly so a screenshot can show them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    Loading,
    Error(String),
    Transfer(ProgressView),
    Network(Vec<NetworkHost>),
    /// Finished transfers as if they had run.
    History(Vec<crate::transfer::Finished>),
    /// The icon style without saving it, so the screens rendered after this one keep the saved style.
    IconStyle(crate::icons::IconStyle),
    /// The language without saving it, for the same reason.
    Language(crate::i18n::Language),
    /// The folder tree in the sidebar over these roots, without saving the mode.
    SidebarTree(Vec<(String, std::path::PathBuf)>),
    /// The sidebar shown or hidden without saving it.
    Sidebar(bool),
    /// Scripts from this folder instead of the user's.
    ScriptsDir(std::path::PathBuf),
    /// A finished rename of this file, offered for undo in the status bar.
    UndoOffer(std::path::PathBuf),
}

/// Bytes per second the progress screen shows, so its speed and time left are visible.
const PREVIEW_SPEED: f64 = 3_000_000.0;

pub mod id {
    pub const LIST: &str = "list";
    pub const GRID: &str = "grid";
    pub const EMPTY: &str = "empty";
    pub const LOADING: &str = "loading";
    pub const ERROR: &str = "error";
    pub const TRASH: &str = "trash";
    pub const SPLIT: &str = "split";
    pub const LIGHT: &str = "light";
    pub const DEVICES: &str = "devices";
    pub const CONTEXT_MENU: &str = "context-menu";
    pub const SORT_SUBMENU: &str = "sort-submenu";
    pub const OPEN_WITH_SUBMENU: &str = "open-with-submenu";
    pub const SCRIPTS_SUBMENU: &str = "scripts-submenu";
    pub const CRUMB_MENU: &str = "crumb-menu";
    pub const NO_SIDEBAR: &str = "no-sidebar";
    pub const UNDO_OFFER: &str = "undo-offer";
    pub const NEW_FOLDER: &str = "new-folder";
    pub const SELECT_PATTERN: &str = "select-pattern";
    pub const RECENT: &str = "recent";
    pub const SEARCH_FILTERS: &str = "search-filters";
    pub const RENAME: &str = "rename";
    pub const DELETE: &str = "delete";
    pub const EMPTY_TRASH: &str = "empty-trash";
    pub const BULK_RENAME: &str = "bulk-rename";
    pub const COMPRESS: &str = "compress";
    pub const PASSWORD: &str = "password";
    pub const NETWORK: &str = "network";
    pub const UNLOCK: &str = "unlock";
    pub const PROPERTIES: &str = "properties";
    pub const SETTINGS: &str = "settings";
    pub const SETTINGS_VIEWS: &str = "settings-views";
    pub const SETTINGS_BEHAVIOR: &str = "settings-behavior";
    pub const RUN_SCRIPT: &str = "run-script";
    pub const OPEN_WITH: &str = "open-with";
    pub const CONFLICT: &str = "conflict";
    pub const PROGRESS: &str = "progress";
    pub const CONNECT: &str = "connect";
    pub const SYSTEM_ICONS: &str = "system-icons";
    pub const TRANSFER_HISTORY: &str = "transfer-history";
    pub const MENU_BAR: &str = "menu-bar";
    pub const COMPACT: &str = "compact";
    pub const COPY_TO: &str = "copy-to";
    pub const COPY_TO_NEW: &str = "copy-to-new";
    pub const DROP_PLACE: &str = "drop-place";
    pub const BOOKMARK_MENU: &str = "bookmark-menu";
    pub const RENAME_BOOKMARK: &str = "rename-bookmark";
    pub const PROPERTIES_PERMISSIONS: &str = "properties-permissions";
    pub const PROPERTIES_OPEN_WITH: &str = "properties-open-with";
    pub const PROPERTIES_CHECKSUM: &str = "properties-checksum";
    pub const BULK_REPLACE: &str = "bulk-replace";
    pub const BULK_CASE: &str = "bulk-case";
    pub const SIDE_TREE: &str = "side-tree";
    pub const SIDE_TREE_MENU: &str = "side-tree-menu";
    pub const SIDE_TREE_DROP: &str = "side-tree-drop";
    pub const RECENT_MENU: &str = "recent-menu";
    pub const SETTINGS_SHORTCUTS: &str = "settings-shortcuts";
    pub const EXTRACT_TO: &str = "extract-to";
    pub const LIST_COLUMNS: &str = "list-columns";
    pub const LIST_STAR_COLUMN: &str = "list-star-column";
    pub const HEADER_MENU: &str = "header-menu";
    pub const PROPERTIES_FOLDER_PERMISSIONS: &str = "properties-folder-permissions";
    pub const WINDOW_FRAME: &str = "window-frame";
    pub const STARRED: &str = "starred";
    pub const NEW_FOLDER_WITH: &str = "new-folder-with";
    pub const PROPERTIES_MULTI_PERMISSIONS: &str = "properties-multi-permissions";
    pub const GRID_STARRED: &str = "grid-starred";
    pub const DETAILS_PANE: &str = "details-pane";
    pub const DETAILS_IMAGE: &str = "details-image";
}

pub struct Screen {
    pub id: &'static str,
    pub about: &'static str,
    pub(crate) build: fn(&mut Harness<FileManager>, &Path),
}

impl Screen {
    pub fn show(&self, h: &mut Harness<FileManager>, home: &Path) {
        (self.build)(h, home);
        h.settle();
        h.wait_until(WAIT, |app| app.counts_pending() == 0);
        h.settle();
    }
}

/// Every registered screen.
pub fn all() -> impl Iterator<Item = &'static Screen> {
    BASE.iter()
        .chain(crate::screens_more::MORE)
        .chain(crate::screens_i18n::LOCALIZED)
        .chain(crate::screens_tabs::TABS_SCREENS)
        .chain(crate::screens_sidebar::SIDEBAR_SCREENS)
}

pub fn find(id: &str) -> Option<&'static Screen> {
    all().find(|screen| screen.id == id)
}

pub fn catalog() -> String {
    all()
        .map(|screen| format!("  {:<14} {}", screen.id, screen.about))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) const WAIT: Duration = Duration::from_secs(10);

pub(crate) fn go(h: &mut Harness<FileManager>, path: &Path) {
    h.send(Msg::Go(path.to_path_buf()));
    h.wait_until(WAIT, |app| !app.tab().loading);
}

pub(crate) fn select(h: &mut Harness<FileManager>, names: &[&str]) {
    for (i, name) in names.iter().enumerate() {
        let Some(row) = h.app().tab().entries().position(|e| e.name() == *name) else {
            continue;
        };
        let modifiers = if i == 0 { Modifiers::NONE } else { Modifiers::CTRL };
        h.send(Msg::RowDown {
            row,
            modifiers,
            clicks: 1,
        });
    }
}

fn documents(h: &mut Harness<FileManager>, home: &Path) {
    go(h, &home.join("Documents"));
}

pub(crate) fn with_selection(h: &mut Harness<FileManager>, home: &Path, names: &[&str]) {
    documents(h, home);
    select(h, names);
}

pub(crate) fn photos(h: &mut Harness<FileManager>, home: &Path) {
    go(h, &home.join("Pictures/set"));
    h.send(Msg::ToggleView);
    h.wait_until(WAIT, |a| a.thumbs.in_flight() == 0 && a.thumbs.used_bytes() > 0);
}

fn conflict(h: &mut Harness<FileManager>, home: &Path) {
    with_selection(h, home, &["conflict.txt"]);
    h.send(Msg::Copy);
    go(h, &home.join("Desktop"));
    h.send(Msg::Paste);
    h.wait_until(WAIT, |a| a.conflicting().is_some());
}

fn history_sample() -> Vec<crate::transfer::Finished> {
    let done = |op, label: &str, result: &str, incomplete| crate::transfer::Finished {
        op,
        label: label.to_owned(),
        result: result.to_owned(),
        incomplete,
    };
    vec![
        done(Op::Move, "4 items to Backup", "Moved 2 (cancelled)", true),
        done(Op::Copy, "notes.txt to Desktop", "Copied 1", false),
        done(
            Op::Copy,
            "12 items to usb-stick",
            "Copied 11, 1 failed: photo.jpg: permission denied",
            true,
        ),
    ]
}

const BASE: &[Screen] = &[
    Screen {
        id: id::LIST,
        about: "a folder in the list view with one selected file",
        build: |h, home| with_selection(h, home, &["notes.txt"]),
    },
    Screen {
        id: id::GRID,
        about: "a folder of pictures in the grid view with thumbnails",
        build: photos,
    },
    Screen {
        id: id::SYSTEM_ICONS,
        about: "a folder of documents drawn with the icons of the system icon theme",
        build: |h, home| {
            h.send(Msg::Preview(Preview::IconStyle(crate::icons::IconStyle::System)));
            documents(h, home);
        },
    },
    Screen {
        id: id::TRANSFER_HISTORY,
        about: "the finished copies and moves, one cancelled with a failure",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::Preview(Preview::History(history_sample())));
            h.send(Msg::ShowTransferHistory);
        },
    },
    Screen {
        id: id::MENU_BAR,
        about: "the Edit menu of the menu bar open over a folder with a selection",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::MenuBar(zelazo::widgets::MenuBarInput::Toggle(1)));
        },
    },
    Screen {
        id: id::COMPACT,
        about: "a folder in the compact view: small icons with names in columns, one selected",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::SetViewMode(crate::tab::ViewMode::Compact));
        },
    },
    Screen {
        id: id::EMPTY,
        about: "an empty folder",
        build: |h, home| go(h, &home.join("Templates")),
    },
    Screen {
        id: id::LOADING,
        about: "a folder whose listing has not arrived yet",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::Preview(Preview::Loading));
        },
    },
    Screen {
        id: id::ERROR,
        about: "a folder that could not be listed",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::Preview(Preview::Error(
                "Permission denied (os error 13)".to_owned(),
            )));
        },
    },
    Screen {
        id: id::TRASH,
        about: "the trash with its restore bar",
        build: |h, _| {
            if let Some(trash) = mykrut_core::trash_io::trash_files_dir() {
                go(h, &trash);
            }
        },
    },
    Screen {
        id: id::SPLIT,
        about: "two panes, the right one in grid view",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::ToggleSplit);
            h.send(Msg::Activate(1, Box::new(Msg::Go(home.join("Pictures/set")))));
            h.send(Msg::Activate(1, Box::new(Msg::ToggleView)));
            h.send(Msg::SelectTab(0));
            h.wait_until(WAIT, |a| a.tabs.iter().all(|t| !t.loading));
        },
    },
    Screen {
        id: id::LIGHT,
        about: "the light theme",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::SetThemeMode(crate::theme_mode::ThemeMode::Light));
        },
    },
    Screen {
        id: id::DEVICES,
        about: "the sidebar with mounted and unmounted devices",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::DevicesListed(crate::mock::devices()));
        },
    },
    Screen {
        id: id::CONTEXT_MENU,
        about: "the context menu of a file",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::OpenMenu(320.0, 180.0, Some(0)));
        },
    },
    Screen {
        id: id::NEW_FOLDER,
        about: "the new folder dialog",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::StartNewFolder);
        },
    },
    Screen {
        id: id::RECENT,
        about: "the recently used files in place of a folder",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::ShowRecent);
            h.wait_until(WAIT, |a| a.tab().search.as_ref().is_some_and(|s| !s.searching));
        },
    },
    Screen {
        id: id::SEARCH_FILTERS,
        about: "search below the home folder narrowed to documents, with the type list open",
        build: |h, _home| {
            h.send(Msg::SearchOpen);
            h.send(Msg::SearchEdited("e".to_owned()));
            h.send(Msg::SearchKind(DropdownInput::Pick(2)));
            h.wait_until(WAIT, |a| a.tab().search.as_ref().is_some_and(|s| !s.searching));
            h.send(Msg::SearchKind(DropdownInput::Toggle));
        },
    },
    Screen {
        id: id::SELECT_PATTERN,
        about: "the dialog that selects the items matching a pattern",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::StartSelectPattern);
        },
    },
    Screen {
        id: id::RENAME,
        about: "the rename dialog",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::StartRename);
        },
    },
    Screen {
        id: id::DELETE,
        about: "the permanent delete confirmation",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "todo.md"]);
            h.send(Msg::AskDelete);
        },
    },
    Screen {
        id: id::RUN_SCRIPT,
        about: "the question before an executable text file runs",
        build: |h, home| {
            with_selection(h, home, &["script.sh"]);
            let _ = h.press_key(Key::Enter, Modifiers::NONE);
        },
    },
    Screen {
        id: id::EMPTY_TRASH,
        about: "the empty trash confirmation",
        build: |h, _| h.send(Msg::EmptyTrash),
    },
    Screen {
        id: id::BULK_RENAME,
        about: "the bulk rename dialog with a preview",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "todo.md", "report.csv"]);
            h.send(Msg::StartBulkRename);
        },
    },
    Screen {
        id: id::COMPRESS,
        about: "the compress dialog",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::StartCompress);
        },
    },
    Screen {
        id: id::NETWORK,
        about: "the network dialog with announced servers",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::Preview(Preview::Network(vec![
                NetworkHost {
                    name: "Media server (smb)".to_owned(),
                    uri: "smb://media.local/".to_owned(),
                },
                NetworkHost {
                    name: "Raspberry Pi (sftp)".to_owned(),
                    uri: "sftp://pi.local/".to_owned(),
                },
            ])));
        },
    },
    Screen {
        id: id::PASSWORD,
        about: "the password prompt for an encrypted archive",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::ExtractNeedsPassword {
                archives: vec![home.join("Downloads/sample.tar")],
                retry: true,
                into: None,
            });
        },
    },
    Screen {
        id: id::UNLOCK,
        about: "the passphrase prompt for an encrypted volume",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::DevicesListed(vec![crate::mock::vault()]));
            h.send(Msg::OpenDevice(0));
        },
    },
    Screen {
        id: id::PROPERTIES,
        about: "the properties dialog of a file",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::ShowProperties);
            h.wait_until(WAIT, |a| a.properties.as_ref().is_some_and(|p| !p.counting));
        },
    },
    Screen {
        id: id::SETTINGS,
        about: "the settings dialog",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::OpenSettings);
        },
    },
    Screen {
        id: id::SETTINGS_VIEWS,
        about: "the views page of the settings dialog",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::OpenSettings);
            h.send(Msg::SettingsPage(SettingsPage::Views));
        },
    },
    Screen {
        id: id::SETTINGS_BEHAVIOR,
        about: "the behavior page of the settings dialog",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::OpenSettings);
            h.send(Msg::SettingsPage(SettingsPage::Behavior));
        },
    },
    Screen {
        id: id::OPEN_WITH,
        about: "the open with dialog",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::ShowOpenWith);
        },
    },
    Screen {
        id: id::CONFLICT,
        about: "pasting a file that already exists in the destination",
        build: conflict,
    },
    Screen {
        id: id::CONNECT,
        about: "the connect to server dialog, with remembered servers in the sidebar",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::StartConnect);
        },
    },
    Screen {
        id: id::PROGRESS,
        about: "a copy in progress",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::Preview(Preview::Transfer(ProgressView {
                current: home.join("Downloads/big.iso"),
                files_done: 3,
                files_total: 12,
                bytes_done: 5_000_000,
                bytes_total: 20_000_000,
            })));
        },
    },
];

impl FileManager {
    pub(crate) fn preview(&mut self, preview: Preview) {
        match preview {
            Preview::Loading => {
                let tab = self.tab_mut();
                tab.listing_token += 1;
                tab.clear_listing();
                tab.loading = true;
            }
            Preview::Error(text) => {
                let tab = self.tab_mut();
                tab.clear_listing();
                tab.error = Some(text);
            }
            Preview::History(done) => self.transfer_history = done.into(),
            Preview::IconStyle(style) => {
                self.icon_style = style;
                crate::icons::set_style(style);
            }
            Preview::Language(lang) => {
                crate::i18n::set_language(lang);
                self.places = crate::places::standard_places();
            }
            Preview::SidebarTree(roots) => {
                self.side_tree.set_roots(roots);
                self.side_tree.mode = crate::side_tree::SidebarMode::Tree;
            }
            Preview::ScriptsDir(dir) => self.scripts_dir = Some(dir),
            Preview::Sidebar(shown) => self.show_sidebar = shown,
            Preview::UndoOffer(to) => {
                let from = to.with_file_name("old name.txt");
                self.undo_stack.push(crate::undo::UndoOp::Rename { from, to });
                self.undo_offer = true;
            }
            Preview::Network(hosts) => self.dialog = Some(Dialog::Network(NetworkState::Found(hosts))),
            Preview::Transfer(progress) => {
                let mut transfer = Transfer::preview(Op::Copy, progress);
                transfer.meter = mykrut_core::RateMeter::with_speed(PREVIEW_SPEED);
                transfer.label = format!("{} items to Backup", transfer.progress.files_total);
                self.transfers = vec![transfer];
            }
        }
    }
}
