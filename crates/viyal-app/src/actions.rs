//! What handlers do: load what the window shows, change the library, undo, copy and import.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rune::{Mods, TextEdit, Tx};
use viyal_core::{Change, Filter, GroupId, IconId, ImportItem, ImportTarget, Kind, Library, Progress, Scope, SetIcon, SetId, Tile};

use crate::db::{self, Reply};
use crate::state::{Detail, IconifyPhase, Modal, Renaming, State};

fn reply(f: impl FnOnce(&mut State) + Send + 'static) -> Reply {
    Box::new(f)
}

fn failed(s: &mut State, what: &str, e: impl std::fmt::Display) {
    s.note(what.to_string(), Some(e.to_string()), false);
}

// Loading.

/// Reloads the sidebar and the grid.
pub fn refresh(s: &mut State) {
    refresh_sidebar(s);
    refresh_grid(s);
}

pub fn refresh_sidebar(s: &mut State) {
    db::run(s, |lib| {
        let loaded = (|| -> viyal_core::Result<_> { Ok((lib.sets()?, lib.groups()?, lib.tags()?, lib.smart_collections()?, lib.totals()?)) })();
        reply(move |s| match loaded {
            Ok((sets, groups, tags, smart, totals)) => {
                s.sets = sets;
                s.groups = groups;
                s.tags = tags;
                s.smart = smart;
                s.totals = totals;
                // A deleted set, group, tag or collection can't stay selected.
                let gone = match s.scope {
                    Scope::Set(id) => !s.sets.iter().any(|x| x.id == id),
                    Scope::Group(id) => !s.groups.iter().any(|x| x.id == id),
                    Scope::Tag(id) => !s.tags.iter().any(|x| x.id == id),
                    Scope::Smart(id) => !s.smart.iter().any(|x| x.id == id),
                    _ => false,
                };
                if gone {
                    set_scope(s, Scope::All);
                }
            }
            Err(e) => failed(s, "Couldn't load the sidebar", e),
        })
    });
}

/// The filter the grid runs: the toolbar's filters plus the search text.
pub fn current_filter(s: &State) -> Filter {
    Filter { text: s.search.text.clone(), ..s.filter.clone() }
}

pub fn refresh_grid(s: &mut State) {
    s.query_gen += 1;
    let generation = s.query_gen;
    let scope = s.scope;
    let filter = current_filter(s);
    db::run(s, move |lib| {
        let tiles = lib.query_tiles(scope, &filter);
        reply(move |s| {
            // A newer search has started; this answer is stale.
            if s.query_gen != generation {
                return;
            }
            match tiles {
                Ok(tiles) => {
                    let before = s.single();
                    s.set_tiles(tiles);
                    if s.single() != before || s.single().is_some() {
                        load_detail(s);
                    } else if s.selected.is_empty() {
                        s.detail = None;
                    }
                }
                Err(e) => failed(s, "Search failed", e),
            }
        })
    });
}

pub fn set_scope(s: &mut State, scope: Scope) {
    if s.scope == scope {
        return;
    }
    s.scope = scope;
    s.selected.clear();
    s.cursor = None;
    s.anchor = None;
    s.detail = None;
    refresh_grid(s);
}

pub fn search_changed(s: &mut State) {
    refresh_grid(s);
}

pub fn clear_search(s: &mut State) {
    s.search = TextEdit::new("");
    refresh_grid(s);
}

/// Loads the inspector's copy of the single selected icon.
pub fn load_detail(s: &mut State) {
    let Some(id) = s.single() else {
        s.detail = None;
        return;
    };
    db::run(s, move |lib| {
        let detail = detail_of(lib, id);
        reply(move |s| {
            if s.single() != Some(id) {
                return;
            }
            match detail {
                Ok(d) => {
                    if s.detail.as_ref().is_none_or(|old| old.icon.id != id || old.icon.name != d.icon.name) {
                        s.name_edit = TextEdit::new(d.icon.name.clone());
                    }
                    if s.detail.as_ref().is_none_or(|old| old.icon.id != id) {
                        s.notes_edit = TextEdit::new(d.icon.notes.clone());
                        s.tag_edit = TextEdit::new("");
                    }
                    s.detail = Some(d);
                }
                Err(e) => {
                    s.detail = None;
                    failed(s, "Couldn't load this icon", e);
                }
            }
        })
    });
}

