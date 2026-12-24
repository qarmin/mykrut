//! What the command line or another program asks to show: folders opened in tabs, items selected in their folders,
//! their properties, addresses of servers.

use std::path::{Path, PathBuf};

use zelazo::app::{Task, path_of_uri};

use crate::{
    model::{FileManager, Msg},
    props::Properties,
    search::Collection,
};

/// Folders opened at once; `mykrut *` in a folder of thousands must not open thousands of tabs.
const MAX_TABS: usize = 30;
/// A scheme and what follows it, as in `sftp://host/`.
const SCHEME_END: &str = "://";

/// A folder to open and the items to select in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
    pub items: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowKind {
    /// Folders are opened, files selected in their folders.
    #[default]
    Open,
    /// Folders are selected in the folders they are in, like files.
    Select,
    /// Like `Select`, and their properties are shown.
    Properties,
}

impl ShowKind {
    /// The option that asks a new window for it.
    pub const fn option(self) -> Option<&'static str> {
        match self {
            Self::Open => None,
            Self::Select => Some(SELECT_OPTION),
            Self::Properties => Some(PROPERTIES_OPTION),
        }
    }
}

pub const SELECT_OPTION: &str = "--select";
pub const PROPERTIES_OPTION: &str = "--properties";

/// Paths and URIs to show, as given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShowRequest {
    pub kind: ShowKind,
    pub targets: Vec<String>,
}

enum Target {
    Local(PathBuf),
    List(Collection),
    Remote(String),
}

/// The addresses of places other file managers have, told apart by their scheme.
const TRASH_SCHEME: &str = "trash";
const COMPUTER_SCHEME: &str = "computer";

fn target(text: &str) -> Target {
    if let Some(list) = Collection::at(Path::new(text)) {
        return Target::List(list);
    }
    match text.split_once(SCHEME_END).map(|(scheme, _)| scheme) {
        Some(TRASH_SCHEME) => {
            return Target::Local(mykrut_core::trash_io::trash_files_dir().unwrap_or_default());
        }
        Some(COMPUTER_SCHEME) => return Target::Local(PathBuf::from("/")),
        _ => {}
    }
    if let Some(path) = path_of_uri(text) {
        Target::Local(path)
    } else if text.contains(SCHEME_END) && !Path::new(text).exists() {
        Target::Remote(text.to_owned())
    } else {
        Target::Local(PathBuf::from(text))
    }
}

impl ShowRequest {
    pub fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }

    /// The local folders to open in order, items of one folder together. A path that is not there opens the folder it
    /// would be in; without that folder it is left out.
    pub fn places(&self) -> Vec<Place> {
        let mut places: Vec<Place> = Vec::new();
        for text in &self.targets {
            let Target::Local(path) = target(text) else {
                continue;
            };
            let whole = path.canonicalize().ok().filter(|p| p.is_dir());
            let (folder, item) = match (whole, self.kind) {
                (Some(folder), ShowKind::Open) => (folder, None),
                (whole, _) => {
                    let full = whole.or_else(|| std::path::absolute(&path).ok());
                    // the parent is resolved, not the item: a link is selected itself, not what it points at
                    let Some((parent, name)) = full.as_deref().and_then(|p| Some((p.parent()?, p.file_name()?))) else {
                        continue;
                    };
                    let Some(folder) = parent.canonicalize().ok().filter(|p| p.is_dir()) else {
                        continue;
                    };
                    let item = folder.join(name);
                    (folder, Some(item))
                }
            };
            let full = places.len() >= MAX_TABS;
            let known = places
                .iter_mut()
                .find(|p| p.folder == folder && !p.items.is_empty() && item.is_some());
            match (known, item) {
                (Some(place), Some(item)) => place.items.push(item),
                (None, item) if !full => places.push(Place {
                    folder,
                    items: item.into_iter().collect(),
                }),
                _ => {}
            }
        }
        places
    }

    /// The first server address among the targets.
    pub fn remote(&self) -> Option<String> {
        self.targets.iter().find_map(|text| match target(text) {
            Target::Remote(uri) => Some(uri),
            Target::Local(_) | Target::List(_) => None,
        })
    }

    fn list(&self) -> Option<Collection> {
        self.targets.iter().find_map(|text| match target(text) {
            Target::List(list) => Some(list),
            Target::Local(_) | Target::Remote(_) => None,
        })
    }

    /// Without the addresses of servers: another program is not to make this one connect to them.
    pub fn local_only(mut self) -> Self {
        self.targets.retain(|text| !matches!(target(text), Target::Remote(_)));
        self
    }
}

