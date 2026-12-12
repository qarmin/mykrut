use std::path::PathBuf;
use std::sync::Arc;

use mykrut_core::{Conflict, FileEntry};
use zelazo::app::{Key, Modifiers};

use crate::listing::SortKey;
use crate::menu::Action;
use crate::nav::Nav;
use crate::props::Counts;
use crate::thumbs::Ready;
use crate::transfer::{ProgressView, Summary};
use crate::undo::UndoOp;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Go(PathBuf),
    Back,
    Forward,
    Up,
    Home,
    Refresh,
    Listed {
        tab: u64,
        token: u64,
        result: Result<Arc<Vec<FileEntry>>, String>,
        free_space: Option<mykrut_core::disk_space::DiskSpace>,
    },
    ShowHidden(bool),
    SortBy(SortKey),
    RowDown {
        row: usize,
        modifiers: Modifiers,
        clicks: u8,
    },
    BackgroundDown,
    Band {
        at: (f32, f32),
        delta: (f32, f32),
        layout: crate::band::BandLayout,
    },
    OpenMenu(f32, f32, Option<usize>),
    CloseMenu,
    MenuPick(usize),
    PathEdited(String),
    PathSubmit(String),
    Shortcut(Key, Modifiers, Nav),
    StartNewFolder,
    StartNewFile,
    StartRename,
    DialogInput(String),
    DialogOk,
    DialogCancel,
    Finished(Result<String, String>),
    SelectAll,
    Copy,
    Cut,
    Paste,
    PasteText(Option<String>),
    AskDelete,
    TransferProgress(ProgressView),
    TransferConflict(PathBuf),
    TransferDone(Summary),
    ConflictAnswer(Conflict, bool),
    TransferCancel,
    TransferPause,
    TrashSelected,
    EditPath,
    RestoreSelected,
    EmptyTrash,
    NewTab,
    CloseTab(usize),
    SelectTab(usize),
    CycleTab(bool),
    ToggleView,
    ToggleSplit,
    SplitResize(f32),
    SidebarResize(f32),
    DevicesTick,
    DevicesListed(Vec<crate::devices::Device>),
    OpenDevice(usize),
    UnmountDevice(usize),
    DeviceMounted(Option<PathBuf>),
    ShowOpenWith,
    CloseOpenWith,
    OpenWithPick(usize),
    OpenWithDefault(bool),
    OpenWithCommand(String),
    OpenWithRun,
    Activate(usize, Box<Self>),
    ToOtherPane(bool),
    GridScrolled(f64),
    ThumbReady {
        path: PathBuf,
        ready: Option<Ready>,
    },
    ThumbTick,
    Zoom(i32),
    ShowProperties,
    CloseProperties,
    PropsMode(u32, bool),
    PropsApplyMode,
    PropsCount(Counts, bool),
    DropFiles(Vec<PathBuf>),
    Undo,
    Redo,
    UndoDone {
        op: UndoOp,
        undone: bool,
        error: Option<String>,
    },
    Done {
        note: String,
        op: Option<UndoOp>,
    },
    StartBulkRename,
    Extract,
    ExtractNeedsPassword {
        archives: Vec<PathBuf>,
        retry: bool,
    },
    StartCompress,
    OpenSettings,
    CloseSettings,
    SetDarkTheme(bool),
    SetThumbSize(u8),
    SetItemSize(u32),
    SetColumn(usize, bool),
    ResizeColumn(usize, f32),
    RemoteOpen(String),
    RemotePassword(String, String),
    RemoteMountDone {
        uri: String,
        anonymous: bool,
        result: Result<(), String>,
    },
    SetMonoIcons(bool),
    SetAutoRefresh(bool),
    WatchChanged(PathBuf),
    WatchRefresh,
    ApplyTheme,
    AddBookmark,
    RemoveBookmark(PathBuf),
    OpenInNewTab,
    SearchOpen,
    SearchClose,
    SearchEdited(String),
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
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    NewFolder,
    NewFile,
    ConfirmEmptyTrash,
    ConfirmOpen(Vec<PathBuf>),
    RemotePassword { uri: String, retry: bool },
    Rename(PathBuf),
    ConfirmDelete(Vec<PathBuf>),
    BulkRename(Vec<PathBuf>),
    Compress(Vec<PathBuf>),
    ExtractPassword { archives: Vec<PathBuf>, retry: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuState {
    pub at: (f32, f32),
    pub actions: Vec<Action>,
    pub default_app: Option<String>,
}