fn detail_of(lib: &Library, id: IconId) -> viyal_core::Result<Detail> {
    let icon = lib.icon(id)?;
    let set = match icon.set_id {
        Some(sid) => lib.sets()?.into_iter().find(|x| x.id == sid).map(|x| x.name),
        None => None,
    };
    let original_bytes = std::fs::metadata(lib.original_path(&icon)).map(|m| m.len()).unwrap_or(icon.bytes);
    Ok(Detail { tags: lib.icon_tags(id)?, groups: lib.icon_groups(id)?, svg: lib.svg_text(&icon).ok().flatten(), set, original_bytes, icon })
}

// Selection.

/// Columns the grid lays out at its current width.
pub fn columns(s: &State) -> usize {
    let (w, _) = crate::view::grid::cell_size(s.zoom);
    let inner = (s.grid_width - 2.0 * crate::view::grid::PAD).max(w);
    ((inner + crate::view::grid::GAP) / (w + crate::view::grid::GAP)).floor().max(1.0) as usize
}

pub fn press_tile(s: &mut State, i: usize, mods: Mods) {
    let Some(id) = s.tiles.get(i).map(|t| t.id) else { return };
    if mods.shift {
        let from = s.anchor.unwrap_or(i);
        let (a, b) = if from <= i { (from, i) } else { (i, from) };
        if !mods.cmd {
            s.selected.clear();
        }
        s.selected.extend(s.tiles[a..=b].iter().map(|t| t.id));
    } else if mods.cmd {
        if !s.selected.remove(&id) {
            s.selected.insert(id);
        }
        s.anchor = Some(i);
    } else {
        s.selected.clear();
        s.selected.insert(id);
        s.anchor = Some(i);
    }
    s.cursor = Some(i);
    s.sel_gen += 1;
    load_detail(s);
}

/// Moves the keyboard cursor by `step` tiles, extending the selection with Shift.
pub fn move_cursor(s: &mut State, step: isize, extend: bool, tx: &mut Tx) {
    if s.tiles.is_empty() {
        return;
    }
    let last = s.tiles.len() as isize - 1;
    let next = match s.cursor {
        Some(c) => (c as isize + step).clamp(0, last),
        None => 0,
    } as usize;
    let mods = Mods { shift: extend, ..Mods::default() };
    if !extend {
        s.anchor = Some(next);
    }
    press_tile(s, next, mods);
    tx.scroll_into_view(s.tile_keys[next].clone());
}

pub fn select_all(s: &mut State) {
    s.selected = s.tiles.iter().map(|t| t.id).collect();
    s.sel_gen += 1;
    load_detail(s);
}

pub fn select_none(s: &mut State) {
    s.selected.clear();
    s.sel_gen += 1;
    s.detail = None;
}

// Changes and undo.

/// Applies `change`, records its inverse for Undo, and refreshes.
pub fn apply(s: &mut State, change: Change) {
    db::run(s, move |lib| {
        let label = change.label();
        let result = change.apply(lib);
        reply(move |s| match result {
            Ok(inverse) => {
                if !inverse.is_noop() {
                    s.undo.push(inverse);
                    s.redo.clear();
                    if s.undo.len() > 100 {
                        s.undo.remove(0);
                    }
                }
                refresh(s);
                if matches!(label, "Move to Trash" | "Add to Group" | "Remove from Group" | "Move" | "Put Back") {
                    s.note(label, None, true);
                }
            }
            Err(e) => failed(s, label, e),
        })
    });
}

pub fn undo(s: &mut State) {
    let Some(change) = s.undo.pop() else { return };
    db::run(s, move |lib| {
        let result = change.apply(lib);
        reply(move |s| match result {
            Ok(inverse) => {
                s.redo.push(inverse);
                refresh(s);
            }
            Err(e) => failed(s, "Undo failed", e),
        })
    });
}

pub fn redo(s: &mut State) {
    let Some(change) = s.redo.pop() else { return };
    db::run(s, move |lib| {
        let result = change.apply(lib);
        reply(move |s| match result {
            Ok(inverse) => {
                s.undo.push(inverse);
                refresh(s);
            }
            Err(e) => failed(s, "Redo failed", e),
        })
    });
}

pub fn trash_selected(s: &mut State) {
    let ids = s.selection();
    if ids.is_empty() {
        return;
    }
    if s.scope == Scope::Trash {
        apply(s, Change::Restore(ids));
    } else {
        apply(s, Change::Trash(ids));
    }
}

