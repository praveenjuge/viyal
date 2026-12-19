//! Viyal's icon library: a content-addressed folder of files plus a SQLite index.
//!
//! ```text
//! Library.viyal/
//!   index.sqlite
//!   originals/ab/abcdef….svg   byte-for-byte what was imported
//!   optimized/ab/abcdef….svg   sanitized + optimized, used for copy, drag and export
//!   thumbs/ab/abcdef….png      128 px thumbnails for the grid
//! ```
//!
//! [`Library`] is not `Sync`: the app keeps it on one background thread and sends it requests.

#![forbid(unsafe_code)]

pub mod fixtures;
mod filter;
mod fuzzy;
mod import;
mod organize;
mod query;
mod schema;
mod store;
pub mod synonyms;
mod undo;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row};

pub use filter::{Filter, Scope, SizeRange};
pub use import::{ImportItem, ImportReport, ImportTarget, Progress, SetIcon, Source, collect_paths};
pub use store::ThumbSide;
pub use undo::Change;
pub use viyal_svg::Style;

pub type IconId = i64;
pub type SetId = i64;
pub type GroupId = i64;
pub type TagId = i64;
pub type SmartId = i64;

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    Io(std::io::Error),
    Svg(viyal_svg::SvgError),
    Unsupported(String),
    NotFound,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Db(e) => write!(f, "library index: {e}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::Svg(e) => write!(f, "{e}"),
            Self::Unsupported(m) => write!(f, "{m}"),
            Self::NotFound => f.write_str("not found"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<viyal_svg::SvgError> for Error {
    fn from(e: viyal_svg::SvgError) -> Self {
        Self::Svg(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Svg,
    Png,
}

impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
        }
    }

    pub const fn ext(self) -> &'static str {
        self.as_str()
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "svg" => Some(Self::Svg),
            "png" => Some(Self::Png),
            _ => None,
        }
    }
}

/// One icon as the index stores it.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub id: IconId,
    pub hash: String,
    pub set_id: Option<SetId>,
    pub name: String,
    pub kind: Kind,
    pub width: f32,
    pub height: f32,
    pub view_box: Option<String>,
    pub style: Option<Style>,
    pub color_count: u32,
    pub bytes: u64,
    pub notes: String,
    pub created_at: i64,
    pub used_at: Option<i64>,
    pub deleted_at: Option<i64>,
}

pub(crate) const ICON_COLUMNS: &str =
    "id, hash, set_id, name, kind, width, height, view_box, style, color_count, bytes, notes, created_at, used_at, deleted_at";

impl Icon {
    pub(crate) fn from_row(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: r.get(0)?,
            hash: r.get(1)?,
            set_id: r.get(2)?,
            name: r.get(3)?,
            kind: Kind::parse(&r.get::<_, String>(4)?).unwrap_or(Kind::Svg),
            width: r.get::<_, f64>(5)? as f32,
            height: r.get::<_, f64>(6)? as f32,
            view_box: r.get(7)?,
            style: r.get::<_, Option<String>>(8)?.as_deref().and_then(Style::parse),
            color_count: r.get(9)?,
            bytes: r.get::<_, i64>(10)? as u64,
            notes: r.get(11)?,
            created_at: r.get(12)?,
            used_at: r.get(13)?,
            deleted_at: r.get(14)?,
        })
    }

    /// File name for drag-out and export: `arrow right` → `arrow-right.svg`.
    pub fn file_name(&self) -> String {
        let mut slug: String = self
            .name
            .chars()
            .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect();
        while slug.contains("--") {
            slug = slug.replace("--", "-");
        }
        let slug = slug.trim_matches('-');
        format!("{}.{}", if slug.is_empty() { "icon" } else { slug }, self.kind.ext())
    }
}

/// What a grid tile needs: enough to draw the thumbnail and label without another query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub id: IconId,
    pub name: String,
    pub hash: String,
    pub kind: Kind,
    /// One colour (or `currentColor`) only, so the grid can tint it to the theme.
    pub mono: bool,
}

/// The thumbnail for content `hash` in the library at `root`, without a query.
pub fn thumb_path_for(root: &Path, hash: &str) -> PathBuf {
    store::thumb_path(root, hash)
}

