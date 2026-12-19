//! SVG handling for Viyal: sanitize, optimize, read facts and rasterize icons.
//!
//! Every icon goes through [`process`] once on import. The original bytes are kept untouched
//! by the caller; the optimized copy is what drag-out, copy and export use.

#![forbid(unsafe_code)]

mod facts;
mod optimize;
mod raster;
mod recolor;
mod sanitize;
pub mod tree;

pub use facts::{Style, SvgFacts, parse_view_box};
pub use optimize::round_numbers;
pub use raster::{Raster, encode_png, mean_abs_diff, png_size, rasterize, rasterize_png, thumbnail_png};
pub use recolor::recolor;

/// Largest file Viyal imports.
pub const MAX_ICON_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SvgError {
    NotSvg,
    TooLarge(usize),
    Malformed(String),
    Unsafe(String),
    Raster(String),
}

impl std::fmt::Display for SvgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotSvg => f.write_str("not an SVG file"),
            Self::TooLarge(n) => write!(f, "file is {n} bytes; the limit is 1 MB"),
            Self::Malformed(m) => write!(f, "malformed SVG: {m}"),
            Self::Unsafe(m) => write!(f, "unsafe SVG content: {m}"),
            Self::Raster(m) => write!(f, "could not draw SVG: {m}"),
        }
    }
}

impl std::error::Error for SvgError {}

/// The result of running an SVG through the import pipeline.
#[derive(Clone, Debug, PartialEq)]
pub struct Processed {
    /// Sanitized and optimized SVG text.
    pub optimized: String,
    pub facts: SvgFacts,
}

/// Sanitizes, optimizes and inspects `raw` SVG bytes.
pub fn process(raw: &[u8]) -> Result<Processed, SvgError> {
    if raw.len() > MAX_ICON_BYTES {
        return Err(SvgError::TooLarge(raw.len()));
    }
    let text = std::str::from_utf8(raw).map_err(|_| SvgError::Malformed("not UTF-8".into()))?;
    let text = text.trim_start_matches('\u{feff}');
    let mut root = tree::parse(text)?;
    sanitize::sanitize_tree(&mut root)?;
    let facts = facts::facts_of(&root);
    optimize::optimize_tree(&mut root);
    if root.attr("viewBox").is_none() {
        let [x, y, w, h] = facts.view_box;
        root.set_attr("viewBox", round_numbers(&format!("{x} {y} {w} {h}")));
    }
    Ok(Processed { optimized: tree::write(&root), facts })
}

/// Only sanitizes, keeping the document otherwise as written.
pub fn sanitize(raw: &str) -> Result<String, SvgError> {
    let mut root = tree::parse(raw)?;
    sanitize::sanitize_tree(&mut root)?;
    Ok(tree::write(&root))
}

/// True when `bytes` look like an SVG document (after optional BOM, XML prolog and comments).
pub fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(2048)];
    let s = String::from_utf8_lossy(head);
    s.contains("<svg")
}

/// True when `bytes` start with the PNG signature.
pub fn looks_like_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// Turns a file name into an icon name: `arrow-right.svg` → `arrow right`,
/// `ArrowRight24.svg` → `arrow right 24`.
pub fn name_from_filename(file_name: &str) -> String {
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s);
    let mut out = String::with_capacity(stem.len() + 4);
    let mut prev: Option<char> = None;
    for c in stem.chars() {
        let sep = c == '-' || c == '_' || c == ' ' || c == '.';
        if sep {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
        } else {
            if let Some(p) = prev {
                let boundary = (p.is_lowercase() && c.is_uppercase()) || (p.is_alphabetic() && c.is_ascii_digit()) || (p.is_ascii_digit() && c.is_alphabetic());
                if boundary && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            out.extend(c.to_lowercase());
        }
        prev = Some(c);
    }
    let trimmed = out.trim();
    if trimmed.is_empty() { "untitled".into() } else { trimmed.to_owned() }
}

#[cfg(test)]
mod tests;