pub fn add_tag_named(s: &mut State, name: String, ids: Vec<IconId>) {
    let name = name.trim().to_string();
    if name.is_empty() || ids.is_empty() {
        return;
    }
    db::run(s, move |lib| {
        let tag = lib.tag_id(&name);
        reply(move |s| match tag {
            Ok(tag) => apply(s, Change::AddTag(tag, ids)),
            Err(e) => failed(s, "Couldn't add the tag", e),
        })
    });
}

pub fn remove_tag_named(s: &mut State, name: &str, ids: Vec<IconId>) {
    if let Some(tag) = s.tags.iter().find(|t| t.name.eq_ignore_ascii_case(name)) {
        apply(s, Change::RemoveTag(tag.id, ids));
    }
}

pub fn rename_icon(s: &mut State) {
    let Some(d) = &s.detail else { return };
    let name = s.name_edit.text.trim().to_string();
    if name.is_empty() || name == d.icon.name {
        return;
    }
    apply(s, Change::Rename(d.icon.id, name));
}

pub fn save_notes(s: &mut State) {
    let Some(d) = &s.detail else { return };
    if s.notes_edit.text == d.icon.notes {
        return;
    }
    apply(s, Change::Notes(d.icon.id, s.notes_edit.text.clone()));
}

pub fn move_to_set(s: &mut State, set: Option<SetId>, ids: Vec<IconId>) {
    if ids.is_empty() {
        return;
    }
    db::run(s, move |lib| {
        let result = lib.move_to_set(&ids, set);
        reply(move |s| match result {
            Ok(prev) => {
                // `move_to_set` hands back where each icon was, which is the undo.
                if !prev.is_empty() {
                    s.undo.push(Change::MoveSets(prev));
                    s.redo.clear();
                }
                refresh(s);
                s.note("Moved", None, true);
            }
            Err(e) => failed(s, "Couldn't move the icons", e),
        })
    });
}

pub fn empty_trash(s: &mut State) {
    db::run(s, |lib| {
        let result = lib.empty_trash();
        reply(move |s| match result {
            Ok(n) => {
                // Trashed icons are gone for good, so undo can't bring them back.
                s.undo.retain(|c| !matches!(c, Change::Restore(_)));
                s.redo.clear();
                s.forget_thumbs();
                refresh(s);
                s.note(if n == 1 { "Deleted 1 icon".to_string() } else { format!("Deleted {n} icons") }, None, false);
            }
            Err(e) => failed(s, "Couldn't empty the Trash", e),
        })
    });
}

// Sets, groups, tags and smart collections.

pub fn new_group(s: &mut State, parent: Option<GroupId>) {
    db::run(s, move |lib| {
        let result = lib.create_group(parent, "New Group");
        reply(move |s| match result {
            Ok(id) => {
                if let Some(p) = parent {
                    s.expanded_groups.insert(p);
                }
                s.collapsed.remove("groups");
                s.renaming = Some(Renaming::Group(id));
                s.rename_edit = TextEdit::new("New Group");
                s.rename_edit.focused = true;
                refresh_sidebar(s);
            }
            Err(e) => failed(s, "Couldn't make a group", e),
        })
    });
}

pub fn new_set(s: &mut State) {
    db::run(s, |lib| {
        let result = lib.create_set("New Set");
        reply(move |s| match result {
            Ok(id) => {
                s.collapsed.remove("sets");
                s.renaming = Some(Renaming::Set(id));
                s.rename_edit = TextEdit::new("New Set");
                s.rename_edit.focused = true;
                refresh_sidebar(s);
            }
            Err(e) => failed(s, "Couldn't make a set", e),
        })
    });
}

pub fn start_rename(s: &mut State, target: Renaming, current: &str) {
    s.renaming = Some(target);
    s.rename_edit = TextEdit::new(current);
    s.rename_edit.focused = true;
}

