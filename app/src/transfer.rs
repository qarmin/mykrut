use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
};

use mykrut_core::{
    RateMeter,
    copy_progress::{self, CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, Progress},
};
use zelazo::app::Inbox;

use crate::{
    format_util::{human_duration, human_size},
    i18n::{tr, trf, trn},
    model::Msg,
    undo_op::Transferred,
};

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
    /// What an undo needs; `None` when nothing changed.
    pub undo: Option<Box<Transferred>>,
}

impl Summary {
    fn of(op: Op, o: CopyOutcome) -> Self {
        let transferred = Transferred {
            op,
            landed: o.dests.iter().map(|(_, dest)| dest.clone()).collect(),
            made: o.made,
            merged: o.merged,
            replaced: o.replaced,
        };
        let changed =
            !(transferred.made.is_empty() && transferred.merged.is_empty() && transferred.replaced.is_empty());
        Self {
            succeeded: o.succeeded,
            skipped: o.skipped,
            cancelled: o.cancelled,
            errors: o.errors.iter().map(crate::errors::copy).collect(),
            dests: o.dests,
            undo: changed.then(|| Box::new(transferred)),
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
    /// Tells this transfer's messages from those of the others running at the same time.
    pub id: u64,
    pub op: Op,
    /// What goes where, such as "3 items to Documents".
    pub label: String,
    pub progress: ProgressView,
    pub conflict: Option<PathBuf>,
    /// Size and time of the two items of the conflict asked about.
    pub sides: crate::conflict_sides::Sides,
    /// The name typed in the conflict dialog for "Rename", first a free name beside the existing item.
    pub rename_to: String,
    /// The field for that name is shown.
    pub renaming: bool,
    /// The next answer counts for all the conflicts after it.
    pub for_all: bool,
    /// Several items were picked, so more than one conflict may come.
    pub several: bool,
    pub paused: bool,
    pub meter: RateMeter,
    cancel: CancelFlag,
    pause: PauseFlag,
    answers: Sender<(Conflict, bool)>,
}

impl Transfer {
    /// A transfer with no worker, for the screens registry.
    pub fn preview(op: Op, progress: ProgressView) -> Self {
        let (answers, _) = channel();
        Self {
            id: 0,
            op,
            label: String::new(),
            progress,
            conflict: None,
            sides: crate::conflict_sides::Sides::default(),
            rename_to: String::new(),
            renaming: false,
            for_all: false,
            several: false,
            paused: false,
            meter: RateMeter::default(),
            cancel: CancelFlag::new(),
            pause: PauseFlag::new(),
            answers,
        }
    }

    pub fn start(id: u64, job: ClipboardJob, dest: PathBuf, inbox: Inbox<Msg>) -> Self {
        let cancel = CancelFlag::new();
        let pause = PauseFlag::new();
        let (answers, replies) = channel();
        let transfer = Self {
            id,
            op: job.op,
            label: label_of(&job.paths, &dest),
            progress: ProgressView::default(),
            conflict: None,
            sides: crate::conflict_sides::Sides::default(),
            rename_to: String::new(),
            renaming: false,
            for_all: false,
            several: job.paths.len() > 1,
            paused: false,
            meter: RateMeter::default(),
            cancel: cancel.clone(),
            pause: pause.clone(),
            answers,
        };
        std::thread::spawn(move || work(id, &job, &dest, &cancel, &pause, &replies, &inbox));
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
        self.meter.pause();
        self.pause.set_paused(self.paused);
    }

    pub fn advance(&mut self, progress: ProgressView) {
        if !self.paused {
            self.meter.sample(std::time::Instant::now(), progress.bytes_done);
        }
        self.progress = progress;
    }

    /// "12.3 MB/s, 2 min 5 s left" once a speed is known.
    pub fn speed_text(&self) -> Option<String> {
        if self.paused {
            return Some(tr("Paused").to_owned());
        }
        let speed = self.meter.bytes_per_second()?;
        let mut text = format!("{}/s", human_size(speed as u64));
        let remaining = self.progress.bytes_total.saturating_sub(self.progress.bytes_done);
        if let Some(left) = self.meter.time_left(remaining) {
            let _ = write!(text, ", {}", trf("{time} left", &[("time", &human_duration(left))]));
        }
        Some(text)
    }

    /// A conflict with `existing` waits for an answer; the rename field starts with a free name beside it.
    pub fn ask(&mut self, existing: PathBuf, sides: crate::conflict_sides::Sides) {
        let is_folder = sides.incoming.as_ref().is_some_and(|side| side.is_dir);
        self.sides = sides;
        self.renaming = false;
        self.rename_to = match (existing.parent(), existing.file_name()) {
            (Some(dir), Some(name)) if is_folder => mykrut_core::unique_folder_destination(dir, name),
            (Some(dir), Some(name)) => mykrut_core::unique_destination(dir, name),
            _ => PathBuf::new(),
        }
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.conflict = Some(existing);
    }

    pub fn answer(&mut self, choice: Conflict, remember: bool) {
        if self.conflict.take().is_some() {
            let _ = self.answers.send((choice, remember));
        }
    }
}

/// "notes.txt to Documents" for one item, "3 items to Documents" for more.
fn label_of(paths: &[PathBuf], dest: &Path) -> String {
    let name = |p: &Path| {
        p.file_name()
            .map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
    };
    let what = match paths {
        [one] => name(one),
        many => crate::tab_status::count_items(many.len()),
    };
    crate::i18n::trf("{what} to {folder}", &[("what", &what), ("folder", &name(dest))])
}

fn work(
    id: u64,
    job: &ClipboardJob,
    dest: &Path,
    cancel: &CancelFlag,
    pause: &PauseFlag,
    replies: &Receiver<(Conflict, bool)>,
    inbox: &Inbox<Msg>,
) {
    if let Err(e) = crate::mock_chaos::gate("copy") {
        inbox.send(Msg::TransferDone(
            id,
            Summary {
                errors: vec![e],
                ..Summary::default()
            },
        ));
        return;
    }
    let ask = |existing: &Path, incoming: Option<&Path>| {
        let sides = crate::conflict_sides::Sides::read(existing, incoming);
        inbox.send(Msg::TransferConflict(id, existing.to_path_buf(), Box::new(sides)));
        replies.recv().unwrap_or((Conflict::Cancel, false))
    };
    let placed = crate::folder_merge::place(&job.paths, dest, ask);
    if placed.cancelled {
        cancel.cancel();
    }
    let mut remembered: Option<Conflict> = None;
    let sources = &job.paths;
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
        // an answer given for a file is no leave to throw a whole folder away
        let takes_folder =
            |choice: &Conflict| *choice == Conflict::Overwrite && crate::conflict_sides::is_real_dir(existing);
        if let Some(choice) = remembered.as_ref().filter(|choice| !takes_folder(choice)) {
            return choice.clone();
        }
        let incoming = crate::conflict_sides::incoming_of(sources, dest, existing);
        let (choice, remember) = ask(existing, incoming.as_deref());
        if remember {
            remembered = Some(choice.clone());
        }
        choice
    };
    let report = |p: Progress| inbox.send(Msg::TransferProgress(id, p.into()));
    let mut outcome = copy_progress::run_named(&placed.paths, dest, &placed.names, op, cancel, pause, resolver, report);
    outcome.skipped += placed.skipped;
    inbox.send(Msg::TransferDone(id, Summary::of(op, outcome)));
}

/// Finished transfers the history keeps.
pub const HISTORY_LEN: usize = 20;

/// A finished copy or move, as the history lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub op: Op,
    /// What went where, such as "3 items to Documents".
    pub label: String,
    /// The outcome, such as "Copied 3, skipped 1".
    pub result: String,
    /// Cancelled or with failures.
    pub incomplete: bool,
    /// The first item written, which "Show" selects in its folder.
    pub first: Option<PathBuf>,
}

