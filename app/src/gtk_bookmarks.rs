//! The bookmarks Nemo, Nautilus and the GTK file dialogs share (`gtk-3.0/bookmarks`), shown after mykrut's own. They are
//! only read: they belong to those programs, and are changed there.

use std::path::{Path, PathBuf};

use mykrut_core::uri::percent_decode;
use zelazo::app::{Element, ViewCx};

use crate::{
    icons::Look,
    model::{FileManager, Msg},
    places::PlaceIcon,
    side_menu::SideEntry,
};

/// Sidebar key index of the first one; the own bookmarks begin at `FIRST_BOOKMARK_PLACE`, servers at 1500.
pub const FIRST_PLACE: usize = 1300;
const MOST: usize = 100;
const LOCAL: &str = "file://";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Folder(PathBuf),
    Server(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GtkBookmark {
    pub name: String,
    pub target: Target,
}

/// A line is an address and, after a blank, the name given to it.
fn parse(text: &str) -> Vec<GtkBookmark> {
    use std::os::unix::ffi::OsStringExt as _;
    text.lines()
        .filter_map(|line| {
            let (uri, name) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
            let target = match uri.strip_prefix(LOCAL) {
                Some(path) if path.starts_with('/') => {
                    Target::Folder(std::ffi::OsString::from_vec(percent_decode(path)).into())
                }
                _ if crate::remote_uri::names_a_server(uri) => Target::Server(uri.to_owned()),
                _ => return None,
            };
            let name = match (name.trim(), &target) {
                ("", Target::Folder(path)) => crate::tab::folder_title(path),
                ("", Target::Server(uri)) => crate::remote_uri::display_authority(uri),
                (given, _) => given.to_owned(),
            };
            Some(GtkBookmark { name, target })
        })
        .take(MOST)
        .collect()
}

pub fn file() -> Option<PathBuf> {
    Some(crate::settings::config_home()?.join("gtk-3.0/bookmarks"))
}

pub fn load() -> Vec<GtkBookmark> {
    file()
        .and_then(|file| std::fs::read(file).ok())
        .map_or_else(Vec::new, |text| parse(&String::from_utf8_lossy(&text)))
}

impl FileManager {
    /// Those that do not lead where an entry of the sidebar leads already.
    pub(crate) fn other_bookmarks(&self) -> impl Iterator<Item = &GtkBookmark> {
        self.gtk_bookmarks.iter().filter(|bookmark| match &bookmark.target {
            Target::Folder(path) => {
                !self.places.iter().any(|place| place.path == *path)
                    && !self.bookmarks.entries.iter().any(|own| Path::new(&own.path) == path)
            }
            Target::Server(uri) => !self.servers.entries.iter().any(|server| server.uri == *uri),
        })
    }

    pub(crate) fn gtk_bookmark_items(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        self.other_bookmarks()
            .enumerate()
            .map(|(i, bookmark)| {
                let index = FIRST_PLACE + i;
                match &bookmark.target {
                    Target::Folder(path) => {
                        let icon = PlaceIcon {
                            name: "folder",
                            look: self.folder_look(path),
                        };
                        let active = *path == self.tab().current && self.collection().is_none();
                        let entry = SideEntry::Place(path.clone());
                        let menu_open = self.side_menu_open(&entry);
                        let press = Msg::Go(path.clone());
                        let row = Self::place_button(cx, index, &bookmark.name, icon, active, press, Some(entry));
                        let row = crate::place_drop::landing_border(row, menu_open);
                        self.place_tip(cx, index, self.drop_spot(row, path), path)
                    }
                    Target::Server(uri) => {
                        let icon = PlaceIcon {
                            name: crate::servers::scheme_icon(uri),
                            look: Look::default(),
                        };
                        let press = Msg::RemoteOpen(uri.clone());
                        let row = Self::place_button(cx, index, &bookmark.name, icon, false, press, None);
                        self.hint(cx, &format!("place-{index}"), row, uri.clone())
                    }
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fixture, harness};

    #[test]
    fn names_are_given_or_come_from_the_address() {
        let found = parse(
            "file:///home/me/My%20Code\nfile:///srv/data Shared data\n\nsftp://me@box/srv\nsmb://nas/pub Films\ntrash:///\nfile:relative\n",
        );
        let folder = |name: &str, path: &str| GtkBookmark {
            name: name.into(),
            target: Target::Folder(path.into()),
        };
        let server = |name: &str, uri: &str| GtkBookmark {
            name: name.into(),
            target: Target::Server(uri.into()),
        };
        assert_eq!(
            found,
            [
                folder("My Code", "/home/me/My Code"),
                folder("Shared data", "/srv/data"),
                server("box", "sftp://me@box/srv"),
                server("Films", "smb://nas/pub"),
            ]
        );
    }

    #[test]
    fn a_bookmark_made_in_nemo_shows_up_opens_and_is_not_listed_twice() {
        let dir = fixture("gtk-bookmarks");
        let sub = dir.join("sub");
        let mut h = harness(&dir);
        h.rect("place-1300").unwrap_err();
        let file = file().unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let text = format!("{} From Nemo\n", mykrut_core::uri::file_uri(&sub));
        std::fs::write(&file, &text).unwrap();
        h.send(Msg::WindowTick);
        h.settle();
        assert_eq!(h.text("place-1300-label").as_deref(), Some("From Nemo"));
        h.click("place-1300").unwrap();
        h.settle();
        assert_eq!(h.app().tab().current, sub);
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        h.send(Msg::AddBookmark);
        h.settle();
        h.rect("place-1000").unwrap();
        h.rect("place-1300").unwrap_err();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "never written");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
