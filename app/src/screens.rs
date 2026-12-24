//! Registry of named application states (`mykrut --screen ID --png FILE`): every state worth looking at can be rendered
//! without a window, on the mock sandbox tree, and is checked by the tests in `tests_screens.rs`.

use std::{path::Path, time::Duration};

use mykrut_core::Op;
use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
    widgets::DropdownInput,
};

pub(crate) use crate::screen_ids as id;
pub use crate::screens_preview::Preview;
use crate::{
    menu::{Action, Group},
    model::{FileManager, Msg},
    settings_ui::SettingsPage,
    transfer::ProgressView,
};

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
        // A menu fades in once a frame was shown before it opened; the shot wants it opaque.
        let _ = h.wait_still(zelazo::test::FRAME_MS, STILL_LIMIT_MS);
    }
}

/// Every registered screen.
pub fn all() -> impl Iterator<Item = &'static Screen> {
    BASE.iter()
        .chain(crate::screens_more::MORE)
        .chain(crate::screens_tree::TREE_SCREENS)
        .chain(crate::screens_i18n::LOCALIZED)
        .chain(crate::screens_tabs::TABS_SCREENS)
        .chain(crate::screens_sidebar::SIDEBAR_SCREENS)
        .chain(crate::screens_edit::EDIT_SCREENS)
        .chain(crate::screens_empty::EMPTY_SCREENS)
        .chain(crate::screens_help::HELP_SCREENS)
        .chain(crate::screens_quick::QUICK_SCREENS)
        .chain(crate::screens_focus::FOCUS_SCREENS)
}

/// How long `Screen::show` lets running transitions finish.
const STILL_LIMIT_MS: u64 = 1000;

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

/// Opens the submenu of `group` in the open menu, then those at `inner` inside it.
pub(crate) fn open_submenu(h: &mut Harness<FileManager>, group: Group, inner: &[usize]) {
    let menu = h.app().menu.as_ref();
    let Some(at) = menu.and_then(|m| m.actions.iter().position(|a| *a == Action::Group(group))) else {
        return;
    };
    let path = [&[at], inner].concat();
    h.send(Msg::Menu(zelazo::widgets::MenuInput::Open(path)));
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
            origin: (0.0, 0.0),
            on_item: false,
        });
        h.send(Msg::RowClick(row));
    }
}

pub(crate) fn documents(h: &mut Harness<FileManager>, home: &Path) {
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

fn some_way(home: &Path) -> ProgressView {
    ProgressView {
        current: home.join("Downloads/big.iso"),
        files_done: 3,
        files_total: 12,
        bytes_done: 5_000_000,
        bytes_total: 20_000_000,
    }
}

/// Surely older than what is copied onto it, whatever second the sandbox was made in.
fn make_old(path: &Path) {
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.set_modified(std::time::SystemTime::UNIX_EPOCH);
    }
}

fn conflict(h: &mut Harness<FileManager>, home: &Path) {
    conflict_of(h, home, &["conflict.txt"]);
}

fn conflict_of(h: &mut Harness<FileManager>, home: &Path, names: &[&str]) {
    make_old(&home.join("Desktop/conflict.txt"));
    with_selection(h, home, names);
    h.send(Msg::Copy);
    go(h, &home.join("Desktop"));
    h.send(Msg::Paste);
    h.wait_until(WAIT, |a| a.conflicting().is_some());
}

pub(crate) fn history_sample() -> Vec<crate::transfer::Finished> {
    let done = |op, label: &str, result: &str, incomplete| crate::transfer::Finished {
        op,
        label: label.to_owned(),
        result: result.to_owned(),
        incomplete,
        first: None,
    };
    vec![
        done(Op::Move, "4 items to Backup", "Moved 2 items, cancelled", true),
        done(Op::Copy, "notes.txt to Desktop", "Copied 1 item", false),
        done(
            Op::Copy,
            "12 items to usb-stick",
            "Copied 11 items, 1 failed: photo.jpg: permission denied",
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
        about: "a folder the user may not open, with a button to open it as root",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::Preview(Preview::Error(crate::errors::ListingFailure {
                text: "You do not have permission to open this folder".to_owned(),
                denied: true,
                ..Default::default()
            })));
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
        about: "the sidebar with mounted and unmounted devices, an unmounted phone among them",
        build: |h, home| {
            documents(h, home);
            let mut devices = crate::mock::devices();
            devices.push(crate::phones::volume_device("Pixel 7", "mtp://Google_Pixel_7_1A2B3C/"));
            h.send(Msg::DevicesListed(devices));
            h.settle();
            // the devices are below the places and bookmarks, past the bottom of the screen
            let _ = h.scroll(crate::places::PLACES_KEY, 0.0, 1000.0);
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
        about: "F2 on a file of the list: the rename popover under its row, the name before the extension selected",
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
        id: id::LEAVE,
        about: "closing the window while a permanent delete runs",
        build: |h, _| {
            h.send(Msg::Preview(Preview::Deleting(1234)));
            h.send(Msg::Quit);
        },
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
        id: id::CONFLICT_MANY,
        about: "pasting several files, the first of which exists in the destination",
        build: |h, home| {
            conflict_of(h, home, &["conflict.txt", "notes.txt", "todo.md"]);
        },
    },
    Screen {
        id: id::CLEAR_RECENT,
        about: "the question before the list of recent files is emptied",
        build: |h, _| h.send(Msg::Recent(crate::recent_edit::RecentMsg::AskClear)),
    },
    Screen {
        id: id::OPEN_WITH_FAILED,
        about: "a typed command that did not start: the dialog stays and says why",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::ShowOpenWith);
            h.send(Msg::OpenWithCommand("\"/opt/my editor/run\" --new".to_owned()));
            h.send(Msg::OpenWithRun);
        },
    },
    Screen {
        id: id::CONFLICT_FOLDER,
        about: "pasting a folder where another one has its name: merge, skip or keep both",
        build: |h, home| {
            let taken = home.join("Desktop/projects");
            let _ = std::fs::create_dir(&taken);
            make_old(&taken);
            with_selection(h, home, &["projects"]);
            h.send(Msg::Copy);
            go(h, &home.join("Desktop"));
            h.send(Msg::Paste);
            h.wait_until(WAIT, |a| a.conflicting().is_some());
        },
    },
    Screen {
        id: id::CONFLICT_OVER_FOLDER,
        about: "pasting a file where a folder has its name: replacing would delete the folder",
        build: |h, home| {
            let taken = home.join("Desktop/notes.txt");
            let _ = std::fs::create_dir(&taken);
            make_old(&taken);
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::Copy);
            go(h, &home.join("Desktop"));
            h.send(Msg::Paste);
            h.wait_until(WAIT, |a| a.conflicting().is_some());
        },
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
            h.send(Msg::Preview(Preview::Transfers(vec![some_way(home)])));
        },
    },
    Screen {
        id: id::PROGRESS_MANY,
        about: "five copies at once: the panel shows two and scrolls",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::Preview(Preview::Transfers(vec![some_way(home); 5])));
        },
    },
];