/// The file used for drag, copy and export, without a query: the optimized SVG, or the PNG.
pub fn export_path_for(root: &Path, hash: &str, kind: Kind) -> PathBuf {
    match kind {
        Kind::Svg => store::optimized_path(root, hash),
        Kind::Png => store::original_path(root, hash, kind),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IconSet {
    pub id: SetId,
    pub name: String,
    pub source: String,
    pub iconify_prefix: Option<String>,
    pub version: Option<String>,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: GroupId,
    pub parent_id: Option<GroupId>,
    pub name: String,
    pub sort: i64,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub id: TagId,
    pub name: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SmartCollection {
    pub id: SmartId,
    pub name: String,
    pub filter: Filter,
}

/// Counts for the sidebar's fixed rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub all: u32,
    pub recent: u32,
    pub trash: u32,
}

pub struct Library {
    root: PathBuf,
    conn: Connection,
    vocab: RefCell<Option<fuzzy::Vocab>>,
}

/// `~/Library/Application Support/Viyal/Library.viyal`.
pub fn default_root() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
    home.join("Library/Application Support/Viyal/Library.viyal")
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl Library {
    /// Opens or creates the library folder at `root`.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        for dir in ["originals", "optimized", "thumbs"] {
            std::fs::create_dir_all(root.join(dir))?;
        }
        let conn = Connection::open(root.join("index.sqlite"))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -32000;",
        )?;
        schema::migrate(&conn)?;
        Ok(Self { root, conn, vocab: RefCell::new(None) })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn invalidate_vocab(&self) {
        self.vocab.borrow_mut().take();
    }

    pub fn icon(&self, id: IconId) -> Result<Icon> {
        let sql = format!("SELECT {ICON_COLUMNS} FROM icons WHERE id = ?1");
        self.conn.query_row(&sql, [id], Icon::from_row).optional()?.ok_or(Error::NotFound)
    }

    /// Loads several icons at once, in the order of `ids` (missing ids are skipped).
    pub fn icons(&self, ids: &[IconId]) -> Result<Vec<Icon>> {
        let mut stmt = self.conn.prepare_cached(&format!("SELECT {ICON_COLUMNS} FROM icons WHERE id = ?1"))?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(icon) = stmt.query_row([id], Icon::from_row).optional()? {
                out.push(icon);
            }
        }
        Ok(out)
    }

    pub fn icon_tags(&self, id: IconId) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT t.name FROM icon_tags it JOIN tags t ON t.id = it.tag_id WHERE it.icon_id = ?1 ORDER BY t.name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn icon_groups(&self, id: IconId) -> Result<Vec<GroupId>> {
        let mut stmt = self.conn.prepare_cached("SELECT group_id FROM group_icons WHERE icon_id = ?1")?;
        let rows = stmt.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn original_path(&self, icon: &Icon) -> PathBuf {
        store::original_path(&self.root, &icon.hash, icon.kind)
    }

    /// The file used for drag, copy and export: the optimized SVG, or the PNG itself.
    pub fn export_path(&self, icon: &Icon) -> PathBuf {
        match icon.kind {
            Kind::Svg => store::optimized_path(&self.root, &icon.hash),
            Kind::Png => self.original_path(icon),
        }
    }

    pub fn thumb_path(&self, icon: &Icon) -> PathBuf {
        store::thumb_path(&self.root, &icon.hash)
    }

    /// The optimized SVG text (`None` for PNG icons).
    pub fn svg_text(&self, icon: &Icon) -> Result<Option<String>> {
        if icon.kind != Kind::Svg {
            return Ok(None);
        }
        Ok(Some(std::fs::read_to_string(self.export_path(icon))?))
    }

    /// The original SVG text, as imported.
    pub fn original_svg_text(&self, icon: &Icon) -> Result<Option<String>> {
        if icon.kind != Kind::Svg {
            return Ok(None);
        }
        Ok(Some(std::fs::read_to_string(self.original_path(icon))?))
    }

    /// Marks icons as used now, for the Recent list.
    pub fn touch(&self, ids: &[IconId]) -> Result<()> {
        let now = now_ms();
        let mut stmt = self.conn.prepare_cached("UPDATE icons SET used_at = ?1 WHERE id = ?2")?;
        for id in ids {
            stmt.execute(rusqlite::params![now, id])?;
        }
        Ok(())
    }

    pub fn totals(&self) -> Result<Totals> {
        let (all, recent, trash): (u32, u32, u32) = self.conn.query_row(
            "SELECT
                COUNT(*) FILTER (WHERE deleted_at IS NULL),
                COUNT(*) FILTER (WHERE deleted_at IS NULL AND used_at IS NOT NULL),
                COUNT(*) FILTER (WHERE deleted_at IS NOT NULL)
             FROM icons",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        Ok(Totals { all, recent: recent.min(query::RECENT_LIMIT as u32), trash })
    }
}

#[cfg(test)]
mod tests;
