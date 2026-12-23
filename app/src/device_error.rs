//! Why a disk, phone or server could not be mounted, unmounted or ejected: the errors of `UDisks2` and gvfs parsed once
//! into the cases the user can do something about, and the words shown for each.

use std::path::Path;

use tracing::warn;

use crate::i18n::{tr, trf};

const UDISKS_ERROR: &str = "org.freedesktop.UDisks2.Error.";
const NO_SERVICE: [&str; 2] = [
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.NameHasNoOwner",
];
/// `gio` starts its messages with its own name and the address it was given.
const GIO_PREFIX: &str = "gio: ";
const LISTED_PROGRAMS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceError {
    /// Something is open on it; the names of the programs that could be found.
    Busy(Vec<String>),
    NotAllowed,
    /// The question for the administrator's password was closed.
    Dismissed,
    WrongPassphrase,
    MountedByOther,
    NotSupported,
    /// No `UDisks2` on the system bus.
    NoService,
    NotADevice,
    MockMode,
    GioMissing,
    /// gvfs has no backend for this kind of address.
    NoBackend,
    HostUnknown,
    HostUnreachable,
    ConnectionRefused,
    TimedOut,
    MountedWithoutFolder,
    AlreadyMounted,
    Other(String),
}

impl DeviceError {
    pub fn text(&self) -> String {
        let known = match self {
            Self::Busy(programs) if !programs.is_empty() => {
                let mut names = programs
                    .iter()
                    .take(LISTED_PROGRAMS)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                if programs.len() > LISTED_PROGRAMS {
                    names = trf("{programs} and others", &[("programs", &names)]);
                }
                return trf(
                    "It is still in use by {programs}. Close what is open there and try again",
                    &[("programs", &names)],
                );
            }
            Self::Busy(_) => "It is still in use by a program. Close what is open there and try again",
            Self::NotAllowed => "You do not have permission to do this",
            Self::Dismissed => "Nothing was done, because the password was not given",
            Self::WrongPassphrase => "Wrong password, try again.",
            Self::MountedByOther => "Another user mounted this disk",
            Self::NotSupported => "This disk does not support it, or the program for its file system is not installed",
            Self::NoService => "The disk service (UDisks2) does not answer",
            Self::NotADevice => "This is not a disk",
            Self::MockMode => "MOCK mode: mounting devices is disabled",
            Self::GioMissing => "`gio` not found: install gvfs to browse network shares",
            Self::NoBackend => {
                "This kind of address cannot be opened, a part of gvfs may be missing (package gvfs-backends)"
            }
            Self::HostUnknown => "There is no server with this name",
            Self::HostUnreachable => "The server cannot be reached",
            Self::ConnectionRefused => "The server refused the connection",
            Self::TimedOut => "The disk or server did not answer in time",
            Self::MountedWithoutFolder => "The device was mounted, but its folder was not found",
            Self::AlreadyMounted => "It is already mounted",
            Self::Other(text) => return text.clone(),
        };
        tr(known).to_owned()
    }

    /// The server was not reached at all, so asking for a password would lead nowhere.
    pub fn is_about_connection(&self) -> bool {
        matches!(
            self,
            Self::GioMissing
                | Self::NoBackend
                | Self::HostUnknown
                | Self::HostUnreachable
                | Self::ConnectionRefused
                | Self::TimedOut
        )
    }

    /// Fills in the programs that keep the folder `mount` busy.
    pub fn naming_programs(self, mount: Option<&Path>) -> Self {
        match (self, mount) {
            (Self::Busy(_), Some(mount)) => Self::Busy(crate::busy_programs::using(mount)),
            (other, _) => other,
        }
    }

    /// What `gio mount` wrote to its error output for `address`.
    pub fn from_gio(output: &str, address: &str) -> Self {
        let line = output.trim();
        warn!(error = line, "gio failed");
        let line = line.strip_prefix(GIO_PREFIX).unwrap_or(line);
        let line = line
            .strip_prefix(address)
            .map_or(line, |rest| rest.trim_start_matches([':', ' ']));
        from_words(line).unwrap_or_else(|| Self::Other(line.to_owned()))
    }

