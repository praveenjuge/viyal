//! Strips anything in an SVG that can run code or reach outside the file.

use crate::SvgError;
use crate::tree::{Element, Node, local_name};

/// Elements dropped with everything inside them.
const BLOCKED: &[&str] = &[
    "script",
    "foreignObject",
    "iframe",
    "object",
    "embed",
    "audio",
    "video",
    "canvas",
    "handler",
    "listener",
];

/// Removes scripts, event handlers, external references and other active content in place.
/// Fails when the root isn't `<svg>`.
pub fn sanitize_tree(root: &mut Element) -> Result<(), SvgError> {
    if root.local() != "svg" {
        return Err(SvgError::NotSvg);
    }
    clean(root);
    Ok(())
}

fn clean(el: &mut Element) {
    el.attrs.retain(|(k, v)| keep_attr(k, v));
    let is_style = el.local() == "style";
    el.children.retain_mut(|child| match child {
        Node::Element(c) => {
            if BLOCKED.iter().any(|b| b.eq_ignore_ascii_case(c.local())) || animates_unsafe(c) {
                return false;
            }
            clean(c);
            true
        }
        Node::Text(t) => {
            if is_style {
                *t = clean_css(t);
            }
            true
        }
    });
}

/// `<set>` and `<animate>` can rewrite `href` or event attributes after load.
fn animates_unsafe(el: &Element) -> bool {
    matches!(el.local(), "set" | "animate" | "animateTransform" | "animateMotion")
        && el.attr("attributeName").is_some_and(|a| {
            let a = local_name(a).to_ascii_lowercase();
            a == "href" || a.starts_with("on")
        })
}

fn keep_attr(key: &str, value: &str) -> bool {
    let local = local_name(key).to_ascii_lowercase();
    if local.starts_with("on") {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.contains("javascript:") || compact.contains("vbscript:") || compact.contains("data:text/html") {
        return false;
    }
    if local == "href" || local == "src" {
        return value.trim_start().starts_with('#');
    }
    if local == "style" {
        return !css_is_unsafe(&compact);
    }
    if compact.contains("url(") {
        return only_local_urls(&compact);
    }
    true
}

fn css_is_unsafe(compact: &str) -> bool {
    compact.contains("expression(") || compact.contains("@import") || (compact.contains("url(") && !only_local_urls(compact))
}

/// True when every `url(...)` in `s` points inside the document (`url(#id)`).
fn only_local_urls(s: &str) -> bool {
    let mut rest = s;
    while let Some(i) = rest.find("url(") {
        let after = rest[i + 4..].trim_start_matches(['\'', '"']);
        if !after.starts_with('#') {
            return false;
        }
        rest = after;
    }
    true
}

/// Removes `@import` rules and non-local `url()` references from a `<style>` block.
fn clean_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    for decl in css.split_inclusive([';', '}']) {
        let compact: String = decl.to_ascii_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
        if css_is_unsafe(&compact) {
            if decl.ends_with('}') {
                out.push('}');
            }
            continue;
        }
        out.push_str(decl);
    }
    out
}
