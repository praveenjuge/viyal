//! The import pipeline. Everything — dropped, pasted or downloaded — goes through
//! [`Library::import`], so drag-out and copy always use the same clean optimized file.

use std::path::{Path, PathBuf};

use rayon::prelude::*;
use rusqlite::{OptionalExtension, params};

use crate::store::{self, ThumbSide};
use crate::{GroupId, IconId, Kind, Library, Result, SetId, now_ms, synonyms};

/// Icons are written to the index in transactions of this many.
const BATCH: usize = 500;
/// Progress is reported at least this often.
const PROGRESS_EVERY: usize = 200;

/// Where imported icons land.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportTarget {
    pub set: Option<SetId>,
    pub group: Option<GroupId>,
}

/// One thing to import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportItem {
    pub name: String,
    pub source: Source,
    /// Set to create or reuse by name (a dropped folder), overriding the target's set.
    pub set_name: Option<String>,
    /// Nested group names below the target group (subfolders of a dropped folder).
    pub group_path: Vec<String>,
    /// Stable id inside its set (`prefix:name` for Iconify), so updates keep tags and groups.
    pub source_key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Path(PathBuf),
    Bytes(Vec<u8>),
}

impl ImportItem {
    pub fn bytes(name: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self { name: name.into(), source: Source::Bytes(bytes), set_name: None, group_path: Vec::new(), source_key: None }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportReport {
    /// Newly stored icons.
    pub added: usize,
    /// Icons already in their set, linked rather than copied.
    pub duplicates: usize,
    /// Icons whose content changed for the same `source_key` (an Iconify update).
    pub updated: usize,
    pub failed: Vec<(String, String)>,
    /// Every icon the import touched, new or existing, in input order.
    pub icon_ids: Vec<IconId>,
    pub sets_created: Vec<SetId>,
}

/// Expands dropped paths into import items. A folder becomes a set named after it and its
/// subfolders become nested groups; hidden files and anything not `.svg`/`.png` are skipped.
pub fn collect_paths(paths: &[PathBuf]) -> Vec<ImportItem> {
    let mut out = Vec::new();
    for path in paths {
        if path.is_dir() {
            let set = path.file_name().map(|n| n.to_string_lossy().into_owned());
            walk(path, set.as_deref(), &mut Vec::new(), &mut out);
        } else if is_icon_file(path) {
            out.push(file_item(path, None, Vec::new()));
        }
    }
    out
}

fn walk(dir: &Path, set: Option<&str>, groups: &mut Vec<String>, out: &mut Vec<ImportItem>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(ft) = entry.file_type() else { continue };
        let path = entry.path();
        if ft.is_dir() {
            groups.push(name);
            walk(&path, set, groups, out);
            groups.pop();
        } else if ft.is_file() && is_icon_file(&path) {
            out.push(file_item(&path, set.map(str::to_owned), groups.clone()));
        }
    }
}

fn is_icon_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("png"))
}

fn file_item(path: &Path, set_name: Option<String>, group_path: Vec<String>) -> ImportItem {
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    ImportItem { name: viyal_svg::name_from_filename(&file_name), source: Source::Path(path.to_path_buf()), set_name, group_path, source_key: None }
}

/// An item after the slow, parallel part of the pipeline.
struct Ready {
    name: String,
    hash: String,
    kind: Kind,
    width: f64,
    height: f64,
    view_box: Option<String>,
    style: Option<&'static str>,
    color_count: u32,
    bytes: u64,
    set: Option<SetId>,
    group: Option<GroupId>,
    source_key: Option<String>,
}

