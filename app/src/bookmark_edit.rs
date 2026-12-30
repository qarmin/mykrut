//! The menu of a bookmark in the sidebar: rename its label, move it up or down, remove it (Nemo's bookmark editor and
//! cosmic-files' rename offer the same).

use std::path::{Path, PathBuf};

use zelazo::app::Task;

use crate::{
    menu::Action,
    model::{Dialog, FileManager, Msg},
    side_tree_menu::insert_before,
};

impl FileManager {
    pub(crate) fn bookmark_actions(&self, path: &Path) -> Vec<Action> {
        let key = path.display().to_string();
        let entries = &self.bookmarks.entries;
        let at = entries.iter().position(|e| e.path == key);
        let mut own = vec![Action::RenameBookmark];
        if at.is_some_and(|i| i > 0) {
            own.push(Action::MoveBookmarkUp);
        }
        if at.is_some_and(|i| i + 1 < entries.len()) {
            own.push(Action::MoveBookmarkDown);
        }
        own.push(Action::RemoveBookmark);
        let mut actions = self.folder_actions(path);
        insert_before(&mut actions, Action::Properties, &own);
        actions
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
                return self.start_name_dialog(Dialog::RenameBookmark(path), name, true);
            }
            Action::MoveBookmarkUp | Action::MoveBookmarkDown
                if self.bookmarks.move_by_one(&key, action == Action::MoveBookmarkUp) =>
            {
                self.save_bookmarks();
            }
            Action::MoveBookmarkUp | Action::MoveBookmarkDown => {}
            _ => return self.folder_action(action, path),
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