impl FileManager {
    /// Shows `request` in this window: the first place in the active tab, the others in tabs after it.
    pub(crate) fn show(&mut self, request: &ShowRequest) -> Task<Msg> {
        let mut places = request.places().into_iter();
        let mut tasks = Vec::new();
        let mut asked: Vec<PathBuf> = Vec::new();
        if let Some(first) = places.next() {
            asked.extend(first.items.iter().cloned());
            tasks.push(self.tab_mut().navigate(first.folder, true));
            self.tab_mut().locate = first.items;
        } else {
            tasks.push(self.tab_mut().load());
        }
        // each goes right after the active tab, so the last one first
        for place in places.rev() {
            asked.extend(place.items.iter().cloned());
            tasks.push(self.open_in_background_tab(place.folder));
            if let Some(tab) = self.tabs.get_mut(self.active + 1) {
                tab.locate = place.items;
            }
        }
        if let Some(list) = request.list() {
            tasks.push(self.apply(list.opens()));
        }
        if let Some(uri) = request.remote() {
            tasks.push(self.apply(Msg::RemoteOpen(uri)));
        }
        if request.kind == ShowKind::Properties {
            self.show_properties_of_paths(&asked);
        }
        Task::batch(tasks)
    }

    /// Starts or stops answering other programs as the setting says. A window that picks files for a program is no file
    /// manager to show things in, and neither is one running as root.
    pub(crate) fn start_show_service(&mut self) {
        let wanted = self.behavior.answer_show
            && self.chooser.is_none()
            && !self.is_root
            && !crate::mock::is_mock()
            && !cfg!(test);
        if !wanted {
            self.show_service = None;
        } else if self.show_service.is_none() {
            self.show_service = crate::show_service::ShowService::start(self.inbox.clone());
        }
    }

    /// Another program asks to show something. It has the focus and a window cannot raise itself, so a new window
    /// answers; only the window the bus started for the request takes it itself.
    pub(crate) fn answer_show(&mut self, request: &ShowRequest) -> Task<Msg> {
        if request.is_empty() {
            return Task::none();
        }
        if std::mem::take(&mut self.awaits_request) {
            return self.show(request);
        }
        crate::spawn::open_window_for(request);
        Task::none()
    }

    fn show_properties_of_paths(&mut self, paths: &[PathBuf]) {
        let entries: Vec<_> = paths
            .iter()
            .filter(|path| !crate::mock::outside_sandbox(path))
            .filter_map(|path| mykrut_core::LocalFs::entry_for(path).ok())
            .collect();
        if !entries.is_empty() {
            let entries: Vec<_> = entries.iter().collect();
            self.properties = Some(Properties::for_entries(&entries, &self.inbox));
        }
    }
}

#[cfg(test)]
mod tests {
    use zelazo::app::uri_of_path;

    use super::*;

    fn request(kind: ShowKind, targets: &[&Path]) -> ShowRequest {
        ShowRequest {
            kind,
            targets: targets.iter().map(|p| p.display().to_string()).collect(),
        }
    }

    #[test]
    fn folders_open_and_files_are_selected_in_their_folder() {
        let dir = crate::tests::fixture("show-places");
        let (file, sub, missing) = (dir.join("a.txt"), dir.join("sub"), dir.join("missing"));
        let places = request(ShowKind::Open, &[&file, &sub, &missing, Path::new("/no/such/place")]).places();
        assert_eq!(
            places,
            [
                Place {
                    folder: dir.clone(),
                    items: vec![file.clone(), missing],
                },
                Place {
                    folder: sub.clone(),
                    items: Vec::new(),
                }
            ]
        );
        let trash = mykrut_core::trash_io::trash_files_dir().unwrap();
        std::fs::create_dir_all(&trash).unwrap();
        let uris = ShowRequest {
            kind: ShowKind::Open,
            targets: ["trash:///", "recent:///", "computer:///", "sftp://host/"]
                .map(str::to_owned)
                .to_vec(),
        };
        let opened: Vec<PathBuf> = uris.places().into_iter().map(|p| p.folder).collect();
        assert_eq!(opened, [trash.canonicalize().unwrap(), PathBuf::from("/")]);
        assert_eq!(uris.list(), Some(Collection::Recent));
        assert_eq!(uris.remote().as_deref(), Some("sftp://host/"));
        let local = uris.local_only();
        assert_eq!((local.targets.len(), local.remote()), (3, None));
        let selected = request(ShowKind::Select, &[&sub, &file]).places();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].items, [sub, file]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_link_is_selected_itself_and_the_root_has_no_folder_to_be_selected_in() {
        let dir = crate::tests::fixture("show-link");
        let link = dir.join("link");
        std::os::unix::fs::symlink("a.txt", &link).unwrap();
        assert_eq!(request(ShowKind::Open, &[&link]).places()[0].items, [link]);
        assert!(request(ShowKind::Select, &[Path::new("/")]).places().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn file_addresses_are_decoded_and_others_are_servers() {
        let dir = crate::tests::fixture("show uri ż");
        let request = ShowRequest {
            kind: ShowKind::Open,
            targets: vec!["sftp://host/dir".to_owned(), uri_of_path(&dir)],
        };
        assert_eq!(request.places()[0].folder, dir);
        assert_eq!(request.remote().as_deref(), Some("sftp://host/dir"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
