//! Rasterizing through Rune's sandboxed SVG renderer and PNG codecs.

use rune_image::{ImageLimits, SvgRasterOptions};

use crate::SvgError;

/// Straight-alpha RGBA8 pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn err(e: impl std::fmt::Display) -> SvgError {
    SvgError::Raster(e.to_string())
}

/// Draws an SVG so its longer side is `max_side` pixels.
pub fn rasterize(svg: &[u8], max_side: u32) -> Result<Raster, SvgError> {
    let (width, height, rgba) = rune_image::svg_rgba_with_options(svg, &SvgRasterOptions::new(max_side)).map_err(err)?;
    Ok(Raster { width, height, rgba })
}

/// Decodes a PNG and fits it inside `max_side` × `max_side` (never upscaling).
pub fn rasterize_png(png: &[u8], max_side: u32) -> Result<Raster, SvgError> {
    let (width, height, rgba) = rune_image::raster_rgba_contain(png, max_side, max_side, ImageLimits::new()).map_err(err)?;
    Ok(Raster { width, height, rgba })
}

/// Pixel size of a PNG without decoding it.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let info = rune_image::probe_raster(png, ImageLimits::new()).ok()?;
    let [w, h] = info.upright_size.unwrap_or(info.encoded_size);
    Some((w, h))
}

/// A `side`-pixel PNG thumbnail of an SVG or PNG icon.
pub fn thumbnail_png(bytes: &[u8], is_svg: bool, side: u32) -> Result<Vec<u8>, SvgError> {
    let r = if is_svg { rasterize(bytes, side)? } else { rasterize_png(bytes, side)? };
    rune_image::encode_png_rgba8(r.width, r.height, &r.rgba).map_err(err)
}

/// Mean absolute difference per channel (0–255) between two rasters of the same size, with
/// colour weighted by alpha so invisible pixels don't count. `None` when the sizes differ.
pub fn mean_abs_diff(a: &Raster, b: &Raster) -> Option<f64> {
    if a.width != b.width || a.height != b.height || a.rgba.len() != b.rgba.len() {
        return None;
    }
    let mut total = 0u64;
    for (pa, pb) in a.rgba.as_chunks::<4>().0.iter().zip(b.rgba.as_chunks::<4>().0.iter()) {
        let (aa, ab) = (u32::from(pa[3]), u32::from(pb[3]));
        for c in 0..3 {
            let va = u32::from(pa[c]) * aa / 255;
            let vb = u32::from(pb[c]) * ab / 255;
            total += u64::from(va.abs_diff(vb));
        }
        total += u64::from(aa.abs_diff(ab));
    }
    Some(total as f64 / a.rgba.len() as f64)
}

/// Encodes a raster as PNG.
pub fn encode_png(r: &Raster) -> Result<Vec<u8>, SvgError> {
    rune_image::encode_png_rgba8(r.width, r.height, &r.rgba).map_err(err)
}
