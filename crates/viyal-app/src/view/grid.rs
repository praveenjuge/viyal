//! The icon grid: virtualized, so only the visible tiles are built.

use std::borrow::Cow;

use rune::{Cursor, DragItem, El, PopupItem, PopupMenu, SurfaceFit, col, el, text};
use rune_kit::{Button, Kit};
use viyal_core::{Change, Scope};

use crate::actions::{self, CopyAs};
use crate::state::{Modal, State};

pub const PAD: f32 = 16.0;
pub const GAP: f32 = 4.0;
const LABEL_H: f32 = 28.0;

/// A tile's width and height at zoom `z` (the icon's side in points).
pub fn cell_size(z: f32) -> (f32, f32) {
    let w = (z + 28.0).max(76.0);
    (w, z + 20.0 + LABEL_H)
}

/// The cell size stretched so each row fills the grid's width.
pub fn fitted_cell(s: &State) -> (f32, f32) {
    let (w, h) = cell_size(s.zoom);
    let cols = actions::columns(s) as f32;
    let inner = (s.grid_width - 2.0 * PAD).max(w);
    (((inner - GAP * (cols - 1.0)) / cols).floor().max(w), h)
}

fn tile(s: &State, k: &Kit, i: usize) -> El {
    let t = &s.tiles[i];
    let id = t.id;
    let (w, h) = fitted_cell(s);
    let selected = s.selected.contains(&id);
    let side = s.zoom;
    let mut thumb = el().size(side, side);
    if let Some(px) = s.thumb(t) {
        thumb = thumb.pixels_fit(&px, SurfaceFit::Fit);
        if t.mono {
            thumb = thumb.pixels_tint(k.c.text_base);
        }
    }
    let fill = if selected { k.c.bg_accent.alpha(0.18) } else { rune::Color::TRANSPARENT };
    let border = if selected { k.c.bg_accent } else { rune::Color::TRANSPARENT };
    col()
        .key(s.tile_keys[i].as_str())
        .role("option")
        .label(t.name.as_str())
        .focus_selected(selected)
        .size(w, h)
        .padding(8.0)
        .gap(6.0)
        .items_center()
        .radius(k.radius.md)
        .fill(fill)
        .border(1.0, border)
        .hover(if selected { fill } else { k.c.hover })
        .cursor(Cursor::Default)
        .child(col().w_full().grow(1.0).center().child(thumb))
        .child(text(t.name.as_str()).font(k.ty.small).color(if selected { k.c.text_base } else { k.c.text_muted }).truncate().align(rune::Align::Center).w_full())
        .on_press(move |s: &mut State, tx: &mut rune::Tx| {
            let mods = tx.mods();
            actions::press_tile(s, i, mods);
        })
        .on_double_press(move |s: &mut State, tx: &mut rune::Tx| {
            if s.selected.len() <= 1 {
                s.modal = Some(Modal::QuickLook);
            } else {
                actions::copy(s, CopyAs::Svg, tx);
            }
        })
        .on_secondary_press(move |s: &mut State, press, tx| {
            if !s.selected.contains(&id) {
                actions::press_tile(s, i, rune::Mods::default());
            }
            let trash = s.scope == Scope::Trash;
            let mut menu = PopupMenu::new()
                .item(PopupItem::new("copy", "Copy SVG"))
                .item(PopupItem::new("jsx", "Copy JSX"))
                .item(PopupItem::new("tailwind", "Copy Tailwind JSX"))
                .separator()
                .item(PopupItem::new("export", "Export…"));
            if let Scope::Group(_) = s.scope {
                menu = menu.item(PopupItem::new("ungroup", "Remove from Group"));
            }
            menu = menu.separator().item(PopupItem::new("trash", if trash { "Put Back" } else { "Move to Trash" }));
            tx.popup_menu(menu, press, move |s: &mut State, picked, tx| match picked {
                Some("copy") => actions::copy(s, CopyAs::Svg, tx),
                Some("jsx") => actions::copy(s, CopyAs::Jsx, tx),
                Some("tailwind") => actions::copy(s, CopyAs::Tailwind, tx),
                Some("export") => actions::open_export(s),
                Some("ungroup") => {
                    if let Scope::Group(g) = s.scope {
                        let ids = s.selection();
                        actions::apply(s, Change::RemoveFromGroup(g, ids));
                    }
                }
                Some("trash") => actions::trash_selected(s),
                _ => {}
            });
        })
        .drag_out(move |s: &State| {
            let files = actions::drag_files(s, id);
            if files.is_empty() {
                return None;
            }
            let mut item = DragItem::new();
            for f in &files {
                item = item.file(f);
            }
            if files.len() == 1
                && let Some(svg) = actions::drag_text(s, id)
            {
                item = item.text(svg);
            }
            Some(item)
        })
        .on_drag_start(move |s: &mut State, _| s.dragging_ids = Some(actions::drag_ids(s, id)))
        .on_drag_end(move |s: &mut State, outcome, _| {
            if let Some(ids) = s.dragging_ids.take()
                && outcome != rune::DragOutcome::Cancelled
            {
                actions::touch(s, ids);
            }
            s.drop_target = None;
        })
}

