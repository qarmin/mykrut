//! Colors given to folders (Nemo on Linux Mint has the same in the item menu): `folder_colors.toml` next to the
//! bookmarks, drawn by painting the bundled folder icons over, or with the colored folders of the system icon theme.
//!
//! Missing or malformed files load as empty, a color this version does not know is dropped; a path that is not UTF-8
//! cannot get a color (TOML strings).

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use zelazo::app::{Element, Task};

use crate::{
    icons::{self, Look, Marks},
    model::{FileManager, Msg},
    side_menu::SideEntry,
    undo_op::UndoOp,
};

const FILE_NAME: &str = "folder_colors.toml";

/// The shades of the bundled folder icons: the back and the details, then the front.
const BACK_SHADES: [&str; 6] = ["#e0962f", "#e89a30", "#e98f2c", "#d98f2a", "#e6a23c", "#f2a72a"];
const FRONT_SHADES: [&str; 2] = ["#f6b541", "#fbc564"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderColor {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Brown,
    Gray,
}

impl FolderColor {
    pub const ALL: [Self; 10] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Purple,
        Self::Pink,
        Self::Brown,
        Self::Gray,
    ];

    /// Names the color in the settings file, the painted icons and the icon themes (`folder-blue`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Teal => "teal",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::Brown => "brown",
            Self::Gray => "grey",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.id() == id)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Teal => "Teal",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::Brown => "Brown",
            Self::Gray => "Gray",
        }
    }

    /// The back and the front of the folder.
    const fn shades(self) -> (&'static str, &'static str) {
        match self {
            Self::Red => ("#b93a36", "#e2605a"),
            Self::Orange => ("#cc5a1c", "#f08243"),
            Self::Yellow => ("#c9a51f", "#f2d648"),
            Self::Green => ("#4a8f3a", "#76bb62"),
            Self::Teal => ("#1f8a80", "#45b8ab"),
            Self::Blue => ("#2f6fb8", "#5a9fe6"),
            Self::Purple => ("#7350ac", "#a07fd8"),
            Self::Pink => ("#bf4a83", "#e87fb0"),
            Self::Brown => ("#7d5a3c", "#aa8361"),
            Self::Gray => ("#737a82", "#a3aab2"),
        }
    }

    /// A bundled folder icon in this color.
    pub fn paint(self, svg: &str) -> String {
        let (back, front) = self.shades();
        let painted = BACK_SHADES
            .iter()
            .fold(svg.to_owned(), |svg, shade| svg.replace(shade, back));
        FRONT_SHADES
            .iter()
            .fold(painted, |svg, shade| svg.replace(shade, front))
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FolderColors(BTreeMap<String, FolderColor>);

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

impl FolderColors {
    pub fn get(&self, folder: &Path) -> Option<FolderColor> {
        self.0.get(folder.to_str()?).copied()
    }

    /// Gives `folders` a color, or their default look back; whether anything changed.
    pub fn set(&mut self, folders: &[PathBuf], color: Option<FolderColor>) -> bool {
        folders
            .iter()
            .filter_map(|folder| folder.to_str())
            .fold(false, |changed, folder| {
                let before = match color {
                    Some(color) => self.0.insert(folder.to_owned(), color),
                    None => self.0.remove(folder),
                };
                changed || before != color
            })
    }

    /// Follows folders an operation renamed or moved.
    fn follow(&mut self, op: &UndoOp, undone: bool) -> bool {
        let moved: Vec<(String, String)> = self
            .0
            .keys()
            .filter_map(|old| {
                let new = op.relocated(Path::new(old), undone)?;
                Some((old.clone(), new.to_str()?.to_owned()))
            })
            .collect();
        // all taken out first: two folders may have swapped their names
        let colors: Vec<_> = moved
            .iter()
            .filter_map(|(old, new)| Some((new.clone(), self.0.remove(old)?)))
            .collect();
        self.0.extend(colors);
        !moved.is_empty()
    }

    fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let saved: Saved = toml::from_str(text)?;
        Ok(Self(
            saved
                .colors
                .into_iter()
                .filter_map(|(path, id)| Some((path, FolderColor::from_id(&id)?)))
                .collect(),
        ))
    }

    fn to_toml(&self) -> Result<String, toml::ser::Error> {
        let colors = self
            .0
            .iter()
            .map(|(path, color)| (path.clone(), color.id().to_owned()))
            .collect();
        toml::to_string_pretty(&Saved { colors })
    }
}

fn file() -> Option<PathBuf> {
    crate::bookmarks::config_dir().map(|d| d.join(FILE_NAME))
}

pub fn load() -> FolderColors {
    let Some(text) = file().and_then(|path| std::fs::read_to_string(path).ok()) else {
        return FolderColors::default();
    };
    FolderColors::parse(&text).unwrap_or_else(|err| {
        tracing::warn!(?err, "malformed {FILE_NAME}, starting empty");
        FolderColors::default()
    })
}

fn save(colors: &FolderColors) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("no XDG config dir"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = colors.to_toml().map_err(std::io::Error::other)?;
    crate::fs_atomic::write_atomic(&path, text.as_bytes())
}

