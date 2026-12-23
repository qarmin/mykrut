use std::{
    path::{Path, PathBuf},
    process::Command,
};

use mykrut_core::{FileEntry, unique_destination};

const SINGLE: &[&str] = &[
    ".zip", ".7z", ".rar", ".tar", ".tgz", ".tbz2", ".txz", ".tzst", ".gz", ".bz2", ".xz", ".zst",
];
/// The hidden folder an extracted archive's single item waits in while it moves out (`hoist_single`).
const EXTRACTING_SUFFIX: &str = ".extracting";
/// The name of an archive of several items that share no name start.
const DEFAULT_ARCHIVE: &str = "Archive";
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
}

fn run_extract(mut command: Command, password: Option<&str>) -> Result<(), ExtractError> {
    use std::{io::Write, process::Stdio};
    let name = command.get_program().to_string_lossy().into_owned();
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| {
        ExtractError::Failed(crate::i18n::trf(
            "Could not start {app}: {error}",
            &[("app", &name), ("error", &crate::errors::io(&e))],
        ))
    })?;
    if let (Some(mut stdin), Some(password)) = (child.stdin.take(), password) {
        let _ = writeln!(stdin, "{password}");
    }
    let output = child
        .wait_with_output()
        .map_err(|e| ExtractError::Failed(crate::errors::io(&e)))?;
    if output.status.success() {
        return Ok(());
    }
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if combined.contains("Enter password") || combined.to_lowercase().contains("wrong password") {
        return Err(ExtractError::NeedsPassword);
    }
    let text = String::from_utf8_lossy(&output.stderr);
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("failed");
    Err(ExtractError::Failed(format!("{name}: {first}")))
}

/// Extracts `archive` into a new folder named after it next to the archive; returns that folder.
pub fn extract(archive: &Path, password: Option<&str>) -> Result<PathBuf, ExtractError> {
    let parent = archive
        .parent()
        .ok_or_else(|| ExtractError::Failed("archive has no parent folder".to_owned()))?;
    extract_into(archive, parent, password)
}

/// Extracts `archive` into a new folder named after it inside `parent` (just its item when it holds only one);
/// returns what was made.
pub fn extract_into(archive: &Path, parent: &Path, password: Option<&str>) -> Result<PathBuf, ExtractError> {
    let target = unique_destination(parent, stem_of(archive));
    std::fs::create_dir_all(&target).map_err(|e| ExtractError::Failed(crate::errors::io(&e)))?;
    let mut c;
    if is_tar(archive) {
        c = Command::new("tar");
        c.arg("-xf").arg(archive).arg("-C").arg(&target);
    } else {
        c = Command::new(seven_zip());
        c.arg("x").arg("-y").arg(format!("-o{}", target.display())).arg(archive);
    }
    if let Err(e) = run_extract(c, password) {
        let _ = std::fs::remove_dir_all(&target);
        return Err(e);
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
    let dest = unique_destination(parent, &name);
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

/// Creates `name` (its extension picks the format) in `dir` from `items` (paths inside `dir`); `password` encrypts a
/// zip or 7z archive and is ignored for the tar formats.
pub fn compress(dir: &Path, name: &str, items: &[PathBuf], password: Option<&str>) -> Result<PathBuf, String> {
    let target = unique_destination(dir, name);
    let target_name = target
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let format = ArchiveFormat::of_name(&target_name);
    let password = password.filter(|p| !p.is_empty() && format.takes_password());
    let relative: Vec<&std::ffi::OsStr> = items.iter().filter_map(|p| p.file_name()).collect();
    let mut command = match format {
        ArchiveFormat::TarGz | ArchiveFormat::TarXz | ArchiveFormat::Tar => {
            let mut c = Command::new("tar");
            c.arg(match format {
                ArchiveFormat::TarGz => "-czf",
                ArchiveFormat::TarXz => "-cJf",
                _ => "-cf",
            });
            c
        }
        ArchiveFormat::Zip | ArchiveFormat::SevenZ => {
            let mut c = Command::new(seven_zip());
            c.arg("a").arg(if format == ArchiveFormat::SevenZ {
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
            c
        }
    };
    command.current_dir(dir).arg(&target_name).args(relative);
    run_with_input(command, password.map(|p| format!("{p}\n{p}\n")))?;
    Ok(target)
}

fn run_with_input(mut command: Command, input: Option<String>) -> Result<(), String> {
    use std::{io::Write, process::Stdio};
    let name = command.get_program().to_string_lossy().into_owned();
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| {
        crate::i18n::trf(
            "Could not start {app}: {error}",
            &[("app", &name), ("error", &crate::errors::io(&e))],
        )
    })?;
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
        let _ = stdin.write_all(input.as_bytes());
    }
    let output = child.wait_with_output().map_err(|e| crate::errors::io(&e))?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("failed");
    Err(format!("{name}: {first}"))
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
mod tests {
    use super::*;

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
