//! The left pane: the library, sets, groups, tags, smart collections and the Trash.

use rune::{El, PopupItem, PopupMenu, PointerPress, Tx};
use rune_kit::shell::{Sidebar, SidebarRow, SidebarSection};
use rune_kit::{IconButton, IconButtonVariant, Kit, glyphs};
use viyal_core::{GroupId, IconId, Scope};

use super::icons;
use crate::actions;
use crate::state::{Renaming, State};

fn count(n: u32) -> String {
    if n == 0 { String::new() } else { n.to_string() }
}

fn scope_row(s: &State, label: &str, icon: &'static rune::Icon, n: u32, scope: Scope) -> SidebarRow {
    SidebarRow::new(label).icon(icon).detail(count(n)).selected(s.scope == scope).on_select(move |s: &mut State, tx: &mut Tx| {
                tx.instant();
                actions::set_scope(s, scope)
            })
}

/// Lets a row take icons dropped on it: icons dragged from the grid are filed there, files from
/// Finder are imported there.
fn drop_target(row: El, key: String, on_icons: impl Fn(&mut State, Vec<IconId>) + 'static, on_files: impl Fn(&mut State, Vec<std::path::PathBuf>) + 'static) -> El {
    let hover_key = key.clone();
    row.on_drop_files(move |s: &mut State, paths, _| {
        s.drop_target = None;
        match s.dragging_ids.take() {
            Some(ids) if paths.iter().all(|p| p.starts_with(actions::drag_dir())) => on_icons(s, ids),
            _ => on_files(s, paths.to_vec()),
        }
    })
    .on_drop_hover(move |s: &mut State, over, _| {
        if over {
            s.drop_target = Some(hover_key.clone());
        } else if s.drop_target.as_deref() == Some(hover_key.as_str()) {
            s.drop_target = None;
        }
    })
}

fn menu(press: PointerPress, tx: &mut Tx, items: &[(&'static str, &'static str)], on_pick: impl FnOnce(&mut State, &str, &mut Tx) + 'static) {
    let mut m = PopupMenu::new();
    for (id, label) in items {
        m = if *id == "-" { m.separator() } else { m.item(PopupItem::new(*id, *label)) };
    }
    tx.popup_menu(m, press, move |s: &mut State, picked, tx| {
        if let Some(id) = picked {
            on_pick(s, id, tx);
        }
    });
}

fn renaming(row: SidebarRow, s: &State, target: Renaming) -> SidebarRow {
    if s.renaming != Some(target) {
        return row;
    }
    row.renaming(&s.rename_edit, |s: &mut State| &mut s.rename_edit, |s: &mut State, _| actions::commit_rename(s), |s: &mut State, _| s.renaming = None)
}

struct GroupRow {
    id: GroupId,
    parent: Option<GroupId>,
    depth: u8,
}

