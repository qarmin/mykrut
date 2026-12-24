use std::fs;

use imagia::ColorType;

use super::*;

fn tmp() -> PathBuf {
    crate::test_support::scratch_dir("thumb")
}

fn save_solid(path: &Path, w: u32, h: u32, px: [u8; 4]) {
    let data = px.repeat((w * h) as usize);
    let image = Image::from_u8(w, h, ColorType::Rgba, data).unwrap();
    fs::write(path, image.to_png().unwrap()).unwrap();
}

#[test]
fn a_video_frame_is_fitted_into_the_side_also_for_a_clip_shorter_than_the_seek() {
    let dir = tmp();
    let clip = dir.join("clip.mp4");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x180:rate=10:duration=0.5",
        ])
        .args(["-pix_fmt", "yuv420p"])
        .arg(&clip)
        .status();
    if !made.is_ok_and(|status| status.success()) {
        return;
    }
    let frame = video_frame(&clip, 160).unwrap();
    assert_eq!((frame.width(), frame.height()), (160, 90));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn md5_is_stable() {
    assert_eq!(md5_hex("file:///abc"), md5_hex("file:///abc"));
    assert_ne!(md5_hex("file:///a"), md5_hex("file:///b"));
}

#[test]
fn cache_path_layout() {
    // We can't assert the exact prefix (depends on XDG_CACHE_HOME) but we
    // can verify the format of the leaf name and size dir.
    let p = cache_path_for("file:///x", ThumbSize::Normal).unwrap();
    assert!(p.parent().unwrap().ends_with("normal"));
    assert!(p.file_name().unwrap().to_string_lossy().ends_with(".png"));
}

#[test]
fn cache_files_are_detected() {
    // A path under the cache root is recognised; an unrelated path is not.
    if let Some(root) = cache_root() {
        let inside = root.join("x-large").join("deadbeef.png");
        assert!(is_in_thumbnail_cache(&inside));
    }
    assert!(!is_in_thumbnail_cache(Path::new("/tmp/some/photo.jpg")));
}

#[test]
fn generate_skips_files_already_in_cache() {
    // Generating for a file that lives in the cache must return that very
    // path (display-as-is) and must NOT create any sibling thumbnail.
    let Some(root) = cache_root() else { return };
    let dir = root.join("x-large");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("fm-test-incache.png");
    save_solid(&src, 200, 200, [10, 20, 30, 255]);

    let out = generate_or_fail(&src, ThumbSize::XLarge, "fm-test");
    assert_eq!(out.as_deref(), Some(src.as_path()));

    let _ = fs::remove_file(&src);
}

#[test]
fn generate_image_creates_thumbnail() {
    let dir = tmp();
    let src = dir.join("test.png");

    // Bigger than the 128 px thumbnail so it's actually downscaled (a
    // sub-128 px image would take the "too small, use original" path).
    save_solid(&src, 300, 200, [200, 50, 50, 255]);

    let result = generate_image(&src, ThumbSize::Normal);
    assert!(result.is_ok(), "thumbnail generation failed: {result:?}");
    let thumb = result.unwrap();
    assert!(thumb.exists());
    assert_ne!(
        thumb,
        std::fs::canonicalize(&src).unwrap(),
        "should be a cached thumbnail, not the original"
    );
    let opened = imagia::decode_file(&thumb).unwrap();
    assert!(opened.width() <= 128 && opened.height() <= 128);

    // Re-generate: should hit the cache (Thumb::MTime is the source's).
    let again = generate_image(&src, ThumbSize::Normal).unwrap();
    assert_eq!(again, thumb);

    // What the freedesktop specification asks of every thumbnail: the origin chunks and mode 0600.
    let text = imagia::png_text::read(&fs::read(&thumb).unwrap()).unwrap();
    let canonical = fs::canonicalize(&src).unwrap();
    let mtime = fs::metadata(&canonical).unwrap().modified().unwrap();
    let secs = mtime
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        .to_string();
    assert!(
        text.contains(&("Thumb::URI".to_owned(), file_uri(&canonical))),
        "{text:?}"
    );
    assert!(text.contains(&("Thumb::MTime".to_owned(), secs)), "{text:?}");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(fs::metadata(&thumb).unwrap().permissions().mode() & 0o777, 0o600);
    // A source replaced by an older file (a restored backup) makes the thumbnail stale, not only a newer one.
    let older = mtime - std::time::Duration::from_hours(24);
    fs::File::options()
        .write(true)
        .open(&src)
        .unwrap()
        .set_modified(older)
        .unwrap();
    assert!(!is_cache_fresh(&thumb, older));
    assert!(is_cache_fresh(&thumb, mtime));

    let _ = fs::remove_dir_all(&dir);
    // Clean up cache entry so the test is self-contained.
    let _ = fs::remove_file(thumb);
}

