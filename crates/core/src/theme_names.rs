//! Names a system icon theme knows a file by, most specific first, after the freedesktop Icon Naming
//! Specification and shared-mime-info's `icons` and `generic-icons` tables.

use std::{collections::HashMap, path::PathBuf};

use crate::{
    icon_map::icon_for_xdg_user_dir,
    types::{FileEntry, FileType},
};

const FOLDER: &str = "folder";
const UNKNOWN: &str = "application-x-generic";
const SYMLINK_EMBLEM: &str = "emblem-symbolic-link";
const MIME_ICONS_FILE: &str = "mime/icons";
const MIME_GENERIC_ICONS_FILE: &str = "mime/generic-icons";

/// shared-mime-info's per-type icon names: `icons` names a specific icon, `generic-icons` the generic one.
#[derive(Debug, Default)]
pub struct MimeIcons {
    specific: HashMap<String, String>,
    generic: HashMap<String, String>,
}

impl MimeIcons {
    /// Reads both tables from every data directory; the first directory that names a type wins.
    pub fn load(data_dirs: &[PathBuf]) -> Self {
        let mut icons = Self::default();
        for dir in data_dirs {
            merge_table(&mut icons.specific, &dir.join(MIME_ICONS_FILE));
            merge_table(&mut icons.generic, &dir.join(MIME_GENERIC_ICONS_FILE));
        }
        icons
    }

    pub fn system() -> Self {
        Self::load(&crate::icon_theme::data_dirs())
    }

    /// `image/png` -> `image-png` (or the table's own name), the generic icon of the table, then
    /// `image-x-generic`, then the icon of an unknown file.
    pub fn names_for_mime(&self, mime: &str) -> Vec<String> {
        let mut names = Vec::new();
        let mut push = |name: String| {
            if !names.contains(&name) {
                names.push(name);
            }
        };
        if let Some(specific) = self.specific.get(mime) {
            push(specific.clone());
        }
        push(mime.replace('/', "-"));
        if let Some(generic) = self.generic.get(mime) {
            push(generic.clone());
        }
        if let Some((major, _)) = mime.split_once('/') {
            push(format!("{major}-x-generic"));
        }
        push(UNKNOWN.to_owned());
        names
    }

    /// Theme names of a file entry: a special folder's own icon before `folder`, a file by its MIME type.
    pub fn names_for_entry(&self, entry: &FileEntry) -> Vec<String> {
        if entry.file_type == FileType::Directory {
            let mut names = Vec::new();
            if let Some(special) = icon_for_xdg_user_dir(&entry.path) {
                names.extend(names_for_logical(special).iter().map(|s| (*s).to_owned()));
            }
            if names.last().map(String::as_str) != Some(FOLDER) {
                names.push(FOLDER.to_owned());
            }
            return names;
        }
        match entry.mime {
            Some(mime) => self.names_for_mime(mime),
            None => vec![UNKNOWN.to_owned()],
        }
    }
}

fn merge_table(into: &mut HashMap<String, String>, path: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    for (mime, icon) in text.lines().filter_map(|l| l.split_once(':')) {
        into.entry(mime.trim().to_owned())
            .or_insert_with(|| icon.trim().to_owned());
    }
}

/// Theme names for one of the bundled icons ([`crate::icon_map`]), so a sidebar entry or a toolbar slot that names
/// a bundled icon finds its counterpart in the theme.
pub fn names_for_logical(logical: &str) -> &'static [&'static str] {
    const TABLE: &[(&str, &[&str])] = &[
        ("folder", &["folder"]),
        ("folder-open", &["folder-open", "folder"]),
        ("folder-home", &["user-home", "folder-home", "folder"]),
        ("folder-desktop", &["user-desktop", "folder-desktop", "folder"]),
        ("folder-documents", &["folder-documents", "folder"]),
        ("folder-downloads", &["folder-download", "folder-downloads", "folder"]),
        ("folder-pictures", &["folder-pictures", "folder"]),
        ("folder-music", &["folder-music", "folder"]),
        ("folder-videos", &["folder-videos", "folder"]),
        ("folder-templates", &["folder-templates", "folder"]),
        ("folder-public", &["folder-publicshare", "folder-public", "folder"]),
        ("image", &["image-x-generic"]),
        ("video", &["video-x-generic"]),
        ("audio", &["audio-x-generic"]),
        ("pdf", &["application-pdf", "x-office-document"]),
        ("text", &["text-x-generic"]),
        ("code", &["text-x-script", "text-x-generic"]),
        ("config", &["text-x-generic"]),
        ("document", &["x-office-document"]),
        ("spreadsheet", &["x-office-spreadsheet"]),
        ("presentation", &["x-office-presentation"]),
        ("archive", &["package-x-generic", "application-x-archive"]),
        ("executable", &["application-x-executable"]),
        ("file-generic", &[UNKNOWN, "text-x-generic"]),
        ("symlink-emblem", &[SYMLINK_EMBLEM]),
        ("trash", &["user-trash"]),
        ("trash-full", &["user-trash-full", "user-trash"]),
        ("disk-removable", &["drive-removable-media", "drive-harddisk"]),
        ("phone", &["phone", "multimedia-player"]),
        ("network", &["network-workgroup"]),
        ("server", &["network-server"]),
        ("recent", &["document-open-recent"]),
        ("starred", &["starred", "emblem-favorite"]),
    ];
    TABLE
        .iter()
        .find(|(name, _)| *name == logical)
        .map_or(&[], |(_, names)| *names)
}
