//! Archives being extracted or made: each runs on a worker and has an entry in the panel of the transfers, with how
//! far it is and a Cancel button, once it takes longer than a moment.

use std::path::{Path, PathBuf};

use mykrut_core::CancelFlag;
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    widgets::{button, column, muted, progress_bar, row},
};

use crate::{
    archive::{self, ExtractError},
    archive_run::Watch,
    i18n::{tr, trf, trn},
    model::{FileManager, Msg},
    notice::Ended,
    undo_op::UndoOp,
    view::fill,
};

#[derive(Clone, Debug, PartialEq)]
pub enum ArchiveMsg {
    /// The finished part of the job, from 0 to 1.
    Progress(u64, f32),
    Cancel(u64),
    /// The job is over, with the message that says how it ended.
    Ended(u64, Box<Msg>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveWork {
    Extract,
    Compress,
}

impl ArchiveWork {
    fn verb(self) -> &'static str {
        match self {
            Self::Extract => tr("Extracting"),
            Self::Compress => tr("Compressing"),
        }
    }

    const fn ended(self) -> Ended {
        match self {
            Self::Extract => Ended::Extract,
            Self::Compress => Ended::Compress,
        }
    }

    fn cancelled(self) -> String {
        match self {
            Self::Extract => tr("Extracting cancelled"),
            Self::Compress => tr("Compressing cancelled"),
        }
        .to_owned()
    }
}

pub struct ArchiveJob {
    id: u64,
    work: ArchiveWork,
    /// The archive, or how many there are.
    label: String,
    /// `None` until the job has run long enough to be shown.
    progress: Option<f32>,
    cancel: CancelFlag,
}

impl ArchiveJob {
    /// A job with no worker, for the screens registry.
    pub fn preview(work: ArchiveWork, label: String, percent: u8) -> Self {
        Self {
            id: 0,
            work,
            label,
            progress: Some(f32::from(percent) / 100.0),
            cancel: CancelFlag::new(),
        }
    }

    #[cfg(test)]
    pub fn id(&self) -> u64 {
        self.id
    }