/// Groups in tree order, each after its parent.
fn group_rows(s: &State) -> Vec<GroupRow> {
    fn walk(s: &State, parent: Option<GroupId>, depth: u8, out: &mut Vec<GroupRow>) {
        let mut kids: Vec<_> = s.groups.iter().filter(|g| g.parent_id == parent).collect();
        kids.sort_by_key(|g| (g.sort, g.id));
        for g in kids {
            out.push(GroupRow { id: g.id, parent, depth });
            if depth < 8 {
                walk(s, Some(g.id), depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(s, None, 0, &mut out);
    out
}

pub fn sidebar(s: &State, k: &Kit) -> El {
    let library = SidebarSection::new("Library").rows([
        drop_target(
            scope_row(s, "All Icons", &icons::ALL, s.totals.all, Scope::All).build(k).key("side-all"),
            "side-all".into(),
            |_, _| {},
            actions::import_paths,
        ),
        scope_row(s, "Recent", &icons::RECENT, s.totals.recent, Scope::Recent).build(k).key("side-recent"),
        SidebarRow::new("Browse Iconify")
            .icon(&icons::GLOBE)
            .selected(matches!(s.modal, Some(crate::state::Modal::Iconify(_))))
            .on_select(|s: &mut State, tx: &mut Tx| {
                tx.instant();
                actions::open_iconify(s)
            })
            .build(k)
            .key("side-iconify"),
        SidebarRow::new("Import Icons").icon(&icons::IMPORT).on_select(actions::choose_files).build(k).key("side-import"),
    ]);

    let set_rows = s.sets.iter().map(|set| {
        let id = set.id;
        let key = format!("side-set-{id}");
        let name = set.name.clone();
        let row = SidebarRow::new(&set.name)
            .icon(&icons::SET)
            .detail(count(set.count))
            .selected(s.scope == Scope::Set(id))
            .on_select(move |s: &mut State, tx: &mut Tx| {
                tx.instant();
                actions::set_scope(s, Scope::Set(id))
            })
            .on_double_click(move |s: &mut State, _| actions::start_rename(s, Renaming::Set(id), &name));
        let name = set.name.clone();
        let el = renaming(row, s, Renaming::Set(id)).build(k).key(key.as_str()).on_secondary_press(move |_: &mut State, press, tx| {
            let name = name.clone();
            menu(press, tx, &[("rename", "Rename"), ("-", ""), ("delete", "Delete Set")], move |s, picked, _| match picked {
                "rename" => actions::start_rename(s, Renaming::Set(id), &name),
                "delete" => actions::delete_set(s, id),
                _ => {}
            });
        });
        drop_target(
            el,
            key,
            move |s, ids| actions::move_to_set(s, Some(id), ids),
            move |s, paths| {
                s.scope = Scope::Set(id);
                actions::import_paths(s, paths);
            },
        )
    });
    let sets = SidebarSection::new("Sets")
        .collapsed(s.collapsed.contains("sets"))
        .on_toggle(|s: &mut State, tx: &mut Tx| {
            tx.instant();
            toggle(s, "sets")
        })
        .action(add_button(k, "New Set", "side-new-set", |s, _| actions::new_set(s)))
        .rows(set_rows);

    let rows = group_rows(s);
    let order: Vec<GroupId> = rows.iter().map(|r| r.id).collect();
    let total = rows.len();
    let group_els = rows.iter().enumerate().map(|(i, r)| {
        let id = r.id;
        let g = s.groups.iter().find(|g| g.id == id);
        let name = g.map_or(String::new(), |g| g.name.clone());
        let key = format!("side-group-{id}");
        let order = order.clone();
        let rename_name = name.clone();
        let row = SidebarRow::new(&name)
            .icon(&icons::GROUP)
            .depth(r.depth)
            .detail(count(g.map_or(0, |g| g.count)))
            .selected(s.scope == Scope::Group(id))
            .on_select(move |s: &mut State, tx: &mut Tx| {
                tx.instant();
                actions::set_scope(s, Scope::Group(id))
            })
            .on_double_click(move |s: &mut State, _| actions::start_rename(s, Renaming::Group(id), &rename_name))
            .reorder(&s.group_reorder, i, total, |s: &mut State| &mut s.group_reorder, move |s: &mut State, from, to| move_group(s, &order, from, to));
        let _ = r.parent;
        let menu_name = name.clone();
        let el = renaming(row, s, Renaming::Group(id)).build(k).key(key.as_str()).on_secondary_press(move |_: &mut State, press, tx| {
            let name = menu_name.clone();
            menu(press, tx, &[("new", "New Group Inside"), ("rename", "Rename"), ("-", ""), ("delete", "Delete Group")], move |s, picked, _| match picked {
                "new" => actions::new_group(s, Some(id)),
                "rename" => actions::start_rename(s, Renaming::Group(id), &name),
                "delete" => actions::delete_group(s, id),
                _ => {}
            });
        });
        drop_target(
            el,
            key,
            move |s, ids| actions::apply(s, viyal_core::Change::AddToGroup(id, ids)),
            move |s, paths| {
                s.scope = Scope::Group(id);
                actions::import_paths(s, paths);
            },
        )
    });
    let groups = SidebarSection::new("Groups")
        .collapsed(s.collapsed.contains("groups"))
        .on_toggle(|s: &mut State, tx: &mut Tx| {
            tx.instant();
            toggle(s, "groups")
        })
        .action(add_button(k, "New Group", "side-new-group", |s, _| actions::new_group(s, None)))
        .rows(group_els);

    let tag_els = s.tags.iter().map(|t| {
        let id = t.id;
        let key = format!("side-tag-{id}");
        let name = t.name.clone();
        let tag_name = t.name.clone();
        let row = SidebarRow::new(&t.name)
            .icon(&icons::TAG)
            .detail(count(t.count))
            .selected(s.scope == Scope::Tag(id))
            .on_select(move |s: &mut State, tx: &mut Tx| {
                tx.instant();
                actions::set_scope(s, Scope::Tag(id))
            })
            .on_double_click(move |s: &mut State, _| actions::start_rename(s, Renaming::Tag(id), &name));
        let name = t.name.clone();
        let el = renaming(row, s, Renaming::Tag(id)).build(k).key(key.as_str()).on_secondary_press(move |_: &mut State, press, tx| {
            let name = name.clone();
            menu(press, tx, &[("rename", "Rename"), ("-", ""), ("delete", "Delete Tag")], move |s, picked, _| match picked {
                "rename" => actions::start_rename(s, Renaming::Tag(id), &name),
                "delete" => actions::delete_tag(s, id),
                _ => {}
            });
        });
        drop_target(el, key, move |s, ids| actions::add_tag_named(s, tag_name.clone(), ids), |_, _| {})
    });
    let tags = SidebarSection::new("Tags")
        .collapsed(s.collapsed.contains("tags"))
        .on_toggle(|s: &mut State, tx: &mut Tx| {
            tx.instant();
            toggle(s, "tags")
        })
        .rows(tag_els);

    let smart_els = s.smart.iter().map(|c| {
        let id = c.id;
        let name = c.name.clone();
        let row = SidebarRow::new(&c.name)
            .icon(&icons::SMART)
            .selected(s.scope == Scope::Smart(id))
            .on_select(move |s: &mut State, tx: &mut Tx| {
                tx.instant();
                actions::set_scope(s, Scope::Smart(id))
            })
            .on_double_click(move |s: &mut State, _| actions::start_rename(s, Renaming::Smart(id), &name));
        let name = c.name.clone();
        renaming(row, s, Renaming::Smart(id)).build(k).key(format!("side-smart-{id}")).on_secondary_press(move |_: &mut State, press, tx| {
            let name = name.clone();
            menu(press, tx, &[("rename", "Rename"), ("-", ""), ("delete", "Delete Collection")], move |s, picked, _| match picked {
                "rename" => actions::start_rename(s, Renaming::Smart(id), &name),
                "delete" => actions::delete_smart(s, id),
                _ => {}
            });
        })
    });
    let smart = SidebarSection::new("Smart Collections")
        .collapsed(s.collapsed.contains("smart"))
        .on_toggle(|s: &mut State, tx: &mut Tx| {
            tx.instant();
            toggle(s, "smart")
        })
        .rows(smart_els);

    let trash_row = scope_row(s, "Trash", &icons::TRASH, s.totals.trash, Scope::Trash).build(k).key("side-trash");
    let trash_row = drop_target(trash_row, "side-trash".into(), |s, ids| actions::apply(s, viyal_core::Change::Trash(ids)), |_, _| {}).on_secondary_press(
        |s: &mut State, press, tx| {
            if s.totals.trash == 0 {
                return;
            }
            menu(press, tx, &[("empty", "Empty Trash…")], |s, _, _| s.modal = Some(crate::state::Modal::EmptyTrash));
        },
    );
    let footer = match s.update_status() {
        Some(status) => {
            let label = match status {
                crate::update::Status::Ready(v) => format!("Restart to Update to {v}"),
                crate::update::Status::Installing => "Updating…".into(),
            };
            let update_row = SidebarRow::new(label).icon(&icons::UPDATE).on_select(|s: &mut State, _| actions::install_update(s)).build(k).key("side-update");
            rune::col().w_full().child(update_row).child(trash_row)
        }
        None => trash_row,
    };
    Sidebar::new().section(library).section(sets).section(groups).section(tags).section(smart).footer(footer).build(k).key("sidebar")
}

fn toggle(s: &mut State, section: &'static str) {
    if !s.collapsed.remove(section) {
        s.collapsed.insert(section);
    }
}

fn add_button(k: &Kit, label: &'static str, key: &'static str, f: fn(&mut State, &mut Tx)) -> El {
    // Small enough that the plus lines up with the row counts below it.
    IconButton::new(&glyphs::PLUS).label(label).variant(IconButtonVariant::GhostMuted).size_px(14.0, 20.0).on_press(f).build(k).key(key)
}

/// A dropped group row lands next to the row it was dropped on, under the same parent.
fn move_group(s: &mut State, order: &[GroupId], from: usize, to: usize) {
    if from == to || from >= order.len() || to >= order.len() {
        return;
    }
    let moving = order[from];
    let target = order[to];
    let parent = s.groups.iter().find(|g| g.id == target).and_then(|g| g.parent_id);
    let mut siblings: Vec<_> = s.groups.iter().filter(|g| g.parent_id == parent && g.id != moving).collect();
    siblings.sort_by_key(|g| (g.sort, g.id));
    let mut index = siblings.iter().position(|g| g.id == target).unwrap_or(siblings.len());
    if to > from {
        index += 1;
    }
    actions::move_group_to(s, moving, parent, index);
}
