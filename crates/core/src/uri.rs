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
