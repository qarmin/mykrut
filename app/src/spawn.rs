//! Launching things outside the process: a terminal in a folder, a root instance through pkexec and runnable
//! executables. Every entry point refuses in mock mode.

use std::{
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

/// Starts this program again as root through polkit, on `dir`; pkexec drops most of the environment, so the variables
/// the display connection needs are passed through `env`.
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
    /// Folders `open_window` would have opened: tests never start a process.
    pub static OPENED_WINDOWS: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Opens `dir` in a new window, a separate process of this program (shared state goes through the settings files and
/// the system clipboard). False when it could not start or in mock mode.
pub fn open_window(dir: &Path) -> bool {
    if refuse_in_mock("opening a new window") {
        return false;
    }
    #[cfg(test)]
    {
        OPENED_WINDOWS.with(|opened| opened.borrow_mut().push(dir.to_path_buf()));
        true
    }
    #[cfg(not(test))]
    {
        let Ok(exe) = std::env::current_exe() else {
            error!("cannot resolve the executable for a new window");
            return false;
        };
        match Command::new(sanitize_exe(exe))
            .arg(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(_) => {
                info!(dir = %dir.display(), "new window started");
                true
            }
            Err(e) => {
                error!(error = %e, "new window failed");
                false
            }
        }
    }
}

/// A regular file with an executable bit that starts with the ELF magic or a shebang; the magic check keeps data files
/// that merely carry the bit (FAT and NTFS mounts mark everything) from being run.
pub fn is_runnable_executable(path: &Path) -> bool {
    use std::{io::Read, os::unix::fs::PermissionsExt};

    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
        return false;
    }
    let mut head = [0u8; 4];
    let Ok(read) = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)) else {
        return false;
    };
    let head = head.get(..read).unwrap_or_default();
    head.starts_with(b"\x7fELF") || head.starts_with(b"#!")
}

/// Runs a runnable executable detached in its own folder, otherwise hands the file to the desktop's default handler.
pub fn open_file(path: &Path) {
    if refuse_in_mock("opening") {
        return;
    }
    if is_runnable_executable(path) {
        let cwd = path.parent().unwrap_or_else(|| Path::new("/"));
        match Command::new(path)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => return,
            Err(e) => warn!(error = %e, "could not run the executable, using the default handler"),
        }
    }
    if let Err(e) = opener::open(path) {
        warn!(error = %e, path = %path.display(), "open failed");
    }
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
    fn a_replaced_executable_path_loses_its_deleted_suffix() {
        assert_eq!(
            sanitize_exe(PathBuf::from("/opt/mykrut (deleted)")),
            PathBuf::from("/opt/mykrut")
        );
        assert_eq!(sanitize_exe(PathBuf::from("/opt/mykrut")), PathBuf::from("/opt/mykrut"));
    }
}
