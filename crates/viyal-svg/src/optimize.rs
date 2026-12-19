//! A small, conservative SVG optimizer: strips editor cruft and rounds numbers. It never
//! rewrites path geometry beyond number precision, so output renders like the input.

use std::collections::HashSet;

use crate::tree::{Element, Node, local_name};

/// Decimal places kept for numbers in geometry attributes.
const PRECISION: usize = 3;

/// Elements removed outright.
const DROP_ELEMENTS: &[&str] = &["metadata", "title", "desc"];

/// Namespace prefixes written by editors.
const EDITOR_PREFIXES: &[&str] = &["sodipodi", "inkscape", "sketch", "figma", "serif", "adobe", "i", "x", "graph", "a", "dc", "cc", "rdf"];

/// Attributes that never change rendering.
const DROP_ATTRS: &[&str] = &["version", "xml:space", "enable-background", "data-name", "baseProfile", "xmlns:svg"];

/// Attributes whose numbers get rounded.
const NUMERIC_ATTRS: &[&str] = &[
    "d", "points", "transform", "viewBox", "x", "y", "x1", "y1", "x2", "y2", "cx", "cy", "r", "rx", "ry", "width", "height",
    "stroke-width", "offset", "gradientTransform", "patternTransform", "fx", "fy",
];

pub fn optimize_tree(root: &mut Element) {
    let mut used_ids = HashSet::new();
    root.walk(&mut |el| collect_refs(el, &mut used_ids));
    let mut uses_xlink = false;
    root.walk(&mut |el| uses_xlink |= el.attrs.iter().any(|(k, _)| k.starts_with("xlink:")));
    clean(root, &used_ids, true);
    if uses_xlink && root.attr("xmlns:xlink").is_none() {
        root.set_attr("xmlns:xlink", "http://www.w3.org/1999/xlink");
    }
    if !uses_xlink {
        root.remove_attr("xmlns:xlink");
    }
    if root.attr("xmlns").is_none() {
        root.attrs.insert(0, ("xmlns".into(), "http://www.w3.org/2000/svg".into()));
    }
}

fn collect_refs(el: &Element, ids: &mut HashSet<String>) {
    for (k, v) in &el.attrs {
        if local_name(k) == "href" {
            if let Some(id) = v.trim().strip_prefix('#') {
                ids.insert(id.to_owned());
            }
        }
        let mut rest = v.as_str();
        while let Some(i) = rest.find("url(") {
            let after = rest[i + 4..].trim_start_matches(['\'', '"', ' ']);
            if let Some(id) = after.strip_prefix('#') {
                let end = id.find([')', '\'', '"', ' ']).unwrap_or(id.len());
                ids.insert(id[..end].to_owned());
            }
            rest = &rest[i + 4..];
        }
    }
    if el.local() == "style" {
        // Ids referenced from CSS (`#id`, `url(#id)`) are kept wholesale by keeping every id.
        ids.insert("*".into());
    }
}

fn is_editor(name: &str) -> bool {
    name.split_once(':').is_some_and(|(prefix, _)| EDITOR_PREFIXES.contains(&prefix))
        || name.strip_prefix("xmlns:").is_some_and(|p| p != "xlink")
}

fn clean(el: &mut Element, used_ids: &HashSet<String>, is_root: bool) {
    let keep_all_ids = used_ids.contains("*");
    el.attrs.retain(|(k, v)| {
        if is_editor(k) || DROP_ATTRS.contains(&k.as_str()) {
            return false;
        }
        if k == "id" && !keep_all_ids && !used_ids.contains(v) {
            return false;
        }
        if k == "transform" && is_identity_transform(v) {
            return false;
        }
        true
    });
    if is_root {
        // `width`/`height` on the root make icons render at a fixed size; keep them only when
        // there is no viewBox to fall back on.
        if el.attr("viewBox").is_some() {
            el.remove_attr("x");
            el.remove_attr("y");
        }
    }
    for (k, v) in &mut el.attrs {
        if NUMERIC_ATTRS.contains(&k.as_str()) {
            *v = round_numbers(v);
        } else if k == "style" {
            *v = collapse_ws(v);
        }
    }
    let keeps_text = matches!(el.local(), "text" | "tspan" | "textPath" | "style");
    let mut children = std::mem::take(&mut el.children);
    children.retain_mut(|child| match child {
        Node::Element(c) => {
            if DROP_ELEMENTS.contains(&c.local()) || is_editor(&c.name) {
                return false;
            }
            clean(c, used_ids, false);
            !(c.local() == "g" && c.children.is_empty()) && !(c.local() == "defs" && c.children.is_empty())
        }
        Node::Text(t) => keeps_text && !t.trim().is_empty(),
    });
    // Hoist the children of attribute-less groups into this element.
    let mut flat = Vec::with_capacity(children.len());
    for child in children {
        match child {
            Node::Element(c) if c.local() == "g" && c.attrs.is_empty() => flat.extend(c.children),
            other => flat.push(other),
        }
    }
    el.children = flat;
}

