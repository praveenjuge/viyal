//! The SQLite index. Bump [`VERSION`] and add a step to [`migrate`] for every schema change.

use rusqlite::Connection;

pub const VERSION: i64 = 1;

const V1: &str = r#"
CREATE TABLE sets (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'local',
    iconify_prefix TEXT,
    version TEXT,
    sort INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX sets_iconify ON sets(iconify_prefix) WHERE iconify_prefix IS NOT NULL;

CREATE TABLE icons (
    id INTEGER PRIMARY KEY,
    hash TEXT NOT NULL,
    set_id INTEGER REFERENCES sets(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('svg', 'png')),
    width REAL NOT NULL,
    height REAL NOT NULL,
    view_box TEXT,
    style TEXT,
    color_count INTEGER NOT NULL DEFAULT 0,
    bytes INTEGER NOT NULL,
    notes TEXT NOT NULL DEFAULT '',
    source_key TEXT,
    created_at INTEGER NOT NULL,
    used_at INTEGER,
    deleted_at INTEGER
);
CREATE UNIQUE INDEX icons_set_hash ON icons(IFNULL(set_id, 0), hash);
CREATE INDEX icons_hash ON icons(hash);
CREATE INDEX icons_set ON icons(set_id);
CREATE INDEX icons_used ON icons(used_at) WHERE used_at IS NOT NULL;
CREATE INDEX icons_name ON icons(name COLLATE NOCASE);
CREATE INDEX icons_source_key ON icons(set_id, source_key) WHERE source_key IS NOT NULL;

CREATE TABLE groups (
    id INTEGER PRIMARY KEY,
    parent_id INTEGER REFERENCES groups(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    sort INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE group_icons (
    group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    icon_id INTEGER NOT NULL REFERENCES icons(id) ON DELETE CASCADE,
    PRIMARY KEY (group_id, icon_id)
) WITHOUT ROWID;
CREATE INDEX group_icons_icon ON group_icons(icon_id);

CREATE TABLE tags (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    sort INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE icon_tags (
    icon_id INTEGER NOT NULL REFERENCES icons(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (icon_id, tag_id)
) WITHOUT ROWID;
CREATE INDEX icon_tags_tag ON icon_tags(tag_id);

CREATE TABLE smart_collections (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    query TEXT NOT NULL,
    sort INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE synonyms (
    term TEXT NOT NULL COLLATE NOCASE,
    synonym TEXT NOT NULL COLLATE NOCASE,
    PRIMARY KEY (term, synonym)
) WITHOUT ROWID;

CREATE VIRTUAL TABLE icons_fts USING fts5(
    name, tags, synonyms,
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);
"#;

pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current < 1 {
        conn.execute_batch(V1)?;
        crate::synonyms::seed(conn)?;
    }
    conn.pragma_update(None, "user_version", VERSION)?;
    Ok(())
}
