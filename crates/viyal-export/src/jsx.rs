//! SVG → React component source.

use std::fmt::Write as _;

use viyal_svg::tree::{self, Element, Node};

/// `arrow right` → `ArrowRight`; names starting with a digit get an `Icon` prefix.
pub fn component_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for word in name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        return "Icon".into();
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert_str(0, "Icon");
    }
    out
}

/// A React component that renders `svg`, spreading its props onto the root `<svg>`.
pub fn to_jsx(svg: &str, name: &str) -> String {
    render(svg, name, false)
}

/// Like [`to_jsx`], with paints set to `currentColor` and `className="size-6"`, so colour and
/// size come from Tailwind classes.
pub fn to_tailwind_jsx(svg: &str, name: &str) -> String {
    render(&viyal_svg::recolor(svg, "currentColor"), name, true)
}

fn render(svg: &str, name: &str, tailwind: bool) -> String {
    let comp = component_name(name);
    let Ok(mut root) = tree::parse(svg) else {
        return format!("// Could not read this SVG\nexport function {comp}() {{\n  return null;\n}}\n");
    };
    if tailwind {
        root.remove_attr("width");
        root.remove_attr("height");
        root.remove_attr("class");
        root.set_attr("class", "size-6");
    }
    let mut body = String::new();
    write_el(&root, 2, true, &mut body);
    format!("export function {comp}(props) {{\n  return (\n{body}  );\n}}\n")
}

fn write_el(el: &Element, depth: usize, is_root: bool, out: &mut String) {
    let pad = "  ".repeat(depth);
    out.push_str(&pad);
    out.push('<');
    out.push_str(&el.name);
    for (k, v) in &el.attrs {
        if k == "xmlns:xlink" {
            continue;
        }
        let key = jsx_attr(k);
        if k == "style" {
            write!(out, " style={{{{{}}}}}", style_object(v)).ok();
        } else {
            write!(out, " {key}=\"{}\"", tree::escape_attr(v).replace('{', "&#123;").replace('}', "&#125;")).ok();
        }
    }
    if is_root {
        out.push_str(" {...props}");
    }
    let children: Vec<&Node> = el.children.iter().filter(|c| !matches!(c, Node::Text(t) if t.trim().is_empty())).collect();
    if children.is_empty() {
        out.push_str(" />\n");
        return;
    }
    out.push_str(">\n");
    for child in children {
        match child {
            Node::Element(c) => write_el(c, depth + 1, false, out),
            Node::Text(t) => {
                // JSX treats `{` and `}` as expressions; wrap text in a string literal.
                let text = t.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
                writeln!(out, "{}  {{{}}}", pad, json_string(&text)).ok();
            }
        }
    }
    writeln!(out, "{pad}</{}>", el.name).ok();
}

/// `stroke-width` → `strokeWidth`, `class` → `className`, `xlink:href` → `xlinkHref`;
/// `data-*` and `aria-*` stay as they are.
fn jsx_attr(k: &str) -> String {
    match k {
        "class" => return "className".into(),
        "for" => return "htmlFor".into(),
        _ => {}
    }
    if k.starts_with("data-") || k.starts_with("aria-") {
        return k.to_owned();
    }
    camel(k, &['-', ':'])
}

fn camel(s: &str, seps: &[char]) -> String {
    let mut out = String::with_capacity(s.len());
    let mut up = false;
    for c in s.chars() {
        if seps.contains(&c) {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// `fill:red; stroke-width:2` → `fill: "red", strokeWidth: "2"`.
fn style_object(style: &str) -> String {
    style
        .split(';')
        .filter_map(|d| d.split_once(':'))
        .map(|(k, v)| format!("{}: {}", camel(k.trim(), &['-']), json_string(v.trim())))
        .collect::<Vec<_>>()
        .join(", ")
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {
                write!(out, "\\u{:04x}", c as u32).ok();
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