fn empty(s: &State, k: &Kit) -> El {
    let (title, body, import) = if s.error.is_some() {
        ("Viyal Can't Open Its Library", s.error.clone().unwrap_or_default(), false)
    } else if !s.loaded {
        ("", String::new(), false)
    } else if !actions::current_filter(s).is_empty() {
        ("No Matches", "Try another word, or clear the filters.".to_string(), false)
    } else {
        match s.scope {
            Scope::All => ("No Icons Yet", "Drop SVG or PNG files here, or a folder of them.".to_string(), true),
            Scope::Recent => ("Nothing Recent", "Icons you copy, drag or export show up here.".to_string(), false),
            Scope::Trash => ("Trash Is Empty", String::new(), false),
            Scope::Set(_) | Scope::Group(_) => ("Empty", "Drop icons here to add them.".to_string(), true),
            Scope::Tag(_) | Scope::Smart(_) => ("Empty", String::new(), false),
        }
    };
    let mut c = col().key("grid-empty").w_full().h_full().center().gap(8.0);
    if !title.is_empty() {
        c = c.child(text(title).font(k.ty.body_medium).color(k.c.text_base));
    }
    if !body.is_empty() {
        c = c.child(text(body).font(k.ty.small).color(k.c.text_muted).wrap().align(rune::Align::Center).max_w(320.0));
    }
    if import {
        c = c.child(
            row_gap(
                Button::new("Import Icons").on_press(actions::choose_files).build(k).key("empty-import"),
                Button::new("Browse Iconify")
                    .variant(rune_kit::ButtonVariant::Ghost)
                    .on_press(|s: &mut State| actions::open_iconify(s))
                    .build(k)
                    .key("empty-iconify"),
            ),
        );
    }
    c
}

fn row_gap(a: El, b: El) -> El {
    rune::row().gap(8.0).padding(8.0).child(a).child(b)
}

pub fn grid(s: &State, k: &Kit) -> El {
    let cell = fitted_cell(s);
    let body = if s.tiles.is_empty() {
        empty(s, k)
    } else {
        // The kit is rebuilt each frame, so tiles take the colours they need from here.
        let kit = k.clone();
        col()
            .key("grid-cells")
            .w_full()
            .padding(PAD)
            .gap(GAP)
            .role("listbox")
            .label("Icons")
            .multiselectable(true)
            .virtual_grid(s.tiles.len(), cell, |s: &State, i| Cow::Borrowed(s.tile_keys[i].as_str()), move |s: &State, i| tile(s, &kit, i))
            .virtual_rows_version((s.query_gen, s.zoom.to_bits(), cell.0.to_bits(), s.sel_gen, s.dark))
    };
    let over = s.drop_target.as_deref() == Some("grid");
    col()
        .key("grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .border(if over { 2.0 } else { 0.0 }, k.c.bg_accent)
        .on_layout(|s: &mut State, r| s.grid_width = r[2] - 2.0)
        .on_press(|s: &mut State| actions::select_none(s))
        .on_drop_files(|s: &mut State, paths, _| {
            s.drop_target = None;
            // A drop of the grid's own drag back onto it is a no-op.
            if s.dragging_ids.take().is_some() && paths.iter().all(|p| p.starts_with(actions::drag_dir())) {
                return;
            }
            actions::import_paths(s, paths.to_vec());
        })
        .on_drop_hover(|s: &mut State, over, _| s.drop_target = over.then(|| "grid".to_string()))
        .child(body)
}