pub fn summary_text(op: Op, summary: &Summary) -> String {
    let (one, other) = if op == Op::Copy {
        ("Copied {n} item", "Copied {n} items")
    } else {
        ("Moved {n} item", "Moved {n} items")
    };
    let mut text = trn(summary.succeeded, one, other, &[]);
    if summary.skipped > 0 {
        text.push_str(", ");
        text.push_str(&trn(summary.skipped, "{n} skipped", "{n} skipped", &[]));
    }
    if summary.cancelled {
        text.push_str(", ");
        text.push_str(tr("cancelled"));
    }
    if let Some(first) = summary.errors.first() {
        text.push_str(", ");
        text.push_str(&trn(
            summary.errors.len() as u64,
            "{n} failed: {first}",
            "{n} failed: {first}",
            &[("first", first)],
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_line_shows_rate_and_time_left_or_that_it_is_paused() {
        let progress = ProgressView {
            bytes_done: 1_000_000,
            bytes_total: 31_000_000,
            ..ProgressView::default()
        };
        let mut transfer = Transfer::preview(Op::Copy, progress);
        assert_eq!(transfer.speed_text(), None);
        transfer.meter = RateMeter::with_speed(10_000_000.0);
        assert_eq!(transfer.speed_text().as_deref(), Some("9.54 MB/s, 3 s left"));
        transfer.toggle_pause();
        assert_eq!(transfer.speed_text().as_deref(), Some("Paused"));
    }

    #[test]
    fn the_label_names_one_item_or_counts_several() {
        let dest = Path::new("/home/u/Documents");
        assert_eq!(
            label_of(&[PathBuf::from("/a/notes.txt")], dest),
            "notes.txt to Documents"
        );
        assert_eq!(
            label_of(&[PathBuf::from("/a/x"), PathBuf::from("/a/y")], dest),
            "2 items to Documents"
        );
    }
}
