use std::path::Path;

use crate::types::{FileEntry, FileType};

/// Resolve a logical icon name (one of our embedded SVGs) for a file entry.
///
/// Priority: special folders (XDG user-dirs) > directory > MIME group > generic.
pub fn icon_for_entry(entry: &FileEntry) -> &'static str {
    if entry.file_type == FileType::Directory {
        if let Some(name) = icon_for_xdg_user_dir(&entry.path) {
            return name;
        }
        return "folder";
    }

    if let Some(mime) = entry.mime {
        return icon_for_mime(mime);
    }

    "file-generic"
}

const SPREADSHEETS: &[&str] = &[
    "text/csv",
    "text/tab-separated-values",
    "application/vnd.ms-excel",
    "application/vnd.oasis.opendocument.spreadsheet",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
];
const PRESENTATIONS: &[&str] = &[
    "application/vnd.ms-powerpoint",
    "application/vnd.oasis.opendocument.presentation",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
];
const DOCUMENTS: &[&str] = &[
    "text/rtf",
    "application/rtf",
    "application/msword",
    "application/epub+zip",
    "application/vnd.oasis.opendocument.text",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
];
const CONFIGS: &[&str] = &[
    "application/toml",
    "text/x-toml",
    "application/yaml",
    "application/x-yaml",
    "text/x-yaml",
    "text/yaml",
];
/// Languages registered outside of `text/x-*`.
const CODE: &[&str] = &[
    "application/json",
    "application/javascript",
    "application/typescript",
    "application/xml",
    "application/sql",
    "application/x-sh",
    "application/x-shellscript",
    "application/x-perl",
    "application/x-php",
    "application/x-python",
    "application/x-ruby",
    "text/css",
    "text/julia",
    "text/rust",
    "text/tcl",
    "text/vnd.trolltech.linguist",
    "text/html",
    "text/javascript",
    "text/typescript",
    "text/xml",
];
/// Prose and logs that carry an `x-` type like the languages do.
const PLAIN: &[&str] = &["text/x-log", "text/x-readme", "text/x-markdown", "text/x-nfo"];

fn is_code(mime: &str) -> bool {
    CODE.contains(&mime) || mime.starts_with("text/x-") && !PLAIN.contains(&mime)
}

pub fn icon_for_mime(mime: &str) -> &'static str {
    match mime {
        m if m.starts_with("image/") => "image",
        m if m.starts_with("video/") => "video",
        m if m.starts_with("audio/") => "audio",
        "application/pdf" => "pdf",
        m if SPREADSHEETS.contains(&m) => "spreadsheet",
        m if PRESENTATIONS.contains(&m) => "presentation",
        m if DOCUMENTS.contains(&m) => "document",
        m if CONFIGS.contains(&m) => "config",
        m if is_code(m) => "code",
        m if m.starts_with("text/") => "text",
        "application/zip"
        | "application/x-tar"
        | "application/gzip"
        | "application/x-bzip2"
        | "application/x-xz"
        | "application/x-7z-compressed"
        | "application/vnd.rar"
        | "application/x-rar"
        | "application/x-compressed-tar"
        | "application/x-bzip2-compressed-tar"
        | "application/x-xz-compressed-tar"
        | "application/x-zstd-compressed-tar"
        | "application/zstd" => "archive",
        "application/x-executable" | "application/x-sharedlib" => "executable",
        "inode/directory" => "folder",
        _ => "file-generic",
    }
}

/// Map well-known XDG user directories to their dedicated folder icons.
pub fn icon_for_xdg_user_dir(path: &Path) -> Option<&'static str> {
    let home = dirs::home_dir()?;
    if path == home {
        return Some("folder-home");
    }

    let checks: &[(Option<std::path::PathBuf>, &'static str)] = &[
        (dirs::desktop_dir(), "folder-desktop"),
        (dirs::document_dir(), "folder-documents"),
        (dirs::download_dir(), "folder-downloads"),
        (dirs::picture_dir(), "folder-pictures"),
        (dirs::audio_dir(), "folder-music"),
        (dirs::video_dir(), "folder-videos"),
        (dirs::template_dir(), "folder-templates"),
        (dirs::public_dir(), "folder-public"),
    ];

    for (candidate, icon) in checks {
        if let Some(p) = candidate
            && path == p.as_path()
        {
            return Some(icon);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::icon_for_mime;

    #[test]
    fn office_files_code_and_settings_have_icons_of_their_own() {
        for (mime, icon) in [
            ("text/plain", "text"),
            ("text/markdown", "text"),
            ("text/x-log", "text"),
            ("text/rust", "code"),
            ("text/x-csrc", "code"),
            ("application/json", "code"),
            ("application/x-shellscript", "code"),
            ("text/csv", "spreadsheet"),
            ("application/vnd.oasis.opendocument.spreadsheet", "spreadsheet"),
            ("application/msword", "document"),
            ("application/vnd.oasis.opendocument.presentation", "presentation"),
            ("application/toml", "config"),
            ("application/octet-stream", "file-generic"),
        ] {
            assert_eq!(icon_for_mime(mime), icon, "{mime}");
        }
    }
}