pub fn commit_rename(s: &mut State) {
    let Some(target) = s.renaming.take() else { return };
    let name = s.rename_edit.text.trim().to_string();
    if name.is_empty() {
        return;
    }
    db::run(s, move |lib| {
        let result = match target {
            Renaming::Set(id) => lib.rename_set(id, &name),
            Renaming::Group(id) => lib.rename_group(id, &name),
            Renaming::Tag(id) => lib.rename_tag(id, &name),
            Renaming::Smart(id) => lib.smart_collection(id).and_then(|c| lib.update_smart_collection(id, &name, &c.filter)),
        };
        reply(move |s| match result {
            Ok(()) => refresh(s),
            Err(e) => failed(s, "Couldn't rename it", e),
        })
    });
}

pub fn delete_group(s: &mut State, id: GroupId) {
    db::run(s, move |lib| {
        let result = lib.delete_group(id);
        reply(move |s| match result {
            Ok(()) => refresh(s),
            Err(e) => failed(s, "Couldn't delete the group", e),
        })
    });
}

/// Deleting a set moves its icons to the Trash, so Undo puts them back.
pub fn delete_set(s: &mut State, id: SetId) {
    db::run(s, move |lib| {
        let result = lib.delete_set(id);
        reply(move |s| match result {
            Ok(trashed) => {
                if !trashed.is_empty() {
                    s.undo.push(Change::Restore(trashed));
                    s.redo.clear();
                }
                refresh(s);
                s.note("Set deleted", Some("Its icons are in the Trash.".into()), true);
            }
            Err(e) => failed(s, "Couldn't delete the set", e),
        })
    });
}

pub fn delete_tag(s: &mut State, id: i64) {
    db::run(s, move |lib| {
        let result = lib.delete_tag(id);
        reply(move |s| match result {
            Ok(()) => refresh(s),
            Err(e) => failed(s, "Couldn't delete the tag", e),
        })
    });
}

pub fn delete_smart(s: &mut State, id: i64) {
    db::run(s, move |lib| {
        let result = lib.delete_smart_collection(id);
        reply(move |s| match result {
            Ok(()) => refresh(s),
            Err(e) => failed(s, "Couldn't delete the collection", e),
        })
    });
}

pub fn save_smart(s: &mut State, name: String) {
    let name = name.trim().to_string();
    if name.is_empty() {
        return;
    }
    let filter = current_filter(s);
    db::run(s, move |lib| {
        let result = lib.create_smart_collection(&name, &filter);
        reply(move |s| match result {
            Ok(id) => {
                s.modal = None;
                s.collapsed.remove("smart");
                // The collection now holds the filter, so start it clean.
                s.filter = Filter::default();
                s.search = TextEdit::new("");
                refresh_sidebar(s);
                s.scope = Scope::All;
                set_scope(s, Scope::Smart(id));
            }
            Err(e) => failed(s, "Couldn't save the collection", e),
        })
    });
}

pub fn move_group_to(s: &mut State, id: GroupId, parent: Option<GroupId>, index: usize) {
    db::run(s, move |lib| {
        let result = lib.move_group(id, parent, index);
        reply(move |s| match result {
            Ok(()) => refresh_sidebar(s),
            Err(e) => failed(s, "Couldn't move the group", e),
        })
    });
}

// Copy and drag.

fn export_bytes(s: &State, tile: &Tile) -> Option<Vec<u8>> {
    std::fs::read(viyal_core::export_path_for(s.root.as_ref()?, &tile.hash, tile.kind)).ok()
}

fn selected_tiles(s: &State) -> Vec<Tile> {
    s.selection().iter().filter_map(|id| s.index_of.get(id).map(|&i| s.tiles[i].clone())).collect()
}

