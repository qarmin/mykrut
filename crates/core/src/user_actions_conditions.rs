//! Nemo's `Conditions` key of an action. A condition mykrut does not know hides the action.

use std::{
    cmp::Ordering,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use super::{Scene, exec::words_beside, split_list};

const DESKTOP: &str = "desktop";
const REMOVABLE: &str = "removable";
const GSETTINGS: &str = "gsettings";
const DBUS: &str = "dbus";
const EXEC: &str = "exec";
const DIR_EXISTS: &str = "dir_exists";
const SIDEBAR_ALLOW: &str = "sidebar-allow";
const SIDEBAR_ONLY: &str = "sidebar-only";
/// Conditions are checked while the menu opens, so a program that hangs must not keep it shut for long.
const EXEC_TIMEOUT: Duration = Duration::from_millis(500);
const EXEC_POLL: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Compare {
    Equal,
    Different,
    Greater,
    Less,
}

impl Compare {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "eq" => Self::Equal,
            "ne" => Self::Different,
            "gt" => Self::Greater,
            "lt" => Self::Less,
            _ => return None,
        })
    }

    fn holds(self, order: Ordering) -> bool {
        match self {
            Self::Equal => order.is_eq(),
            Self::Different => order.is_ne(),
            Self::Greater => order.is_gt(),
            Self::Less => order.is_lt(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Condition {
    /// The folder shown is the desktop.
    Desktop,
    /// The first selected item is where a removable device is mounted.
    Removable,
    GSettings {
        schema: String,
        key: String,
        wanted: Compare,
        value: String,
    },
    /// Somebody owns this name on the session bus.
    DBus(String),
    /// This command exits with 0.
    Exec(Vec<String>),
    DirExists(PathBuf),
    /// Checked by `UserAction::shows_in`, holds by itself.
    Sidebar(Place),
}

/// Menus an action asks for besides those of the files pane, or instead of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    SidebarToo,
    SidebarOnly,
}

/// The conditions of `list`, or `None` when one is malformed or unknown; `beside` is the action's folder, where
/// `<program>` is looked for.
pub(super) fn parse(list: &str, beside: &Path) -> Option<Vec<Condition>> {
    split_list(list).map(|text| Condition::parse(text, beside)).collect()
}

impl Condition {
    fn parse(text: &str, beside: &Path) -> Option<Self> {
        let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let rest = Some(rest.trim()).filter(|rest| !rest.is_empty());
        Some(match word {
            DESKTOP => Self::Desktop,
            REMOVABLE => Self::Removable,
            SIDEBAR_ALLOW => Self::Sidebar(Place::SidebarToo),
            SIDEBAR_ONLY => Self::Sidebar(Place::SidebarOnly),
            GSETTINGS => Self::gsettings(rest?)?,
            DBUS => Self::DBus(rest?.to_owned()),
            EXEC => Self::Exec(words_beside(rest?, beside)),
            DIR_EXISTS => Self::DirExists(rest?.into()),
            _ => return None,
        })
    }

    /// `SCHEMA KEY` (the key is true) or `SCHEMA KEY TYPE eq|ne|gt|lt VALUE`.
    fn gsettings(text: &str) -> Option<Self> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let (schema, key, wanted, value) = match words.as_slice() {
            [schema, key] => (schema, key, Compare::Equal, "true".to_owned()),
            [schema, key, _type, compare, value @ ..] if !value.is_empty() => {
                (schema, key, Compare::parse(compare)?, value.join(" "))
            }
            _ => return None,
        };
        Some(Self::GSettings {
            schema: (*schema).to_owned(),
            key: (*key).to_owned(),
            wanted,
            value,
        })
    }

    pub fn holds(&self, scene: &Scene) -> bool {
        match self {
            Self::Desktop => scene.desktop == Some(scene.current),
            Self::Removable => scene
                .selected
                .first()
                .is_some_and(|first| scene.removable.iter().any(|mount| mount == first.path)),
            Self::GSettings {
                schema,
                key,
                wanted,
                value,
            } => output_of(&["gsettings", "get", schema, key])
                .is_some_and(|current| wanted.holds(compare_values(&current, value))),
            Self::DBus(name) => output_of(&[
                "gdbus",
                "call",
                "--session",
                "--dest=org.freedesktop.DBus",
                "--object-path=/org/freedesktop/DBus",
                "--method=org.freedesktop.DBus.NameHasOwner",
                name,
            ])
            .is_some_and(|reply| reply.contains("true")),
            Self::Exec(command) => output_of(command).is_some(),
            Self::DirExists(folder) => folder.is_dir(),
            Self::Sidebar(_) => true,
        }
    }
}

/// Two values as `gsettings` prints them, such as `uint32 5`, `'dark'` or `true`: by number when both are one, else by text.
fn compare_values(a: &str, b: &str) -> Ordering {
    let bare = |value: &str| {
        let value = value.trim();
        match value.split_once(' ') {
            Some((_type, number)) if number.parse::<f64>().is_ok() => number.to_owned(),
            _ => value.trim_matches(['\'', '"']).to_owned(),
        }
    };
    let (a, b) = (bare(a), bare(b));
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(x), Ok(y)) => x.total_cmp(&y),
        _ => a.cmp(&b),
    }
}

/// What a command printed, once it exited with 0 in time.
fn output_of(command: &[impl AsRef<std::ffi::OsStr>]) -> Option<String> {
    let (program, args) = command.split_first()?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // read aside: a program that prints more than a pipe holds would never exit, and one it left behind may keep the
    // pipe open
    let (sender, printed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        let _ = sender.send(bytes);
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let left = EXEC_TIMEOUT.saturating_sub(started.elapsed());
                let bytes = printed.recv_timeout(left).unwrap_or_default();
                return status.success().then(|| String::from_utf8_lossy(&bytes).into_owned());
            }
            Ok(None) if started.elapsed() < EXEC_TIMEOUT => std::thread::sleep(EXEC_POLL),
            Ok(None) | Err(_) => {
                tracing::warn!(program = ?program.as_ref(), "the condition of an action did not finish in time");
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_compare_as_numbers_or_texts_whatever_their_type_prefix() {
        assert!(Compare::Greater.holds(compare_values("uint32 10\n", "9")));
        assert!(Compare::Equal.holds(compare_values("'prefer-dark'\n", "prefer-dark")));
        assert!(Compare::Less.holds(compare_values("0.5", "1")));
        assert!(Compare::Different.holds(compare_values("false", "true")));
    }

    #[test]
    fn gsettings_takes_a_bare_key_or_a_whole_comparison() {
        let parse = |text: &str| Condition::parse(text, Path::new("/"));
        assert_eq!(
            parse("gsettings org.x key"),
            Some(Condition::GSettings {
                schema: "org.x".to_owned(),
                key: "key".to_owned(),
                wanted: Compare::Equal,
                value: "true".to_owned(),
            })
        );
        assert!(parse("gsettings org.x key i gt 5").is_some());
        for wrong in [
            "gsettings org.x",
            "gsettings org.x key i gt",
            "gsettings org.x key i about 5",
        ] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
