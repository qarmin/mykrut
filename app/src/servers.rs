//! Remembered remote locations (`servers.toml` next to the bookmarks), shown in the sidebar under "Servers".

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tracing::warn;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerStore {
    #[serde(default, rename = "server")]
    pub entries: Vec<ServerEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerEntry {
    pub name: String,
    pub uri: String,
}

/// `sftp://me:secret@host/dir` -> `sftp://me@host/dir`: a password is never stored.
pub fn without_password(uri: &str) -> String {
    let Some((scheme, rest)) = uri.trim().split_once("://") else {
        return uri.trim().to_owned();
    };
    let (authority, path) = rest.split_once('/').map_or((rest, None), |(a, p)| (a, Some(p)));
    let authority = match authority.rsplit_once('@') {
        Some((user, host)) => format!("{}@{host}", user.split(':').next().unwrap_or(user)),
        None => authority.to_owned(),
    };
    match path {
        Some(path) => format!("{scheme}://{authority}/{path}"),
        None => format!("{scheme}://{authority}"),
    }
}

impl ServerStore {
    pub fn remember(&mut self, uri: &str) -> bool {
        let uri = without_password(uri);
        if self.entries.iter().any(|e| e.uri == uri) {
            return false;
        }
        let name = format!("{} ({})", crate::remote::display_authority(&uri), scheme_of(&uri));
        self.entries.push(ServerEntry { name, uri });
        true
    }

    pub fn rename(&mut self, uri: &str, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(entry) = self.entries.iter_mut().find(|e| e.uri == uri) {
            name.clone_into(&mut entry.name);
        }
    }

    pub fn forget(&mut self, uri: &str) {
        self.entries.retain(|e| e.uri != uri);
    }
}

fn scheme_of(uri: &str) -> &str {
    uri.split_once("://").map_or("", |(scheme, _)| scheme)
}

pub fn scheme_icon(uri: &str) -> &'static str {
    match scheme_of(uri) {
        "ssh" | "sftp" => "server",
        _ => "network",
    }
}

fn file() -> Option<PathBuf> {
    crate::bookmarks::config_dir().map(|d| d.join("servers.toml"))
}

pub fn load() -> ServerStore {
    let Some(text) = file().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return ServerStore::default();
    };
    toml::from_str(&text).unwrap_or_else(|e| {
        warn!(error = %e, "malformed servers.toml, starting empty");
        ServerStore::default()
    })
}

pub fn save(store: &ServerStore) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("no XDG config dir"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = toml::to_string_pretty(store).map_err(std::io::Error::other)?;
    crate::fs_atomic::write_atomic(&path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_servers_get_the_server_icon_and_the_rest_the_network_one() {
        assert_eq!(scheme_icon("sftp://h/x"), "server");
        assert_eq!(scheme_icon("smb://nas/share"), "network");
        assert_eq!(scheme_icon("dav://h"), "network");
    }

    #[test]
    fn passwords_are_dropped_before_a_uri_is_stored() {
        assert_eq!(without_password("sftp://me:secret@host/dir"), "sftp://me@host/dir");
        assert_eq!(without_password("smb://nas/share"), "smb://nas/share");
        assert_eq!(without_password("ftp://anon:pw@h"), "ftp://anon@h");
    }

    #[test]
    fn a_server_is_remembered_once_and_forgotten() {
        let mut store = ServerStore::default();
        assert!(store.remember("sftp://me:pw@10.0.0.5/home"));
        assert!(!store.remember("sftp://me@10.0.0.5/home"));
        assert_eq!(store.entries.len(), 1);
        assert!(store.entries.first().is_some_and(|e| !e.uri.contains("pw")));
        store.forget("sftp://me@10.0.0.5/home");
        assert!(store.entries.is_empty());
    }

    #[test]
    fn a_server_can_be_renamed_but_not_to_an_empty_name() {
        let mut store = ServerStore::default();
        store.remember("smb://nas/share");
        store.rename("smb://nas/share", "  My NAS ");
        store.rename("smb://nas/share", "   ");
        assert_eq!(store.entries.first().map(|e| e.name.as_str()), Some("My NAS"));
    }

    #[test]
    fn roundtrip_toml() {
        let mut store = ServerStore::default();
        store.remember("smb://nas/share");
        let text = toml::to_string_pretty(&store).unwrap();
        assert_eq!(toml::from_str::<ServerStore>(&text).unwrap(), store);
    }
}
