//! Runs the program behind an archive operation (`7z` or `tar`): how far it is, stopping it, and what it said.

use std::{
    fs::File,
    io::{Read, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use mykrut_core::CancelFlag;

/// Makes `7z` write its percentage to stdout.
pub const SEVEN_ZIP_PROGRESS: &str = "-bsp1";
/// `tar` names every this many records it wrote.
const CHECKPOINT: u64 = 100;
/// The size of one record of `tar`.
const RECORD: u64 = 10_240;
const CHECKPOINT_PREFIX: &str = "tar: ";
const POLL: Duration = Duration::from_millis(40);
/// Nothing is reported before this, so a small archive does not flash a progress bar.
const QUIET_START: Duration = Duration::from_millis(300);
/// What a program told to stop gets to tidy up its unfinished file.
const GRACE: Duration = Duration::from_secs(2);
const CHUNK: usize = 64 << 10;
/// The beginning and the end of the output are kept, each at most this long: the questions and the errors are there.
const KEPT_OUTPUT: usize = 16 << 10;
const WHOLE: f32 = 1000.0;

/// Looks after an operation from the outside.
pub struct Watch<'a> {
    pub cancel: &'a CancelFlag,
    /// Gets the finished part, from 0 to 1.
    pub progress: &'a dyn Fn(f32),
}

pub enum Input<'a> {
    /// Written at once, for the passwords `7z` asks for.
    Text(String),
    /// An archive `tar` reads from its standard input, so how much of it was read tells how far it is.
    File(&'a Path),
}

pub enum Failure {
    Cancelled,
    Start(std::io::Error),
    /// The program ended with an error.
    Exit {
        /// The beginning and the end of what it wrote.
        output: String,
        /// The first line of its error output.
        reason: String,
    },
}

/// The finished part in thousandths, written by the threads that read and feed the program.
#[derive(Default)]
struct Meter(AtomicU32);

impl Meter {
    fn set(&self, done: f64) {
        self.0
            .store((done.clamp(0.0, 1.0) * f64::from(WHOLE)) as u32, Ordering::Relaxed);
    }

    fn get(&self) -> f32 {
        self.0.load(Ordering::Relaxed) as f32 / WHOLE
    }
}

/// The options that make `tar -c` tell how much it wrote, for [`run`] with the size of the input.
pub fn checkpoints() -> [String; 2] {
    [
        format!("--checkpoint={CHECKPOINT}"),
        "--checkpoint-action=echo=%u".to_owned(),
    ]
}

/// The option for the compression `archive` starts with: `tar` finds it out by itself only when it opens the file.
pub fn tar_compression(archive: &Path) -> Option<&'static str> {
    let mut head = Vec::new();
    File::open(archive).ok()?.take(6).read_to_end(&mut head).ok()?;
    match head.as_slice() {
        [0x1f, 0x8b, ..] => Some("--gzip"),
        [b'B', b'Z', b'h', ..] => Some("--bzip2"),
        [0xfd, b'7', b'z', b'X', b'Z', 0] => Some("--xz"),
        [0x28, 0xb5, 0x2f, 0xfd, ..] => Some("--zstd"),
        _ => None,
    }
}

/// Runs `command` to its end or until `watch` cancels it; `tar_bytes` is the size of what `tar` packs.
pub fn run(command: &mut Command, input: Input<'_>, tar_bytes: Option<u64>, watch: &Watch<'_>) -> Result<(), Failure> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(Failure::Start)?;
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let meter = Meter::default();
    let (ended, said, errors) = std::thread::scope(|scope| {
        let meter = &meter;
        scope.spawn(move || {
            if let Some(stdin) = stdin {
                // a program that ends early closes its side, which is no error of ours
                let _ = feed(stdin, input, meter);
            }
        });
        let said = scope.spawn(move || {
            let mut percent = Percent::default();
            stdout.map_or_else(String::new, |out| listen(out, |bytes| percent.read(bytes, meter)))
        });
        let errors = scope.spawn(move || {
            let mut line = Vec::new();
            stderr.map_or_else(String::new, |err| {
                listen(err, |bytes| {
                    if let Some(total) = tar_bytes {
                        read_checkpoints(bytes, &mut line, total, meter);
                    }
                })
            })
        });
        let ended = wait(&mut child, meter, watch);
        (
            ended,
            said.join().unwrap_or_default(),
            errors.join().unwrap_or_default(),
        )
    });
    match ended {
        Err(e) => Err(Failure::Start(e)),
        Ok(None) => Err(Failure::Cancelled),
        Ok(Some(status)) if status.success() => Ok(()),
        Ok(Some(_)) => Err(Failure::Exit {
            reason: errors
                .lines()
                .find(|line| !line.trim().is_empty() && checkpoint(line).is_none())
                .unwrap_or("failed")
                .to_owned(),
            output: said + &errors,
        }),
    }
}

