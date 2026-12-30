//! A thumbnail file as the freedesktop thumbnail specification wants it: `Thumb::URI` and `Thumb::MTime` text chunks
//! (other file managers treat a thumbnail without them as invalid and make it again), written to a temporary file and
//! renamed so a reader never sees half a PNG, readable only by its owner.

use std::{
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};

use imagia::Image;

use super::{Result, ThumbSize, ThumbnailError, cache_path_for};

const KEY_URI: &str = "Thumb::URI";
const KEY_MTIME: &str = "Thumb::MTime";
const KEY_SOFTWARE: &str = "Software";
const SOFTWARE: &str = "mykrut";
/// The specification asks for 0600: a thumbnail shows what the user's files contain.
const MODE: u32 = 0o600;
/// fdeflate: a 512 px thumbnail of a photo encodes in a third of the time of imagia's default PNG at the same size
/// (larger only at 1024 px, by about a fifth), and thumbnails are written while the user waits for them.
const THUMBNAIL_PNG: imagia::Encode = imagia::Encode::PngWith {
    level: 1,
    filter: imagia::PngFilter::Adaptive,
};
/// The text chunks sit before the pixel data, so the head of the file is enough to check freshness.
const HEAD_BYTES: u64 = 16 << 10;

/// The source a thumbnail was made from.
#[derive(Clone, Copy, Debug)]
pub struct Origin<'a> {
    pub uri: &'a str,
    pub mtime: SystemTime,
}

fn unix_seconds(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// True when `thumb` exists and its `Thumb::MTime` is the source's modification time (in whole seconds, as the
/// specification stores it). A thumbnail without the chunk, or of another time, is stale.
pub fn is_cache_fresh(thumb: &Path, source_mtime: SystemTime) -> bool {
    let Ok(file) = std::fs::File::open(thumb) else {
        return false;
    };
    let mut head = Vec::new();
    if file.take(HEAD_BYTES).read_to_end(&mut head).is_err() {
        return false;
    }
    let Ok(text) = imagia::png_text::read(&head) else {
        return false;
    };
    let expected = unix_seconds(source_mtime).to_string();
    text.iter()
        .any(|(key, value)| key == KEY_MTIME && value.trim() == expected)
}

/// The thumbnail in the cache for the source at `uri`, in `size` or bigger: other programs made theirs in the size they
/// show.
pub(super) fn fresh_in_cache(uri: &str, size: ThumbSize, source_mtime: SystemTime) -> Option<PathBuf> {
    size.and_bigger()
        .filter_map(|size| cache_path_for(uri, size))
        .find(|thumb| is_cache_fresh(thumb, source_mtime))
}

/// Encodes `image` with the origin chunks and puts it at `target` atomically.
pub(super) fn write_png(image: &Image, target: &Path, origin: Origin<'_>) -> Result<()> {
    let mtime = unix_seconds(origin.mtime).to_string();
    let png = imagia::png_text::write(
        &image.encode(THUMBNAIL_PNG)?,
        &[(KEY_URI, origin.uri), (KEY_MTIME, &mtime), (KEY_SOFTWARE, SOFTWARE)],
    )?;
    let save_error = |source| ThumbnailError::Save {
        path: target.to_path_buf(),
        source,
    };
    let mut name = target.as_os_str().to_owned();
    // unique per process and call: two jobs of one process may write the same thumbnail at once
    static NEXT: AtomicU64 = AtomicU64::new(0);
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = PathBuf::from(name);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(MODE)
        .open(&temp)
        .and_then(|mut f| f.write_all(&png))
        .and_then(|()| std::fs::rename(&temp, target));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written.map_err(save_error)
}
