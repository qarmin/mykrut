//! The TOML files of the settings, bookmarks, stars and the like. Every window is a process of its own and keeps them in
//! memory, so a save writes only what this window changed into what the file holds by then. A file that cannot be read
//! is set aside instead of being lost with the next save.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use serde::{Serialize, de::DeserializeOwned};
use toml::{Table, Value};

const BROKEN_SUFFIX: &str = "broken";
/// What names an entry of a list of tables: of the bookmarks and of the servers.
const ENTRY_IDS: [&str; 2] = ["path", "uri"];

/// What this window last read from or wrote to each file.
static KNOWN: Mutex<BTreeMap<PathBuf, Table>> = Mutex::new(BTreeMap::new());
/// The broken contents already copied, so opening and then saving a broken file keeps one copy.
static KEPT: Mutex<BTreeMap<PathBuf, Vec<u8>>> = Mutex::new(BTreeMap::new());
/// The copies of files that could not be read, until the window tells about them.
static SET_ASIDE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn lock<T>(shared: &'static Mutex<T>) -> MutexGuard<'static, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How lists changed in two windows are put together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lists {
    /// One value, such as the widths of the columns: the later one wins.
    Whole,
    /// Entries of their own: those added and taken out here are added to and taken out of the others.
    Entries,
}

enum Content {
    Missing,
    Broken,
    Good(Table),
}

fn content(path: &Path) -> Content {
    let waiting = crate::write_later::waiting(path).map(|text| text.to_string());
    let text = match waiting.map_or_else(|| std::fs::read(path), |text| Ok(text.into_bytes())) {
        Ok(text) => text,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(error = %e, path = %path.display(), "could not read the file");
            }
            return Content::Missing;
        }
    };
    let parsed = std::str::from_utf8(&text).ok().map(toml::from_str);
    match parsed {
        Some(Ok(table)) => Content::Good(table),
        Some(Err(err)) => {
            tracing::warn!(%err, path = %path.display(), "malformed file");
            Content::Broken
        }
        None => Content::Broken,
    }
}

/// Copies a file that cannot be read to `NAME.broken`, for the user to repair.
fn set_aside(path: &Path) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let Ok(text) = std::fs::read(path) else {
        return;
    };
    if lock(&KEPT).insert(path.to_path_buf(), text.clone()).as_ref() == Some(&text) {
        return;
    }
    let copy = mykrut_core::unique_destination(dir, format!("{}.{BROKEN_SUFFIX}", name.to_string_lossy()));
    match std::fs::write(&copy, text) {
        Ok(()) => lock(&SET_ASIDE).push(copy),
        Err(e) => tracing::warn!(error = %e, path = %path.display(), "could not keep a copy of the broken file"),
    }
}

/// The copies [`set_aside`] made in `dir` since the last call.
pub fn take_set_aside(dir: &Path) -> Vec<PathBuf> {
    let mut all = lock(&SET_ASIDE);
    let (here, elsewhere) = all.drain(..).partition(|path| path.starts_with(dir));
    *all = elsewhere;
    here
}

/// Reads the file for this window to work with. A missing or broken one gives the default.
pub fn open<T: DeserializeOwned + Default>(path: &Path) -> T {
    let table = match content(path) {
        Content::Good(table) => table,
        Content::Missing => Table::new(),
        Content::Broken => {
            set_aside(path);
            Table::new()
        }
    };
    let value = table.clone().try_into().unwrap_or_else(|err| {
        tracing::warn!(%err, path = %path.display(), "unexpected values, using the defaults");
        set_aside(path);
        T::default()
    });
    lock(&KNOWN).insert(path.to_path_buf(), table);
    value
}

/// What the file holds now, for changing a part of it.
pub fn peek<T: DeserializeOwned + Default>(path: &Path) -> T {
    match content(path) {
        Content::Good(table) => table.try_into().unwrap_or_default(),
        Content::Missing | Content::Broken => T::default(),
    }
}

