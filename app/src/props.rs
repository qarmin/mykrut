use std::path::PathBuf;

use mykrut_core::{
    FileEntry,
    copy_progress::CancelFlag,
    deep_count,
    media_meta::probe,
    uid_map::{format_group, format_user},
};
use zelazo::{
    app::{Element, Inbox, Space, Task, ViewCx},
    widgets::{button, checkbox, column, dialog_with_width, label, muted, row},
};

use crate::{
    format_util::{human_mtime, human_size, kind_text},
    model::{FileManager, Msg},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
}

pub struct Properties {
    pub title: String,
    pub rows: Vec<(String, String)>,
    pub media_title: String,
    pub media_rows: Vec<(String, String)>,
    pub counts: Option<Counts>,
    pub counting: bool,
    /// Path and permission bits being edited; only for a single selected item.
    pub chmod: Option<(PathBuf, u32)>,
    cancel: CancelFlag,
}

impl Drop for Properties {
    fn drop(&mut self) {
        self.cancel.cancel();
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

fn owner_rows(path: &std::path::Path) -> Vec<(String, String)> {
    use std::os::unix::fs::MetadataExt;
    match std::fs::symlink_metadata(path) {
        Ok(m) => {
            let mut rows = vec![(
                "Owner".to_owned(),
                format!("{}:{}", format_user(m.uid()), format_group(m.gid())),
            )];
            if let Ok(accessed) = m.accessed() {
                rows.push(("Accessed".to_owned(), human_mtime(accessed)));
            }
            if let Ok(created) = m.created() {
                rows.push(("Created".to_owned(), human_mtime(created)));
            }
            rows
        }
        Err(_) => Vec::new(),
    }
}

impl Properties {
    pub fn for_entries(entries: &[&FileEntry], inbox: &Inbox<Msg>) -> Self {
        let cancel = CancelFlag::new();
        let mut rows = Vec::new();
        let (title, media_title, media_rows);
        if let [entry] = entries {
            title = entry.name().to_owned();
            rows.push(("Type".to_owned(), kind_text(entry.mime.as_deref(), entry.is_dir())));
            let parent = entry
                .path
                .parent()
                .map_or_else(String::new, |p| p.display().to_string());
            rows.push(("Location".to_owned(), parent));
            if !entry.is_dir() {
                rows.push((
                    "Size".to_owned(),
                    format!("{} ({} bytes)", human_size(entry.size), entry.size),
                ));
            }
            rows.push(("Modified".to_owned(), human_mtime(entry.mtime)));
            rows.push((
                "Permissions".to_owned(),
                format!(
                    "{} ({:03o})",
                    rwx(entry.permissions.mode),
                    entry.permissions.mode & 0o777
                ),
            ));
            rows.extend(owner_rows(&entry.path));
            let media = if entry.is_dir() {
                None
            } else {
                Some(probe(&entry.path, entry.mime.as_deref()))
            };
            (media_title, media_rows) =
                media.map_or_else(|| (String::new(), Vec::new()), |m| (m.kind.label().to_owned(), m.rows));
        } else {
            title = format!("{} items", entries.len());
            let files = entries.iter().filter(|e| !e.is_dir()).count();
            rows.push((
                "Contents".to_owned(),
                format!("{} folders, {files} files", entries.len() - files),
            ));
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
                },
                cancel.clone(),
                inbox.clone(),
            );
        }
        let chmod = match entries {
            [entry] => Some((entry.path.clone(), entry.permissions.mode & 0o777)),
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
                    },
                    false,
                ));
            });
            total.files += stats.files;
            total.folders += stats.folders + 1;
            total.bytes += stats.bytes;
        }
        inbox.send(Msg::PropsCount(total, true));
    });
}

impl FileManager {
    pub(crate) fn show_properties(&mut self) {
        let tab = self.tab();
        let entries = tab.selected_entries();
        if entries.is_empty() {
            return;
        }
        let props = Properties::for_entries(&entries, &self.inbox);
        self.menu = None;
        self.properties = Some(props);
    }

