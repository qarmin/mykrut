//! Recently used files from the freedesktop XBEL list (`$XDG_DATA_HOME/recently-used.xbel`), which GTK, Qt and most
//! desktop applications write.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use thiserror::Error;

const FILE_NAME: &str = "recently-used.xbel";
const BOOKMARK: &str = "bookmark";
const HREF: &str = "href";
/// When the file was last used; older writers have only `modified` or `added`.
const TIME_ATTRIBUTES: [&str; 3] = ["visited", "modified", "added"];
const FILE_SCHEME: &str = "file://";

#[derive(Debug, Error)]
pub enum RecentError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} is not a valid XBEL file: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: roxmltree::Error,
    },
}

/// One recently used local file and when it was used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentFile {
    pub path: PathBuf,
    pub used: SystemTime,
}

/// Where the list lives for the current user, if there is a data directory.
pub fn list_path() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join(FILE_NAME))
}

/// The local files of the list at `path` that still exist, most recently used first, at most `limit` of them. A
/// missing list is an empty one.
pub fn read(path: &Path, limit: usize) -> Result<Vec<RecentFile>, RecentError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(RecentError::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let mut files = parse(&text).map_err(|source| RecentError::Parse {
        path: path.to_path_buf(),
        source,
    })?;
    files.retain(|f| f.path.exists());
    files.sort_by_key(|f| std::cmp::Reverse(f.used));
    files.truncate(limit);
    Ok(files)
}

fn parse(text: &str) -> Result<Vec<RecentFile>, roxmltree::Error> {
    let doc = roxmltree::Document::parse(text)?;
    Ok(doc
        .descendants()
        .filter(|n| n.has_tag_name(BOOKMARK))
        .filter_map(|n| {
            let path = file_uri_to_path(n.attribute(HREF)?)?;
            let used = TIME_ATTRIBUTES
                .iter()
                .find_map(|a| n.attribute(*a).and_then(parse_rfc3339))
                .unwrap_or(SystemTime::UNIX_EPOCH);
            Some(RecentFile { path, used })
        })
        .collect())
}

/// `file:///a%20b` to `/a b`; other schemes and remote hosts give `None`.
fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix(FILE_SCHEME)?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len());
    let mut raw = path.bytes();
    while let Some(b) = raw.next() {
        if b == b'%' {
            let hex = [raw.next()?, raw.next()?];
            let value = u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?;
            bytes.push(value);
        } else {
            bytes.push(b);
        }
    }
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

/// `2024-03-05T14:07:09.123456Z` (UTC, as the XBEL writers store it; an offset other than `Z` is not used by them).
fn parse_rfc3339(text: &str) -> Option<SystemTime> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let valid = (1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60 && second < 61;
    if !valid {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + hour * 3600 + minute * 60 + second;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(secs).ok()?))
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    fn xbel(entries: &[(&str, &str)]) -> String {
        let marks = entries.iter().fold(String::new(), |mut acc, (href, visited)| {
            let _ = write!(
                acc,
                r#"<bookmark href="{href}" added="2020-01-01T00:00:00Z" visited="{visited}"><info/></bookmark>"#
            );
            acc
        });
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><xbel version="1.0" xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks">{marks}</xbel>"#
        )
    }

    #[test]
    fn existing_local_files_newest_first() {
        let dir = crate::test_support::scratch_dir("recent");
        let (old, new) = (dir.join("old file.txt"), dir.join("new.txt"));
        std::fs::write(&old, b"").unwrap();
        std::fs::write(&new, b"").unwrap();
        let uri = |p: &Path| format!("file://{}", p.display()).replace(' ', "%20");
        let list = dir.join(FILE_NAME);
        let gone = dir.join("gone.txt");
        std::fs::write(
            &list,
            xbel(&[
                (&uri(&old), "2021-05-01T10:00:00Z"),
                ("https://example.org/page", "2030-01-01T00:00:00Z"),
                (&uri(&gone), "2029-01-01T00:00:00Z"),
                (&uri(&new), "2024-02-29T23:59:59.123456Z"),
            ]),
        )
        .unwrap();
        let files = read(&list, 10).unwrap();
        let paths: Vec<&Path> = files.iter().map(|f| f.path.as_path()).collect();
        assert_eq!(paths, [new.as_path(), old.as_path()]);
        let expected = SystemTime::UNIX_EPOCH + Duration::from_secs(1_709_251_199);
        assert_eq!(files.first().map(|f| f.used), Some(expected));
        assert_eq!(read(&list, 1).unwrap().len(), 1);
    }

    #[test]
    fn a_missing_list_is_empty_and_a_broken_one_an_error() {
        let dir = crate::test_support::scratch_dir("recent-broken");
        assert!(read(&dir.join("none.xbel"), 10).unwrap().is_empty());
        let broken = dir.join("broken.xbel");
        std::fs::write(&broken, "<xbel><bookmark").unwrap();
        assert!(matches!(read(&broken, 10), Err(RecentError::Parse { .. })));
    }

    #[test]
    fn uris_and_times() {
        assert_eq!(
            file_uri_to_path("file:///a%20b/%C5%BC.txt"),
            Some(PathBuf::from("/a b/ż.txt"))
        );
        assert_eq!(file_uri_to_path("file://localhost/x"), Some(PathBuf::from("/x")));
        assert_eq!(file_uri_to_path("file://host/x"), None);
        assert_eq!(file_uri_to_path("file:///bad%2"), None);
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(SystemTime::UNIX_EPOCH));
        assert_eq!(parse_rfc3339("2000-13-01T00:00:00Z"), None);
        assert_eq!(parse_rfc3339("garbage"), None);
    }
}
