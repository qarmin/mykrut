//! "Make link" (Nemo) / "Create link" (Nautilus): a symbolic link to every selected item in the folder being viewed.

use std::path::{Path, PathBuf};

use zelazo::app::Task;

use crate::model::{FileManager, Msg};

/// Nemo and Nautilus name a new link "Link to NAME".
const LINK_PREFIX: &str = "Link to ";

/// What the link points at: the bare name when it sits beside its target, so the pair can be moved together.
fn link_target(target: &Path, dir: &Path) -> PathBuf {
    match (target.parent(), target.file_name()) {
        (Some(parent), Some(name)) if parent == dir => PathBuf::from(name),
        _ => target.to_path_buf(),
    }
}

/// A link for every target, or none.
pub fn make_links(targets: &[PathBuf], dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut made: Vec<PathBuf> = Vec::with_capacity(targets.len());
    for target in targets {
        let Some(name) = target.file_name() else {
            continue;
        };
        let mut link_name = std::ffi::OsString::from(crate::i18n::tr(LINK_PREFIX));
        link_name.push(name);
        let link = mykrut_core::unique_destination(dir, link_name);
        if let Err(e) = std::os::unix::fs::symlink(link_target(target, dir), &link) {
            for link in &made {
                let _ = std::fs::remove_file(link);
            }
            return Err(crate::errors::io_at(&link, &e));
        }
        made.push(link);
    }
    Ok(made)
}

impl FileManager {
    pub(crate) fn make_links_task(&mut self) -> Task<Msg> {
        let targets = self.tab().selected_paths();
        if targets.is_empty() {
            return Task::none();
        }
        self.mark_selections();
        crate::drop_op::links_task(targets, self.tab().current.clone())
    }

    /// There are files to link to: copied or cut in mykrut, or held by the system clipboard when the menu opened.
    pub(crate) fn can_paste_links(&self) -> bool {
        self.clipboard.is_some() || self.system_clipboard.files
    }

    pub(crate) fn paste_links(&mut self) -> Task<Msg> {
        self.menu = None;
        let dest = self.tab().current.clone();
        if crate::mock::is_mock() {
            return self.paste_links_to(dest, Vec::new());
        }
        // the system clipboard decides, as for a paste
        Task::read_clipboard_files(move |clipboard| Msg::PasteLinksTo(dest, clipboard.files))
    }

    pub(crate) fn paste_links_to(&mut self, dest: PathBuf, files: Vec<PathBuf>) -> Task<Msg> {
        self.clipboard.compare_with_system(&files);
        let files = if files.is_empty() {
            self.clipboard.paths()
        } else {
            self.clipboard.now_at(files)
        };
        if files.is_empty() {
            self.status_note = Some(crate::i18n::tr("Nothing to paste").to_owned());
            return Task::none();
        }
        self.mark_selections();
        crate::drop_op::links_task(files, dest)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn links_beside_their_target_are_relative_and_names_never_collide() {
        let dir = crate::tests::fixture("make-link-unit");
        let a = dir.join("a.txt");
        let first = make_links(std::slice::from_ref(&a), &dir).unwrap();
        let second = make_links(std::slice::from_ref(&a), &dir).unwrap();
        assert_eq!(first, [dir.join("Link to a.txt")]);
        assert_eq!(second, [dir.join("Link to a (1).txt")]);
        assert_eq!(fs::read_link(first.first().unwrap()).unwrap(), PathBuf::from("a.txt"));
        assert_eq!(fs::read_to_string(second.first().unwrap()).unwrap(), "hello");
        let far = make_links(&[dir.join("sub")], &dir.join("sub")).unwrap();
        assert_eq!(fs::read_link(far.first().unwrap()).unwrap(), dir.join("sub"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_link_keeps_the_bytes_of_a_name_that_is_not_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let dir = crate::tests::fixture("make-link-bytes");
        let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
        fs::write(dir.join(name), b"x").unwrap();
        let made = make_links(&[dir.join(name)], &dir).unwrap();
        let link = made.first().unwrap().file_name().unwrap().as_bytes().to_vec();
        assert_eq!(link, b"Link to caf\xe9.txt");
        fs::remove_dir_all(&dir).unwrap();
    }
}
