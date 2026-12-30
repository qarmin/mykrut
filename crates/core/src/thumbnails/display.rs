//! Thumbnails as the screen wants them: pixels at most a given size, without writing the cache file and reading it
//! back when the thumbnail was only just made.

use std::path::Path;

use imagia::{Image, ops::Filter};
use tracing::warn;

use super::{
    Kind, Made, ThumbSize, classify, external, generate_or_fail, image_thumbnail, is_in_thumbnail_cache, mark_failed,
};

/// The thumbnail of `src` (made with [`generate_or_fail`] rules: freedesktop cache of `size`, fail marks under
/// `app_name`) as pixels at most `max_px` on either side. A picture whose thumbnail is made now is fitted from the
/// pixels just written to the cache instead of decoding that PNG again.
pub fn display_thumbnail(src: &Path, size: ThumbSize, app_name: &str, max_px: u32) -> Option<Image> {
    if is_in_thumbnail_cache(src) || classify(src) != Kind::Image {
        let path = generate_or_fail(src, size, app_name)?;
        return decode_fitted(&path, max_px);
    }
    match image_thumbnail(src, size) {
        Ok(Made::Found(path)) => decode_fitted(&path, max_px),
        Ok(Made::Written { image, .. }) => image
            .resize_to_fit(max_px, max_px, Filter::Lanczos3)
            .inspect_err(|err| warn!(?err, src = %src.display(), "thumbnail resize failed"))
            .ok(),
        Err(err) => {
            warn!(?err, src = %src.display(), "thumbnail generation failed");
            if let Some(Ok(path)) = external::generate(src, size, app_name) {
                return decode_fitted(&path, max_px);
            }
            let _ = mark_failed(src, app_name);
            None
        }
    }
}

fn decode_fitted(path: &Path, max_px: u32) -> Option<Image> {
    imagia::thumbnail_file(path, max_px, max_px)
        .inspect_err(|err| warn!(?err, path = %path.display(), "thumbnail decode failed"))
        .ok()
        .map(|thumb| thumb.image)
}