/// `None` when it was cancelled.
fn wait(child: &mut Child, meter: &Meter, watch: &Watch<'_>) -> std::io::Result<Option<ExitStatus>> {
    let started = Instant::now();
    let mut told = None;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if watch.cancel.is_cancelled() {
            stop(child)?;
            return Ok(None);
        }
        let done = meter.get();
        if started.elapsed() >= QUIET_START && told != Some(done) {
            (watch.progress)(done);
            told = Some(done);
        }
        std::thread::sleep(POLL);
    }
}

/// Ends the program and those it started (`tar` runs the compressor), first asking so that `7z` removes its file.
fn stop(child: &mut Child) -> std::io::Result<()> {
    let group = -(child.id() as i32);
    let asked = Instant::now();
    // SAFETY: kill takes plain numbers; the group is that of the child, which was not waited for yet, so its id cannot
    // belong to anything else.
    unsafe { libc::kill(group, libc::SIGTERM) };
    while child.try_wait()?.is_none() {
        if asked.elapsed() >= GRACE {
            // SAFETY: as above.
            unsafe { libc::kill(group, libc::SIGKILL) };
            child.wait()?;
            break;
        }
        std::thread::sleep(POLL);
    }
    Ok(())
}

fn feed(mut stdin: impl Write, input: Input<'_>, meter: &Meter) -> std::io::Result<()> {
    let path = match input {
        Input::Text(text) => return stdin.write_all(text.as_bytes()),
        Input::File(path) => path,
    };
    let mut file = File::open(path)?;
    let total = file.metadata()?.len().max(1) as f64;
    let mut chunk = vec![0; CHUNK];
    let mut sent = 0_u64;
    loop {
        let read = file.read(&mut chunk)?;
        let Some(bytes) = chunk.get(..read).filter(|bytes| !bytes.is_empty()) else {
            return Ok(());
        };
        stdin.write_all(bytes)?;
        sent += read as u64;
        meter.set(sent as f64 / total);
    }
}

/// Reads to the end, showing every piece to `look`; the beginning and the end of the text.
fn listen(mut from: impl Read, mut look: impl FnMut(&[u8])) -> String {
    let mut chunk = vec![0; 4096];
    let (mut head, mut tail) = (Vec::new(), Vec::new());
    while let Ok(read @ 1..) = from.read(&mut chunk) {
        let Some(bytes) = chunk.get(..read) else { break };
        look(bytes);
        if head.len() < KEPT_OUTPUT {
            head.extend_from_slice(bytes);
        } else {
            tail.extend_from_slice(bytes);
            let surplus = tail.len().saturating_sub(KEPT_OUTPUT);
            tail.drain(..surplus);
        }
    }
    head.append(&mut tail);
    String::from_utf8_lossy(&head).into_owned()
}

/// Finds the percentages of `7z`: ` 45% 3 + name`, each written over the last one with backspaces. A `%` in a name is
/// not one of them, since only spaces stand before a percentage.
#[derive(Default)]
struct Percent {
    number: Option<u32>,
    in_text: bool,
}

impl Percent {
    fn read(&mut self, bytes: &[u8], meter: &Meter) {
        for &byte in bytes {
            match byte {
                b'\x08' | b'\r' | b'\n' => *self = Self::default(),
                _ if self.in_text => {}
                b' ' if self.number.is_none() => {}
                b'0'..=b'9' => {
                    let digit = u32::from(byte - b'0');
                    self.number = Some(self.number.unwrap_or_default().saturating_mul(10).saturating_add(digit));
                }
                b'%' => {
                    if let Some(percent) = self.number.filter(|n| *n <= 100) {
                        meter.set(f64::from(percent) / 100.0);
                    }
                    self.in_text = true;
                }
                _ => self.in_text = true,
            }
        }
    }
}

/// The records named by a line of [`checkpoints`].
fn checkpoint(line: &str) -> Option<u64> {
    line.strip_prefix(CHECKPOINT_PREFIX)?.trim().parse().ok()
}

