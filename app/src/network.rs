//! Network browsing: the file servers announced on the local network, found with `avahi-browse`.

use std::process::Command;

use zelazo::{
    app::{Element, Space, ViewCx},
    widgets::{button, column, dialog_with_width, error_text, muted},
};

use crate::{
    connect_recent::server_row,
    dialog_fit::dismissable,
    gvfs::decoded,
    i18n::{tr, trf},
    model::{FileManager, Msg},
};

const AVAHI_BROWSE: &str = "avahi-browse";
const FIELD_SEPARATOR: char = ';';
const RESOLVED_LINE: &str = "=";
const IPV4: &str = "IPv4";
/// Room for the three buttons in the longer words of Polish.
const DIALOG_WIDTH: f32 = 440.0;
const SHARE_ICON: &str = "folder";
const MIN_FIELDS: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Service {
    Smb,
    Sftp,
    Ftp,
    Dav,
    Davs,
    Nfs,
}

impl Service {
    fn of_type(announced: &str) -> Option<Self> {
        Some(match announced {
            "_smb._tcp" => Self::Smb,
            "_sftp-ssh._tcp" | "_ssh._tcp" => Self::Sftp,
            "_ftp._tcp" => Self::Ftp,
            "_webdav._tcp" => Self::Dav,
            "_webdavs._tcp" => Self::Davs,
            "_nfs._tcp" => Self::Nfs,
            _ => return None,
        })
    }

