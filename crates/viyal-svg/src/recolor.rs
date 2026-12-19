//! Recolouring for export and Tailwind copy.

use crate::tree::{self, Element, Node};

/// Replaces every explicit paint (`fill`, `stroke`, `stop-color`, `color`, and the same in
/// `style`) with `color`, leaving `none` and `url(#…)` alone. Unpainted roots get `fill` set so
/// default-black shapes follow too. Returns `svg` unchanged if it doesn't parse.
pub fn recolor(svg: &str, color: &str) -> String {
    let Ok(mut root) = tree::parse(svg) else { return svg.to_owned() };
    paint(&mut root, color);
    let paints_root = root.attr("fill").is_some() || root.attr("stroke").is_some();
    if !paints_root {
        root.set_attr("fill", color);
    }
    tree::write(&root)
}

fn replaceable(v: &str) -> bool {
    let v = v.trim();
    !(v.eq_ignore_ascii_case("none") || v.starts_with("url(") || v.eq_ignore_ascii_case("transparent") || v.eq_ignore_ascii_case("inherit"))
}

fn paint(el: &mut Element, color: &str) {
    for (k, v) in &mut el.attrs {
        if matches!(k.as_str(), "fill" | "stroke" | "stop-color" | "color") && replaceable(v) {
            *v = color.to_owned();
        } else if k == "style" {
            *v = v
                .split(';')
                .map(|d| match d.split_once(':') {
                    Some((p, val)) if matches!(p.trim(), "fill" | "stroke" | "stop-color" | "color") && replaceable(val) => {
                        format!("{}:{color}", p.trim())
                    }
                    _ => d.to_owned(),
                })
                .collect::<Vec<_>>()
                .join(";");
        }
    }
    for child in &mut el.children {
        if let Node::Element(c) = child {
            paint(c, color);
        }
    }
}