    pub fn from_gio_start(e: &std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::NotFound => Self::GioMissing,
            _ => Self::Other(trf(
                "Could not start {app}: {error}",
                &[("app", "gio"), ("error", &crate::errors::io(e))],
            )),
        }
    }
}

impl From<zbus::Error> for DeviceError {
    fn from(error: zbus::Error) -> Self {
        warn!(%error, "UDisks2 call failed");
        let (name, text) = match &error {
            zbus::Error::MethodError(name, ..) if NO_SERVICE.contains(&name.as_str()) => return Self::NoService,
            zbus::Error::MethodError(name, text, _) => (name, text),
            zbus::Error::InputOutput(_) | zbus::Error::Address(_) | zbus::Error::Handshake(_) => {
                return Self::NoService;
            }
            other => return Self::Other(other.to_string()),
        };
        let text = text.clone().unwrap_or_else(|| name.as_str().to_owned());
        let by_name = name.as_str().strip_prefix(UDISKS_ERROR).and_then(from_udisks_name);
        by_name.or_else(|| from_words(&text)).unwrap_or(Self::Other(text))
    }
}

fn from_udisks_name(name: &str) -> Option<DeviceError> {
    Some(match name {
        "DeviceBusy" => DeviceError::Busy(Vec::new()),
        "NotAuthorized" | "NotAuthorizedCanObtain" | "OptionNotPermitted" => DeviceError::NotAllowed,
        "NotAuthorizedDismissed" => DeviceError::Dismissed,
        "MountedByOtherUser" => DeviceError::MountedByOther,
        "NotSupported" => DeviceError::NotSupported,
        "Timedout" => DeviceError::TimedOut,
        _ => return None,
    })
}

/// Backends pass on the words of the C library and of ssh; in a session of another language they may not match, and the
/// text is then shown as it came.
fn from_words(text: &str) -> Option<DeviceError> {
    let text = text.to_lowercase();
    let known: [(&[&str], DeviceError); 8] = [
        (&["is busy", "resource busy"], DeviceError::Busy(Vec::new())),
        (
            &[
                "name or service not known",
                "could not resolve",
                "error resolving",
                "hostname not known",
            ],
            DeviceError::HostUnknown,
        ),
        (
            &[
                "no route to host",
                "network is unreachable",
                "host is down",
                "host is unreachable",
            ],
            DeviceError::HostUnreachable,
        ),
        (&["already mounted"], DeviceError::AlreadyMounted),
        (&["connection refused"], DeviceError::ConnectionRefused),
        (&["timed out"], DeviceError::TimedOut),
        (&["location is not supported"], DeviceError::NoBackend),
        (&["unknown filesystem type"], DeviceError::NotSupported),
    ];
    known
        .into_iter()
        .find(|(words, _)| words.iter().any(|w| text.contains(w)))
        .map(|(_, error)| error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gio_messages_become_cases_and_an_unknown_one_loses_the_address() {
        let uri = "sftp://nas/";
        let of = |text: &str| DeviceError::from_gio(&format!("gio: {uri}: {text}\n"), uri);
        assert_eq!(of("Connection refused"), DeviceError::ConnectionRefused);
        assert_eq!(
            of("Error resolving \u{201c}nas\u{201d}: Name or service not known"),
            DeviceError::HostUnknown
        );
        assert_eq!(of("The specified location is not supported"), DeviceError::NoBackend);
        assert_eq!(
            of("Permission denied"),
            DeviceError::Other("Permission denied".to_owned())
        );
        assert!(!of("Permission denied").is_about_connection(), "a password may help");
        assert!(of("No route to host").is_about_connection());
    }

    #[test]
    fn a_busy_disk_names_at_most_three_programs() {
        let busy = |names: &[&str]| DeviceError::Busy(names.iter().map(|n| (*n).to_owned()).collect()).text();
        assert!(busy(&["bash", "vlc"]).contains("in use by bash, vlc. Close"));
        assert!(busy(&["a", "b", "c", "d"]).contains("in use by a, b, c and others. Close"));
        assert!(busy(&[]).contains("in use by a program"));
    }
}
