//! Screens of the registry in `screens.rs` about the sidebar and the path bar.

use zelazo::test::Selector;

use crate::{
    folder_color::FolderColor,
    folder_pick::PickMsg,
    gio_mount::{Login, LoginAsk, MountStop},
    menu::Group,
    model::Msg,
    network::{NetworkHost, NetworkState},
    screens::{Screen, go, with_selection},
    screens_preview::Preview,
    server_login::Connection,
};

pub mod id {
    pub const DROP_NEW_BOOKMARK: &str = "drop-new-bookmark";
    pub const CRUMB_TRAIL: &str = "crumb-trail";
    pub const BOOKMARK_DRAG: &str = "bookmark-drag";
    pub const FOLDER_COLORS: &str = "folder-colors";
    pub const FOLDER_COLOR_MENU: &str = "folder-color-menu";
    pub const FOLDER_PICTURES: &str = "folder-pictures";
    pub const FOLDER_PICTURE_PICK: &str = "folder-picture-pick";
    pub const NETWORK: &str = "network";
    pub const NETWORK_SHARES: &str = "network-shares";
    pub const SERVER_LOGIN: &str = "server-login";
    pub const SERVER_QUESTION: &str = "server-question";
    pub const CONNECTING: &str = "connecting";
    pub const DROP_CRUMB: &str = "drop-crumb";
}

/// Documents, Music and Pictures of the home folder in colors of their own, and what holds them listed.
fn colored_home(h: &mut zelazo::test::Harness<crate::model::FileManager>, home: &std::path::Path) {
    for (name, color) in [
        ("Documents", FolderColor::Blue),
        ("Music", FolderColor::Purple),
        ("Pictures", FolderColor::Green),
    ] {
        crate::screens::go(h, home);
        crate::screens::select(h, &[name]);
        h.send(Msg::PaintFolders(Some(color)));
    }
}

/// An answer of the server at `uri`, as it comes from gvfs.
fn answered(h: &mut zelazo::test::Harness<crate::model::FileManager>, uri: &str, stop: MountStop) {
    let connection = Connection {
        uri: uri.to_owned(),
        login: Login::default(),
        open_in: h.app().this_tab(),
    };
    h.send(Msg::ServerAnswered {
        connection: Box::new(connection),
        result: Err(stop),
    });
}

fn hosts(named: &[(&str, &str)]) -> Vec<NetworkHost> {
    named
        .iter()
        .map(|(name, uri)| NetworkHost {
            name: (*name).to_owned(),
            uri: (*uri).to_owned(),
        })
        .collect()
}

/// Goes to the folder of `picture` in the open picture chooser and chooses it there, with its sample drawn.
fn choose_picture(h: &mut zelazo::test::Harness<crate::model::FileManager>, picture: &std::path::Path) {
    let (Some(folder), Some(name)) = (picture.parent(), picture.file_name()) else {
        return;
    };
    h.send(Msg::Pick(PickMsg::Go(folder.to_path_buf())));
    h.wait_until(crate::screens::WAIT, |app| {
        app.folder_pick.as_ref().is_some_and(|p| !p.loading)
    });
    let row = h.app().folder_pick.as_ref().and_then(|pick| {
        let picture = pick.pictures.iter().position(|p| name == p.as_str())?;
        Some(pick.folders.len() + picture)
    });
    if let Some(row) = row {
        h.send(Msg::Pick(PickMsg::Choose(row)));
    }
    h.wait_until(crate::screens::WAIT, |app| app.folder_pictures.is_idle());
}

