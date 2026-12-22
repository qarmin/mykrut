use std::{fmt::Write as _, path::PathBuf, time::Duration};

use zelazo::app::{Inbox, Task};

use crate::{
    i18n::tr,
    listing::Sort,
    places::Place,
    props::Properties,
    tab::{Tab, ViewMode},
    thumbs::Thumbs,
    transfer::{ClipboardJob, Transfer},
    undo::UndoOp,
};

pub const MIN_COLUMN: f32 = 50.0;
pub const MAX_COLUMN: f32 = 400.0;

pub use crate::msg::{Dialog, MenuState, Msg};

pub(crate) const SPLIT_RATIO_RANGE: (f32, f32) = (0.1, 0.9);
/// Below the XDG data folder, where the scripts of the item menu live.
pub(crate) const SCRIPTS_SUBDIR: &str = "mykrut/scripts";

pub struct FileManager {
    pub places: Vec<Place>,
    pub root_usage: Option<f32>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub next_tab_id: u64,
    /// Tabs closed in this session, the last closed at the end; Ctrl+Shift+T brings them back.
    pub closed_tabs: Vec<crate::tab_mgmt::ClosedTab>,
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
    /// "Show password" is ticked in a password dialog.
    pub password_shown: bool,
    pub bulk: crate::bulk::BulkForm,
    pub compress_password: String,
    pub menu: Option<MenuState>,
    pub status_note: Option<String>,
    /// A permanent delete running on a worker thread.
    pub deleting: Option<crate::deleting::Deleting>,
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
    /// What the dragged files do if released now, from the keys held at the last drag step.
    pub drag_op: crate::drop_op::DropOp,
    /// The window position of the top-left corner of the row a file drag started on (`Msg::RowDown::origin`).
    pub drag_origin: (f32, f32),
    /// The pointer in window coordinates at the last drag step; later steps add their deltas, since a spring-opened
    /// folder replaces the row the drag started on and positions relative to it stop meaning anything.
    pub drag_pointer: Option<(f32, f32)>,
    /// Where the dragged files are, in the content of the pane they came from; the ghost follows it.
    pub drag_ghost: Option<(f32, f32)>,
    pub drag_out: crate::drag_out::OutDrag,
    /// The folder row (tab, row) the dragged files would land in.
    pub drop_target: Option<(usize, usize)>,
    /// The tab label under the dragged files.
    pub drop_tab: Option<usize>,
    /// The sidebar entry (its folder) under the dragged files.
    pub drop_place: Option<PathBuf>,
    /// Dragged folders are over the "New bookmark" row of the sidebar.
    pub drop_bookmark: bool,
    /// A bookmark row dragged to a new place in the list.
    pub bookmark_drag: Option<crate::bookmark_drag::BookmarkDrag>,
    /// Folders are among `drag_paths`.
    pub drag_folders: bool,
    pub error: Option<String>,
    pub inbox: Inbox<Msg>,
    pub clipboard: Option<ClipboardJob>,
    pub system_clipboard: crate::paste_text::SystemClipboard,
    pub window_title: String,
    /// Copies and moves running now, oldest first.
    pub transfers: Vec<Transfer>,
    /// Finished copies and moves, newest first, at most `transfer::HISTORY_LEN`.
    pub transfer_history: std::collections::VecDeque<crate::transfer::Finished>,
    pub next_transfer_id: u64,
    pub thumbs: Thumbs,
    pub dir_counts: crate::dir_counts::DirCounts,
    pub item_size: u32,
    pub row_px: f32,
    pub row_exact: f32,
    pub themed_text_size: u32,
    pub item_exact: f32,
    pub undo_stack: Vec<UndoOp>,
    /// The status bar offers Undo for the step just recorded, for a few seconds (Nautilus' undo toast).
    pub undo_offer: bool,
    pub redo_stack: Vec<UndoOp>,
    pub dark_theme: bool,
    pub follow_system_theme: bool,
    pub system_accent: bool,
    /// Where "new document" templates come from (the XDG templates folder).
    pub templates_dir: Option<PathBuf>,
    /// Executables offered in the item menu to run on the selection.
    pub scripts_dir: Option<PathBuf>,
    /// Folders searched for `.nemo_action` files, in priority order.
    pub action_dirs: Vec<PathBuf>,
    pub thumb_size_index: u8,
    pub settings_open: bool,
    pub settings_page: crate::settings_ui::SettingsPage,
    pub bookmarks: crate::bookmarks::BookmarkStore,
    pub starred: crate::starred::StarredStore,
    pub servers: crate::servers::ServerStore,
    pub properties: Option<Properties>,
    pub preview: Option<crate::preview::Preview>,
    /// Visibility and width of the optional list columns, by `columns::Column::index`.
    pub columns: [bool; crate::columns::COUNT],
    pub col_widths: [f32; crate::columns::COUNT],
    pub is_root: bool,
    pub auto_refresh: bool,
    pub show_menu_bar: bool,
    pub show_sidebar: bool,
    pub show_details: bool,
    pub details_media: crate::details_pane::DetailsMedia,
    pub behavior: crate::behavior::Behavior,
    /// The tabs last written to the settings (empty while restoring is off).
    pub saved_session: crate::session::Session,
    /// The last press on a row was a single click without Ctrl or Shift, so its release may open the row.
    pub plain_press: bool,
    pub keymap: crate::keymap::Keymap,
    pub shortcut_edit: crate::shortcuts_ui::ShortcutEdit,
    pub menu_bar_state: zelazo::widgets::MenuBarState,
    pub icon_style: crate::icons::IconStyle,
    pub language: crate::i18n::LanguageChoice,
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
    pub folder_pick: Option<crate::folder_pick::FolderPick>,
    /// Where the last "Copy to..." or "Move to..." went; the next one starts there.
    pub pick_last_dir: Option<PathBuf>,
    /// Tab indices shown in the left and right pane while split view is on.
    pub split: Option<[usize; 2]>,
    /// Share of the files area taken by the left pane.
    pub split_ratio: f32,
    pub sidebar_px: f32,
    pub side_tree: crate::side_tree::SideTree,
}

