//! Folders expanded in place in the list view, like Nemo and Nautilus' "Expandable folders": the children of an
//! expanded folder are listed into the tab's `all` and shown indented under it.
//!
//! Nothing records the depth of an entry: it is how far its path lies below the tab's folder, and the order is the
//! flat sorted order regrouped under each expanded parent, so sorting and folders-first apply on every level.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use mykrut_core::{FileEntry, LocalFs};
use zelazo::app::Task;

use crate::{
    errors::ListingFailure,
    listing::Shown,
    model::{FileManager, Msg},
    tab::Tab,
};

/// `order` (sorted, of the whole `all`) with the children of the `expanded` folders right under their parent and the
/// entries of folders that are not expanded (or under such a folder) left out.
pub(crate) fn nest(order: &[u32], all: &[FileEntry], root: &Path, expanded: &[PathBuf]) -> Vec<u32> {
    let mut children: HashMap<&Path, Vec<u32>> = HashMap::new();
    for &i in order {
        if let Some(parent) = all.get(i as usize).and_then(|e| e.path.parent()) {
            children.entry(parent).or_default().push(i);
        }
    }
    let mut nested = Vec::with_capacity(order.len());
    let mut stack: Vec<u32> = children
        .get(root)
        .map_or_else(Vec::new, |c| c.iter().rev().copied().collect());
    while let Some(i) = stack.pop() {
        nested.push(i);
        let Some(entry) = all.get(i as usize) else {
            continue;
        };
        if expanded.contains(&entry.path)
            && let Some(inside) = children.get(entry.path.as_path())
        {
            stack.extend(inside.iter().rev().copied());
        }
    }
    nested
}

/// How many folders deep `path` lies below `root`: 0 for an entry of the folder itself.
pub(crate) fn depth(root: &Path, path: &Path) -> usize {
    path.strip_prefix(root)
        .map_or(0, |inside| inside.components().count().saturating_sub(1))
}

impl Tab {
    pub fn is_expanded(&self, path: &Path) -> bool {
        self.expanded.iter().any(|p| p == path)
    }

    /// Folders can be expanded here: a plain folder listing, not search results, a collection or the trash.
    pub fn can_expand(&self) -> bool {
        self.search.is_none() && !self.in_trash()
    }

    /// [`Tab::rebuild`] that keeps the cursor and the anchor on their entries.
    pub fn rebuild_keeping_cursor(&mut self, shown: &Shown) {
        let path_at = |row: Option<usize>, tab: &Self| row.and_then(|r| tab.entry(r)).map(|e| e.path.clone());
        let (cursor, anchor) = (path_at(self.cursor, self), path_at(self.anchor, self));
        self.rebuild(shown);
        let row_of = |path: Option<PathBuf>, tab: &Self| path.and_then(|p| tab.entries().position(|e| e.path == p));
        (self.cursor, self.anchor) = (row_of(cursor, self), row_of(anchor, self));
    }

    /// Folds `folder` and every folder expanded inside it; their entries leave the listing.
    pub fn collapse(&mut self, folder: &Path, shown: &Shown) {
        self.expanded.retain(|p| !p.starts_with(folder));
        self.all
            .retain(|e| e.path.parent().is_none_or(|parent| !parent.starts_with(folder)));
        self.rebuild_keeping_cursor(shown);
    }

    pub fn fold_all(&mut self, shown: &Shown) {
        if self.expanded.is_empty() {
            return;
        }
        self.expanded.clear();
        let Self { all, current, .. } = self;
        all.retain(|e| e.path.parent() == Some(current));
        self.rebuild_keeping_cursor(shown);
    }

    /// What is listed of the expanded folders, to be kept while the folder itself is listed again.
    pub fn take_children(&mut self) -> Vec<FileEntry> {
        if self.expanded.is_empty() {
            return Vec::new();
        }
        let current = self.current.as_path();
        self.all.extract_if(.., |e| e.path.parent() != Some(current)).collect()
    }

    /// The listing of the expanded `folder` arrived: it replaces what was listed of it before.
    fn sub_listed(&mut self, folder: &Path, entries: Vec<FileEntry>, shown: &Shown) {
        if !self.is_expanded(folder) {
            return;
        }
        self.all.retain(|e| e.path.parent() != Some(folder));
        self.all.extend(entries);
        self.rebuild_keeping_cursor(shown);
    }
}

/// The listing of `folder`, expanded in tab `tab` while its listing `token` is current.
pub(crate) fn list_task(tab: u64, token: u64, folder: PathBuf) -> Task<Msg> {
    crate::apart::run(folder, move |folder| {
        let result = crate::mock_chaos::gate("listing")
            .map_err(ListingFailure::from)
            .and_then(|()| {
                let mut listed = LocalFs::list_sync(folder).map_err(|e| crate::errors::listing(&e))?;
                crate::hidden_list::HiddenNames::read(folder).mark(&mut listed);
                Ok(listed)
            });
        Msg::SubListed {
            tab,
            token,
            folder: folder.to_path_buf(),
            result,
        }
    })
}

