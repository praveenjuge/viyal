//! Getting icons out of Viyal: SVG text, React JSX, Tailwind-ready JSX, and files on disk with
//! size, colour and PNG scales.

#![forbid(unsafe_code)]

mod jsx;

use std::path::{Path, PathBuf};

pub use jsx::{component_name, to_jsx, to_tailwind_jsx};

/// What the export dialog writes.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportOptions {
    pub svg: bool,
    pub png: bool,
    /// PNG scales, from 1×, 2× and 3×.
    pub scales: Vec<u32>,
    /// Size of the 1× PNG's longer side, in pixels.
    pub size: u32,
    /// Recolour every paint to this CSS colour.
    pub color: Option<String>,
    /// File name without extension. `{name}` is the icon name as a slug, `{set}` its set,
    /// `{size}` the 1× size.
    pub pattern: String,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self { svg: true, png: false, scales: vec![1, 2, 3], size: 24, color: None, pattern: "{name}".into() }
    }
}

/// One icon to export.
#[derive(Clone, Debug)]
pub struct ExportIcon<'a> {
    pub name: &'a str,
    pub set: &'a str,
    pub is_svg: bool,
    /// The optimized SVG text or PNG bytes.
    pub bytes: &'a [u8],
}

#[derive(Debug)]
pub enum ExportError {
    Io(std::io::Error),
    Svg(viyal_svg::SvgError),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Svg(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ExportError {}

impl From<std::io::Error> for ExportError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<viyal_svg::SvgError> for ExportError {
    fn from(e: viyal_svg::SvgError) -> Self {
        Self::Svg(e)
    }
}

/// `arrow right` → `arrow-right`.
pub fn slug(name: &str) -> String {
    let mut s = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_alphanumeric() {
            s.extend(c.to_lowercase());
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-');
    if s.is_empty() { "icon".into() } else { s.to_owned() }
}

fn file_stem(pattern: &str, icon: &ExportIcon<'_>, size: u32) -> String {
    let stem = pattern.replace("{name}", &slug(icon.name)).replace("{set}", &slug(icon.set)).replace("{size}", &size.to_string());
    // Keep names to one path segment.
    let stem: String = stem.chars().map(|c| if c == '/' || c == ':' || c == '\\' { '-' } else { c }).collect();
    if stem.trim().is_empty() { slug(icon.name) } else { stem }
}

/// Writes every icon into `dir` as `options` says. Names that collide get ` 2`, ` 3`… added.
/// Returns the files written.
pub fn export(icons: &[ExportIcon<'_>], dir: &Path, options: &ExportOptions) -> Result<Vec<PathBuf>, ExportError> {
    std::fs::create_dir_all(dir)?;
    let mut written = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for icon in icons {
        let base = file_stem(&options.pattern, icon, options.size);
        let mut stem = base.clone();
        let mut n = 2;
        while !taken.insert(stem.clone()) {
            stem = format!("{base} {n}");
            n += 1;
        }
        let svg_text = if icon.is_svg {
            let text = String::from_utf8_lossy(icon.bytes).into_owned();
            Some(match &options.color {
                Some(c) => viyal_svg::recolor(&text, c),
                None => text,
            })
        } else {
            None
        };
        if options.svg {
            if let Some(text) = &svg_text {
                let path = dir.join(format!("{stem}.svg"));
                std::fs::write(&path, text)?;
                written.push(path);
            }
        }
        if options.png || (options.svg && !icon.is_svg) {
            let mut scales = options.scales.clone();
            if scales.is_empty() {
                scales.push(1);
            }
            for scale in scales {
                let side = options.size.max(1) * scale;
                let raster = match &svg_text {
                    Some(text) => viyal_svg::rasterize(text.as_bytes(), side)?,
                    None => viyal_svg::rasterize_png(icon.bytes, side)?,
                };
                let png = rune_png(&raster)?;
                let suffix = if scale == 1 { String::new() } else { format!("@{scale}x") };
                let path = dir.join(format!("{stem}{suffix}.png"));
                std::fs::write(&path, png)?;
                written.push(path);
            }
        }
    }
    Ok(written)
}

fn rune_png(r: &viyal_svg::Raster) -> Result<Vec<u8>, ExportError> {
    // Re-encode through the thumbnail path's encoder.
    viyal_svg::encode_png(r).map_err(ExportError::Svg)
}

#[cfg(test)]
mod tests;
