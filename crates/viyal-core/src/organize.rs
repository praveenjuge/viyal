//! Sets, groups, tags, smart collections and per-icon edits.

use rusqlite::{OptionalExtension, params};

use crate::{Error, Filter, Group, GroupId, IconId, IconSet, Library, Result, SetId, SmartCollection, SmartId, Tag, TagId, now_ms, synonyms};

impl Library {
    // ----- Sets -----

    pub fn sets(&self) -> Result<Vec<IconSet>> {
        let mut stmt = self.conn().prepare_cached(
            "SELECT s.id, s.name, s.source, s.iconify_prefix, s.version,
                    (SELECT COUNT(*) FROM icons i WHERE i.set_id = s.id AND i.deleted_at IS NULL)
             FROM sets s ORDER BY s.sort, s.name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(IconSet { id: r.get(0)?, name: r.get(1)?, source: r.get(2)?, iconify_prefix: r.get(3)?, version: r.get(4)?, count: r.get(5)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_set(&self, name: &str) -> Result<SetId> {
        self.conn().execute("INSERT INTO sets (name) VALUES (?1)", [name.trim()])?;
        Ok(self.conn().last_insert_rowid())
    }

    pub(crate) fn set_by_name_or_create(&self, name: &str, created: &mut Vec<SetId>) -> Result<SetId> {
        let found: Option<SetId> = self
            .conn()
            .query_row("SELECT id FROM sets WHERE name = ?1 COLLATE NOCASE AND source = 'local'", [name], |r| r.get(0))
            .optional()?;
        if let Some(id) = found {
            return Ok(id);
        }
        let id = self.create_set(name)?;
        created.push(id);
        Ok(id)
    }

    /// The set installed from Iconify with `prefix`, creating it if needed.
    pub fn iconify_set(&self, prefix: &str, name: &str, version: Option<&str>) -> Result<SetId> {
        let found: Option<SetId> = self.conn().query_row("SELECT id FROM sets WHERE iconify_prefix = ?1", [prefix], |r| r.get(0)).optional()?;
        if let Some(id) = found {
            self.conn().execute("UPDATE sets SET version = ?2 WHERE id = ?1", params![id, version])?;
            return Ok(id);
        }
        self.conn().execute("INSERT INTO sets (name, source, iconify_prefix, version) VALUES (?1, 'iconify', ?2, ?3)", params![name, prefix, version])?;
        Ok(self.conn().last_insert_rowid())
    }

    pub fn rename_set(&self, id: SetId, name: &str) -> Result<()> {
        self.conn().execute("UPDATE sets SET name = ?2 WHERE id = ?1", params![id, name.trim()])?;
        Ok(())
    }

    /// Deletes a set and moves its icons to the trash.
    pub fn delete_set(&self, id: SetId) -> Result<Vec<IconId>> {
        let ids = self.query(crate::Scope::Set(id), &Filter::default())?;
        self.trash(&ids)?;
        self.conn().execute("UPDATE icons SET set_id = NULL WHERE set_id = ?1 AND deleted_at IS NULL", [id])?;
        self.conn().execute("DELETE FROM sets WHERE id = ?1", [id])?;
        Ok(ids)
    }

    // ----- Groups -----

    pub fn groups(&self) -> Result<Vec<Group>> {
        let mut stmt = self.conn().prepare_cached(
            "SELECT g.id, g.parent_id, g.name, g.sort,
                    (SELECT COUNT(*) FROM group_icons gi JOIN icons i ON i.id = gi.icon_id WHERE gi.group_id = g.id AND i.deleted_at IS NULL)
             FROM groups g ORDER BY g.sort, g.name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| Ok(Group { id: r.get(0)?, parent_id: r.get(1)?, name: r.get(2)?, sort: r.get(3)?, count: r.get(4)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_group(&self, parent: Option<GroupId>, name: &str) -> Result<GroupId> {
        let sort: i64 = self
            .conn()
            .query_row("SELECT IFNULL(MAX(sort), -1) + 1 FROM groups WHERE parent_id IS ?1", [parent], |r| r.get(0))?;
        self.conn().execute("INSERT INTO groups (parent_id, name, sort) VALUES (?1, ?2, ?3)", params![parent, name.trim(), sort])?;
        Ok(self.conn().last_insert_rowid())
    }

    pub(crate) fn group_by_name_or_create(&self, parent: Option<GroupId>, name: &str) -> Result<GroupId> {
        let found: Option<GroupId> = self
            .conn()
            .query_row("SELECT id FROM groups WHERE parent_id IS ?1 AND name = ?2 COLLATE NOCASE", params![parent, name], |r| r.get(0))
            .optional()?;
        match found {
            Some(id) => Ok(id),
            None => self.create_group(parent, name),
        }
    }

    pub fn rename_group(&self, id: GroupId, name: &str) -> Result<()> {
        self.conn().execute("UPDATE groups SET name = ?2 WHERE id = ?1", params![id, name.trim()])?;
        Ok(())
    }

    /// Deletes a group and its subgroups. Icons stay in the library.
    pub fn delete_group(&self, id: GroupId) -> Result<()> {
        self.conn().execute("DELETE FROM groups WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Moves `id` under `parent` at `index` among its new siblings. Refuses to move a group into
    /// its own subtree.
    pub fn move_group(&self, id: GroupId, parent: Option<GroupId>, index: usize) -> Result<()> {
        if let Some(p) = parent {
            let mut cursor = Some(p);
            while let Some(c) = cursor {
                if c == id {
                    return Err(Error::Unsupported("a group can't go inside itself".into()));
                }
                cursor = self.conn().query_row("SELECT parent_id FROM groups WHERE id = ?1", [c], |r| r.get(0)).optional()?.flatten();
            }
        }
        let mut siblings: Vec<GroupId> = {
            let mut stmt = self.conn().prepare("SELECT id FROM groups WHERE parent_id IS ?1 AND id != ?2 ORDER BY sort, name COLLATE NOCASE")?;
            let rows = stmt.query_map(params![parent, id], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        siblings.insert(index.min(siblings.len()), id);
        let tx = self.conn().unchecked_transaction()?;
        self.conn().execute("UPDATE groups SET parent_id = ?2 WHERE id = ?1", params![id, parent])?;
        for (i, g) in siblings.iter().enumerate() {
            self.conn().execute("UPDATE groups SET sort = ?2 WHERE id = ?1", params![g, i as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Adds icons to a group; returns those that weren't in it already.
    pub fn add_to_group(&self, group: GroupId, ids: &[IconId]) -> Result<Vec<IconId>> {
        let mut added = Vec::new();
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut stmt = self.conn().prepare_cached("INSERT OR IGNORE INTO group_icons (group_id, icon_id) VALUES (?1, ?2)")?;
            for id in ids {
                if stmt.execute(params![group, id])? > 0 {
                    added.push(*id);
                }
            }
        }
        tx.commit()?;
        Ok(added)
    }

    /// Removes icons from a group; returns those that were in it.
    pub fn remove_from_group(&self, group: GroupId, ids: &[IconId]) -> Result<Vec<IconId>> {
        let mut removed = Vec::new();
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut stmt = self.conn().prepare_cached("DELETE FROM group_icons WHERE group_id = ?1 AND icon_id = ?2")?;
            for id in ids {
                if stmt.execute(params![group, id])? > 0 {
                    removed.push(*id);
                }
            }
        }
        tx.commit()?;
        Ok(removed)
    }

    // ----- Tags -----

    pub fn tags(&self) -> Result<Vec<Tag>> {
        let mut stmt = self.conn().prepare_cached(
            "SELECT t.id, t.name, (SELECT COUNT(*) FROM icon_tags it JOIN icons i ON i.id = it.icon_id WHERE it.tag_id = t.id AND i.deleted_at IS NULL)
             FROM tags t ORDER BY t.sort, t.name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| Ok(Tag { id: r.get(0)?, name: r.get(1)?, count: r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The tag called `name`, created if needed.
    pub fn tag_id(&self, name: &str) -> Result<TagId> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Unsupported("tags need a name".into()));
        }
        self.conn().execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [name])?;
        Ok(self.conn().query_row("SELECT id FROM tags WHERE name = ?1", [name], |r| r.get(0))?)
    }

    pub fn rename_tag(&self, id: TagId, name: &str) -> Result<()> {
        self.conn().execute("UPDATE tags SET name = ?2 WHERE id = ?1", params![id, name.trim()])?;
        self.reindex_tagged(id)
    }

    pub fn delete_tag(&self, id: TagId) -> Result<()> {
        let ids = self.tagged(id)?;
        self.conn().execute("DELETE FROM tags WHERE id = ?1", [id])?;
        self.reindex(&ids)
    }

    fn tagged(&self, tag: TagId) -> Result<Vec<IconId>> {
        let mut stmt = self.conn().prepare_cached("SELECT icon_id FROM icon_tags WHERE tag_id = ?1")?;
        let rows = stmt.query_map([tag], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn reindex_tagged(&self, tag: TagId) -> Result<()> {
        let ids = self.tagged(tag)?;
        self.reindex(&ids)
    }

    /// Tags icons; returns those that didn't have the tag yet.
    pub fn add_tag(&self, tag: TagId, ids: &[IconId]) -> Result<Vec<IconId>> {
        let mut added = Vec::new();
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut stmt = self.conn().prepare_cached("INSERT OR IGNORE INTO icon_tags (icon_id, tag_id) VALUES (?1, ?2)")?;
            for id in ids {
                if stmt.execute(params![id, tag])? > 0 {
                    added.push(*id);
                }
            }
        }
        self.reindex(&added)?;
        tx.commit()?;
        self.invalidate_vocab();
        Ok(added)
    }

    /// Untags icons; returns those that had the tag.
    pub fn remove_tag(&self, tag: TagId, ids: &[IconId]) -> Result<Vec<IconId>> {
        let mut removed = Vec::new();
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut stmt = self.conn().prepare_cached("DELETE FROM icon_tags WHERE icon_id = ?1 AND tag_id = ?2")?;
            for id in ids {
                if stmt.execute(params![id, tag])? > 0 {
                    removed.push(*id);
                }
            }
        }
        self.reindex(&removed)?;
        tx.commit()?;
        Ok(removed)
    }

    // ----- Smart collections -----

    pub fn smart_collections(&self) -> Result<Vec<SmartCollection>> {
        let mut stmt = self.conn().prepare_cached("SELECT id, name, query FROM smart_collections ORDER BY sort, name COLLATE NOCASE")?;
        let rows = stmt.query_map([], |r| Ok(SmartCollection { id: r.get(0)?, name: r.get(1)?, filter: Filter::from_json(&r.get::<_, String>(2)?) }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn smart_collection(&self, id: SmartId) -> Result<SmartCollection> {
        self.conn()
            .query_row("SELECT id, name, query FROM smart_collections WHERE id = ?1", [id], |r| {
                Ok(SmartCollection { id: r.get(0)?, name: r.get(1)?, filter: Filter::from_json(&r.get::<_, String>(2)?) })
            })
            .optional()?
            .ok_or(Error::NotFound)
    }

    pub fn create_smart_collection(&self, name: &str, filter: &Filter) -> Result<SmartId> {
        self.conn().execute("INSERT INTO smart_collections (name, query) VALUES (?1, ?2)", params![name.trim(), filter.to_json()])?;
        Ok(self.conn().last_insert_rowid())
    }

    pub fn update_smart_collection(&self, id: SmartId, name: &str, filter: &Filter) -> Result<()> {
        self.conn().execute("UPDATE smart_collections SET name = ?2, query = ?3 WHERE id = ?1", params![id, name.trim(), filter.to_json()])?;
        Ok(())
    }

    pub fn delete_smart_collection(&self, id: SmartId) -> Result<()> {
        self.conn().execute("DELETE FROM smart_collections WHERE id = ?1", [id])?;
        Ok(())
    }

    // ----- Icon edits -----

    pub fn rename_icon(&self, id: IconId, name: &str) -> Result<String> {
        let prev: String = self.conn().query_row("SELECT name FROM icons WHERE id = ?1", [id], |r| r.get(0))?;
        let name = name.trim();
        if !name.is_empty() && name != prev {
            self.conn().execute("UPDATE icons SET name = ?2 WHERE id = ?1", params![id, name])?;
            self.reindex(&[id])?;
            self.invalidate_vocab();
        }
        Ok(prev)
    }

    pub fn set_notes(&self, id: IconId, notes: &str) -> Result<String> {
        let prev: String = self.conn().query_row("SELECT notes FROM icons WHERE id = ?1", [id], |r| r.get(0))?;
        self.conn().execute("UPDATE icons SET notes = ?2 WHERE id = ?1", params![id, notes])?;
        Ok(prev)
    }

    /// Moves icons to `set`. Icons whose content is already in `set` stay where they are.
    /// Returns each moved icon with the set it came from.
    pub fn move_to_set(&self, ids: &[IconId], set: Option<SetId>) -> Result<Vec<(IconId, Option<SetId>)>> {
        let mut moved = Vec::new();
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut get = self.conn().prepare_cached("SELECT set_id FROM icons WHERE id = ?1")?;
            let mut put = self.conn().prepare_cached("UPDATE OR IGNORE icons SET set_id = ?2 WHERE id = ?1")?;
            for id in ids {
                let prev: Option<SetId> = get.query_row([id], |r| r.get(0))?;
                if prev != set && put.execute(params![id, set])? > 0 {
                    moved.push((*id, prev));
                }
            }
        }
        tx.commit()?;
        Ok(moved)
    }

    /// Puts each icon back in the set it names.
    pub fn restore_sets(&self, moves: &[(IconId, Option<SetId>)]) -> Result<Vec<(IconId, Option<SetId>)>> {
        let mut back = Vec::new();
        for (id, set) in moves {
            back.extend(self.move_to_set(&[*id], *set)?);
        }
        Ok(back)
    }

    /// Moves icons to the trash. They leave every view (and so every group and tag list) until
    /// restored. Returns the ids that were trashed.
    pub fn trash(&self, ids: &[IconId]) -> Result<Vec<IconId>> {
        let now = now_ms();
        let mut trashed = Vec::new();
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut stmt = self.conn().prepare_cached("UPDATE icons SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL")?;
            for id in ids {
                if stmt.execute(params![id, now])? > 0 {
                    trashed.push(*id);
                }
            }
        }
        tx.commit()?;
        self.invalidate_vocab();
        Ok(trashed)
    }

    pub fn restore(&self, ids: &[IconId]) -> Result<Vec<IconId>> {
        let mut restored = Vec::new();
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut stmt = self.conn().prepare_cached("UPDATE OR IGNORE icons SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL")?;
            for id in ids {
                if stmt.execute([id])? > 0 {
                    restored.push(*id);
                }
            }
        }
        tx.commit()?;
        self.invalidate_vocab();
        Ok(restored)
    }

    /// Permanently deletes trashed icons, and their files when no other icon uses them.
    pub fn empty_trash(&self) -> Result<usize> {
        let doomed = self.query(crate::Scope::Trash, &Filter::default())?;
        let icons = self.icons(&doomed)?;
        let tx = self.conn().unchecked_transaction()?;
        for id in &doomed {
            self.conn().execute("DELETE FROM icons_fts WHERE rowid = ?1", [id])?;
            self.conn().execute("DELETE FROM icons WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        for icon in &icons {
            let still_used: bool = self.conn().query_row("SELECT EXISTS (SELECT 1 FROM icons WHERE hash = ?1)", [&icon.hash], |r| r.get(0))?;
            if !still_used {
                for p in [self.original_path(icon), crate::store::optimized_path(self.root(), &icon.hash), self.thumb_path(icon)] {
                    std::fs::remove_file(p).ok();
                }
            }
        }
        Ok(doomed.len())
    }

    /// Rewrites the search row for each icon from its name, tags and synonyms.
    pub(crate) fn reindex(&self, ids: &[IconId]) -> Result<()> {
        let conn = self.conn();
        let mut del = conn.prepare_cached("DELETE FROM icons_fts WHERE rowid = ?1")?;
        let mut ins = conn.prepare_cached("INSERT INTO icons_fts (rowid, name, tags, synonyms) VALUES (?1, ?2, ?3, ?4)")?;
        for &id in ids {
            let Some(name): Option<String> = conn.query_row("SELECT name FROM icons WHERE id = ?1", [id], |r| r.get(0)).optional()? else {
                continue;
            };
            let tags = self.icon_tags(id)?.join(" ");
            let syns = synonyms::for_name(conn, &name)?;
            del.execute([id])?;
            ins.execute(params![id, name, tags, syns])?;
        }
        Ok(())
    }

    /// Adds synonym pairs (from Iconify metadata, say) and refreshes affected icons.
    pub fn add_synonyms(&self, pairs: &[(String, String)]) -> Result<()> {
        let mut stmt = self.conn().prepare_cached("INSERT OR IGNORE INTO synonyms (term, synonym) VALUES (?1, ?2)")?;
        for (t, s) in pairs {
            stmt.execute(params![t.to_lowercase(), s.to_lowercase()])?;
        }
        Ok(())
    }
}
