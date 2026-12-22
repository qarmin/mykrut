use mykrut_core::copy_progress::Op;
use zelazo::{
    app::{Element, Modifiers, Task, ViewCx},
    widgets::{MenuItem, context_menu},
};

use crate::{
    folder_pick::PickMsg,
    i18n::{tr, trf},
    listing::{Sort, SortKey},
    model::{Dialog, FileManager, MenuState, Msg},
    recent_edit::RecentMsg,
    search::Collection,
};

/// Template entries in the empty-space menu; the menu has no submenus, so a long templates folder is cut here.
const MAX_TEMPLATES: usize = 10;
const MAX_SCRIPTS: usize = 10;
const NOT_IN_COLLECTION: [Action; 9] = [
    Action::Paste,
    Action::PasteInto,
    Action::NewFolder,
    Action::NewFolderWith,
    Action::NewFile,
    Action::Refresh,
    Action::OpenTerminal,
    Action::OpenAsRoot,
    Action::AddBookmark,
];

/// What the selection allows, for the enabled state and the wording of the entries.
#[derive(Clone, Copy)]
struct ItemContext {
    can_paste: bool,
    single: bool,
    all_archives: bool,
    /// How many items are selected when all of them are folders, else 0.
    folders: usize,
    sort: Sort,
    columns: [bool; crate::columns::COUNT],
    /// Every selected item is starred.
    starred: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    OpenWith,
    Rename,
    Trash,
    Copy,
    Cut,
    CopyTo,
    MoveTo,
    Paste,
    PasteInto,
    NewFolder,
    NewFolderWith,
    NewFile,
    Refresh,
    Properties,
    AddBookmark,
    Star,
    NewTab,
    NewWindow,
    BulkRename,
    Extract,
    ExtractTo,
    Compress,
    OpenTerminal,
    /// Open terminal in the single selected folder.
    OpenInTerminal,
    OpenAsRoot,
    EmptyTrash,
    MountImage,
    OpenLocation,
    Restore,
    DeletePermanently,
    CopyPath,
    MakeLink,
    SortBy(SortKey),
    ToggleColumn(crate::columns::Column),
    RemoveBookmark,
    RenameBookmark,
    MoveBookmarkUp,
    MoveBookmarkDown,
    SelectAll,
    SelectMatching,
    InvertSelection,
    ForgetRecent,
    ClearRecent,
    /// The template at this index of `MenuState::templates`.
    NewFromTemplate(u8),
    /// The script at this index of `MenuState::scripts`.
    RunScript(u8),
    /// The action at this index of `MenuState::user_actions`.
    RunUserAction(u8),
}

