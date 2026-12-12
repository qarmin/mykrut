use std::path::{Path, PathBuf};
use std::process::Command;

use mykrut_core::{FileEntry, unique_destination};

const SINGLE: &[&str] = &[".zip", ".7z", ".rar", ".tar", ".tgz", ".tbz2", ".txz", ".tzst", ".gz", ".bz2", ".xz", ".zst"];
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
    !e.is_dir() && (is_archive_path(&e.path) || e.mime.as_deref().is_some_and(is_archive_mime))
}

fn stem_of(path: &Path) -> String {
    let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let lower = name.to_lowercase();
    for ext in DOUBLE.iter().chain(SINGLE) {
        if lower.ends_with(ext) && name.len() > ext.len() {
            return name.get(..name.len() - ext.len()).unwrap_or(&name).to_owned();
        }
    }
    name
}

fn run(mut command: Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let output = command.output().map_err(|e| format!("{name} could not be started: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let text = String::from_utf8_lossy(&output.stderr);
        let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("failed");
        Err(format!("{name}: {first}"))
    }
}

fn seven_zip() -> &'static str {
    if Command::new("7z").arg("--help").output().is_ok() { "7z" } else { "7za" }
}

/// Extracts `archive` into a new folder named after it next to the archive; returns that folder.
pub fn extract(archive: &Path) -> Result<PathBuf, String> {
    let parent = archive.parent().ok_or("archive has no parent folder")?;
    let target = unique_destination(parent, &stem_of(archive));
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let name = archive.file_name().map_or_else(String::new, |n| n.to_string_lossy().to_lowercase());
    let result = if DOUBLE.iter().any(|e| name.ends_with(e)) || name.ends_with(".tgz") || name.ends_with(".tar") {
        let mut c = Command::new("tar");
        c.arg("-xf").arg(archive).arg("-C").arg(&target);
        run(c)
    } else {
        let mut c = Command::new(seven_zip());
        c.arg("x").arg("-y").arg(format!("-o{}", target.display())).arg(archive);
        run(c)
    };
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&target);
        return Err(e);
    }
    Ok(target)
}

/// Creates `name` (its extension picks the format) in `dir` from `items` (paths inside `dir`).
pub fn compress(dir: &Path, name: &str, items: &[PathBuf]) -> Result<PathBuf, String> {
    let target = unique_destination(dir, name);
    let target_name = target.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let lower = target_name.to_lowercase();
    let relative: Vec<&std::ffi::OsStr> = items.iter().filter_map(|p| p.file_name()).collect();
    let mut command = if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        let mut c = Command::new("tar");
        c.arg("-czf");
        c
    } else if lower.ends_with(".tar.xz") {
        let mut c = Command::new("tar");
        c.arg("-cJf");
        c
    } else if lower.ends_with(".tar") {
        let mut c = Command::new("tar");
        c.arg("-cf");
        c
    } else {
        let mut c = Command::new(seven_zip());
        c.arg("a").arg(if lower.ends_with(".7z") { "-t7z" } else { "-tzip" });
        c
    };
    command.current_dir(dir).arg(&target_name).args(relative);
    run(command)?;
    Ok(target)
}

pub fn default_archive_name(path: &Path) -> String {
    let name = path.file_name().map_or_else(|| "archive".to_owned(), |n| n.to_string_lossy().into_owned());
    format!("{name}.zip")
}
