//! Launching things outside the process: a terminal in a folder, a root instance through pkexec and runnable
//! executables. Every entry point refuses in mock mode.

use std::{
    ffi::OsStr,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
};

#[cfg(not(test))]
use tracing::error;
use tracing::{info, warn};

use crate::i18n::tr;

const TERMINAL_CANDIDATES: &[&str] = &[
    "x-terminal-emulator",
    "gnome-terminal",
    "konsole",
    "alacritty",
    "kitty",
    "wezterm",
    "tilix",
    "xfce4-terminal",
    "lxterminal",
    "terminator",
    "foot",
    "xterm",
];

/// `$TERMINAL` first, then the usual emulators.
pub fn terminal_candidates(custom: Option<&str>) -> Vec<String> {
    custom
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .into_iter()
        .chain(TERMINAL_CANDIDATES.iter().copied())
        .map(str::to_owned)
        .collect()
}

/// Why nothing was started, told in the window.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("mock mode starts no programs")]
    MockMode,
    #[error("the command is empty")]
    NoProgram,
    #[error("no terminal program was found")]
    NoTerminal,
    #[error("pkexec is missing, install polkit")]
    NoPolkit,
    #[error("{program}: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
}

impl StartError {
    pub fn text(&self) -> String {
        match self {
            Self::MockMode => tr("mock mode starts no programs").to_owned(),
            Self::NoProgram => tr("the command is empty").to_owned(),
            Self::NoTerminal => tr("no terminal program was found").to_owned(),
            Self::NoPolkit => tr("pkexec is missing, install polkit").to_owned(),
            Self::Spawn { .. } => self.to_string(),
        }
    }
}

/// Starts `command` with its input and output closed. A thread waits for it, so it leaves no zombie behind.
pub fn start(command: Command) -> Result<(), StartError> {
    start_told(command, |_| {})
}

/// Like [`start`]; `ended` is told how it ended, on another thread.
fn start_told(mut command: Command, ended: impl FnOnce(ExitStatus) + Send + 'static) -> Result<(), StartError> {
    let name = command.get_program().to_string_lossy().into_owned();
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(|source| {
        warn!(command = name, error = %source, "did not start");
        StartError::Spawn {
            program: name.clone(),
            source,
        }
    })?;
    std::thread::spawn(move || match child.wait() {
        Ok(status) => {
            if !status.success() {
                warn!(command = name, %status, "command failed");
            }
            ended(status);
        }
        Err(e) => warn!(command = name, error = %e, "command wait failed"),
    });
    Ok(())
}

fn refuse_in_mock(what: &str) -> bool {
    let mock = crate::mock::is_mock();
    if mock {
        info!("MOCK mode: not {what}");
    }
    mock
}

pub fn open_terminal(dir: &Path) -> Result<(), StartError> {
    if refuse_in_mock("opening a terminal") {
        return Ok(());
    }
    #[cfg(test)]
    return record(Launch::Terminal, dir);
    #[cfg(not(test))]
    first_terminal(|terminal| {
        let mut command = Command::new(terminal);
        command.current_dir(dir);
        command
    })
}

/// Starts what `command` makes of the first terminal emulator that is installed.
fn first_terminal(command: impl Fn(&str) -> Command) -> Result<(), StartError> {
    let custom = std::env::var("TERMINAL").ok();
    for terminal in terminal_candidates(custom.as_deref()) {
        match start(command(&terminal)) {
            Err(StartError::Spawn { source, .. }) if source.kind() == ErrorKind::NotFound => {}
            started => return started,
        }
    }
    Err(StartError::NoTerminal)
}

/// The path `current_exe()` gives once the binary on disk was replaced ends in " (deleted)".
fn sanitize_exe(exe: PathBuf) -> PathBuf {
    let text = exe.to_string_lossy();
    match text.strip_suffix(" (deleted)") {
        Some(stripped) => PathBuf::from(stripped),
        None => exe,
    }
}

