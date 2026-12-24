//! Addresses of servers, and the folder gvfs shows the mount of one under. A mount is taken only when it is of the same
//! protocol, server, port, share and user: files opened as another user are other files.

use std::path::{Path, PathBuf};

use crate::gvfs::{MountName, decoded};

const REMOTE_SCHEMES: [&str; 8] = [
    "ssh://", "sftp://", "smb://", "ftp://", "ftps://", "dav://", "davs://", "nfs://",
];

const SMB: &str = "smb";
const SEPARATOR: char = '/';

pub fn is_remote_uri(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    REMOTE_SCHEMES.iter().any(|scheme| text.starts_with(scheme))
}

/// A remote address with a server name after its scheme, so connecting can be tried.
pub fn names_a_server(text: &str) -> bool {
    is_remote_uri(text) && parse_uri(text).is_some()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ParsedUri {
    scheme: String,
    user: Option<String>,
    pub(crate) host: String,
    port: Option<String>,
    /// The first path segment of an smb URI.
    pub(crate) share: Option<String>,
    /// The path below the server or share, without a leading slash.
    subpath: Option<String>,
}

/// `[::1]:22` and `box:22`; an address of IPv6 keeps its brackets.
fn host_and_port(text: &str) -> (&str, Option<&str>) {
    let name_end = text.rfind(']').map_or(0, |at| at + 1);
    match text.get(name_end..).and_then(|rest| rest.rfind(':')) {
        Some(at) => {
            let (host, port) = text.split_at(name_end + at);
            (host, port.strip_prefix(':').filter(|p| !p.is_empty()))
        }
        None => (text, None),
    }
}

pub(crate) fn parse_uri(uri: &str) -> Option<ParsedUri> {
    let (scheme, rest) = uri.trim().split_once("://")?;
    let scheme = scheme.to_lowercase();
    let (authority, path) = rest.split_once(SEPARATOR).unwrap_or((rest, ""));
    let non_empty = |s: &str| (!s.is_empty()).then(|| decoded(s));
    let (user, host_port) = match authority.rsplit_once('@') {
        Some((user, host)) => {
            let user = user.split(':').next().unwrap_or(user);
            // `WORKGROUP;me` of an smb address
            (non_empty(user.rsplit(';').next().unwrap_or(user)), host)
        }
        None => (None, authority),
    };
    let (host, port) = host_and_port(host_port);
    let host = non_empty(host)?;
    let (share, subpath) = if scheme == SMB {
        let (share, sub) = path.split_once(SEPARATOR).unwrap_or((path, ""));
        (non_empty(share), non_empty(sub))
    } else {
        (None, non_empty(path))
    };
    Some(ParsedUri {
        port: port.filter(|p| Some(*p) != default_port(&scheme)).map(str::to_owned),
        scheme,
        user,
        host,
        share,
        subpath,
    })
}

fn default_port(scheme: &str) -> Option<&'static str> {
    Some(match scheme {
        "ssh" | "sftp" => "22",
        "smb" => "445",
        "ftp" => "21",
        "ftps" => "990",
        "dav" => "80",
        "davs" => "443",
        "nfs" => "2049",
        _ => return None,
    })
}

/// Whether the mount has the user the address names; the exact one goes before one the address leaves open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    OtherUserNamed,
    Exact,
}

impl ParsedUri {
    pub(crate) fn is_smb(&self) -> bool {
        self.scheme == SMB
    }

    pub(crate) fn names_a_user(&self) -> bool {
        self.user.is_some()
    }

    /// The kind of mount gvfs makes for the scheme, and whether that is an encrypted one of a kind that can be either.
    fn kind(&self) -> (&str, Option<bool>) {
        match self.scheme.as_str() {
            "ssh" => ("sftp", None),
            "smb" => ("smb-share", None),
            "dav" => ("dav", Some(false)),
            "davs" => ("dav", Some(true)),
            other => (other, None),
        }
    }