pub const SIDEBAR_SCREENS: &[Screen] = &[
    Screen {
        id: id::DROP_NEW_BOOKMARK,
        about: "a folder dragged onto the New bookmark row that the sidebar shows below the bookmarks while folders are dragged",
        build: |h, home| {
            with_selection(h, home, &["projects"]);
            let Some(row) = h.app().tab().entries().position(|e| e.name() == "projects") else {
                return;
            };
            let Ok(from) = h.rect(format!("t0-row-{row}").as_str()) else {
                return;
            };
            let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
            let _ = h.drag_to(from.x + 40.0, from.y + 80.0);
            h.settle();
            let Ok(slot) = h.rect(crate::place_drop::NEW_BOOKMARK_KEY) else {
                return;
            };
            let _ = h.drag_to(slot.x + slot.width / 2.0, slot.y + slot.height / 2.0);
        },
    },
    Screen {
        id: id::BOOKMARK_DRAG,
        about: "the first bookmark dragged down onto the third one: that row gets the landing border",
        build: |h, home| {
            with_selection(h, home, &[]);
            let (Ok(first), Ok(third)) = (h.rect("place-1000"), h.rect("place-1002")) else {
                return;
            };
            let _ = h.press_down(Selector::Point(first.x + 30.0, first.y + 5.0));
            let _ = h.drag_to(first.x + 30.0, first.y + 15.0);
            let _ = h.drag_to(third.x + 30.0, third.y + third.height / 2.0);
        },
    },
    Screen {
        id: id::FOLDER_COLORS,
        about: "the grid of the home folder with Documents, Music and Pictures in colors of their own, in the sidebar too",
        build: |h, home| {
            colored_home(h, home);
            h.send(Msg::SetViewMode(crate::tab::ViewMode::Grid));
        },
    },
    Screen {
        id: id::FOLDER_COLOR_MENU,
        about: "the menu of the green Pictures folder with its Folder icon submenu: a sample of each color, the current one named, then a picture",
        build: |h, home| {
            colored_home(h, home);
            let row = h.app().tab().entries().position(|e| e.name() == "Pictures");
            h.send(Msg::OpenMenu(320.0, 20.0, row));
            crate::screens::open_submenu(h, Group::FolderIcon, &[]);
        },
    },
    Screen {
        id: id::FOLDER_PICTURES,
        about: "the grid of the home folder with a wide and a square picture as the icons of Music and Pictures, in the sidebar too",
        build: |h, home| {
            for (name, picture) in [
                ("Music", "Pictures/gen_1920x1080.png"),
                ("Pictures", "Pictures/set/img_001.png"),
            ] {
                go(h, home);
                crate::screens::select(h, &[name]);
                h.send(Msg::Pick(PickMsg::StartPicture(vec![home.join(name)])));
                choose_picture(h, &home.join(picture));
                h.send(Msg::Pick(PickMsg::Confirm));
            }
            h.send(Msg::SetViewMode(crate::tab::ViewMode::Grid));
        },
    },
    Screen {
        id: id::FOLDER_PICTURE_PICK,
        about: "the chooser of a picture as the icon of Music: folders, then pictures, with a sample of the chosen one",
        build: |h, home| {
            with_selection(h, home, &["Music"]);
            h.send(Msg::Pick(PickMsg::StartPicture(vec![home.join("Music")])));
            choose_picture(h, &home.join("Pictures/gen_1920x1080.png"));
        },
    },
    Screen {
        id: id::DROP_CRUMB,
        about: "notes.txt dragged onto the Home crumb of the path bar, which is outlined as the drop target",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            let Some(row) = h.app().tab().entries().position(|e| e.name() == "notes.txt") else {
                return;
            };
            let crumb = format!("crumb-{}", home.components().count() - 1);
            let (Ok(from), Ok(to)) = (h.rect(format!("t0-row-{row}").as_str()), h.rect(crumb.as_str())) else {
                return;
            };
            let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
            let _ = h.drag_to(from.x + 40.0, from.y + 30.0);
            let _ = h.drag_to(to.x + to.width / 2.0, to.y + to.height / 2.0);
        },
    },
    Screen {
        id: id::CRUMB_TRAIL,
        about: "Up from Documents/projects: the path bar keeps the projects crumb greyed after the current Documents one",
        build: |h, home| {
            go(h, &home.join("Documents/projects"));
            h.send(Msg::Up);
            h.wait_until(crate::screens::WAIT, |app| !app.tab().loading);
        },
    },
    Screen {
        id: id::NETWORK,
        about: "the network dialog with announced servers",
        build: |h, home| {
            go(h, &home.join("Documents"));
            h.send(Msg::Preview(Preview::Network(NetworkState::Found(hosts(&[
                ("Media server (smb)", "smb://media.local/"),
                ("Raspberry Pi (sftp)", "sftp://pi.local/"),
            ])))));
        },
    },
    Screen {
        id: id::SERVER_LOGIN,
        about: "a Samba server asking for a user, a domain and a password",
        build: |h, home| {
            go(h, home);
            let ask = LoginAsk {
                message: "Authentication Required\nEnter user and password for share \u{201c}public\u{201d} on \u{201c}nas\u{201d}:".to_owned(),
                user: Some("me".to_owned()),
                domain: Some("WORKGROUP".to_owned()),
                refused: false,
            };
            answered(h, "smb://nas/public", MountStop::Login(ask));
        },
    },
    Screen {
        id: id::CONNECTING,
        about: "a server that has not answered yet, with a button in the status bar to give it up",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::Preview(Preview::Connecting("sftp://box/".to_owned())));
        },
    },
    Screen {
        id: id::SERVER_QUESTION,
        about: "the question whether an unknown ssh server is trusted",
        build: |h, home| {
            go(h, home);
            let message = "Can\u{2019}t verify the identity of \u{201c}box.local\u{201d}.\nThis happens when you log in to a computer the first time.\nThe identity sent by the remote computer is \u{201c}SHA256:7Kx0iUaP1mY8b3nGq5cXv2ZtRwLs9DfHjEo4NpBkMiA\u{201d}. If you want to be absolutely sure it is safe to continue, contact the system administrator.";
            let question = MountStop::Question {
                message: message.to_owned(),
                choices: vec!["Log In Anyway".to_owned(), "Cancel Login".to_owned()],
            };
            answered(h, "sftp://me@box.local/", question);
        },
    },
    Screen {
        id: id::NETWORK_SHARES,
        about: "the shared folders of a server that was picked without naming one",
        build: |h, home| {
            go(h, &home.join("Documents"));
            h.send(Msg::Preview(Preview::Network(NetworkState::Shares {
                server: "media.local".to_owned(),
                shares: hosts(&[
                    ("Films", "smb://media.local/Films"),
                    ("My Music", "smb://media.local/My%20Music"),
                    ("public", "smb://media.local/public"),
                ]),
            })));
        },
    },
];
