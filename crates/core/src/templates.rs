//! Document templates: the files of the XDG templates folder, offered as "new document" entries.

use std::{
    fs::OpenOptions,
    io,
    path::{Path, PathBuf},
};

/// The visible regular files of `dir` (symlinks followed), sorted by name, at most `limit` of them.
pub fn list(dir: &Path, limit: usize) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = read
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .filter(|path| std::fs::metadata(path).is_ok_and(|m| m.is_file()))
        .collect();
    files.sort();
    files.truncate(limit);
    files
}

/// Copies `template` to `parent/name`, refusing to replace an existing file.
pub fn create_from(template: &Path, parent: &Path, name: &str) -> io::Result<PathBuf> {
    let target = parent.join(name);
    let mut out = OpenOptions::new().write(true).create_new(true).open(&target)?;
    let copied = std::fs::File::open(template).and_then(|mut source| io::copy(&mut source, &mut out));
    if let Err(err) = copied {
        drop(out);
        let _ = std::fs::remove_file(&target);
        return Err(err);
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_visible_files_only_sorted_and_limited() {
        let dir = crate::test_support::scratch_dir("templates");
        for name in ["Text.txt", "Sheet.ods", ".hidden", "Letter.md"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        std::fs::create_dir(dir.join("Folder")).unwrap();
        let names = |paths: Vec<PathBuf>| -> Vec<String> {
            paths
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(names(list(&dir, 10)), ["Letter.md", "Sheet.ods", "Text.txt"]);
        assert_eq!(names(list(&dir, 2)), ["Letter.md", "Sheet.ods"]);
        assert!(list(&dir.join("missing"), 10).is_empty());
    }

    #[test]
    fn a_document_is_a_copy_and_never_replaces_a_file() {
        let dir = crate::test_support::scratch_dir("from-template");
        let template = dir.join("Report.md");
        std::fs::write(&template, b"# Title\n").unwrap();
        let out = dir.join("out");
        std::fs::create_dir(&out).unwrap();
        let made = create_from(&template, &out, "Q1.md").unwrap();
        assert_eq!(std::fs::read(&made).unwrap(), b"# Title\n");
        std::fs::write(out.join("taken.md"), b"keep").unwrap();
        create_from(&template, &out, "taken.md").unwrap_err();
        assert_eq!(std::fs::read(out.join("taken.md")).unwrap(), b"keep");
        create_from(&dir.join("gone.md"), &out, "x.md").unwrap_err();
        assert!(!out.join("x.md").exists(), "a failed copy leaves nothing behind");
    }
}