#[test]
fn small_image_uses_original_and_marks_it() {
    let dir = tmp();
    let src = dir.join("tiny.png");
    // 20×20 is well under any thumbnail size, so a thumbnail would be a
    // pointless copy.
    save_solid(&src, 20, 20, [1, 2, 3, 255]);
    let canonical = std::fs::canonicalize(&src).unwrap();
    let mtime = std::fs::metadata(&canonical).unwrap().modified().unwrap();

    let out = generate_image(&src, ThumbSize::Large).unwrap();
    assert_eq!(out, canonical, "too-small image should resolve to the original path");
    assert!(
        too_small_is_fresh(&canonical, ThumbSize::Large, mtime),
        "a marker should be recorded so the next call short-circuits"
    );

    let _ = fs::remove_dir_all(&dir);
    if let Some(p) = too_small_path_for(&file_uri(&canonical), ThumbSize::Large) {
        let _ = fs::remove_file(p);
    }
}

/// A one-page PDF (200x300) with a red rectangle, with a correct xref table.
fn tiny_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents 4 0 R /Resources << >> >>".to_owned(),
        {
            let stream = "1 0 0 rg 20 20 160 260 re f";
            format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len())
        },
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn a_real_pdf_gets_a_thumbnail_of_its_first_page() {
    let dir = tmp();
    let src = dir.join("doc.pdf");
    fs::write(&src, tiny_pdf()).unwrap();
    let thumb = generate_pdf(&src, ThumbSize::Large).unwrap();
    let image = imagia::decode_file(&thumb).unwrap();
    assert!(
        image.width() > 0 && image.height() > image.width(),
        "a portrait page stays portrait"
    );
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_file(thumb);
}

