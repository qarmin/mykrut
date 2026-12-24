use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Command,
};

use mykrut_core::{FileEntry, unique_destination, unique_folder_destination};

use crate::archive_run::{Failure, Input, SEVEN_ZIP_PROGRESS, Watch, checkpoints, run, size_of, tar_compression};

const SINGLE: &[&str] = &[
    ".zip", ".7z", ".rar", ".tar", ".tgz", ".tbz2", ".txz", ".tzst", ".gz", ".bz2", ".xz", ".zst",
];
/// The hidden folder an extracted archive's single item waits in while it moves out (`hoist_single`).
const EXTRACTING_SUFFIX: &str = ".extracting";
/// The name of an archive of several items that share no name start.
const DEFAULT_ARCHIVE: &str = "Archive";
/// Stops `7z` from reading `*` and `?` in a name as a pattern.
const LITERAL_NAMES: &str = "-spd";
const TAR: &[&str] = &[".tar", ".tgz", ".tbz2", ".txz", ".tzst"];
const DOUBLE: &[&str] = &[".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst"];

pub fn is_archive_path(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_lowercase()) else {
        return false;
    };
    DOUBLE.iter().chain(SINGLE).any(|e| name.ends_with(e))
}

fn is_archive_mime(mime: &str) -> bool {
    matches!(
        mime,
        "application/zip"
            | "application/x-7z-compressed"
            | "application/x-rar-compressed"
            | "application/vnd.rar"
            | "application/gzip"
            | "application/x-bzip2"
            | "application/x-xz"
            | "application/zstd"
            | "application/x-tar"
    )
}

pub fn is_archive_entry(e: &FileEntry) -> bool {
    !e.is_dir() && (is_archive_path(&e.path) || e.mime.is_some_and(is_archive_mime))
}

/// The archives `tar` handles, compressed ones too.
pub fn is_tar(archive: &Path) -> bool {
    let name = archive
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().to_lowercase());
    DOUBLE.iter().chain(TAR).any(|e| name.ends_with(e))
}

fn stem_of(path: &Path) -> String {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let lower = name.to_lowercase();
    for ext in DOUBLE.iter().chain(SINGLE) {
        if lower.ends_with(ext) && name.len() > ext.len() {
            return name.get(..name.len() - ext.len()).unwrap_or(&name).to_owned();
        }
    }
    name
}

pub fn seven_zip() -> &'static str {
    if Command::new("7z").arg("--help").output().is_ok() {
        "7z"
    } else {
        "7za"
    }
}

pub enum ExtractError {
    NeedsPassword,
    Failed(String),
    Cancelled,
}

fn could_not_start(command: &Command, error: &std::io::Error) -> String {
    crate::i18n::trf(
        "Could not start {app}: {error}",
        &[
            ("app", &command.get_program().to_string_lossy()),
            ("error", &crate::errors::io(error)),
        ],
    )
}

fn failed(command: &Command, reason: &str) -> String {
    format!("{}: {reason}", command.get_program().to_string_lossy())
}

/// Extracts `archive` into a new folder named after it inside `parent` (just its item when it holds only one);
/// returns what was made.
pub fn extract_into(
    archive: &Path,
    parent: &Path,
    password: Option<&str>,
    watch: &Watch<'_>,
) -> Result<PathBuf, ExtractError> {
    let target = unique_folder_destination(parent, stem_of(archive));
    std::fs::create_dir_all(&target).map_err(|e| ExtractError::Failed(crate::errors::io(&e)))?;
    let (mut command, input);
    if is_tar(archive) {
        command = Command::new("tar");
        command
            .args(tar_compression(archive))
            .args(["-xf", "-", "-C"])
            .arg(&target);
        input = Input::File(archive);
    } else {
        command = Command::new(seven_zip());
        command.args(["x", "-y", SEVEN_ZIP_PROGRESS]);
        command.arg(format!("-o{}", target.display())).arg(archive);
        input = Input::Text(password.map_or_else(String::new, |password| format!("{password}\n")));
    }
    if let Err(failure) = run(&mut command, input, None, watch) {
        let _ = std::fs::remove_dir_all(&target);
        return Err(match failure {
            Failure::Cancelled => ExtractError::Cancelled,
            Failure::Start(e) => ExtractError::Failed(could_not_start(&command, &e)),
            Failure::Exit { output, .. }
                if output.contains("Enter password") || output.to_lowercase().contains("wrong password") =>
            {
                ExtractError::NeedsPassword
            }
            Failure::Exit { reason, .. } => ExtractError::Failed(failed(&command, &reason)),
        });
    }
    Ok(hoist_single(&target, parent))
}

