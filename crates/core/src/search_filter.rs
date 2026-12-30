//! Filters of the recursive search: what kind of item, how recently modified, and the contents of text files.

use std::{
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::{Duration, SystemTime},
};

use crate::FileEntry;

/// Files bigger than this are not searched for content: a search must not read a disk image.
const MAX_CONTENT_BYTES: u64 = 16 * 1024 * 1024;
/// A NUL byte in this head marks a binary file, which is not searched.
const BINARY_PROBE: usize = 8 * 1024;
const DAY: Duration = Duration::from_hours(24);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KindFilter {
    #[default]
    Any,
    Folders,
    Documents,
    Images,
    Audio,
    Video,
    Archives,
}

impl KindFilter {
    pub const ALL: [Self; 7] = [
        Self::Any,
        Self::Folders,
        Self::Documents,
        Self::Images,
        Self::Audio,
        Self::Video,
        Self::Archives,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any type",
            Self::Folders => "Folders",
            Self::Documents => "Documents",
            Self::Images => "Images",
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::Archives => "Archives",
        }
    }

    pub fn matches(self, entry: &FileEntry) -> bool {
        if self == Self::Any {
            return true;
        }
        if entry.is_dir() {
            return self == Self::Folders;
        }
        let mime = entry
            .mime
            .or_else(|| mime_guess::from_path(&entry.path).first_raw())
            .unwrap_or_default();
        let top = mime.split('/').next().unwrap_or_default();
        match self {
            Self::Any => true,
            Self::Folders => false,
            Self::Images => top == "image",
            Self::Audio => top == "audio",
            Self::Video => top == "video",
            Self::Archives => is_archive_mime(mime),
            Self::Documents => top == "text" || is_document_mime(mime),
        }
    }
}

const ARCHIVE_MIMES: &[&str] = &[
    "application/zip",
    "application/x-tar",
    "application/gzip",
    "application/x-gzip",
    "application/x-bzip2",
    "application/x-xz",
    "application/x-7z-compressed",
    "application/vnd.rar",
    "application/x-rar-compressed",
    "application/zstd",
    // shared-mime-info's names of compressed tars
    "application/x-compressed-tar",
    "application/x-bzip2-compressed-tar",
    "application/x-xz-compressed-tar",
    "application/x-zstd-compressed-tar",
];

const DOCUMENT_MIMES: &[&str] = &[
    "application/pdf",
    "application/msword",
    "application/rtf",
    "application/json",
    "application/xml",
    "application/epub+zip",
];
const DOCUMENT_MIME_PREFIXES: &[&str] = &["application/vnd.oasis.opendocument", "application/vnd.openxmlformats"];

fn is_archive_mime(mime: &str) -> bool {
    ARCHIVE_MIMES.contains(&mime)
}

fn is_document_mime(mime: &str) -> bool {
    DOCUMENT_MIMES.contains(&mime) || DOCUMENT_MIME_PREFIXES.iter().any(|p| mime.starts_with(p))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DateFilter {
    #[default]
    Any,
    Day,
    Week,
    Month,
    Year,
}

impl DateFilter {
    pub const ALL: [Self; 5] = [Self::Any, Self::Day, Self::Week, Self::Month, Self::Year];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any time",
            Self::Day => "Last 24 hours",
            Self::Week => "Last 7 days",
            Self::Month => "Last 30 days",
            Self::Year => "Last year",
        }
    }

    fn window(self) -> Option<Duration> {
        match self {
            Self::Any => None,
            Self::Day => Some(DAY),
            Self::Week => Some(DAY * 7),
            Self::Month => Some(DAY * 30),
            Self::Year => Some(DAY * 365),
        }
    }

    /// Modified within the window before `now`; a time in the future counts as recent.
    pub fn matches(self, modified: SystemTime, now: SystemTime) -> bool {
        self.window()
            .is_none_or(|window| now.duration_since(modified).map_or(true, |age| age <= window))
    }
}

const KB: u64 = 1024;
const MB: u64 = 1024 * KB;
const GB: u64 = 1024 * MB;

/// Size classes of files; folders pass only `Any`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SizeFilter {
    #[default]
    Any,
    Tiny,
    Small,
    Medium,
    Large,
    Huge,
}

impl SizeFilter {
    pub const ALL: [Self; 6] = [
        Self::Any,
        Self::Tiny,
        Self::Small,
        Self::Medium,
        Self::Large,
        Self::Huge,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any size",
            Self::Tiny => "Under 16 KB",
            Self::Small => "16 KB - 1 MB",
            Self::Medium => "1 - 128 MB",
            Self::Large => "128 MB - 1 GB",
            Self::Huge => "Over 1 GB",
        }
    }

    /// The bytes it takes, from inclusive to exclusive.
    fn range(self) -> std::ops::Range<u64> {
        match self {
            Self::Any => 0..u64::MAX,
            Self::Tiny => 0..16 * KB,
            Self::Small => 16 * KB..MB,
            Self::Medium => MB..128 * MB,
            Self::Large => 128 * MB..GB,
            Self::Huge => GB..u64::MAX,
        }
    }

    pub fn matches(self, entry: &FileEntry) -> bool {
        self == Self::Any || (!entry.is_dir() && self.range().contains(&entry.size))
    }
}

