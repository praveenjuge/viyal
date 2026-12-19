//! A small owned XML tree: enough to sanitize, optimize and inspect icon SVGs.

use std::fmt::Write as _;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::SvgError;

/// One XML node. Comments, processing instructions and doctypes are dropped on parse.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Element(Element),
    /// Raw, already-escaped character data.
    Text(String),
}

/// An element with its attributes in source order. Attribute values are stored unescaped.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attrs.iter_mut().find(|(k, _)| k == name) {
            Some((_, v)) => *v = value,
            None => self.attrs.push((name.to_owned(), value)),
        }
    }

    pub fn remove_attr(&mut self, name: &str) {
        self.attrs.retain(|(k, _)| k != name);
    }

    /// Local name without any namespace prefix (`svg:path` → `path`).
    pub fn local(&self) -> &str {
        local_name(&self.name)
    }

    /// Visits this element and every descendant element, depth first.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Element)) {
        f(self);
        for child in &self.children {
            if let Node::Element(el) = child {
                el.walk(f);
            }
        }
    }
}

pub fn local_name(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}

/// Parses `src` into its root element. Fails on malformed XML or when there is no root.
pub fn parse(src: &str) -> Result<Element, SvgError> {
    let mut reader = Reader::from_str(src);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    loop {
        let event = reader.read_event().map_err(|e| SvgError::Malformed(e.to_string()))?;
        match event {
            Event::Start(start) => stack.push(element_from(&start)?),
            Event::Empty(start) => {
                let el = element_from(&start)?;
                push_child(&mut stack, &mut root, Node::Element(el))?;
            }
            Event::End(_) => {
                let el = stack.pop().ok_or_else(|| SvgError::Malformed("unbalanced end tag".into()))?;
                push_child(&mut stack, &mut root, Node::Element(el))?;
            }
            Event::Text(t) => {
                let raw = std::borrow::Cow::<str>::Borrowed(t.as_ref()).into_owned();
                push_text(&mut stack, raw);
            }
            Event::GeneralRef(r) => {
                // Only the five predefined entities and character references survive; anything
                // else (custom DTD entities) is refused.
                let name = std::borrow::Cow::<str>::Borrowed(r.as_ref()).into_owned();
                let ok = matches!(name.as_str(), "lt" | "gt" | "amp" | "apos" | "quot") || name.starts_with('#');
                if !ok {
                    return Err(SvgError::Unsafe(format!("entity &{name};")));
                }
                push_text(&mut stack, format!("&{name};"));
            }
            Event::CData(c) => {
                push_text(&mut stack, escape_text(c.as_ref()));
            }
            Event::DocType(d) => {
                if std::borrow::Cow::<str>::Borrowed(d.as_ref()).contains("<!ENTITY") {
                    return Err(SvgError::Unsafe("DTD entity declarations".into()));
                }
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(SvgError::Malformed("unclosed element".into()));
    }
    root.ok_or(SvgError::NotSvg)
}

/// Appends text to the open element, merging with text right before it.
fn push_text(stack: &mut [Element], text: String) {
    let Some(parent) = stack.last_mut() else { return };
    if let Some(Node::Text(prev)) = parent.children.last_mut() {
        prev.push_str(&text);
    } else {
        parent.children.push(Node::Text(text));
    }
}

fn push_child(stack: &mut [Element], root: &mut Option<Element>, node: Node) -> Result<(), SvgError> {
    match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        None => {
            let Node::Element(el) = node else { return Ok(()) };
            if root.is_some() {
                return Err(SvgError::Malformed("more than one root element".into()));
            }
            *root = Some(el);
        }
    }
    Ok(())
}

fn element_from(start: &BytesStart<'_>) -> Result<Element, SvgError> {
    let name = std::borrow::Cow::<str>::Borrowed(start.name().as_ref()).into_owned();
    let mut attrs = Vec::new();
    for attr in start.attributes() {
        let attr = attr.map_err(|e| SvgError::Malformed(e.to_string()))?;
        let key = std::borrow::Cow::<str>::Borrowed(attr.key.as_ref()).into_owned();
        let value = attr
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|e| SvgError::Malformed(e.to_string()))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(Element { name, attrs, children: Vec::new() })
}

/// Serializes `el` compactly, with no added whitespace.
pub fn write(el: &Element) -> String {
    let mut out = String::with_capacity(512);
    write_into(el, &mut out);
    out
}

fn write_into(el: &Element, out: &mut String) {
    out.push('<');
    out.push_str(&el.name);
    for (k, v) in &el.attrs {
        write!(out, " {k}=\"{}\"", escape_attr(v)).ok();
    }
    if el.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for child in &el.children {
        match child {
            Node::Element(c) => write_into(c, out),
            Node::Text(t) => out.push_str(t),
        }
    }
    out.push_str("</");
    out.push_str(&el.name);
    out.push('>');
}

pub fn escape_attr(v: &str) -> String {
    let mut s = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '"' => s.push_str("&quot;"),
            '\n' | '\r' | '\t' => s.push(' '),
            _ => s.push(c),
        }
    }
    s
}

pub fn escape_text(v: &str) -> String {
    v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