impl Action {
    fn item(self, ctx: &ItemContext, menu: &MenuState) -> MenuItem {
        let default_app = menu.default_app.as_deref();
        let ItemContext {
            can_paste,
            single,
            all_archives,
            folders,
            sort,
            columns,
            starred,
        } = *ctx;
        match self {
            Self::Open => MenuItem::new(default_app.map_or_else(
                || tr("Open").to_owned(),
                |name| trf("Open with {app}", &[("app", name)]),
            )),
            Self::OpenWith => MenuItem::new(tr("Open with...")),
            Self::Rename => MenuItem::new(tr("Rename")).disabled(!single).shortcut("F2"),
            Self::Trash => MenuItem::new(tr("Move to trash")).shortcut("Del").destructive(),
            Self::Copy => MenuItem::new(tr("Copy")).shortcut("Ctrl+C").divided(),
            Self::Cut => MenuItem::new(tr("Cut")).shortcut("Ctrl+X"),
            Self::CopyTo => MenuItem::new(tr("Copy to...")),
            Self::MoveTo => MenuItem::new(tr("Move to...")),
            Self::Paste => MenuItem::new(tr("Paste")).disabled(!can_paste).shortcut("Ctrl+V"),
            Self::PasteInto => MenuItem::new(tr("Paste into folder")).disabled(!can_paste),
            Self::NewFolder => MenuItem::new(tr("New folder")).divided().shortcut("Ctrl+Shift+N"),
            Self::NewFolderWith => MenuItem::new(tr("New folder with selection...")).divided(),
            Self::NewFile => MenuItem::new(tr("New file")).shortcut("Ctrl+N"),
            Self::Refresh => MenuItem::new(tr("Refresh")),
            Self::Properties => MenuItem::new(tr("Properties")).shortcut("Ctrl+I").divided(),
            Self::AddBookmark => MenuItem::new(tr("Add to bookmarks")).disabled(!single),
            Self::Star => MenuItem::new(if starred { tr("Unstar") } else { tr("Star") }),
            Self::NewTab => MenuItem::new(if folders > 1 {
                tr("Open in new tabs")
            } else {
                tr("Open in new tab")
            })
            .disabled(folders == 0),
            Self::NewWindow => MenuItem::new(if folders > 1 {
                tr("Open in new windows")
            } else {
                tr("Open in new window")
            }),
            Self::CopyPath => MenuItem::new(if single { tr("Copy path") } else { tr("Copy paths") }),
            Self::MakeLink => MenuItem::new(if single { tr("Make link") } else { tr("Make links") }),
            Self::Extract => MenuItem::new(tr("Extract here")).disabled(!all_archives),
            Self::ExtractTo => MenuItem::new(tr("Extract to...")).disabled(!all_archives),
            Self::Compress => MenuItem::new(tr("Compress...")),
            Self::OpenTerminal => MenuItem::new(tr("Open terminal here")).divided(),
            Self::OpenInTerminal => MenuItem::new(tr("Open in terminal")),
            Self::OpenAsRoot => MenuItem::new(tr("Open as root")),
            Self::Restore => MenuItem::new(tr("Restore")),
            Self::DeletePermanently => MenuItem::new(tr("Delete permanently..."))
                .shortcut("Shift+Del")
                .destructive(),
            Self::EmptyTrash => MenuItem::new(tr("Empty trash")).divided().destructive(),
            Self::MountImage => MenuItem::new(tr("Mount disk image")),
            Self::OpenLocation => MenuItem::new(tr("Open item location")).disabled(!single),
            Self::RenameBookmark => MenuItem::new(tr("Rename...")),
            Self::MoveBookmarkUp => MenuItem::new(tr("Move up")),
            Self::MoveBookmarkDown => MenuItem::new(tr("Move down")),
            Self::RemoveBookmark => MenuItem::new(tr("Remove bookmark")).divided().destructive(),
            Self::ForgetRecent => MenuItem::new(tr("Remove from recent")),
            Self::ClearRecent => MenuItem::new(tr("Clear recent files")).destructive(),
            Self::SelectAll => MenuItem::new(tr("Select all")).shortcut("Ctrl+A").divided(),
            Self::SelectMatching => MenuItem::new(tr("Select items matching...")).shortcut("Ctrl+S"),
            Self::InvertSelection => MenuItem::new(tr("Invert selection")).shortcut("Ctrl+Shift+I"),
            Self::NewFromTemplate(index) => {
                let name = menu
                    .templates
                    .get(usize::from(index))
                    .and_then(|t| t.file_stem())
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                MenuItem::new(trf("New {template}", &[("template", &name)]))
            }
            Self::RunScript(index) => {
                let name = menu
                    .scripts
                    .get(usize::from(index))
                    .map_or_else(String::new, |s| mykrut_core::scripts::label(s));
                let item = MenuItem::new(trf("Script: {script}", &[("script", &name)]));
                if index == 0 { item.divided() } else { item }
            }
            Self::RunUserAction(index) => {
                let label = menu
                    .user_actions
                    .get(usize::from(index))
                    .map_or_else(String::new, |offered| offered.label.clone());
                let item = MenuItem::new(label);
                if index == 0 { item.divided() } else { item }
            }
            Self::SortBy(key) => {
                let what = key.label().to_lowercase();
                let args = [("key", what.as_str())];
                let label = match (sort.key == key, sort.descending) {
                    (true, true) => trf("Sort by {key} (descending)", &args),
                    (true, false) => trf("Sort by {key} (ascending)", &args),
                    _ => trf("Sort by {key}", &args),
                };
                let item = MenuItem::new(label);
                if key == SortKey::Name { item.divided() } else { item }
            }
            Self::ToggleColumn(column) => crate::columns::menu_item(column, columns),
            Self::BulkRename => MenuItem::new(tr("Bulk rename...")).disabled(single).shortcut("F6"),
        }
    }
}