    #[cfg(test)]
    pub fn shown(&self) -> bool {
        self.progress.is_some()
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

impl FileManager {
    /// Runs `job` on a thread of its own; it gets the watch that reports its progress and tells it to stop.
    fn start_archive_job(
        &mut self,
        work: ArchiveWork,
        label: String,
        job: impl FnOnce(&Watch<'_>) -> Msg + Send + 'static,
    ) {
        self.mark_selections();
        self.next_transfer_id += 1;
        let id = self.next_transfer_id;
        let cancel = CancelFlag::new();
        self.archive_jobs.push(ArchiveJob {
            id,
            work,
            label,
            progress: None,
            cancel: cancel.clone(),
        });
        let inbox = self.inbox.clone();
        std::thread::spawn(move || {
            let watch = Watch {
                cancel: &cancel,
                progress: &|done| inbox.send(Msg::Archive(ArchiveMsg::Progress(id, done))),
            };
            let end = job(&watch);
            // who pressed Cancel needs no notification that it stopped
            let end = if cancel.is_cancelled() {
                end
            } else {
                Msg::Notifying(work.ended(), Box::new(end))
            };
            inbox.send(Msg::Archive(ArchiveMsg::Ended(id, Box::new(end))));
        });
    }

    /// Extracts every archive into a folder of its own, next to it or inside `into`.
    pub(crate) fn extract_task(
        &mut self,
        archives: Vec<PathBuf>,
        password: Option<String>,
        into: Option<PathBuf>,
    ) -> Task<Msg> {
        let label = match archives.as_slice() {
            [] => return Task::none(),
            [only] => name_of(only),
            several => trn(several.len() as u64, "{n} archive", "{n} archives", &[]),
        };
        self.status_note = Some(tr("Extracting...").to_owned());
        self.start_archive_job(ArchiveWork::Extract, label, move |watch| {
            extract_all(&archives, password.as_deref(), into, watch)
        });
        Task::none()
    }

    /// Makes the archive `name` in `dir` of `items` of that folder.
    pub(crate) fn compress_task(&mut self, dir: PathBuf, name: String, items: Vec<PathBuf>, password: String) {
        self.status_note = Some(tr("Compressing...").to_owned());
        self.start_archive_job(ArchiveWork::Compress, name.clone(), move |watch| {
            if let Err(e) = crate::mock_chaos::gate("compress") {
                return Msg::Finished(Err(e));
            }
            match archive::compress(&dir, &name, &items, Some(&password), watch) {
                Ok(Some(path)) => Msg::Done {
                    note: tr("Archive created").to_owned(),
                    op: Some(UndoOp::Create { path }),
                },
                Ok(None) => Msg::Done {
                    note: ArchiveWork::Compress.cancelled(),
                    op: None,
                },
                Err(e) => Msg::Finished(Err(e)),
            }
        });
    }

    pub(crate) fn apply_archive(&mut self, msg: ArchiveMsg) -> Task<Msg> {
        match msg {
            ArchiveMsg::Progress(id, done) => {
                if let Some(job) = self.archive_jobs.iter_mut().find(|job| job.id == id) {
                    job.progress = Some(done);
                }
                Task::none()
            }
            ArchiveMsg::Cancel(id) => {
                if let Some(job) = self.archive_jobs.iter().find(|job| job.id == id) {
                    job.cancel.cancel();
                }
                Task::none()
            }
            ArchiveMsg::Ended(id, end) => {
                self.archive_jobs.retain(|job| job.id != id);
                self.apply(*end)
            }
        }
    }

    pub(crate) fn archive_entries(&self, cx: &ViewCx) -> impl Iterator<Item = Element<Msg>> {
        self.archive_jobs
            .iter()
            .filter_map(move |job| Some(archive_entry(cx, job, job.progress?)))
    }
}

fn archive_entry(cx: &ViewCx, job: &ArchiveJob, done: f32) -> Element<Msg> {
    let id = job.id;
    let key = |part: &str| format!("archive-{id}-{part}");
    let verb = job.work.verb();
    let stopping = job.cancel.is_cancelled();
    let percent = if stopping {
        tr("Stopping...").to_owned()
    } else {
        format!("{}%", (done * 100.0).round())
    };
    let head = row(
        cx,
        &key("head"),
        Space::Sm,
        [
            fill(
                muted(
                    &key("label"),
                    trf("{verb} {name}", &[("verb", verb), ("name", &job.label)]),
                )
                .ellipsis(),
            ),
            muted(&key("percent"), percent),
            button(cx, key("cancel"), tr("Cancel"))
                .secondary()
                .disabled(stopping)
                .on_press(Msg::Archive(ArchiveMsg::Cancel(id))),
        ],
    );
    column(
        cx,
        &format!("archive-{id}"),
        Space::Xs,
        [head, progress_bar(&key("bar"), verb, done)],
    )
}

/// Extracts every archive in turn; the first one that needs a password asks for it and the rest wait for it.
fn extract_all(archives: &[PathBuf], password: Option<&str>, into: Option<PathBuf>, watch: &Watch<'_>) -> Msg {
    if let Err(e) = crate::mock_chaos::gate("extract") {
        return Msg::Finished(Err(e));
    }
    let mut ops = Vec::new();
    for (i, archive) in archives.iter().enumerate() {
        let part = Watch {
            cancel: watch.cancel,
            progress: &|done| (watch.progress)((i as f32 + done) / archives.len() as f32),
        };
        let extracted = match into.as_deref().or_else(|| archive.parent()) {
            Some(dir) => archive::extract_into(archive, dir, password, &part),
            None => Err(ExtractError::Failed("archive has no parent folder".to_owned())),
        };
        match extracted {
            Ok(path) => ops.push(UndoOp::Create { path }),
            Err(ExtractError::NeedsPassword) => {
                return Msg::ExtractNeedsPassword {
                    archives: archives.iter().skip(i).cloned().collect(),
                    retry: password.is_some(),
                    into,
                };
            }
            Err(ExtractError::Failed(e)) => return Msg::Finished(Err(e)),
            Err(ExtractError::Cancelled) => {
                return Msg::Done {
                    note: ArchiveWork::Extract.cancelled(),
                    op: (!ops.is_empty()).then_some(UndoOp::Batch(ops)),
                };
            }
        }
    }
    Msg::Done {
        note: trn(ops.len() as u64, "Extracted {n} item", "Extracted {n} items", &[]),
        op: Some(UndoOp::Batch(ops)),
    }
}
