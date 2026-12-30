//! What the user reads when something fails: the errors of the system and of mykrut-core in plain, translated words,
//! without the names of system calls and error numbers. The raw error goes to the log.

use std::{
    io::{Error, ErrorKind},
    path::{Path, PathBuf},
};

use mykrut_core::{
    CopyError, bulk_apply::BulkApplyError, file_ops::FileOpError, local_fs::LocalFsError, trash_io::TrashError,
};

use crate::{
    format_util::{human_size, short_name},
    i18n::{tr, trf},
};

/// How [`Error`] ends its text for an error of the system: " (os error 13)".
const OS_CODE: &str = " (os error ";
/// The longest name shown before a reason.
const NAME_CHARS: usize = 48;

pub fn io(e: &Error) -> String {
    tracing::warn!(error = %e, "shown to the user");
    let known = match e.kind() {
        ErrorKind::PermissionDenied => "You do not have permission to do this",
        ErrorKind::NotFound => "The file or folder no longer exists",
        ErrorKind::AlreadyExists => "An item with this name already exists",
        ErrorKind::StorageFull => "There is no space left on the disk",
        ErrorKind::QuotaExceeded => "Your quota on this disk is used up",
        ErrorKind::ReadOnlyFilesystem => "The disk is read-only",
        ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy => "Another program is using it",
        ErrorKind::NotADirectory => "This is not a folder",
        ErrorKind::DirectoryNotEmpty => "The folder is not empty",
        ErrorKind::InvalidFilename => "The name is too long",
        ErrorKind::FileTooLarge => "The file is too large for this disk",
        ErrorKind::TimedOut => "The disk or server did not answer in time",
        ErrorKind::NotConnected
        | ErrorKind::HostUnreachable
        | ErrorKind::NetworkUnreachable
        | ErrorKind::NetworkDown
        | ErrorKind::StaleNetworkFileHandle => "The connection to the disk or server was lost",
        _ if e.raw_os_error() == Some(libc::EIO) => "The disk reported a read or write error",
        _ => return without_code(&e.to_string()),
    };
    tr(known).to_owned()
}

fn without_code(text: &str) -> String {
    text.split_once(OS_CODE)
        .map_or_else(|| text.to_owned(), |(reason, _)| reason.to_owned())
}

/// The error that hit the item at `path`: only its name, since the status bar is one line and the reason must be seen.
pub fn at(path: &Path, why: &str) -> String {
    tracing::warn!(path = %path.display(), why, "shown to the user");
    let name = path
        .file_name()
        .map_or_else(|| path.to_string_lossy(), std::ffi::OsStr::to_string_lossy);
    format!("{}: {why}", short_name(&name, NAME_CHARS))
}

pub fn io_at(path: &Path, e: &Error) -> String {
    at(path, &io(e))
}

/// Why a folder cannot be shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListingFailure {
    pub text: String,
    /// The user may not read the folder, but root may.
    pub denied: bool,
    /// The folder is not there any more; the nearest one above it that is.
    pub gone_from: Option<PathBuf>,
}

