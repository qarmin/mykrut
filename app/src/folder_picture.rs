//! Pictures chosen as the icons of folders (Nemo and Nautilus offer the same in Properties): `folder_pictures.toml`
//! next to the folder colors. A picture that is gone or cannot be read leaves the folder its usual icon.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

use mykrut_core::{ThumbSize, display_thumbnail};
use serde::{Deserialize, Serialize};
use zelazo::{
    app::{Element, Task},
    ir::{
        Align, Dimension, Justify, LayoutStyle, Size, Style, Token,
        tokens::{color, radius},
    },
    raster::SharedAssets,
    scene::Rgba8Image,
};

use crate::{
    folder_pick::{Blocked, FolderPick, PickGoal},
    model::{FileManager, Msg},
    thumbs::Ready,
    undo_op::UndoOp,
};

const FILE_NAME: &str = "folder_pictures.toml";
const APP_NAME: &str = "mykrut";
/// The largest side a folder is drawn with in the grid.
const PICTURE_PX: u32 = 256;
/// Side of the sample of the chosen picture in the picture chooser.
const SAMPLE_PX: u32 = 72;

/// The pictures by folder, and the pixels of those read so far. They are read one after another, so a start with many
/// of them does not compete with the thumbnails of the folder shown.
#[derive(Debug, Default)]
pub struct FolderPictures {
    chosen: BTreeMap<String, String>,
    /// `None`: the file is gone or not a picture.
    read: HashMap<PathBuf, Option<Ready>>,
    waiting: Vec<PathBuf>,
    reading: Option<PathBuf>,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    pictures: BTreeMap<String, String>,
}

fn asset_name(picture: &Path) -> String {
    format!("folder-picture:{}", picture.display())
}

impl FolderPictures {
    fn new(chosen: BTreeMap<String, String>) -> Self {
        let mut pictures = Self {
            chosen,
            ..Self::default()
        };
        for picture in pictures.used() {
            pictures.want(&picture);
        }
        pictures
    }

    fn used(&self) -> HashSet<PathBuf> {
        self.chosen.values().map(PathBuf::from).collect()
    }

    pub fn chosen_for(&self, folder: &Path) -> Option<&Path> {
        self.chosen.get(folder.to_str()?).map(Path::new)
    }

    /// What to draw for `folder` once its picture was read.
    pub fn get(&self, folder: &Path) -> Option<&Ready> {
        self.read.get(self.chosen_for(folder)?)?.as_ref()
    }

    /// Gives `folders` a picture, or their usual icon back; whether anything changed.
    fn set(&mut self, folders: &[PathBuf], picture: Option<&str>) -> bool {
        if let Some(picture) = picture {
            self.want(Path::new(picture));
        }
        folders
            .iter()
            .filter_map(|folder| folder.to_str())
            .fold(false, |changed, folder| {
                let before = match picture {
                    Some(picture) => self.chosen.insert(folder.to_owned(), picture.to_owned()),
                    None => self.chosen.remove(folder),
                };
                changed || before.as_deref() != picture
            })
    }

    /// Every picture asked for so far was read.
    pub fn is_idle(&self) -> bool {
        self.reading.is_none() && self.waiting.is_empty()
    }

    fn want(&mut self, picture: &Path) {
        let known = self.read.contains_key(picture)
            || self.reading.as_deref() == Some(picture)
            || self.waiting.iter().any(|waiting| waiting == picture);
        if !known {
            self.waiting.push(picture.to_path_buf());
        }
    }

    /// Forgets the pixels of pictures no folder has.
    fn tidy(&mut self, shared: &SharedAssets) {
        let used = self.used();
        self.waiting.retain(|picture| used.contains(picture));
        self.read.retain(|picture, _| {
            let keep = used.contains(picture);
            if !keep {
                shared.remove(&asset_name(picture));
            }
            keep
        });
    }