pub fn actions_for(on_row: bool, in_trash: bool) -> Vec<Action> {
    use Action::{
        AddBookmark, BulkRename, Compress, Copy, CopyPath, CopyTo, Cut, DeletePermanently, EmptyTrash, Extract,
        ExtractTo, InvertSelection, MakeLink, MoveTo, NewFile, NewFolder, NewFolderWith, NewTab, NewWindow, Open,
        OpenAsRoot, OpenInTerminal, OpenTerminal, OpenWith, Paste, PasteInto, Properties, Refresh, Rename, Restore,
        SelectAll, SelectMatching, SortBy, Star, Trash,
    };
    if on_row && in_trash {
        vec![Restore, DeletePermanently, Copy, CopyPath, Properties]
    } else if on_row {
        vec![
            Open,
            OpenWith,
            NewTab,
            NewWindow,
            Rename,
            BulkRename,
            Extract,
            ExtractTo,
            Compress,
            Trash,
            DeletePermanently,
            Copy,
            Cut,
            CopyTo,
            MoveTo,
            CopyPath,
            MakeLink,
            Paste,
            PasteInto,
            AddBookmark,
            Star,
            NewFolderWith,
            OpenInTerminal,
            Properties,
        ]
    } else if in_trash {
        vec![Refresh, EmptyTrash]
    } else {
        let mut actions = vec![
            Paste,
            NewFolder,
            NewFile,
            Refresh,
            SelectAll,
            SelectMatching,
            InvertSelection,
        ];
        actions.extend(SortKey::MENU.map(SortBy));
        actions.extend([NewWindow, OpenTerminal, OpenAsRoot]);
        actions
    }
}

impl FileManager {
    pub(crate) fn context_menu(&self, cx: &ViewCx) -> Element<Msg> {
        let Some(menu) = &self.menu else {
            return Element::container("no-menu");
        };
        let can_paste = self.clipboard.is_some();
        let selection = &self.tab().selected;
        let folders = selection.folder_count();
        let ctx = match &menu.folder {
            Some(folder) => ItemContext {
                can_paste,
                single: true,
                all_archives: false,
                folders: 1,
                sort: self.tab().sort,
                columns: self.columns,
                starred: self.starred.contains(folder),
            },
            None => ItemContext {
                can_paste,
                single: selection.len() == 1,
                all_archives: menu.all_archives,
                folders: if folders == selection.len() { folders } else { 0 },
                sort: self.tab().sort,
                columns: self.columns,
                starred: self.selection_starred(),
            },
        };
        let items: Vec<MenuItem> = menu.actions.iter().map(|a| a.item(&ctx, menu)).collect();
        context_menu(cx, "context-menu", menu.at, items, Msg::MenuPick, Msg::CloseMenu)
    }

    pub(crate) fn pick_menu(&mut self, index: usize) -> Task<Msg> {
        let Some(menu) = self.menu.take() else {
            return Task::none();
        };
        let Some(action) = menu.actions.get(index).copied() else {
            return Task::none();
        };
        if let Some(folder) = menu.folder {
            return self.folder_action(action, folder);
        }
        match (action, menu.bookmark) {
            (
                Action::RemoveBookmark | Action::RenameBookmark | Action::MoveBookmarkUp | Action::MoveBookmarkDown,
                Some(path),
            ) => self.bookmark_action(action, path),
            (Action::NewFromTemplate(i), _) => match menu.templates.into_iter().nth(usize::from(i)) {
                Some(template) => {
                    let name = template
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    self.start_dialog(Dialog::NewFromTemplate(template), name);
                    Task::none()
                }
                None => Task::none(),
            },
            (Action::RunUserAction(i), _) => {
                if let Some(offered) = menu.user_actions.get(usize::from(i)) {
                    self.run_user_action(offered);
                }
                Task::none()
            }
            (Action::RunScript(i), _) => {
                if let Some(script) = menu.scripts.get(usize::from(i)) {
                    self.run_script(script);
                }
                Task::none()
            }
            _ => self.run_action(action),
        }
    }