impl From<String> for ListingFailure {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

pub fn listing(e: &LocalFsError) -> ListingFailure {
    let denied = matches!(
        e,
        LocalFsError::ReadDir { source, .. } | LocalFsError::Io(source) if source.kind() == ErrorKind::PermissionDenied
    );
    let gone_from = match e {
        LocalFsError::ReadDir { path, source } if source.kind() == ErrorKind::NotFound => path
            .ancestors()
            .skip(1)
            .find(|above| above.is_dir())
            .map(Path::to_path_buf),
        _ => None,
    };
    let text = match e {
        LocalFsError::ReadDir { source, .. } | LocalFsError::Io(source) => match source.kind() {
            ErrorKind::PermissionDenied => tr("You do not have permission to open this folder").to_owned(),
            ErrorKind::NotFound => tr("This folder no longer exists").to_owned(),
            _ => io(source),
        },
        LocalFsError::NotLocal(_) => e.to_string(),
    };
    ListingFailure {
        text,
        denied,
        gone_from,
    }
}

/// Why a file operation failed, without the path it failed at.
pub fn file_op(e: &FileOpError) -> String {
    if let Some(system) = e.system() {
        return io(system);
    }
    let text = match e {
        FileOpError::DestExists(_) => "An item with this name already exists",
        FileOpError::InvalidName(_) => "This name cannot be used (it is empty, . or .., or contains a slash)",
        FileOpError::NameTooLong(_) => "The name is too long",
        FileOpError::SourceGone(_) => "The file or folder no longer exists",
        FileOpError::IntoItself(_) => "A folder cannot go into itself",
        FileOpError::SpecialFile(_) => "Pipes, sockets and devices are not copied",
        FileOpError::NameNotAllowed(_) => "The disk does not allow this name (FAT and exFAT refuse \\ : * ? \" < > |)",
        FileOpError::MountPointInside(_) => "Another disk is mounted inside this folder; unmount it first",
        FileOpError::TooLargeForTarget(_) => "The file is too large for the disk (FAT holds files below 4 GB)",
        FileOpError::SourceNotRemovable(_) => {
            "You do not have permission to remove it from its folder, so it was not moved"
        }
        FileOpError::DestinationFull(_) => "The disk is full, the rest was not copied",
        FileOpError::FolderGone(_) => "The folder was removed or moved away during the copy, the rest was not copied",
        FileOpError::FolderNotWritable(_) => "The folder became read-only during the copy, the rest was not copied",
        FileOpError::ChangedDuringCopy(_) => "The file was replaced by something else during the copy",
        FileOpError::NotEnoughSpace { needed, free } => {
            return trf(
                "There is not enough free space: {needed} needed, {free} free",
                &[("needed", &human_size(*needed)), ("free", &human_size(*free))],
            );
        }
        FileOpError::Trash(_) => "It cannot be moved to the trash",
        FileOpError::Io(_) | FileOpError::Walk(_) => return without_code(&e.to_string()),
    };
    tr(text).to_owned()
}

pub fn copy(e: &CopyError) -> String {
    at(&e.path, &file_op(&e.cause))
}

/// Why an item did not leave the trash, naming what is in the way.
pub fn restoring(e: &TrashError) -> String {
    match e {
        TrashError::ReadInfo { source, .. } => io(source),
        TrashError::NoDataDir | TrashError::NoFileName | TrashError::NoPathLine(_) | TrashError::List(_) => {
            tr("The trash cannot be read").to_owned()
        }
        TrashError::NotInTrash(path) => at(path, tr("This item is no longer in the trash")),
        TrashError::DestinationExists(path) => at(path, tr("An item with this name already exists")),
        TrashError::Rename { to, source, .. } => io_at(to, source),
        TrashError::MoveBack { error, .. } => copy(error),
    }
}

/// [`restoring`] with the name of the item of the trash, unless the reason starts with a name itself.
pub fn restoring_at(path: &Path, e: &TrashError) -> String {
    match e {
        TrashError::NotInTrash(_)
        | TrashError::DestinationExists(_)
        | TrashError::Rename { .. }
        | TrashError::MoveBack { .. } => restoring(e),
        _ => at(path, &restoring(e)),
    }
}

pub fn renaming(e: &BulkApplyError) -> String {
    match e {
        BulkApplyError::Io { path, source } => io_at(path, source),
        BulkApplyError::Exists(path) => at(path, tr("An item with this name already exists")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, set_language};

    fn system(code: i32) -> Error {
        Error::from_raw_os_error(code)
    }

    #[test]
    fn system_errors_read_as_sentences_without_codes_and_in_the_language_of_the_user() {
        assert_eq!(io(&system(libc::EACCES)), "You do not have permission to do this");
        assert_eq!(io(&system(libc::EIO)), "The disk reported a read or write error");
        assert_eq!(
            io(&system(libc::ENOTCONN)),
            "The connection to the disk or server was lost"
        );
        assert!(
            !io(&system(libc::EXDEV)).contains("os error"),
            "{}",
            io(&system(libc::EXDEV))
        );
        set_language(Language::Polish);
        assert_eq!(io(&system(libc::EROFS)), "Dysk jest tylko do odczytu");
        set_language(Language::English);
    }

    #[test]
    fn a_failed_copy_names_the_item_once_and_a_wrapped_system_error_shows_through() {
        let path = Path::new("/usb/a:b");
        let failed = CopyError::new(path.to_path_buf(), FileOpError::NameNotAllowed(path.to_path_buf()));
        let text = copy(&failed);
        assert!(text.starts_with("a:b: The disk does not allow this name"), "{text}");
        let long = at(&path.with_file_name("x".repeat(200)), "why");
        assert!(long.chars().count() < 60 && long.ends_with(": why"), "{long}");
        assert_eq!(
            file_op(&FileOpError::Io(system(libc::ENOSPC))),
            "There is no space left on the disk"
        );
        assert_eq!(
            file_op(&FileOpError::NotEnoughSpace {
                needed: 2_000_000,
                free: 1000
            }),
            format!(
                "There is not enough free space: {} needed, {} free",
                human_size(2_000_000),
                human_size(1000)
            )
        );
    }
}