    /// Follows folders and pictures an operation renamed or moved (a picture is often kept inside its folder).
    fn follow(&mut self, op: &UndoOp, undone: bool) -> bool {
        let moved = |path: &str| {
            op.relocated(Path::new(path), undone)
                .and_then(|new| new.to_str().map(str::to_owned))
        };
        let followed: BTreeMap<String, String> = self
            .chosen
            .iter()
            .map(|(folder, picture)| {
                (
                    moved(folder).unwrap_or_else(|| folder.clone()),
                    moved(picture).unwrap_or_else(|| picture.clone()),
                )
            })
            .collect();
        if followed == self.chosen {
            return false;
        }
        self.chosen = followed;
        for picture in self.used() {
            self.want(&picture);
        }
        true
    }

    fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str::<Saved>(text).map(|saved| Self::new(saved.pictures))
    }

    fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(&Saved {
            pictures: self.chosen.clone(),
        })
    }
}

fn file() -> Option<PathBuf> {
    crate::bookmarks::config_dir().map(|d| d.join(FILE_NAME))
}

pub fn load() -> FolderPictures {
    let Some(text) = file().and_then(|path| std::fs::read_to_string(path).ok()) else {
        return FolderPictures::default();
    };
    FolderPictures::parse(&text).unwrap_or_else(|err| {
        tracing::warn!(?err, "malformed {FILE_NAME}, starting empty");
        FolderPictures::default()
    })
}

fn save(pictures: &FolderPictures) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("no XDG config dir"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = pictures.to_toml().map_err(std::io::Error::other)?;
    crate::fs_atomic::write_atomic(&path, text.as_bytes())
}

fn read(picture: &Path, shared: &SharedAssets) -> Option<Ready> {
    let image = display_thumbnail(picture, ThumbSize::Large, APP_NAME, PICTURE_PX)?;
    let (width, height) = (image.width(), image.height());
    let data = image.into_rgba8();
    let source = shared.replace(&asset_name(picture), Rgba8Image { width, height, data });
    Some(Ready { source, width, height })
}

impl FileManager {
    /// Starts reading the next picture; called after every message.
    pub(crate) fn read_folder_pictures(&mut self) -> Task<Msg> {
        let pictures = &mut self.folder_pictures;
        if pictures.reading.is_some() {
            return Task::none();
        }
        // the picture chosen last comes first: the chooser shows it
        let Some(picture) = pictures.waiting.pop() else {
            return Task::none();
        };
        pictures.reading = Some(picture.clone());
        let shared = self.thumbs.shared.clone();
        Task::run(move || {
            let ready = read(&picture, &shared);
            Msg::FolderPictureRead(picture, ready)
        })
    }

    pub(crate) fn folder_picture_read(&mut self, picture: PathBuf, ready: Option<Ready>) {
        self.folder_pictures.reading = None;
        self.folder_pictures.read.insert(picture, ready);
        if self.folder_pick.is_none() {
            self.folder_pictures.tidy(&self.thumbs.shared);
        }
    }

    pub(crate) fn picture_folders(&mut self, folders: &[PathBuf], picture: Option<&Path>) {
        let picture = match picture.map(|path| path.to_str().ok_or(path)) {
            None => None,
            Some(Ok(picture)) => Some(picture),
            Some(Err(path)) => {
                self.status_note = Some(crate::i18n::trf(
                    "The name of {file} is not valid UTF-8, it cannot be the icon of a folder",
                    &[("file", &path.display().to_string())],
                ));
                return;
            }
        };
        if self.folder_pictures.set(folders, picture)
            && let Err(e) = save(&self.folder_pictures)
        {
            self.status_note = Some(crate::i18n::trf(
                "Could not save the folder icons: {error}",
                &[("error", &crate::errors::io(&e))],
            ));
        }
        self.folder_pictures.tidy(&self.thumbs.shared);
    }

