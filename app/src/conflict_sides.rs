//! The two items of a copy conflict side by side in the dialog: size and modification time of the item already in
//! the destination and of the one that would replace it (Nautilus' "Original file" / "Replace with").

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use mykrut_core::FileEntry;
use zelazo::{
    app::{Element, Space, ViewCx},
    widgets::{column, label, muted, row},
};

use crate::{
    date_format::DateFormat,
    format_util::human_size,
    i18n::tr,
    model::{FileManager, Msg},
    view::fill,
};

/// Side of the icon or thumbnail above each item's facts.
const PICTURE: u32 = 48;

/// One item of a conflict, read on the worker thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub is_dir: bool,
    /// For its icon; None when the link itself could not be read.
    pub entry: Option<FileEntry>,
}

impl Side {
    pub fn read(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Self {
            size: meta.len(),
            modified: meta.modified().ok(),
            is_dir: meta.is_dir(),
            entry: mykrut_core::LocalFs::entry_for(path).ok(),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    pub existing: Option<Side>,
    pub incoming: Option<Side>,
}

impl Sides {
    pub fn read(existing: &Path, incoming: Option<&Path>) -> Self {
        Self {
            existing: Side::read(existing),
            incoming: incoming.and_then(Side::read),
        }
    }
}

/// The source item that would land on `existing`: a copied item itself, or an item inside a copied folder that is
/// being merged into an existing one.
pub fn incoming_of(sources: &[PathBuf], dest: &Path, existing: &Path) -> Option<PathBuf> {
    let inside = existing.strip_prefix(dest).ok()?;
    let top = inside.components().next()?;
    let source = sources.iter().find(|s| s.file_name() == Some(top.as_os_str()))?;
    Some(source.parent()?.join(inside))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Age {
    Newer,
    Older,
    Same,
}

/// Whole seconds: two copies made a moment apart are the same age to the reader.
fn age(this: Option<SystemTime>, other: Option<SystemTime>) -> Option<Age> {
    let secs = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    match secs(this?).cmp(&secs(other?)) {
        std::cmp::Ordering::Greater => Some(Age::Newer),
        std::cmp::Ordering::Less => Some(Age::Older),
        std::cmp::Ordering::Equal => Some(Age::Same),
    }
}

fn card(
    manager: &FileManager,
    cx: &ViewCx,
    key: &str,
    title: &str,
    side: Option<&Side>,
    other: Option<&Side>,
) -> Element<Msg> {
    let mut lines: Vec<Element<Msg>> = side
        .and_then(|s| s.entry.as_ref())
        .map(|entry| manager.entry_picture(key, entry, PICTURE, PICTURE))
        .into_iter()
        .collect();
    lines.push(label(&format!("{key}-title"), title.to_owned()));
    if let Some(side) = side {
        let size = if side.is_dir {
            tr("Folder").to_owned()
        } else {
            human_size(side.size)
        };
        lines.push(muted(&format!("{key}-size"), size));
        if let Some(modified) = side.modified {
            let mut date = DateFormat::Full.text(modified);
            match age(side.modified, other.and_then(|o| o.modified)) {
                Some(Age::Newer) => date = crate::i18n::trf("{date}, newer", &[("date", &date)]),
                Some(Age::Older) => date = crate::i18n::trf("{date}, older", &[("date", &date)]),
                Some(Age::Same) | None => {}
            }
            lines.push(muted(&format!("{key}-modified"), date).ellipsis());
        }
    } else {
        lines.push(muted(&format!("{key}-size"), tr("Unknown")));
    }
    fill(column(cx, key, Space::Xs, lines))
}

/// Both items side by side, or `None` when neither could be read.
pub fn view(manager: &FileManager, cx: &ViewCx, sides: &Sides) -> Option<Element<Msg>> {
    if sides.existing.is_none() && sides.incoming.is_none() {
        return None;
    }
    let (existing, incoming) = (sides.existing.as_ref(), sides.incoming.as_ref());
    Some(row(
        cx,
        "conflict-sides",
        Space::Md,
        [
            card(manager, cx, "conflict-existing", tr("Original"), existing, incoming),
            card(manager, cx, "conflict-incoming", tr("Replace with"), incoming, existing),
        ],
    ))
}

/// The dialog's title, as Nautilus asks it: replace a file or a folder, or merge two folders.
pub fn title(sides: &Sides, name: &str) -> String {
    let dir = |side: &Option<Side>| side.as_ref().is_some_and(|s| s.is_dir);
    let question = match (dir(&sides.existing), dir(&sides.incoming)) {
        (true, true) => "Merge folder \"{name}\"?",
        (true, false) => "Replace folder \"{name}\"?",
        (false, _) => "Replace file \"{name}\"?",
    };
    crate::i18n::trf(question, &[("name", name)])
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::incoming_of;

    #[test]
    fn the_incoming_item_is_found_for_a_top_level_item_and_inside_a_merged_folder() {
        let sources = [PathBuf::from("/src/a.txt"), PathBuf::from("/src/photos")];
        let dest = Path::new("/dst");
        assert_eq!(
            incoming_of(&sources, dest, Path::new("/dst/a.txt")),
            Some(PathBuf::from("/src/a.txt"))
        );
        assert_eq!(
            incoming_of(&sources, dest, Path::new("/dst/photos/2024/x.jpg")),
            Some(PathBuf::from("/src/photos/2024/x.jpg"))
        );
        assert_eq!(incoming_of(&sources, dest, Path::new("/dst/other.txt")), None);
        assert_eq!(incoming_of(&sources, dest, Path::new("/elsewhere/a.txt")), None);
    }
}
