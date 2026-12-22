//! Quick preview (Space): a large image or the head of a text file in a dialog.

use std::{
    io::Read,
    path::{Path, PathBuf},
};

use zelazo::{
    app::{Element, Key, Space, Task, ViewCx},
    ir::{Dimension, LayoutStyle, Size},
    raster::SharedAssets,
    scene::Rgba8Image,
    widgets::{button, column, dialog_with_width, label, muted},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    thumbs::Ready,
};

const ASSET: &str = "preview:current";
const IMAGE_PX: u32 = 1280;
const PDF_SCALE: f32 = 1.6;
const SHOWN_PX: (f32, f32) = (680.0, 440.0);
const TEXT_BYTES: usize = 8 * 1024;
const TEXT_LINES: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Image(Ready),
    Text(String),
    Unsupported,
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

fn load(path: &Path, mime: &str, shared: &SharedAssets) -> Body {
    if mime.starts_with("image/") {
        let Ok(thumb) = imagia::thumbnail_file(path, IMAGE_PX, IMAGE_PX) else {
            return Body::Unsupported;
        };
        let (width, height) = (thumb.image.width(), thumb.image.height());
        let data = thumb.image.into_rgba8();
        let source = shared.replace(ASSET, Rgba8Image { width, height, data });
        return Body::Image(Ready { source, width, height });
    }
    let rendered = match mime {
        PDF_MIME => Some(mykrut_core::thumbnails::render_pdf_page(path, PDF_SCALE)),
        _ if mime.starts_with("video/") => Some(mykrut_core::thumbnails::video_frame(path, IMAGE_PX)),
        _ => None,
    };
    if let Some(rendered) = rendered {
        let Ok(image) = rendered else {
            return Body::Unsupported;
        };
        let (width, height) = (image.width(), image.height());
        let source = shared.replace(
            ASSET,
            Rgba8Image {
                width,
                height,
                data: image.into_rgba8(),
            },
        );
        return Body::Image(Ready { source, width, height });
    }
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(TEXT_BYTES as u64).read_to_end(&mut head));
    if read.is_err() || head.contains(&0) {
        return Body::Unsupported;
    }
    let text = String::from_utf8_lossy(&head);
    Body::Text(text.lines().take(TEXT_LINES).collect::<Vec<_>>().join("\n"))
}

impl FileManager {
    fn preview_target(&self) -> Option<(PathBuf, String)> {
        let tab = self.tab();
        let entry = match tab.selected_entries().as_slice() {
            [only] => Some(*only),
            _ => tab.cursor.and_then(|row| tab.entry(row)),
        }?;
        (!entry.is_dir()).then(|| (entry.path.clone(), entry.mime.unwrap_or_default().to_owned()))
    }

    pub(crate) fn toggle_preview(&mut self) -> Task<Msg> {
        if self.preview.take().is_some() {
            return Task::none();
        }
        self.open_preview()
    }

    /// Moves the selection to the previous (`back`) or next file and previews it, skipping folders.
    pub(crate) fn step_preview(&mut self, back: bool) -> Task<Msg> {
        let tab = self.tab();
        let Some(start) = tab.cursor else {
            return Task::none();
        };
        let is_file = |row: &usize| tab.entry(*row).is_some_and(|e| !e.is_dir());
        let found = if back {
            (0..start).rev().find(is_file)
        } else {
            (start + 1..tab.len()).find(is_file)
        };
        let Some(row) = found else {
            return Task::none();
        };
        self.tab_mut().select_row_keyboard(row, false);
        self.preview = None;
        self.open_preview()
    }

    fn open_preview(&mut self) -> Task<Msg> {
        let Some((path, mime)) = self.preview_target() else {
            return Task::none();
        };
        let shared = self.thumbs.shared.clone();
        self.preview = Some(Preview {
            path: path.clone(),
            body: None,
            shared: shared.clone(),
        });
        Task::run(move || {
            let body = load(&path, &mime, &shared);
            Msg::PreviewLoaded(path, body)
        })
    }

    pub(crate) fn apply_preview(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::TogglePreview => return self.toggle_preview(),
            Msg::StepPreview(back) => return self.step_preview(back),
            Msg::ClosePreview => self.preview = None,
            Msg::PreviewLoaded(path, body) => {
                if let Some(p) = self.preview.as_mut().filter(|p| p.path == path) {
                    p.body = Some(body);
                }
            }
            _ => {}
        }
        Task::none()
    }

    pub(crate) fn preview_dialog(cx: &ViewCx, preview: &Preview) -> Element<Msg> {
        let name = preview
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let body: Element<Msg> = match &preview.body {
            None => muted("preview-body", tr("Loading...").to_owned()),
            Some(Body::Unsupported) => muted("preview-body", tr("No preview available").to_owned()),
            Some(Body::Text(text)) => label("preview-body", text.clone()),
            Some(Body::Image(ready)) => {
                let scale = (SHOWN_PX.0 / ready.width as f32)
                    .min(SHOWN_PX.1 / ready.height as f32)
                    .min(1.0);
                Element::image("preview-body", ready.source.clone()).layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px((ready.width as f32 * scale).round().max(1.0)),
                        height: Dimension::Px((ready.height as f32 * scale).round().max(1.0)),
                    },
                    ..LayoutStyle::default()
                })
            }
        };
        let close = button(cx, "preview-close", tr("Close"))
            .primary()
            .on_press(Msg::ClosePreview);
        let backdrop = dialog_with_width(
            cx,
            "preview",
            &name,
            720.0,
            [column(cx, "preview-col", Space::Md, [body, close])],
        );
        backdrop.on_key(|key, _| match key {
            Key::Escape | Key::Space => Some(Msg::ClosePreview),
            Key::Left | Key::Up => Some(Msg::StepPreview(true)),
            Key::Right | Key::Down => Some(Msg::StepPreview(false)),
            _ => None,
        })
    }
}
