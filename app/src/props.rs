use std::path::{Path, PathBuf};

use mykrut_core::{
    FileEntry,
    copy_progress::CancelFlag,
    deep_count,
    disk_space::{self, DiskSpace},
    media_meta::probe,
    uid_map::{format_group, format_user},
};
use zelazo::app::{Inbox, Task};

use crate::{
    chmod_edit::ChmodEdit,
    format_util::{human_mtime, kind_detail, size_with_bytes},
    i18n::tr,
    model::{FileManager, Msg},
    props_tabs::{Apps, Checksum, FileFacts, PropsPage},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    /// Folders that could not be listed and entries whose facts could not be read, left out of the totals.
    pub unreadable: u64,
}

pub struct Properties {
    pub title: String,
    pub rows: Vec<(String, String)>,
    pub media_title: String,
    pub media_rows: Vec<(String, String)>,
    pub counts: Option<Counts>,
    pub counting: bool,
    /// The permission bits being edited; several items are edited at once, symbolic links among them left out.
    pub chmod: Option<ChmodEdit>,
    /// For a single folder: whether Apply also changes everything inside it (`chmod_tree`).
    pub enclosed: Option<bool>,
    /// Owner and permission text rows of a single item, shown above the permission checkboxes.
    pub owner_rows: Vec<(String, String)>,
    pub page: PropsPage,
    pub file: Option<FileFacts>,
    pub apps: Option<Apps>,
    pub checksum: Checksum,
    /// The one item shown: its folder is the Location line, after the Type line, with a button that opens it.
    pub location: Option<PathBuf>,
    /// The one item shown, for the picture, name and kind at the top of the General tab.
    pub entry: Option<FileEntry>,
    /// The file system of a single folder, shown as its free space.
    pub disk: Option<DiskSpace>,
    cancel: CancelFlag,
}

impl Drop for Properties {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.checksum.cancel.cancel();
    }
}

fn rwx(mode: u32) -> String {
    let bit = |mask: u32, c: char| if mode & mask != 0 { c } else { '-' };
    [
        bit(0o400, 'r'),
        bit(0o200, 'w'),
        bit(0o100, 'x'),
        bit(0o040, 'r'),
        bit(0o020, 'w'),
        bit(0o010, 'x'),
        bit(0o004, 'r'),
        bit(0o002, 'w'),
        bit(0o001, 'x'),
    ]
    .iter()
    .collect()
}

fn owner(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path).ok()?;
    Some(format!("{}:{}", format_user(m.uid()), format_group(m.gid())))
}

/// The root folder has no name of its own.
pub fn shown_name(entry: &FileEntry) -> &str {
    if entry.name().is_empty() { "/" } else { entry.name() }
}

fn time_rows(path: &Path) -> Vec<(String, String)> {
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if let Ok(accessed) = m.accessed() {
        rows.push((tr("Accessed").to_owned(), human_mtime(accessed)));
    }
    if let Ok(created) = m.created() {
        rows.push((tr("Created").to_owned(), human_mtime(created)));
    }
    rows
}

