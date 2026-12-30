use crate::bit_reader::BitWriter;
use crate::filter::FilterResult;
use crate::object::stream::{ImageColorSpace, ImageData, ImageDecodeParams};
use alloc::borrow::Cow;
use alloc::vec;
use alloc::vec::Vec;
use imagia::{Jpeg2000Colour, Jpeg2000Request};

const OUTPUT_BITS: u8 = 8;

pub(crate) fn decode(data: &[u8], params: &ImageDecodeParams) -> Option<FilterResult<'static>> {
    let request = Jpeg2000Request {
        fit: params.target_dimension,
        resolve_palette: false,
        colour_channels: params.num_components.filter(|_| !params.is_indexed),
    };
    let image = imagia::decode_jpeg2000_components(data, request).ok()?;
    let cs = match image.colour {
        Jpeg2000Colour::Gray => ImageColorSpace::Gray,
        Jpeg2000Colour::Rgb => ImageColorSpace::Rgb,
        Jpeg2000Colour::Cmyk => ImageColorSpace::Cmyk,
        Jpeg2000Colour::Other(n) => ImageColorSpace::Unknown(n),
    };
    let colour_channels = image.colour.channels();
    if image.planes.len() < colour_channels + usize::from(image.has_alpha) {
        return None;
    }
    // Palette indices keep their precision; everything else is scaled to 8 bits, as hayro-jpeg2000 gave it.
    let bpc = if params.is_indexed {
        image.precision
    } else {
        OUTPUT_BITS
    };
    let max = (1_u32 << image.precision) - 1;
    let sample = |v: u16| {
        if bpc == image.precision {
            u32::from(v)
        } else {
            (u32::from(v) * 255 + max / 2) / max
        }
    };
    let width = image.width as usize;
    let data = pack(&image.planes[..colour_channels], width, bpc, sample)?;
    let alpha = if image.has_alpha {
        Some(pack(&image.planes[colour_channels..=colour_channels], width, bpc, sample)?)
    } else {
        None
    };

    Some(FilterResult {
        data: Cow::Owned(data),
        image_data: Some(ImageData {
            alpha,
            color_space: Some(cs),
            bits_per_component: bpc,
            width: image.width,
            height: image.height,
        }),
    })
}

/// Interleaves `planes` row by row at `bits` per sample, each row starting on a byte.
fn pack(planes: &[Vec<u16>], width: usize, bits: u8, sample: impl Fn(u16) -> u32) -> Option<Vec<u8>> {
    let pixels = planes.first()?.len();
    if bits == OUTPUT_BITS {
        let mut out = vec![0; pixels * planes.len()];
        for (c, plane) in planes.iter().enumerate() {
            let column = out.iter_mut().skip(c).step_by(planes.len());
            for (target, &v) in column.zip(plane) {
                *target = sample(v) as u8;
            }
        }
        return Some(out);
    }
    let height = pixels.checked_div(width)?;
    let row_bytes = (width * planes.len() * usize::from(bits)).div_ceil(8);
    let mut out = vec![0; row_bytes.checked_mul(height)?];
    let mut writer = BitWriter::new(&mut out, bits)?;
    for y in 0..height {
        for i in y * width..(y + 1) * width {
            for plane in planes {
                writer.write(sample(plane[i]))?;
            }
        }
        writer.align();
    }
    let end = writer.cur_pos();
    out.truncate(end);
    Some(out)
}
