//! Quick preview (Space): what `preview_view.rs` shows of a file or a folder, read on a worker.

use std::{
    io::Read,
    path::{Path, PathBuf},
};

use mykrut_core::{ThumbSize, display_thumbnail, icon_for_entry, media_meta::probe};
use zelazo::{app::Task, raster::SharedAssets, scene::Rgba8Image};

use crate::{
    contents::Contents,
    format_util::{human_mtime, kind_text, size_with_bytes},
    i18n::tr,
    model::{FileManager, Msg},
    thumbs::Ready,
};

const ASSET: &str = "preview:current";
const IMAGE_PX: u32 = 1280;
const PDF_SCALE: f32 = 1.6;
const TEXT_BYTES: usize = 64 * 1024;
const TEXT_LINES: usize = 500;
const COVER_PX: u32 = 256;
const APP_NAME: &str = "mykrut";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Image(Ready),
    Text(String),
    Contents(Contents),
    Facts(Facts),
}

/// What is said about a file that has no picture and is no text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub icon: &'static str,
    /// The cover of a song.
    pub cover: Option<Ready>,
    pub rows: Vec<(String, String)>,
}

/// What to preview, taken from the listing.
#[derive(Clone, Debug)]
struct Target {
    path: PathBuf,
    mime: Option<&'static str>,
    dir: bool,
    archive: bool,
    show_hidden: bool,
    facts: Facts,
}

#[derive(Debug)]
pub struct Preview {
    pub path: PathBuf,
    pub body: Option<Body>,
    shared: SharedAssets,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.shared.remove(ASSET);
    }
}

const PDF_MIME: &str = "application/pdf";

fn shown(shared: &SharedAssets, image: imagia::Image) -> Ready {
    let (width, height) = (image.width(), image.height());
    let data = image.into_rgba8();
    let source = shared.replace(ASSET, Rgba8Image { width, height, data });
    Ready { source, width, height }
}

fn picture_of(path: &Path, mime: &str) -> Option<imagia::Image> {
    if mime.starts_with("image/") {
        return Some(imagia::thumbnail_file(path, IMAGE_PX, IMAGE_PX).ok()?.image);
    }
    if mime == PDF_MIME {
        return mykrut_core::thumbnails::render_pdf_page(path, PDF_SCALE).ok();
    }
    if mime.starts_with("video/") {
        return mykrut_core::thumbnails::video_frame(path, IMAGE_PX).ok();
    }
    None
}

fn text_of(path: &Path) -> Option<String> {
    let mut head = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(TEXT_BYTES as u64).read_to_end(&mut head).ok()?;
    if head.is_empty() || head.contains(&0) {
        return None;
    }
    let text = String::from_utf8_lossy(&head);
    Some(text.lines().take(TEXT_LINES).collect::<Vec<_>>().join("\n"))
}

fn load(target: Target, shared: &SharedAssets) -> Body {
    let Target {
        path,
        mime,
        dir,
        archive,
        show_hidden,
        mut facts,
    } = target;
    if dir {
        return match Contents::of_folder(&path, show_hidden) {
            Ok(contents) => Body::Contents(contents),
            Err(_) => Body::Facts(facts),
        };
    }
    if archive && let Some(contents) = Contents::of_archive(&path) {
        return Body::Contents(contents);
    }
    let kind = mime.unwrap_or_default();
    if let Some(image) = picture_of(&path, kind) {
        return Body::Image(shown(shared, image));
    }
    let audio = kind.starts_with("audio/");
    if !audio && let Some(text) = text_of(&path) {
        return Body::Text(text);
    }
    facts.rows.extend(probe(&path, mime).rows);
    if audio {
        facts.cover = display_thumbnail(&path, ThumbSize::Large, APP_NAME, COVER_PX).map(|image| shown(shared, image));
    }
    Body::Facts(facts)
}

impl FileManager {
    /// The only selected item, else the one under the keyboard cursor.
    fn preview_row(&self) -> Option<usize> {
        let tab = self.tab();
        match tab.selected.single() {
            Some((path, _)) => tab.entries().position(|entry| entry.path == *path),
            None => tab.cursor,
        }
    }

    fn preview_target(&self) -> Option<Target> {
        let entry = self.tab().entry(self.preview_row()?)?;
        let mut rows = vec![(tr("Type").to_owned(), kind_text(entry.mime, entry.is_dir()))];
        if !entry.is_dir() {
            rows.push((tr("Size").to_owned(), size_with_bytes(entry.size)));
        }
        rows.push((tr("Modified").to_owned(), human_mtime(entry.mtime)));
        Some(Target {
            path: entry.path.clone(),
            mime: entry.mime,
            dir: entry.is_dir(),
            archive: crate::archive::is_archive_entry(entry),
            show_hidden: self.show_hidden,
            facts: Facts {
                icon: icon_for_entry(entry),
                cover: None,
                rows,
            },
        })
    }

    pub(crate) fn toggle_preview(&mut self) -> Task<Msg> {
        if self.preview.take().is_some() {
            return Task::none();
        }
        self.open_preview()
    }

    /// Moves the selection to the previous (`back`) or next file and previews it.
    pub(crate) fn step_preview(&mut self, back: bool) -> Task<Msg> {
        let tab = self.tab();
        let Some(start) = tab.cursor else {
            return Task::none();
        };
        let row = if back {
            start.checked_sub(1)
        } else {
            Some(start + 1).filter(|row| *row < tab.len())
        };
        let Some(row) = row else {
            return Task::none();
        };
        self.tab_mut().select_row_keyboard(row, false);
        self.preview = None;
        self.open_preview()
    }

    fn open_preview(&mut self) -> Task<Msg> {
        let Some(target) = self.preview_target() else {
            return Task::none();
        };
        let shared = self.thumbs.shared.clone();
        self.preview = Some(Preview {
            path: target.path.clone(),
            body: None,
            shared: shared.clone(),
        });
        Task::run(move || {
            let path = target.path.clone();
            Msg::PreviewLoaded(path, load(target, &shared))
        })
    }

    pub(crate) fn apply_preview(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::TogglePreview => return self.toggle_preview(),
            Msg::StepPreview(back) => return self.step_preview(back),
            Msg::ClosePreview => self.preview = None,
            Msg::OpenPreviewed => {
                self.preview = None;
                if let Some(row) = self.preview_row() {
                    return self.open_entry(row);
                }
            }
            Msg::PreviewLoaded(path, body) => {
                if let Some(p) = self.preview.as_mut().filter(|p| p.path == path) {
                    p.body = Some(body);
                }
            }
            _ => {}
        }
        Task::none()
    }
}
