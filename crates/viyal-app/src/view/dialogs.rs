//! Dialogs and notes: export, the Iconify browser, saving a smart collection, emptying the
//! Trash, Quick Look, and the corner notes.

use rune::{El, SurfaceFit, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, Dialog, Kit, Progress as ProgressBar, TextInput, Toast, ToastRegion};

use crate::actions;
use crate::state::{IconifyPhase, Modal, State};

fn close(s: &mut State) {
    s.modal = None;
}

fn actions_row(children: impl IntoIterator<Item = El>) -> El {
    row().w_full().padding(16.0).gap(8.0).justify_end().children(children)
}

pub fn dialogs(s: &State, k: &Kit, layer: &mut Vec<El>) {
    match &s.modal {
        Some(Modal::Export(_)) => export(s, k, layer),
        Some(Modal::Iconify(_)) => iconify(s, k, layer),
        Some(Modal::NewSmart(_)) => new_smart(s, k, layer),
        Some(Modal::EmptyTrash) => empty_trash(s, k, layer),
        Some(Modal::QuickLook) => quick_look(s, k, layer),
        None => {}
    }
    notes(s, k, layer);
}

fn export(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(Modal::Export(f)) = &s.modal else { return };
    let n = s.selected.len();
    fn form(s: &mut State) -> Option<&mut crate::state::ExportForm> {
        if let Some(Modal::Export(f)) = &mut s.modal { Some(f) } else { None }
    }
    let formats = row()
        .gap(16.0)
        .child(Checkbox::new(f.svg).label("SVG").on_toggle(|s: &mut State| { if let Some(f) = form(s) { f.svg = !f.svg } }).build(k).key("ex-svg"))
        .child(Checkbox::new(f.png).label("PNG").on_toggle(|s: &mut State| { if let Some(f) = form(s) { f.png = !f.png } }).build(k).key("ex-png"));
    let mut body = col().w_full().padding(16.0).gap(12.0).child(formats);
    if f.png {
        let scales = row().gap(16.0).children((0..3).map(|i| {
            Checkbox::new(f.scales[i])
                .label(format!("@{}x", i + 1))
                .on_toggle(move |s: &mut State| {
                    if let Some(f) = form(s) {
                        f.scales[i] = !f.scales[i];
                    }
                })
                .build(k)
                .key(format!("ex-scale-{i}"))
        }));
        body = body.child(scales).child(field(k, "Size in Pixels", TextInput::new(&f.size).width(Some(80.0)).on_edit(|s: &mut State| &mut form(s).expect("export form").size).build(k).key("ex-size")));
    }
    body = body
        .child(field(
            k,
            "Color",
            TextInput::new(&f.color).placeholder("Keep Colors").width(Some(160.0)).on_edit(|s: &mut State| &mut form(s).expect("export form").color).build(k).key("ex-color"),
        ))
        .child(field(
            k,
            "File Name",
            TextInput::new(&f.pattern).width(Some(200.0)).on_edit(|s: &mut State| &mut form(s).expect("export form").pattern).build(k).key("ex-pattern"),
        ));
    let go = Button::new(if f.busy { "Exporting…" } else { "Export" }).disabled(f.busy).on_press(actions::run_export).build(k).key("ex-go");
    Dialog::new("export-dialog", if n == 1 { "Export 1 Icon".to_string() } else { format!("Export {n} Icons") })
        .width(420.0)
        .fit()
        .open(true)
        .on_close(close)
        .child(body)
        .child(actions_row([Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(close).build(k).key("ex-cancel"), go]))
        .build(k, layer);
}

fn field(k: &Kit, label: &str, input: El) -> El {
    row().w_full().gap(12.0).center_y().justify_between().child(text(label).font(k.ty.ui).color(k.c.text_muted)).child(input)
}

