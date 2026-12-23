//! Pure-Rust media metadata probing for the Properties dialog.
//!
//! Cheap, header-only reads:
//! * **Image** - pixel dimensions (`imagia::info`) + a curated set of
//!   EXIF tags (`imagia::read_exif`).
//! * **Audio / Video** - tags + stream properties via `lofty` (covers the common
//!   containers it supports; MP4-family video yields duration/tags too).
//!
//! Anything we can't read leaves the row list empty, and the caller then hides
//! the media section rather than showing a blank tab.

use std::{path::Path, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MediaKind {
    None,
    Image,
    Audio,
    Video,
}

impl MediaKind {
    /// Human label used as the Properties media-tab title.
    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::None => "",
        }
    }
}

pub struct MediaInfo {
    pub kind: MediaKind,
    /// (label, value) rows to display in the dialog.
    pub rows: Vec<(String, String)>,
}

/// Probe `path` for type-specific metadata. `mime` (if known) drives
/// classification; otherwise it's guessed from the extension.
pub fn probe(path: &Path, mime: Option<&str>) -> MediaInfo {
    let class = classify(path, mime);
    let rows = match class {
        MediaKind::Image => image_rows(path),
        MediaKind::Audio | MediaKind::Video => tag_rows(path),
        MediaKind::None => Vec::new(),
    };
    // Nothing useful extracted → report None so the UI hides the section.
    let kind = if rows.is_empty() { MediaKind::None } else { class };
    MediaInfo { kind, rows }
}

/// What a photo, a song or a video says about itself, for naming files after it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MediaFacts {
    /// As written in EXIF: `2024:05:01 10:21:05`.
    pub taken: Option<String>,
    pub camera: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track: Option<u32>,
}

pub fn facts(path: &Path) -> MediaFacts {
    match classify(path, None) {
        MediaKind::Image => imagia::read_file(path, EXIF_READ_LIMIT)
            .ok()
            .and_then(|bytes| imagia::read_exif(&bytes).ok().flatten())
            .map_or_else(MediaFacts::default, |exif| MediaFacts {
                taken: exif.date_time_original(),
                camera: exif.model(),
                ..MediaFacts::default()
            }),
        MediaKind::Audio | MediaKind::Video => tag_facts(path),
        MediaKind::None => MediaFacts::default(),
    }
}

fn tag_facts(path: &Path) -> MediaFacts {
    use lofty::{file::TaggedFileExt, probe::Probe, tag::Accessor};
    let Ok(tagged) = Probe::open(path).and_then(Probe::read) else {
        return MediaFacts::default();
    };
    let owned = |value: Option<std::borrow::Cow<'_, str>>| value.map(std::borrow::Cow::into_owned);
    tagged
        .primary_tag()
        .or_else(|| tagged.first_tag())
        .map_or_else(MediaFacts::default, |tag| MediaFacts {
            title: owned(tag.title()),
            artist: owned(tag.artist()),
            album: owned(tag.album()),
            track: tag.track(),
            ..MediaFacts::default()
        })
}

fn classify(path: &Path, mime: Option<&str>) -> MediaKind {
    let from = |m: &str| {
        if m.starts_with("image/") {
            MediaKind::Image
        } else if m.starts_with("audio/") {
            MediaKind::Audio
        } else if m.starts_with("video/") {
            MediaKind::Video
        } else {
            MediaKind::None
        }
    };
    if let Some(m) = mime {
        let k = from(m);
        if k != MediaKind::None {
            return k;
        }
    }
    if let Some(g) = mime_guess::from_path(path).first() {
        let k = from(g.essence_str());
        if k != MediaKind::None {
            return k;
        }
    }
    let decoded_by_imagia = path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(imagia::Format::from_extension)
        .is_some_and(imagia::Format::is_enabled);
    if decoded_by_imagia {
        MediaKind::Image
    } else {
        MediaKind::None
    }
}

/// The start of a file read for its size; formats without a size header are decoded from it.
const DIMENSIONS_READ_LIMIT: u64 = 1 << 20;

fn image_dimensions(path: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut head = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(DIMENSIONS_READ_LIMIT)
        .read_to_end(&mut head)
        .ok()?;
    let info = imagia::info(&head).ok()?;
    Some((info.width, info.height))
}

/// EXIF is read from the whole file because RAW and TIFF keep it anywhere.
const EXIF_READ_LIMIT: u64 = 64 << 20;

fn format_exposure(seconds: f64) -> String {
    if seconds > 0.0 && seconds < 1.0 {
        format!("1/{:.0} s", 1.0 / seconds)
    } else {
        format!("{seconds:.1} s")
    }
}

fn image_rows(path: &Path) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Some((w, h)) = image_dimensions(path) {
        rows.push(("Dimensions".to_string(), format!("{w} x {h}")));
    }
    let Ok(bytes) = imagia::read_file(path, EXIF_READ_LIMIT) else {
        return rows;
    };
    if let Ok(Some(exif)) = imagia::read_exif(&bytes) {
        let mut push = |label: &str, value: Option<String>| {
            if let Some(v) = value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()) {
                rows.push((label.to_owned(), v));
            }
        };
        push("Camera make", exif.make());
        push("Camera model", exif.model());
        push("Lens", exif.lens_model());
        push("Taken", exif.date_time_original());
        push("Exposure", exif.exposure_time().map(format_exposure));
        push("Aperture", exif.f_number().map(|f| format!("f/{f:.1}")));
        push("ISO", exif.iso().map(|v| v.to_string()));
        push("Focal length", exif.focal_length().map(|f| format!("{f:.0} mm")));
        push("Orientation", exif.orientation().map(|v| v.to_string()));
        push("Software", exif.software());
    }
    rows
}

