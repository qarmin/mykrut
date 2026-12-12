use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mykrut_core::FileEntry;
use tracing::warn;
use zelazo_app::{Inbox, Modifiers, Task};
use zelazo_raster_cpu::SharedAssets;

use crate::listing::SortKey;
use crate::props::Properties;
use crate::places::{Place, standard_places};
use crate::tab::{Tab, ViewMode};
use crate::settings_ui::thumb_size_from_index;
use crate::undo::UndoOp;
use crate::thumbs::Thumbs;
use crate::transfer::{ClipboardJob, Transfer};

const BULK_OPEN_CONFIRM_AT: usize = 5;
pub const MIN_COLUMN: f32 = 50.0;
pub const MAX_COLUMN: f32 = 400.0;

pub use crate::msg::{Dialog, MenuState, Msg};


pub struct FileManager {
    pub places: Vec<Place>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub next_tab_id: u64,
    pub show_hidden: bool,
    pub sort_key: SortKey,
    pub descending: bool,
    pub dialog: Option<Dialog>,
    pub dialog_text: String,
    pub menu: Option<MenuState>,
    pub status_note: Option<String>,
    pub error: Option<String>,
    pub inbox: Inbox<Msg>,
    pub clipboard: Option<ClipboardJob>,
    pub transfer: Option<Transfer>,
    pub thumbs: Thumbs,
    pub item_size: u32,
    pub undo_stack: Vec<UndoOp>,
    pub redo_stack: Vec<UndoOp>,
    pub dark_theme: bool,
    pub thumb_size_index: u8,
    pub settings_open: bool,
    pub bookmarks: crate::bookmarks::BookmarkStore,
    pub properties: Option<Properties>,
    /// Visibility of the Size, Modified and Type columns.
    pub columns: [bool; 3],
    pub col_widths: [f32; 3],
    pub is_root: bool,
    pub auto_refresh: bool,
    pub mono_icons: bool,
    pub watch: crate::watcher::Watch,
    pub watch_dirty: std::collections::BTreeSet<PathBuf>,
    pub devices: Vec<crate::devices::Device>,
    pub open_with: Option<crate::openwith::OpenWith>,
    /// Tab indices shown in the left and right pane while split view is on.
    pub split: Option<[usize; 2]>,
    /// Share of the files area taken by the left pane.
    pub split_ratio: f32,
}

impl FileManager {
    pub fn new(start: PathBuf) -> Self {
        let persisted = crate::settings::load();
        crate::icons::set_mono(persisted.icon_style == 1);
        let mut first = Tab::new(0, start);
        if persisted.view_mode == 1 {
            first.mode = ViewMode::Grid;
        }
        Self {
            places: standard_places(),
            tabs: vec![first],
            active: 0,
            next_tab_id: 1,
            show_hidden: persisted.show_hidden,
            sort_key: SortKey::from_index(persisted.sort_key),
            descending: persisted.sort_order == 1,
            dialog: None,
            dialog_text: String::new(),
            menu: None,
            status_note: None,
            error: None,
            inbox: Inbox::new(),
            clipboard: None,
            transfer: None,
            thumbs: Thumbs::new(SharedAssets::new(), persisted.thumb_mem_budget_mb).with_size(thumb_size_from_index(persisted.thumb_size)),
            item_size: persisted.grid_px.clamp(64, 256),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            dark_theme: persisted.dark_theme,
            thumb_size_index: persisted.thumb_size,
            settings_open: false,
            bookmarks: crate::bookmarks::load(),
            properties: None,
            columns: [persisted.col_size_visible, persisted.col_modified_visible, persisted.col_kind_visible],
            col_widths: persisted.col_widths.map(|w| w.clamp(MIN_COLUMN, MAX_COLUMN)),
            // SAFETY: geteuid has no preconditions and cannot fail.
            is_root: unsafe { libc::geteuid() } == 0,
            auto_refresh: persisted.auto_refresh,
            mono_icons: persisted.icon_style == 1,
            watch: crate::watcher::Watch::default(),
            watch_dirty: std::collections::BTreeSet::new(),
            devices: Vec::new(),
            open_with: None,
            split: None,
            split_ratio: 0.5,
        }
    }

    pub fn tab(&self) -> &Tab {
        self.tabs.get(self.active).or_else(|| self.tabs.first()).expect("there is always a tab")
    }

    pub fn tab_at(&self, index: usize) -> &Tab {
        self.tabs.get(index).unwrap_or_else(|| self.tab())
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        let index = if self.active < self.tabs.len() { self.active } else { 0 };
        self.tabs.get_mut(index).expect("there is always a tab")
    }

