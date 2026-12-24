use std::path::{Path, PathBuf};

use mykrut_core::FileEntry;
use zelazo::app::Task;

use crate::{
    i18n::tr,
    model::{Dialog, FileManager, Msg},
    undo_op::UndoOp,
};

const BULK_OPEN_CONFIRM_AT: usize = 5;

impl FileManager {
    pub(crate) fn open_entry(&mut self, row: usize) -> Task<Msg> {
        let Some(entry) = self.tab().entry(row) else {
            return Task::none();
        };
        if entry.is_dir() {
            let path = entry.path.clone();
            return self.tab_mut().navigate(path, true);
        }
        let path = entry.path.clone();
        if let Some(task) = self.chooser_opened(std::slice::from_ref(&path)) {
            return task;
        }
        self.open_file(&path);
        Task::none()
    }

    pub(crate) fn open_selected(&mut self) -> Task<Msg> {
        let tab = self.tab();
        let rows: Vec<usize> = tab
            .entries()
            .enumerate()
            .filter(|(_, e)| tab.selected.contains(&e.path))
            .map(|(i, _)| i)
            .collect();
        match rows.as_slice() {
            [] => Task::none(),
            [row] => self.open_entry(*row),
            many => {
                let (folders, files): (Vec<_>, Vec<_>) = many
                    .iter()
                    .filter_map(|r| self.tab().entry(*r))
                    .partition(|e| e.is_dir());
                let paths = |entries: Vec<&FileEntry>| entries.iter().map(|e| e.path.clone()).collect::<Vec<_>>();
                let (folders, files) = (paths(folders), paths(files));
                if let Some(task) = self.chooser_opened_many(&files) {
                    return task;
                }
                if files.len() + folders.len() >= BULK_OPEN_CONFIRM_AT {
                    self.dialog = Some(Dialog::ConfirmOpen { files, folders });
                    return Task::none();
                }
                self.open_files(&files);
                self.open_in_tabs(folders)
            }
        }
    }

    /// What lies in the trash already can only be deleted for good, which asks first (as in Nemo).
    pub(crate) fn trash_selected(&mut self) -> Task<Msg> {
        let paths = self.tab().selected_tops();
        if paths.first().is_some_and(|p| crate::trash_view::contains(p)) {
            return self.apply(Msg::AskDelete);
        }
        Self::trash_paths(paths)
    }

    pub(crate) fn trash_paths(paths: Vec<std::path::PathBuf>) -> Task<Msg> {
        if paths.is_empty() {
            return Task::none();
        }
        Task::run(move || {
            if let Err(e) = crate::mock_chaos::gate("trash") {
                return Msg::Finished(Err(e));
            }
            let (trashed, refused) = mykrut_core::trash_each(paths);
            if let Some((_, first)) = refused.first() {
                let why = crate::errors::file_op(first);
                let left = refused.into_iter().map(|(path, _)| path).collect();
                return Msg::TrashFailed(crate::trash_failed::TrashFailure { left, trashed, why });
            }
            let note = crate::i18n::trn(
                trashed.len() as u64,
                "{n} item moved to trash",
                "{n} items moved to trash",
                &[],
            );
            Msg::Done {
                note,
                op: Some(UndoOp::Trash { paths: trashed }),
            }
        })
    }

    pub(crate) fn start_dialog(&mut self, dialog: Dialog, text: String) {
        self.menu = None;
        self.dialog = Some(dialog);
        self.dialog_text = text;
        self.password_shown = false;
    }

