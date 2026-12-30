//! Runs the programs that make thumbnails, never longer than a limit: a broken or endless file can keep one busy for
//! ever.

use std::{
    io::Read,
    os::unix::process::{CommandExt, ExitStatusExt},
    process::{Child, Command, ExitStatus, Output, Stdio},
    time::{Duration, Instant},
};

/// A program still running after this long is stuck on its file.
pub(super) const TIME_LIMIT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(10);

fn start(command: &mut Command, stdout: Stdio) -> std::io::Result<Child> {
    command
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
}

fn wait(child: &mut Child, limit: Duration) -> std::io::Result<ExitStatus> {
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if started.elapsed() >= limit {
            // SAFETY: kill takes plain numbers; the group is that of the child, which was not waited for yet, so its
            // id cannot belong to anything else.
            unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
            child.wait()?;
            return Ok(ExitStatus::from_raw(libc::SIGKILL));
        }
        std::thread::sleep(POLL);
    }
}

/// Runs `command` and everything it starts for at most `limit`.
pub(super) fn run(command: &mut Command, limit: Duration) -> std::io::Result<ExitStatus> {
    wait(&mut start(command, Stdio::null())?, limit)
}

/// Like [`run`], with what the program writes to its output.
pub(super) fn output(command: &mut Command, limit: Duration) -> std::io::Result<Output> {
    let mut child = start(command, Stdio::piped())?;
    let pipe = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut read = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut read);
        }
        read
    });
    let status = wait(&mut child, limit)?;
    Ok(Output {
        status,
        stdout: reader.join().unwrap_or_default(),
        stderr: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stuck_program_is_stopped_with_what_it_started() {
        let mut stuck = Command::new("sh");
        stuck.args(["-c", "echo begun; sleep 600"]);
        let out = output(&mut stuck, Duration::from_millis(200)).unwrap();
        assert!(!out.status.success());
        assert_eq!(out.stdout, b"begun\n");
    }
}