impl FileManager {
    pub(crate) fn apply_expand(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::ToggleExpand { tab, row } => return self.toggle_expand(tab, row),
            Msg::SubListed {
                tab,
                token,
                folder,
                result,
            } => {
                let shown = self.shown();
                let Some(target) = self.tabs.iter_mut().find(|t| t.id == tab && t.listing_token == token) else {
                    return Task::none();
                };
                match result {
                    Ok(entries) => target.sub_listed(&folder, entries, &shown),
                    Err(e) => {
                        target.collapse(&folder, &shown);
                        if e.gone_from.is_none() {
                            self.status_note = Some(e.text);
                        }
                    }
                }
                return self.pump_thumbnails();
            }
            _ => {}
        }
        Task::none()
    }

    /// Expands the folder at `row` of tab `ti`, or folds it when it is expanded.
    pub(crate) fn toggle_expand(&mut self, ti: usize, row: usize) -> Task<Msg> {
        let shown = self.shown();
        let Some(tab) = self.tabs.get_mut(ti).filter(|t| t.can_expand()) else {
            return Task::none();
        };
        let Some(folder) = tab.entry(row).filter(|e| e.is_dir()).map(|e| e.path.clone()) else {
            return Task::none();
        };
        if tab.is_expanded(&folder) {
            tab.collapse(&folder, &shown);
            self.sync_watch();
            return Task::none();
        }
        tab.expanded.push(folder.clone());
        let task = list_task(tab.id, tab.listing_token, folder);
        self.sync_watch();
        task
    }

    /// The folders expanded in tab `ti` listed again after its own listing was replaced.
    pub(crate) fn relist_expanded(&self, ti: usize) -> Task<Msg> {
        let Some(tab) = self.tabs.get(ti) else {
            return Task::none();
        };
        Task::batch(
            tab.expanded
                .iter()
                .map(|folder| list_task(tab.id, tab.listing_token, folder.clone())),
        )
    }

    /// Right and Left in the list: expand the folder under the cursor, fold it, or step out to its parent.
    pub(crate) fn expand_by_key(&mut self, open: bool) -> Task<Msg> {
        let tab = self.tab();
        let Some(row) = tab.cursor else {
            return Task::none();
        };
        let Some(entry) = tab.entry(row) else {
            return Task::none();
        };
        let expanded = tab.is_expanded(&entry.path);
        match (open, entry.is_dir(), expanded) {
            (true, true, false) | (false, true, true) => self.toggle_expand(self.active, row),
            (false, _, _) => {
                let parent = entry.path.parent().map(Path::to_path_buf);
                let tab = self.tab_mut();
                if let Some(up) = parent.and_then(|p| tab.entries().position(|e| e.path == p)) {
                    tab.select_row_keyboard(up, false);
                }
                Task::none()
            }
            (true, _, _) => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use mykrut_core::{FileType, Permissions};

    use super::*;

    fn entry(path: &str, dir: bool) -> FileEntry {
        FileEntry {
            path: PathBuf::from(path),
            display_name: Path::new(path)
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            file_type: if dir { FileType::Directory } else { FileType::Regular },
            mime: None,
            size: 0,
            mtime: SystemTime::UNIX_EPOCH,
            created: None,
            accessed: SystemTime::UNIX_EPOCH,
            permissions: Permissions::default(),
            is_hidden: false,
            is_symlink: false,
        }
    }

    #[test]
    fn children_follow_their_expanded_parent_and_others_are_left_out() {
        let all = vec![
            entry("/r/a", true),
            entry("/r/b", true),
            entry("/r/z.txt", false),
            entry("/r/a/inner", true),
            entry("/r/a/x.txt", false),
            entry("/r/a/inner/deep.txt", false),
            entry("/r/b/y.txt", false),
        ];
        let order: Vec<u32> = (0..all.len() as u32).collect();
        let names = |order: Vec<u32>| -> Vec<String> {
            order
                .iter()
                .map(|&i| all[i as usize].path.display().to_string())
                .collect()
        };
        let expanded = [PathBuf::from("/r/a")];
        assert_eq!(
            names(nest(&order, &all, Path::new("/r"), &expanded)),
            ["/r/a", "/r/a/inner", "/r/a/x.txt", "/r/b", "/r/z.txt"]
        );
        let expanded = [
            PathBuf::from("/r/a"),
            PathBuf::from("/r/a/inner"),
            PathBuf::from("/r/b"),
        ];
        assert_eq!(nest(&order, &all, Path::new("/r"), &expanded).len(), all.len());
        assert_eq!(depth(Path::new("/r"), Path::new("/r/a/inner/deep.txt")), 2);
        assert_eq!(depth(Path::new("/r"), Path::new("/r/a")), 0);
    }
}
