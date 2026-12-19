//! Turning a scope and filter into an ordered list of icon ids.

use rusqlite::types::Value;
use rusqlite::{OptionalExtension, params_from_iter};

use crate::filter::{Filter, Scope};
use crate::fuzzy::Vocab;
use crate::{IconId, Kind, Library, Result, Tile, synonyms};

/// The Recent list keeps this many icons.
pub const RECENT_LIMIT: usize = 200;

impl Library {
    /// Icon ids for `scope` narrowed by `filter`, best matches first when searching, otherwise
    /// by name.
    pub fn query(&self, scope: Scope, filter: &Filter) -> Result<Vec<IconId>> {
        self.query_rows(scope, filter, "i.id", |r| r.get(0))
    }

    /// Like [`Self::query`], with what a grid tile shows.
    pub fn query_tiles(&self, scope: Scope, filter: &Filter) -> Result<Vec<Tile>> {
        self.query_rows(scope, filter, "i.id, i.name, i.hash, i.kind, i.color_count", |r| {
            let kind = Kind::parse(&r.get::<_, String>(3)?).unwrap_or(Kind::Svg);
            let colors: u32 = r.get(4)?;
            Ok(Tile { id: r.get(0)?, name: r.get(1)?, hash: r.get(2)?, kind, mono: kind == Kind::Svg && colors <= 1 })
        })
    }

    fn query_rows<T>(&self, scope: Scope, filter: &Filter, select: &str, map: fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        let merged;
        let filter = if let Scope::Smart(id) = scope {
            merged = self.smart_collection(id)?.filter.merged(filter);
            &merged
        } else {
            filter
        };
        let mut sql = String::with_capacity(512);
        let mut args: Vec<Value> = Vec::new();
        let fts = self.match_expr(&filter.text)?;
        if matches!(scope, Scope::Group(_)) {
            sql.push_str("WITH RECURSIVE sub(id) AS (SELECT ? UNION SELECT g.id FROM groups g JOIN sub ON g.parent_id = sub.id) ");
            if let Scope::Group(g) = scope {
                args.push(Value::Integer(g));
            }
        }
        sql.push_str("SELECT ");
        sql.push_str(select);
        sql.push_str(" FROM icons i ");
        if let Some(expr) = &fts {
            match expr {
                Some(expr) => {
                    sql.push_str("JOIN (SELECT rowid, bm25(icons_fts, 10.0, 4.0, 1.0) AS rank FROM icons_fts WHERE icons_fts MATCH ?) f ON f.rowid = i.id ");
                    args.push(Value::Text(expr.clone()));
                }
                // Text that can match nothing (only punctuation, say) shows nothing.
                None => return Ok(Vec::new()),
            }
        }
        sql.push_str(if scope == Scope::Trash { "WHERE i.deleted_at IS NOT NULL " } else { "WHERE i.deleted_at IS NULL " });
        match scope {
            Scope::All | Scope::Trash | Scope::Smart(_) => {}
            Scope::Recent => sql.push_str("AND i.used_at IS NOT NULL "),
            Scope::Set(id) => {
                sql.push_str("AND i.set_id = ? ");
                args.push(Value::Integer(id));
            }
            Scope::Group(_) => sql.push_str("AND i.id IN (SELECT icon_id FROM group_icons WHERE group_id IN (SELECT id FROM sub)) "),
            Scope::Tag(id) => {
                sql.push_str("AND i.id IN (SELECT icon_id FROM icon_tags WHERE tag_id = ?) ");
                args.push(Value::Integer(id));
            }
        }
        push_in(&mut sql, &mut args, "i.set_id", filter.sets.iter().map(|&s| Value::Integer(s)));
        push_in(&mut sql, &mut args, "i.kind", filter.kinds.iter().map(|k| Value::Text(k.as_str().into())));
        push_in(&mut sql, &mut args, "i.style", filter.styles.iter().map(|s| Value::Text(s.as_str().into())));
        for tag in &filter.tags {
            sql.push_str("AND i.id IN (SELECT icon_id FROM icon_tags WHERE tag_id = ?) ");
            args.push(Value::Integer(*tag));
        }
        if let Some((lo, hi)) = filter.size.bounds() {
            sql.push_str("AND MAX(i.width, i.height) BETWEEN ? AND ? ");
            args.push(Value::Real(lo));
            args.push(Value::Real(hi));
        }
        match (scope, fts.is_some()) {
            (Scope::Recent, _) => {
                sql.push_str("ORDER BY i.used_at DESC LIMIT ");
                sql.push_str(&RECENT_LIMIT.to_string());
            }
            (Scope::Trash, false) => sql.push_str("ORDER BY i.deleted_at DESC, i.id"),
            (_, true) => sql.push_str("ORDER BY f.rank, i.name COLLATE NOCASE, i.id"),
            (_, false) => sql.push_str("ORDER BY i.name COLLATE NOCASE, i.id"),
        }
        let mut stmt = self.conn().prepare_cached(&sql)?;
        let rows = stmt.query_map(params_from_iter(args.iter()), map)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The FTS5 query for search text: every word must match a name, tag or synonym by prefix;
    /// a word that matches nothing also tries close spellings from the library.
    /// `None` when there's no text, `Some(None)` when the text has no searchable words.
    fn match_expr(&self, text: &str) -> Result<Option<Option<String>>> {
        if text.trim().is_empty() {
            return Ok(None);
        }
        let words: Vec<String> = synonyms::words(text).collect();
        if words.is_empty() {
            return Ok(Some(None));
        }
        let mut parts = Vec::with_capacity(words.len());
        for word in &words {
            let quoted = quote(word);
            let prefix = format!("{quoted}*");
            let mut alts = vec![prefix.clone()];
            if !self.fts_hits(&prefix)? {
                let mut vocab = self.vocab.borrow_mut();
                if vocab.is_none() {
                    *vocab = Some(Vocab::load(self.conn())?);
                }
                if let Some(v) = vocab.as_ref() {
                    alts.extend(v.near(word).iter().map(|w| quote(w)));
                }
            }
            parts.push(format!("({})", alts.join(" OR ")));
        }
        Ok(Some(Some(parts.join(" AND "))))
    }

    fn fts_hits(&self, expr: &str) -> Result<bool> {
        let mut stmt = self.conn().prepare_cached("SELECT 1 FROM icons_fts WHERE icons_fts MATCH ?1 LIMIT 1")?;
        Ok(stmt.query_row([expr], |_| Ok(())).optional()?.is_some())
    }
}

fn quote(word: &str) -> String {
    format!("\"{}\"", word.replace('"', "\"\""))
}

fn push_in(sql: &mut String, args: &mut Vec<Value>, column: &str, values: impl Iterator<Item = Value>) {
    let values: Vec<Value> = values.collect();
    if values.is_empty() {
        return;
    }
    sql.push_str("AND ");
    sql.push_str(column);
    sql.push_str(" IN (");
    for i in 0..values.len() {
        sql.push_str(if i == 0 { "?" } else { ",?" });
    }
    sql.push_str(") ");
    args.extend(values);
}