impl FileManager {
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

    pub(crate) fn rebuild_all(&mut self) {
        let shown = self.shown();
        for tab in &mut self.tabs {
            tab.rebuild(&shown);
        }
    }

    pub fn reload_all(&mut self) -> Task<Msg> {
        Task::batch(self.tabs.iter_mut().map(Tab::load))
    }

    pub fn status(&self) -> String {
        let mut text = self.tab().status();
        if crate::mock::is_mock() {
            text.insert_str(0, tr("MOCK MODE | "));
        }
        if let Some(error) = &self.error {
            return error.clone();
        }
        if let Some(deleting) = self.deleting_text() {
            let _ = write!(text, " | {deleting}");
        } else if let Some(note) = &self.status_note {
            let _ = write!(text, " | {note}");
        }
        text
    }

    pub fn apply(&mut self, msg: Msg) -> Task<Msg> {
        let depth = self.undo_stack.len();
        let theme = self.apply_msg(msg);
        let offer = self.offer_undo(depth);
        Task::batch([theme, self.text_theme_task(), self.details_thumbnail(), offer])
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
            Msg::SubListed { .. } | Msg::ToggleExpand { .. } => return self.apply_expand(msg),
            Msg::ListedChunk { tab, token, entries } => return self.listed_chunk(tab, token, &entries),
            Msg::ShowHidden(value) => {
                self.show_hidden = value;
                self.rebuild_all();
                self.persist();
                return self.pump_thumbnails();
            }
            Msg::SortBy(key) => {
                let shown = self.shown();
                let tab = self.tab_mut();
                tab.sort = tab.sort.clicked(key);
                tab.rebuild(&shown);
                let (folder, sort) = (tab.current.clone(), tab.sort);
                self.folder_sorts.insert(folder, sort);
                self.persist();
                return self.pump_thumbnails();
            }
            Msg::RowDown { .. }
            | Msg::Band { .. }
            | Msg::BandEdgeTick
            | Msg::BandEnd
            | Msg::TabHover { .. }
            | Msg::PlaceHover { .. }
            | Msg::BookmarkSlotHover(_)
            | Msg::DropOver { .. }
            | Msg::SpringOpen { .. }
            | Msg::SpringTab(_)
            | Msg::DragEnd { .. }
            | Msg::DragOutEnded(_)
            | Msg::BackgroundDown => return self.apply_pointer(&msg),
            Msg::OpenMenu(x, y, row) => {
                self.open_menu(x, y, row);
                return self.probe_clipboard();
            }
            Msg::OpenHeaderMenu(x, y) => self.open_header_menu(x, y),
            Msg::BookmarkMenu(x, y, path) => self.bookmark_menu(x, y, path),
            Msg::BookmarkDragged { .. } | Msg::BookmarkDropped { .. } => return self.apply_bookmark_drag(&msg),
            Msg::DeleteProgress(_) | Msg::CancelDelete | Msg::DeleteDone(_) => return self.apply_deleting(msg),
            Msg::TrashSelected => return self.trash_selected(),
            Msg::MenuPick(index) => return self.pick_menu(index),
            Msg::Menu(input) => return self.menu_input(input),
            Msg::PathEdited(text) => return self.path_edited(text),
            Msg::PathSuggested(id, found) => self.path_suggested(id, found),
            Msg::PathSuggestStep(down) => self.path_suggest_step(down),
            Msg::PathSuggestOpen(index) => {
                if let Some(path) = self.tab().suggest.path(index) {
                    return self.tab_mut().navigate(path, true);
                }
            }
            Msg::CompletePath => return self.complete_path(),
            Msg::EditPath => {
                let tab = self.tab_mut();
                tab.editing_path = true;
                tab.path_text = tab.current.display().to_string();
                tab.suggest = crate::path_suggest::Suggestions::default();
                return Task::focus(crate::pane_bar::PATH_FIELD);
            }
            Msg::PathSubmit(text) if crate::remote::is_remote_uri(&text) => {
                return self.apply_remote(Msg::RemoteOpen(text.trim().to_owned()));
            }
            Msg::PathSubmit(text) => {
                let path = PathBuf::from(self.path_to_open(&text).trim());
                if path.is_dir() {
                    return self.tab_mut().navigate(path, true);
                }
                self.error = Some(crate::i18n::trf(
                    "Not a folder: {path}",
                    &[("path", &path.display().to_string())],
                ));
                self.tab_mut().editing_path = false;
            }
            Msg::Shortcut(key, modifiers, nav) => return self.shortcut(key, modifiers, nav),
            Msg::StartNewFile => return self.start_name_dialog(Dialog::NewFile, tr("New file.txt").to_owned(), false),
            Msg::StartNewFolder => return self.start_name_dialog(Dialog::NewFolder, tr("New folder").to_owned(), true),
            Msg::StartNewFolderWith => return self.start_new_folder_with(),
            Msg::FolderWithDone { folder, op } => return self.folder_with_done(folder, op),
            Msg::StartRename
            | Msg::Extract
            | Msg::ExtractNeedsPassword { .. }
            | Msg::MakeLink
            | Msg::StartCompress
            | Msg::StartBulkRename => return self.apply_start(msg),
            Msg::Bulk(change) => self.apply_bulk(change),
            Msg::DialogInput(text) => {
                self.dialog_text = text;
                self.refresh_bulk_preview();
            }
            Msg::CompressFormat(format) => self.dialog_text = format.rename(&self.dialog_text),
            Msg::CompressPassword(text) => self.compress_password = text,
            Msg::DialogOk => return self.confirm_dialog(),
            Msg::RenameStep(forward) => return self.rename_step(forward),
            Msg::TypeAheadDone => self.type_ahead_done(),
            Msg::ShowPassword(shown) => self.password_shown = shown,
            Msg::ConnectRecent(uri) => return self.connect_recent_picked(uri),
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
            Msg::NewTab
            | Msg::CloseTab(_)
            | Msg::TabMenu(..)
            | Msg::ReopenTab
            | Msg::OpenInBackgroundTab(_)
            | Msg::MiddleClickRow(_)
            | Msg::SelectTab(_)
            | Msg::MoveTab { .. }
            | Msg::CycleTab(_)
            | Msg::ToggleSplit => return self.apply_tabs(msg),
            Msg::CrumbMenu(x, y, path) => self.folder_menu(path, (x, y)),
            Msg::Nop => {}
            Msg::CopyPath => return self.copy_paths_as_text(),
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
            Msg::ToggleView | Msg::SetViewMode(_) => {
                let tab = self.tab_mut();
                tab.mode = match msg {
                    Msg::SetViewMode(mode) => mode,
                    _ => tab.mode.toggled(),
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
                // the rename popover sits on its row only while that row is in the visible range
                let reads_range = self.dialog.is_some();
                return self.pump_keeping_view(reads_range);
            }
            Msg::ThumbTick => return self.pump_keeping_view(false),
            Msg::ToggleDetails => {
                self.show_details = !self.show_details;
                self.persist();
            }
            Msg::ToggleSidebar => {
                self.show_sidebar = !self.show_sidebar;
                self.persist();
            }
            Msg::OpenSelected => return self.open_selected(),
            Msg::DirCounted(_) | Msg::SetCountItems(_) | Msg::SetThumbnails(_) => return self.apply_counts(msg),
            Msg::ThumbReady { path, ready } => {
                self.thumbs.finished(path, ready);
                return self.pump_thumbnails();
            }
            Msg::Zoom(_) | Msg::ZoomBy(_) | Msg::SetZoom(_) | Msg::ZoomReset => self.apply_zoom(&msg),
            Msg::Undo | Msg::Redo | Msg::UndoDone { .. } | Msg::Done { .. } | Msg::UndoOfferExpired => {
                return self.apply_undo(msg);
            }
            Msg::OpenSettings
            | Msg::CloseSettings
            | Msg::SettingsPage(_)
            | Msg::SetThemeMode(_)
            | Msg::SetSystemAccent(_)
            | Msg::SetThumbSize(_)
            | Msg::SetItemSize(_)
            | Msg::SetColumn(..)
            | Msg::SetIconStyle(_)
            | Msg::SetLanguage(_)
            | Msg::SetMenuBar(_)
            | Msg::ResizeColumn(..) => {
                return self.apply_settings(&msg);
            }
            Msg::SetSingleClick(_)
            | Msg::SetFoldersFirst(_)
            | Msg::SetTyping(_)
            | Msg::SetExpandable(_)
            | Msg::SetGridCaption(_)
            | Msg::SetDateFormat(_)
            | Msg::SetRestoreTabs(_)
            | Msg::RestoreSession
            | Msg::RowClick(_) => {
                return self.apply_behavior(&msg);
            }
            Msg::SetScriptAction(_) | Msg::RunScript(_) => return self.apply_script(&msg),
            Msg::MenuBar(input) => return self.apply_menu_bar(input),
            Msg::ApplyTheme => {
                return self.theme_task();
            }
            Msg::AddBookmark | Msg::RemoveBookmark(_) | Msg::OpenInNewTab | Msg::OpenInNewWindow => {
                return self.apply_places(msg);
            }
            Msg::SearchOpen
            | Msg::SearchClose
            | Msg::ShowRecent
            | Msg::ShowStarred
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
            | Msg::OpenWithQuery(_)
            | Msg::OpenWithStep(_)
            | Msg::OpenWithRun => return self.apply_open_with(msg),
            Msg::Pick(pick) => return self.apply_pick(pick),
            Msg::Tree(msg) => return self.apply_tree(msg),
            Msg::Recent(msg) => return self.apply_recent(msg),
            Msg::Star(star) => return self.apply_star(star),
            Msg::StarPath(path, star) => return self.star_paths(&[path], star),
            Msg::DetailsMedia { path, rows } => self.details_media.probed(&path, rows),
            Msg::Keys(msg) => return self.apply_keys(msg),
            Msg::Frame(zelazo::widgets::FrameInput::Window(request)) => return Task::window(request),
            Msg::Frame(zelazo::widgets::FrameInput::Close) | Msg::Quit => return Task::quit(),
            Msg::ShowProperties
            | Msg::CloseProperties
            | Msg::PropsOpenLocation
            | Msg::PropsMode(..)
            | Msg::PropsApplyMode
            | Msg::PropsCount(..)
            | Msg::Props(_) => return self.apply_props(&msg),
            Msg::TogglePreview | Msg::StepPreview(_) | Msg::ClosePreview | Msg::PreviewLoaded(..) => {
                return self.apply_preview(msg);
            }
            other => return self.apply_transfer(other),
        }
        Task::none()
    }
}
