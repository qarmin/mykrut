//! Names of the folders gvfs shows its mounts under, such as `smb-share:server=nas,share=my%20music`.

use mykrut_core::uri::percent_decode;

pub struct MountName<'a> {
    pub kind: &'a str,
    fields: Vec<(&'a str, String)>,
}

impl<'a> MountName<'a> {
    pub fn parse(dir_name: &'a str) -> Self {
        let (kind, fields) = dir_name.split_once(':').unwrap_or((dir_name, ""));
        let fields = fields
            .split(',')
            .filter_map(|field| field.split_once('='))
            .map(|(key, value)| (key, decoded(value)))
            .collect();
        Self { kind, fields }
    }

    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, value)| value.as_str())
    }

    /// Server and share names have no case.
    pub fn is(&self, key: &str, value: &str) -> bool {
        self.field(key)
            .is_some_and(|found| found.to_lowercase() == value.to_lowercase())
    }
}

/// Percent escapes of an address as text.
pub fn decoded(text: &str) -> String {
    String::from_utf8_lossy(&percent_decode(text)).into_owned()
}