fn prepare(root: &Path, item: &ImportItem, set: Option<SetId>, group: Option<GroupId>) -> std::result::Result<Ready, String> {
    let raw = match &item.source {
        Source::Path(p) => {
            let len = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
            if len as usize > viyal_svg::MAX_ICON_BYTES {
                return Err(viyal_svg::SvgError::TooLarge(len as usize).to_string());
            }
            std::fs::read(p).map_err(|e| e.to_string())?
        }
        Source::Bytes(b) => b.clone(),
    };
    if raw.len() > viyal_svg::MAX_ICON_BYTES {
        return Err(viyal_svg::SvgError::TooLarge(raw.len()).to_string());
    }
    let hash = blake3::hash(&raw).to_hex().to_string();
    let base = Ready {
        name: item.name.clone(),
        hash: hash.clone(),
        kind: Kind::Svg,
        width: 0.0,
        height: 0.0,
        view_box: None,
        style: None,
        color_count: 0,
        bytes: raw.len() as u64,
        set,
        group,
        source_key: item.source_key.clone(),
    };
    if viyal_svg::looks_like_png(&raw) {
        let (w, h) = viyal_svg::png_size(&raw).ok_or("unreadable PNG")?;
        let thumb_path = store::thumb_path(root, &hash);
        if !thumb_path.exists() {
            let thumb = viyal_svg::thumbnail_png(&raw, false, ThumbSide::PX).map_err(|e| e.to_string())?;
            store::write_once(&thumb_path, &thumb).map_err(|e| e.to_string())?;
        }
        store::write_once(&store::original_path(root, &hash, Kind::Png), &raw).map_err(|e| e.to_string())?;
        return Ok(Ready { kind: Kind::Png, width: f64::from(w), height: f64::from(h), ..base });
    }
    if !viyal_svg::looks_like_svg(&raw) {
        return Err("not an SVG or PNG file".into());
    }
    let processed = viyal_svg::process(&raw).map_err(|e| e.to_string())?;
    let optimized_path = store::optimized_path(root, &hash);
    store::write_once(&optimized_path, processed.optimized.as_bytes()).map_err(|e| e.to_string())?;
    let thumb_path = store::thumb_path(root, &hash);
    if !thumb_path.exists() {
        let thumb = viyal_svg::thumbnail_png(processed.optimized.as_bytes(), true, ThumbSide::PX).map_err(|e| e.to_string())?;
        store::write_once(&thumb_path, &thumb).map_err(|e| e.to_string())?;
    }
    store::write_once(&store::original_path(root, &hash, Kind::Svg), &raw).map_err(|e| e.to_string())?;
    let f = &processed.facts;
    let [x, y, w, h] = f.view_box;
    Ok(Ready {
        width: f64::from(f.width),
        height: f64::from(f.height),
        view_box: Some(viyal_svg::round_numbers(&format!("{x} {y} {w} {h}"))),
        style: Some(f.style.as_str()),
        color_count: f.colors.len() as u32,
        ..base
    })
}

impl Library {
    /// Runs `items` through the pipeline into `target`, reporting progress as it goes.
    pub fn import(&self, items: &[ImportItem], target: &ImportTarget, progress: &mut dyn FnMut(Progress)) -> Result<ImportReport> {
        let mut report = ImportReport { icon_ids: Vec::with_capacity(items.len()), ..ImportReport::default() };
        let total = items.len();
        let mut done = 0usize;
        let mut last_reported = 0usize;
        progress(Progress { done, total });

        // Resolve sets and groups up front (cheap, serial).
        let mut placements = Vec::with_capacity(items.len());
        for item in items {
            let set = match &item.set_name {
                Some(name) => Some(self.set_by_name_or_create(name, &mut report.sets_created)?),
                None => target.set,
            };
            let mut group = target.group;
            for name in &item.group_path {
                group = Some(self.group_by_name_or_create(group, name)?);
            }
            placements.push((set, group));
        }

        let root = self.root().to_path_buf();
        for (chunk_index, chunk) in items.chunks(BATCH).enumerate() {
            let offset = chunk_index * BATCH;
            let prepared: Vec<std::result::Result<Ready, (usize, String)>> = chunk
                .par_iter()
                .enumerate()
                .map(|(i, item)| {
                    let (set, group) = placements[offset + i];
                    prepare(&root, item, set, group).map_err(|e| (offset + i, e))
                })
                .collect();
            let tx = self.conn().unchecked_transaction()?;
            for r in prepared {
                match r {
                    Ok(ready) => {
                        let (id, outcome) = self.insert_ready(&ready)?;
                        match outcome {
                            Outcome::Added => report.added += 1,
                            Outcome::Duplicate => report.duplicates += 1,
                            Outcome::Updated => report.updated += 1,
                        }
                        if let Some(g) = ready.group {
                            self.conn().execute("INSERT OR IGNORE INTO group_icons (group_id, icon_id) VALUES (?1, ?2)", params![g, id])?;
                        }
                        report.icon_ids.push(id);
                    }
                    Err((index, e)) => report.failed.push((items[index].name.clone(), e)),
                }
                done += 1;
                if done - last_reported >= PROGRESS_EVERY {
                    last_reported = done;
                    progress(Progress { done, total });
                }
            }
            tx.commit()?;
        }
        self.invalidate_vocab();
        progress(Progress { done: total, total });
        Ok(report)
    }

