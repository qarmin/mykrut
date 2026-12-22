//! Nemo's `Conditions` key of an action: `exec <program>` (it runs and exits with 0) and `dir_exists <path>` are
//! checked; any other condition (`desktop`, `removable`, `dbus`, `gsettings`) hides the action.

use std::{
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use super::{LIST_SEPARATOR, expand_beside, split_words};

const EXEC: &str = "exec";
const DIR_EXISTS: &str = "dir_exists";
/// Conditions are checked while the menu opens, so a program that hangs must not keep it shut for long.
const EXEC_TIMEOUT: Duration = Duration::from_millis(500);
const EXEC_POLL: Duration = Duration::from_millis(5);

/// Whether every condition of `list` holds; `beside` is the action's folder, where `<program>` is looked for.
pub(super) fn hold(list: &str, beside: &Path) -> bool {
    list.split(LIST_SEPARATOR)
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .all(|condition| holds(condition, beside))
}

fn holds(condition: &str, beside: &Path) -> bool {
    let (word, rest) = condition.split_once(char::is_whitespace).unwrap_or((condition, ""));
    let rest = rest.trim();
    match word {
        EXEC if !rest.is_empty() => exits_cleanly(&expand_beside(rest, beside)),
        DIR_EXISTS if !rest.is_empty() => Path::new(rest).is_dir(),
        _ => false,
    }
}

fn exits_cleanly(command_line: &str) -> bool {
    let words = split_words(command_line);
    let Some((program, args)) = words.split_first() else {
        return false;
    };
    let Ok(mut child) = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if started.elapsed() < EXEC_TIMEOUT => std::thread::sleep(EXEC_POLL),
            Ok(None) | Err(_) => {
                tracing::warn!(command_line, "action condition `exec` did not finish in time");
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}