    fn rebuild_all(&mut self) {
        let (hidden, key, descending) = (self.show_hidden, self.sort_key, self.descending);
        for tab in &mut self.tabs {
            tab.rebuild(hidden, key, descending);
        }
    }

    pub fn reload_all(&mut self) -> Task<Msg> {
        Task::batch(self.tabs.iter_mut().map(Tab::load))
    }

    pub fn status(&self) -> String {
        let mut text = self.tab().status();
        if let Some(error) = &self.error {
            return error.clone();
        }
        if let Some(note) = &self.status_note {
            text.push_str(&format!(" | {note}"));
        }
        text
    }

    fn open_entry(&mut self, row: usize) -> Task<Msg> {
        let Some(entry) = self.tab().entry(row) else {
            return Task::none();
        };
        if entry.is_dir() {
            let path = entry.path.clone();
            return self.tab_mut().navigate(path, true);
        }
        open_external(&entry.path);
        Task::none()
    }

    pub(crate) fn open_selected(&mut self) -> Task<Msg> {
        let tab = self.tab();
        let rows: Vec<usize> = tab
            .entries()
            .enumerate()
            .filter(|(_, e)| tab.selected.contains(&e.path))
            .map(|(i, _)| i)
            .collect();
        match rows.as_slice() {
            [] => Task::none(),
            [row] => self.open_entry(*row),
            many => {
                let files: Vec<PathBuf> = many.iter().filter_map(|r| self.tab().entry(*r)).filter(|e| !e.is_dir()).map(|e| e.path.clone()).collect();
                if files.len() >= BULK_OPEN_CONFIRM_AT {
                    self.dialog = Some(Dialog::ConfirmOpen(files));
                } else {
                    for path in &files {
                        open_external(path);
                    }
                }
                Task::none()
            }
        }
    }

    pub(crate) fn trash_selected(&self) -> Task<Msg> {
        let paths = self.tab().selected_paths();
        if paths.is_empty() {
            return Task::none();
        }
        Task::run(move || {
            let count = paths.len();
            match mykrut_core::move_to_trash(&paths) {
                Ok(_) => Msg::Done { note: format!("{count} moved to trash"), op: Some(UndoOp::Trash { paths }) },
                Err(e) => Msg::Finished(Err(e.to_string())),
            }
        })
    }

    pub(crate) fn start_dialog(&mut self, dialog: Dialog, text: String) {
        self.menu = None;
        self.dialog = Some(dialog);
        self.dialog_text = text;
    }

    fn confirm_dialog(&mut self) -> Task<Msg> {
        let Some(dialog) = self.dialog.take() else {
            return Task::none();
        };
        match &dialog {
            Dialog::ConfirmEmptyTrash => return crate::actions::empty_trash_task(),
            Dialog::ConfirmOpen(paths) => {
                for path in paths {
                    open_external(path);
                }
                return Task::none();
            }
            _ => {}
        }
        if let Dialog::RemotePassword { uri, .. } = dialog {
            let password = std::mem::take(&mut self.dialog_text);
            return self.apply_remote(Msg::RemotePassword(uri, password));
        }
        if let Dialog::Compress(paths) = dialog {
            let (dir, name) = (self.tab().current.clone(), self.dialog_text.trim().to_owned());
            self.status_note = Some("Compressing...".to_owned());
            return Task::run(move || match crate::archive::compress(&dir, &name, &paths) {
                Ok(path) => Msg::Done { note: "Archive created".to_owned(), op: Some(UndoOp::Create { path }) },
                Err(e) => Msg::Finished(Err(e)),
            });
        }
        if let Dialog::BulkRename(paths) = dialog {
            let pattern = self.dialog_text.clone();
            return Task::run(move || match crate::bulk::apply(&paths, &pattern) {
                Ok(ops) => Msg::Done { note: format!("Renamed {}", ops.len()), op: Some(UndoOp::Batch(ops)) },
                Err(e) => Msg::Finished(Err(e)),
            });
        }
        if let Dialog::ConfirmDelete(paths) = dialog {
            return Task::run(move || {
                let count = paths.len();
                match block_on(mykrut_core::delete_permanently(paths)) {
                    Ok(_) => Msg::Finished(Ok(format!("{count} deleted"))),
                    Err(e) => Msg::Finished(Err(e)),
                }
            });
        }
        let name = self.dialog_text.trim().to_owned();
        if let Err(e) = mykrut_core::validate_name(&name) {
            self.error = Some(e.to_string());
            return Task::none();
        }
        let parent = self.tab().current.clone();
        Task::run(move || {
            let result = match dialog {
                Dialog::NewFolder => block_on(mykrut_core::create_directory(&parent, &name))
                    .map(|path| ("Folder created".to_owned(), Some(UndoOp::Create { path }))),
                Dialog::NewFile => create_file(&parent, &name)
                    .map(|path| ("File created".to_owned(), Some(UndoOp::Create { path }))),
                Dialog::Rename(path) => block_on(mykrut_core::rename_in_place(&path, &name))
                    .map(|to| ("Renamed".to_owned(), Some(UndoOp::Rename { from: path, to }))),
                Dialog::ConfirmDelete(_) | Dialog::BulkRename(_) | Dialog::Compress(_) | Dialog::RemotePassword { .. } | Dialog::ConfirmEmptyTrash | Dialog::ConfirmOpen(_) => Ok((String::new(), None)),
            };
            match result {
                Ok((note, op)) => Msg::Done { note, op },
                Err(e) => Msg::Finished(Err(e)),
            }
        })
    }

