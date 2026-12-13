use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
};

use mykrut_core::copy_progress::{self, CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, Progress};
use zelazo::app::Inbox;

use crate::model::Msg;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgressView {
    pub current: PathBuf,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

impl From<Progress> for ProgressView {
    fn from(p: Progress) -> Self {
        Self {
            current: p.current,
            files_done: p.files_done,
            files_total: p.files_total,
            bytes_done: p.bytes_done,
            bytes_total: p.bytes_total,
        }
    }
}

impl ProgressView {
    pub fn fraction(&self) -> f32 {
        if self.bytes_total > 0 {
            self.bytes_done as f32 / self.bytes_total as f32
        } else if self.files_total > 0 {
            self.files_done as f32 / self.files_total as f32
        } else {
            0.0
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub succeeded: u64,
    pub skipped: u64,
    pub cancelled: bool,
    pub errors: Vec<String>,
    pub dests: Vec<(PathBuf, PathBuf)>,
}

impl From<CopyOutcome> for Summary {
    fn from(o: CopyOutcome) -> Self {
        Self {
            succeeded: o.succeeded,
            skipped: o.skipped,
            cancelled: o.cancelled,
            errors: o
                .errors
                .iter()
                .map(|e| format!("{}: {}", e.path.display(), e.message))
                .collect(),
            dests: o.dests,
        }
    }
}

/// What the "paste" would do: paths put aside by Copy or Cut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardJob {
    pub paths: Vec<PathBuf>,
    pub op: Op,
}

/// A copy or move running on a worker thread, as seen from the UI thread.
pub struct Transfer {
    pub op: Op,
    pub progress: ProgressView,
    pub conflict: Option<PathBuf>,
    pub paused: bool,
    cancel: CancelFlag,
    pause: PauseFlag,
    answers: Sender<(Conflict, bool)>,
}

impl Transfer {
    /// A transfer with no worker, for the screens registry.
    pub fn preview(op: Op, progress: ProgressView) -> Self {
        let (answers, _) = channel();
        Self {
            op,
            progress,
            conflict: None,
            paused: false,
            cancel: CancelFlag::new(),
            pause: PauseFlag::new(),
            answers,
        }
    }

    pub fn start(job: ClipboardJob, dest: PathBuf, inbox: Inbox<Msg>) -> Self {
        let cancel = CancelFlag::new();
        let pause = PauseFlag::new();
        let (answers, replies) = channel();
        let transfer = Self {
            op: job.op,
            progress: ProgressView::default(),
            conflict: None,
            paused: false,
            cancel: cancel.clone(),
            pause: pause.clone(),
            answers,
        };
        std::thread::spawn(move || work(&job, &dest, &cancel, &pause, &replies, &inbox));
        transfer
    }

    pub fn cancel(&mut self) {
        self.cancel.cancel();
        if self.conflict.take().is_some() {
            let _ = self.answers.send((Conflict::Cancel, false));
        }
    }

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        self.pause.set_paused(self.paused);
    }

    pub fn answer(&mut self, choice: Conflict, remember: bool) {
        if self.conflict.take().is_some() {
            let _ = self.answers.send((choice, remember));
        }
    }
}

fn work(
    job: &ClipboardJob,
    dest: &Path,
    cancel: &CancelFlag,
    pause: &PauseFlag,
    replies: &Receiver<(Conflict, bool)>,
    inbox: &Inbox<Msg>,
) {
    if let Err(e) = crate::mock_chaos::gate("copy") {
        inbox.send(Msg::TransferDone(Summary {
            errors: vec![e],
            ..Summary::default()
        }));
        return;
    }
    let mut remembered: Option<Conflict> = None;
    let sources = job.paths.clone();
    let op = job.op;
    let resolver = |existing: &Path| {
        // Pasting into the folder the items come from: the destination is the source itself.
        if sources.iter().any(|s| s == existing) {
            return if op == Op::Copy {
                Conflict::KeepBoth
            } else {
                Conflict::Skip
            };
        }
        if let Some(choice) = remembered {
            return choice;
        }
        inbox.send(Msg::TransferConflict(existing.to_path_buf()));
        match replies.recv() {
            Ok((choice, remember)) => {
                if remember {
                    remembered = Some(choice);
                }
                choice
            }
            Err(_) => Conflict::Cancel,
        }
    };
    let outcome = copy_progress::run_with(&job.paths, dest, job.op, cancel, pause, resolver, |p| {
        inbox.send(Msg::TransferProgress(p.into()));
    });
    inbox.send(Msg::TransferDone(outcome.into()));
}

pub fn summary_text(op: Op, summary: &Summary) -> String {
    let verb = if op == Op::Copy { "Copied" } else { "Moved" };
    let mut text = format!("{verb} {}", summary.succeeded);
    if summary.skipped > 0 {
        let _ = write!(text, ", skipped {}", summary.skipped);
    }
    if summary.cancelled {
        text.push_str(" (cancelled)");
    }
    if let Some(first) = summary.errors.first() {
        let _ = write!(text, ", {} failed: {first}", summary.errors.len());
    }
    text
}