    pub(crate) fn open_menu(&mut self, x: f32, y: f32, row: Option<usize>) {
        let outside = row.is_some_and(|r| {
            let tab = self.tab();
            tab.entry(r).is_some_and(|e| !tab.selected.contains(&e.path))
        });
        if let (Some(row), true) = (row, outside) {
            self.tab_mut().select_row(row, Modifiers::NONE);
        }
        let selected = self.tab().selected_entries();
        let default_app = match (selected.as_slice(), row) {
            ([entry], Some(_)) if !entry.is_dir() => crate::default_app::default_app_name(&entry.path),
            _ => None,
        };
        let image = matches!(selected.as_slice(), [e] if crate::devices::is_disk_image(&e.path));
        let all_archives = !selected.is_empty() && selected.iter().all(|e| crate::archive::is_archive_entry(e));
        let single_folder = matches!(selected.as_slice(), [only] if only.is_dir());
        let all_folders = !selected.is_empty() && selected.iter().all(|e| e.is_dir());
        let mut actions = actions_for(row.is_some(), self.tab().in_trash());
        // Inapplicable entries are left out instead of greyed, so the item menu still fits a 700 px window.
        actions.retain(|action| match action {
            Action::Extract | Action::ExtractTo => all_archives,
            Action::BulkRename => selected.len() > 1,
            Action::Paste if row.is_some() => self.clipboard.is_some(),
            Action::PasteInto => self.clipboard.is_some() && single_folder,
            Action::NewTab | Action::NewWindow if row.is_some() => all_folders,
            Action::OpenInTerminal => single_folder,
            _ => true,
        });
        let templates = match (&self.templates_dir, row, self.tab().in_trash()) {
            (Some(dir), None, false) => mykrut_core::templates::list(dir, MAX_TEMPLATES),
            _ => Vec::new(),
        };
        if let Some(at) = actions.iter().position(|a| *a == Action::NewFile) {
            let entries = (0..templates.len()).map(|i| Action::NewFromTemplate(i as u8));
            actions.splice((at + 1)..=at, entries);
        }
        let scripts = match (&self.scripts_dir, row, self.tab().in_trash()) {
            (Some(dir), Some(_), false) => mykrut_core::scripts::list(dir, MAX_SCRIPTS),
            _ => Vec::new(),
        };
        if let Some(at) = actions.iter().position(|a| *a == Action::Properties) {
            let entries = (0..scripts.len()).map(|i| Action::RunScript(i as u8));
            actions.splice(at..at, entries);
        }
        let user_actions = self.applicable_user_actions(row.is_some());
        let anchor = if row.is_some() {
            Action::Properties
        } else {
            Action::NewWindow
        };
        if let Some(at) = actions.iter().position(|a| *a == anchor) {
            let entries = (0..user_actions.len()).map(|i| Action::RunUserAction(i as u8));
            actions.splice(at..at, entries);
        }
        if row.is_some() && self.tab().search.is_some() {
            actions.retain(|a| *a != Action::NewFolderWith);
            actions.insert(1, Action::OpenLocation);
        }
        if row.is_some() && image {
            actions.insert(1, Action::MountImage);
        }
        if let Some(collection) = self.collection() {
            // The files of a collection belong to no folder, so what acts on the current folder is left out.
            actions.retain(|a| !NOT_IN_COLLECTION.contains(a));
            match (collection, row) {
                (Collection::Recent, Some(_)) => actions.insert(2, Action::ForgetRecent),
                (Collection::Recent, None) => actions = vec![Action::ClearRecent],
                (Collection::Starred, Some(_)) => {}
                (Collection::Starred, None) => actions = vec![Action::SelectAll, Action::InvertSelection],
            }
        }
        self.menu = Some(MenuState {
            at: (x, y),
            actions,
            default_app,
            bookmark: None,
            folder: None,
            all_archives,
            templates,
            scripts,
            user_actions,
        });
    }

    fn run_script(&mut self, script: &std::path::Path) {
        let selected = self.tab().selected_paths();
        let name = mykrut_core::scripts::label(script);
        self.status_note = Some(if crate::spawn::run_script(script, &selected, &self.tab().current) {
            trf("Started {app}", &[("app", &name)])
        } else {
            trf("Could not start {app}", &[("app", &name)])
        });
    }

    /// A single selected folder, otherwise the folder being viewed.
    fn menu_target_dir(&self) -> std::path::PathBuf {
        let tab = self.tab();
        match tab.selected_entries().as_slice() {
            [only] if only.is_dir() => only.path.clone(),
            _ => tab.current.clone(),
        }
    }

    fn copy_paths_as_text(&mut self) -> Task<Msg> {
        self.menu = None;
        let text: Vec<String> = self
            .tab()
            .selected_paths()
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        Task::copy_to_clipboard(text.join("\n"))
    }

