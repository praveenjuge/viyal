//! The right pane: a big preview of the selected icon, what it is, and its name, tags and notes.

use rune::{Color, El, SurfaceFit, col, el, row, text};
use rune_kit::{Badge, Button, ButtonVariant, IconButton, IconButtonVariant, Kit, SegmentedControl, TextInput, glyphs};

use crate::actions::{self, CopyAs};
use crate::state::{PreviewBg, State};

fn fact(k: &Kit, label: &str, value: String) -> El {
    row()
        .w_full()
        .gap(8.0)
        .justify_between()
        .child(text(label).font(k.ty.small).color(k.c.text_muted))
        .child(text(value).font(k.ty.small).color(k.c.text_base).truncate())
}

fn bytes(n: u64) -> String {
    if n < 1024 { format!("{n} B") } else { format!("{:.1} KB", n as f64 / 1024.0) }
}

fn checker(k: &Kit, side: f32) -> El {
    let cells = 12;
    let step = side / cells as f32;
    let dark = k.c.layer_02;
    let mut c = col().size(side, side).absolute(0.0, 0.0);
    for r in 0..cells {
        let mut line = row().w_full().h(step);
        for i in 0..cells {
            line = line.child(el().size(step, step).fill(if (r + i) % 2 == 0 { dark } else { Color::TRANSPARENT }));
        }
        c = c.child(line);
    }
    c
}

pub fn inspector(s: &State, k: &Kit) -> El {
    let body = col().key("inspector-body").w_full().h_full().padding(16.0).gap(14.0).scroll(rune::ScrollSpec::default());
    let n = s.selected.len();
    if n == 0 {
        return body.child(col().w_full().grow(1.0).center().child(text("No Selection").font(k.ty.small).color(k.c.text_faint)));
    }
    if n > 1 {
        return body.child(multi(s, k, n));
    }
    let Some(d) = &s.detail else {
        return body;
    };
    let side = 200.0;
    let (bg, ink) = match s.preview_bg {
        PreviewBg::Light => (Color::WHITE, Color::BLACK),
        PreviewBg::Dark => (rune::hex("#1c1c1e").unwrap_or(Color::BLACK), Color::WHITE),
        PreviewBg::Checker => (k.c.layer_01, k.c.text_base),
    };
    let tile = s.index_of.get(&d.icon.id).map(|&i| &s.tiles[i]);
    let mut img = el().size(side * 0.6, side * 0.6);
    if let Some(t) = tile
        && let Some(px) = s.thumb(t)
    {
        img = img.pixels_fit(&px, SurfaceFit::Fit);
        if t.mono {
            img = img.pixels_tint(ink);
        }
    }
    let mut stage = col().key("preview").w_full().h(side).radius(k.radius.lg).fill(bg).border(1.0, k.c.border_weak).clip_rounded(k.radius.lg).center();
    if s.preview_bg == PreviewBg::Checker {
        stage = stage.child(checker(k, side));
    }
    stage = stage.child(img);
    let bgs = SegmentedControl::new(&["Light", "Dark", "Checker"], Some(s.preview_bg as usize))
        .label("Preview Background")
        .fit()
        .on_pick(|s: &mut State, i, _| {
            s.preview_bg = [PreviewBg::Light, PreviewBg::Dark, PreviewBg::Checker][i.min(2)];
        })
        .build(k)
        .key("preview-bg");

    let name = TextInput::new(&s.name_edit)
        .label("Name")
        .width(None)
        .on_edit(|s: &mut State| &mut s.name_edit)
        .on_action(|s: &mut State, tx| {
            actions::rename_icon(s);
            tx.blur();
        })
        .on_key(|s: &mut State, ev, _| {
            if ev.key == rune::Key::Escape {
                if let Some(d) = &s.detail {
                    s.name_edit = rune::TextEdit::new(d.icon.name.clone());
                }
                return true;
            }
            false
        })
        .build(k)
        .key("name-field")
        .on_focus_change(|s: &mut State, focused, _| {
            if !focused {
                actions::rename_icon(s);
            }
        });

    let id = d.icon.id;
    let tags = row().w_full().gap(6.0).flex_wrap().children(d.tags.iter().map(|t| {
        let tag = t.clone();
        row()
            .key(format!("tag-chip-{t}"))
            .gap(2.0)
            .center_y()
            .child(Badge::new(t.as_str()).build(k))
            .child(
                IconButton::new(&glyphs::CLOSE)
                    .label(format!("Remove {t}"))
                    .variant(IconButtonVariant::GhostMuted)
                    .on_press(move |s: &mut State| actions::remove_tag_named(s, &tag, vec![id]))
                    .build(k),
            )
    }));
    let add_tag = TextInput::new(&s.tag_edit)
        .placeholder("Add Tag")
        .label("Add Tag")
        .width(None)
        .on_edit(|s: &mut State| &mut s.tag_edit)
        .on_action(move |s: &mut State, _| {
            let name = std::mem::take(&mut s.tag_edit.text);
            s.tag_edit = rune::TextEdit::new("");
            s.tag_edit.focused = true;
            actions::add_tag_named(s, name, vec![id]);
        })
        .build(k)
        .key("tag-field");

    let notes = rune_kit::TextArea::new(&s.notes_edit)
        .placeholder("Notes")
        .label("Notes")
        .width(None)
        .on_edit(|s: &mut State| &mut s.notes_edit)
        .build(k)
        .key("notes-field")
        .on_focus_change(|s: &mut State, focused, _| {
            if !focused {
                actions::save_notes(s);
            }
        });

    let set_name = d.set.clone().unwrap_or_else(|| "None".into());
    let size = if d.icon.width > 0.0 { format!("{} × {}", d.icon.width.round(), d.icon.height.round()) } else { "—".into() };
    let mut facts = col()
        .w_full()
        .gap(6.0)
        .child(fact(k, "Set", set_name))
        .child(fact(k, "Type", d.icon.kind.as_str().to_uppercase()))
        .child(fact(k, "Size", size));
    if let Some(style) = d.icon.style {
        let style = style.as_str();
        let mut cap = style[..1].to_uppercase();
        cap.push_str(&style[1..]);
        facts = facts.child(fact(k, "Style", cap));
    }
    if d.icon.kind == viyal_core::Kind::Svg {
        if d.icon.color_count > 1 {
            facts = facts.child(fact(k, "Colors", d.icon.color_count.to_string()));
        }
        if d.original_bytes > d.icon.bytes {
            facts = facts.child(fact(k, "File Size", format!("{} → {}", bytes(d.original_bytes), bytes(d.icon.bytes))));
        } else {
            facts = facts.child(fact(k, "File Size", bytes(d.icon.bytes)));
        }
    } else {
        facts = facts.child(fact(k, "File Size", bytes(d.icon.bytes)));
    }
    if !d.groups.is_empty() {
        let names: Vec<&str> = d.groups.iter().filter_map(|g| s.group_name(*g)).collect();
        facts = facts.child(fact(k, "Groups", names.join(", ")));
    }

    let is_svg = d.icon.kind == viyal_core::Kind::Svg;
    let copy = row()
        .w_full()
        .gap(6.0)
        .child(Button::new("Copy SVG").disabled(!is_svg).on_press(|s: &mut State, tx: &mut rune::Tx| actions::copy(s, CopyAs::Svg, tx)).build(k).key("copy-svg"))
        .child(
            Button::new("JSX")
                .variant(ButtonVariant::Ghost)
                .disabled(!is_svg)
                .on_press(|s: &mut State, tx: &mut rune::Tx| actions::copy(s, CopyAs::Jsx, tx))
                .build(k)
                .key("copy-jsx"),
        )
        .child(
            Button::new("Tailwind")
                .variant(ButtonVariant::Ghost)
                .disabled(!is_svg)
                .on_press(|s: &mut State, tx: &mut rune::Tx| actions::copy(s, CopyAs::Tailwind, tx))
                .build(k)
                .key("copy-tailwind"),
        );

    let mut out = body
        .child(stage)
        .child(bgs)
        .child(name)
        .child(copy)
        .child(col().w_full().gap(8.0).child(text("Tags").font(k.ty.small_medium).color(k.c.text_muted)).child(tags).child(add_tag))
        .child(notes)
        .child(facts);
    if let Some(svg) = &d.svg {
        let toggle = Button::new(if s.show_source { "Hide Source" } else { "Show Source" })
            .variant(ButtonVariant::Ghost)
            .on_press(|s: &mut State| s.show_source = !s.show_source)
            .build(k)
            .key("source-toggle");
        out = out.child(toggle);
        if s.show_source {
            out = out.child(
                col().key("source").w_full().max_h(320.0).radius(k.radius.md).border(1.0, k.c.border_weak).clip_rounded(k.radius.md).child(rune_kit::CodeView::new(svg.as_str()).build(k)),
            );
        }
    }
    out
}

