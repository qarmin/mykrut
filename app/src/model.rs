use std::{fmt::Write as _, path::PathBuf, time::Duration};

use tracing::warn;
use zelazo::{
    app::{Inbox, Task},
    raster::SharedAssets,
};

use crate::{
    listing::Sort,
    places::{Place, standard_places},
    props::Properties,
    settings_ui::thumb_size_from_index,
    tab::{Tab, ViewMode},
    thumbs::Thumbs,
    transfer::{ClipboardJob, Transfer},
    undo::UndoOp,
    view::{ITEM_SIZE_RANGE, ROW_HEIGHT, ROW_HEIGHT_RANGE},
};

pub const MIN_COLUMN: f32 = 50.0;
pub const MAX_COLUMN: f32 = 400.0;

pub use crate::msg::{Dialog, MenuState, Msg};

const SPLIT_RATIO_RANGE: (f32, f32) = (0.1, 0.9);
/// Below the XDG data folder, where the scripts of the item menu live.
const SCRIPTS_SUBDIR: &str = "mykrut/scripts";

pub struct FileManager {
    pub places: Vec<Place>,
    pub root_usage: Option<f32>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub next_tab_id: u64,
    pub show_hidden: bool,
    /// The order of a folder with no choice of its own.
    pub default_sort: Sort,
    /// The order chosen for a folder by clicking a header there.
    pub folder_sorts: std::collections::HashMap<std::path::PathBuf, Sort>,
    /// The view last chosen in a folder; other folders open in `default_view`, the view chosen last anywhere.
    pub folder_views: std::collections::HashMap<std::path::PathBuf, ViewMode>,
    pub default_view: ViewMode,
    pub dialog: Option<Dialog>,
    pub dialog_text: String,
    pub compress_password: String,
    pub menu: Option<MenuState>,
    pub status_note: Option<String>,
    pub band: Option<crate::band::Band>,
    pub band_base: Option<Vec<(std::path::PathBuf, crate::selection::Picked)>>,
    pub band_edge: crate::band_edge::Edge,
    pub band_edge_layout: Option<crate::band::BandLayout>,
    /// An edge tick is scheduled; it reschedules itself while the band is held in an edge zone.
    pub band_ticking: bool,
    /// The press began on an already selected row: dragging moves the selection instead of drawing a band.
    pub drag_files: bool,
    /// What a file drag carries and the folder it left, kept apart from the selection: a folder that springs open
    /// under the drag replaces the listing and the selection with it.
    pub drag_paths: Vec<std::path::PathBuf>,
    pub drag_from: std::path::PathBuf,
    /// Where the dragged files are, in the content of the pane they came from; the ghost follows it.
    pub drag_ghost: Option<(f32, f32)>,
    /// The folder row (tab, row) the dragged files would land in.
    pub drop_target: Option<(usize, usize)>,
    /// The tab label under the dragged files.
    pub drop_tab: Option<usize>,
    pub error: Option<String>,
    pub inbox: Inbox<Msg>,
    pub clipboard: Option<ClipboardJob>,
    pub window_title: String,
    /// Copies and moves running now, oldest first.
    pub transfers: Vec<Transfer>,
    pub next_transfer_id: u64,
    pub thumbs: Thumbs,
    pub item_size: u32,
    pub row_px: f32,
    pub row_exact: f32,
    pub themed_text_size: u32,
    pub item_exact: f32,
    pub undo_stack: Vec<UndoOp>,
    pub redo_stack: Vec<UndoOp>,
    pub dark_theme: bool,
    /// Where "new document" templates come from (the XDG templates folder).
    pub templates_dir: Option<PathBuf>,
    /// Executables offered in the item menu to run on the selection.
    pub scripts_dir: Option<PathBuf>,
    pub thumb_size_index: u8,
    pub settings_open: bool,
    pub bookmarks: crate::bookmarks::BookmarkStore,
    pub servers: crate::servers::ServerStore,
    pub properties: Option<Properties>,
    pub preview: Option<crate::preview::Preview>,
    /// Visibility of the Size, Modified and Type columns.
    pub columns: [bool; 3],
    pub col_widths: [f32; 3],
    pub is_root: bool,
    pub auto_refresh: bool,
    pub mono_icons: bool,
    pub watch: crate::watcher::Watch,
    pub watch_dirty: std::collections::BTreeSet<PathBuf>,
    pub devices: Vec<crate::devices::Device>,
    pub devices_watched: bool,
    pub window_seen: crate::window_size::Seen,
    pub saved_window: (u32, u32),
    /// Kept up to date by the window; saved with the size by the window timer.
    pub window_maximized: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub saved_maximized: bool,
    pub open_with: Option<crate::openwith::OpenWith>,
    /// Tab indices shown in the left and right pane while split view is on.
    pub split: Option<[usize; 2]>,
    /// Share of the files area taken by the left pane.
    pub split_ratio: f32,
    pub sidebar_px: f32,
}