    fn listed(&mut self, tab: u64, token: u64, result: Result<Arc<Vec<FileEntry>>, String>) -> Task<Msg> {
        let (hidden, key, descending) = (self.show_hidden, self.sort_key, self.descending);
        let Some(target) = self.tabs.iter_mut().find(|t| t.id == tab && t.listing_token == token) else {
            return Task::none();
        };
        target.loading = false;
        target.free_space = mykrut_core::disk_space::query(&target.current);
        match result {
            Ok(entries) => {
                let listing = Arc::unwrap_or_clone(entries);
                match &mut target.search {
                    Some(search) => search.stash = listing,
                    None => {
                        target.all = listing;
                        target.rebuild(hidden, key, descending);
                    }
                }
            }
            Err(e) => {
                warn!(error = %e, "listing failed");
                target.clear_listing();
                target.error = Some(e);
            }
        }
        self.sync_watch();
        self.pump_thumbnails()
    }

    pub(crate) fn pump_thumbnails(&mut self) -> Task<Msg> {
        let shown: Vec<usize> = match self.split {
            Some(pair) => pair.to_vec(),
            None => vec![self.active.min(self.tabs.len() - 1)],
        };
        let Self { tabs, thumbs, .. } = self;
        let panes: Vec<(usize, &Tab)> =
            shown.into_iter().filter_map(|i| tabs.get(i).filter(|t| t.mode == ViewMode::Grid).map(|t| (i, t))).collect();
        if panes.is_empty() {
            return Task::none();
        }
        thumbs.pump(&panes)
    }

    fn set_active(&mut self, index: usize) {
        let active = self.active;
        let slot = self.split.as_mut().filter(|p| !p.contains(&index)).and_then(|p| p.iter_mut().find(|t| **t == active));
        if let Some(slot) = slot {
            *slot = index;
        }
        self.active = index;
    }

    fn toggle_split(&mut self) -> Task<Msg> {
        if self.split.take().is_some() {
            return Task::none();
        }
        let left = self.active;
        self.new_tab();
        self.active = left;
        self.split = Some([left, left + 1]);
        self.tabs.get_mut(left + 1).map_or_else(Task::none, Tab::load)
    }

    pub(crate) fn other_pane(&self) -> Option<usize> {
        let pair = self.split?;
        pair.into_iter().find(|&t| t != self.active)
    }