#[cfg(test)]
thread_local! {
    /// What `open_as_root` would have opened.
    pub static OPENED_AS_ROOT: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Starts this program again as root through polkit, on `dir`.
pub fn open_as_root(dir: &Path) -> Result<(), StartError> {
    if refuse_in_mock("starting a root instance") {
        return Ok(());
    }
    #[cfg(test)]
    let started = {
        OPENED_AS_ROOT.with(|opened| opened.borrow_mut().push(dir.to_path_buf()));
        NEXT_START_FAILS.take().map_or(Ok(()), Err)
    };
    #[cfg(not(test))]
    let started = root_instance(dir).and_then(start);
    started.map_err(|e| match e {
        StartError::Spawn { source, .. } if source.kind() == ErrorKind::NotFound => StartError::NoPolkit,
        other => other,
    })
}

/// pkexec drops most of the environment, so the variables the display connection needs are passed through `env`.
#[cfg(not(test))]
fn root_instance(dir: &Path) -> Result<Command, StartError> {
    let own = std::env::current_exe().map_err(|source| StartError::Spawn {
        program: env!("CARGO_PKG_NAME").to_owned(),
        source,
    })?;
    let mut command = Command::new("pkexec");
    command.arg("env");
    for name in ["DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR"] {
        command.arg(format!("{name}={}", std::env::var(name).unwrap_or_default()));
    }
    command.arg(sanitize_exe(own)).arg(dir);
    Ok(command)
}

#[cfg(test)]
thread_local! {
    /// What `open_window` and `open_window_for` would have opened: tests never start a process.
    pub static OPENED_WINDOWS: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Opens `dir` in a new window, a separate process of this program (shared state goes through the settings files and
/// the system clipboard). False when it could not start or in mock mode.
pub fn open_window(dir: &Path) -> bool {
    new_window(&[dir.as_os_str()])
}

/// Opens a new window that shows `request`.
pub fn open_window_for(request: &crate::show_request::ShowRequest) -> bool {
    // an address of another program must not be read as an option
    let targets = request.targets.iter().filter(|t| !t.starts_with('-'));
    let args: Vec<&OsStr> = request
        .kind
        .option()
        .into_iter()
        .chain(targets.map(String::as_str))
        .map(OsStr::new)
        .collect();
    new_window(&args)
}

fn new_window(args: &[&OsStr]) -> bool {
    if refuse_in_mock("opening a new window") {
        return false;
    }
    #[cfg(test)]
    {
        OPENED_WINDOWS.with(|opened| opened.borrow_mut().extend(args.iter().map(PathBuf::from)));
        true
    }
    #[cfg(not(test))]
    {
        crate::write_later::flush();
        let Ok(exe) = std::env::current_exe() else {
            error!("cannot resolve the executable for a new window");
            return false;
        };
        match Command::new(sanitize_exe(exe))
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(_) => {
                info!(?args, "new window started");
                true
            }
            Err(e) => {
                error!(error = %e, "new window failed");
                false
            }
        }
    }
}

/// What kind of program a file with an executable bit is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runnable {
    Binary,
    /// A text file starting with a shebang; Nautilus and Nemo ask before running these.
    Script,
}

/// A regular file with an executable bit that starts with the ELF magic or a shebang; the magic check keeps data files
/// that merely carry the bit (FAT and NTFS mounts mark everything) from being run.
pub fn runnable(path: &Path) -> Option<Runnable> {
    use std::{io::Read, os::unix::fs::PermissionsExt};

    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
        return None;
    }
    let mut head = [0u8; 4];
    let read = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).ok()?;
    let head = head.get(..read).unwrap_or_default();
    if head.starts_with(b"\x7fELF") {
        Some(Runnable::Binary)
    } else if head.starts_with(b"#!") {
        Some(Runnable::Script)
    } else {
        None
    }
}

/// How a file was handed to the outside, as recorded by tests instead of starting a process.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Launch {
    Default,
    Run,
    Terminal,
}