    fn insert_ready(&self, r: &Ready) -> Result<(IconId, Outcome)> {
        let conn = self.conn();
        // Same content already in this set: link, don't copy. Restore it if it was trashed.
        let existing: Option<IconId> = conn
            .query_row("SELECT id FROM icons WHERE IFNULL(set_id, 0) = IFNULL(?1, 0) AND hash = ?2", params![r.set, r.hash], |row| row.get(0))
            .optional()?;
        if let Some(id) = existing {
            conn.execute("UPDATE icons SET deleted_at = NULL WHERE id = ?1", [id])?;
            return Ok((id, Outcome::Duplicate));
        }
        // Same source key with new content: an upstream update. Keep the row (and with it tags
        // and groups), swap the file.
        if let (Some(key), Some(set)) = (&r.source_key, r.set) {
            let prior: Option<IconId> = conn
                .query_row("SELECT id FROM icons WHERE set_id = ?1 AND source_key = ?2", params![set, key], |row| row.get(0))
                .optional()?;
            if let Some(id) = prior {
                conn.execute(
                    "UPDATE icons SET hash = ?2, kind = ?3, width = ?4, height = ?5, view_box = ?6, style = ?7, color_count = ?8, bytes = ?9, deleted_at = NULL WHERE id = ?1",
                    params![id, r.hash, r.kind.as_str(), r.width, r.height, r.view_box, r.style, r.color_count, r.bytes as i64],
                )?;
                return Ok((id, Outcome::Updated));
            }
        }
        conn.execute(
            "INSERT INTO icons (hash, set_id, name, kind, width, height, view_box, style, color_count, bytes, source_key, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![r.hash, r.set, r.name, r.kind.as_str(), r.width, r.height, r.view_box, r.style, r.color_count, r.bytes as i64, r.source_key, now_ms()],
        )?;
        let id = conn.last_insert_rowid();
        let syns = synonyms::for_name(conn, &r.name)?;
        conn.execute("INSERT INTO icons_fts (rowid, name, tags, synonyms) VALUES (?1, ?2, '', ?3)", params![id, r.name, syns])?;
        Ok((id, Outcome::Added))
    }
}

enum Outcome {
    Added,
    Duplicate,
    Updated,
}

/// One icon of a downloaded set (an Iconify set, say).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetIcon {
    pub name: String,
    pub svg: String,
    /// Category names, which become search synonyms of the icon's first word.
    pub categories: Vec<String>,
}

impl Library {
    /// Installs or updates a downloaded set. Icons are keyed by `prefix:name`, so an update
    /// replaces changed icons in place and keeps their tags, groups and notes.
    pub fn install_set(
        &self,
        prefix: &str,
        name: &str,
        version: Option<&str>,
        icons: &[SetIcon],
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(SetId, ImportReport)> {
        let set = self.iconify_set(prefix, name, version)?;
        let items: Vec<ImportItem> = icons
            .iter()
            .map(|i| ImportItem {
                name: i.name.replace(['-', '_'], " "),
                source: Source::Bytes(i.svg.clone().into_bytes()),
                set_name: None,
                group_path: Vec::new(),
                source_key: Some(format!("{prefix}:{}", i.name)),
            })
            .collect();
        let report = self.import(&items, &ImportTarget { set: Some(set), group: None }, progress)?;
        let mut pairs = Vec::new();
        for i in icons {
            let Some(first) = crate::synonyms::words(&i.name).next() else { continue };
            for c in &i.categories {
                for w in crate::synonyms::words(c) {
                    if w != first {
                        pairs.push((first.clone(), w));
                    }
                }
            }
        }
        if !pairs.is_empty() {
            pairs.sort();
            pairs.dedup();
            self.add_synonyms(&pairs)?;
            self.reindex(&report.icon_ids)?;
        }
        Ok((set, report))
    }
}