    pub(crate) fn run_action(&mut self, action: Action) -> Task<Msg> {
        match action {
            Action::Open => self.open_selected(),
            Action::OpenWith => self.apply(Msg::ShowOpenWith),
            Action::OpenLocation => self.apply(Msg::OpenLocation),
            Action::Rename => self.apply(Msg::StartRename),
            Action::Trash => self.trash_selected(),
            Action::Restore => self.apply(Msg::RestoreSelected),
            Action::DeletePermanently => self.apply(Msg::AskDelete),
            Action::Copy => self.apply(Msg::Copy),
            Action::Cut => self.apply(Msg::Cut),
            Action::CopyTo => self.apply(Msg::Pick(PickMsg::Start(Op::Copy))),
            Action::MoveTo => self.apply(Msg::Pick(PickMsg::Start(Op::Move))),
            Action::CopyPath => self.copy_paths_as_text(),
            Action::MakeLink => self.apply(Msg::MakeLink),
            Action::Paste => self.apply(Msg::Paste),
            Action::PasteInto => match self.tab().selected_paths().as_slice() {
                [folder] => self.apply(Msg::PasteInto(folder.clone())),
                _ => Task::none(),
            },
            Action::NewFolder => self.apply(Msg::StartNewFolder),
            Action::NewFolderWith => self.apply(Msg::StartNewFolderWith),
            Action::NewFile => self.apply(Msg::StartNewFile),
            Action::Refresh => self.tab_mut().load(),
            Action::SelectAll => self.apply(Msg::SelectAll),
            Action::SelectMatching => self.apply(Msg::StartSelectPattern),
            Action::InvertSelection => self.apply(Msg::InvertSelection),
            Action::Properties => self.apply(Msg::ShowProperties),
            Action::AddBookmark => self.apply(Msg::AddBookmark),
            Action::Star => self.apply(Msg::Star(!self.selection_starred())),
            Action::NewTab => self.apply(Msg::OpenInNewTab),
            Action::NewWindow => self.apply(Msg::OpenInNewWindow),
            Action::Extract => self.apply(Msg::Extract),
            Action::ExtractTo => self.apply(Msg::Pick(PickMsg::StartExtract)),
            Action::Compress => self.apply(Msg::StartCompress),
            Action::BulkRename => self.apply(Msg::StartBulkRename),
            Action::OpenTerminal | Action::OpenInTerminal => {
                crate::spawn::open_terminal(&self.menu_target_dir());
                Task::none()
            }
            Action::OpenAsRoot => {
                crate::spawn::open_as_root(&self.menu_target_dir());
                Task::none()
            }
            Action::EmptyTrash => self.apply(Msg::EmptyTrash),
            Action::MountImage => self.apply(Msg::MountImage),
            Action::SortBy(key) => self.apply(Msg::SortBy(key)),
            Action::ToggleColumn(column) => self.apply(Msg::SetColumn(column, !self.column_shown(column))),
            Action::ForgetRecent => self.apply(Msg::Recent(RecentMsg::ForgetSelected)),
            Action::ClearRecent => self.apply(Msg::Recent(RecentMsg::Clear)),
            Action::RemoveBookmark
            | Action::RenameBookmark
            | Action::MoveBookmarkUp
            | Action::MoveBookmarkDown
            | Action::NewFromTemplate(_)
            | Action::RunScript(_)
            | Action::RunUserAction(_) => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, ItemContext, MenuState};
    use crate::listing::Sort;

    fn label(action: Action, default_app: Option<&str>, templates: Vec<std::path::PathBuf>) -> String {
        let ctx = ItemContext {
            can_paste: false,
            single: true,
            all_archives: false,
            folders: 0,
            sort: Sort::default(),
            columns: [false; crate::columns::COUNT],
            starred: false,
        };
        let menu = MenuState {
            at: (0.0, 0.0),
            actions: vec![action],
            default_app: default_app.map(str::to_owned),
            bookmark: None,
            folder: None,
            all_archives: false,
            templates,
            scripts: vec!["/s/Resize images.sh".into()],
            user_actions: Vec::new(),
        };
        action.item(&ctx, &menu).label
    }

    #[test]
    fn open_label_names_the_default_app() {
        assert_eq!(label(Action::Open, None, Vec::new()), "Open");
        assert_eq!(label(Action::Open, Some("Kate"), Vec::new()), "Open with Kate");
    }

    #[test]
    fn a_template_entry_is_named_after_the_file_without_its_extension() {
        let templates = vec!["/t/Letter.odt".into(), "/t/Notes.md".into()];
        assert_eq!(label(Action::NewFromTemplate(1), None, templates), "New Notes");
        assert_eq!(label(Action::RunScript(0), None, Vec::new()), "Script: Resize images");
    }
}