fn tag_rows(path: &Path) -> Vec<(String, String)> {
    use lofty::{
        file::{AudioFile, TaggedFileExt},
        probe::Probe,
        tag::Accessor,
    };

    let mut rows = Vec::new();
    let Ok(tagged) = Probe::open(path).and_then(lofty::probe::Probe::read) else {
        return rows;
    };

    let props = tagged.properties();
    if props.duration() > Duration::ZERO {
        rows.push(("Length".to_string(), fmt_duration(props.duration())));
    }
    if let Some(br) = props.audio_bitrate() {
        rows.push(("Bitrate".to_string(), format!("{br} kbps")));
    }
    if let Some(sr) = props.sample_rate() {
        rows.push(("Sample rate".to_string(), format!("{:.1} kHz", f64::from(sr) / 1000.0)));
    }
    if let Some(ch) = props.channels() {
        rows.push(("Channels".to_string(), ch.to_string()));
    }

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        let mut push = |label: &str, value: Option<std::borrow::Cow<'_, str>>| {
            if let Some(v) = value {
                let v = v.trim();
                if !v.is_empty() {
                    rows.push((label.to_string(), v.to_string()));
                }
            }
        };
        push("Title", tag.title());
        push("Artist", tag.artist());
        push("Album", tag.album());
        push("Genre", tag.genre());
    }
    rows
}

fn fmt_duration(d: Duration) -> String {
    let total = d.as_secs();
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_uses_mime_then_extension() {
        assert_eq!(classify(Path::new("x.bin"), Some("image/png")), MediaKind::Image);
        assert_eq!(classify(Path::new("song.mp3"), None), MediaKind::Audio);
        assert_eq!(classify(Path::new("clip.mp4"), None), MediaKind::Video);
        assert_eq!(classify(Path::new("notes.txt"), None), MediaKind::None);
        assert_eq!(classify(Path::new("scan.j2k"), None), MediaKind::Image);
    }

    #[test]
    fn duration_formats() {
        assert_eq!(fmt_duration(Duration::from_secs(5)), "0:05");
        assert_eq!(fmt_duration(Duration::from_secs(125)), "2:05");
        assert_eq!(fmt_duration(Duration::from_secs(3725)), "1:02:05");
    }

    #[test]
    fn probe_text_file_is_none() {
        let info = probe(Path::new("/etc/hostname"), Some("text/plain"));
        assert_eq!(info.kind, MediaKind::None);
        assert!(info.rows.is_empty());
    }
}

#[cfg(test)]
mod exif_tests {
    use imagia::{ColorType, Encode, Image, Subsampling};

    use super::*;

    #[test]
    fn exif_rows_come_from_imagia() {
        let image = Image::from_u8(16, 16, ColorType::Rgb, vec![120; 16 * 16 * 3]).unwrap();
        let jpeg = image
            .encode(Encode::Jpeg {
                quality: 90,
                subsampling: Subsampling::S420,
            })
            .unwrap();
        let tagged = imagia::edit_exif(&jpeg, |exif| {
            exif.set("Make", "ACME")?;
            exif.set("LensModel", "Kit 18-55")?;
            exif.set("Model", "Shot/1")?;
            exif.set("DateTimeOriginal", "2024:05:01 10:21:05")?;
            exif.set("Software", "mykrut test")
        })
        .unwrap()
        .into_owned();
        let path = crate::test_support::scratch_dir("exif").join("tagged.jpg");
        std::fs::write(&path, tagged).unwrap();
        let rows = image_rows(&path);
        let named_after = facts(&path);
        assert_eq!(named_after.camera.as_deref(), Some("Shot/1"));
        assert_eq!(named_after.taken.as_deref(), Some("2024:05:01 10:21:05"));
        let _ = std::fs::remove_file(&path);
        assert!(
            rows.contains(&("Camera make".to_owned(), "ACME".to_owned())),
            "{rows:?}"
        );
        assert!(rows.contains(&("Lens".to_owned(), "Kit 18-55".to_owned())), "{rows:?}");
        assert!(
            rows.contains(&("Software".to_owned(), "mykrut test".to_owned())),
            "{rows:?}"
        );
        assert!(rows.iter().any(|(k, v)| k == "Dimensions" && v.contains("16")));
    }

    #[test]
    fn a_webp_larger_than_what_is_read_for_its_size_still_has_dimensions() {
        let (width, height) = (900_u32, 700_u32);
        let mut state = 0x9E37_79B9_u32;
        let noise = (0..width * height * 3)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        let webp = Image::from_u8(width, height, ColorType::Rgb, noise)
            .unwrap()
            .encode(Encode::Webp)
            .unwrap();
        assert!(webp.len() > DIMENSIONS_READ_LIMIT as usize, "{} bytes", webp.len());
        let path = crate::test_support::scratch_dir("webp-size").join("noise.webp");
        std::fs::write(&path, webp).unwrap();
        let dimensions = image_dimensions(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(dimensions, Some((width, height)));
    }
}