impl FileManager {
    /// What the icon of the item at `path` shows besides its type.
    pub(crate) fn marks(&self, path: &Path) -> Marks<'_> {
        Marks {
            starred: self.starred.contains(path),
            pinned: self.pinned.contains(path),
            look: self.folder_look(path),
        }
    }

    pub(crate) fn folder_look(&self, folder: &Path) -> Look<'_> {
        Look {
            color: self.folder_colors.get(folder),
            picture: self.folder_pictures.get(folder),
        }
    }

    /// The icon of a folder outside a listing (tree, tabs, path suggestions): a place's own one, else a plain folder,
    /// or the look given to the folder.
    pub(crate) fn folder_icon(&self, key: impl Into<String>, folder: &Path, size: u32) -> Element<Msg> {
        icons::folder(key, self.place_icon(folder), self.folder_look(folder), size)
    }

    /// The color all the folders a menu acts on share, `None` when they differ or one has a picture instead.
    pub(crate) fn menu_color(&self) -> Option<Option<FolderColor>> {
        let folders = self.menu_folders();
        if folders.iter().any(|f| self.folder_pictures.chosen_for(f).is_some()) {
            return None;
        }
        let mut colors = folders.iter().map(|folder| self.folder_colors.get(folder));
        let first = colors.next()?;
        colors.all(|color| color == first).then_some(first)
    }

    /// The folders the open menu acts on: those of the sidebar entry, tree row or crumb it belongs to, else the
    /// selected ones.
    fn menu_folders(&self) -> Vec<PathBuf> {
        let menu = self.menu.as_ref();
        if let Some(folder) = menu.and_then(|m| m.folder.clone()) {
            return vec![folder];
        }
        match menu.and_then(|m| m.side.as_ref()) {
            Some(SideEntry::Place(path) | SideEntry::Bookmark(path)) => vec![path.clone()],
            Some(SideEntry::Trash(_) | SideEntry::Server(_) | SideEntry::Device(_)) => Vec::new(),
            None => self.selected_folders(),
        }
    }

    pub(crate) fn paint_folders(&mut self, folders: &[PathBuf], color: Option<FolderColor>) -> Task<Msg> {
        self.menu = None;
        self.picture_folders(folders, None);
        if self.folder_colors.set(folders, color)
            && let Err(e) = save(&self.folder_colors)
        {
            self.status_note = Some(crate::i18n::trf(
                "Could not save the folder colors: {error}",
                &[("error", &crate::errors::io(&e))],
            ));
        }
        Task::none()
    }

    /// Keeps the colors of folders an operation renamed or moved (`undone`: the operation was reversed).
    pub(crate) fn follow_colors(&mut self, op: &UndoOp, undone: bool) {
        if self.folder_colors.follow(op, undone)
            && let Err(e) = save(&self.folder_colors)
        {
            tracing::warn!(error = %e, "could not save the folder colors");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_folder_icon_is_painted_whole() {
        let folders: Vec<_> = crate::icon_files::FILES
            .iter()
            .filter(|(name, _)| name.starts_with("c-folder"))
            .collect();
        assert!(folders.len() > 5);
        for (name, svg) in folders {
            let painted = FolderColor::Blue.paint(std::str::from_utf8(svg).unwrap());
            let (back, front) = FolderColor::Blue.shades();
            let foreign: Vec<&str> = painted
                .split('"')
                .filter(|value| value.starts_with('#') && ![back, front, "#ffffff"].contains(value))
                .collect();
            assert!(foreign.is_empty(), "{name}: {foreign:?} is not painted over");
        }
    }

    #[test]
    fn colors_survive_the_file_and_an_unknown_one_is_dropped() {
        let mut colors = FolderColors::default();
        assert!(colors.set(&["/a/b \"c\"".into(), "/d".into()], Some(FolderColor::Gray)));
        assert!(!colors.set(&["/d".into()], Some(FolderColor::Gray)));
        assert_eq!(FolderColors::parse(&colors.to_toml().unwrap()).unwrap(), colors);
        let foreign = FolderColors::parse("[colors]\n\"/a\" = \"plaid\"\n\"/b\" = \"red\"").unwrap();
        assert_eq!(foreign.get(Path::new("/a")), None);
        assert_eq!(foreign.get(Path::new("/b")), Some(FolderColor::Red));
        assert!(colors.set(&["/d".into()], None));
        assert_eq!(colors.get(Path::new("/d")), None);
    }

    #[test]
    fn folders_that_swap_names_swap_colors_and_undo_swaps_them_back() {
        let mut colors = FolderColors::default();
        colors.set(&["/x/a".into()], Some(FolderColor::Red));
        colors.set(&["/x/b".into()], Some(FolderColor::Blue));
        let rename = |from: &str, to: &str| UndoOp::Rename {
            from: from.into(),
            to: to.into(),
        };
        let swap = UndoOp::Batch(vec![rename("/x/a", "/x/b"), rename("/x/b", "/x/a")]);
        assert!(colors.follow(&swap, false));
        assert_eq!(colors.get(Path::new("/x/a")), Some(FolderColor::Blue));
        assert_eq!(colors.get(Path::new("/x/b")), Some(FolderColor::Red));
        assert!(colors.follow(&swap, true));
        assert_eq!(colors.get(Path::new("/x/a")), Some(FolderColor::Red));
    }
}
