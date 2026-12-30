//! Freedesktop Thumbnail Managing Standard implementation.
//!
//! Cache layout under `$XDG_CACHE_HOME/thumbnails/`:
//! ```text
//! normal/<md5(uri)>.png    (128 px)
//! large/<md5(uri)>.png     (256 px)
//! x-large/<md5(uri)>.png   (512 px)
//! xx-large/<md5(uri)>.png  (1024 px)
//! fail/<app-name>/<md5(uri)>.png   (negative cache)
//! ```
//!
//! The URI is `file://<absolute path>` per spec.
//!
//! We deliberately keep this synchronous + Send-friendly so callers can run it
//! on a rayon thread pool. Anything UI-aware lives in the app crate.

use std::{
    fmt::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

use imagia::Image;
use md5::{Digest, Md5};
use thiserror::Error;
use tracing::{debug, warn};

use crate::uri::file_uri;

mod cache_file;
mod display;
mod external;
mod media;
#[cfg(test)]
mod tests;
mod tool;

pub use cache_file::{Origin, is_cache_fresh};
use cache_file::{fresh_in_cache, write_png};
pub use display::display_thumbnail;
pub use external::{has_thumbnailer, use_thumbnailers};
pub use media::{generate_audio, generate_pdf, generate_video, render_pdf_page, video_frame};

#[derive(Debug, Error)]
pub enum ThumbnailError {
    #[error("no XDG cache dir")]
    NoCacheDir,
    #[error("{tool} exit status {status}")]
    ToolFailed {
        tool: &'static str,
        status: std::process::ExitStatus,
    },
    #[error("{program} made no thumbnail: {status}")]
    Thumbnailer {
        program: String,
        status: std::process::ExitStatus,
    },
    #[error("{0} not installed")]
    ToolMissing(&'static str),
    #[error("pdf parse: {0}")]
    PdfParse(String),
    #[error("too big to be read whole: {0} bytes")]
    TooBig(u64),
    #[error("pdf has no pages")]
    PdfNoPages,
    #[error("no embedded picture in audio file")]
    NoEmbeddedPicture,
    #[error("embedded picture is empty")]
    EmptyEmbeddedPicture,
    #[error("canonicalize {}: {source}", path.display())]
    Canonicalize {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("decode {}: {source}", path.display())]
    Decode {
        path: PathBuf,
        #[source]
        source: imagia::Error,
    },
    #[error("read tags of {}: {source}", path.display())]
    Tags {
        path: PathBuf,
        #[source]
        source: lofty::error::FileParseError,
    },
    #[error("save {}: {source}", path.display())]
    Save {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Image(#[from] imagia::Error),
}

pub type Result<T> = std::result::Result<T, ThumbnailError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbSize {
    Normal,
    Large,
    XLarge,
    XxLarge,
}

impl ThumbSize {
    const ALL: [Self; 4] = [Self::Normal, Self::Large, Self::XLarge, Self::XxLarge];

    /// This size and the bigger ones.
    fn and_bigger(self) -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().skip_while(move |size| *size != self)
    }

    pub fn pixels(self) -> u32 {
        match self {
            Self::Normal => 128,
            Self::Large => 256,
            Self::XLarge => 512,
            Self::XxLarge => 1024,
        }
    }
    pub fn dir(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Large => "large",
            Self::XLarge => "x-large",
            Self::XxLarge => "xx-large",
        }
    }
}

pub fn cache_root() -> Option<PathBuf> {
    Some(cache_home()?.join("thumbnails"))
}

#[cfg(not(test))]
fn cache_home() -> Option<PathBuf> {
    dirs::cache_dir()
}

/// Tests keep away from the user's real thumbnail cache.
#[cfg(test)]
fn cache_home() -> Option<PathBuf> {
    // the workspace root without `..`, so paths below it compare equal before and after canonicalising
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2)?;
    Some(workspace.join("tmp/test_out/core/cache"))
}

/// True if `path` already lives inside the freedesktop thumbnail cache.
///
/// Such a file IS a thumbnail, so we must never generate a thumbnail for it:
/// the generated PNG would be written right back into the cache tree, and a
/// live folder watcher (when the user is browsing the cache itself) would then
/// treat that brand-new file as another source to thumbnail - a never-ending
/// generate/list/generate loop. Callers display these files directly instead.
pub fn is_in_thumbnail_cache(path: &Path) -> bool {
    let Some(root) = cache_root() else {
        return false;
    };
    // Canonicalize both sides so a symlinked $XDG_CACHE_HOME still matches.
    // Fall back to the raw paths when canonicalization fails (e.g. the file was
    // just deleted) so we still err on the side of detecting cache membership.
    let p = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    p.starts_with(&root)
}

pub fn md5_hex(s: &str) -> String {
    let mut h = Md5::new();
    h.update(s.as_bytes());
    let digest = h.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn cache_path_for(uri: &str, size: ThumbSize) -> Option<PathBuf> {
    Some(cache_root()?.join(size.dir()).join(format!("{}.png", md5_hex(uri))))
}

pub fn fail_path_for(uri: &str, app_name: &str) -> Option<PathBuf> {
    Some(
        cache_root()?
            .join("fail")
            .join(app_name)
            .join(format!("{}.png", md5_hex(uri))),
    )
}

/// Marker recording that the source image is no larger than the `size`-px
/// thumbnail, so a thumbnail would just be a copy. Per-size because an image can
/// be small enough to skip at one size yet need shrinking at a larger one.
pub fn too_small_path_for(uri: &str, size: ThumbSize) -> Option<PathBuf> {
    Some(cache_root()?.join("too-small").join(size.dir()).join(md5_hex(uri)))
}

/// Decode an image file and write a `size`-px thumbnail to the freedesktop cache.
/// Returns the path to the cached thumbnail. Re-uses an existing fresh cache entry.
pub fn generate_image(src: &Path, size: ThumbSize) -> Result<PathBuf> {
    Ok(match image_thumbnail(src, size)? {
        Made::Found(path) | Made::Written { path, .. } => path,
    })
}

/// Where an image's thumbnail comes from: a file to read (a fresh cache entry, or the original when it is no bigger
/// than the thumbnail), or pixels just made and written to the cache.
pub(crate) enum Made {
    Found(PathBuf),
    Written { path: PathBuf, image: Image },
}

pub(crate) fn image_thumbnail(src: &Path, size: ThumbSize) -> Result<Made> {
    let canonical = std::fs::canonicalize(src).map_err(|source| ThumbnailError::Canonicalize {
        path: src.to_path_buf(),
        source,
    })?;
    let uri = file_uri(&canonical);
    let target = cache_path_for(&uri, size).ok_or(ThumbnailError::NoCacheDir)?;

    let src_meta = std::fs::metadata(&canonical)?;
    let src_mtime = src_meta.modified()?;

    // Already known to be smaller than this thumbnail size → display the
    // original directly instead of decoding it again to (re)discover that a
    // thumbnail would just be a copy.
    if too_small_is_fresh(&canonical, size, src_mtime) {
        return Ok(Made::Found(canonical));
    }

    if let Some(found) = fresh_in_cache(&uri, size, src_mtime) {
        debug!(found = %found.display(), "cache hit");
        return Ok(Made::Found(found));
    }

    let dim = size.pixels();
    let thumb = imagia::thumbnail_file(&canonical, dim, dim).map_err(|source| ThumbnailError::Decode {
        path: canonical.clone(),
        source,
    })?;

    // A thumbnail can only shrink: for images that already fit, hand back the original.
    if thumb.original_width <= dim && thumb.original_height <= dim {
        if let Err(err) = mark_too_small(&canonical, size) {
            warn!(?err, src = %canonical.display(), "could not write too-small marker");
        }
        debug!(src = %canonical.display(), "image smaller than thumbnail; using original");
        return Ok(Made::Found(canonical));
    }

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write_png(
        &thumb.image,
        &target,
        Origin {
            uri: &uri,
            mtime: src_mtime,
        },
    )?;

    debug!(target = %target.display(), source = %canonical.display(), "thumbnail written");
    Ok(Made::Written {
        path: target,
        image: thumb.image,
    })
}

/// Dispatch thumbnail generation by extension/MIME; an installed thumbnailer makes what mykrut cannot make itself.
/// On any failure marks the file in the freedesktop fail-cache.
pub fn generate_or_fail(src: &Path, size: ThumbSize, app_name: &str) -> Option<PathBuf> {
    // The file is itself a cached thumbnail: show it as-is rather than
    // generating a thumbnail-of-a-thumbnail (which would also loop via the
    // folder watcher when the cache directory is the one being viewed).
    if is_in_thumbnail_cache(src) {
        return Some(src.to_path_buf());
    }
    let result = match classify(src) {
        Kind::Image => generate_image(src, size),
        Kind::Pdf => generate_pdf(src, size),
        Kind::Video => generate_video(src, size),
        Kind::Audio => generate_audio(src, size),
        Kind::Other => external::generate(src, size, app_name)?,
    };
    let result = match result {
        Err(err) if classify(src) != Kind::Other => {
            warn!(?err, src = %src.display(), "thumbnail generation failed, trying an installed thumbnailer");
            external::generate(src, size, app_name).unwrap_or(Err(err))
        }
        result => result,
    };
    match result {
        Ok(p) => Some(p),
        Err(err) => {
            warn!(?err, src = %src.display(), "thumbnail generation failed");
            let _ = mark_failed(src, app_name);
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Image,
    Pdf,
    Video,
    Audio,
    Other,
}

/// Extensions that `mime_guess` doesn't classify as `video/*` but ffmpegthumbnailer
/// can still extract a frame from. Keep lowercase.
const EXTRA_VIDEO_EXT: &[&str] = &["rmvb", "rm", "ts", "mts", "m2ts", "vob", "ogm", "divx", "f4v", "asf"];
/// Audio extensions we try to pull embedded album art from. Anything lofty
/// supports for picture frames (`ID3v2` APIC, FLAC PICTURE, MP4 covr, Vorbis
/// `METADATA_BLOCK_PICTURE`) works here.
const AUDIO_EXT: &[&str] = &[
    "mp3", "flac", "m4a", "m4b", "mp4a", "aac", "ogg", "opus", "wav", "wv", "ape", "aiff", "aif",
];

/// Camera RAW files (imagia's `raw` feature reads their embedded preview); `mime_guess` does not know all of them.
/// Other extensions `mime_guess` misses (`j2k`, `qoi`, `exr`, `dds`, `icns`) are found through imagia's own list.
const RAW_EXT: &[&str] = &[
    "dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "raf", "pef", "srw", "mrw",
];

pub(crate) fn classify(src: &Path) -> Kind {
    let mime = mime_guess::from_path(src).first();
    if let Some(m) = mime.as_ref().map(mime_guess::Mime::essence_str) {
        if m.starts_with("image/") {
            return Kind::Image;
        }
        if m.starts_with("video/") {
            return Kind::Video;
        }
        if m == "application/pdf" {
            return Kind::Pdf;
        }
        if m.starts_with("audio/") {
            return Kind::Audio;
        }
    }
    if let Some(ext) = src.extension().and_then(|e| e.to_str()) {
        let ext = ext.to_ascii_lowercase();
        if RAW_EXT.contains(&ext.as_str())
            || imagia::Format::from_extension(&ext).is_some_and(imagia::Format::is_enabled)
        {
            return Kind::Image;
        }
        if EXTRA_VIDEO_EXT.contains(&ext.as_str()) {
            return Kind::Video;
        }
        if AUDIO_EXT.contains(&ext.as_str()) {
            return Kind::Audio;
        }
    }
    Kind::Other
}

/// Downsizes to fit `size` (never enlarges) and writes a PNG.
fn write_fitted(image: &Image, size: ThumbSize, target: &Path, origin: Origin<'_>) -> Result<()> {
    let dim = size.pixels();
    write_png(
        &image.resize_to_fit(dim, dim, imagia::ops::Filter::Lanczos3)?,
        target,
        origin,
    )
}

pub(crate) fn mark_failed(src: &Path, app_name: &str) -> Result<()> {
    let canonical = std::fs::canonicalize(src)?;
    let uri = file_uri(&canonical);
    let p = fail_path_for(&uri, app_name).ok_or(ThumbnailError::NoCacheDir)?;
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&p, b"")?;
    Ok(())
}

fn mark_too_small(canonical: &Path, size: ThumbSize) -> Result<()> {
    let uri = file_uri(canonical);
    let p = too_small_path_for(&uri, size).ok_or(ThumbnailError::NoCacheDir)?;
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&p, b"")?;
    Ok(())
}

/// True if a fresh "too small" marker exists for this source + size, i.e. we
/// already determined the original should be displayed directly.
fn too_small_is_fresh(canonical: &Path, size: ThumbSize, src_mtime: SystemTime) -> bool {
    let uri = file_uri(canonical);
    let Some(p) = too_small_path_for(&uri, size) else {
        return false;
    };
    match std::fs::metadata(&p).and_then(|m| m.modified()) {
        Ok(tm) => tm >= src_mtime,
        Err(_) => false,
    }
}

pub fn is_marked_failed(src: &Path, app_name: &str) -> bool {
    let Ok(canonical) = std::fs::canonicalize(src) else {
        return false;
    };
    let Ok(src_mtime) = std::fs::metadata(&canonical).and_then(|m| m.modified()) else {
        return false;
    };
    let uri = file_uri(&canonical);
    let Some(p) = fail_path_for(&uri, app_name) else {
        return false;
    };
    match std::fs::metadata(&p).and_then(|m| m.modified()) {
        Ok(tm) => tm >= src_mtime,
        Err(_) => false,
    }
}