    const fn scheme(self) -> &'static str {
        match self {
            Self::Smb => "smb",
            Self::Sftp => "sftp",
            Self::Ftp => "ftp",
            Self::Dav => "dav",
            Self::Davs => "davs",
            Self::Nfs => "nfs",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkHost {
    pub name: String,
    pub uri: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkState {
    Scanning,
    Found(Vec<NetworkHost>),
    Failed(String),
    ReadingShares,
    Shares { server: String, shares: Vec<NetworkHost> },
}

fn host_rows(cx: &ViewCx, hosts: &[NetworkHost], icon: fn(&str) -> &'static str) -> Element<Msg> {
    let rows = hosts.iter().enumerate().map(|(i, host)| {
        let uri = host.uri.clone();
        server_row(
            cx,
            &format!("network-host-{i}"),
            (&host.name, &decoded(&host.uri)),
            icon(&host.uri),
            false,
            move |_| Msg::NetworkOpen(uri.clone()),
        )
    });
    column(cx, "network-hosts", Space::Xs, rows)
}

/// Avahi escapes a byte it cannot print in a service name as `\DDD` with the decimal value.
fn unescape(name: &str) -> String {
    let mut bytes = Vec::with_capacity(name.len());
    let raw = name.as_bytes();
    let mut i = 0;
    while let Some(&byte) = raw.get(i) {
        let code = (byte == b'\\')
            .then(|| raw.get(i + 1..i + 4))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| digits.parse::<u8>().ok());
        if let Some(value) = code {
            bytes.push(value);
            i += 4;
        } else {
            bytes.push(byte);
            i += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The resolved services in `avahi-browse -p -r` output, once per name and service, IPv4 lines first.
pub fn parse_hosts(output: &str) -> Vec<NetworkHost> {
    let mut seen: Vec<(String, Service)> = Vec::new();
    let mut hosts = Vec::new();
    let mut lines: Vec<Vec<&str>> = output
        .lines()
        .map(|line| line.split(FIELD_SEPARATOR).collect::<Vec<_>>())
        .filter(|f| f.len() >= MIN_FIELDS && f.first() == Some(&RESOLVED_LINE))
        .collect();
    lines.sort_by_key(|f| f.get(2).copied() != Some(IPV4));
    for fields in lines {
        let (Some(name), Some(kind), Some(host)) = (fields.get(3), fields.get(4), fields.get(6)) else {
            continue;
        };
        let Some(service) = Service::of_type(kind) else {
            continue;
        };
        let name = unescape(name);
        if seen.contains(&(name.clone(), service)) {
            continue;
        }
        seen.push((name.clone(), service));
        hosts.push(NetworkHost {
            name: format!("{name} ({})", service.scheme()),
            uri: format!("{}://{host}/", service.scheme()),
        });
    }
    hosts.sort_by_key(|host| host.name.to_lowercase());
    hosts
}

/// One browse of everything announced, which `avahi-browse` ends itself (`-t`).
pub fn scan() -> Result<Vec<NetworkHost>, String> {
    let output = Command::new(AVAHI_BROWSE)
        .args(["-a", "-t", "-p", "-r"])
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => tr("avahi-browse is not installed (package avahi-utils)").to_owned(),
            _ => trf(
                "Could not start {app}: {error}",
                &[("app", "avahi-browse"), ("error", &crate::errors::io(&e))],
            ),
        })?;
    if !output.status.success() {
        return Err(tr("avahi-browse failed, is the avahi daemon running?").to_owned());
    }
    Ok(parse_hosts(&String::from_utf8_lossy(&output.stdout)))
}

impl FileManager {
    pub(crate) fn network_view(cx: &ViewCx, state: &NetworkState) -> Element<Msg> {
        let mut body: Vec<Element<Msg>> = match state {
            NetworkState::Scanning => vec![muted("network-note", tr("Looking for servers..."))],
            NetworkState::Failed(why) => vec![error_text("network-note", why.clone())],
            NetworkState::Found(hosts) if hosts.is_empty() => {
                vec![muted("network-note", tr("No servers announced on this network."))]
            }
            NetworkState::Found(hosts) => vec![
                muted(
                    "network-help",
                    tr("Servers announced on this network. Click one to connect."),
                ),
                host_rows(cx, hosts, crate::servers::scheme_icon),
            ],
            NetworkState::ReadingShares => vec![muted("network-note", tr("Reading the shared folders..."))],
            NetworkState::Shares { server, shares } if shares.is_empty() => {
                vec![muted(
                    "network-note",
                    trf("{server} shares no folders with you.", &[("server", server)]),
                )]
            }
            NetworkState::Shares { server, shares } => vec![
                muted(
                    "network-help",
                    trf(
                        "Shared folders of {server}. Click one to open it.",
                        &[("server", server)],
                    ),
                ),
                host_rows(cx, shares, |_| SHARE_ICON),
            ],
        };
        let scanning = matches!(state, NetworkState::Scanning | NetworkState::ReadingShares);
        let in_a_server = matches!(state, NetworkState::Shares { .. } | NetworkState::ReadingShares);
        let search = if in_a_server { "All servers" } else { "Search again" };
        body.push(crate::dialogs::footer(
            cx,
            "dialog-buttons",
            [
                button(cx, "network-refresh", tr(search))
                    .secondary()
                    .disabled(scanning)
                    .on_press(Msg::StartNetwork),
                button(cx, "network-connect", tr("Connect to server..."))
                    .secondary()
                    .on_press(Msg::StartConnect),
                button(cx, "dialog-cancel", tr("Close")).on_press(Msg::DialogCancel),
            ],
        ));
        dismissable(
            dialog_with_width(cx, "dialog", tr("Network"), DIALOG_WIDTH, body),
            Msg::DialogCancel,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{NetworkHost, parse_hosts, unescape};

    #[test]
    fn avahi_output_becomes_one_host_per_service_with_ipv4_preferred() {
        let output = "+;eth0;IPv4;NAS;_smb._tcp;local\n\
=;eth0;IPv6;NAS;_smb._tcp;local;nas.local;fe80::1;445;\"\"\n\
=;eth0;IPv4;NAS;_smb._tcp;local;nas.local;192.168.1.5;445;\"\"\n\
=;eth0;IPv4;Pi\\032Zero;_sftp-ssh._tcp;local;pi.local;192.168.1.9;22;\"\"\n\
=;eth0;IPv4;Printer;_ipp._tcp;local;printer.local;192.168.1.7;631;\"\"\n";
        assert_eq!(
            parse_hosts(output),
            [
                NetworkHost {
                    name: "NAS (smb)".to_owned(),
                    uri: "smb://nas.local/".to_owned()
                },
                NetworkHost {
                    name: "Pi Zero (sftp)".to_owned(),
                    uri: "sftp://pi.local/".to_owned()
                },
            ]
        );
        assert_eq!(unescape("a\\032b\\\\c"), "a b\\\\c");
    }
}