pub fn touch(s: &mut State, ids: Vec<IconId>) {
    db::run(s, move |lib| {
        let _ = lib.touch(&ids);
        reply(|s| {
            if s.scope == Scope::Recent {
                refresh_grid(s);
            }
            refresh_sidebar(s);
        })
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAs {
    Svg,
    Jsx,
}

/// Copies the selected icons' SVG (or JSX). PNG icons are skipped.
pub fn copy(s: &mut State, how: CopyAs, tx: &mut Tx) {
    let tiles = selected_tiles(s);
    let mut parts = Vec::new();
    for t in &tiles {
        if t.kind != Kind::Svg {
            continue;
        }
        let Some(bytes) = export_bytes(s, t) else { continue };
        let svg = String::from_utf8_lossy(&bytes).into_owned();
        parts.push(match how {
            CopyAs::Svg => svg,
            CopyAs::Jsx => viyal_export::to_jsx(&svg, &t.name),
        });
    }
    if parts.is_empty() {
        if !tiles.is_empty() {
            s.note("PNG icons can't be copied as code", None, false);
        }
        return;
    }
    tx.copy(parts.join("\n"));
    let what = match how {
        CopyAs::Svg => "SVG",
        CopyAs::Jsx => "JSX",
    };
    let title = if parts.len() == 1 { format!("Copied {what}") } else { format!("Copied {} icons as {what}", parts.len()) };
    tx.announce(title.clone(), rune::LiveRegion::Polite);
    s.note(title, None, false);
    touch(s, tiles.iter().map(|t| t.id).collect());
}

/// Where dragged-out copies live. A drop of files from here is the app's own drag.
pub fn drag_dir() -> PathBuf {
    std::env::temp_dir().join("Viyal Drag")
}

/// The icons a drag that starts on `pressed` carries: the selection if it's part of it.
pub fn drag_ids(s: &State, pressed: IconId) -> Vec<IconId> {
    if s.selected.contains(&pressed) { s.selection() } else { vec![pressed] }
}

/// Named copies of the selected icons' files for dragging out, in a temp folder.
pub fn drag_files(s: &State, pressed: IconId) -> Vec<PathBuf> {
    let tiles: Vec<Tile> = drag_ids(s, pressed).iter().filter_map(|id| s.index_of.get(id).map(|&i| s.tiles[i].clone())).collect();
    let dir = drag_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut used = HashSet::new();
    let mut out = Vec::new();
    for t in tiles.iter().take(500) {
        let Some(root) = &s.root else { break };
        let src = viyal_core::export_path_for(root, &t.hash, t.kind);
        let base = viyal_export::slug(&t.name);
        let base = if base.is_empty() { "icon".to_string() } else { base };
        let mut name = format!("{base}.{}", t.kind.ext());
        let mut n = 2;
        while !used.insert(name.clone()) {
            name = format!("{base} {n}.{}", t.kind.ext());
            n += 1;
        }
        let dst = dir.join(name);
        if std::fs::copy(&src, &dst).is_ok() {
            out.push(dst);
        }
    }
    out
}

/// The SVG text of one icon, for dragging into a text field or a design tool.
pub fn drag_text(s: &State, id: IconId) -> Option<String> {
    let t = s.index_of.get(&id).map(|&i| &s.tiles[i])?;
    if t.kind != Kind::Svg {
        return None;
    }
    export_bytes(s, t).map(|b| String::from_utf8_lossy(&b).into_owned())
}

// Import.

/// Imports dropped or chosen files and folders into the current set or group.
pub fn import_paths(s: &mut State, paths: Vec<PathBuf>) {
    let items = viyal_core::collect_paths(&paths);
    import_items(s, items);
}

pub fn import_items(s: &mut State, items: Vec<ImportItem>) {
    if items.is_empty() {
        s.note("Nothing to import", Some("Viyal imports SVG and PNG files.".into()), false);
        return;
    }
    let target = ImportTarget {
        set: if let Scope::Set(id) = s.scope { Some(id) } else { None },
        group: if let Scope::Group(id) = s.scope { Some(id) } else { None },
    };
    s.importing = Some(Progress { done: 0, total: items.len() });
    let inbox = s.inbox.clone();
    db::run(s, move |lib| {
        let mut progress = |p: Progress| inbox.push(reply(move |s| s.importing = Some(p)));
        let report = lib.import(&items, &target, &mut progress);
        reply(move |s| {
            s.importing = None;
            match report {
                Ok(r) => {
                    let mut body = Vec::new();
                    if r.duplicates > 0 {
                        body.push(format!("{} already here", r.duplicates));
                    }
                    if !r.failed.is_empty() {
                        body.push(format!("{} couldn't be read", r.failed.len()));
                    }
                    let title = match r.added + r.updated {
                        0 => "No new icons".to_string(),
                        1 => "Imported 1 icon".to_string(),
                        n => format!("Imported {n} icons"),
                    };
                    s.note(title, (!body.is_empty()).then(|| body.join(", ")), false);
                    refresh(s);
                }
                Err(e) => failed(s, "Import failed", e),
            }
        })
    });
}

/// ⌘V with SVG text on the clipboard.
pub fn paste(s: &mut State, text: &str) {
    if !viyal_svg::looks_like_svg(text.as_bytes()) {
        return;
    }
    import_items(s, vec![ImportItem::bytes("Pasted icon", text.as_bytes().to_vec())]);
}

pub fn choose_files(_: &mut State, tx: &mut Tx) {
    let options = rune::FileDialogOptions {
        title: "Import Icons".into(),
        filters: vec![("Icons".into(), vec!["svg".into(), "png".into()])],
        allow_directories: true,
        ..rune::FileDialogOptions::default()
    };
    tx.open_files(options, |s: &mut State, res, _| match res {
        Ok(Some(paths)) => import_paths(s, paths),
        Ok(None) => {}
        Err(e) => s.note("Couldn't open the file picker", Some(e.to_string()), false),
    });
}

// Export.

pub fn open_export(s: &mut State) {
    if s.selected.is_empty() {
        s.note("Select icons to export", None, false);
        return;
    }
    s.modal = Some(Modal::Export(crate::state::ExportForm::new()));
}

pub fn run_export(s: &mut State, tx: &mut Tx) {
    let Some(Modal::Export(form)) = &s.modal else { return };
    let mut scales: Vec<u32> = form.scales.iter().enumerate().filter(|(_, on)| **on).map(|(i, _)| i as u32 + 1).collect();
    if scales.is_empty() {
        scales.push(1);
    }
    let color = form.color.text.trim();
    let options = viyal_export::ExportOptions {
        svg: form.svg,
        png: form.png,
        scales,
        size: form.size.text.trim().parse().unwrap_or(24).clamp(8, 2048),
        color: (!color.is_empty()).then(|| color.to_string()),
        pattern: if form.pattern.text.trim().is_empty() { "{name}".into() } else { form.pattern.text.trim().into() },
    };
    if !options.svg && !options.png {
        s.note("Pick SVG, PNG or both", None, false);
        return;
    }
    let ids = s.selection();
    let dialog = rune::FileDialogOptions { title: "Export To".into(), ..rune::FileDialogOptions::default() };
    tx.open_folder(dialog, move |s: &mut State, res, _| {
        let dir = match res {
            Ok(Some(dir)) => dir,
            Ok(None) => return,
            Err(e) => return s.note("Couldn't open the folder picker", Some(e.to_string()), false),
        };
        if let Some(Modal::Export(f)) = &mut s.modal {
            f.busy = true;
        }
        export_to(s, ids, dir, options);
    });
}

pub fn export_to(s: &mut State, ids: Vec<IconId>, dir: PathBuf, options: viyal_export::ExportOptions) {
    db::run(s, move |lib| {
        let result = export_job(lib, &ids, &dir, &options);
        let used = ids.clone();
        reply(move |s| {
            s.modal = None;
            match result {
                Ok(n) => {
                    s.note(if n == 1 { "Exported 1 file".to_string() } else { format!("Exported {n} files") }, Some(dir.display().to_string()), false);
                    touch(s, used);
                }
                Err(e) => failed(s, "Export failed", e),
            }
        })
    });
}

fn export_job(lib: &Library, ids: &[IconId], dir: &Path, options: &viyal_export::ExportOptions) -> Result<usize, String> {
    let icons = lib.icons(ids).map_err(|e| e.to_string())?;
    let sets = lib.sets().map_err(|e| e.to_string())?;
    let mut owned = Vec::new();
    for icon in &icons {
        let bytes = std::fs::read(lib.export_path(icon)).map_err(|e| e.to_string())?;
        let set = icon.set_id.and_then(|id| sets.iter().find(|x| x.id == id)).map_or(String::new(), |x| x.name.clone());
        owned.push((icon.name.clone(), set, icon.kind == Kind::Svg, bytes));
    }
    let list: Vec<viyal_export::ExportIcon<'_>> =
        owned.iter().map(|(name, set, is_svg, bytes)| viyal_export::ExportIcon { name, set, is_svg: *is_svg, bytes }).collect();
    viyal_export::export(&list, dir, options).map(|files| files.len()).map_err(|e| e.to_string())
}

// Iconify.

fn iconify_client(s: &State) -> viyal_iconify::Client {
    let base = std::env::var("VIYAL_ICONIFY_BASE").unwrap_or_else(|_| viyal_iconify::DEFAULT_BASE.to_string());
    let cache = s.root.as_ref().map(|r| r.join("cache/iconify"));
    viyal_iconify::Client::new(base, cache)
}

pub fn open_iconify(s: &mut State) {
    let mut form = crate::state::IconifyForm::new();
    let client = iconify_client(s);
    if let Some(sets) = client.cached_collections() {
        form.sets = sets;
        form.phase = IconifyPhase::Ready;
    }
    s.modal = Some(Modal::Iconify(form));
    let inbox = s.inbox.clone();
    std::thread::spawn(move || {
        let result = client.collections();
        inbox.push(reply(move |s| {
            let Some(Modal::Iconify(form)) = &mut s.modal else { return };
            match result {
                Ok(sets) => {
                    form.sets = sets;
                    form.phase = IconifyPhase::Ready;
                }
                Err(e) if form.sets.is_empty() => form.phase = IconifyPhase::Failed(e.to_string()),
                Err(_) => {}
            }
        }));
    });
}

pub fn install_iconify(s: &mut State, prefix: String, name: String) {
    if let Some(Modal::Iconify(form)) = &mut s.modal {
        if form.installing.is_some() {
            return;
        }
        form.installing = Some((prefix.clone(), Progress::default()));
    }
    let client = iconify_client(s);
    let inbox = s.inbox.clone();
    std::thread::spawn(move || {
        let progress_inbox = inbox.clone();
        let p = prefix.clone();
        let mut progress = move |done: usize, total: usize| {
            let p = p.clone();
            progress_inbox.push(reply(move |s| set_install_progress(s, &p, Progress { done: done / 2, total })));
        };
        let download = client.fetch_set(&prefix, &mut progress);
        inbox.push(reply(move |s| match download {
            Ok(d) => install_download(s, name, d),
            Err(e) => {
                if let Some(Modal::Iconify(form)) = &mut s.modal {
                    form.installing = None;
                }
                failed(s, "Download failed", e);
            }
        }));
    });
}

fn set_install_progress(s: &mut State, prefix: &str, p: Progress) {
    if let Some(Modal::Iconify(form)) = &mut s.modal
        && let Some((pre, progress)) = &mut form.installing
        && pre == prefix
    {
        *progress = p;
    }
}

fn install_download(s: &mut State, name: String, d: viyal_iconify::SetDownload) {
    let icons: Vec<SetIcon> =
        d.icons.iter().map(|i| SetIcon { name: i.name.clone(), svg: i.svg.clone(), categories: d.categories.get(&i.name).cloned().unwrap_or_default() }).collect();
    let prefix = d.prefix.clone();
    let version = d.version.clone();
    let inbox = s.inbox.clone();
    db::run(s, move |lib| {
        let p = prefix.clone();
        let mut progress = |pr: Progress| {
            let p = p.clone();
            inbox.push(reply(move |s| set_install_progress(s, &p, Progress { done: pr.total / 2 + pr.done / 2, total: pr.total })));
        };
        let result = lib.install_set(&prefix, &name, version.as_deref(), &icons, &mut progress);
        reply(move |s| {
            if let Some(Modal::Iconify(form)) = &mut s.modal {
                form.installing = None;
            }
            match result {
                Ok((set, r)) => {
                    let title = if r.updated > 0 && r.added == 0 { format!("Updated {name}") } else { format!("Added {name}") };
                    s.note(title, Some(format!("{} icons", r.icon_ids.len())), false);
                    s.forget_thumbs();
                    refresh_sidebar(s);
                    s.modal = None;
                    set_scope(s, Scope::Set(set));
                    refresh_grid(s);
                }
                Err(e) => failed(s, "Install failed", e),
            }
        })
    });
}

/// Takes in news from the updater. True when the window should redraw.
pub fn poll_updates(s: &mut State, tx: &mut Tx) -> bool {
    let Some(up) = s.updater.as_mut() else { return false };
    let changed = up.poll();
    if up.take_quit() {
        tx.quit();
    }
    if s.update_check_pending
        && let Some(line) = s.updater.as_ref().and_then(crate::update::Updater::check_result)
    {
        s.update_check_pending = false;
        s.note(line, None, false);
        return true;
    }
    changed
}

pub fn check_updates(s: &mut State) {
    match s.updater.as_mut() {
        Some(up) => {
            up.check();
            s.update_check_pending = true;
        }
        None => s.note("This copy of Viyal can't update itself", None, false),
    }
}

pub fn install_update(s: &mut State) {
    if let Some(up) = s.updater.as_mut() {
        up.install();
    }
}