#[test]
fn a_pdf_page_renders_at_the_requested_scale() {
    let dir = tmp();
    let src = dir.join("doc.pdf");
    fs::write(&src, tiny_pdf()).unwrap();
    let page = render_pdf_page(&src, 2.0).unwrap();
    assert_eq!((page.width(), page.height()), (400, 600));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn camera_raw_and_other_formats_imagia_decodes_are_images() {
    for name in ["IMG_0001.CR2", "DSC_1.nef", "a.dng", "b.ARW"] {
        assert!(matches!(classify(Path::new(name)), Kind::Image), "{name}");
    }
    for name in ["scan.j2k", "sprite.qoi", "render.exr", "texture.dds", "app.icns"] {
        assert!(
            matches!(classify(Path::new(name)), Kind::Image),
            "{name} is decoded by imagia"
        );
    }
    assert!(matches!(classify(Path::new("notes.txt")), Kind::Other));
}

#[test]
fn an_audio_file_without_a_cover_is_an_error_not_a_panic() {
    let dir = tmp();
    let src = dir.join("song.mp3");
    fs::write(&src, [0u8; 512]).unwrap();
    generate_audio(&src, ThumbSize::Large).unwrap_err();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_audio_file_with_an_embedded_cover_gets_it_as_a_thumbnail() {
    use lofty::{
        config::WriteOptions,
        picture::{MimeType, Picture, PictureType},
        tag::{Tag, TagExt, TagType},
    };

    let dir = tmp();
    let cover = dir.join("cover.png");
    save_solid(&cover, 64, 32, [200, 30, 30, 255]);
    let src = dir.join("song.mp3");
    // MPEG-1 Layer III, 128 kbit/s, 44.1 kHz: a 417 byte frame; lofty needs a few to find the stream.
    let frame = [&[0xFF, 0xFB, 0x90, 0x00][..], &[0u8; 413][..]].concat();
    fs::write(&src, frame.repeat(8)).unwrap();
    let mut tag = Tag::new(TagType::Id3v2);
    let picture = Picture::unchecked(fs::read(&cover).unwrap())
        .pic_type(PictureType::CoverFront)
        .mime_type(MimeType::Png)
        .build();
    tag.push_picture(picture);
    tag.save_to_path(&src, WriteOptions::default()).unwrap();

    let thumb = generate_audio(&src, ThumbSize::Large).unwrap();
    let image = imagia::decode_file(&thumb).unwrap();
    assert_eq!((image.width(), image.height()), (64, 32));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_file(thumb);
}

#[test]
fn a_display_thumbnail_is_the_same_whether_just_made_or_read_from_the_cache() {
    let dir = tmp();
    let src = dir.join("display.png");
    let data: Vec<u8> = (0..600 * 400)
        .flat_map(|i: u32| [(i % 600 % 256) as u8, (i / 600 % 256) as u8, 90, 255])
        .collect();
    let image = Image::from_u8(600, 400, ColorType::Rgba, data).unwrap();
    fs::write(&src, image.to_png().unwrap()).unwrap();
    let cached = cache_path_for(&file_uri(&fs::canonicalize(&src).unwrap()), ThumbSize::Large).unwrap();
    let _ = fs::remove_file(&cached);

    let made = display_thumbnail(&src, ThumbSize::Large, "fm-test", 128).unwrap();
    assert!(cached.exists(), "the thumbnail was written to the cache");
    let read = display_thumbnail(&src, ThumbSize::Large, "fm-test", 128).unwrap();
    // 600x400 -> 256x171 in the cache -> 128x86 on the screen
    assert_eq!((made.width(), made.height()), (128, 86));
    assert_eq!((read.width(), read.height()), (128, 86));
    let (made, read) = (made.into_rgba8(), read.into_rgba8());
    let worst = made.iter().zip(&read).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(worst <= 24, "made and read differ by {worst}");

    let _ = fs::remove_file(&cached);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_jpeg_2000_codestream_gets_a_thumbnail() {
    let src = tmp().join("scan.j2k");
    let pixels = [30_u8, 120, 200].repeat(300 * 200);
    let image = imagia::Image::from_u8(300, 200, ColorType::Rgb, pixels).unwrap();
    let bytes = image
        .encode(imagia::Encode::Jpeg2000 {
            resolutions: 5,
            codeblock: 64,
        })
        .unwrap();
    std::fs::write(&src, bytes).unwrap();
    let thumb = generate_or_fail(&src, ThumbSize::Normal, "fm-test").expect("a thumbnail");
    let opened = imagia::decode_file(&thumb).unwrap();
    assert_eq!((opened.width(), opened.height()), (128, 85));
}

#[test]
fn a_bigger_thumbnail_of_another_program_is_used_but_a_smaller_one_is_not() {
    let dir = tmp();
    let src = dir.join("reused.png");
    let image = Image::from_u8(900, 600, ColorType::Rgb, vec![90; 900 * 600 * 3]).unwrap();
    fs::write(&src, image.to_png().unwrap()).unwrap();
    let bigger = generate_image(&src, ThumbSize::XLarge).unwrap();
    assert_eq!(generate_image(&src, ThumbSize::Large).unwrap(), bigger);
    let biggest = generate_image(&src, ThumbSize::XxLarge).unwrap();
    assert_ne!(biggest, bigger);
    let _ = fs::remove_file(&bigger);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_huge_pdf_is_not_read() {
    let src = tmp().join("huge.pdf");
    let file = fs::File::create(&src).unwrap();
    file.set_len(3 << 30).unwrap();
    assert!(matches!(
        render_pdf_page(&src, 1.0),
        Err(ThumbnailError::TooBig(size)) if size == 3 << 30
    ));
    fs::remove_file(&src).unwrap();
}
