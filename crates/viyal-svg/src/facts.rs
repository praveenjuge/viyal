//! Reads what the index stores about an icon: size, viewBox, stroke vs fill and colours.

use crate::tree::{Element, Node};

/// How an icon is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    Stroke,
    Fill,
    Mixed,
}

impl Style {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stroke => "stroke",
            Self::Fill => "fill",
            Self::Mixed => "mixed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "stroke" => Some(Self::Stroke),
            "fill" => Some(Self::Fill),
            "mixed" => Some(Self::Mixed),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SvgFacts {
    /// `min-x min-y width height`, from the viewBox or the root's width and height.
    pub view_box: [f32; 4],
    /// Intrinsic size in CSS pixels.
    pub width: f32,
    pub height: f32,
    pub style: Style,
    /// Distinct explicit colours, lower-cased (`currentColor` and `none` excluded).
    pub colors: Vec<String>,
}

const SHAPES: &[&str] = &["path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "text", "use"];

pub fn facts_of(root: &Element) -> SvgFacts {
    let parsed_vb = root.attr("viewBox").and_then(parse_view_box);
    let w = root.attr("width").and_then(parse_length);
    let h = root.attr("height").and_then(parse_length);
    let view_box = parsed_vb.unwrap_or([0.0, 0.0, w.unwrap_or(24.0), h.unwrap_or(24.0)]);
    let width = w.unwrap_or(view_box[2]);
    let height = h.unwrap_or(view_box[3]);

    let mut paint = Paint::default();
    walk_paint(root, Inherited { fill: Some("black".into()), stroke: None, stroke_width_zero: false }, &mut paint);
    let style = match (paint.fill, paint.stroke) {
        (_, false) => Style::Fill,
        (false, true) => Style::Stroke,
        (true, true) => Style::Mixed,
    };
    SvgFacts { view_box, width, height, style, colors: paint.colors }
}

#[derive(Default)]
struct Paint {
    fill: bool,
    stroke: bool,
    colors: Vec<String>,
}

#[derive(Clone)]
struct Inherited {
    fill: Option<String>,
    stroke: Option<String>,
    stroke_width_zero: bool,
}

fn style_decl<'a>(el: &'a Element, prop: &str) -> Option<&'a str> {
    let style = el.attr("style")?;
    style.split(';').find_map(|d| {
        let (k, v) = d.split_once(':')?;
        (k.trim() == prop).then(|| v.trim())
    })
}

fn prop<'a>(el: &'a Element, name: &str) -> Option<&'a str> {
    style_decl(el, name).or_else(|| el.attr(name)).map(str::trim)
}

fn walk_paint(el: &Element, mut inh: Inherited, out: &mut Paint) {
    if el.local() == "defs" || el.local() == "clipPath" || el.local() == "mask" || el.local() == "symbol" {
        // Painting inside these is counted where it is used, not here; but record colours.
        el.walk(&mut |e| {
            for p in ["fill", "stroke", "stop-color"] {
                if let Some(v) = prop(e, p) {
                    note_color(v, &mut out.colors);
                }
            }
        });
        return;
    }
    if let Some(f) = prop(el, "fill") {
        inh.fill = Some(f.to_owned());
    }
    if let Some(s) = prop(el, "stroke") {
        inh.stroke = Some(s.to_owned());
    }
    if let Some(w) = prop(el, "stroke-width") {
        inh.stroke_width_zero = w.trim_end_matches("px").parse::<f32>().is_ok_and(|n| n == 0.0);
    }
    if SHAPES.contains(&el.local()) {
        if let Some(f) = inh.fill.as_deref().filter(|f| !is_none(f)) {
            // An open line has nothing to fill.
            if el.local() != "line" {
                out.fill = true;
            }
            note_color(f, &mut out.colors);
        }
        if let Some(s) = inh.stroke.as_deref().filter(|s| !is_none(s)) {
            if !inh.stroke_width_zero {
                out.stroke = true;
                note_color(s, &mut out.colors);
            }
        }
    }
    for child in &el.children {
        if let Node::Element(c) = child {
            walk_paint(c, inh.clone(), out);
        }
    }
}

fn is_none(v: &str) -> bool {
    v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("transparent")
}

fn note_color(v: &str, colors: &mut Vec<String>) {
    let lower = v.trim().to_ascii_lowercase();
    if lower.is_empty() || is_none(&lower) || lower == "currentcolor" || lower == "inherit" || lower.starts_with("url(") {
        return;
    }
    let canon = canonical_hex(&lower).unwrap_or(lower);
    if !colors.contains(&canon) {
        colors.push(canon);
    }
}

/// `#abc` → `#aabbcc`; `black`/`white` to hex so they count once.
fn canonical_hex(v: &str) -> Option<String> {
    match v {
        "black" => return Some("#000000".into()),
        "white" => return Some("#ffffff".into()),
        _ => {}
    }
    let hex = v.strip_prefix('#')?;
    match hex.len() {
        3 => Some(hex.chars().fold(String::from("#"), |mut s, c| {
            s.push(c);
            s.push(c);
            s
        })),
        6 => Some(v.to_owned()),
        _ => None,
    }
}

pub fn parse_view_box(v: &str) -> Option<[f32; 4]> {
    let mut it = v.split(|c: char| c.is_whitespace() || c == ',').filter(|s| !s.is_empty()).map(str::parse::<f32>);
    let vb = [it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?];
    (vb[2] > 0.0 && vb[3] > 0.0).then_some(vb)
}

fn parse_length(v: &str) -> Option<f32> {
    let v = v.trim();
    if v.ends_with('%') {
        return None;
    }
    let n: f32 = v.trim_end_matches(|c: char| c.is_ascii_alphabetic()).trim().parse().ok()?;
    (n > 0.0).then_some(n)
}
