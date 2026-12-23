use std::path::{Path, PathBuf};

use zelazo::app::Task;

use crate::{
    i18n::tr,
    model::{Dialog, FileManager, Msg},
    notice::Ended,
    undo::UndoOp,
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
                let files: Vec<PathBuf> = many
                    .iter()
                    .filter_map(|r| self.tab().entry(*r))
                    .filter(|e| !e.is_dir())
                    .map(|e| e.path.clone())
                    .collect();
                if let Some(task) = self.chooser_opened_many(&files) {
                    return task;
                }
                if files.len() >= BULK_OPEN_CONFIRM_AT {
                    self.dialog = Some(Dialog::ConfirmOpen(files));
                } else {
                    self.open_files(&files);
                }
                Task::none()
            }
        }
    }

    pub(crate) fn trash_selected(&self) -> Task<Msg> {
        Self::trash_paths(self.tab().selected_paths())
    }

    pub(crate) fn trash_paths(paths: Vec<std::path::PathBuf>) -> Task<Msg> {
        if paths.is_empty() {
            return Task::none();
        }
        let note = crate::i18n::trn(
            paths.len() as u64,
            "{n} item moved to trash",
            "{n} items moved to trash",
            &[],
        );
        Task::run(move || {
            if let Err(e) = crate::mock_chaos::gate("trash") {
                return Msg::Finished(Err(e));
            }
            match mykrut_core::move_to_trash(&paths) {
                Ok(_) => Msg::Done {
                    note,
                    op: Some(UndoOp::Trash { paths }),
                },
                Err(e) => {
                    tracing::warn!(error = %e, "move to trash failed");
                    let (left, trashed) = paths.into_iter().partition(|p| p.symlink_metadata().is_ok());
                    Msg::TrashFailed(crate::trash_failed::TrashFailure {
                        left,
                        trashed,
                        why: crate::errors::file_op(&e),
                    })
                }
            }
        })
    }

    pub(crate) fn start_dialog(&mut self, dialog: Dialog, text: String) {
        self.menu = None;
        self.dialog = Some(dialog);
        self.dialog_text = text;
        self.password_shown = false;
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
        match &dialog {
            Dialog::ConfirmEmptyTrash => return crate::actions::empty_trash_task(),
            Dialog::MissingBookmark(path) => return self.apply(Msg::RemoveBookmark(path.clone())),
            Dialog::RenameBookmark(path) => {
                let path = path.clone();
                return self.rename_bookmark(&path);
            }
            Dialog::ConfirmOpen(paths) => {
                self.open_files(paths);
                return Task::none();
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
                self.error = Some(tr("Enter a pattern such as *.jpg").to_owned());
                return Task::none();
            };
            let count = self.tab_mut().select_matching(&pattern);
            self.status_note = Some(crate::i18n::trn(
                count as u64,
                "{n} matching item",
                "{n} matching items",
                &[],
            ));
            return Task::none();
        }
        if dialog == Dialog::ConnectServer {
            let uri = std::mem::take(&mut self.dialog_text).trim().to_owned();
            if !crate::remote::names_a_server(&uri) {
                self.error =
                    Some(tr("Enter an address such as sftp://host, smb://host/share or ftp://host").to_owned());
                return Task::none();
            }
            return self.apply_remote(Msg::RemoteOpen(uri));
        }
        if let Dialog::EditServer(uri) = &dialog {
            let name = std::mem::take(&mut self.dialog_text);
            self.servers.rename(uri, &name);
            self.save_servers();
            return Task::none();
        }
        if let Dialog::UnlockDevice { index, .. } = dialog {
            let password = std::mem::take(&mut self.dialog_text);
            return self.unlock_task(index, password);
        }
        if let Dialog::RemotePassword { uri, .. } = dialog {
            let password = std::mem::take(&mut self.dialog_text);
            return self.apply_remote(Msg::RemotePassword(uri, password));
        }
        if let Dialog::Compress(paths) = dialog {
            let (dir, name) = (self.tab().current.clone(), self.dialog_text.trim().to_owned());
            let password = std::mem::take(&mut self.compress_password);
            self.status_note = Some(tr("Compressing...").to_owned());
            return Task::run(move || {
                let end = if let Err(e) = crate::mock_chaos::gate("compress") {
                    Msg::Finished(Err(e))
                } else {
                    match crate::archive::compress(&dir, &name, &paths, Some(&password)) {
                        Ok(path) => Msg::Done {
                            note: tr("Archive created").to_owned(),
                            op: Some(UndoOp::Create { path }),
                        },
                        Err(e) => Msg::Finished(Err(e)),
                    }
                };
                Msg::Notifying(Ended::Compress, Box::new(end))
            });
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
                | Dialog::RemotePassword { .. }
                | Dialog::ExtractPassword { .. }
                | Dialog::UnlockDevice { .. }
                | Dialog::MissingBookmark(_)
                | Dialog::RenameBookmark(_)
                | Dialog::ConnectServer
                | Dialog::SelectPattern
                | Dialog::EditServer(_)
                | Dialog::ConfirmEmptyTrash
                | Dialog::Network(_)
                | Dialog::TransferHistory
                | Dialog::About
                | Dialog::ConfirmOpen(_)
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

    /// Extracts every archive into a folder of its own, next to it or inside `into`.
    pub(crate) fn extract_task(
        &mut self,
        archives: Vec<PathBuf>,
        password: Option<String>,
        into: Option<PathBuf>,
    ) -> Task<Msg> {
        if archives.is_empty() {
            return Task::none();
        }
        self.status_note = Some(tr("Extracting...").to_owned());
        Task::run(move || {
            Msg::Notifying(
                Ended::Extract,
                Box::new(extract_all(&archives, password.as_deref(), into)),
            )
        })
    }
}

/// Extracts every archive in turn; the first one that needs a password asks for it and the rest wait for it.
fn extract_all(archives: &[PathBuf], password: Option<&str>, into: Option<PathBuf>) -> Msg {
    if let Err(e) = crate::mock_chaos::gate("extract") {
        return Msg::Finished(Err(e));
    }
    let mut ops = Vec::new();
    for (i, archive) in archives.iter().enumerate() {
        let extracted = match &into {
            Some(dir) => crate::archive::extract_into(archive, dir, password),
            None => crate::archive::extract(archive, password),
        };
        match extracted {
            Ok(path) => ops.push(UndoOp::Create { path }),
            Err(crate::archive::ExtractError::NeedsPassword) => {
                return Msg::ExtractNeedsPassword {
                    archives: archives.iter().skip(i).cloned().collect(),
                    retry: password.is_some(),
                    into,
                };
            }
            Err(crate::archive::ExtractError::Failed(e)) => return Msg::Finished(Err(e)),
        }
    }
    Msg::Done {
        note: crate::i18n::trn(ops.len() as u64, "Extracted {n} item", "Extracted {n} items", &[]),
        op: Some(UndoOp::Batch(ops)),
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