fn iconify(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(Modal::Iconify(f)) = &s.modal else { return };
    let search = TextInput::new(&f.search)
        .placeholder("Search Sets")
        .label("Search Sets")
        .leading_icon(&rune_kit::glyphs::SEARCH)
        .width(None)
        .on_edit(|s: &mut State| match &mut s.modal {
            Some(Modal::Iconify(f)) => &mut f.search,
            _ => unreachable!("the Iconify dialog is open"),
        })
        .build(k)
        .key("iconify-search");
    let query = f.search.text.trim().to_lowercase();
    let installed: std::collections::HashMap<&str, Option<&str>> =
        s.sets.iter().filter_map(|x| x.iconify_prefix.as_deref().map(|p| (p, x.version.as_deref()))).collect();
    let list: Vec<&viyal_iconify::Collection> = f
        .sets
        .iter()
        .filter(|c| query.is_empty() || c.name.to_lowercase().contains(&query) || c.prefix.contains(&query) || c.category.as_deref().is_some_and(|x| x.to_lowercase().contains(&query)))
        .take(400)
        .collect();
    let body: El = match &f.phase {
        IconifyPhase::Loading if f.sets.is_empty() => col().w_full().h(360.0).center().child(text("Loading Sets…").font(k.ty.small).color(k.c.text_muted)),
        IconifyPhase::Failed(e) => col()
            .w_full()
            .h(360.0)
            .center()
            .gap(8.0)
            .child(text("Couldn't Reach Iconify").font(k.ty.body_medium).color(k.c.text_base))
            .child(text(e.clone()).font(k.ty.small).color(k.c.text_muted).wrap().max_w(360.0))
            .child(Button::new("Try Again").on_press(|s: &mut State| actions::open_iconify(s)).build(k).key("iconify-retry")),
        _ => col().key("iconify-list").w_full().h(360.0).scroll(rune::ScrollSpec::default()).children(list.into_iter().map(|c| {
            let prefix = c.prefix.clone();
            let name = c.name.clone();
            let is_installed = installed.contains_key(c.prefix.as_str());
            let busy = f.installing.as_ref().map(|(p, pr)| (p == &c.prefix, *pr));
            let action: El = match busy {
                Some((true, pr)) => {
                    let frac = if pr.total == 0 { 0.0 } else { pr.done as f32 / pr.total as f32 };
                    col().w(96.0).child(ProgressBar::new(Some(frac)).build(k))
                }
                _ => Button::new(if is_installed { "Update" } else { "Add" })
                    .variant(if is_installed { ButtonVariant::Ghost } else { ButtonVariant::Neutral })
                    .disabled(busy.is_some())
                    .on_press(move |s: &mut State| actions::install_iconify(s, prefix.clone(), name.clone()))
                    .build(k),
            };
            let detail = format!("{} icons · {}", c.total, if c.license.title.is_empty() { "Unknown license" } else { c.license.title.as_str() });
            row()
                .key(format!("iconify-{}", c.prefix))
                .w_full()
                .px(16.0)
                .py(8.0)
                .gap(12.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(c.name.as_str()).font(k.ty.ui_medium).color(k.c.text_base).truncate())
                        .child(text(detail).font(k.ty.small).color(k.c.text_muted).truncate()),
                )
                .child(action)
        })),
    };
    Dialog::new("iconify-dialog", "Iconify")
        .width(520.0)
        .fit()
        .open(true)
        .on_close(close)
        .child(col().w_full().padding(16.0).gap(8.0).child(search))
        .child(body)
        .child(actions_row([Button::new("Done").variant(ButtonVariant::Ghost).on_press(close).build(k).key("iconify-done")]))
        .build(k, layer);
}

fn new_smart(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(Modal::NewSmart(edit)) = &s.modal else { return };
    let save = |s: &mut State| {
        if let Some(Modal::NewSmart(edit)) = &s.modal {
            let name = edit.text.clone();
            actions::save_smart(s, name);
        }
    };
    let input = TextInput::new(edit)
        .placeholder("Name")
        .label("Name")
        .width(None)
        .on_edit(|s: &mut State| match &mut s.modal {
            Some(Modal::NewSmart(e)) => e,
            _ => unreachable!("the collection dialog is open"),
        })
        .on_action(move |s: &mut State, _| save(s))
        .build(k)
        .key("smart-name");
    Dialog::new("smart-dialog", "Save as Collection")
        .width(360.0)
        .fit()
        .open(true)
        .on_close(close)
        .child(col().w_full().padding(16.0).child(input))
        .child(actions_row([
            Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(close).build(k).key("smart-cancel"),
            Button::new("Save").disabled(edit.text.trim().is_empty()).on_press(move |s: &mut State| save(s)).build(k).key("smart-save"),
        ]))
        .build(k, layer);
}

fn empty_trash(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let n = s.totals.trash;
    Dialog::new("trash-dialog", "Empty Trash?")
        .description(if n == 1 { "1 icon will be deleted for good.".to_string() } else { format!("{n} icons will be deleted for good.") })
        .width(380.0)
        .fit()
        .open(true)
        .on_close(close)
        .child(actions_row([
            Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(close).build(k).key("trash-cancel"),
            Button::new("Empty Trash")
                .variant(ButtonVariant::Danger)
                .on_press(|s: &mut State| {
                    s.modal = None;
                    actions::empty_trash(s);
                })
                .build(k)
                .key("trash-confirm"),
        ]))
        .build(k, layer);
}

fn quick_look(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(t) = s.single().and_then(|id| s.index_of.get(&id)).map(|&i| &s.tiles[i]) else { return };
    let mut img = el().size(320.0, 320.0);
    if let Some(px) = s.thumb(t, 320.0) {
        img = img.pixels_fit(&px, SurfaceFit::Fit);
        if t.mono {
            img = img.pixels_tint(k.c.text_base);
        }
    }
    Dialog::new("quick-look", t.name.as_str())
        .width(420.0)
        .fit()
        .open(true)
        .on_close(close)
        .child(col().w_full().h(380.0).center().child(img))
        .build(k, layer);
}

fn notes(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let mut region = ToastRegion::new();
    if let Some(p) = s.importing {
        let frac = if p.total == 0 { 0.0 } else { p.done as f32 / p.total as f32 };
        region = region.toast(still(Toast::new("importing", format!("Importing {} of {}", p.done.min(p.total), p.total)).progress(frac).build(k).key("importing")));
    }
    for n in &s.notes {
        let id = n.id;
        let mut t = Toast::new(format!("note-{id}"), n.title.as_str()).closable().on_close(move |s: &mut State| s.notes.retain(|x| x.id != id));
        if let Some(body) = &n.body {
            t = t.description(body.as_str());
        }
        if n.undo {
            t = t.action(k, "Undo", false, move |s: &mut State, _| {
                s.notes.retain(|x| x.id != id);
                actions::undo(s);
            });
        }
        region = region.toast(still(t.build(k).key(format!("note-{id}"))));
    }
    layer.push(region.build(k));
}

/// Takes the kit's slide-in off a toast: it appears and goes at once.
fn still(toast: El) -> El {
    toast.transition(rune::Transition::none()).motion(rune::Spring::NONE)
}
