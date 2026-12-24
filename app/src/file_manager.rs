//! The application state: everything `update` changes and `view` reads.

use std::path::PathBuf;

use mykrut_core::disk_space::DiskSpace;
use zelazo::app::{Inbox, WindowPlacement};

use crate::{
    listing::Sort,
    model::{Dialog, MenuState, Msg},
    places::Place,
    props::Properties,
    tab::{Tab, ViewMode},
    thumbs::Thumbs,
    transfer::Transfer,
    undo::UndoQueue,
    undo_op::UndoOp,
};

pub struct FileManager {
    pub places: Vec<Place>,
    pub root_space: Option<DiskSpace>,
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
    /// The view last chosen in a folder; other folders open in `default_view`, chosen in the settings.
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
    /// The user closes the window and it waits for the work it stopped.
    pub leaving: bool,
    /// When the files all windows share last changed.
    pub shared_stamps: crate::config_file::Stamps,
    pub deleting: Vec<crate::deleting::Deleting>,
    /// The window has the keyboard focus; a long operation that ends without it notifies the desktop.
    pub window_focused: bool,
    pub last_notice: Option<crate::notice::Notice>,
    /// Set when started with `--choose`: the window picks files for another program.
    pub chooser: Option<crate::chooser::Chooser>,
    pub band: Option<crate::band::Band>,
    pub band_base: Option<Vec<(std::path::PathBuf, crate::selection::Picked)>>,
    pub band_edge: crate::band_edge::Edge,
    pub band_edge_layout: Option<crate::band::BandLayout>,
    /// An edge tick is scheduled; it reschedules itself while the band is held in an edge zone.
    pub band_ticking: bool,
    /// The last press on a pane and what moving the pointer does while it is held.
    pub press: crate::pointer::Press,
    /// Files are being dragged now: the button is held and the pointer has moved.
    pub drag_files: bool,
    /// What a file drag carries and the folder it left.
    pub drag_paths: Vec<std::path::PathBuf>,
    pub drag_from: std::path::PathBuf,
    /// What the dragged files do if released now, from the keys held at the last drag step.
    pub drag_op: crate::drop_op::DropOp,
    /// The window position of the top-left corner of the row a file drag started on (`Msg::RowDown::origin`).
    pub drag_origin: (f32, f32),
    /// The pointer in window coordinates at the last drag step; later steps add their deltas, since the row the drag
    /// started on moves when the list scrolls and positions relative to it stop meaning anything.
    pub drag_pointer: Option<(f32, f32)>,
    /// Where the dragged files are, in the content of the pane they came from; the ghost follows it.
    pub drag_ghost: Option<(f32, f32)>,
    pub drag_out: crate::drag_out::OutDrag,
    /// The folder row (tab, row) the dragged files would land in.
    pub drop_target: Option<(usize, usize)>,
    /// The other pane of a split view under the dragged files.
    pub drop_pane: Option<usize>,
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
    pub clipboard: crate::held_files::HeldFiles,
    pub system_clipboard: crate::paste_text::SystemClipboard,
    pub window_title: String,
    /// Copies and moves running now, oldest first.
    pub transfers: Vec<Transfer>,
    /// Archives being extracted or made now, oldest first.
    pub archive_jobs: Vec<crate::archive_jobs::ArchiveJob>,
    /// Finished copies and moves, newest first, at most `transfer::HISTORY_LEN`.
    pub transfer_history: std::collections::VecDeque<crate::transfer::Finished>,
    pub next_transfer_id: u64,
    pub thumbs: Thumbs,
    pub dir_counts: crate::dir_counts::DirCounts,
    pub item_size: u32,
    pub row_px: f32,
    /// The wheel over the zoom strokes and over the tab strip.
    pub zoom_wheel: crate::wheel::Wheel,
    pub tab_wheel: crate::wheel::Wheel,
    pub row_exact: f32,
    pub themed_text_size: u32,
    pub item_exact: f32,
    pub undo_stack: Vec<UndoOp>,
    /// What the last undo or redo could not do at all; failing again it is dropped.
    pub undo_stuck: Option<UndoOp>,
    pub undo_queue: UndoQueue,
    /// The status bar offers Undo for the step just recorded, for a few seconds (Nautilus' undo toast).
    pub undo_offer: bool,
    pub redo_stack: Vec<UndoOp>,
    pub dark_theme: bool,
    pub look: crate::look::Look,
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
    /// The list of grid captions in the settings is open.
    pub caption_menu: bool,
    pub bookmarks: crate::bookmarks::BookmarkStore,
    pub gtk_bookmarks: Vec<crate::gtk_bookmarks::GtkBookmark>,
    pub starred: crate::path_set::PathSet,
    pub pinned: crate::path_set::PathSet,
    pub folder_colors: crate::folder_color::FolderColors,
    pub folder_pictures: crate::folder_picture::FolderPictures,
    pub servers: crate::servers::ServerStore,
    pub connecting: Vec<crate::remote::Attempt>,
    pub properties: Option<Properties>,
    pub preview: Option<crate::preview::Preview>,
    pub preview_loads: crate::preview::Loads,
    /// Visibility and width of the optional list columns, by `columns::Column::index`.
    pub columns: [bool; crate::columns::COUNT],
    pub col_widths: [f32; crate::columns::COUNT],
    pub column_order: crate::column_order::Order,
    pub column_drag: Option<crate::column_order::ColumnDrag>,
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
    /// The list of devices is being read.
    pub devices_listing: bool,
    pub show_service: Option<crate::show_service::ShowService>,
    /// The bus started this window for a request that is on its way: it is answered here.
    pub awaits_request: bool,
    /// The trash holds something: the sidebar shows the full trash icon.
    pub trash_full: bool,
    /// A worker looks at the trash and the free space.
    pub disk_asked: bool,
    pub text_menu: zelazo::widgets::TextMenuState,
    pub window_seen: crate::window_state::Seen,
    /// Where the last window was closed.
    pub saved_window: WindowPlacement,
    pub open_with: Option<crate::openwith::OpenWith>,
    pub folder_pick: Option<crate::folder_pick::FolderPick>,
    /// Where the last "Copy to..." or "Move to..." went; the next one starts there.
    pub pick_last_dir: Option<PathBuf>,
    /// Tab indices shown in the left and right pane while split view is on.
    pub split: Option<[usize; 2]>,
    /// The id of the tab made for the second pane, which goes away with the split view.
    pub split_tab: Option<u64>,
    /// Share of the files area taken by the left pane.
    pub split_ratio: f32,
    pub sidebar_px: f32,
    pub side_tree: crate::side_tree::SideTree,
}