    /// `name`, numbered when the folder shown has it already.
    pub(crate) fn free_name(&self, name: &str, is_dir: bool) -> String {
        let folder = &self.tab().current;
        let free = if is_dir {
            mykrut_core::unique_folder_destination(folder, name)
        } else {
            mykrut_core::unique_destination(folder, name)
        };
        free.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    /// A dialog asking for a name, opened with the name before its extension selected (all of a folder name).
    pub(crate) fn start_name_dialog(&mut self, dialog: Dialog, name: String, is_dir: bool) -> Task<Msg> {
        let stem = crate::dialogs::stem_chars(&name, is_dir);
        self.start_dialog(dialog, name);
        crate::dialogs::select_name(stem)
    }

    pub(crate) fn confirm_dialog(&mut self) -> Task<Msg> {
        let Some(dialog) = self.dialog.take() else {
            return Task::none();
        };
        self.mark_selections();
        match &dialog {
            Dialog::ConfirmEmptyTrash => return crate::actions::empty_trash_task(),
            Dialog::ConfirmClearRecent => return self.apply(Msg::Recent(crate::recent_edit::RecentMsg::Clear)),
            Dialog::ConfirmLeave => return self.leave_confirmed(),
            Dialog::MissingBookmark(path) => return self.apply(Msg::RemoveBookmark(path.clone())),
            Dialog::RenameBookmark(path) => {
                let path = path.clone();
                return self.rename_bookmark(&path);
            }
            Dialog::ConfirmOpen { files, folders } => {
                self.open_files(files);
                return self.open_in_tabs(folders.clone());
            }
            Dialog::RunScript(_) => {
                self.dialog = Some(dialog);
                return self.apply_script(&Msg::RunScript(crate::script_prompt::ScriptChoice::Run));
            }
            _ => {}
        }
        if let Dialog::ExtractPassword { archives, into, .. } = dialog {
            let password = std::mem::take(&mut self.dialog_text);
            return self.extract_task(archives, Some(password), into);
        }
        if dialog == Dialog::SelectPattern {
            let Some(pattern) = mykrut_core::NamePattern::parse(&self.dialog_text) else {
                // the dialog says what is wrong, with its button off
                self.dialog = Some(dialog);
                return Task::none();
            };
            let count = self.tab_mut().select_matching(&pattern);
            // the status bar counts what is selected anyway
            self.status_note = (count == 0).then(|| tr("No item matches").to_owned());
            return Task::none();
        }
        if dialog == Dialog::ConnectServer {
            let uri = self.dialog_text.trim().to_owned();
            if !crate::remote_uri::names_a_server(&uri) {
                self.dialog = Some(dialog);
                return Task::none();
            }
            self.dialog_text.clear();
            return self.apply_remote(Msg::RemoteOpen(uri));
        }
        if let Dialog::EditServer(uri) = &dialog {
            let name = std::mem::take(&mut self.dialog_text);
            self.servers.rename(uri, &name);
            self.save_servers();
            return Task::none();
        }
        if let Dialog::UnlockDevice { device, open_in, .. } = dialog {
            let password = std::mem::take(&mut self.dialog_text);
            self.unlock(device, open_in, password);
            return Task::none();
        }
        if let Dialog::ServerLogin(login) = dialog {
            let password = std::mem::take(&mut self.dialog_text);
            return self.apply_remote(Msg::Connect(Box::new(login.with_password(password))));
        }
        if let Dialog::Compress(paths) = dialog {
            // Recent and Starred show no folder of their own, so the archive goes beside the first item
            let beside = paths
                .first()
                .and_then(|p| p.parent())
                .filter(|_| self.tab().collection().is_some());
            let dir = beside.unwrap_or(&self.tab().current).to_path_buf();
            let name = self.dialog_text.trim().to_owned();
            let password = std::mem::take(&mut self.compress_password);
            self.compress_task(dir, name, paths, password);
            return Task::none();
        }
        if let Dialog::NewFolderWith(paths) = dialog {
            return self.confirm_new_folder_with(paths);
        }
        if let Dialog::BulkRename(paths) = dialog {
            let rule = self.bulk.rule(&self.dialog_text);
            return Task::run(move || match crate::bulk::apply(&paths, &rule) {
                Ok(ops) => Msg::Done {
                    note: crate::i18n::trn(ops.len() as u64, "Renamed {n} item", "Renamed {n} items", &[]),
                    op: Some(UndoOp::Batch(ops)),
                },
                Err(e) => Msg::Finished(Err(e)),
            });
        }
        if let Dialog::ConfirmDelete(paths) | Dialog::TrashFailed { paths, .. } = dialog {
            return self.start_delete(paths);
        }
        if self.name_hint(&dialog).is_some_and(crate::dialogs::NameHint::blocks) {
            // Enter in the field while the hint says the name cannot be used does what the disabled button does
            self.dialog = Some(dialog);
            return Task::none();
        }
        if let Dialog::Rename(path) = &dialog
            && path
                .file_name()
                .is_some_and(|own| own.to_string_lossy() == self.dialog_text)
        {
            // also a name that is not UTF-8, which the field cannot show as it is
            return Task::none();
        }
        let name = self.dialog_text.trim().to_owned();
        if let Err(e) = mykrut_core::validate_name(&name) {
            self.error = Some(crate::errors::file_op(&e));
            // the dialog stays open with the typed name, so it can be corrected
            self.dialog = Some(dialog);
            return Task::none();
        }
        let parent = self.tab().current.clone();
        Task::run(move || {
            if let Err(e) = crate::mock_chaos::gate("file operation") {
                return Msg::Finished(Err(e));
            }
            let result = match dialog {
                Dialog::NewFolder => block_on(mykrut_core::create_directory(&parent, &name))
                    .map(|path| (tr("Folder created").to_owned(), Some(UndoOp::Create { path }))),
                Dialog::NewFile => create_file(&parent, &name)
                    .map(|path| (tr("File created").to_owned(), Some(UndoOp::Create { path }))),
                Dialog::NewFromTemplate(template) => mykrut_core::templates::create_from(&template, &parent, &name)
                    .map(|path| (tr("Document created").to_owned(), Some(UndoOp::Create { path })))
                    .map_err(|e| format!("{name}: {}", crate::errors::io(&e))),
                Dialog::Rename(path) => block_on(mykrut_core::rename_in_place(&path, &name))
                    .map(|to| (tr("Renamed").to_owned(), Some(UndoOp::Rename { from: path, to }))),
                Dialog::ConfirmDelete(_)
                | Dialog::TrashFailed { .. }
                | Dialog::BulkRename(_)
                | Dialog::NewFolderWith(_)
                | Dialog::Compress(_)
                | Dialog::ServerLogin(_)
                | Dialog::ServerQuestion(_)
                | Dialog::ExtractPassword { .. }
                | Dialog::UnlockDevice { .. }
                | Dialog::MissingBookmark(_)
                | Dialog::RenameBookmark(_)
                | Dialog::ConnectServer
                | Dialog::SelectPattern
                | Dialog::EditServer(_)
                | Dialog::ConfirmEmptyTrash
                | Dialog::ConfirmClearRecent
                | Dialog::ConfirmLeave
                | Dialog::Network(_)
                | Dialog::TransferHistory
                | Dialog::About
                | Dialog::ConfirmOpen { .. }
                | Dialog::RunScript(_) => Ok((String::new(), None)),
            };
            match result {
                Ok((note, op)) => Msg::Done { note, op },
                Err(e) => Msg::Finished(Err(e)),
            }
        })
    }
}

impl FileManager {
    pub(crate) fn selected_archives(&self) -> Vec<PathBuf> {
        self.tab()
            .selected_entries()
            .iter()
            .filter(|e| crate::archive::is_archive_entry(e))
            .map(|e| e.path.clone())
            .collect()
    }
}

fn create_file(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let path = parent.join(name);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map(|_| path)
        .map_err(|e| format!("{name}: {}", crate::errors::io(&e)))
}

fn block_on<T>(future: impl std::future::Future<Output = Result<T, mykrut_core::FileOpError>>) -> Result<T, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(future).map_err(|e| crate::errors::file_op(&e))
}
