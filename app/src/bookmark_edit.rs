//! The menu of a bookmark in the sidebar: rename its label, move it up or down, remove it (Nemo's bookmark editor and
//! cosmic-files' rename offer the same).

use std::path::{Path, PathBuf};

use zelazo::app::Task;

use crate::{
    menu::Action,
    model::{Dialog, FileManager, MenuState, Msg},
};

impl FileManager {
    pub(crate) fn bookmark_menu(&mut self, x: f32, y: f32, path: PathBuf) {
        let key = path.display().to_string();
        let entries = &self.bookmarks.entries;
        let at = entries.iter().position(|e| e.path == key);
        let mut actions = vec![Action::RenameBookmark];
        if at.is_some_and(|i| i > 0) {
            actions.push(Action::MoveBookmarkUp);
        }
        if at.is_some_and(|i| i + 1 < entries.len()) {
            actions.push(Action::MoveBookmarkDown);
        }
        actions.push(Action::RemoveBookmark);
        self.menu = Some(MenuState {
            at: (x, y),
            actions,
            default_app: None,
            bookmark: Some(path),
            folder: None,
            all_archives: false,
            templates: Vec::new(),
            user_actions: Vec::new(),
            scripts: Vec::new(),
            apps: Vec::new(),
            open: Vec::new(),
        });
    }

    pub(crate) fn bookmark_action(&mut self, action: Action, path: PathBuf) -> Task<Msg> {
        let key = path.display().to_string();
        match action {
            Action::RemoveBookmark => return self.apply(Msg::RemoveBookmark(path)),
            Action::RenameBookmark => {
                let name = self
                    .bookmarks
                    .entries
                    .iter()
                    .find(|e| e.path == key)
                    .map_or_else(String::new, |e| e.name.clone());
                self.start_dialog(Dialog::RenameBookmark(path), name);
            }
            Action::MoveBookmarkUp | Action::MoveBookmarkDown
                if self.bookmarks.move_by_one(&key, action == Action::MoveBookmarkUp) =>
            {
                self.save_bookmarks();
            }
            _ => {}
        }
        Task::none()
    }

    pub(crate) fn rename_bookmark(&mut self, path: &Path) -> Task<Msg> {
        let name = self.dialog_text.trim().to_owned();
        if name.is_empty() {
            self.dialog = Some(Dialog::RenameBookmark(path.to_path_buf()));
            return Task::none();
        }
        self.bookmarks.upsert(&name, path);
        self.save_bookmarks();
        Task::none()
    }
}