impl FileManager {
    /// Small wheel steps must add up, so the unrounded size is kept and the shown one is rounded from it.
    fn zoom_rows(&mut self, scale: f32) {
        self.row_exact = (self.row_exact * scale).clamp(ROW_HEIGHT_RANGE.0, ROW_HEIGHT_RANGE.1);
        self.row_px = self.row_exact.round();
    }

    fn zoom_items(&mut self, scale: f32) {
        self.item_exact = (self.item_exact * scale).clamp(ITEM_SIZE_RANGE.0, ITEM_SIZE_RANGE.1);
        self.item_size = self.item_exact.round() as u32;
    }

    pub(crate) fn set_item_size(&mut self, px: u32) {
        self.item_size = px.clamp(ITEM_SIZE_RANGE.0 as u32, ITEM_SIZE_RANGE.1 as u32);
        self.item_exact = self.item_size as f32;
    }

    pub(crate) fn set_row_px(&mut self, px: f32) {
        self.row_exact = px.clamp(ROW_HEIGHT_RANGE.0, ROW_HEIGHT_RANGE.1);
        self.row_px = self.row_exact.round();
    }

    pub fn new(start: PathBuf) -> Self {
        let persisted = crate::settings::load();
        crate::icons::set_mono(persisted.icon_style == 1);
        let inbox = Inbox::new();
        let mut first = Tab::new(0, start);
        let default_view = ViewMode::from_index(persisted.view_mode);
        let folder_views: std::collections::HashMap<_, _> = persisted
            .folder_views
            .iter()
            .map(|(path, &mode)| (std::path::PathBuf::from(path), ViewMode::from_index(mode)))
            .collect();
        first.mode = folder_views.get(&first.current).copied().unwrap_or(default_view);
        let mut app = Self {
            places: standard_places(),
            root_usage: crate::devices::used_fraction(std::path::Path::new("/")).map(|p| p as f32 / 100.0),
            tabs: vec![first],
            active: 0,
            next_tab_id: 1,
            show_hidden: persisted.show_hidden,
            default_sort: Sort::from_indexes(persisted.sort_key, persisted.sort_order),
            folder_sorts: persisted
                .folder_sorts
                .iter()
                .map(|(path, &(key, order))| (std::path::PathBuf::from(path), Sort::from_indexes(key, order)))
                .collect(),
            folder_views,
            default_view,
            dialog: None,
            dialog_text: String::new(),
            compress_password: String::new(),
            menu: None,
            status_note: None,
            band: None,
            band_base: None,
            band_edge: crate::band_edge::Edge::default(),
            band_edge_layout: None,
            band_ticking: false,
            templates_dir: dirs::template_dir(),
            scripts_dir: dirs::data_dir().map(|d| d.join(SCRIPTS_SUBDIR)),
            drag_files: false,
            drag_paths: Vec::new(),
            drag_from: std::path::PathBuf::new(),
            drag_ghost: None,
            drop_target: None,
            drop_tab: None,
            error: None,
            inbox,
            clipboard: None,
            window_title: String::new(),
            transfers: Vec::new(),
            next_transfer_id: 0,
            thumbs: Thumbs::new(SharedAssets::new(), persisted.thumb_mem_budget_mb)
                .with_size(thumb_size_from_index(persisted.thumb_size)),
            item_size: persisted.grid_px.clamp(64, 256),
            row_px: persisted
                .list_row_px
                .clamp(ROW_HEIGHT_RANGE.0, ROW_HEIGHT_RANGE.1)
                .round(),
            themed_text_size: 0,
            row_exact: persisted.list_row_px.clamp(ROW_HEIGHT_RANGE.0, ROW_HEIGHT_RANGE.1),
            item_exact: persisted.grid_px.clamp(64, 256) as f32,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            dark_theme: persisted.dark_theme,
            thumb_size_index: persisted.thumb_size,
            settings_open: false,
            bookmarks: crate::bookmarks::load(),
            servers: crate::servers::load(),
            properties: None,
            preview: None,
            columns: [
                persisted.col_size_visible,
                persisted.col_modified_visible,
                persisted.col_kind_visible,
            ],
            col_widths: persisted.col_widths.map(|w| w.clamp(MIN_COLUMN, MAX_COLUMN)),
            // SAFETY: geteuid has no preconditions and cannot fail.
            is_root: unsafe { libc::geteuid() } == 0,
            auto_refresh: persisted.auto_refresh,
            mono_icons: persisted.icon_style == 1,
            watch: crate::watcher::Watch::default(),
            watch_dirty: std::collections::BTreeSet::new(),
            devices: Vec::new(),
            devices_watched: false,
            window_seen: crate::window_size::Seen::default(),
            saved_window: persisted.window_size,
            window_maximized: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(persisted.window_maximized)),
            saved_maximized: persisted.window_maximized,
            open_with: None,
            split: None,
            split_ratio: persisted.split_ratio.clamp(SPLIT_RATIO_RANGE.0, SPLIT_RATIO_RANGE.1),
            sidebar_px: persisted.sidebar_width.clamp(120, 500) as f32,
        };
        app.themed_text_size = app.text_size_sum();
        app
    }

    pub fn tab(&self) -> &Tab {
        self.tabs
            .get(self.active)
            .or_else(|| self.tabs.first())
            .expect("there is always a tab")
    }

    pub fn tab_at(&self, index: usize) -> &Tab {
        self.tabs.get(index).unwrap_or_else(|| self.tab())
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        let index = if self.active < self.tabs.len() { self.active } else { 0 };
        self.tabs.get_mut(index).expect("there is always a tab")
    }

    fn rebuild_all(&mut self) {
        let hidden = self.show_hidden;
        for tab in &mut self.tabs {
            tab.rebuild(hidden);
        }
    }

    pub fn reload_all(&mut self) -> Task<Msg> {
        Task::batch(self.tabs.iter_mut().map(Tab::load))
    }

    pub fn status(&self) -> String {
        let mut text = self.tab().status();
        if crate::mock::is_mock() {
            text.insert_str(0, "MOCK MODE | ");
        }
        if let Some(error) = &self.error {
            return error.clone();
        }
        if let Some(note) = &self.status_note {
            let _ = write!(text, " | {note}");
        }
        text
    }

    pub(crate) fn pump_thumbnails(&mut self) -> Task<Msg> {
        let shown: Vec<usize> = match self.split {
            Some(pair) => pair.to_vec(),
            None => vec![self.active.min(self.tabs.len() - 1)],
        };
        let Self { tabs, thumbs, .. } = self;
        let panes: Vec<(usize, &Tab)> = shown
            .into_iter()
            .filter_map(|i| tabs.get(i).filter(|t| t.mode == ViewMode::Grid).map(|t| (i, t)))
            .collect();
        if panes.is_empty() {
            return Task::none();
        }
        thumbs.pump(&panes)
    }

    pub(crate) fn text_scale(&self) -> f32 {
        self.list_zoom()
    }

    fn text_size_sum(&self) -> u32 {
        crate::settings_ui::theme_for(self.dark_theme, self.text_scale())
            .typography
            .get("list")
            .map_or(0, |t| t.size as u32)
    }

    /// The theme is replaced only when a zoom step changes the rounded list text size, not on every wheel notch.
    fn text_theme_task(&mut self) -> Task<Msg> {
        let size = self.text_size_sum();
        if size == self.themed_text_size {
            return Task::none();
        }
        self.themed_text_size = size;
        Task::set_theme(crate::settings_ui::theme_for(self.dark_theme, self.text_scale()))
    }

    pub fn apply(&mut self, msg: Msg) -> Task<Msg> {
        let theme = self.apply_msg(msg);
        Task::batch([theme, self.text_theme_task()])
    }

    fn apply_msg(&mut self, msg: Msg) -> Task<Msg> {
        if matches!(
            msg,
            Msg::Go(_)
                | Msg::Back
                | Msg::Forward
                | Msg::Up
                | Msg::Home
                | Msg::Refresh
                | Msg::NewTab
                | Msg::SelectTab(_)
        ) {
            self.error = None;
        }
        match msg {
            Msg::Go(path) => return self.tab_mut().navigate(path, true),
            Msg::OpenLocation => {
                let target = match self.tab().selected_entries().as_slice() {
                    [only] => only
                        .path
                        .parent()
                        .map(|parent| (parent.to_path_buf(), only.path.clone())),
                    _ => None,
                };
                let Some((folder, path)) = target else {
                    return Task::none();
                };
                let task = self.tab_mut().navigate(folder, true);
                self.tab_mut().locate = Some(path);
                return task;
            }
            Msg::Back => return self.tab_mut().go_back(),
            Msg::Forward => return self.tab_mut().go_forward(),
            Msg::Up => return self.tab_mut().go_up(),
            Msg::Home => {
                if let Some(home) = dirs::home_dir() {
                    return self.tab_mut().navigate(home, true);
                }
            }
            Msg::Refresh => return self.tab_mut().load(),
            Msg::Preview(preview) => self.preview(preview),
            Msg::WindowSizeTick => return self.window_tick(),
            Msg::Listed {
                tab,
                token,
                result,
                free_space,
            } => return self.listed(tab, token, result, free_space),
            Msg::ListedChunk { tab, token, entries } => return self.listed_chunk(tab, token, &entries),
            Msg::ShowHidden(value) => {
                self.show_hidden = value;
                self.rebuild_all();
                self.persist();
            }
            Msg::SortBy(key) => {
                let hidden = self.show_hidden;
                let tab = self.tab_mut();
                tab.sort = tab.sort.clicked(key);
                tab.rebuild(hidden);
                let (folder, sort) = (tab.current.clone(), tab.sort);
                self.folder_sorts.insert(folder, sort);
                self.persist();
            }
            Msg::RowDown { row, modifiers, clicks } => {
                self.menu = None;
                let was_selected = self
                    .tab()
                    .entry(row)
                    .is_some_and(|e| self.tab().selected.contains(&e.path));
                self.tab_mut().select_row(row, modifiers);
                self.begin_press(modifiers.ctrl);
                self.drag_files = was_selected && !modifiers.ctrl && !modifiers.shift;
                if self.drag_files {
                    self.drag_paths = self.tab().selected_paths();
                    self.drag_from = self.tab().current.clone();
                }
                self.drag_ghost = None;
                if clicks >= 2 && !modifiers.ctrl && !modifiers.shift {
                    return self.open_entry(row);
                }
            }
            Msg::Band {
                at,
                delta,
                layout,
                edge,
            } => {
                if self.drag_files {
                    self.drag_ghost = Some(at);
                    let count = self.drag_paths.len();
                    self.status_note = Some(format!(
                        "Dragging {count} item(s): release on a folder or on the other pane"
                    ));
                } else {
                    self.band_step(at, delta, layout);
                }
                return self.band_edge_moved(edge, layout);
            }
            Msg::BandEdgeTick => return self.band_edge_tick(),
            Msg::BandEnd => {
                self.band = None;
                self.band_edge_stop();
            }
            Msg::ZoomReset => {
                match self.tab().mode {
                    ViewMode::List => self.set_row_px(ROW_HEIGHT),
                    ViewMode::Grid => self.set_item_size(crate::settings::DEFAULT_GRID_PX),
                }
                self.persist();
            }
            Msg::TabHover { tab, over } => {
                if over && self.drag_files {
                    self.drop_tab = Some(tab);
                    return crate::spring::wait(Msg::SpringTab(tab));
                } else if self.drop_tab == Some(tab) {
                    self.drop_tab = None;
                }
            }
            Msg::DropOver { tab, row, over } => {
                if over && self.drag_files {
                    self.drop_target = Some((tab, row));
                    return crate::spring::wait(Msg::SpringOpen { tab, row });
                } else if self.drop_target == Some((tab, row)) {
                    self.drop_target = None;
                }
            }
            Msg::SpringOpen { tab, row } => return self.spring_open(tab, row),
            Msg::SpringTab(tab) => self.spring_tab(tab),
            Msg::DragEnd { at, layout, pane_w } => return self.drag_end(at, layout, pane_w),
            Msg::BackgroundDown => {
                self.menu = None;
                self.drag_files = false;
                self.drop_target = None;
                self.begin_press(false);
                self.tab_mut().selected.clear();
            }
            Msg::OpenMenu(x, y, row) => self.open_menu(x, y, row),
            Msg::BookmarkMenu(x, y, path) => {
                self.menu = Some(MenuState {
                    at: (x, y),
                    actions: vec![crate::menu::Action::RemoveBookmark],
                    default_app: None,
                    bookmark: Some(path),
                    all_archives: false,
                    templates: Vec::new(),
                    scripts: Vec::new(),
                });
            }
            Msg::CloseMenu => self.menu = None,
            Msg::TrashSelected => return self.trash_selected(),
            Msg::MenuPick(index) => return self.pick_menu(index),
            Msg::PathEdited(text) => self.tab_mut().path_text = text,
            Msg::CompletePath => return self.complete_path(),
            Msg::EditPath => {
                let tab = self.tab_mut();
                tab.editing_path = true;
                tab.path_text = tab.current.display().to_string();
                return Task::focus(crate::pane_bar::PATH_FIELD);
            }
            Msg::PathSubmit(text) if crate::remote::is_remote_uri(&text) => {
                return self.apply_remote(Msg::RemoteOpen(text.trim().to_owned()));
            }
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
                let archives: Vec<PathBuf> = self
                    .tab()
                    .selected_entries()
                    .iter()
                    .filter(|e| crate::archive::is_archive_entry(e))
                    .map(|e| e.path.clone())
                    .collect();
                return self.extract_task(archives, None);
            }
            Msg::ExtractNeedsPassword { archives, retry } => {
                self.status_note = None;
                self.start_dialog(Dialog::ExtractPassword { archives, retry }, String::new());
            }
            Msg::StartCompress => {
                let paths = self.tab().selected_paths();
                if !paths.is_empty() {
                    let name = match paths.as_slice() {
                        [single] => crate::archive::default_archive_name(single),
                        _ => "archive.zip".to_owned(),
                    };
                    self.compress_password.clear();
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
            Msg::CompressFormat(format) => self.dialog_text = format.rename(&self.dialog_text),
            Msg::CompressPassword(text) => self.compress_password = text,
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
            Msg::InvertSelection => self.tab_mut().invert_selection(),
            Msg::StartSelectPattern => self.start_dialog(Dialog::SelectPattern, String::new()),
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
            Msg::Nop => {}
            Msg::MoveTab { from, to } => self.move_tab(from, to),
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
            Msg::SidebarResize(px) => {
                self.sidebar_px = px.clamp(120.0, 500.0);
                self.persist();
            }
            Msg::SplitResize(ratio) => self.split_ratio = ratio.clamp(SPLIT_RATIO_RANGE.0, SPLIT_RATIO_RANGE.1),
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
                let (folder, mode) = (tab.current.clone(), tab.mode);
                self.folder_views.insert(folder, mode);
                self.default_view = mode;
                self.persist();
                return Task::batch([
                    self.pump_thumbnails(),
                    Task::timer("thumbs", Duration::from_millis(250), Msg::ThumbTick),
                ]);
            }
            Msg::GridVisible { tab, range } => {
                if let Some(tab) = self.tabs.get_mut(tab) {
                    tab.visible = range;
                }
                return self.pump_thumbnails();
            }
            Msg::ThumbTick => return self.pump_thumbnails(),
            Msg::ThumbReady { path, ready } => {
                self.thumbs.finished(path, ready);
                return self.pump_thumbnails();
            }
            Msg::Zoom(delta) => {
                match self.tab().mode {
                    ViewMode::List => self.zoom_rows(1.0 + delta as f32 / 128.0),
                    ViewMode::Grid => self.set_item_size((self.item_size as i32 + delta).max(0) as u32),
                }
                self.persist();
            }
            Msg::ZoomBy(scale) => {
                match self.tab().mode {
                    ViewMode::List => self.zoom_rows(scale),
                    ViewMode::Grid => self.zoom_items(scale),
                }
                self.persist();
            }
            Msg::SetZoom(value) => {
                match self.tab().mode {
                    ViewMode::List => self.set_row_px(value),
                    ViewMode::Grid => self.set_item_size(value as u32),
                }
                self.persist();
            }
            Msg::Undo | Msg::Redo | Msg::UndoDone { .. } | Msg::Done { .. } => return self.apply_undo(msg),
            Msg::OpenSettings
            | Msg::CloseSettings
            | Msg::SetDarkTheme(_)
            | Msg::SetThumbSize(_)
            | Msg::SetItemSize(_)
            | Msg::SetColumn(..)
            | Msg::SetMonoIcons(_)
            | Msg::ResizeColumn(..) => {
                return self.apply_settings(&msg);
            }
            Msg::ApplyTheme => {
                return Task::set_theme(crate::settings_ui::theme_for(self.dark_theme, self.text_scale()));
            }
            Msg::AddBookmark | Msg::RemoveBookmark(_) | Msg::OpenInNewTab => return self.apply_places(msg),
            Msg::SearchOpen
            | Msg::SearchClose
            | Msg::ShowRecent
            | Msg::SearchEdited(_)
            | Msg::SearchKind(_)
            | Msg::SearchDate(_)
            | Msg::SearchSize(_)
            | Msg::SearchContents(_)
            | Msg::SearchStart { .. }
            | Msg::SearchBatch { .. }
            | Msg::SearchDone { .. } => return self.apply_search(msg),
            Msg::SetAutoRefresh(_) | Msg::WatchChanged(_) | Msg::WatchRefresh => return self.apply_watch(msg),
            Msg::DevicesTick
            | Msg::DevicesChanged
            | Msg::EjectDevice(_)
            | Msg::DevicesListed(_)
            | Msg::OpenDevice(_)
            | Msg::UnmountDevice(_)
            | Msg::MountImage
            | Msg::UnlockNeedsPassword { .. }
            | Msg::DeviceMounted(_) => return self.apply_devices(msg),
            Msg::RemoteOpen(_)
            | Msg::StartConnect
            | Msg::StartNetwork
            | Msg::NetworkScanned(_)
            | Msg::NetworkOpen(_)
            | Msg::RemoveServer(_)
            | Msg::EditServer(_)
            | Msg::RemotePassword(..)
            | Msg::RemoteMountDone { .. } => {
                return self.apply_remote(msg);
            }
            Msg::ShowOpenWith
            | Msg::CloseOpenWith
            | Msg::OpenWithPick(_)
            | Msg::OpenWithDefault(_)
            | Msg::OpenWithCommand(_)
            | Msg::OpenWithRun => return self.apply_open_with(msg),
            Msg::ShowProperties
            | Msg::CloseProperties
            | Msg::PropsMode(..)
            | Msg::PropsApplyMode
            | Msg::PropsCount(..) => return self.apply_props(&msg),
            Msg::TogglePreview | Msg::StepPreview(_) | Msg::ClosePreview | Msg::PreviewLoaded(..) => {
                return self.apply_preview(msg);
            }
            other => return self.apply_transfer(other),
        }
        Task::none()
    }

    pub(crate) fn persist(&self) {
        let mut settings = crate::settings::load();
        settings.show_hidden = self.show_hidden;
        (settings.sort_key, settings.sort_order) = self.default_sort.indexes();
        settings.folder_sorts = self
            .folder_sorts
            .iter()
            .map(|(path, sort)| (path.to_string_lossy().into_owned(), sort.indexes()))
            .collect();
        settings.dark_theme = self.dark_theme;
        settings.thumb_size = self.thumb_size_index;
        settings.grid_px = self.item_size;
        settings.list_row_px = self.row_px;
        settings.auto_refresh = self.auto_refresh;
        settings.col_widths = self.col_widths;
        settings.sidebar_width = self.sidebar_px.round() as u32;
        settings.split_ratio = self.split_ratio;
        settings.icon_style = u8::from(self.mono_icons);
        [
            settings.col_size_visible,
            settings.col_modified_visible,
            settings.col_kind_visible,
        ] = self.columns;
        settings.view_mode = self.default_view.index();
        settings.folder_views = self
            .folder_views
            .iter()
            .map(|(path, mode)| (path.to_string_lossy().into_owned(), mode.index()))
            .collect();
        if let Err(e) = crate::settings::save(&settings) {
            warn!(error = %e, "could not save settings");
        }
    }
}
