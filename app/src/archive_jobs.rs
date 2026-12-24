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

    pub fn id(&self) -> u64 {
        self.id
    }

    #[cfg(test)]
    pub fn shown(&self) -> bool {
        self.progress.is_some()
    }
}

/// How a job ended, with what is to be told ahead of that.
struct JobEnd {
    before: Vec<Msg>,
    end: Msg,
}

impl From<Msg> for JobEnd {
    fn from(end: Msg) -> Self {
        Self {
            before: Vec::new(),
            end,
        }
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
        job: impl FnOnce(&Watch<'_>) -> JobEnd + Send + 'static,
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
            let JobEnd { before, end } = job(&watch);
            for part in before {
                inbox.send(part);
            }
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
                return Msg::Finished(Err(e)).into();
            }
            let end = match archive::compress(&dir, &name, &items, Some(&password), watch) {
                Ok(Some(path)) => Msg::Done {
                    note: tr("Archive created").to_owned(),
                    op: Some(UndoOp::Create { path }),
                },
                Ok(None) => Msg::Done {
                    note: ArchiveWork::Compress.cancelled(),
                    op: None,
                },
                Err(e) => Msg::Finished(Err(e)),
            };
            end.into()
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

/// Extracts every archive in turn, also after one that failed; those that need a password ask for it at the end.
fn extract_all(archives: &[PathBuf], password: Option<&str>, into: Option<PathBuf>, watch: &Watch<'_>) -> JobEnd {
    if let Err(e) = crate::mock_chaos::gate("extract") {
        return JobEnd::from(Msg::Finished(Err(e)));
    }
    let (mut ops, mut locked, mut errors) = (Vec::new(), Vec::new(), Vec::new());
    let mut cancelled = false;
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
            Err(ExtractError::NeedsPassword) => locked.push(archive.clone()),
            Err(ExtractError::Failed(e)) => errors.push(match archives {
                [_] => e,
                _ => format!("{}: {e}", name_of(archive)),
            }),
            Err(ExtractError::Cancelled) => {
                cancelled = true;
                break;
            }
        }
    }
    let extracted = ops.len() as u64;
    let done = (!ops.is_empty()).then_some(UndoOp::Batch(ops));
    let error = errors.first().map(|first| match errors.len() as u64 - 1 {
        0 => first.clone(),
        more => trn(
            more,
            "{first} (and {n} more error)",
            "{first} (and {n} more errors)",
            &[("first", first)],
        ),
    });
    if cancelled {
        return JobEnd::from(Msg::Done {
            note: ArchiveWork::Extract.cancelled(),
            op: done,
        });
    }
    let ask = (!locked.is_empty()).then(|| Msg::ExtractNeedsPassword {
        archives: locked,
        retry: password.is_some(),
        into,
    });
    match (ask, error) {
        (None, None) => JobEnd::from(Msg::Done {
            note: trn(extracted, "Extracted {n} item", "Extracted {n} items", &[]),
            op: done,
        }),
        (None, Some(error)) => JobEnd {
            before: done.map(Msg::Recorded).into_iter().collect(),
            end: Msg::Finished(Err(error)),
        },
        (Some(ask), error) => {
            let told = error.map(|error| Msg::Finished(Err(error)));
            // the files that came are listed also when nothing failed
            let listed = done.is_some().then_some(Msg::Refresh).filter(|_| told.is_none());
            JobEnd {
                before: done.map(Msg::Recorded).into_iter().chain(told).chain(listed).collect(),
                end: ask,
            }
        }
    }
}
