//! "Make link" (Nemo) / "Create link" (Nautilus): a symbolic link to every selected item in the folder being viewed.

use std::path::{Path, PathBuf};

use zelazo::app::Task;

use crate::{
    model::{FileManager, Msg},
    undo::UndoOp,
};

/// Nemo and Nautilus name a new link "Link to NAME".
const LINK_PREFIX: &str = "Link to ";

/// What the link points at: the bare name when it sits beside its target, so the pair can be moved together.
fn link_target(target: &Path, dir: &Path) -> PathBuf {
    match (target.parent(), target.file_name()) {
        (Some(parent), Some(name)) if parent == dir => PathBuf::from(name),
        _ => target.to_path_buf(),
    }
}

pub fn make_links(targets: &[PathBuf], dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut made = Vec::with_capacity(targets.len());
    for target in targets {
        let Some(name) = target.file_name() else {
            continue;
        };
        let link = mykrut_core::unique_destination(dir, &format!("{LINK_PREFIX}{}", name.to_string_lossy()));
        std::os::unix::fs::symlink(link_target(target, dir), &link).map_err(|e| format!("{}: {e}", link.display()))?;
        made.push(link);
    }
    Ok(made)
}

impl FileManager {
    pub(crate) fn make_links_task(&self) -> Task<Msg> {
        let targets = self.tab().selected_paths();
        if targets.is_empty() {
            return Task::none();
        }
        let dir = self.tab().current.clone();
        Task::run(move || {
            if let Err(e) = crate::mock_chaos::gate("link") {
                return Msg::Finished(Err(e));
            }
            match make_links(&targets, &dir) {
                Ok(made) => Msg::Done {
                    note: match made.len() {
                        1 => "Created 1 link".to_owned(),
                        n => format!("Created {n} links"),
                    },
                    op: Some(UndoOp::Batch(
                        made.into_iter().map(|path| UndoOp::Create { path }).collect(),
                    )),
                },
                Err(e) => Msg::Finished(Err(e)),
            }
        })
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
}
