use std::{path::PathBuf, sync::Arc};

use mykrut_core::{Conflict, FileEntry, Op};
use zelazo::{
    app::{Key, Modifiers},
    widgets::DropdownInput,
};

use crate::{
    listing::SortKey,
    menu::Action,
    nav::Nav,
    props::Counts,
    thumbs::Ready,
    transfer::{ProgressView, Summary},
    undo_op::UndoOp,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Go(PathBuf),
    /// A drop without a key held: a worker looked whether the files stay on their disk.
    DropDecided {
        op: Op,
        paths: Vec<PathBuf>,
        dest: PathBuf,
    },
    /// The work goes on in a thread of its own (`apart.rs`) and sends its message when it is done.
    WentApart,
    Back,
    Forward,
    Up,
    Home,
    Refresh,
    /// A listing begins; the folder was last changed at `changed`.
    ListingBegun {
        tab: u64,
        token: u64,
        changed: Option<std::time::SystemTime>,
    },
    Listed {
        tab: u64,
        token: u64,
        result: Result<Arc<mykrut_core::local_fs::Streamed>, crate::errors::ListingFailure>,
        free_space: Option<mykrut_core::disk_space::DiskSpace>,
    },
    /// The listing of a folder expanded in the list of tab `tab` (its id), while its listing `token` is current.
    SubListed {
        tab: u64,
        token: u64,
        folder: PathBuf,
        result: Result<Vec<FileEntry>, crate::errors::ListingFailure>,
    },
    /// The expander of the folder at `row` of tab `tab` (its index) was pressed.
    ToggleExpand {
        tab: usize,
        row: usize,
    },
    /// Folders in the list view get an expander.
    SetExpandable(bool),
    SetAnswerShow(bool),
    /// Show what the command line named.
    Show(crate::show_request::ShowRequest),
    /// Another program asked over D-Bus to show something.
    ShowAsked(crate::show_request::ShowRequest),
    /// The window is up: answer the requests of other programs, if the setting says so.
    StartShowService,
    ListedChunk {
        tab: u64,
        token: u64,
        entries: Arc<Vec<FileEntry>>,
    },
    ShowHidden(bool),
    SortBy(SortKey),
    RowDown {
        row: usize,
        modifiers: Modifiers,
        clicks: u8,
        /// The window position of the pressed row's (or cell's) top-left corner.
        origin: (f32, f32),
        /// The press is on the icon or the name, so a drag takes the file even when it was not selected.
        on_item: bool,
    },
    BackgroundDown(Modifiers),
    Band {
        at: (f32, f32),
        delta: (f32, f32),
        layout: crate::band::BandLayout,
        edge: crate::band_edge::Edge,
        held: zelazo::app::Modifiers,
        /// The pointer relative to the pressed node's top-left corner.
        local: (f32, f32),
    },
    /// The pane scrolls a step under a rubber band held near its edge.
    BandEdgeTick,
    /// The button was released after a drag that began on a pane.
    DragEnd {
        at: (f32, f32),
        layout: crate::band::BandLayout,
        edge: crate::band_edge::Edge,
        /// Keys held at the release: they choose copy, move or link (`drop_op::DropOp`).
        held: zelazo::app::Modifiers,
        /// The pointer relative to the pressed node's top-left corner.
        local: (f32, f32),
    },
    /// A drag of files out of the window to another application ended.
    DragOutEnded(zelazo::app::DragOutcome),
    /// The pointer came onto (`over`) or left a folder row of tab `tab` while files are dragged.
    DropOver {
        tab: usize,
        row: usize,
        over: bool,
    },
    /// The pointer came onto (`over`) or left the pane of tab `tab`, the inactive one of a split view.
    PaneHover {
        tab: usize,
        over: bool,
    },
    /// The button that began a rubber band on the background was released: the outline goes away.
    BandEnd,
    /// Ctrl+0: the gallery items go back to their default size.
    ZoomReset,
    /// The pointer came onto (`over`) or left a tab label while files are dragged: releasing there sends them to it.
    /// The "Network" entry of the sidebar: look for announced servers.
    StartNetwork,
    NetworkScanned(Result<Vec<crate::network::NetworkHost>, String>),
    /// What the server at a Samba address shares, or why it could not be asked.
    SharesListed(crate::network::NetworkState),
    NetworkOpen(String),
    /// Dragged files came onto (`true`) or left the "New bookmark" row of the sidebar.
    BookmarkSlotHover(bool),
    PlaceHover {
        path: PathBuf,
        over: bool,
    },
    TabHover {
        tab: usize,
        over: bool,
    },
    OpenMenu(f32, f32, Option<usize>),
    /// Right click on the list header, at window coordinates.
    OpenHeaderMenu(f32, f32),
    MenuPick(usize),
    Menu(zelazo::widgets::MenuInput),
    PathEdited(String),
    /// Folder suggestions read for the location text of the tab with this id.
    PathSuggested(u64, crate::path_suggest::Suggestions),
    /// Down (true) or Up in the location field: choose among the suggestions.
    PathSuggestStep(bool),
    /// A suggestion was clicked: open that folder.
    PathSuggestOpen(usize),
    /// Tab in the location field: complete the folder name being typed.
    CompletePath,
    PathSubmit(String),
    /// A typed path was looked up, which on a dead server takes for ever.
    PathChecked {
        path: PathBuf,
        is_dir: bool,
        open_in: crate::open_in::OpenIn,
    },
    Shortcut(Key, Modifiers, Nav),
    /// The same with a control focused, which hands the focus over to the files.
    ToFiles(Key, Modifiers, Nav),
    StartNewFolder,
    /// "New folder with selection".
    StartNewFolderWith,
    FolderWithDone {
        folder: PathBuf,
        op: crate::undo_op::UndoOp,
    },
    StartNewFile,
    StartRename,
    DialogInput(String),
    ShowPassword(bool),
    /// A double click on a remembered server in the "Connect to server" dialog: connect to it.
    ConnectRecent(String),
    /// The address after a protocol button; typing goes on behind it.
    ConnectAddress(String),
    CompressFormat(crate::archive::ArchiveFormat),
    CompressPassword(String),
    DialogOk,
    /// Tab (`true`) or Shift+Tab in the rename popover: rename this item and go on with the next or previous one.
    RenameStep(bool),
    /// Typing paused long enough: the type-ahead name starts over and its chip goes.
    TypeAheadDone,
    DialogCancel,
    Finished(Result<String, String>),
    SelectAll,
    InvertSelection,
    /// Opens the dialog that selects the items whose names match a pattern.
    StartSelectPattern,
    Copy,
    Cut,
    Paste,
    /// Pastes into this folder instead of the one shown (Nemo's "Paste into folder").
    PasteInto(PathBuf),
    /// Links to the copied files in the folder being viewed instead of copies.
    PasteLinks,
    /// The files the system clipboard held, to be linked in this folder.
    PasteLinksTo(PathBuf, Vec<PathBuf>),
    /// Files read from the system clipboard; `Op::Move` when another program cut them.
    PasteFilesInto(PathBuf, Vec<PathBuf>, Op),
    /// The clipboard's picture when it held no files: pasted as a new image file, else its text is asked for.
    PasteImageInto(PathBuf, Option<zelazo::app::ClipboardData>),
    /// The clipboard's text when it held no files or picture: pasted as a new text file.
    PasteTextInto(PathBuf, Option<String>),
    /// The files on the system clipboard when the window got the focus back.
    ClipboardSeen(Vec<PathBuf>),
    /// Whether the system clipboard holds files or text, asked when a menu opens.
    ClipboardProbed(crate::paste_text::ClipboardKind, bool),
    AskDelete,
    TransferProgress(u64, ProgressView),
    TransferConflict(u64, PathBuf, Box<crate::conflict_sides::Sides>),
    TransferDone(u64, Summary),
    /// The answer for the transfer with this id, and whether it holds for its other files too.
    ConflictAnswer(u64, Conflict, bool),
    /// The answer is to count for the rest of the transfer too.
    ConflictForAll(u64, bool),
    /// Shows the field for another name.
    ConflictRename(u64),
    ConflictRenameEdited(u64, String),
    TransferCancel(u64),
    TransferPause(u64),
    TrashSelected,
    EditPath,
    /// Leaves the search results for the folder of the selected result and selects it there.
    OpenLocation,
    /// The Open button of the Location line in Properties: closes it and shows the item in its folder.
    PropsOpenLocation,
    /// Rename of the item Properties shows (Nautilus), in the rename popover under its row.
    PropsRename,
    RestoreSelected,
    EmptyTrash,
    NewTab,
    CloseTab(usize),
    /// The keyboard goes to the other pane of a split window.
    OtherPane,
    /// Brings back the tab closed last.
    ReopenTab,
    SelectTab(usize),
    CycleTab(bool),
    /// The wheel over the tab strip, as a scale.
    TabWheel(f32),
    /// A drag step that needs no reaction; a node only gets its drop when the drag has a handler.
    Nop,
    MoveTab {
        from: usize,
        to: usize,
    },
    ToggleView,
    SetViewMode(crate::tab::ViewMode),
    ToggleSplit,
    SplitResize(f32),
    SidebarResize(f32),
    DevicesTick,
    WindowTick,
    /// What a worker found out for the sidebar (`window_state.rs`).
    DiskSeen {
        trash_full: bool,
        root_space: Option<mykrut_core::disk_space::DiskSpace>,
    },
    DevicesChanged,
    EjectDevice(usize),
    DevicesListed(Vec<crate::devices::Device>),
    OpenDevice(usize),
    MountDevice(usize),
    UnmountDevice(usize),
    DeviceMounted {
        name: String,
        folder: PathBuf,
        open_in: crate::open_in::OpenIn,
    },
    /// Unmounted or ejected: the folders that are gone and what to tell the user.
    DeviceReleased {
        mounts: Vec<PathBuf>,
        note: String,
    },
    MountImage,
    UnlockRefused {
        device: Box<crate::devices::Device>,
        open_in: crate::open_in::OpenIn,
    },
    ShowOpenWith,
    CloseOpenWith,
    OpenWithPick(usize),
    OpenWithDefault(bool),
    OpenWithCommand(String),
    /// The search field of the Open with dialog changed.
    OpenWithQuery(String),
    /// Up / Down in the search field: the choice moves within the applications shown.
    OpenWithStep(isize),
    OpenWithRun,
    Activate(usize, Box<Self>),
    /// The end of a background operation that tells the desktop when it ends while the window is in the background.
    Notifying(crate::notice::Ended, Box<Self>),
    ToOtherPane(bool),
    GridVisible {
        tab: usize,
        range: std::ops::Range<usize>,
    },
    ThumbReady {
        path: PathBuf,
        ready: Option<Ready>,
    },
    ThumbTick,
    /// How many items selected folders hold, for listing `token` of tab `tab`.
    SelectedCounted {
        tab: u64,
        token: u64,
        counts: Vec<(usize, PathBuf)>,
    },
    /// Whether the folder is on a server, which decides about its thumbnails.
    ThumbFolder {
        folder: PathBuf,
        network: bool,
    },
    ToggleDetails,
    OpenSelected,
    DirsCounted {
        generation: u64,
        counts: Vec<crate::dir_counts::Counted>,
    },
    SetCountItems(crate::dir_counts::Reach),
    SetThumbnails(crate::dir_counts::Reach),
    SetThumbLimit(crate::thumb_limit::ThumbLimit),
    Zoom(i32),
    ZoomBy(f32),
    SetZoom(f32),
    /// The wheel over the zoom strokes, as a scale.
    ZoomWheel(f32),
    SideMenu(f32, f32, crate::side_menu::SideEntry),
    /// Entries removed so far by the running permanent delete.
    /// By the id of the delete, since several may run.
    DeleteProgress(u64, u64),
    CancelDelete,
    /// The user does not wait for the servers any more that have not answered yet.
    StopConnecting,
    DeleteDone(u64, crate::deleting::DeleteEnd),
    TrashFailed(crate::trash_failed::TrashFailure),
    /// The window gained (true) or lost the keyboard focus.
    WindowFocused(bool),
    /// Hands the picked paths to the program that started the chooser.
    ChooserAccept,
    ChooserCancel,
    /// The name typed in the save chooser.
    ChooserName(String),
    ChooserFocus,
    /// Bookmark row `from` is dragged over row `to`.
    BookmarkDragged {
        from: usize,
        to: usize,
    },
    /// Bookmark row `from` was released over row `to`: it moves there.
    BookmarkDropped {
        from: usize,
        to: usize,
    },
    ShowProperties,
    CloseProperties,
    PropsMode(u32, bool),
    PropsApplyMode,
    PropsCount(Counts, bool),
    Props(crate::props_tabs::PropsMsg),
    TogglePreview,
    StepPreview(bool),
    ClosePreview,
    OpenPreviewed,
    PreviewLoaded(u64, crate::preview::Body),
    /// Files of another program over the pane of `tab`, over the item `row` of it.
    FilesOver {
        tab: usize,
        row: Option<usize>,
        over: bool,
    },
    DropFiles {
        tab: usize,
        row: Option<usize>,
        paths: Vec<PathBuf>,
    },
    Undo,
    Redo,
    /// A step was undone (`undone`) or redone.
    UndoDone {
        turned: crate::undo_op::Turned,
        undone: bool,
    },
    Done {
        note: String,
        op: Option<UndoOp>,
    },
    StartBulkRename,
    Bulk(crate::bulk::BulkMsg),
    Tree(crate::side_tree::TreeMsg),
    Recent(crate::recent_edit::RecentMsg),
    Keys(crate::shortcuts_ui::KeysMsg),
    Frame(zelazo::widgets::FrameInput),
    Extract,
    ExtractNeedsPassword {
        archives: Vec<PathBuf>,
        retry: bool,
        /// The folder chosen by "Extract to..."; `None` extracts next to each archive.
        into: Option<PathBuf>,
    },
    StartCompress,
    Archive(crate::archive_jobs::ArchiveMsg),
    MakeLink,
    ToggleSidebar,
    UndoOfferExpired,
    Quit,
    /// A middle click on a row: a folder opens in a background tab.
    MiddleClickRow(usize),
    OpenInBackgroundTab(PathBuf),
    /// Right click on a breadcrumb: the menu of that folder.
    CrumbMenu(f32, f32, PathBuf),
    /// Copies of the selection beside it, named "name (1)" and so on.
    Duplicate,
    OpenSettings,
    CloseSettings,
    SettingsPage(crate::settings_ui::SettingsPage),
    SetScriptAction(crate::script_prompt::ScriptAction),
    RunScript(crate::script_prompt::ScriptChoice),
    /// The desktop has no application for this file.
    NothingOpens(String),
    SetThemeMode(crate::theme_mode::ThemeMode),
    SetLook(crate::look::Look),
    SetSystemAccent(bool),
    SetThumbSize(u8),
    SetItemSize(u32),
    SetColumn(crate::columns::Column, bool),
    Columns(crate::column_order::ColumnMsg),
    ResizeColumn(crate::columns::Column, f32),
    RemoteOpen(String),
    StartConnect,
    RemoveServer(String),
    EditServer(String),
    Connect(Box<crate::server_login::Connection>),
    LoginInput(crate::server_login::LoginField, String),
    ServerAnswered {
        connection: Box<crate::server_login::Connection>,
        result: Result<crate::remote::Reached, crate::gio_mount::MountStop>,
    },
    SetIconStyle(crate::icons::IconStyle),
    SetLanguage(crate::i18n::LanguageChoice),
    SetAutoRefresh(bool),
    SetMenuBar(bool),
    SetSingleClick(bool),
    SetRestoreTabs(bool),
    /// Sent at start instead of `Refresh` when no folder was named: reopens the last session's tabs if wanted.
    RestoreSession,
    SetFoldersFirst(bool),
    /// A press on a row ended without a drag.
    RowClick(usize),
    MenuBar(zelazo::widgets::MenuBarInput),
    WatchChanged(PathBuf),
    /// Changes of the folder are reported from now on; it was last changed at the given time.
    WatchBegun(PathBuf, Option<std::time::SystemTime>),
    /// The watched folder was removed or renamed.
    WatchLost(PathBuf),
    WatchRefresh,
    ApplyTheme,
    TextMenu(zelazo::widgets::TextMenuInput),
    AddBookmark,
    RemoveBookmark(PathBuf),
    OpenInNewTab,
    /// The paths of the selection, or of the current folder when nothing is selected, as text on the clipboard.
    CopyPath,
    ShowTransferHistory,
    ShowAbout,
    /// The settings dialog opened at this page (Help > Keyboard shortcuts opens the shortcuts).
    OpenSettingsAt(crate::settings_ui::SettingsPage),
    ClearTransferHistory,
    /// "Show" on a row of the finished transfers: the folder written into, its first item selected.
    ShowTransferred(usize),
    /// The selected folders, or the current one when none is selected, each in a window of its own.
    OpenInNewWindow,
    /// Another window on this folder, run by root.
    OpenAsRoot(PathBuf),
    SearchOpen,
    SearchClose,
    /// Down or Enter in the search field: the first result is selected and hears the keys.
    SearchToResults,
    /// Shows the recently used files (the freedesktop list) in place of the folder, like search results.
    /// Files among the results or the collection of a tab that are not there any more.
    ResultsGone {
        tab: u64,
        gone: Vec<PathBuf>,
    },
    ShowRecent,
    ShowStarred,
    /// Stars (`true`) or unstars the selected items.
    Star(bool),
    /// Pins (`true`) the selected items above the rest of their folder, or unpins them.
    Pin(bool),
    /// Gives the selected folders a color, or their default look back.
    PaintFolders(Option<crate::folder_color::FolderColor>),
    /// The pixels of a picture chosen as a folder's icon, `None` when it cannot be read.
    FolderPictureRead(PathBuf, Option<crate::thumbs::Ready>),
    /// The picture chooser for the folder whose properties are shown.
    PropsPicture,
    /// The star cell of a list row: stars (`true`) or unstars that one item, whatever is selected.
    StarPath(std::path::PathBuf, bool),
    SetTyping(crate::behavior::Typing),
    SetGridCaption(crate::grid_caption::GridCaption),
    GridCaptionMenu(DropdownInput),
    SetDateFormat(crate::date_format::DateFormat),
    /// How a folder opens that has no view of its own.
    SetDefaultView(crate::tab::ViewMode),
    /// Right click on the label of the tab at this index.
    TabMenu(f32, f32, usize),
    /// Right click on the Back or Forward button of the active tab, at this window point.
    HistoryMenu(f32, f32, crate::history_menu::Direction),
    /// Media facts of the file shown in the details pane, `(label, value)` already translated.
    DetailsMedia {
        path: std::path::PathBuf,
        rows: Vec<(String, String)>,
    },
    SearchEdited(String),
    SearchKind(DropdownInput),
    SearchDate(DropdownInput),
    SearchSize(DropdownInput),
    SearchContents(bool),
    SearchStart {
        tab: u64,
        generation: u64,
    },
    SearchBatch {
        tab: u64,
        generation: u64,
        hits: Vec<FileEntry>,
    },
    Preview(crate::screens::Preview),
    SearchDone {
        tab: u64,
        generation: u64,
        /// There are more results than the most that are listed.
        more: bool,
    },
    /// "Copy to..." and "Move to...".
    Pick(crate::folder_pick::PickMsg),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    NewFolder,
    /// A new folder that takes these items.
    NewFolderWith(Vec<PathBuf>),
    NewFile,
    /// A new document as a copy of this template.
    NewFromTemplate(PathBuf),
    SelectPattern,
    ConfirmEmptyTrash,
    ConfirmClearRecent,
    /// Closing the window would stop what is running.
    ConfirmLeave,
    ConfirmOpen(Vec<PathBuf>),
    /// Opening an executable script asks whether to run it.
    RunScript(PathBuf),
    ServerLogin(Box<crate::server_login::ServerLogin>),
    ServerQuestion(Box<crate::server_login::ServerQuestion>),
    Rename(PathBuf),
    ConfirmDelete(Vec<PathBuf>),
    /// These did not go to the trash because of `why`; asks whether to delete them for good.
    TrashFailed {
        paths: Vec<PathBuf>,
        why: String,
    },
    BulkRename(Vec<PathBuf>),
    Compress(Vec<PathBuf>),
    ExtractPassword {
        archives: Vec<PathBuf>,
        retry: bool,
        into: Option<PathBuf>,
    },
    ConnectServer,
    EditServer(String),
    MissingBookmark(PathBuf),
    RenameBookmark(PathBuf),
    /// `device` as it was listed when it was asked for.
    UnlockDevice {
        device: Box<crate::devices::Device>,
        open_in: crate::open_in::OpenIn,
        retry: bool,
    },
    Network(crate::network::NetworkState),
    TransferHistory,
    About,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuState {
    pub at: (f32, f32),
    pub actions: Vec<Action>,
    pub default_app: Option<String>,
    /// The sidebar entry the menu was opened on; its entries act on it instead of the selection.
    pub side: Option<crate::side_menu::SideEntry>,
    /// The folder of the sidebar tree row a menu was opened on; its entries act on it instead of the selection.
    pub folder: Option<std::path::PathBuf>,
    /// Every selected item is an archive; worked out when the menu opens, which needs the entries (MIME types).
    pub all_archives: bool,
    /// Actions defined by `.nemo_action` files that apply to the selection, with their labels, by index.
    pub user_actions: Vec<crate::user_actions_ui::Offered>,
    /// Templates offered by the `NewFromTemplate` entries, by index.
    pub templates: Vec<std::path::PathBuf>,
    /// Scripts offered by the `RunScript` entries, by index.
    pub scripts: crate::script_menu::ScriptTree,
    /// Applications offered by the `OpenWithApp` entries, by index.
    pub apps: Vec<crate::default_app::DesktopApp>,
    /// The entries [`Group::Copying`] and [`Group::Marking`] hold, those that apply to the selection.
    pub copying: Vec<Action>,
    pub marking: Vec<Action>,
    /// The open submenus, as `MenuInput::Open` gave them.
    pub open: Vec<usize>,
    /// The items of an Alt drop the menu asks about.
    pub dropped: Option<crate::drop_op::Dropped>,
    /// Opened from the keyboard: drawn under that item of the active pane instead of at `at`.
    pub key: Option<crate::key_menu::KeyMenu>,
    /// The names of the folders offered by the `History` entries, the nearest first.
    pub history: Vec<String>,
}
