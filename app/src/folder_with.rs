//! "New folder with selection" (Nautilus): a new folder beside the selected items, which are moved into it.

use std::path::{Path, PathBuf};

use zelazo::app::Task;

use crate::{
    model::{Dialog, FileManager, Msg},
    undo_op::UndoOp,
};

const DEFAULT_NAME: &str = "New folder";
/// A shorter common start of the names says too little to name the folder after it.
const MIN_PREFIX_CHARS: usize = 3;
/// Characters trimmed, with digits, from the end of a common name start (`img_00` -> `img`).
const PREFIX_TRIM: &[char] = &[' ', '-', '_', '.', '(', '['];

impl FileManager {
    pub(crate) fn start_new_folder_with(&mut self) -> Task<Msg> {
        let paths = self.tab().selected_tops();
        if paths.is_empty() || self.tab().search.is_some() {
            return Task::none();
        }
        let names: Vec<String> = paths
            .iter()
            .filter_map(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect();
        let name = self.free_name(&suggested_name(&names), true);
        self.start_name_dialog(Dialog::NewFolderWith(paths), name, true)
    }

    pub(crate) fn confirm_new_folder_with(&mut self, paths: Vec<PathBuf>) -> Task<Msg> {
        let name = self.dialog_text.trim().to_owned();
        if let Err(e) = mykrut_core::validate_name(&name) {
            self.error = Some(crate::errors::file_op(&e));
            self.dialog = Some(Dialog::NewFolderWith(paths));
            return Task::none();
        }
        let parent = self.tab().current.clone();
        Task::run(move || {
            if let Err(e) = crate::mock_chaos::gate("file operation") {
                return Msg::Finished(Err(e));
            }
            match create_with(&parent, &name, &paths) {
                Ok((folder, op)) => Msg::FolderWithDone { folder, op },
                Err(e) => Msg::Finished(Err(e)),
            }
        })
    }

    pub(crate) fn folder_with_done(&mut self, folder: PathBuf, op: UndoOp) -> Task<Msg> {
        let count = match &op {
            UndoOp::Batch(parts) => parts
                .iter()
                .map(|p| match p {
                    UndoOp::Move { pairs } => pairs.len(),
                    _ => 0,
                })
                .sum(),
            _ => 0,
        };
        self.status_note = Some(crate::i18n::trn(
            count as u64,
            "Moved {n} item into a new folder",
            "Moved {n} items into a new folder",
            &[],
        ));
        self.record(op);
        self.tab_mut().locate = vec![folder];
        self.reload_all()
    }
}

/// The longest start all names share, cut back to a clean end, or "New folder" when it is too short.
pub(crate) fn suggested_name(names: &[String]) -> String {
    shared_name(names).unwrap_or_else(|| crate::i18n::tr(DEFAULT_NAME).to_owned())
}

/// The longest start all names share (the first one without its extension), cut back to a clean end; `None` when
/// that is too short to mean anything.
pub(crate) fn shared_name(names: &[String]) -> Option<String> {
    let mut iter = names.iter();
    let first = iter.next()?;
    let stem = match first.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => first,
    };
    let mut prefix: Vec<char> = stem.chars().collect();
    for name in iter {
        let shared = prefix.iter().zip(name.chars()).take_while(|(a, b)| *a == b).count();
        prefix.truncate(shared);
    }
    let prefix: String = prefix.into_iter().collect();
    let trimmed = prefix
        .trim_end_matches(|c: char| c.is_ascii_digit() || PREFIX_TRIM.contains(&c))
        .trim_start();
    (trimmed.chars().count() >= MIN_PREFIX_CHARS).then(|| trimmed.to_owned())
}

/// Makes the folder and moves every path into it; on a failure the moved items go back and the folder is removed.
fn create_with(parent: &Path, name: &str, paths: &[PathBuf]) -> Result<(PathBuf, UndoOp), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let folder = runtime
        .block_on(mykrut_core::create_directory(parent, name))
        .map_err(|e| format!("{name}: {}", crate::errors::file_op(&e)))?;
    let mut pairs: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(paths.len());
    for src in paths {
        let Some(file_name) = src.file_name() else {
            continue;
        };
        let dest = folder.join(file_name);
        if let Err(e) = mykrut_core::rename_no_replace(src, &dest) {
            for (back_src, back_dest) in pairs.iter().rev() {
                let _ = mykrut_core::rename_no_replace(back_dest, back_src);
            }
            let _ = std::fs::remove_dir(&folder);
            return Err(crate::errors::io_at(src, &e));
        }
        pairs.push((src.clone(), dest));
    }
    let op = UndoOp::Batch(vec![UndoOp::Create { path: folder.clone() }, UndoOp::Move { pairs }]);
    Ok((folder, op))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_name_is_the_shared_start_cut_at_a_clean_end() {
        assert_eq!(suggested_name(&names(&["holiday-01.jpg", "holiday-02.jpg"])), "holiday");
        assert_eq!(
            suggested_name(&names(&["report draft.odt", "report final.odt"])),
            "report"
        );
        assert_eq!(suggested_name(&names(&["photo_a.png", "photo_b.png"])), "photo");
        assert_eq!(suggested_name(&names(&["notes.txt"])), "notes");
        assert_eq!(suggested_name(&names(&["a.txt", "b.txt"])), DEFAULT_NAME);
        assert_eq!(suggested_name(&names(&["ab1", "ab2"])), DEFAULT_NAME);
        assert_eq!(suggested_name(&names(&[".bashrc"])), ".bashrc");
        assert_eq!(suggested_name(&[]), DEFAULT_NAME);
    }

    #[test]
    fn a_failed_move_puts_everything_back() {
        let dir = crate::tests::test_root().join(format!("folder-with-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        let missing = dir.join("gone.txt");
        let err = create_with(&dir, "box", &[dir.join("a.txt"), missing]).unwrap_err();
        assert!(err.contains("gone.txt"), "{err}");
        assert!(dir.join("a.txt").exists());
        assert!(!dir.join("box").exists());
        let (folder, op) = create_with(&dir, "box", &[dir.join("a.txt")]).unwrap();
        assert!(folder.join("a.txt").exists());
        // only the move is undone here: undoing the Create part would put the folder in the real trash
        let UndoOp::Batch(parts) = op else { panic!("{op:?}") };
        assert_eq!(parts.last().unwrap().clone().undo().error, None);
        assert!(dir.join("a.txt").exists());
        assert!(folder.read_dir().unwrap().next().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
