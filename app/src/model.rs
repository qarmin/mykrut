use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mykrut_core::{FileEntry, LocalFs};
use tracing::warn;
use zelazo_app::{Key, Modifiers, Task};

use crate::listing::{self, SortKey};
use crate::places::{Place, standard_places};

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Go(PathBuf),
    Back,
    Forward,
    Up,
    Home,
    Refresh,
    Listed {
        token: u64,
        result: Result<Arc<Vec<FileEntry>>, String>,
    },
    ShowHidden(bool),
    SortBy(SortKey),
    RowDown {
        row: usize,
        modifiers: Modifiers,
        clicks: u8,
    },
    BackgroundDown,
    OpenMenu(f32, f32, Option<usize>),
    CloseMenu,
    MenuPick(usize),
    PathEdited(String),
    PathSubmit(String),
    Shortcut(Key, Modifiers),
    OpenSelected,
    TrashSelected,
    StartNewFolder,
    StartRename,
    DialogInput(String),
    DialogOk,
    DialogCancel,
    Finished(Result<String, String>),
    SelectAll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    NewFolder,
    Rename(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuState {
    pub at: (f32, f32),
    pub on_row: bool,
}

pub struct FileManager {
    pub places: Vec<Place>,
    pub current: PathBuf,
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
    pub all: Vec<FileEntry>,
    pub entries: Vec<FileEntry>,
    pub selected: HashSet<PathBuf>,
    pub anchor: Option<usize>,
    pub show_hidden: bool,
    pub sort_key: SortKey,
    pub descending: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub path_text: String,
    pub dialog: Option<Dialog>,
    pub dialog_text: String,
    pub menu: Option<MenuState>,
    pub status_note: Option<String>,
    pub listing_token: u64,
}

impl FileManager {
    pub fn new(start: PathBuf) -> Self {
        let persisted = crate::settings::load();
        Self {
            places: standard_places(),
            path_text: start.display().to_string(),
            current: start,
            back: Vec::new(),
            forward: Vec::new(),
            all: Vec::new(),
            entries: Vec::new(),
            selected: HashSet::new(),
            anchor: None,
            show_hidden: persisted.show_hidden,
            sort_key: SortKey::from_index(persisted.sort_key),
            descending: persisted.sort_order == 1,
            loading: false,
            error: None,
            dialog: None,
            dialog_text: String::new(),
            menu: None,
            status_note: None,
            listing_token: 0,
        }
    }

    fn load(&mut self) -> Task<Msg> {
        self.listing_token += 1;
        self.loading = true;
        let token = self.listing_token;
        let path = self.current.clone();
        Task::run(move || Msg::Listed {
            token,
            result: LocalFs::list_sync(&path).map(Arc::new).map_err(|e| format!("{e:#}")),
        })
    }

    fn navigate(&mut self, path: PathBuf, record_history: bool) -> Task<Msg> {
        if record_history && path != self.current {
            self.back.push(std::mem::replace(&mut self.current, path));
            self.forward.clear();
        } else {
            self.current = path;
        }
        self.path_text = self.current.display().to_string();
        self.selected.clear();
        self.anchor = None;
        self.menu = None;
        self.error = None;
        self.load()
    }

    fn rebuild(&mut self) {
        self.entries = listing::visible(&self.all, self.show_hidden);
        listing::sort(&mut self.entries, self.sort_key, self.descending);
        let present: HashSet<&PathBuf> = self.entries.iter().map(|e| &e.path).collect();
        self.selected.retain(|p| present.contains(p));
        self.anchor = None;
    }

    pub fn selected_entries(&self) -> Vec<&FileEntry> {
        self.entries.iter().filter(|e| self.selected.contains(&e.path)).collect()
    }

    pub fn can_go_up(&self) -> bool {
        self.current.parent().is_some()
    }

    pub fn status(&self) -> String {
        if let Some(error) = &self.error {
            return error.clone();
        }
        if self.loading {
            return format!("Loading {}...", self.current.display());
        }
        let folders = self.entries.iter().filter(|e| e.is_dir()).count();
        let files = self.entries.len() - folders;
        let mut text = format!("{folders} folders, {files} files");
        let chosen = self.selected_entries();
        if !chosen.is_empty() {
            let bytes: u64 = chosen.iter().filter(|e| !e.is_dir()).map(|e| e.size).sum();
            text.push_str(&format!(" | {} selected ({})", chosen.len(), crate::format_util::human_size(bytes)));
        }
        if let Some(note) = &self.status_note {
            text.push_str(&format!(" | {note}"));
        }
        text
    }

    fn select_row(&mut self, row: usize, modifiers: Modifiers) {
        let Some(entry) = self.entries.get(row) else { return };
        if modifiers.shift {
            let anchor = self.anchor.unwrap_or(row);
            let (lo, hi) = (anchor.min(row), anchor.max(row));
            if !modifiers.ctrl {
                self.selected.clear();
            }
            self.selected
                .extend(self.entries.iter().skip(lo).take(hi - lo + 1).map(|e| e.path.clone()));
        } else if modifiers.ctrl {
            let path = entry.path.clone();
            if !self.selected.remove(&path) {
                self.selected.insert(path);
            }
            self.anchor = Some(row);
        } else {
            self.selected.clear();
            self.selected.insert(entry.path.clone());
            self.anchor = Some(row);
        }
    }

    fn open_entry(&mut self, row: usize) -> Task<Msg> {
        let Some(entry) = self.entries.get(row) else {
            return Task::none();
        };
        if entry.is_dir() {
            let path = entry.path.clone();
            return self.navigate(path, true);
        }
        open_external(&entry.path);
        Task::none()
    }

    fn open_selected(&mut self) -> Task<Msg> {
        let rows: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| self.selected.contains(&e.path))
            .map(|(i, _)| i)
            .collect();
        match rows.as_slice() {
            [] => Task::none(),
            [row] => self.open_entry(*row),
            many => {
                for row in many {
                    if let Some(e) = self.entries.get(*row).filter(|e| !e.is_dir()) {
                        open_external(&e.path);
                    }
                }
                Task::none()
            }
        }
    }

    fn trash_selected(&mut self) -> Task<Msg> {
        let paths: Vec<PathBuf> = self.selected_entries().iter().map(|e| e.path.clone()).collect();
        if paths.is_empty() {
            return Task::none();
        }
        Task::run(move || {
            let count = paths.len();
            match mykrut_core::move_to_trash(paths) {
                Ok(_) => Msg::Finished(Ok(format!("{count} moved to trash"))),
                Err(e) => Msg::Finished(Err(e.to_string())),
            }
        })
    }

    fn start_dialog(&mut self, dialog: Dialog, text: String) {
        self.menu = None;
        self.dialog = Some(dialog);
        self.dialog_text = text;
    }

    fn confirm_dialog(&mut self) -> Task<Msg> {
        let Some(dialog) = self.dialog.take() else {
            return Task::none();
        };
        let name = self.dialog_text.trim().to_owned();
        if let Err(e) = mykrut_core::validate_name(&name) {
            self.error = Some(e.to_string());
            return Task::none();
        }
        let parent = self.current.clone();
        Task::run(move || {
            let result = match dialog {
                Dialog::NewFolder => block_on(mykrut_core::create_directory(&parent, &name)).map(|_| "Folder created".to_owned()),
                Dialog::Rename(path) => block_on(mykrut_core::rename_in_place(&path, &name)).map(|_| "Renamed".to_owned()),
            };
            Msg::Finished(result)
        })
    }

    pub fn apply(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Go(path) => return self.navigate(path, true),
            Msg::Back => {
                if let Some(prev) = self.back.pop() {
                    self.forward.push(self.current.clone());
                    return self.navigate(prev, false);
                }
            }
            Msg::Forward => {
                if let Some(next) = self.forward.pop() {
                    self.back.push(self.current.clone());
                    return self.navigate(next, false);
                }
            }
            Msg::Up => {
                if let Some(parent) = self.current.parent().map(Path::to_path_buf) {
                    return self.navigate(parent, true);
                }
            }
            Msg::Home => {
                if let Some(home) = dirs::home_dir() {
                    return self.navigate(home, true);
                }
            }
            Msg::Refresh => return self.load(),
            Msg::Listed { token, result } if token == self.listing_token => {
                self.loading = false;
                match result {
                    Ok(entries) => {
                        self.all = Arc::unwrap_or_clone(entries);
                        self.rebuild();
                    }
                    Err(e) => {
                        warn!(error = %e, "listing failed");
                        self.all.clear();
                        self.entries.clear();
                        self.error = Some(e);
                    }
                }
            }
            Msg::Listed { .. } => {}
            Msg::ShowHidden(value) => {
                self.show_hidden = value;
                self.rebuild();
                self.persist();
            }
            Msg::SortBy(key) => {
                if self.sort_key == key {
                    self.descending = !self.descending;
                } else {
                    self.sort_key = key;
                    self.descending = false;
                }
                self.rebuild();
                self.persist();
            }
            Msg::RowDown { row, modifiers, clicks } => {
                self.menu = None;
                self.select_row(row, modifiers);
                if clicks >= 2 && !modifiers.ctrl && !modifiers.shift {
                    return self.open_entry(row);
                }
            }
            Msg::BackgroundDown => {
                self.menu = None;
                self.selected.clear();
            }
            Msg::OpenMenu(x, y, row) => {
                if let Some(row) = row
                    && self.entries.get(row).is_some_and(|e| !self.selected.contains(&e.path))
                {
                    self.select_row(row, Modifiers::NONE);
                }
                self.menu = Some(MenuState { at: (x, y), on_row: row.is_some() });
            }
            Msg::CloseMenu => self.menu = None,
            Msg::MenuPick(index) => {
                let on_row = self.menu.as_ref().is_some_and(|m| m.on_row);
                self.menu = None;
                return match (on_row, index) {
                    (true, 0) => self.open_selected(),
                    (true, 1) => self.apply(Msg::StartRename),
                    (true, 2) => self.trash_selected(),
                    (true, 3) | (false, 0) => self.apply(Msg::StartNewFolder),
                    _ => self.load(),
                };
            }
            Msg::PathEdited(text) => self.path_text = text,
            Msg::PathSubmit(text) => {
                let path = PathBuf::from(text.trim());
                if path.is_dir() {
                    return self.navigate(path, true);
                }
                self.error = Some(format!("Not a folder: {}", path.display()));
            }
            Msg::Shortcut(key, modifiers) => return self.shortcut(key, modifiers),
            Msg::OpenSelected => return self.open_selected(),
            Msg::TrashSelected => return self.trash_selected(),
            Msg::StartNewFolder => self.start_dialog(Dialog::NewFolder, "New folder".to_owned()),
            Msg::StartRename => {
                if let [entry] = self.selected_entries().as_slice() {
                    let (path, name) = (entry.path.clone(), entry.name().to_owned());
                    self.start_dialog(Dialog::Rename(path), name);
                }
            }
            Msg::DialogInput(text) => self.dialog_text = text,
            Msg::DialogOk => return self.confirm_dialog(),
            Msg::DialogCancel => self.dialog = None,
            Msg::Finished(result) => {
                match result {
                    Ok(note) => self.status_note = Some(note),
                    Err(e) => self.error = Some(e),
                }
                return self.load();
            }
            Msg::SelectAll => {
                self.selected = self.entries.iter().map(|e| e.path.clone()).collect();
            }
        }
        Task::none()
    }

    fn shortcut(&mut self, key: Key, modifiers: Modifiers) -> Task<Msg> {
        match (key, modifiers.ctrl) {
            (Key::Delete, false) => self.trash_selected(),
            (Key::F(2), _) => self.apply(Msg::StartRename),
            (Key::F(5), _) => self.load(),
            (Key::Enter, false) => self.open_selected(),
            (Key::Backspace, false) => self.apply(Msg::Up),
            (Key::Escape, _) => {
                self.menu = None;
                self.selected.clear();
                Task::none()
            }
            (Key::Char('a'), true) => self.apply(Msg::SelectAll),
            (Key::Char('h'), true) => self.apply(Msg::ShowHidden(!self.show_hidden)),
            (Key::Char('n'), true) if modifiers.shift => self.apply(Msg::StartNewFolder),
            _ => Task::none(),
        }
    }

    fn persist(&self) {
        let mut settings = crate::settings::load();
        settings.show_hidden = self.show_hidden;
        settings.sort_key = self.sort_key.index();
        settings.sort_order = u8::from(self.descending);
        if let Err(e) = crate::settings::save(&settings) {
            warn!(error = %e, "could not save settings");
        }
    }
}

fn open_external(path: &Path) {
    if let Err(e) = opener::open(path) {
        warn!(error = %e, path = %path.display(), "open failed");
    }
}

fn block_on<T>(future: impl std::future::Future<Output = Result<T, mykrut_core::FileOpError>>) -> Result<T, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(future).map_err(|e| e.to_string())
}