/// Like Nautilus (gnome-autoar): an archive holding a single item at its top gives that item beside the archive, not
/// a folder around it. Returns where the result is; on any failure the folder stays as it was.
fn hoist_single(target: &Path, parent: &Path) -> PathBuf {
    let Ok(mut entries) = std::fs::read_dir(target) else {
        return target.to_path_buf();
    };
    let (Some(Ok(only)), None) = (entries.next(), entries.next()) else {
        return target.to_path_buf();
    };
    let name = only.file_name();
    // The folder steps aside first, so the item can take its name (`pack.zip` holding `pack/`).
    let aside = unique_destination(parent, format!(".{}{EXTRACTING_SUFFIX}", name.to_string_lossy()));
    if mykrut_core::rename_no_replace(target, &aside).is_err() {
        return target.to_path_buf();
    }
    let dest = if only.file_type().is_ok_and(|kind| kind.is_dir()) {
        unique_folder_destination(parent, &name)
    } else {
        unique_destination(parent, &name)
    };
    if mykrut_core::rename_no_replace(&aside.join(&name), &dest).is_err() {
        let _ = mykrut_core::rename_no_replace(&aside, target);
        return target.to_path_buf();
    }
    let _ = std::fs::remove_dir(&aside);
    dest
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    SevenZ,
    TarGz,
    TarXz,
    Tar,
}

impl ArchiveFormat {
    pub const ALL: [Self; 5] = [Self::Zip, Self::SevenZ, Self::TarGz, Self::TarXz, Self::Tar];

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Zip => ".zip",
            Self::SevenZ => ".7z",
            Self::TarGz => ".tar.gz",
            Self::TarXz => ".tar.xz",
            Self::Tar => ".tar",
        }
    }

    /// What the extension of `name` picks; a name without a known one makes a zip.
    pub fn of_name(name: &str) -> Self {
        let lower = name.to_lowercase();
        if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
            Self::TarGz
        } else if lower.ends_with(".tar.xz") {
            Self::TarXz
        } else if lower.ends_with(".tar") {
            Self::Tar
        } else if lower.ends_with(".7z") {
            Self::SevenZ
        } else {
            Self::Zip
        }
    }

    pub const fn takes_password(self) -> bool {
        matches!(self, Self::Zip | Self::SevenZ)
    }

    /// `name` with the extension of this format in place of the one it has.
    pub fn rename(self, name: &str) -> String {
        let base = stem_of(Path::new(name));
        format!("{base}{}", self.extension())
    }
}

/// The deepest folder that holds all `items`, and their paths inside it; an item of another one in the list goes with
/// that one. Items of search results or of expanded folders lie in several folders.
fn packed(items: &[PathBuf]) -> Option<(PathBuf, Vec<&Path>)> {
    let parents = items.iter().filter_map(|item| item.parent());
    let mut base = parents.clone().next()?;
    for parent in parents {
        while !parent.starts_with(base) {
            base = base.parent()?;
        }
    }
    let chosen: HashSet<&Path> = items.iter().map(PathBuf::as_path).collect();
    let names = items
        .iter()
        .filter(|item| !item.ancestors().skip(1).any(|above| chosen.contains(above)))
        .filter_map(|item| item.strip_prefix(base).ok())
        .collect();
    Some((base.to_path_buf(), names))
}

/// Creates `name` (its extension picks the format) in `dir` from `items`; `password` encrypts a zip or 7z archive and is
/// ignored for the tar formats. `None` when it was cancelled.
pub fn compress(
    dir: &Path,
    name: &str,
    items: &[PathBuf],
    password: Option<&str>,
    watch: &Watch<'_>,
) -> Result<Option<PathBuf>, String> {
    let target = unique_destination(dir, name);
    let format = ArchiveFormat::of_name(name);
    let password = password.filter(|p| !p.is_empty() && format.takes_password());
    let (base, names) = packed(items).ok_or_else(|| crate::i18n::tr("Nothing to compress").to_owned())?;
    let mut command = match format {
        ArchiveFormat::TarGz | ArchiveFormat::TarXz | ArchiveFormat::Tar => {
            let mut c = Command::new("tar");
            c.args(checkpoints()).arg(match format {
                ArchiveFormat::TarGz => "-czf",
                ArchiveFormat::TarXz => "-cJf",
                _ => "-cf",
            });
            // a name that starts with a dash is a file, never an option (`--checkpoint-action` runs a command)
            c.arg(&target).arg("--").args(&names);
            c
        }
        ArchiveFormat::Zip | ArchiveFormat::SevenZ => {
            let mut c = Command::new(seven_zip());
            c.args(["a", SEVEN_ZIP_PROGRESS, LITERAL_NAMES])
                .arg(if format == ArchiveFormat::SevenZ {
                    "-t7z"
                } else {
                    "-tzip"
                });
            if password.is_some() {
                // A bare -p makes 7z read the password (and its confirmation) from stdin, not from the process list.
                c.arg("-p").arg(if format == ArchiveFormat::SevenZ {
                    "-mhe=on"
                } else {
                    "-mem=AES256"
                });
            }
            // `@name` is a file with a list of names for an old 7z; a longer path would lose its folders behind a `./`
            let named = |name: &&Path| match name.components().count() {
                1 => Path::new(".").join(name),
                _ => name.to_path_buf(),
            };
            c.arg("--").arg(&target).args(names.iter().map(named));
            c
        }
    };
    let tar_bytes = (!format.takes_password()).then(|| size_of(&base, &names, watch.cancel));
    command.current_dir(&base);
    let input = Input::Text(password.map_or_else(String::new, |p| format!("{p}\n{p}\n")));
    let Err(failure) = run(&mut command, input, tar_bytes, watch) else {
        return Ok(Some(target));
    };
    let _ = std::fs::remove_file(&target);
    match failure {
        Failure::Cancelled => Ok(None),
        Failure::Start(e) => Err(could_not_start(&command, &e)),
        Failure::Exit { reason, .. } => Err(failed(&command, &reason)),
    }
}