    pub(crate) fn follow_pictures(&mut self, op: &UndoOp, undone: bool) {
        if self.folder_pictures.follow(op, undone)
            && let Err(e) = save(&self.folder_pictures)
        {
            tracing::warn!(error = %e, "could not save the folder icons");
        }
    }

    /// Reads the picture chosen in the chooser, for its sample.
    pub(crate) fn sample_picked_picture(&mut self) {
        if let Some(picture) = self.folder_pick.as_ref().and_then(FolderPick::picture) {
            self.folder_pictures.want(&picture);
        }
    }

    pub(crate) fn picture_chooser_closed(&mut self) {
        self.folder_pictures.tidy(&self.thumbs.shared);
    }

    /// Why the chooser cannot be confirmed, also when the chosen picture turned out to be unreadable.
    pub(crate) fn pick_blocked(&self, pick: &FolderPick) -> Option<Blocked> {
        pick.blocked().or_else(|| {
            let read = self.folder_pictures.read.get(&pick.picture()?)?;
            read.is_none().then_some(Blocked::Unreadable)
        })
    }

    /// "Icon of Music", or how many folders get the picture.
    pub(crate) fn picture_title(pick: &FolderPick) -> String {
        match pick.paths.as_slice() {
            [folder] => crate::i18n::trf(
                "Icon of {name}",
                &[(
                    "name",
                    &folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy(),
                )],
            ),
            folders => crate::i18n::trn(folders.len() as u64, "Icon of {n} folder", "Icon of {n} folders", &[]),
        }
    }

    /// The chosen picture, in a square that is there from the start so that the dialog keeps its height.
    pub(crate) fn picture_sample(&self, pick: &FolderPick) -> Option<Element<Msg>> {
        if pick.goal != PickGoal::Picture {
            return None;
        }
        let ready = pick
            .picture()
            .and_then(|picture| self.folder_pictures.read.get(&picture)?.as_ref());
        let side = Dimension::Px(SAMPLE_PX as f32);
        Some(match ready {
            Some(ready) => crate::thumb_art::squared("pick-sample", ready, SAMPLE_PX, crate::icons::Marks::default()),
            None => Element::container("pick-sample-empty")
                .layout(LayoutStyle {
                    size: Size {
                        width: side,
                        height: side,
                    },
                    justify: Justify::Center,
                    align_items: Align::Center,
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some(Token::new(color::SURFACE_VARIANT)),
                    radius: Some(Token::new(radius::SM)),
                    ..Style::default()
                })
                .child(crate::icons::mono("pick-sample-icon", "image", SAMPLE_PX / 3)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_survive_the_file_and_each_is_read_once() {
        let mut pictures = FolderPictures::default();
        assert!(pictures.set(&["/a".into(), "/b \"c\"".into()], Some("/x/cover.png")));
        assert!(!pictures.set(&["/a".into()], Some("/x/cover.png")));
        let loaded = FolderPictures::parse(&pictures.to_toml().unwrap()).unwrap();
        assert_eq!(loaded.chosen, pictures.chosen);
        assert_eq!(loaded.waiting, [PathBuf::from("/x/cover.png")]);
        assert!(pictures.set(&["/a".into()], None));
        assert_eq!(pictures.chosen_for(Path::new("/a")), None);
    }

    #[test]
    fn a_picture_inside_a_renamed_folder_is_followed_with_it_and_back() {
        let mut pictures = FolderPictures::default();
        pictures.set(&["/x/album".into()], Some("/x/album/cover.png"));
        let op = UndoOp::Rename {
            from: "/x/album".into(),
            to: "/x/best".into(),
        };
        assert!(pictures.follow(&op, false));
        assert_eq!(
            pictures.chosen_for(Path::new("/x/best")),
            Some(Path::new("/x/best/cover.png"))
        );
        assert!(pictures.follow(&op, true));
        assert_eq!(
            pictures.chosen_for(Path::new("/x/album")),
            Some(Path::new("/x/album/cover.png"))
        );
        assert!(!pictures.follow(&op, true));
    }
}