fn is_identity_transform(v: &str) -> bool {
    let compact: String = v.chars().filter(|c| !c.is_whitespace()).collect();
    matches!(
        compact.as_str(),
        "" | "translate(0)" | "translate(0,0)" | "scale(1)" | "scale(1,1)" | "rotate(0)" | "matrix(1,0,0,1,0,0)"
    ) || v.split_whitespace().collect::<Vec<_>>() == ["matrix(1", "0", "0", "1", "0", "0)"]
}

fn collapse_ws(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Rounds every decimal number in `v` to [`PRECISION`] places and trims trailing zeros,
/// keeping separators so path data parses the same.
pub fn round_numbers(v: &str) -> String {
    let bytes = v.as_bytes();
    let mut out = String::with_capacity(v.len());
    let mut i = 0;
    let mut last_was_space = true;
    while i < bytes.len() {
        let c = bytes[i];
        let starts_number = c.is_ascii_digit()
            || (c == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
            || ((c == b'-' || c == b'+') && bytes.get(i + 1).is_some_and(|n| n.is_ascii_digit() || *n == b'.'));
        if !starts_number {
            if c.is_ascii_whitespace() || c == b',' {
                if !last_was_space {
                    out.push(' ');
                    last_was_space = true;
                }
            } else {
                // Drop a separator right before a command letter or paren: `M 1 2 L` → `M1 2L`.
                if last_was_space && out.ends_with(' ') && (c.is_ascii_alphabetic() || c == b')' || c == b'(') {
                    out.pop();
                }
                out.push(c as char);
                last_was_space = c.is_ascii_alphabetic() || c == b'(';
            }
            i += 1;
            continue;
        }
        let start = i;
        if c == b'-' || c == b'+' {
            i += 1;
        }
        let mut seen_dot = false;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || (bytes[i] == b'.' && !seen_dot)) {
            seen_dot |= bytes[i] == b'.';
            i += 1;
        }
        if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
            let mut j = i + 1;
            if j < bytes.len() && (bytes[j] == b'-' || bytes[j] == b'+') {
                j += 1;
            }
            if j < bytes.len() && bytes[j].is_ascii_digit() {
                i = j;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
        }
        let token = &v[start..i];
        let formatted = format_number(token);
        // A negative number separates itself; anything else needs a gap after a number.
        if !last_was_space && !formatted.starts_with('-') && out.ends_with(|ch: char| ch.is_ascii_digit() || ch == '.') {
            out.push(' ');
        }
        if formatted.starts_with('-') && out.ends_with(' ') && out[..out.len() - 1].ends_with(|ch: char| ch.is_ascii_digit() || ch == '.') {
            out.pop();
        }
        out.push_str(&formatted);
        // `1.0` → `1` followed by `.5` would merge into `1.5`.
        if !formatted.contains('.') && bytes.get(i) == Some(&b'.') {
            out.push(' ');
            last_was_space = true;
        } else {
            last_was_space = false;
        }
    }
    out.trim_end().to_owned()
}

fn format_number(token: &str) -> String {
    let Ok(n) = token.parse::<f64>() else { return token.to_owned() };
    if !n.is_finite() {
        return token.to_owned();
    }
    let mut s = format!("{n:.PRECISION$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".into();
    }
    // Keep the shorter of the two spellings.
    if s.len() <= token.len() { s } else { token.to_owned() }
}