fn read_checkpoints(bytes: &[u8], line: &mut Vec<u8>, total: u64, meter: &Meter) {
    for &byte in bytes {
        if byte != b'\n' {
            line.push(byte);
            continue;
        }
        if let Some(records) = std::str::from_utf8(line).ok().and_then(checkpoint) {
            meter.set((records * RECORD) as f64 / total.max(1) as f64);
        }
        line.clear();
    }
}

/// The size of the files among `items` and in them, which is about what `tar` writes before it compresses.
pub fn size_of(dir: &Path, items: &[&Path], cancel: &CancelFlag) -> u64 {
    items
        .iter()
        .map(|item| {
            let path = dir.join(item);
            match path.symlink_metadata() {
                Ok(meta) if meta.is_dir() => mykrut_core::deep_count(&path, cancel, |_| {}).bytes,
                Ok(meta) => meta.len(),
                Err(_) => 0,
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn watched(command: &mut Command, input: Input<'_>, tar_bytes: Option<u64>) -> (Result<(), Failure>, Vec<f32>) {
        let seen = RefCell::new(Vec::new());
        let progress = |done| seen.borrow_mut().push(done);
        let result = run(
            command,
            input,
            tar_bytes,
            &Watch {
                cancel: &CancelFlag::new(),
                progress: &progress,
            },
        );
        (result, seen.into_inner())
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.arg("-c").arg(script);
        command
    }

    #[test]
    fn a_percentage_is_found_across_pieces_and_a_name_with_one_is_not() {
        let meter = Meter::default();
        let mut percent = Percent::default();
        percent.read(b"4 files, 100% sure\n  0%\x08\x08\x08\x08 1", &meter);
        assert_eq!(meter.get(), 0.0);
        percent.read(b"6% 4 + 99% of all.txt", &meter);
        assert_eq!(meter.get(), 0.16);
        percent.read(b"\x08\x08    \x08\x08100%", &meter);
        assert_eq!(meter.get(), 1.0);
    }

    /// Runs `script` followed by a pause that lasts until `expected` was reported, so a busy machine cannot miss it.
    fn paused_until(
        expected: f32,
        script: &str,
        after: &str,
        input: Input<'_>,
        tar_bytes: Option<u64>,
    ) -> Result<(), Failure> {
        let dir = crate::tests::fixture("archive-progress");
        let seen = dir.join("seen");
        let progress = |done| {
            if done >= expected {
                std::fs::write(&seen, b"").unwrap();
            }
        };
        let pause = "for _ in $(seq 400); do [ -e \"$SEEN\" ] && break; sleep 0.05; done";
        let mut command = shell(&format!("{script}; {pause}; {after}"));
        let result = run(
            command.env("SEEN", &seen),
            input,
            tar_bytes,
            &Watch {
                cancel: &CancelFlag::new(),
                progress: &progress,
            },
        );
        assert!(seen.exists(), "{expected} was never reported");
        std::fs::remove_dir_all(&dir).unwrap();
        result
    }

    #[test]
    fn progress_comes_from_the_percentage_the_records_and_the_part_of_the_file_read() {
        let text = || Input::Text(String::new());
        let result = paused_until(0.41, "printf ' 40%% 1 + a\\b\\b 41%%'", "true", text(), None);
        assert!(result.is_ok());

        let result = paused_until(
            0.5,
            "echo 'tar: 50' >&2",
            "echo 'tar: a: gone' >&2; exit 2",
            text(),
            Some(100 * RECORD),
        );
        assert!(matches!(result, Err(Failure::Exit { reason, .. }) if reason == "tar: a: gone"));

        let file = Input::File(Path::new("Cargo.toml"));
        assert!(paused_until(1.0, "cat > /dev/null", "true", file, None).is_ok());
    }

    #[test]
    fn a_short_run_reports_nothing_and_a_cancelled_one_ends_with_all_it_started() {
        let (result, seen) = watched(&mut shell("true"), Input::Text(String::new()), None);
        assert!(result.is_ok() && seen.is_empty());

        let cancel = CancelFlag::new();
        let started = Instant::now();
        let stop_at_once = |_| cancel.cancel();
        let result = run(
            &mut shell("sleep 30 | cat"),
            Input::Text(String::new()),
            None,
            &Watch {
                cancel: &cancel,
                progress: &stop_at_once,
            },
        );
        assert!(matches!(result, Err(Failure::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    }
}
