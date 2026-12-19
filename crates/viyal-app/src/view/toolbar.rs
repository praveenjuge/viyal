//! The toolbar: search, filters, zoom, import and the inspector toggle.

use rune::{El, col, el, row, text};
use rune_kit::shell::{self, Toolbar};
use rune_kit::{Button, ButtonVariant, Checkbox, IconButton, IconButtonVariant, Kit, Popover, SegmentedControl, Slider, TextInput, glyphs};
use viyal_core::{Kind, SizeRange, Style};

use super::icons;
use crate::actions;
use crate::state::{Modal, State, ZOOM_MAX, ZOOM_MIN};

pub fn toolbar(s: &State, k: &Kit, layer: &mut Vec<El>) -> Toolbar {
    let search = TextInput::new(&s.search)
        .placeholder("Search")
        .label("Search icons")
        .leading_icon(&glyphs::SEARCH)
        .width(Some(260.0))
        .on_edit(|s: &mut State| &mut s.search)
        .on_change(|s: &mut State, tx| {
            tx.instant();
            actions::search_changed(s)
        })
        .on_key(|s: &mut State, ev, tx| match ev.key {
            rune::Key::Escape => {
                actions::clear_search(s);
                tx.blur();
                true
            }
            rune::Key::Down | rune::Key::Enter => {
                tx.blur();
                if !s.tiles.is_empty() && s.selected.is_empty() {
                    actions::press_tile(s, 0, rune::Mods::default());
                }
                true
            }
            _ => false,
        })
        .build(k)
        .key("search");

    let active = s.filter.active_count();
    let filter_button = Button::new(if active > 0 { format!("Filters {active}") } else { "Filters".into() })
        .icon(&icons::FILTER)
        .variant(ButtonVariant::Ghost)
        .on_press(super::snap(|s: &mut State| s.filter_open = !s.filter_open))
        .build(k)
        .key("filter-button");
    let filters = Popover::new("filter-popover")
        .trigger(filter_button)
        .label("Filters")
        .width(320.0)
        .open(s.filter_open)
        .on_close(|s: &mut State| s.filter_open = false)
        .child(filter_panel(s, k))
        .build(k, layer);

    let zoom = Slider::new("zoom", s.zoom)
        .range(ZOOM_MIN..=ZOOM_MAX)
        .label("Icon Size")
        .hide_label()
        .width(96.0)
        .on_change(|s: &mut State, v, _| s.zoom = v.round())
        .build(k)
        .key("zoom");

    let import = IconButton::new(&icons::IMPORT).label("Import Icons").variant(IconButtonVariant::GhostMuted).on_press(actions::choose_files).build(k).key("import-button");
    let iconify = IconButton::new(&icons::GLOBE)
        .label("Browse Iconify")
        .variant(IconButtonVariant::GhostMuted)
        .on_press(super::snap(actions::open_iconify))
        .build(k)
        .key("iconify-button");
    let inspector = IconButton::new(&shell::INSPECTOR)
        .variant(IconButtonVariant::GhostMuted)
        .expanded(s.inspector_pane.is_open())
        .label(if s.inspector_pane.is_open() { "Hide Inspector" } else { "Show Inspector" })
        .on_press(super::snap(|s: &mut State| s.inspector_pane.toggle()))
        .build(k)
        .key("inspector-toggle");

    Toolbar::new()
        .label(s.scope_title())
        .leading(row().gap(8.0).center_y().child(search).child(filters))
        .trailing(row().gap(4.0).center_y().child(zoom).child(import).child(iconify).child(inspector))
}

fn heading(k: &Kit, label: &str) -> El {
    text(label).font(k.ty.small_medium).color(k.c.text_muted)
}

fn check(k: &Kit, key: String, label: &str, on: bool, f: impl Fn(&mut State) + 'static) -> El {
    Checkbox::new(on)
        .label(label)
        .on_toggle(move |s: &mut State| {
            f(s);
            actions::refresh_grid(s);
        })
        .build(k)
        .key(key)
}

fn toggle<T: PartialEq + Copy>(list: &mut Vec<T>, v: T) {
    if let Some(i) = list.iter().position(|x| *x == v) {
        list.remove(i);
    } else {
        list.push(v);
    }
}

fn filter_panel(s: &State, k: &Kit) -> El {
    let f = &s.filter;
    let kinds = wrap()
        .child(check(k, "f-svg".into(), "SVG", f.kinds.contains(&Kind::Svg), |s| toggle(&mut s.filter.kinds, Kind::Svg)))
        .child(check(k, "f-png".into(), "PNG", f.kinds.contains(&Kind::Png), |s| toggle(&mut s.filter.kinds, Kind::Png)));
    let styles = wrap()
        .child(check(k, "f-stroke".into(), "Stroke", f.styles.contains(&Style::Stroke), |s| toggle(&mut s.filter.styles, Style::Stroke)))
        .child(check(k, "f-fill".into(), "Fill", f.styles.contains(&Style::Fill), |s| toggle(&mut s.filter.styles, Style::Fill)))
        .child(check(k, "f-mixed".into(), "Mixed", f.styles.contains(&Style::Mixed), |s| toggle(&mut s.filter.styles, Style::Mixed)));
    let size_labels = ["Any", "Small", "Medium", "Large"];
    let size_index = SizeRange::ALL.iter().position(|r| *r == f.size);
    let sizes = SegmentedControl::new(&size_labels, size_index)
        .label("Size")
        .width(None)
        .on_pick(|s: &mut State, i, _| {
            s.filter.size = SizeRange::ALL[i.min(3)];
            actions::refresh_grid(s);
        })
        .build(k)
        .key("f-size");

    let section = |title: &str, content: El| col().w_full().gap(8.0).child(heading(k, title)).child(content);
    let mut body = col()
        .gap(16.0)
        .w_full()
        .child(section("Type", kinds))
        .child(section("Style", styles))
        .child(section("Size", sizes));
    if !s.sets.is_empty() {
        let sets = s.sets.iter().map(|x| {
            let id = x.id;
            check(k, format!("f-set-{id}"), &x.name, f.sets.contains(&id), move |s| toggle(&mut s.filter.sets, id))
        });
        body = body.child(section("Sets", wrap().children(sets)));
    }
    if !s.tags.is_empty() {
        let tags = s.tags.iter().map(|x| {
            let id = x.id;
            check(k, format!("f-tag-{id}"), &x.name, f.tags.contains(&id), move |s| toggle(&mut s.filter.tags, id))
        });
        body = body.child(section("Tags", wrap().children(tags)));
    }
    if actions::current_filter(s).is_empty() {
        return body;
    }
    body.child(el().w_full().h(1.0).fill(k.c.border_weak)).child(
        row()
            .gap(8.0)
            .justify_between()
            .center_y()
            .w_full()
            .child(
                Button::new("Clear")
                    .variant(ButtonVariant::Ghost)
                    .on_press(|s: &mut State| {
                        s.filter = viyal_core::Filter::default();
                        actions::refresh_grid(s);
                    })
                    .build(k)
                    .key("f-clear"),
            )
            .child(
                Button::new("Save as Collection")
                    .on_press(|s: &mut State| {
                        s.filter_open = false;
                        let mut name = rune::TextEdit::new("");
                        name.focused = true;
                        s.modal = Some(Modal::NewSmart(name));
                    })
                    .build(k)
                    .key("f-save"),
            ),
    )
}

/// Checkboxes that flow onto as many lines as they need.
fn wrap() -> El {
    row().w_full().flex_wrap().gap(12.0)
}
