use mykrut_core::copy_progress::Op;
use zelazo::{
    app::{Element, Modifiers, Task, ViewCx},
    widgets::{MenuInput, MenuItem, nested_menu},
};

pub use crate::menu_entries::{Action, Group, actions_for};
use crate::{
    folder_pick::PickMsg,
    menu_entries::ItemContext,
    model::{Dialog, FileManager, MenuState, Msg},
    recent_edit::RecentMsg,
    search::Collection,
};

/// A templates or scripts folder longer than this is cut, so its submenu stays within the window.
const MAX_TEMPLATES: usize = 20;
/// Scripts in the whole tree of the scripts folder, subfolders included.
const MAX_SCRIPTS: usize = 40;
/// Applications listed in the Open with submenu; the rest are in the dialog behind "Other application...".
const MAX_APPS: usize = 12;
/// What would put something into a folder, which the results of a search are not.
const NOT_IN_RESULTS: [Action; 6] = [
    Action::Paste,
    Action::PasteLinks,
    Action::NewFolder,
    Action::NewFolderWith,
    Action::NewFile,
    Action::Duplicate,
];
const NOT_IN_COLLECTION: [Action; 11] = [
    Action::Paste,
    Action::PasteInto,
    Action::PasteLinks,
    Action::NewFolder,
    Action::NewFolderWith,
    Action::NewFile,
    Action::Refresh,
    Action::OpenTerminal,
    Action::OpenAsRoot,
    Action::AddBookmark,
    Action::Duplicate,
];

impl FileManager {
    pub(crate) fn context_menu(&self, cx: &ViewCx) -> Element<Msg> {
        let at = self.menu.as_ref().map_or((0.0, 0.0), |m| m.at);
        self.context_menu_at(cx, at)
    }

    /// The menu at `at` in the coordinates of the node it is a child of.
    pub(crate) fn context_menu_at(&self, cx: &ViewCx, at: (f32, f32)) -> Element<Msg> {
        let Some(menu) = &self.menu else {
            return Element::container("no-menu");
        };
        let can_paste = self.can_paste();
        let can_paste_links = self.can_paste_links();
        let selection = &self.tab().selected;
        let folders = selection.folder_count();
        let color = self.menu_color();
        let ctx = match (&menu.folder, &menu.side) {
            (folder, side) if folder.is_some() || side.is_some() => ItemContext {
                keymap: &self.keymap,
                can_paste,
                can_paste_links,
                single: true,
                all_archives: false,
                folders: 1,
                sort: self.tab().sort,
                columns: self.columns,
                starred: self.menu_path(menu).is_some_and(|folder| self.starred.contains(folder)),
                pinned: false,
                color,
            },
            _ => ItemContext {
                keymap: &self.keymap,
                can_paste,
                can_paste_links,
                single: selection.len() == 1,
                all_archives: menu.all_archives,
                folders: if folders == selection.len() { folders } else { 0 },
                sort: self.tab().sort,
                columns: self.columns,
                starred: self.selection_starred(),
                pinned: self.selection_pinned(),
                color,
            },
        };
        let items: Vec<MenuItem> = menu.actions.iter().map(|a| a.entry(&ctx, menu)).collect();
        crate::menu_icons::tinted(nested_menu(cx, "context-menu", at, &items, &menu.open, Msg::Menu))
    }

    pub(crate) fn menu_input(&mut self, input: MenuInput) -> Task<Msg> {
        match input {
            MenuInput::Pick(path) => return self.pick_menu_path(&path),
            MenuInput::Open(path) => {
                if let Some(menu) = &mut self.menu {
                    menu.open = path;
                }
            }
            MenuInput::Close => self.menu = None,
        }
        Task::none()
    }

    fn entry_at(menu: &MenuState, path: &[usize]) -> Option<Action> {
        let (&last, groups) = path.split_last()?;
        let mut entries = menu.actions.clone();
        for &index in groups {
            let Some(Action::Group(group)) = entries.get(index) else {
                return None;
            };
            entries = group.children(menu);
        }
        entries.get(last).copied()
    }

