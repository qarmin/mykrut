//! Launching things outside the process: a terminal in a folder, a root instance through pkexec and runnable
//! executables. Every entry point refuses in mock mode.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use tracing::{error, info, warn};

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

fn refuse_in_mock(what: &str) -> bool {
    let mock = crate::mock::is_mock();
    if mock {
        info!("MOCK mode: not {what}");
    }
    mock
}

pub fn open_terminal(dir: &Path) {
    if refuse_in_mock("opening a terminal") {
        return;
    }
    let custom = std::env::var("TERMINAL").ok();
    for terminal in terminal_candidates(custom.as_deref()) {
        match Command::new(&terminal)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => {
                info!(terminal, "terminal spawned");
                return;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => warn!(error = %e, terminal, "terminal spawn failed"),
        }
    }
    error!("no terminal emulator found on $PATH");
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

#[cfg(test)]
pub fn open_as_root(dir: &Path) {
    OPENED_AS_ROOT.with(|opened| opened.borrow_mut().push(dir.to_path_buf()));
}

/// Starts this program again as root through polkit, on `dir`; pkexec drops most of the environment, so the variables
/// the display connection needs are passed through `env`.
#[cfg(not(test))]
pub fn open_as_root(dir: &Path) {
    if refuse_in_mock("starting a root instance") {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        error!("cannot resolve the executable to start as root");
        return;
    };
    let mut command = Command::new("pkexec");
    command.arg("env");
    for name in ["DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR"] {
        command.arg(format!("{name}={}", std::env::var(name).unwrap_or_default()));
    }
    let result = command
        .arg(sanitize_exe(exe))
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn();
    match result {
        Ok(_) => info!("root instance started through pkexec"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => error!("pkexec not found, install polkit"),
        Err(e) => error!(error = %e, "pkexec failed"),
    }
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

pub fn is_runnable_executable(path: &Path) -> bool {
    runnable(path).is_some()
}

/// Runs a runnable executable detached in its own folder, otherwise hands the file to the desktop's default handler.
pub fn open_file(path: &Path) {
    if refuse_in_mock("opening") {
        return;
    }
    if is_runnable_executable(path) && run_detached(path) {
        return;
    }
    open_default(path);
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
fn record(launch: Launch, path: &Path) -> bool {
    LAUNCHED.with(|launched| launched.borrow_mut().push((launch, path.to_path_buf())));
    true
}

/// Hands the file to the desktop's default handler, also when it is executable (a script shown in a text editor).
pub fn open_default(path: &Path) {
    if refuse_in_mock("opening") {
        return;
    }
    #[cfg(test)]
    record(Launch::Default, path);
    #[cfg(not(test))]
    if let Err(e) = opener::open(path) {
        warn!(error = %e, path = %path.display(), "open failed");
    }
}

/// Runs the program detached in its own folder; false when it could not start.
pub fn run_executable(path: &Path) -> bool {
    !refuse_in_mock("running a program") && run_detached(path)
}

#[cfg(test)]
fn run_detached(path: &Path) -> bool {
    record(Launch::Run, path)
}

#[cfg(not(test))]
fn run_detached(path: &Path) -> bool {
    let cwd = path.parent().unwrap_or_else(|| Path::new("/"));
    match Command::new(path)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(_) => true,
        Err(e) => {
            warn!(error = %e, path = %path.display(), "could not run the executable");
            false
        }
    }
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
pub fn run_in_terminal(path: &Path) {
    if refuse_in_mock("running a program in a terminal") {
        return;
    }
    #[cfg(test)]
    record(Launch::Terminal, path);
    #[cfg(not(test))]
    spawn_in_terminal(path);
}

#[cfg(not(test))]
fn spawn_in_terminal(path: &Path) {
    let mut command = Command::new(path);
    command.current_dir(path.parent().unwrap_or_else(|| Path::new("/")));
    run_command_in_terminal(&command);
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

/// Starts `command` inside the first terminal emulator found; false when there is none or in mock mode.
pub fn run_command_in_terminal(command: &Command) -> bool {
    if refuse_in_mock("running a command in a terminal") {
        return false;
    }
    let custom = std::env::var("TERMINAL").ok();
    for terminal in terminal_candidates(custom.as_deref()) {
        match in_terminal(&terminal, command)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => warn!(error = %e, terminal, "terminal spawn failed"),
        }
    }
    error!("no terminal emulator found on $PATH");
    false
}

/// Starts a user script on `selected` in `current`; a thread waits for it so it leaves no zombie behind. False when it
/// could not start.
pub fn run_script(script: &Path, selected: &[PathBuf], current: &Path) -> bool {
    if refuse_in_mock("running a script") {
        return false;
    }
    run_command(
        mykrut_core::scripts::command(script, selected, current),
        &script.display().to_string(),
    )
}

/// Starts `command` detached; a thread waits for it so it leaves no zombie behind. False when it could not start or
/// in mock mode.
pub fn run_command(mut command: Command, name: &str) -> bool {
    if refuse_in_mock("running a command") {
        return false;
    }
    match command.spawn() {
        Ok(mut child) => {
            let name = name.to_owned();
            std::thread::spawn(move || match child.wait() {
                Ok(status) if !status.success() => warn!(command = name, %status, "command failed"),
                Ok(_) => {}
                Err(e) => warn!(command = name, error = %e, "command wait failed"),
            });
            true
        }
        Err(e) => {
            warn!(command = name, error = %e, "command did not start");
            false
        }
    }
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
        assert!(is_runnable_executable(&file(&dir, "prog", b"\x7fELF....", 0o755)));
        assert!(is_runnable_executable(&file(&dir, "script", b"#!/bin/sh\n", 0o755)));
        assert!(!is_runnable_executable(&file(&dir, "data.txt", b"hello", 0o755)));
        assert!(!is_runnable_executable(&file(&dir, "plain", b"#!/bin/sh\n", 0o644)));
        assert!(!is_runnable_executable(&dir));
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