#[cfg(test)]
thread_local! {
    pub static LAUNCHED: std::cell::RefCell<Vec<(Launch, PathBuf)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
thread_local! {
    /// What the next recorded start ends with instead of success.
    pub static NEXT_START_FAILS: std::cell::Cell<Option<StartError>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn record(launch: Launch, path: &Path) -> Result<(), StartError> {
    LAUNCHED.with(|launched| launched.borrow_mut().push((launch, path.to_path_buf())));
    NEXT_START_FAILS.take().map_or(Ok(()), Err)
}

/// The codes `xdg-open` gives for a missing file, a missing tool and an action that failed. The others may come from
/// the application itself, which it runs in place under some desktops.
#[cfg(not(test))]
const OPEN_FAILED_CODES: [i32; 3] = [2, 3, 4];

/// Hands the file to the desktop's default handler, also when it is executable (a script shown in a text editor).
/// `failed` is called on another thread when the desktop finds nothing to open it with.
pub fn open_default(path: &Path, failed: impl FnOnce() + Send + 'static) -> Result<(), StartError> {
    if refuse_in_mock("opening") {
        return Ok(());
    }
    #[cfg(test)]
    {
        drop(failed);
        record(Launch::Default, path)
    }
    #[cfg(not(test))]
    {
        let mut command = Command::new("xdg-open");
        command.arg(path);
        start_told(command, |status| {
            if status.code().is_some_and(|code| OPEN_FAILED_CODES.contains(&code)) {
                failed();
            }
        })
    }
}

/// Runs the program in its own folder.
pub fn run_executable(path: &Path) -> Result<(), StartError> {
    if refuse_in_mock("running a program") {
        return Ok(());
    }
    #[cfg(test)]
    return record(Launch::Run, path);
    #[cfg(not(test))]
    start(in_own_folder(path))
}

#[cfg(not(test))]
fn in_own_folder(path: &Path) -> Command {
    let mut command = Command::new(path);
    command.current_dir(path.parent().unwrap_or_else(|| Path::new("/")));
    command
}

/// How an emulator is told which program to run; most take `-e`, the exceptions are listed.
const TERMINAL_RUN_FLAGS: &[(&str, &[&str])] = &[
    ("gnome-terminal", &["--"]),
    ("xfce4-terminal", &["-x"]),
    ("terminator", &["-x"]),
    ("kitty", &[]),
    ("foot", &[]),
    ("wezterm", &["start", "--"]),
];
const DEFAULT_RUN_FLAG: &[&str] = &["-e"];

pub fn terminal_run_args(terminal: &str) -> &'static [&'static str] {
    TERMINAL_RUN_FLAGS
        .iter()
        .find(|(name, _)| *name == terminal)
        .map_or(DEFAULT_RUN_FLAG, |(_, flags)| flags)
}

/// Runs the program inside the first terminal emulator found, in the program's folder.
pub fn run_in_terminal(path: &Path) -> Result<(), StartError> {
    if refuse_in_mock("running a program in a terminal") {
        return Ok(());
    }
    #[cfg(test)]
    return record(Launch::Terminal, path);
    #[cfg(not(test))]
    run_command_in_terminal(&in_own_folder(path))
}

/// `terminal` told to run `command` in its folder.
fn in_terminal(terminal: &str, command: &Command) -> Command {
    let mut wrapped = Command::new(terminal);
    wrapped
        .args(terminal_run_args(terminal))
        .arg(command.get_program())
        .args(command.get_args());
    if let Some(folder) = command.get_current_dir() {
        wrapped.current_dir(folder);
    }
    wrapped
}

/// Starts `command` inside the first terminal emulator found.
pub fn run_command_in_terminal(command: &Command) -> Result<(), StartError> {
    if refuse_in_mock("running a command in a terminal") {
        return Err(StartError::MockMode);
    }
    first_terminal(|terminal| in_terminal(terminal, command))
}

/// Starts a user script on `selected` in `current`.
pub fn run_script(script: &Path, selected: &[PathBuf], current: &Path) -> Result<(), StartError> {
    run_command(mykrut_core::scripts::command(script, selected, current))
}

pub fn run_command(command: Command) -> Result<(), StartError> {
    if refuse_in_mock("running a command") {
        return Err(StartError::MockMode);
    }
    start(command)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn file(dir: &Path, name: &str, bytes: &[u8], mode: u32) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    #[test]
    fn only_elf_and_shebang_files_with_the_executable_bit_are_run() {
        let dir = crate::tests::test_root().join(format!("mykrut-spawn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(runnable(&file(&dir, "prog", b"\x7fELF....", 0o755)).is_some());
        assert!(runnable(&file(&dir, "script", b"#!/bin/sh\n", 0o755)).is_some());
        assert!(runnable(&file(&dir, "data.txt", b"hello", 0o755)).is_none());
        assert!(runnable(&file(&dir, "plain", b"#!/bin/sh\n", 0o644)).is_none());
        assert!(runnable(&dir).is_none());
        assert_eq!(
            runnable(&file(&dir, "prog2", b"\x7fELF....", 0o755)),
            Some(Runnable::Binary)
        );
        assert_eq!(
            runnable(&file(&dir, "script2", b"#!/bin/sh\n", 0o755)),
            Some(Runnable::Script)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_command_that_cannot_start_says_which_and_one_that_ends_is_waited_for() {
        let missing = start(Command::new("/no/such/program")).unwrap_err();
        assert!(missing.text().contains("/no/such/program"), "{missing}");
        let (told, ended) = std::sync::mpsc::channel();
        let mut command = Command::new("sh");
        command.args(["-c", "exit 4"]);
        start_told(command, move |status| told.send(status.code()).unwrap()).unwrap();
        let code = ended.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
        assert_eq!(code, Some(4));
    }

    #[test]
    fn the_custom_terminal_comes_first_and_empty_is_ignored() {
        assert_eq!(
            terminal_candidates(Some(" kitty ")).first().map(String::as_str),
            Some("kitty")
        );
        assert_eq!(
            terminal_candidates(Some("  ")).first().map(String::as_str),
            Some("x-terminal-emulator")
        );
        assert_eq!(terminal_candidates(None).len(), TERMINAL_CANDIDATES.len());
    }

    #[test]
    fn every_known_terminal_is_told_which_program_to_run() {
        assert_eq!(terminal_run_args("gnome-terminal"), ["--"]);
        assert_eq!(terminal_run_args("kitty"), [] as [&str; 0]);
        assert_eq!(terminal_run_args("xterm"), ["-e"]);
        assert_eq!(terminal_run_args("my-own-term"), ["-e"]);
    }

    #[test]
    fn a_command_keeps_its_arguments_and_folder_in_a_terminal() {
        let mut command = Command::new("htop");
        command.args(["-u", "me too"]).current_dir("/tmp");
        let wrapped = in_terminal("gnome-terminal", &command);
        assert_eq!(wrapped.get_args().collect::<Vec<_>>(), ["--", "htop", "-u", "me too"]);
        assert_eq!(wrapped.get_current_dir(), Some(Path::new("/tmp")));
    }

    #[test]
    fn a_replaced_executable_path_loses_its_deleted_suffix() {
        assert_eq!(
            sanitize_exe(PathBuf::from("/opt/mykrut (deleted)")),
            PathBuf::from("/opt/mykrut")
        );
        assert_eq!(sanitize_exe(PathBuf::from("/opt/mykrut")), PathBuf::from("/opt/mykrut"));
    }
}
