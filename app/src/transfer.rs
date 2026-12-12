use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use mykrut_core::copy_progress::{self, CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, Progress};
use zelazo::app::Inbox;

use crate::model::Msg;

#[derive(Clone, Debug, Default, PartialEq)]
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

#[derive(Clone, Debug, Default, PartialEq)]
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
#[derive(Clone, Debug, PartialEq)]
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
        text.push_str(&format!(", skipped {}", summary.skipped));
    }
    if summary.cancelled {
        text.push_str(" (cancelled)");
    }
    if let Some(first) = summary.errors.first() {
        text.push_str(&format!(", {} failed: {first}", summary.errors.len()));
    }
    text
}

/// Paths pasted from text: absolute paths or `file://` URIs, one per line.
pub fn parse_clipboard_paths(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter_map(|line| {
            let path = match line.strip_prefix("file://") {
                Some(uri) => PathBuf::from(percent_decode(uri)),
                None => PathBuf::from(line),
            };
            (path.is_absolute() && path.exists()).then_some(path)
        })
        .collect()
}

pub fn path_to_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b, hex) {
            (b'%', Some(value)) => {
                out.push(value);
                i += 3;
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_round_trips_special_characters() {
        let dir = std::env::temp_dir().join(format!("mykrut uri %test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = format!("{}\n/nonexistent/zzz", path_to_uri(&dir));
        assert_eq!(parse_clipboard_paths(&text), vec![dir.clone()]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