    pub(crate) fn pick_menu(&mut self, index: usize) -> Task<Msg> {
        self.pick_menu_path(&[index])
    }

    /// `path` is the index in the top menu, then in the submenu of that entry, and so on.
    fn pick_menu_path(&mut self, path: &[usize]) -> Task<Msg> {
        let Some(menu) = self.menu.take() else {
            return Task::none();
        };
        let Some(action) = Self::entry_at(&menu, path) else {
            return Task::none();
        };
        if let Action::RunUserAction(i) = action {
            if let Some(offered) = menu.user_actions.get(usize::from(i)) {
                self.run_user_action(offered);
            }
            return Task::none();
        }
        if let Some(entry) = menu.side {
            return self.side_action(action, entry);
        }
        if let Some(folder) = menu.folder {
            return self.folder_action(action, folder);
        }
        if let Action::Drop(pick) = action {
            return self.drop_picked(pick, menu.dropped);
        }
        match action {
            Action::NewFromTemplate(i) => match menu.templates.into_iter().nth(usize::from(i)) {
                Some(template) => {
                    let name = template
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    self.start_name_dialog(Dialog::NewFromTemplate(template), name, false)
                }
                None => Task::none(),
            },
            Action::OpenWithApp(i) => {
                if let Some(app) = menu.apps.get(usize::from(i)) {
                    self.open_with_app(app);
                }
                Task::none()
            }
            Action::RunScript(i) => {
                if let Some(script) = menu.scripts.scripts.get(usize::from(i)) {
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
        if row.is_none() {
            // the entries of this menu are about the folder shown, not about what was selected in it
            self.tab_mut().selected.clear();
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
        let no_folder = !selected.iter().any(|e| e.is_dir());
        let mut actions = actions_for(row.is_some(), self.tab().in_trash());
        // Inapplicable entries are left out instead of greyed, so the item menu still fits a 700 px window.
        actions.retain(|action| match action {
            Action::Extract | Action::ExtractTo => all_archives,
            Action::Rename => selected.len() == 1,
            Action::BulkRename => selected.len() > 1,
            Action::NewTab | Action::NewWindow if row.is_some() => all_folders,
            Action::Group(Group::FolderIcon) => all_folders,
            Action::OpenWith => all_folders || no_folder,
            Action::PasteInto | Action::OpenInTerminal => single_folder,
            _ => true,
        });
        let templates = match (&self.templates_dir, row, self.tab().in_trash()) {
            (Some(dir), None, false) => mykrut_core::templates::list(dir, MAX_TEMPLATES),
            _ => Vec::new(),
        };
        if let (Some(at), false) = (actions.iter().position(|a| *a == Action::NewFile), templates.is_empty()) {
            actions.insert(at + 1, Action::Group(Group::NewDocument));
        }
        let scripts = match (&self.scripts_dir, row, self.tab().in_trash()) {
            (Some(dir), Some(_), false) => crate::script_menu::ScriptTree::collect(dir, MAX_SCRIPTS),
            _ => crate::script_menu::ScriptTree::default(),
        };
        if let (Some(at), false) = (
            actions.iter().position(|a| *a == Action::Properties),
            scripts.is_empty(),
        ) {
            actions.insert(at, Action::Group(Group::Scripts));
        }
        let apps = match row {
            Some(_) => Self::apps_for_selection(&selected),
            None => Vec::new(),
        };
        if !apps.is_empty()
            && let Some(entry) = actions.iter_mut().find(|a| **a == Action::OpenWith)
        {
            *entry = Action::Group(Group::OpenWith);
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
            actions.retain(|a| !matches!(a, Action::NewFolderWith | Action::Duplicate | Action::Pin));
            actions.insert(1, Action::OpenLocation);
        }
        if row.is_some() && image {
            actions.insert(1, Action::MountImage);
        }
        if row.is_some()
            && !self.tab().in_trash()
            && matches!(selected.as_slice(), [only] if crate::wallpaper::suits(only))
            && let Some(at) = actions
                .iter()
                .position(|a| matches!(a, Action::OpenWith | Action::Group(Group::OpenWith)))
        {
            actions.insert(at + 1, Action::SetWallpaper);
        }
        if self.tab().is_search() {
            actions.retain(|a| !NOT_IN_RESULTS.contains(a));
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
        let on_items = row.is_some() && !self.tab().in_trash();
        let [copying, marking] =
            [Group::Copying, Group::Marking].map(|group| if on_items { group.fold(&mut actions) } else { Vec::new() });
        self.menu = Some(MenuState {
            at: (x, y),
            actions,
            copying,
            marking,
            default_app,
            all_archives,
            templates,
            scripts,
            user_actions,
            apps,
            ..MenuState::default()
        });
    }

    /// The applications that declare the type every selected item shares; none for mixed types.
    fn apps_for_selection(selected: &[&mykrut_core::FileEntry]) -> Vec<crate::default_app::DesktopApp> {
        let mut mimes = selected.iter().map(|e| crate::default_app::mime_for(&e.path));
        let Some(Some(mime)) = mimes.next() else {
            return Vec::new();
        };
        if !mimes.all(|other| other.as_ref() == Some(&mime)) {
            return Vec::new();
        }
        crate::default_app::apps_for_mime(Some(&mime))
            .into_iter()
            .filter(|app| app.recommended)
            .take(MAX_APPS)
            .collect()
    }

    fn open_with_app(&mut self, app: &crate::default_app::DesktopApp) {
        let paths = self.tab().selected_paths();
        self.started(crate::default_app::launch(app, &paths));
    }

    fn run_script(&mut self, script: &std::path::Path) {
        let selected = self.tab().selected_paths();
        let name = mykrut_core::scripts::label(script);
        self.started_named(crate::spawn::run_script(script, &selected, &self.tab().current), &name);
    }

    /// A single selected folder, otherwise the folder being viewed.
    fn menu_target_dir(&self) -> std::path::PathBuf {
        let tab = self.tab();
        match tab.selected_entries().as_slice() {
            [only] if only.is_dir() => only.path.clone(),
            _ => tab.current.clone(),
        }
    }

    pub(crate) fn copy_paths_as_text(&mut self) -> Task<Msg> {
        self.menu = None;
        let mut paths = self.tab().selected_paths();
        if paths.is_empty() {
            paths.push(self.tab().current.clone());
        }
        let text: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
        Task::copy_to_clipboard(text.join("\n"))
    }

    pub(crate) fn run_action(&mut self, action: Action) -> Task<Msg> {
        match action {
            Action::Open => self.open_selected(),
            Action::OpenWith | Action::OtherApplication => self.apply(Msg::ShowOpenWith),
            Action::OpenScriptsFolder => match self.scripts_dir.clone() {
                Some(dir) => self.tab_mut().navigate(dir, true),
                None => Task::none(),
            },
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
            Action::Duplicate => self.apply(Msg::Duplicate),
            Action::Paste => self.apply(Msg::Paste),
            Action::PasteLinks => self.apply(Msg::PasteLinks),
            Action::PasteInto => match self.tab().selected_paths().as_slice() {
                [folder] => self.apply(Msg::PasteInto(folder.clone())),
                _ => Task::none(),
            },
            Action::NewFolder => self.apply(Msg::StartNewFolder),
            Action::NewFolderWith => self.apply(Msg::StartNewFolderWith),
            Action::NewFile => self.apply(Msg::StartNewFile),
            Action::Refresh => self.apply(Msg::Refresh),
            Action::SelectAll => self.apply(Msg::SelectAll),
            Action::SelectMatching => self.apply(Msg::StartSelectPattern),
            Action::InvertSelection => self.apply(Msg::InvertSelection),
            Action::Properties => self.apply(Msg::ShowProperties),
            Action::FolderProperties => {
                let current = self.tab().current.clone();
                self.show_properties_of(&current);
                Task::none()
            }
            Action::AddBookmark => self.apply(Msg::AddBookmark),
            Action::Star => self.apply(Msg::Star(!self.selection_starred())),
            Action::Pin => self.apply(Msg::Pin(!self.selection_pinned())),
            Action::Paint(color) => self.apply(Msg::PaintFolders(color)),
            Action::FolderPicture => self.apply(Msg::Pick(PickMsg::StartPicture(self.selected_folders()))),
            Action::NewTab => self.apply(Msg::OpenInNewTab),
            Action::NewWindow => self.apply(Msg::OpenInNewWindow),
            Action::Extract => self.apply(Msg::Extract),
            Action::ExtractTo => self.apply(Msg::Pick(PickMsg::StartExtract)),
            Action::Compress => self.apply(Msg::StartCompress),
            Action::BulkRename => self.apply(Msg::StartBulkRename),
            Action::OpenTerminal | Action::OpenInTerminal => {
                self.started(crate::spawn::open_terminal(&self.menu_target_dir()));
                Task::none()
            }
            Action::OpenAsRoot => {
                self.started(crate::spawn::open_as_root(&self.menu_target_dir()));
                Task::none()
            }
            Action::EmptyTrash => self.apply(Msg::EmptyTrash),
            Action::MountImage => self.apply(Msg::MountImage),
            Action::SetWallpaper => match self.tab().selected_entries().as_slice() {
                [only] if crate::wallpaper::suits(only) => {
                    let picture = only.path.clone();
                    Task::run(move || Msg::Finished(crate::wallpaper::set(&picture)))
                }
                _ => Task::none(),
            },
            Action::SortBy(key) => self.apply(Msg::SortBy(key)),
            Action::ToggleColumn(column) => self.apply(Msg::SetColumn(column, !self.column_shown(column))),
            Action::DefaultColumns => self.apply(Msg::Columns(crate::column_order::ColumnMsg::Reset)),
            Action::ForgetRecent => self.apply(Msg::Recent(RecentMsg::ForgetSelected)),
            Action::ClearRecent => self.apply(Msg::Recent(RecentMsg::AskClear)),
            Action::RemoveBookmark
            | Action::RenameBookmark
            | Action::MoveBookmarkUp
            | Action::MoveBookmarkDown
            | Action::NewFromTemplate(_)
            | Action::RunScript(_)
            | Action::RunUserAction(_)
            | Action::OpenWithApp(_)
            | Action::Drop(_)
            | Action::Server(_)
            | Action::Device(_)
            | Action::Group(_) => Task::none(),
            Action::Tab(command, index) => self.tab_command(command, usize::from(index)),
            Action::History(direction, steps) => self.history_picked(direction, steps),
        }
    }
}

#[cfg(test)]
impl MenuState {
    /// Where `action` stands, as `MenuInput::Pick` gives it: in the menu itself or in a submenu.
    pub fn path_to(&self, action: Action) -> Option<Vec<usize>> {
        self.actions.iter().enumerate().find_map(|(at, entry)| match entry {
            entry if *entry == action => Some(vec![at]),
            Action::Group(group) => {
                let inside = group.children(self).iter().position(|a| *a == action)?;
                Some(vec![at, inside])
            }
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Group, ItemContext, MenuState};
    use crate::listing::Sort;

    fn label(action: Action, default_app: Option<&str>, templates: Vec<std::path::PathBuf>) -> String {
        let ctx = ItemContext {
            keymap: &crate::keymap::Keymap::default(),
            can_paste: false,
            can_paste_links: false,
            single: true,
            all_archives: false,
            folders: 0,
            sort: Sort::default(),
            columns: [false; crate::columns::COUNT],
            starred: false,
            pinned: false,
            color: None,
        };
        let menu = MenuState {
            actions: vec![action],
            default_app: default_app.map(str::to_owned),
            templates,
            scripts: crate::script_menu::ScriptTree {
                scripts: vec!["/s/Resize images.sh".into()],
                folders: Vec::new(),
            },
            ..MenuState::default()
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
        assert_eq!(label(Action::NewFromTemplate(1), None, templates), "Notes");
        assert_eq!(label(Action::RunScript(0), None, Vec::new()), "Resize images");
        assert_eq!(label(Action::Group(Group::Scripts), None, Vec::new()), "Scripts");
    }
}
