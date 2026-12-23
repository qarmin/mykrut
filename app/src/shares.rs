//! The shared folders of one Windows (Samba) server: an address without a share has no folder of its own to open, so its
//! shares are listed for the user to pick one.

use std::process::Command;

use zelazo::app::Task;

use crate::{
    device_error::DeviceError,
    gvfs::decoded,
    model::Msg,
    network::{NetworkHost, NetworkState},
    remote::{display_authority, parse_uri},
};

/// Windows ends the names of administrative shares (`C$`, `IPC$`) with it and does not show them either.
const HIDDEN_SHARE_END: char = '$';

/// `smb://server` or `smb://server/`.
pub fn names_only_a_server(uri: &str) -> bool {
    parse_uri(uri).is_some_and(|parsed| parsed.is_smb() && parsed.share.is_none())
}

pub fn task(uri: String) -> Task<Msg> {
    Task::run(move || {
        let state = match list(&uri) {
            Ok(shares) => NetworkState::Shares {
                server: display_authority(&uri),
                shares,
            },
            Err(e) => NetworkState::Failed(e.text()),
        };
        Msg::SharesListed(state)
    })
}

fn list(uri: &str) -> Result<Vec<NetworkHost>, DeviceError> {
    if crate::mock::is_mock() {
        return Err(DeviceError::MockMode);
    }
    let out = Command::new("gio")
        .args(["list", "-u", uri])
        .output()
        .map_err(|e| DeviceError::from_gio_start(&e))?;
    if out.status.success() {
        Ok(parse(&String::from_utf8_lossy(&out.stdout)))
    } else {
        Err(DeviceError::from_gio(&String::from_utf8_lossy(&out.stderr), uri))
    }
}

/// One address per line.
fn parse(listing: &str) -> Vec<NetworkHost> {
    let mut shares: Vec<NetworkHost> = listing
        .lines()
        .map(str::trim)
        .filter_map(|uri| {
            let name = decoded(uri.trim_end_matches('/').rsplit('/').next()?);
            (!name.is_empty() && !name.ends_with(HIDDEN_SHARE_END)).then(|| NetworkHost {
                name,
                uri: uri.to_owned(),
            })
        })
        .collect();
    shares.sort_by_key(|share| share.name.to_lowercase());
    shares
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_are_named_and_sorted_without_the_administrative_ones() {
        let found = parse("smb://nas/public\nsmb://nas/IPC$\nsmb://nas/My%20Music/\n\nsmb://nas/print%24\n");
        let names: Vec<(&str, &str)> = found.iter().map(|s| (s.name.as_str(), s.uri.as_str())).collect();
        assert_eq!(
            names,
            [("My Music", "smb://nas/My%20Music/"), ("public", "smb://nas/public")]
        );
    }

    #[test]
    fn only_a_samba_address_without_a_share_is_a_server_to_look_into() {
        assert!(names_only_a_server("smb://nas") && names_only_a_server("SMB://me@nas:445/"));
        assert!(!names_only_a_server("smb://nas/public") && !names_only_a_server("sftp://nas/"));
    }
}