    pub(crate) fn apply_props(&mut self, msg: &Msg) -> Task<Msg> {
        match msg {
            Msg::ShowProperties => self.show_properties(),
            Msg::CloseProperties => self.properties = None,
            Msg::PropsMode(bit, on) => {
                if let Some((_, mode)) = self.properties.as_mut().and_then(|p| p.chmod.as_mut()) {
                    *mode = if *on { *mode | bit } else { *mode & !bit };
                }
            }
            Msg::PropsApplyMode => {
                let Some((path, mode)) = self.properties.take().and_then(|p| p.chmod.clone()) else {
                    return Task::none();
                };
                return Task::run(move || match mykrut_core::set_permissions(&path, mode) {
                    Ok(()) => Msg::Finished(Ok(format!("Permissions set to {mode:03o}"))),
                    Err(e) => Msg::Finished(Err(format!("{}: {e}", path.display()))),
                });
            }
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

    fn permission_grid(cx: &ViewCx, mode: u32) -> Element<Msg> {
        let rows: Vec<Element<Msg>> = [("Owner", 0o100), ("Group", 0o010), ("Others", 0o001)]
            .into_iter()
            .enumerate()
            .map(|(i, (who, base))| {
                let boxes = [("Read", 4), ("Write", 2), ("Execute", 1)]
                    .into_iter()
                    .map(|(what, weight)| {
                        let bit = base * weight;
                        checkbox(cx, &format!("perm-{i}-{weight}"), what, mode & bit != 0)
                            .on_toggle(move |on| Msg::PropsMode(bit, on))
                    });
                let mut cells = vec![muted(&format!("perm-{i}-who"), who)];
                cells.extend(boxes);
                row(cx, &format!("perm-{i}"), Space::Md, cells)
            })
            .collect();
        column(cx, "perm-grid", Space::Xs, rows)
    }

    pub(crate) fn properties_dialog(cx: &ViewCx, props: &Properties) -> Element<Msg> {
        let line = |key: String, name: &str, value: &str| {
            row(
                cx,
                &key,
                Space::Md,
                [
                    muted(&format!("{key}-name"), name.to_owned()),
                    label(&format!("{key}-value"), value.to_owned()),
                ],
            )
        };
        let mut body: Vec<Element<Msg>> = props
            .rows
            .iter()
            .enumerate()
            .map(|(i, (n, v))| line(format!("prop-{i}"), n, v))
            .collect();
        if let Some(c) = props.counts {
            let suffix = if props.counting { " (counting...)" } else { "" };
            body.push(line(
                "prop-total".to_owned(),
                "Total size",
                &format!(
                    "{} in {} files, {} folders{suffix}",
                    human_size(c.bytes),
                    c.files,
                    c.folders
                ),
            ));
        } else if props.counting {
            body.push(line("prop-total".to_owned(), "Total size", "counting..."));
        }
        if !props.media_rows.is_empty() {
            body.push(muted("prop-media-title", props.media_title.clone()));
            body.extend(
                props
                    .media_rows
                    .iter()
                    .enumerate()
                    .map(|(i, (n, v))| line(format!("media-{i}"), n, v)),
            );
        }
        if let Some((_, mode)) = &props.chmod {
            body.push(Self::permission_grid(cx, *mode));
        }
        let mut buttons = vec![
            button(cx, "props-close", "Close")
                .primary()
                .on_press(Msg::CloseProperties),
        ];
        if props.chmod.is_some() {
            buttons.push(
                button(cx, "props-chmod", "Apply permissions")
                    .secondary()
                    .on_press(Msg::PropsApplyMode),
            );
        }
        body.push(row(cx, "props-buttons", Space::Sm, buttons));
        crate::dialogs::dismissable(
            dialog_with_width(cx, "properties", &props.title, 460.0, body),
            Msg::CloseProperties,
        )
    }
}