impl Properties {
    pub fn for_entries(entries: &[&FileEntry], inbox: &Inbox<Msg>) -> Self {
        let cancel = CancelFlag::new();
        let mut rows = Vec::new();
        let mut owner_rows = Vec::new();
        let (title, media_title, media_rows);
        if let [entry] = entries {
            title = shown_name(entry).to_owned();
            rows.push((tr("Type").to_owned(), kind_detail(entry.mime, entry.is_dir())));
            if !entry.is_dir() {
                rows.push((tr("Size").to_owned(), size_with_bytes(entry.size)));
            }
            rows.push((tr("Modified").to_owned(), human_mtime(entry.mtime)));
            rows.extend(time_rows(&entry.path));
            if let Some(owner) = owner(&entry.path) {
                owner_rows.push((tr("Owner").to_owned(), owner));
            }
            owner_rows.push((
                tr("Permissions").to_owned(),
                format!(
                    "{} ({:03o})",
                    rwx(entry.permissions.mode),
                    entry.permissions.mode & 0o777
                ),
            ));
            let media = if entry.is_dir() {
                None
            } else {
                Some(probe(&entry.path, entry.mime))
            };
            (media_title, media_rows) = media.map_or_else(
                || (String::new(), Vec::new()),
                |m| {
                    let rows = m
                        .rows
                        .into_iter()
                        .map(|(key, value)| (crate::i18n::tr_owned(&key), value))
                        .collect();
                    (tr(m.kind.label()).to_owned(), rows)
                },
            );
        } else {
            title = crate::i18n::trn(entries.len() as u64, "{n} item", "{n} items", &[]);
            let files = entries.iter().filter(|e| !e.is_dir()).count();
            let folders = crate::i18n::trn((entries.len() - files) as u64, "{n} folder", "{n} folders", &[]);
            let files = crate::i18n::trn(files as u64, "{n} file", "{n} files", &[]);
            rows.push((tr("Contents").to_owned(), format!("{folders}, {files}")));
            media_title = String::new();
            media_rows = Vec::new();
        }
        let dirs: Vec<PathBuf> = entries.iter().filter(|e| e.is_dir()).map(|e| e.path.clone()).collect();
        let loose: u64 = entries.iter().filter(|e| !e.is_dir()).map(|e| e.size).sum();
        let loose_files = entries.iter().filter(|e| !e.is_dir()).count() as u64;
        let counting = !dirs.is_empty() || entries.len() > 1;
        if counting {
            spawn_count(
                dirs,
                Counts {
                    files: loose_files,
                    folders: 0,
                    bytes: loose,
                    unreadable: 0,
                },
                cancel.clone(),
                inbox.clone(),
            );
        }
        let chmod = ChmodEdit::new(match entries {
            [entry] => vec![(entry.path.clone(), entry.permissions.mode)],
            _ => entries
                .iter()
                .filter(|e| !e.is_symlink)
                .map(|e| (e.path.clone(), e.permissions.mode))
                .collect(),
        });
        let enclosed = match entries {
            [entry] if entry.is_dir() && !entry.is_symlink => Some(false),
            _ => None,
        };
        let file = match entries {
            [entry] if !entry.is_dir() && entry.path.is_file() => Some(FileFacts {
                path: entry.path.clone(),
                mime: crate::default_app::mime_for(&entry.path),
                size: entry.size,
            }),
            _ => None,
        };
        Self {
            title,
            rows,
            media_title,
            media_rows,
            counts: None,
            counting,
            chmod,
            enclosed,
            owner_rows,
            page: PropsPage::General,
            file,
            apps: None,
            checksum: Checksum::default(),
            location: match entries {
                [entry] => Some(entry.path.clone()),
                _ => None,
            },
            entry: match entries {
                [entry] => Some((*entry).clone()),
                _ => None,
            },
            disk: match entries {
                [entry] if entry.is_dir() => disk_space::query(&entry.path),
                _ => None,
            },
            cancel,
        }
    }
}

fn spawn_count(dirs: Vec<PathBuf>, base: Counts, cancel: CancelFlag, inbox: Inbox<Msg>) {
    std::thread::spawn(move || {
        let mut total = base;
        for dir in &dirs {
            let before = total;
            let live_inbox = inbox.clone();
            let stats = deep_count(dir, &cancel, move |s| {
                live_inbox.send(Msg::PropsCount(
                    Counts {
                        files: before.files + s.files,
                        folders: before.folders + s.folders,
                        bytes: before.bytes + s.bytes,
                        unreadable: before.unreadable + s.unreadable,
                    },
                    false,
                ));
            });
            total.files += stats.files;
            total.folders += stats.folders + 1;
            total.bytes += stats.bytes;
            total.unreadable += stats.unreadable;
        }
        inbox.send(Msg::PropsCount(total, true));
    });
}

impl FileManager {
    pub(crate) fn show_properties(&mut self) {
        let tab = self.tab();
        let entries = tab.selected_entries();
        if entries.is_empty() {
            if tab.search.is_none() && !tab.in_trash() {
                let current = tab.current.clone();
                self.show_properties_of(&current);
            }
            return;
        }
        let props = Properties::for_entries(&entries, &self.inbox);
        self.menu = None;
        self.properties = Some(props);
    }