    fn fit(&self, mount: &MountName<'_>) -> Option<Fit> {
        let (kind, encrypted) = self.kind();
        let host_key = if self.is_smb() { "server" } else { "host" };
        let port = mount.field("port").filter(|p| Some(*p) != default_port(&self.scheme));
        let same = mount.kind == kind
            && encrypted.is_none_or(|wanted| (mount.field("ssl") == Some("true")) == wanted)
            && mount.is(host_key, &self.host)
            && port == self.port.as_deref()
            && self.share.as_ref().is_none_or(|share| mount.is("share", share));
        if !same {
            return None;
        }
        match (&self.user, mount.field("user")) {
            (None, None) => Some(Fit::Exact),
            (None, Some(_)) => Some(Fit::OtherUserNamed),
            (Some(wanted), found) => (found == Some(wanted.as_str())).then_some(Fit::Exact),
        }
    }

    /// The path of the address inside `mount`, whose root is its `prefix`; `None` for one outside it.
    fn path_in(&self, mount: &MountName<'_>) -> Option<PathBuf> {
        let path = Path::new(self.subpath.as_deref().unwrap_or_default());
        let prefix = mount.field("prefix").unwrap_or_default().trim_matches(SEPARATOR);
        path.strip_prefix(prefix).ok().map(Path::to_path_buf)
    }
}

/// The FUSE folder of an already mounted `uri` below `root`, including the sub-path of the URI.
pub(crate) fn resolve_mounted_in(root: &Path, uri: &str) -> Option<PathBuf> {
    let parsed = parse_uri(uri)?;
    let (_, _, folder, inside) = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let mount = MountName::parse(&name);
            let fit = parsed.fit(&mount)?;
            let inside = parsed.path_in(&mount)?;
            // of two mounts of a server the one that begins deeper is meant
            let depth = mount.field("prefix").map_or(0, str::len);
            Some((fit, depth, entry.path(), inside))
        })
        .max()?;
    Some(if inside.as_os_str().is_empty() {
        folder
    } else {
        folder.join(inside)
    })
}

pub(crate) fn resolve_mounted(uri: &str) -> Option<PathBuf> {
    resolve_mounted_in(&crate::devices::gvfs_dir(), uri)
}

/// `sftp://me:secret@host/dir` -> `sftp://me@host/dir` and the password, as it is typed and not percent-encoded.
pub fn split_password(uri: &str) -> (String, Option<String>) {
    let uri = uri.trim();
    let taken = uri.split_once("://").and_then(|(scheme, rest)| {
        let (authority, path) = rest.split_at(rest.find(SEPARATOR).unwrap_or(rest.len()));
        let (login, host) = authority.rsplit_once('@')?;
        let (user, password) = login.split_once(':')?;
        let at = if user.is_empty() { "" } else { "@" };
        Some((format!("{scheme}://{user}{at}{host}{path}"), decoded(password)))
    });
    match taken {
        Some((uri, password)) => (uri, Some(password).filter(|p| !p.is_empty())),
        None => (uri.to_owned(), None),
    }
}

