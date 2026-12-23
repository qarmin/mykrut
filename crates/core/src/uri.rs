//! `file://` addresses.

use std::{fmt::Write, os::unix::ffi::OsStrExt, path::Path};

/// What `GLib`'s `g_filename_to_uri` leaves as it is besides letters and digits. The names in the shared thumbnail cache
/// are hashes of the address, so another choice would miss every thumbnail other file managers made.
const PLAIN: &[u8] = b"/-._~!$&'()*+,:=@";

pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || PLAIN.contains(&byte) {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

/// The raw bytes behind the `%XX` escapes of `text`; an escape that is not one stays as it is.
pub fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        let escaped = match (
            byte,
            bytes.get(i + 1).copied().map(hex),
            bytes.get(i + 2).copied().map(hex),
        ) {
            (b'%', Some(Some(high)), Some(Some(low))) => Some((high << 4) | low),
            _ => None,
        };
        out.push(escaped.unwrap_or(byte));
        i += if escaped.is_some() { 3 } else { 1 };
    }
    out
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_written_as_glib_writes_it() {
        assert_eq!(
            file_uri(Path::new("/t/a b#%&'()+,;=@[x]^`{z}~!$ż?\"<|>:*.txt")),
            // the output of `gio info` for such a file
            "file:///t/a%20b%23%25&'()+,%3B=@%5Bx%5D%5E%60%7Bz%7D~!$%C5%BC%3F%22%3C%7C%3E:*.txt"
        );
    }
}