/// Whether the text file at `path` contains `needle_lower` (already lowercase), ignoring case. Binary files, files
/// over 16 MiB and unreadable files never match.
pub fn file_contains(path: &Path, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return false;
    }
    // without waiting for the other end of a named pipe
    let opened = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path);
    let Ok(file) = opened else {
        return false;
    };
    if file
        .metadata()
        .map_or(true, |m| !m.is_file() || m.len() > MAX_CONTENT_BYTES)
    {
        return false;
    }
    let mut bytes = Vec::new();
    if file.take(MAX_CONTENT_BYTES).read_to_end(&mut bytes).is_err() {
        return false;
    }
    if bytes.iter().take(BINARY_PROBE).any(|&b| b == 0) {
        return false;
    }
    String::from_utf8_lossy(&bytes).to_lowercase().contains(needle_lower)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::{FileType, Permissions};

    fn entry(name: &str, dir: bool, mime: Option<&'static str>) -> FileEntry {
        FileEntry {
            path: PathBuf::from(name),
            display_name: name.to_owned(),
            file_type: if dir { FileType::Directory } else { FileType::Regular },
            mime,
            size: 1,
            mtime: SystemTime::UNIX_EPOCH,
            created: None,
            accessed: SystemTime::UNIX_EPOCH,
            permissions: Permissions::default(),
            is_hidden: false,
            is_symlink: false,
        }
    }

    #[test]
    fn kinds_follow_the_mime_type_or_the_extension() {
        let photo = entry("a.jpg", false, None);
        let folder = entry("dir", true, None);
        let notes = entry("notes", false, Some("text/plain"));
        let sheet = entry("s.ods", false, None);
        let tarball = entry("x.tar", false, None);
        assert!(KindFilter::Images.matches(&photo));
        assert!(!KindFilter::Images.matches(&folder));
        assert!(KindFilter::Folders.matches(&folder));
        assert!(KindFilter::Documents.matches(&notes));
        assert!(KindFilter::Documents.matches(&sheet));
        assert!(KindFilter::Archives.matches(&tarball));
        assert!(!KindFilter::Video.matches(&photo));
        assert!(
            KindFilter::ALL
                .iter()
                .all(|k| *k != KindFilter::Any || k.matches(&tarball))
        );
    }

    #[test]
    fn sizes_fall_into_one_class_and_folders_only_into_any() {
        let mut file = entry("a.bin", false, None);
        file.size = MB;
        let folder = entry("dir", true, None);
        let classes: Vec<SizeFilter> = SizeFilter::ALL.into_iter().filter(|s| s.matches(&file)).collect();
        assert_eq!(classes, [SizeFilter::Any, SizeFilter::Medium]);
        file.size = 0;
        assert!(SizeFilter::Tiny.matches(&file));
        assert!(SizeFilter::Any.matches(&folder) && !SizeFilter::Tiny.matches(&folder));
    }

    #[test]
    fn dates_count_back_from_now() {
        let now = SystemTime::UNIX_EPOCH + DAY * 400;
        let three_days_ago = now - DAY * 3;
        assert!(DateFilter::Any.matches(SystemTime::UNIX_EPOCH, now));
        assert!(!DateFilter::Day.matches(three_days_ago, now));
        assert!(DateFilter::Week.matches(three_days_ago, now));
        assert!(
            DateFilter::Day.matches(now + DAY, now),
            "a future time counts as recent"
        );
        assert!(!DateFilter::Year.matches(SystemTime::UNIX_EPOCH, now));
    }

    #[test]
    fn contents_of_text_files_ignoring_case_but_not_binary_ones() {
        let dir = crate::test_support::scratch_dir("contains");
        let text = dir.join("letter.txt");
        std::fs::write(&text, "Dear Zażółć,\nthe Invoice is attached.").unwrap();
        let binary = dir.join("blob.bin");
        std::fs::write(&binary, b"invoice\0\x01\x02").unwrap();
        assert!(file_contains(&text, "invoice"));
        assert!(file_contains(&text, "zażółć"));
        assert!(!file_contains(&text, "receipt"));
        assert!(!file_contains(&binary, "invoice"));
        assert!(!file_contains(&dir, "invoice"), "a folder has no contents to search");
        assert!(!file_contains(&text, ""));
        let pipe = dir.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status().unwrap();
        assert!(made.success());
        assert!(!file_contains(&pipe, "invoice"), "and no waiting for a writer");
    }
}
