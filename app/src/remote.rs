//! Remote locations (ssh/sftp/smb/ftp/dav/nfs) through GVFS: `gio mount` the URI, then browse its FUSE directory under
//! `/run/user/<uid>/gvfs`, which is an ordinary local folder for the rest of the app.

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use tracing::warn;
use zelazo::app::Task;

use crate::{
    device_error::DeviceError,
    gvfs::{MountName, decoded},
    i18n::{tr, trf},
    model::{Dialog, FileManager, Msg},
    network::NetworkState,
};

const REMOTE_SCHEMES: [&str; 8] = [
    "ssh://", "sftp://", "smb://", "ftp://", "ftps://", "dav://", "davs://", "nfs://",
];

const SMB: &str = "smb";

pub fn is_remote_uri(text: &str) -> bool {
    let text = text.trim();
    REMOTE_SCHEMES.iter().any(|scheme| text.starts_with(scheme))
}

/// A remote address with a server name after its scheme, so connecting can be tried.
pub fn names_a_server(text: &str) -> bool {
    is_remote_uri(text) && parse_uri(text).is_some()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ParsedUri {
    scheme: String,
    host: String,
    /// The first path segment of an smb URI.
    pub(crate) share: Option<String>,
    /// The path below the mount root, without a leading slash.
    subpath: Option<String>,
}

impl ParsedUri {
    pub(crate) fn is_smb(&self) -> bool {
        self.scheme == SMB
    }
}

pub(crate) fn parse_uri(uri: &str) -> Option<ParsedUri> {
    let (scheme, rest) = uri.trim().split_once("://")?;
    let scheme = scheme.to_lowercase();
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port.split(':').next().unwrap_or(host_port).to_owned();
    if host.is_empty() {
        return None;
    }
    let non_empty = |s: &str| (!s.is_empty()).then(|| decoded(s));
    let (share, subpath) = if scheme == SMB {
        let (share, sub) = path.split_once('/').unwrap_or((path, ""));
        (non_empty(share), non_empty(sub))
    } else {
        (None, non_empty(path))
    };
    Some(ParsedUri {
        scheme,
        host,
        share,
        subpath,
    })
}

/// The FUSE folder of an already mounted `uri` below `root`, including the sub-path of the URI.
pub(crate) fn resolve_mounted_in(root: &Path, uri: &str) -> Option<PathBuf> {
    let parsed = parse_uri(uri)?;
    let host_key = if parsed.is_smb() { "server" } else { "host" };
    let mounted = std::fs::read_dir(root).ok()?.flatten().find(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let mount = MountName::parse(&name);
        mount.is(host_key, &parsed.host) && parsed.share.as_ref().is_none_or(|share| mount.is("share", share))
    })?;
    Some(match &parsed.subpath {
        Some(sub) => mounted.path().join(sub),
        None => mounted.path(),
    })
}

pub(crate) fn resolve_mounted(uri: &str) -> Option<PathBuf> {
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    resolve_mounted_in(&PathBuf::from(format!("/run/user/{uid}/gvfs")), uri)
}