pub fn share_name(share: &str, server: &str) -> String {
    crate::i18n::trf("{share} on {server}", &[("share", share), ("server", server)])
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_remote_schemes() {
        assert!(
            is_remote_uri("ssh://192.168.0.1") && is_remote_uri("smb://nas/share") && is_remote_uri(" SFTP://u@h/d")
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
        assert_eq!((p.user.as_deref(), p.port), (Some("user"), None));
        let p = parse_uri("smb://nas/public/movies").unwrap();
        assert_eq!(
            (p.share.as_deref(), p.subpath.as_deref()),
            (Some("public"), Some("movies"))
        );
        let p = parse_uri("smb://server").unwrap();
        assert_eq!((p.share, p.subpath), (None, None));
        let p = parse_uri("sftp://[fe80::1]:2222/x").unwrap();
        assert_eq!((p.host.as_str(), p.port.as_deref()), ("[fe80::1]", Some("2222")));
        assert_eq!(parse_uri("sftp://[fe80::1]").unwrap().host, "[fe80::1]");
        assert!(parse_uri("ssh:///nohost").is_none());
        assert_eq!(display_authority("smb://nas/public"), "public on nas");
    }

    #[test]
    fn a_password_is_taken_out_of_an_address() {
        let split = |uri: &str| {
            let (uri, password) = split_password(uri);
            (uri, password.unwrap_or_default())
        };
        let owned = |uri: &str, password: &str| (uri.to_owned(), password.to_owned());
        assert_eq!(
            split(" sftp://me:s%40cr:et@box:22/a@b "),
            owned("sftp://me@box:22/a@b", "s@cr:et")
        );
        assert_eq!(split("ftp://me:@h"), owned("ftp://me@h", ""));
        assert_eq!(split("ftp://:pw@h/"), owned("ftp://h/", "pw"));
        for plain in ["smb://nas/share", "sftp://me@box/a:b@c", "sftp://[::1]:22/"] {
            assert_eq!(split(plain), owned(plain, ""));
        }
    }

    fn gvfs(name: &str, mounts: &[&str]) -> PathBuf {
        let root = crate::tests::test_root().join(format!("mykrut-{name}-{}", std::process::id()));
        for mount in mounts {
            std::fs::create_dir_all(root.join(mount)).unwrap();
        }
        root
    }

    #[test]
    fn mounted_share_is_found_in_the_gvfs_directory() {
        let root = gvfs(
            "gvfs",
            &["sftp:host=10.0.0.5,user=me", "smb-share:server=NAS,share=public"],
        );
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

    #[test]
    fn a_mount_of_another_user_port_or_protocol_is_another_one() {
        let me = "sftp:host=box,user=me";
        let root = gvfs("gvfs-users", &[me, "dav:host=cloud,ssl=true"]);
        let found = |uri: &str| {
            resolve_mounted_in(&root, uri).map(|p| p.strip_prefix(&root).unwrap().to_str().unwrap().to_owned())
        };
        assert_eq!(found("ssh://me@box:22").as_deref(), Some(me));
        assert_eq!(found("sftp://box").as_deref(), Some(me), "no user named, any will do");
        for other in [
            "sftp://root@box",
            "sftp://me@box:2222",
            "ftp://me@box",
            "smb://box/",
            "dav://cloud/",
        ] {
            assert_eq!(found(other), None, "{other}");
        }
        assert!(found("davs://cloud/").is_some());
        std::fs::create_dir_all(root.join("sftp:host=box")).unwrap();
        assert_eq!(found("sftp://box").as_deref(), Some("sftp:host=box"));
        std::fs::create_dir_all(root.join("sftp:host=box,port=2222,user=me")).unwrap();
        assert_eq!(
            found("sftp://me@box:2222/a").as_deref(),
            Some("sftp:host=box,port=2222,user=me/a")
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_mount_that_begins_below_the_server_takes_only_the_rest_of_the_path() {
        let cloud = "dav:host=cloud,ssl=true,prefix=%2Fremote.php%2Fdav";
        let root = gvfs("gvfs-prefix", &[cloud, "nfs:host=nas,prefix=%2Fexport"]);
        assert_eq!(
            resolve_mounted_in(&root, "davs://cloud/remote.php/dav/files"),
            Some(root.join(cloud).join("files"))
        );
        assert_eq!(resolve_mounted_in(&root, "davs://cloud/other"), None);
        assert_eq!(
            resolve_mounted_in(&root, "nfs://nas/export"),
            Some(root.join("nfs:host=nas,prefix=%2Fexport"))
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_phone_is_found_by_its_encoded_name() {
        let root = gvfs("gvfs-phone", &["mtp:host=%5Busb%3A001%2C005%5D"]);
        assert!(resolve_mounted_in(&root, "mtp://%5Busb%3A001,005%5D/").is_some());
        assert_eq!(resolve_mounted_in(&root, "gphoto2://%5Busb%3A001,005%5D/"), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
