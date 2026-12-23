//! What an archive or a folder holds, for the quick preview: archives are listed by the same tools that extract them.

use std::{
    cmp::Ordering,
    collections::HashSet,
    io::{BufRead, BufReader},
    path::{Component, Path},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

use crate::natural;

/// More are not listed: nobody reads them in a preview, and a big compressed archive takes long to go through.
const MAX_ITEMS: usize = 2000;
/// A listing that takes longer (an archive of many gigabytes read to its end) shows what was found by then.
const TIME_LIMIT: Duration = Duration::from_secs(10);
/// The fields of a `tar --verbose` line before the name: mode, owner, size, date and time.
const TAR_FIELDS: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The name alone; `depth` folders of the listing are around it.
    pub name: String,
    pub depth: usize,
    pub dir: bool,
    pub size: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub items: Vec<Item>,
    pub folders: usize,
    pub files: usize,
    pub bytes: u64,
    /// There is more than `items`.
    pub more: bool,
}

/// An item as listed: its path inside the archive or folder.
struct Found {
    path: Vec<String>,
    dir: bool,
    size: u64,
}

impl Found {
    fn new(path: &str, dir: bool, size: u64) -> Option<Self> {
        let path: Vec<String> = Path::new(path)
            .components()
            .filter_map(|part| match part {
                Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        (!path.is_empty()).then_some(Self { path, dir, size })
    }

    fn is_dir_at(&self, level: usize) -> bool {
        self.dir || level + 1 < self.path.len()
    }
}

/// Folders before files at every level, each folder followed by what it holds.
fn tree_order(a: &Found, b: &Found) -> Ordering {
    for (level, (left, right)) in a.path.iter().zip(&b.path).enumerate() {
        let order = b
            .is_dir_at(level)
            .cmp(&a.is_dir_at(level))
            .then_with(|| natural::cmp(&natural::fold(left), &natural::fold(right), left, right));
        if order != Ordering::Equal {
            return order;
        }
    }
    a.path.len().cmp(&b.path.len())
}

/// Many archives name only the files, so the folders around them are added.
fn with_parents(found: Vec<Found>) -> Vec<Found> {
    let mut known: HashSet<Vec<String>> = found.iter().filter(|f| f.dir).map(|f| f.path.clone()).collect();
    let mut all = found;
    for at in 0..all.len() {
        let Some(mut parent) = all.get(at).map(|f| f.path.clone()) else {
            break;
        };
        parent.pop();
        while !parent.is_empty() && known.insert(parent.clone()) {
            all.push(Found {
                path: parent.clone(),
                dir: true,
                size: 0,
            });
            parent.pop();
        }
    }
    all
}

impl Contents {
    fn of(found: Vec<Found>, more: bool) -> Self {
        let mut found = with_parents(found);
        found.sort_by(tree_order);
        let folders = found.iter().filter(|f| f.dir).count();
        Self {
            folders,
            files: found.len() - folders,
            bytes: found.iter().filter(|f| !f.dir).map(|f| f.size).sum(),
            more,
            items: found
                .into_iter()
                .filter_map(|mut f| {
                    let name = f.path.pop()?;
                    Some(Item {
                        name,
                        depth: f.path.len(),
                        dir: f.dir,
                        size: f.size,
                    })
                })
                .collect(),
        }
    }

    pub fn of_folder(folder: &Path, show_hidden: bool) -> std::io::Result<Self> {
        let mut entries = std::fs::read_dir(folder)?
            .flatten()
            .filter(|entry| show_hidden || !entry.file_name().to_string_lossy().starts_with('.'));
        let found = entries
            .by_ref()
            .take(MAX_ITEMS)
            .filter_map(|entry| {
                let meta = std::fs::metadata(entry.path()).or_else(|_| entry.metadata()).ok()?;
                Some(Found {
                    path: vec![entry.file_name().to_string_lossy().into_owned()],
                    dir: meta.is_dir(),
                    size: meta.len(),
                })
            })
            .collect();
        Ok(Self::of(found, entries.next().is_some()))
    }

    /// `None` when the archive cannot be read, for example because its list of names is encrypted.
    pub fn of_archive(archive: &Path) -> Option<Self> {
        let (found, more) = if crate::archive::is_tar(archive) {
            let mut tar = Command::new("tar");
            tar.args([
                "--list",
                "--verbose",
                "--numeric-owner",
                "--force-local",
                "--quoting-style=literal",
                "--file",
            ])
            .arg(archive);
            listed(tar, |lines, found| {
                for line in lines {
                    if !found.push(tar_line(&line)) {
                        break;
                    }
                }
            })
        } else {
            let mut seven_zip = Command::new(crate::archive::seven_zip());
            // the empty password keeps it from asking for one
            seven_zip.args(["l", "-slt", "-ba", "-p", "--"]).arg(archive);
            listed(seven_zip, seven_zip_items)
        }?;
        Some(Self::of(found, more))
    }
}

/// The items read so far, up to the most a preview shows.
#[derive(Default)]
struct Collected {
    found: Vec<Found>,
    full: bool,
}

impl Collected {
    /// Whether there is room for another one.
    fn push(&mut self, item: Option<Found>) -> bool {
        if self.found.len() == MAX_ITEMS {
            self.full |= item.is_some();
            return !self.full;
        }
        self.found.extend(item);
        true
    }
}

/// Runs a tool that lists an archive and reads its output; `None` when it failed.
fn listed(
    mut command: Command,
    read: impl FnOnce(&mut dyn Iterator<Item = String>, &mut Collected),
) -> Option<(Vec<Found>, bool)> {
    let mut child = command
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let output = child.stdout.take()?;
    let (done, ended) = mpsc::channel::<()>();
    let watch = std::thread::spawn(move || {
        let late = ended.recv_timeout(TIME_LIMIT) == Err(mpsc::RecvTimeoutError::Timeout);
        if late {
            let _ = child.kill();
        }
        (late, child.wait())
    });
    let mut collected = Collected::default();
    {
        let mut lines = BufReader::new(output)
            .split(b'\n')
            .map_while(Result::ok)
            .map(|line| String::from_utf8_lossy(&line).into_owned());
        read(&mut lines, &mut collected);
    }
    // the tool ends by itself: at its end, or by writing to the output closed just now
    drop(done);
    let (late, status) = watch.join().ok()?;
    let complete = status.is_ok_and(|status| status.success());
    (complete || late || collected.full).then_some((collected.found, late || collected.full))
}

/// `-rw-r--r-- 0/0  3 2026-12-23 05:01 folder/a b.txt`
fn tar_line(line: &str) -> Option<Found> {
    let mut rest = line;
    let mut fields = [""; TAR_FIELDS];
    for field in &mut fields {
        let (word, after) = rest.trim_start().split_once(' ')?;
        (*field, rest) = (word, after);
    }
    let [mode, _, size, ..] = fields;
    let name = if mode.starts_with('l') {
        rest.split(" -> ").next().unwrap_or(rest)
    } else {
        rest
    };
    Found::new(name, mode.starts_with('d'), size.parse().unwrap_or(0))
}

/// Blocks of `Key = value` lines, each beginning with the path of an item.
fn seven_zip_items(lines: &mut dyn Iterator<Item = String>, found: &mut Collected) {
    let mut path: Option<String> = None;
    let (mut dir, mut size) = (false, 0);
    for line in lines {
        let line = line.trim_end_matches('\r');
        let Some((key, value)) = line.split_once(" = ") else {
            continue;
        };
        match key {
            "Path" => {
                if let Some(last) = path.replace(value.to_owned())
                    && !found.push(Found::new(&last, dir, size))
                {
                    return;
                }
                (dir, size) = (false, 0);
            }
            "Size" => size = value.parse().unwrap_or(0),
            "Folder" => dir |= value == "+",
            "Attributes" => dir |= value.starts_with('D'),
            _ => {}
        }
    }
    found.push(path.and_then(|last| Found::new(&last, dir, size)));
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf, process::Command};

    use super::{Contents, MAX_ITEMS};

    fn tree(name: &str) -> PathBuf {
        let dir = crate::tests::test_root().join(format!("mykrut-contents-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("top/inner")).unwrap();
        fs::write(dir.join("top/a b.txt"), "abc").unwrap();
        fs::write(dir.join("top/inner/żółw -> x.txt"), "12345").unwrap();
        std::os::unix::fs::symlink("a b.txt", dir.join("top/link")).unwrap();
        dir
    }

    fn shown(contents: &Contents) -> Vec<(usize, &str)> {
        contents.items.iter().map(|i| (i.depth, i.name.as_str())).collect()
    }

    #[test]
    fn archives_are_listed_as_a_tree_with_folders_first() {
        let dir = tree("archives");
        let made = |program: &str, args: &[&str]| {
            let status = Command::new(program)
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap()
                .status;
            assert!(status.success(), "{program} {args:?}");
        };
        made("tar", &["-czf", "x.tar.gz", "top"]);
        made(crate::archive::seven_zip(), &["a", "-snl", "x.zip", "top"]);
        made(crate::archive::seven_zip(), &["a", "-snl", "x.7z", "top"]);
        for name in ["x.tar.gz", "x.zip", "x.7z"] {
            let contents = Contents::of_archive(&dir.join(name)).unwrap();
            let expected = [
                (0, "top"),
                (1, "inner"),
                (2, "żółw -> x.txt"),
                (1, "a b.txt"),
                (1, "link"),
            ];
            assert_eq!(shown(&contents), expected, "{name}");
            assert_eq!(
                (contents.folders, contents.files, contents.more),
                (2, 3, false),
                "{name}"
            );
            assert!(contents.bytes >= 8, "{name}");
        }
        fs::write(dir.join("broken.zip"), "not an archive").unwrap();
        assert_eq!(Contents::of_archive(&dir.join("broken.zip")), None);
        made(
            crate::archive::seven_zip(),
            &["a", "-psecret", "-mhe=on", "locked.7z", "top"],
        );
        assert_eq!(Contents::of_archive(&dir.join("locked.7z")), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_big_archive_is_listed_up_to_the_limit_and_a_folder_one_level_deep() {
        let dir = tree("limit");
        for i in 0..=MAX_ITEMS {
            fs::write(dir.join(format!("top/inner/{i}")), "").unwrap();
        }
        let status = Command::new("tar")
            .args(["-cf", "x.tar", "top"])
            .current_dir(&dir)
            .status()
            .unwrap();
        assert!(status.success());
        let contents = Contents::of_archive(&dir.join("x.tar")).unwrap();
        assert!(contents.more && contents.items.len() >= MAX_ITEMS);
        fs::write(dir.join("top/.hidden"), "").unwrap();
        let folder = Contents::of_folder(&dir.join("top"), false).unwrap();
        assert_eq!(shown(&folder), [(0, "inner"), (0, "a b.txt"), (0, "link")]);
        assert_eq!(folder.bytes, 6, "a link counts as the file it leads to");
        assert_eq!(Contents::of_folder(&dir.join("top"), true).unwrap().files, 3);
        fs::remove_dir_all(&dir).unwrap();
    }
}