/// Anonymous (`gio mount -a`) without a password, otherwise the password goes to the prompt on stdin.
pub(crate) fn gio_mount(uri: &str, password: Option<&str>) -> Result<(), DeviceError> {
    if crate::mock::is_mock() {
        return Err(DeviceError::Other(
            tr("MOCK mode: remote locations are disabled").to_owned(),
        ));
    }
    let mut command = Command::new("gio");
    command.arg("mount");
    command.stdin(if password.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    if password.is_none() {
        command.arg("-a");
    }
    let mut child = command
        .arg(uri)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| DeviceError::from_gio_start(&e))?;
    if let (Some(password), Some(mut stdin)) = (password, child.stdin.take()) {
        let _ = stdin.write_all(format!("{password}\n\n").as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| DeviceError::from_gio_start(&e))?;
    if out.status.success() {
        Ok(())
    } else {
        match DeviceError::from_gio(&String::from_utf8_lossy(&out.stderr), uri) {
            DeviceError::AlreadyMounted => Ok(()),
            e => Err(e),
        }
    }
}

pub fn share_name(share: &str, server: &str) -> String {
    trf("{share} on {server}", &[("share", share), ("server", server)])
}

pub fn display_authority(uri: &str) -> String {
    match parse_uri(uri) {
        Some(ParsedUri {
            share: Some(share),
            host,
            ..
        }) => share_name(&share, &host),
        Some(parsed) => parsed.host,
        None => uri.to_owned(),
    }
}

impl FileManager {
    pub(crate) fn save_servers(&self) {
        if let Err(e) = crate::servers::save(&self.servers) {
            warn!(error = %e, "could not save the server list");
        }
    }

    fn mount_task(uri: String, password: Option<String>) -> Task<Msg> {
        Task::run(move || {
            let result = gio_mount(&uri, password.as_deref());
            Msg::RemoteMountDone {
                uri,
                anonymous: password.is_none(),
                result,
            }
        })
    }

    pub(crate) fn apply_remote(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::RemoteOpen(uri) => {
                let whole_server = crate::shares::names_only_a_server(&uri);
                if let Some(local) = resolve_mounted(&uri).filter(|_| !whole_server) {
                    return self.tab_mut().navigate(local, true);
                }
                self.tab_mut().editing_path = false;
                self.status_note = Some(trf(
                    "Connecting to {server}...",
                    &[("server", &display_authority(&uri))],
                ));
                return Self::mount_task(uri, None);
            }
            Msg::RemoteMountDone { uri, anonymous, result } => {
                self.status_note = None;
                if result.is_ok() && self.servers.remember(&uri) {
                    self.save_servers();
                }
                match (result, resolve_mounted(&uri)) {
                    (Ok(()), _) if crate::shares::names_only_a_server(&uri) => {
                        self.start_dialog(Dialog::Network(NetworkState::ReadingShares), String::new());
                        return crate::shares::task(uri);
                    }
                    (Ok(()), Some(local)) => return self.tab_mut().navigate(local, true),
                    (Ok(()), None) => {
                        self.error = Some(trf("Mounted, but no folder found for {uri}", &[("uri", &uri)]));
                    }
                    (Err(e), _) if e.is_about_connection() => {
                        let server = display_authority(&uri);
                        self.error = Some(format!("{server}: {}", e.text()));
                    }
                    (Err(_), _) if anonymous => {
                        self.start_dialog(Dialog::RemotePassword { uri, retry: false }, String::new());
                    }
                    (Err(e), _) => {
                        self.error = Some(e.text());
                        self.start_dialog(Dialog::RemotePassword { uri, retry: true }, String::new());
                    }
                }
            }
            Msg::StartNetwork => {
                self.start_dialog(Dialog::Network(NetworkState::Scanning), String::new());
                return Task::run(|| {
                    Msg::NetworkScanned(if crate::mock::is_mock() {
                        Err(tr("Network browsing is off in mock mode.").to_owned())
                    } else {
                        crate::network::scan()
                    })
                });
            }
            Msg::NetworkScanned(result) => {
                let awaited = !matches!(
                    self.dialog,
                    Some(Dialog::Network(
                        NetworkState::ReadingShares | NetworkState::Shares { .. }
                    ))
                );
                if awaited && matches!(self.dialog, Some(Dialog::Network(_))) {
                    self.dialog = Some(Dialog::Network(match result {
                        Ok(hosts) => NetworkState::Found(hosts),
                        Err(why) => NetworkState::Failed(why),
                    }));
                }
            }
            Msg::SharesListed(state) => {
                if matches!(self.dialog, Some(Dialog::Network(NetworkState::ReadingShares))) {
                    self.dialog = Some(Dialog::Network(state));
                }
            }
            Msg::NetworkOpen(uri) => {
                self.dialog = None;
                return self.apply_remote(Msg::RemoteOpen(uri));
            }
            Msg::StartConnect => self.start_dialog(Dialog::ConnectServer, "sftp://".to_owned()),
            Msg::RemoveServer(uri) => {
                self.servers.forget(&uri);
                self.dialog = None;
                self.save_servers();
            }
            Msg::EditServer(uri) => {
                let name = self
                    .servers
                    .entries
                    .iter()
                    .find(|e| e.uri == uri)
                    .map(|e| e.name.clone());
                if let Some(name) = name {
                    self.start_dialog(Dialog::EditServer(uri), name);
                }
            }
            Msg::RemotePassword(uri, password) => return Self::mount_task(uri, Some(password)),
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_remote_schemes() {
        assert!(
            is_remote_uri("ssh://192.168.0.1") && is_remote_uri("smb://nas/share") && is_remote_uri(" sftp://u@h/d")
        );
        assert!(!is_remote_uri("/home/user") && !is_remote_uri("trash:///"));
    }

    #[test]
    fn parses_sftp_and_smb() {
        let p = parse_uri("ssh://user@192.168.0.5:22/home/user/docs").unwrap();
        assert_eq!(
            (p.host.as_str(), p.share, p.subpath.as_deref()),
            ("192.168.0.5", None, Some("home/user/docs"))
        );
        let p = parse_uri("smb://nas/public/movies").unwrap();
        assert_eq!(
            (p.share.as_deref(), p.subpath.as_deref()),
            (Some("public"), Some("movies"))
        );
        let p = parse_uri("smb://server").unwrap();
        assert_eq!((p.share, p.subpath), (None, None));
        assert!(parse_uri("ssh:///nohost").is_none());
        assert_eq!(display_authority("smb://nas/public"), "public on nas");
    }

    #[test]
    fn mounted_share_is_found_in_the_gvfs_directory() {
        let root = crate::tests::test_root().join(format!("mykrut-gvfs-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sftp:host=10.0.0.5,user=me")).unwrap();
        std::fs::create_dir_all(root.join("smb-share:server=NAS,share=public")).unwrap();
        assert_eq!(
            resolve_mounted_in(&root, "sftp://me@10.0.0.5/etc"),
            Some(root.join("sftp:host=10.0.0.5,user=me/etc"))
        );
        assert_eq!(
            resolve_mounted_in(&root, "smb://nas/public"),
            Some(root.join("smb-share:server=NAS,share=public"))
        );
        assert_eq!(resolve_mounted_in(&root, "smb://nas/other"), None);
        assert_eq!(
            resolve_mounted_in(&root, "smb://nas/pub"),
            None,
            "the start of a share's name is another share"
        );
        let spaced = root.join("smb-share:server=nas,share=my%20music");
        std::fs::create_dir_all(&spaced).unwrap();
        for typed in ["smb://nas/My%20Music/new", "smb://nas/my music/new"] {
            assert_eq!(resolve_mounted_in(&root, typed), Some(spaced.join("new")));
        }
        assert_eq!(resolve_mounted_in(&root, "sftp://elsewhere/"), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
