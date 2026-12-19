//! A client for the public Iconify API (`api.iconify.design`): the list of icon sets, a set's
//! icon names, and icon SVGs in batches, with a local cache so reinstalling doesn't refetch.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const DEFAULT_BASE: &str = "https://api.iconify.design";

/// Icon names fetched per request, keeping URLs well under server limits.
const BATCH: usize = 120;

#[derive(Debug)]
pub enum Error {
    Http(String),
    Json(String),
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(m) => write!(f, "couldn't reach Iconify: {m}"),
            Self::Json(m) => write!(f, "unexpected reply from Iconify: {m}"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Author {
    pub name: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct License {
    pub title: String,
    pub spdx: Option<String>,
    pub url: Option<String>,
}

/// One entry of `/collections`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Collection {
    #[serde(skip)]
    pub prefix: String,
    pub name: String,
    pub total: u32,
    pub author: Author,
    pub license: License,
    pub samples: Vec<String>,
    pub height: Option<serde_json::Value>,
    pub category: Option<String>,
    pub palette: bool,
    pub hidden: bool,
}

/// `/collection?prefix=…`: every visible icon name and the categories they're in.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct CollectionIcons {
    pub prefix: String,
    pub total: u32,
    pub title: String,
    pub uncategorized: Vec<String>,
    pub categories: BTreeMap<String, Vec<String>>,
    pub hidden: Vec<String>,
}

impl CollectionIcons {
    /// Every icon name once, sorted.
    pub fn names(&self) -> Vec<String> {
        let mut all: Vec<String> = self.uncategorized.iter().chain(self.categories.values().flatten()).cloned().collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Category names per icon.
    pub fn categories_of(&self) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (cat, names) in &self.categories {
            for n in names {
                out.entry(n.clone()).or_default().push(cat.clone());
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct IconBody {
    body: String,
    left: Option<f32>,
    top: Option<f32>,
    width: Option<f32>,
    height: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct IconSetJson {
    prefix: String,
    #[serde(rename = "lastModified")]
    last_modified: Option<u64>,
    left: Option<f32>,
    top: Option<f32>,
    width: Option<f32>,
    height: Option<f32>,
    icons: BTreeMap<String, IconBody>,
    #[serde(rename = "not_found")]
    not_found: Vec<String>,
}

/// A downloaded icon, ready for the import pipeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub name: String,
    pub svg: String,
}

/// What [`Client::fetch_set`] returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetDownload {
    pub prefix: String,
    /// Iconify's `lastModified` stamp, used as the set's version.
    pub version: Option<String>,
    pub icons: Vec<Icon>,
    /// Category names per icon name.
    pub categories: BTreeMap<String, Vec<String>>,
}

pub struct Client {
    base: String,
    agent: ureq::Agent,
    cache: Option<PathBuf>,
}

impl Client {
    /// A client for `base` (normally [`DEFAULT_BASE`]) caching into `cache` when given.
    pub fn new(base: impl Into<String>, cache: Option<PathBuf>) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent("Viyal (https://github.com/praveenjuge/viyal)")
            .build()
            .new_agent();
        Self { base: base.into().trim_end_matches('/').to_owned(), agent, cache }
    }

    fn get(&self, path_and_query: &str) -> Result<String> {
        let url = format!("{}{path_and_query}", self.base);
        let mut resp = self.agent.get(&url).call().map_err(|e| Error::Http(e.to_string()))?;
        resp.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string().map_err(|e| Error::Http(e.to_string()))
    }

    /// Every visible icon set, sorted by name.
    pub fn collections(&self) -> Result<Vec<Collection>> {
        let text = self.get("/collections")?;
        if let Some(dir) = &self.cache {
            write_cache(dir, "collections.json", &text);
        }
        parse_collections(&text)
    }

    /// The last list fetched by [`Self::collections`], for offline browsing.
    pub fn cached_collections(&self) -> Option<Vec<Collection>> {
        let text = std::fs::read_to_string(self.cache.as_ref()?.join("collections.json")).ok()?;
        parse_collections(&text).ok()
    }

    pub fn collection(&self, prefix: &str) -> Result<CollectionIcons> {
        let text = self.get(&format!("/collection?prefix={}", encode(prefix)))?;
        serde_json::from_str(&text).map_err(|e| Error::Json(e.to_string()))
    }

    /// Downloads a whole set, `progress(done, total)` after each batch. A cached copy with the
    /// same `lastModified` is reused.
    pub fn fetch_set(&self, prefix: &str, progress: &mut dyn FnMut(usize, usize)) -> Result<SetDownload> {
        let list = self.collection(prefix)?;
        let names = list.names();
        let total = names.len();
        let mut merged = IconSetJson::default();
        let mut first = true;
        for (i, chunk) in names.chunks(BATCH).enumerate() {
            let text = self.get(&format!("/{}.json?icons={}", encode(prefix), chunk.iter().map(|n| encode(n)).collect::<Vec<_>>().join(",")))?;
            let part: IconSetJson = serde_json::from_str(&text).map_err(|e| Error::Json(e.to_string()))?;
            if first {
                first = false;
                if let (Some(dir), Some(stamp)) = (&self.cache, part.last_modified) {
                    if let Some(cached) = read_cached_set(dir, prefix, stamp) {
                        progress(total, total);
                        return Ok(download_from(prefix, &cached, list.categories_of()));
                    }
                }
                merged.prefix = part.prefix.clone();
                merged.last_modified = part.last_modified;
                merged.left = part.left;
                merged.top = part.top;
                merged.width = part.width;
                merged.height = part.height;
            }
            for (name, mut body) in part.icons {
                // Per-batch defaults can differ; bake them into each icon.
                body.left = body.left.or(part.left);
                body.top = body.top.or(part.top);
                body.width = body.width.or(part.width);
                body.height = body.height.or(part.height);
                merged.icons.insert(name, body);
            }
            progress(((i + 1) * BATCH).min(total), total);
        }
        if let (Some(dir), Some(stamp)) = (&self.cache, merged.last_modified) {
            if let Ok(text) = serde_json::to_string(&merged) {
                write_cache(dir, &format!("{prefix}@{stamp}.json"), &text);
            }
        }
        Ok(download_from(prefix, &merged, list.categories_of()))
    }
}

fn parse_collections(text: &str) -> Result<Vec<Collection>> {
    let map: BTreeMap<String, Collection> = serde_json::from_str(text).map_err(|e| Error::Json(e.to_string()))?;
    let mut out: Vec<Collection> = map
        .into_iter()
        .filter(|(_, c)| !c.hidden)
        .map(|(prefix, mut c)| {
            c.prefix = prefix;
            c
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

fn read_cached_set(dir: &Path, prefix: &str, stamp: u64) -> Option<IconSetJson> {
    let text = std::fs::read_to_string(dir.join(format!("{prefix}@{stamp}.json"))).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_cache(dir: &Path, name: &str, text: &str) {
    if std::fs::create_dir_all(dir).is_ok() {
        std::fs::write(dir.join(name), text).ok();
    }
}

fn download_from(prefix: &str, set: &IconSetJson, categories: BTreeMap<String, Vec<String>>) -> SetDownload {
    let icons = set
        .icons
        .iter()
        .map(|(name, body)| Icon {
            name: name.clone(),
            svg: icon_svg(body.body.as_str(), body.left.or(set.left).unwrap_or(0.0), body.top.or(set.top).unwrap_or(0.0), body.width.or(set.width).unwrap_or(16.0), body.height.or(set.height).unwrap_or(16.0)),
        })
        .collect();
    SetDownload { prefix: prefix.to_owned(), version: set.last_modified.map(|s| s.to_string()), icons, categories }
}

/// Wraps an Iconify icon body in a standalone `<svg>`.
pub fn icon_svg(body: &str, left: f32, top: f32, width: f32, height: f32) -> String {
    let mut s = String::with_capacity(body.len() + 128);
    write!(s, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"{left} {top} {width} {height}\">{body}</svg>").ok();
    s
}

/// Percent-encodes a path or query component.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            write!(out, "%{b:02X}").ok();
        }
    }
    out
}

#[cfg(test)]
mod tests;