    pub(crate) fn new_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = self.tab().duplicate(id);
        self.tabs.insert(self.active + 1, tab);
        self.active += 1;
    }

    fn close_tab(&mut self, index: usize) {
        if self.tabs.len() > 1 && index < self.tabs.len() {
            self.split = None;
            self.tabs.remove(index);
            if self.active > index || self.active >= self.tabs.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
    }

    pub fn apply(&mut self, msg: Msg) -> Task<Msg> {
        if matches!(
            msg,
            Msg::Go(_) | Msg::Back | Msg::Forward | Msg::Up | Msg::Home | Msg::Refresh | Msg::NewTab | Msg::SelectTab(_)
        ) {
            self.error = None;
        }
        match msg {
            Msg::Go(path) => return self.tab_mut().navigate(path, true),
            Msg::Back => return self.tab_mut().go_back(),
            Msg::Forward => return self.tab_mut().go_forward(),
            Msg::Up => return self.tab_mut().go_up(),
            Msg::Home => {
                if let Some(home) = dirs::home_dir() {
                    return self.tab_mut().navigate(home, true);
                }
            }
            Msg::Refresh => return self.tab_mut().load(),
            Msg::Listed { tab, token, result } => return self.listed(tab, token, result),
            Msg::ShowHidden(value) => {
                self.show_hidden = value;
                self.rebuild_all();
                self.persist();
            }
            Msg::SortBy(key) => {
                if self.sort_key == key {
                    self.descending = !self.descending;
                } else {
                    self.sort_key = key;
                    self.descending = false;
                }
                self.rebuild_all();
                self.persist();
            }
            Msg::RowDown { row, modifiers, clicks } => {
                self.menu = None;
                self.tab_mut().select_row(row, modifiers);
                if clicks >= 2 && !modifiers.ctrl && !modifiers.shift {
                    return self.open_entry(row);
                }
            }
            Msg::BackgroundDown => {
                self.menu = None;
                self.tab_mut().selected.clear();
            }
            Msg::OpenMenu(x, y, row) => {
                let outside = row.is_some_and(|r| {
                    let tab = self.tab();
                    tab.entry(r).is_some_and(|e| !tab.selected.contains(&e.path))
                });
                if let (Some(row), true) = (row, outside) {
                    self.tab_mut().select_row(row, Modifiers::NONE);
                }
                self.menu = Some(MenuState { at: (x, y), actions: crate::menu::actions_for(row.is_some()) });
            }
            Msg::CloseMenu => self.menu = None,
            Msg::TrashSelected => return self.trash_selected(),
            Msg::MenuPick(index) => {
                let action = self.menu.as_ref().and_then(|m| m.actions.get(index).copied());
                self.menu = None;
                return action.map_or_else(Task::none, |a| self.run_action(a));
            }
            Msg::PathEdited(text) => self.tab_mut().path_text = text,
            Msg::EditPath => {
                let tab = self.tab_mut();
                tab.editing_path = true;
                tab.path_text = tab.current.display().to_string();
                return Task::focus("path");
            }
            Msg::PathSubmit(text) if crate::remote::is_remote_uri(&text) => return self.apply_remote(Msg::RemoteOpen(text.trim().to_owned())),
            Msg::PathSubmit(text) => {
                let path = PathBuf::from(text.trim());
                if path.is_dir() {
                    return self.tab_mut().navigate(path, true);
                }
                self.error = Some(format!("Not a folder: {}", path.display()));
                self.tab_mut().editing_path = false;
            }
            Msg::Shortcut(key, modifiers, nav) => return self.shortcut(key, modifiers, nav),
            Msg::StartNewFile => self.start_dialog(Dialog::NewFile, "New file.txt".to_owned()),
            Msg::StartNewFolder => self.start_dialog(Dialog::NewFolder, "New folder".to_owned()),
            Msg::StartRename => {
                if let [entry] = self.tab().selected_entries().as_slice() {
                    let (path, name) = (entry.path.clone(), entry.name().to_owned());
                    self.start_dialog(Dialog::Rename(path), name);
                }
            }
            Msg::Extract => {
                let archives: Vec<PathBuf> =
                    self.tab().selected_entries().iter().filter(|e| crate::archive::is_archive_entry(e)).map(|e| e.path.clone()).collect();
                if archives.is_empty() {
                    return Task::none();
                }
                self.status_note = Some("Extracting...".to_owned());
                return Task::run(move || {
                    let mut ops = Vec::new();
                    for archive in &archives {
                        match crate::archive::extract(archive) {
                            Ok(path) => ops.push(UndoOp::Create { path }),
                            Err(e) => return Msg::Finished(Err(e)),
                        }
                    }
                    Msg::Done { note: format!("Extracted {}", ops.len()), op: Some(UndoOp::Batch(ops)) }
                });
            }
            Msg::StartCompress => {
                let paths = self.tab().selected_paths();
                if !paths.is_empty() {
                    let name = match paths.as_slice() {
                        [single] => crate::archive::default_archive_name(single),
                        _ => "archive.zip".to_owned(),
                    };
                    self.start_dialog(Dialog::Compress(paths), name);
                }
            }
            Msg::StartBulkRename => {
                let paths = self.tab().selected_paths();
                if paths.len() >= 2 {
                    self.start_dialog(Dialog::BulkRename(paths), crate::bulk::DEFAULT_PATTERN.to_owned());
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
                return self.reload_all();
            }
            Msg::SelectAll => self.tab_mut().select_all(),
            Msg::NewTab => {
                self.split = None;
                self.new_tab();
                return self.tab_mut().load();
            }
            Msg::CloseTab(index) => self.close_tab(index),
            Msg::SelectTab(index) => {
                if index < self.tabs.len() {
                    self.set_active(index);
                }
            }
            Msg::CycleTab(forward) => {
                let n = self.tabs.len();
                let next = match self.other_pane() {
                    Some(other) => other,
                    None if forward => (self.active + 1) % n,
                    None => (self.active + n - 1) % n,
                };
                self.set_active(next);
            }
            Msg::ToggleSplit => return self.toggle_split(),
            Msg::SplitResize(ratio) => self.split_ratio = ratio.clamp(0.1, 0.9),
            Msg::Activate(tab, inner) => {
                if tab < self.tabs.len() {
                    self.set_active(tab);
                }
                return self.apply(*inner);
            }
            Msg::ToggleView => {
                let tab = self.tab_mut();
                tab.mode = match tab.mode {
                    ViewMode::List => ViewMode::Grid,
                    ViewMode::Grid => ViewMode::List,
                };
                self.persist();
                return Task::batch([self.pump_thumbnails(), Task::timer("thumbs", Duration::from_millis(250), Msg::ThumbTick)]);
            }
            Msg::GridScrolled(_) | Msg::ThumbTick => return self.pump_thumbnails(),
            Msg::ThumbReady { path, ready } => {
                self.thumbs.finished(path, ready);
                return self.pump_thumbnails();
            }
            Msg::Zoom(delta) => {
                self.item_size = (self.item_size as i32 + delta).clamp(64, 256) as u32;
            }
            Msg::Undo | Msg::Redo | Msg::UndoDone { .. } | Msg::Done { .. } => return self.apply_undo(msg),
            Msg::OpenSettings | Msg::CloseSettings | Msg::SetDarkTheme(_) | Msg::SetThumbSize(_) | Msg::SetItemSize(_) | Msg::SetColumn(..) | Msg::SetMonoIcons(_) | Msg::ResizeColumn(..) => {
                return self.apply_settings(&msg);
            }
            Msg::ApplyTheme => return Task::set_theme(crate::settings_ui::theme_for(self.dark_theme)),
            Msg::AddBookmark | Msg::RemoveBookmark(_) | Msg::OpenInNewTab => return self.apply_places(msg),
            Msg::SearchOpen
            | Msg::SearchClose
            | Msg::SearchEdited(_)
            | Msg::SearchStart { .. }
            | Msg::SearchBatch { .. }
            | Msg::SearchDone { .. } => return self.apply_search(msg),
            Msg::SetAutoRefresh(_) | Msg::WatchChanged(_) | Msg::WatchRefresh => return self.apply_watch(msg),
            Msg::DevicesTick
            | Msg::DevicesListed(_)
            | Msg::OpenDevice(_)
            | Msg::UnmountDevice(_)
            | Msg::DeviceMounted(_) => return self.apply_devices(msg),
            Msg::RemoteOpen(_) | Msg::RemotePassword(..) | Msg::RemoteMountDone { .. } => return self.apply_remote(msg),
            Msg::ShowOpenWith
            | Msg::CloseOpenWith
            | Msg::OpenWithPick(_)
            | Msg::OpenWithDefault(_)
            | Msg::OpenWithCommand(_)
            | Msg::OpenWithRun => return self.apply_open_with(msg),
            Msg::ShowProperties | Msg::CloseProperties | Msg::PropsMode(..) | Msg::PropsApplyMode | Msg::PropsCount(..) => return self.apply_props(&msg),
            other => return self.apply_transfer(other),
        }
        Task::none()
    }

    pub(crate) fn persist(&self) {
        let mut settings = crate::settings::load();
        settings.show_hidden = self.show_hidden;
        settings.sort_key = self.sort_key.index();
        settings.sort_order = u8::from(self.descending);
        settings.dark_theme = self.dark_theme;
        settings.thumb_size = self.thumb_size_index;
        settings.grid_px = self.item_size;
        settings.auto_refresh = self.auto_refresh;
        settings.col_widths = self.col_widths;
        settings.icon_style = u8::from(self.mono_icons);
        [settings.col_size_visible, settings.col_modified_visible, settings.col_kind_visible] = self.columns;
        settings.view_mode = u8::from(self.tab().mode == ViewMode::Grid);
        if let Err(e) = crate::settings::save(&settings) {
            warn!(error = %e, "could not save settings");
        }
    }
}

fn create_file(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let path = parent.join(name);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map(|_| path)
        .map_err(|e| format!("{name}: {e}"))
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