/// The text to write for `value`, with what other windows changed since this one read or wrote the file; `None` when
/// the file says the same already.
pub fn text_for<T: Serialize>(path: &Path, value: &T, lists: Lists) -> std::io::Result<Option<String>> {
    let mine = toml::to_string(value).map_err(std::io::Error::other)?;
    // through the text, since numbers are rounded there
    let mine: Table = toml::from_str(&mine).map_err(std::io::Error::other)?;
    let mut all = lock(&KNOWN);
    let theirs = match content(path) {
        Content::Good(table) => Some(table),
        Content::Missing => None,
        Content::Broken => {
            set_aside(path);
            None
        }
    };
    let Some(theirs) = theirs else {
        let text = toml::to_string_pretty(&mine).map_err(std::io::Error::other)?;
        all.insert(path.to_path_buf(), mine);
        return Ok(Some(text));
    };
    let known = all.entry(path.to_path_buf()).or_insert_with(|| theirs.clone());
    let together = merged(known, &mine, &theirs, lists);
    let changes = together != theirs;
    // a value that only follows the file is not one this window works with
    known.retain(|key, _| mine.contains_key(key) || theirs.contains_key(key));
    for (key, value) in mine {
        if theirs.get(&key) != Some(&value) {
            known.insert(key, value);
        }
    }
    if !changes {
        return Ok(None);
    }
    toml::to_string_pretty(&together)
        .map(Some)
        .map_err(std::io::Error::other)
}

/// This window took over what another one wrote: what `value` and the file have in common is from now on what it changes.
pub fn agree<T: Serialize>(path: &Path, value: &T) {
    let mine = toml::to_string(value)
        .ok()
        .and_then(|text| toml::from_str::<Table>(&text).ok());
    let (Some(mine), Content::Good(theirs)) = (mine, content(path)) else {
        return;
    };
    let common = mine.into_iter().filter(|(key, value)| theirs.get(key) == Some(value));
    lock(&KNOWN).entry(path.to_path_buf()).or_default().extend(common);
}

/// Writes `value` at once, as [`text_for`] puts it together.
pub fn save<T: Serialize>(path: &Path, value: &T, lists: Lists) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match text_for(path, value, lists)? {
        Some(text) => crate::fs_atomic::write_atomic(path, text.as_bytes()),
        None => Ok(()),
    }
}

fn merged(base: &Table, mine: &Table, theirs: &Table, lists: Lists) -> Table {
    let keys: BTreeSet<&String> = mine.keys().chain(theirs.keys()).collect();
    let mut out = Table::new();
    for key in keys {
        let (was, ours, there) = (base.get(key), mine.get(key), theirs.get(key));
        let value = if ours == was {
            there.cloned()
        } else if there == was {
            ours.cloned()
        } else {
            match (ours, there) {
                (Some(Value::Table(ours)), Some(Value::Table(there))) => {
                    let empty = Table::new();
                    let was = was.and_then(Value::as_table).unwrap_or(&empty);
                    Some(Value::Table(merged(was, ours, there, lists)))
                }
                (Some(Value::Array(ours)), Some(Value::Array(there))) if lists == Lists::Entries => {
                    let was = was.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
                    Some(Value::Array(merged_entries(was, ours, there)))
                }
                _ => ours.cloned(),
            }
        };
        if let Some(value) = value {
            out.insert(key.clone(), value);
        }
    }
    out
}

/// What tells an entry from the others of its list.
fn id_of(entry: &Value) -> &Value {
    ENTRY_IDS.iter().find_map(|key| entry.get(key)).unwrap_or(entry)
}