    /// The row of the single item Properties shows when the files pane lists it (renamable from there).
    pub(crate) fn props_row(&self) -> Option<usize> {
        let path = &self.properties.as_ref()?.entry.as_ref()?.path;
        let tab = self.tab();
        if tab.in_trash() {
            return None;
        }
        tab.entries().position(|e| &e.path == path)
    }

    /// The properties of a folder that is not listed in the files pane (a row of the sidebar tree).
    pub(crate) fn show_properties_of(&mut self, path: &std::path::Path) {
        match mykrut_core::LocalFs::entry_for(path) {
            Ok(entry) => {
                self.menu = None;
                self.properties = Some(Properties::for_entries(&[&entry], &self.inbox));
            }
            Err(e) => self.status_note = Some(crate::errors::at(path, &crate::errors::listing(&e).text)),
        }
    }

    pub(crate) fn apply_props(&mut self, msg: &Msg) -> Task<Msg> {
        match msg {
            Msg::ShowProperties => self.show_properties(),
            Msg::CloseProperties => self.properties = None,
            Msg::PropsOpenLocation => {
                let Some(path) = self.properties.take().and_then(|p| p.location.clone()) else {
                    return Task::none();
                };
                let Some(folder) = path.parent().map(std::path::Path::to_path_buf) else {
                    return Task::none();
                };
                let task = self.tab_mut().navigate(folder, true);
                self.tab_mut().locate = vec![path];
                return task;
            }
            Msg::PropsRename => {
                let Some(row) = self.props_row() else {
                    return Task::none();
                };
                self.properties = None;
                self.tab_mut().select_row(row, zelazo::app::Modifiers::NONE);
                return self.apply(Msg::StartRename);
            }
            Msg::PropsPicture => {
                if let Some(entry) = self.properties.take().and_then(|p| p.entry.clone()) {
                    return self.apply(Msg::Pick(crate::folder_pick::PickMsg::StartPicture(vec![entry.path])));
                }
            }
            Msg::PropsMode(bit, on) => {
                if let Some(edit) = self.properties.as_mut().and_then(|p| p.chmod.as_mut()) {
                    edit.set(*bit, *on);
                }
            }
            Msg::PropsApplyMode => {
                let Some(props) = self.properties.take() else {
                    return Task::none();
                };
                let Some(edit) = &props.chmod else {
                    return Task::none();
                };
                let plan = edit.plan();
                return match (plan.as_slice(), props.enclosed) {
                    ([(path, mode)], Some(true)) => {
                        let (path, mode) = (path.clone(), *mode);
                        Task::run(move || Msg::Finished(crate::chmod_tree::apply(&path, mode).message()))
                    }
                    ([(path, mode)], _) => {
                        let (path, mode) = (path.clone(), *mode);
                        Task::run(move || match mykrut_core::set_permissions(&path, mode) {
                            Ok(()) => Msg::Finished(Ok(crate::i18n::trf(
                                "Permissions set to {mode}",
                                &[("mode", &format!("{:03o}", mode & 0o777))],
                            ))),
                            Err(e) => Msg::Finished(Err(crate::errors::at(&path, &crate::errors::file_op(&e)))),
                        })
                    }
                    _ => Task::run(move || Msg::Finished(crate::chmod_edit::apply(&plan).message())),
                };
            }
            Msg::Props(tab) => return self.apply_props_tab(tab.clone()),
            Msg::PropsCount(counts, done) => {
                if let Some(p) = &mut self.properties {
                    p.counts = Some(*counts);
                    p.counting = !*done;
                }
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::shown_name;

    #[test]
    fn the_root_folder_has_a_name_to_show() {
        let entry = mykrut_core::LocalFs::entry_for(Path::new("/")).unwrap();
        assert_eq!(shown_name(&entry), "/");
        let entry = mykrut_core::LocalFs::entry_for(Path::new("/usr")).unwrap();
        assert_eq!(shown_name(&entry), "usr");
    }
}
