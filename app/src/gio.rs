//! Runs `gio` of glib, the way to gvfs: always with a time limit, since a server that does not answer never ends it, and
//! in the C locale, so what it asks and reports can be told apart in every language of the user.

use std::{
    io::Read,
    process::{Child, Command, Output, Stdio},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use zelazo::app::Inbox;

use crate::{
    device_error::DeviceError,
    model::{FileManager, Msg},
};

const POLL: Duration = Duration::from_millis(20);
/// Questions gvfs answers from what it knows.
pub const LOCAL_LIMIT: Duration = Duration::from_secs(15);
/// Whatever waits for a server or a phone; ssh gives up by itself after about 40 s.
pub const SERVER_LIMIT: Duration = Duration::from_secs(90);

pub fn command() -> Command {
    let mut command = Command::new("gio");
    command.env("LC_ALL", "C.UTF-8").env_remove("LANGUAGE");
    command
}

/// A child process that does not outlive its owner.
pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn read_all(pipe: Option<impl Read + Send + 'static>) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut read = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut read);
        }
        read
    })
}

fn output_of(mut command: Command, limit: Duration) -> Result<Output, DeviceError> {
    let deadline = Instant::now() + limit;
    let mut child = Running(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| DeviceError::from_gio_start(&e))?,
    );
    let (stdout, stderr) = (read_all(child.0.stdout.take()), read_all(child.0.stderr.take()));
    let status = loop {
        if let Some(status) = child.0.try_wait().map_err(|e| DeviceError::from_gio_start(&e))? {
            break status;
        }
        if Instant::now() >= deadline {
            return Err(DeviceError::TimedOut);
        }
        std::thread::sleep(POLL);
    };
    Ok(Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

pub fn output(args: &[&str], limit: Duration) -> Result<Output, DeviceError> {
    let mut command = command();
    command.args(args);
    output_of(command, limit)
}

impl FileManager {
    /// Work that waits for a server or a device runs on a thread of its own: the few of the pool list folders and make
    /// thumbnails, and must not all be waiting.
    pub(crate) fn run_waiting(&self, work: impl FnOnce() -> Msg + Send + 'static) {
        let inbox: Inbox<Msg> = self.inbox.clone();
        std::thread::spawn(move || inbox.send(work()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_never_ends_is_stopped_at_the_limit() {
        let mut endless = Command::new("sleep");
        endless.arg("600");
        let started = Instant::now();
        assert_eq!(
            output_of(endless, Duration::from_millis(100)).err(),
            Some(DeviceError::TimedOut)
        );
        assert!(started.elapsed() < Duration::from_secs(60));
    }

    #[test]
    fn much_output_is_read_while_the_program_runs() {
        let mut much = Command::new("sh");
        much.args(["-c", "head -c 300000 /dev/zero; echo no >&2; exit 3"]);
        let out = output_of(much, Duration::from_secs(60)).unwrap();
        assert_eq!((out.stdout.len(), out.stderr.as_slice()), (300_000, b"no\n".as_slice()));
        assert_eq!(out.status.code(), Some(3));
    }
}