fn multi(s: &State, k: &Kit, n: usize) -> El {
    let ids = s.selection();
    let tag_ids = ids.clone();
    let add_tag = TextInput::new(&s.tag_edit)
        .placeholder("Add Tag to All")
        .label("Add Tag to All")
        .width(None)
        .on_edit(|s: &mut State| &mut s.tag_edit)
        .on_action(move |s: &mut State, _| {
            let name = std::mem::take(&mut s.tag_edit.text);
            s.tag_edit = rune::TextEdit::new("");
            actions::add_tag_named(s, name, tag_ids.clone());
        })
        .build(k)
        .key("tag-field");
    col()
        .w_full()
        .gap(12.0)
        .child(text(format!("{n} Icons")).font(k.ty.body_medium).color(k.c.text_base))
        .child(add_tag)
        .child(Button::new("Copy SVG").on_press(|s: &mut State, tx: &mut rune::Tx| actions::copy(s, CopyAs::Svg, tx)).build(k).key("copy-svg"))
        .child(Button::new("Export…").variant(ButtonVariant::Ghost).on_press(|s: &mut State| actions::open_export(s)).build(k).key("export-button"))
        .child(
            Button::new(if s.scope == viyal_core::Scope::Trash { "Put Back" } else { "Move to Trash" })
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| actions::trash_selected(s))
                .build(k)
                .key("trash-button"),
        )
}