/// Like Nautilus: one file gives its name without the extension ("notes.txt" -> "notes.zip"), a folder its whole
/// name, several items the start their names share (`img_001`, `img_002` -> `img.zip`), else "Archive.zip".
pub fn default_archive_name(paths: &[PathBuf]) -> String {
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let base = match paths {
        [single] if single.is_dir() => name(single),
        [single] => name(single).map(|n| match n.rsplit_once('.') {
            Some((stem, _)) if !stem.is_empty() => stem.to_owned(),
            _ => n,
        }),
        several => crate::folder_with::shared_name(&several.iter().filter_map(name).collect::<Vec<_>>()),
    };
    let base = base.unwrap_or_else(|| crate::i18n::tr(DEFAULT_ARCHIVE).to_owned());
    format!("{base}{}", ArchiveFormat::Zip.extension())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn unwatched<T>(work: impl FnOnce(&Watch<'_>) -> T) -> T {
        work(&Watch {
            cancel: &mykrut_core::CancelFlag::new(),
            progress: &|_| {},
        })
    }

    /// Extracts next to the archive.
    pub fn extract(archive: &Path, password: Option<&str>) -> Result<PathBuf, ExtractError> {
        unwatched(|watch| extract_into(archive, archive.parent().unwrap(), password, watch))
    }

    pub fn compress(dir: &Path, name: &str, items: &[PathBuf], password: Option<&str>) -> PathBuf {
        unwatched(|watch| super::compress(dir, name, items, password, watch))
            .unwrap()
            .unwrap()
    }

    const FORMATS: [&str; 3] = ["pack.zip", "pack.7z", "pack.tar.gz"];

    #[test]
    fn names_that_look_like_options_lists_or_patterns_are_packed_as_files() {
        let dir = crate::tests::fixture("archive-dashes");
        let names = [
            "--checkpoint-action=exec=touch pwned",
            "--checkpoint=1",
            "--remove-files",
            "-x",
            "@list",
            "a*",
        ];
        for name in names {
            std::fs::write(dir.join(name), name).unwrap();
        }
        std::fs::write(dir.join("abc"), "not chosen").unwrap();
        let items = names.map(|name| dir.join(name));
        for format in FORMATS {
            let out = extract(&compress(&dir, format, &items, None), None).ok().unwrap();
            let mut packed: Vec<_> = std::fs::read_dir(&out)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            packed.sort();
            assert_eq!(packed, names, "{format}");
            assert!(!dir.join("pwned").exists(), "{format} ran a command");
            assert!(items.iter().all(|item| item.exists()), "{format} removed the files");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn items_of_several_folders_are_packed_with_their_place_and_never_mixed_up_with_a_namesake() {
        let dir = crate::tests::fixture("archive-far");
        std::fs::create_dir_all(dir.join("sub/deep")).unwrap();
        std::fs::write(dir.join("sub/a.txt"), "the chosen one").unwrap();
        std::fs::write(dir.join("sub/deep/b.txt"), "b").unwrap();
        for format in FORMATS {
            let one = extract(&compress(&dir, format, &[dir.join("sub/a.txt")], None), None);
            let one = one.ok().unwrap();
            assert_eq!(std::fs::read_to_string(&one).unwrap(), "the chosen one", "{format}");
            std::fs::remove_file(one).unwrap();
            let items = ["a.txt", "sub/deep", "sub/deep/b.txt"].map(|name| dir.join(name));
            let out = extract(&compress(&dir, format, &items, None), None).ok().unwrap();
            assert_eq!(std::fs::read_to_string(out.join("a.txt")).unwrap(), "hello", "{format}");
            assert_eq!(
                std::fs::read_to_string(out.join("sub/deep/b.txt")).unwrap(),
                "b",
                "{format}"
            );
            assert!(!out.join("sub/a.txt").exists());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_archive_is_named_after_the_file_the_folder_or_what_the_names_share() {
        let dir = crate::tests::fixture("archive-name");
        let paths = |names: &[&str]| names.iter().map(|n| dir.join(n)).collect::<Vec<_>>();
        std::fs::create_dir(dir.join("photos.2024")).unwrap();
        assert_eq!(default_archive_name(&paths(&["notes.txt"])), "notes.zip");
        assert_eq!(default_archive_name(&paths(&[".bashrc"])), ".bashrc.zip");
        assert_eq!(default_archive_name(&paths(&["photos.2024"])), "photos.2024.zip");
        assert_eq!(default_archive_name(&paths(&["img_001.png", "img_002.png"])), "img.zip");
        assert_eq!(default_archive_name(&paths(&["a.txt", "b.txt"])), "Archive.zip");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
