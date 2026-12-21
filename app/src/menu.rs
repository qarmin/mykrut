use zelazo::{
    app::{Element, Task, ViewCx},
    widgets::{MenuItem, context_menu},
};

use crate::{
    listing::{Sort, SortKey},
    model::{FileManager, Msg},
};

/// What the selection allows, for the enabled state and the wording of the entries.
#[derive(Clone, Copy)]
struct ItemContext {
    can_paste: bool,
    single: bool,
    all_archives: bool,
    /// How many items are selected when all of them are folders, else 0.
    folders: usize,
    sort: Sort,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    OpenWith,
    Rename,
    Trash,
    Copy,
    Cut,
    Paste,
    NewFolder,
    NewFile,
    Refresh,
    Properties,
    AddBookmark,
    NewTab,
    BulkRename,
    Extract,
    Compress,
    OpenTerminal,
    OpenAsRoot,
    EmptyTrash,
    MountImage,
    OpenLocation,
    Restore,
    DeletePermanently,
    CopyPath,
    SortBy(SortKey),
    RemoveBookmark,
}

impl Action {
    fn item(self, ctx: &ItemContext, default_app: Option<&str>) -> MenuItem {
        let ItemContext {
            can_paste,
            single,
            all_archives,
            folders,
            sort,
        } = *ctx;
        match self {
            Self::Open => {
                MenuItem::new(default_app.map_or_else(|| "Open".to_owned(), |name| format!("Open with {name}")))
            }
            Self::OpenWith => MenuItem::new("Open with..."),
            Self::Rename => MenuItem::new("Rename").disabled(!single).shortcut("F2"),
            Self::Trash => MenuItem::new("Move to trash").shortcut("Del"),
            Self::Copy => MenuItem::new("Copy").shortcut("Ctrl+C").divided(),
            Self::Cut => MenuItem::new("Cut").shortcut("Ctrl+X"),
            Self::Paste => MenuItem::new("Paste").disabled(!can_paste).shortcut("Ctrl+V"),
            Self::NewFolder => MenuItem::new("New folder").divided().shortcut("Ctrl+Shift+N"),
            Self::NewFile => MenuItem::new("New file").shortcut("Ctrl+N"),
            Self::Refresh => MenuItem::new("Refresh"),
            Self::Properties => MenuItem::new("Properties").shortcut("Ctrl+I").divided(),
            Self::AddBookmark => MenuItem::new("Add to bookmarks").disabled(!single),
            Self::NewTab => MenuItem::new(if folders > 1 {
                "Open in new tabs"
            } else {
                "Open in new tab"
            })
            .disabled(folders == 0),
            Self::CopyPath => MenuItem::new(if single { "Copy path" } else { "Copy paths" }),
            Self::Extract => MenuItem::new("Extract here").disabled(!all_archives),
            Self::Compress => MenuItem::new("Compress..."),
            Self::OpenTerminal => MenuItem::new("Open terminal here").divided(),
            Self::OpenAsRoot => MenuItem::new("Open as root"),
            Self::Restore => MenuItem::new("Restore"),
            Self::DeletePermanently => MenuItem::new("Delete permanently...").shortcut("Shift+Del"),
            Self::EmptyTrash => MenuItem::new("Empty trash").divided(),
            Self::MountImage => MenuItem::new("Mount disk image"),
            Self::OpenLocation => MenuItem::new("Open item location").disabled(!single),
            Self::RemoveBookmark => MenuItem::new("Remove bookmark"),
            Self::SortBy(key) => {
                let arrow = match (sort.key == key, sort.descending) {
                    (true, true) => " (descending)",
                    (true, false) => " (ascending)",
                    _ => "",
                };
                let item = MenuItem::new(format!("Sort by {}{arrow}", key.label().to_lowercase()));
                if key == SortKey::Name { item.divided() } else { item }
            }
            Self::BulkRename => MenuItem::new("Bulk rename...").disabled(single).shortcut("F6"),
        }
    }
}

pub fn actions_for(on_row: bool, in_trash: bool) -> Vec<Action> {
    use Action::{
        AddBookmark, BulkRename, Compress, Copy, CopyPath, Cut, DeletePermanently, EmptyTrash, Extract, NewFile,
        NewFolder, NewTab, Open, OpenAsRoot, OpenTerminal, OpenWith, Paste, Properties, Refresh, Rename, Restore,
        SortBy, Trash,
    };
    if on_row && in_trash {
        vec![Restore, DeletePermanently, Copy, CopyPath, Properties]
    } else if on_row {
        vec![
            Open,
            OpenWith,
            NewTab,
            Rename,
            BulkRename,
            Extract,
            Compress,
            Trash,
            DeletePermanently,
            Copy,
            Cut,
            CopyPath,
            Paste,
            AddBookmark,
            NewFolder,
            NewFile,
            Refresh,
            OpenTerminal,
            OpenAsRoot,
            Properties,
        ]
    } else if in_trash {
        vec![Refresh, EmptyTrash]
    } else {
        let mut actions = vec![Paste, NewFolder, NewFile, Refresh];
        actions.extend(SortKey::ALL.map(SortBy));
        actions.extend([OpenTerminal, OpenAsRoot]);
        actions
    }
}

impl FileManager {
    pub(crate) fn context_menu(&self, cx: &ViewCx) -> Element<Msg> {
        let Some(menu) = &self.menu else {
            return Element::container("no-menu");
        };
        let can_paste = self.clipboard.is_some();
        let single = self.tab().selected.len() == 1;
        let selected = self.tab().selected_entries();
        let all_archives = !selected.is_empty() && selected.iter().all(|e| crate::archive::is_archive_entry(e));
        let ctx = ItemContext {
            can_paste,
            single,
            all_archives,
            folders: self.selected_folders().len(),
            sort: self.tab().sort,
        };
        let items: Vec<MenuItem> = menu
            .actions
            .iter()
            .map(|a| a.item(&ctx, menu.default_app.as_deref()))
            .collect();
        context_menu(cx, "context-menu", menu.at, items, Msg::MenuPick, Msg::CloseMenu)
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
            Action::CopyPath => self.copy_paths_as_text(),
            Action::Paste => self.apply(Msg::Paste),
            Action::NewFolder => self.apply(Msg::StartNewFolder),
            Action::NewFile => self.apply(Msg::StartNewFile),
            Action::Refresh => self.tab_mut().load(),
            Action::Properties => self.apply(Msg::ShowProperties),
            Action::AddBookmark => self.apply(Msg::AddBookmark),
            Action::NewTab => self.apply(Msg::OpenInNewTab),
            Action::Extract => self.apply(Msg::Extract),
            Action::Compress => self.apply(Msg::StartCompress),
            Action::BulkRename => self.apply(Msg::StartBulkRename),
            Action::OpenTerminal => {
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
            Action::RemoveBookmark => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, ItemContext};
    use crate::listing::Sort;

    #[test]
    fn open_label_names_the_default_app() {
        assert_eq!(
            Action::Open
                .item(
                    &ItemContext {
                        can_paste: false,
                        single: true,
                        all_archives: false,
                        folders: 0,
                        sort: Sort::default()
                    },
                    None
                )
                .label,
            "Open"
        );
        assert_eq!(
            Action::Open
                .item(
                    &ItemContext {
                        can_paste: false,
                        single: true,
                        all_archives: false,
                        folders: 0,
                        sort: Sort::default()
                    },
                    Some("Kate")
                )
                .label,
            "Open with Kate"
        );
    }
}
