use std::path::{Path, PathBuf};

use imagia::{ColorType, Image};
use tracing::debug;

use super::{
    Origin, Result, ThumbSize, ThumbnailError, cache_path_for, file_uri, fresh_in_cache, tool, write_fitted, write_png,
};

/// Seconds into a video the preview frame is taken from, when the video is that long.
const VIDEO_FRAME_SEEK_SECS: &str = "1";
/// Four thumbnails are made at a time, so the memory taken is several times this.
const MAX_PDF_BYTES: u64 = 256 << 20;

/// One frame of a video, fitted into `max_side` pixels, through `ffmpeg` (if installed). The frame is taken a second in,
/// the first frame of a video is often black; a video shorter than that gives its first frame.
pub fn video_frame(src: &Path, max_side: u32) -> Result<Image> {
    let fit = format!("scale={max_side}:{max_side}:force_original_aspect_ratio=decrease");
    let grab = |seek: Option<&str>| -> Result<Vec<u8>> {
        let mut command = std::process::Command::new("ffmpeg");
        command.args(["-v", "error"]);
        if let Some(seek) = seek {
            command.args(["-ss", seek]);
        }
        command
            .arg("-i")
            .arg(src)
            .args(["-frames:v", "1", "-vf", &fit, "-f", "image2pipe", "-vcodec", "png", "-"]);
        match tool::output(&mut command, tool::TIME_LIMIT) {
            Ok(out) if out.status.success() => Ok(out.stdout),
            Ok(out) => Err(ThumbnailError::ToolFailed {
                tool: "ffmpeg",
                status: out.status,
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(ThumbnailError::ToolMissing("ffmpeg")),
            Err(err) => Err(err.into()),
        }
    };
    let png = match grab(Some(VIDEO_FRAME_SEEK_SECS)) {
        Ok(png) if !png.is_empty() => png,
        _ => grab(None)?,
    };
    imagia::decode(&png).map_err(|source| ThumbnailError::Decode {
        path: src.to_path_buf(),
        source,
    })
}

/// Render the first page of a PDF at `scale` (1.0 is about 72 DPI) on a white background.
pub fn render_pdf_page(src: &Path, scale: f32) -> Result<Image> {
    use std::sync::Arc;

    use hayro::{
        PixmapSettings, RenderCache, RenderSettings,
        hayro_interpret::{InterpreterSettings, font::FontQuery},
        hayro_syntax::Pdf,
        render,
        vello_cpu::{color::palette::css::WHITE, peniko::ImageAlphaType},
    };

    // hayro needs the whole file in memory
    let bytes_long = std::fs::metadata(src)?.len();
    if bytes_long > MAX_PDF_BYTES {
        return Err(ThumbnailError::TooBig(bytes_long));
    }
    let bytes = std::fs::read(src)?;
    let pdf = Pdf::new(bytes).map_err(|e| ThumbnailError::PdfParse(format!("{e:?}")))?;
    let pages = pdf.pages();
    let Some(first_page) = pages.first() else {
        return Err(ThumbnailError::PdfNoPages);
    };
    let interp = InterpreterSettings {
        font_resolver: Arc::new(|query| match query {
            FontQuery::Standard(s) => Some(s.get_font_data()),
            FontQuery::Fallback(f) => Some(f.pick_standard_font().get_font_data()),
        }),
        ..Default::default()
    };
    let pixmap_settings = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
    };
    let pixmap = render(
        first_page,
        &RenderCache::new(),
        &interp,
        &RenderSettings::default(),
        &pixmap_settings,
    );
    let (w, h) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
    let buf = pixmap.take_rgba8(ImageAlphaType::Alpha);
    Ok(Image::from_u8(w, h, ColorType::Rgba, buf)?)
}

/// Render the first page of a PDF with hayro and downsize to a thumbnail.
pub fn generate_pdf(src: &Path, size: ThumbSize) -> Result<PathBuf> {
    let canonical = std::fs::canonicalize(src)?;
    let uri = file_uri(&canonical);
    let target = cache_path_for(&uri, size).ok_or(ThumbnailError::NoCacheDir)?;
    let src_mtime = std::fs::metadata(&canonical)?.modified()?;
    if let Some(found) = fresh_in_cache(&uri, size, src_mtime) {
        return Ok(found);
    }
    if let Some(p) = target.parent() {
        std::fs::create_dir_all(p)?;
    }

    // Scale the PDF render proportionally to the requested thumbnail size:
    // 128 -> 0.25, 256 -> 0.5, 512 -> 1.0 (about 72 DPI), 1024 -> 2.0. Without this
    // a US-letter page renders at ~153x198 regardless of target, which looks
    // pixelated when downsized into the XL gallery tile.
    let scale = (size.pixels() as f32 / 512.0).clamp(0.25, 2.0);
    let image = render_pdf_page(&canonical, scale)?;
    write_fitted(
        &image,
        size,
        &target,
        Origin {
            uri: &uri,
            mtime: src_mtime,
        },
    )?;
    debug!(target = %target.display(), "pdf thumbnail written");
    Ok(target)
}

/// Extract embedded album art from an audio file via lofty and downsize to a
/// thumbnail. Returns `Err` if the file has no pictures or lofty can't read
/// it - caller marks as failed so we don't keep retrying.
pub fn generate_audio(src: &Path, size: ThumbSize) -> Result<PathBuf> {
    use lofty::{file::TaggedFileExt, picture::Picture, probe::Probe};

    let canonical = std::fs::canonicalize(src)?;
    let uri = file_uri(&canonical);
    let target = cache_path_for(&uri, size).ok_or(ThumbnailError::NoCacheDir)?;
    let src_mtime = std::fs::metadata(&canonical)?.modified()?;
    if let Some(found) = fresh_in_cache(&uri, size, src_mtime) {
        return Ok(found);
    }
    if let Some(p) = target.parent() {
        std::fs::create_dir_all(p)?;
    }

    let tagged = Probe::open(&canonical)
        .and_then(Probe::read)
        .map_err(|source| ThumbnailError::Tags {
            path: canonical.clone(),
            source,
        })?;

    // Search through every tag block (ID3v2, MP4 ilst, Vorbis comments, etc.)
    // for the first picture frame. lofty exposes a flat .pictures() per tag,
    // and a file can carry several tags so we walk them all.
    let picture: Option<&Picture> = tagged.tags().iter().find_map(|t| t.pictures().first());
    let Some(pic) = picture else {
        return Err(ThumbnailError::NoEmbeddedPicture);
    };
    let data = pic.data();
    if data.is_empty() {
        return Err(ThumbnailError::EmptyEmbeddedPicture);
    }

    let image = imagia::decode(data).map_err(|source| ThumbnailError::Decode {
        path: canonical.clone(),
        source,
    })?;
    write_fitted(
        &image,
        size,
        &target,
        Origin {
            uri: &uri,
            mtime: src_mtime,
        },
    )?;

    debug!(target = %target.display(), source = %canonical.display(), "audio thumbnail written");
    Ok(target)
}

/// Spawn `ffmpegthumbnailer` (if installed) to extract a video frame.
/// Returns `Err` if the tool is missing or fails - caller marks as failed.
pub fn generate_video(src: &Path, size: ThumbSize) -> Result<PathBuf> {
    let canonical = std::fs::canonicalize(src)?;
    let uri = file_uri(&canonical);
    let target = cache_path_for(&uri, size).ok_or(ThumbnailError::NoCacheDir)?;
    let src_mtime = std::fs::metadata(&canonical)?.modified()?;
    if let Some(found) = fresh_in_cache(&uri, size, src_mtime) {
        return Ok(found);
    }
    if let Some(p) = target.parent() {
        std::fs::create_dir_all(p)?;
    }

    let mut frame = target.as_os_str().to_owned();
    frame.push(".frame.png");
    let frame = PathBuf::from(frame);
    let mut command = std::process::Command::new("ffmpegthumbnailer");
    command
        .arg("-i")
        .arg(&canonical)
        .arg("-o")
        .arg(&frame)
        .arg("-s")
        .arg(size.pixels().to_string())
        .arg("-q")
        .arg("8")
        .arg("-c")
        .arg("png")
        .arg("-t")
        .arg("10%");
    let status = tool::run(&mut command, tool::TIME_LIMIT);

    let origin = Origin {
        uri: &uri,
        mtime: src_mtime,
    };
    let result = match status {
        Ok(s) if s.success() && frame.exists() => {
            // Bake the film-strip overlay into the cached PNG so the gallery
            // can tell at a glance which thumbnails are videos.
            with_film_strip(&frame, &target, origin).map(|()| {
                debug!(target = %target.display(), "video thumbnail written");
                target
            })
        }
        Ok(s) => Err(ThumbnailError::ToolFailed {
            tool: "ffmpegthumbnailer",
            status: s,
        }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(ThumbnailError::ToolMissing("ffmpegthumbnailer")),
        Err(err) => Err(err.into()),
    };
    let _ = std::fs::remove_file(&frame);
    result
}

/// Paint a film-strip border onto the freshly rendered video thumbnail:
/// solid black bars on the left + right edges with evenly-spaced light
/// "sprocket holes". Mirrors the Nemo / GNOME-Files convention so users
/// can tell videos apart from images at a glance.
fn with_film_strip(frame: &Path, target: &Path, origin: Origin<'_>) -> Result<()> {
    let decoded = imagia::decode_file(frame)?;
    let (w, h) = (decoded.width(), decoded.height());
    let mut img = Rgba8 {
        width: w,
        data: decoded.into_rgba8(),
    };
    if w < 24 || h < 24 {
        // too small for a strip to make sense
        return write_png(&Image::from_u8(w, h, ColorType::Rgba, img.data)?, target, origin);
    }

    // Strip width: ~9 % of image width, clamped to a sensible range.
    let strip_w = (w / 11).clamp(6, 28);
    let hole_w = (strip_w * 5 / 8).max(3);
    let hole_h = (h / 14).clamp(3, 14);
    // Hole count scales softly with aspect ratio. A linear h/w response
    // crushes landscape frames (2:1 → 5 holes - reads as random dots) and
    // overshoots tall portrait (2:1 → 20 - perfs touch each other). Using
    // a fractional power flattens both extremes:
    //   square (h/w=1.0)        → 10
    //   16:9 landscape (≈0.56)  →  8
    //   2:1 landscape (0.5)     →  8
    //   16:9 portrait (≈1.78)   → 12
    //   2:1 portrait (2.0)      → 12
    //   4:1 portrait (4.0)      → 15
    let aspect = (h as f32 / w as f32).max(0.05);
    let holes = ((10.0_f32 * aspect.powf(0.3)).round() as u32).clamp(4, 20);
    let hole_pad_x = (strip_w - hole_w) / 2;

    let black = [0, 0, 0, 255];
    let hole_color = [230, 230, 230, 255];

    // Left + right solid black bars.
    for y in 0..h {
        for x in 0..strip_w {
            img.put_pixel(x, y, black);
            img.put_pixel(w - 1 - x, y, black);
        }
    }

    // Sprocket holes - centred vertically in each (h / holes) band.
    for i in 0..holes {
        let center_y = (h * (2 * i + 1)) / (2 * holes);
        let y0 = center_y.saturating_sub(hole_h / 2);
        let y1 = (y0 + hole_h).min(h);
        for y in y0..y1 {
            for x in 0..hole_w {
                let lx = hole_pad_x + x;
                let rx = w - 1 - hole_pad_x - x;
                img.put_pixel(lx, y, hole_color);
                img.put_pixel(rx, y, hole_color);
            }
        }
    }

    let (h, data) = (h, img.data);
    write_png(&Image::from_u8(w, h, ColorType::Rgba, data)?, target, origin)
}

struct Rgba8 {
    width: u32,
    data: Vec<u8>,
}

impl Rgba8 {
    fn put_pixel(&mut self, x: u32, y: u32, px: [u8; 4]) {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        if let Some(slot) = self.data.get_mut(i..i + 4) {
            slot.copy_from_slice(&px);
        }
    }
}