fn merged_entries(was: &[Value], ours: &[Value], there: &[Value]) -> Vec<Value> {
    fn of<'a>(list: &'a [Value], entry: &Value) -> Option<&'a Value> {
        list.iter().find(|other| id_of(other) == id_of(entry))
    }
    let kept = there
        .iter()
        .filter_map(|entry| match (of(was, entry), of(ours, entry)) {
            (Some(_), None) => None,
            (old, Some(new)) if old != Some(new) => Some(new.clone()),
            _ => Some(entry.clone()),
        });
    let added = ours
        .iter()
        .filter(|entry| of(was, entry).is_none() && of(there, entry).is_none());
    kept.chain(added.cloned()).collect()
}

/// When files last changed, to notice what another window wrote.
#[derive(Debug, Default)]
pub struct Stamps(BTreeMap<PathBuf, Option<(SystemTime, u64)>>);

impl Stamps {
    /// Whether `path` changed since the last call; never at the first one.
    pub fn changed(&mut self, path: &Path) -> bool {
        let now = std::fs::metadata(path)
            .ok()
            .and_then(|meta| Some((meta.modified().ok()?, meta.len())));
        self.0
            .insert(path.to_path_buf(), now)
            .is_some_and(|before| before != now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> Table {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn only_what_changed_here_is_written_over_what_another_window_wrote() {
        let dir = crate::tests::fixture("config-merge");
        let path = dir.join("settings.toml");
        std::fs::write(&path, "dark = true\nrow = 24\nwidths = [1, 2]\n[views]\na = 1\nb = 1\n").unwrap();
        let mut mine: Table = open(&path);
        std::fs::write(
            &path,
            "dark = false\nrow = 24\nwidths = [1, 2]\n[views]\na = 1\nb = 2\n",
        )
        .unwrap();
        mine.insert("row".into(), 30.into());
        mine.insert("widths".into(), vec![3, 4].into());
        mine["views"].as_table_mut().unwrap().insert("c".into(), 1.into());
        save(&path, &mine, Lists::Whole).unwrap();
        let expected = table("dark = false\nrow = 30\nwidths = [3, 4]\n[views]\na = 1\nb = 2\nc = 1\n");
        assert_eq!(peek::<Table>(&path), expected);
        // this window still works with its own `dark`, which must not come back with the next change
        mine.insert("row".into(), 31.into());
        save(&path, &mine, Lists::Whole).unwrap();
        assert_eq!(peek::<Table>(&path)["dark"], false.into());
        assert_eq!(peek::<Table>(&path)["row"], 31.into());
        // a part changed in what the file holds leaves the rest to its owner
        let mut now: Table = peek(&path);
        now.insert("size".into(), 5.into());
        save(&path, &now, Lists::Whole).unwrap();
        save(&path, &mine, Lists::Whole).unwrap();
        assert_eq!(peek::<Table>(&path)["dark"], false.into());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn entries_added_renamed_and_taken_out_in_two_windows_are_all_kept() {
        let entries = |names: &[(&str, &str)]| -> Vec<Value> {
            let one = |(path, name): &(&str, &str)| table(&format!("path = '{path}'\nname = '{name}'")).into();
            names.iter().map(one).collect()
        };
        let was = entries(&[("/a", "a"), ("/b", "b"), ("/c", "c")]);
        let ours = entries(&[("/b", "B"), ("/c", "c"), ("/new", "n")]);
        let there = entries(&[("/c", "c"), ("/a", "a"), ("/b", "b"), ("/other", "o")]);
        assert_eq!(
            merged_entries(&was, &ours, &there),
            entries(&[("/c", "c"), ("/b", "B"), ("/other", "o"), ("/new", "n")])
        );
    }

    #[test]
    fn a_broken_file_is_kept_as_a_copy_before_it_is_written_again() {
        let dir = crate::tests::fixture("config-broken");
        let path = dir.join("bookmarks.toml");
        for text in ["[[bookmark]\n", "a = "] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(open::<Table>(&path), Table::new());
            save(&path, &table("a = 1"), Lists::Entries).unwrap();
            let copies = take_set_aside(&dir);
            assert_eq!(copies.len(), 1);
            assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), text);
            assert_eq!(peek::<Table>(&path), table("a = 1"));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
