//! End-to-end tests: the real app, headless, driven by clicks and keys.

use std::path::PathBuf;

use rune::{Env, Key, KeyEvent, Mods, Runtime};
use viyal_core::{ImportTarget, Library, Scope};

use crate::state::{Modal, State};

const SIZE: (f32, f32) = (1180.0, 760.0);

/// A fresh library with `count` generated icons, opened by the app.
fn app_with(count: usize) -> (tempfile::TempDir, Runtime<State>) {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().join("Library.viyal");
    if count > 0 {
        let src = dir.path().join("src");
        std::fs::create_dir_all(&src).expect("src");
        viyal_core::fixtures::write_folder(&src, count).expect("fixtures");
        let lib = Library::open(&root).expect("library");
        let paths: Vec<PathBuf> = std::fs::read_dir(&src).expect("src").filter_map(|e| e.ok().map(|e| e.path())).collect();
        lib.import(&viyal_core::collect_paths(&paths), &ImportTarget::default(), &mut |_| {}).expect("import");
    }
    let mut rt = crate::app().init(move || crate::inline_state(root)).headless_runtime(SIZE, Env::new(false, 1.0));
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    (dir, rt)
}

fn key(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(1.0 / 60.0);
}

fn cmd(c: char) -> (Key, Mods) {
    (Key::Command(c), Mods { cmd: true, ..Mods::default() })
}

/// Changes state the way a handler would, so the next frame rebuilds.
fn act(rt: &mut Runtime<State>, f: impl FnOnce(&mut State)) {
    rt.update(|s, _| f(s));
    rt.frame(1.0 / 60.0);
}

fn click(rt: &mut Runtime<State>, key: &str) {
    rt.click(key);
    rt.frame(1.0 / 60.0);
}

#[test]
fn shows_the_library_and_mounts_only_visible_tiles() {
    let (_dir, rt) = app_with(600);
    assert_eq!(rt.state.tiles.len(), 600);
    assert_eq!(rt.state.totals.all, 600);
    assert!(rt.find("side-all").is_some());
    let first = rt.state.tile_keys[0].clone();
    assert!(rt.find(&first).is_some(), "first tile is on screen");
    let last = rt.state.tile_keys[599].clone();
    assert!(rt.find(&last).is_none(), "far tiles aren't built");
}

#[test]
fn clicking_selects_and_the_inspector_shows_the_icon() {
    let (_dir, mut rt) = app_with(40);
    let k0 = rt.state.tile_keys[0].clone();
    let k3 = rt.state.tile_keys[3].clone();
    click(&mut rt, &k0);
    assert_eq!(rt.state.selected.len(), 1);
    let name = rt.state.tiles[0].name.clone();
    assert_eq!(rt.state.detail.as_ref().map(|d| d.icon.name.clone()), Some(name.clone()));
    assert_eq!(rt.state.name_edit.text, name);
    assert!(rt.find("name-field").is_some());

    // Shift-click extends the range from the first tile.
    act(&mut rt, |s| {
        s.anchor = Some(0);
        crate::actions::press_tile(s, 3, Mods { shift: true, ..Mods::default() });
    });
    assert_eq!(rt.state.selected.len(), 4);
    let _ = k3;

    let (k, m) = cmd('a');
    key(&mut rt, k, m);
    assert_eq!(rt.state.selected.len(), 40);
    key(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.selected.is_empty());
}

#[test]
fn arrow_keys_move_through_the_grid() {
    let (_dir, mut rt) = app_with(60);
    key(&mut rt, Key::Right, Mods::default());
    assert_eq!(rt.state.cursor, Some(0));
    key(&mut rt, Key::Right, Mods::default());
    assert_eq!(rt.state.cursor, Some(1));
    let cols = crate::actions::columns(&rt.state);
    assert!(cols > 1, "the grid has several columns at this width, got {cols}");
    key(&mut rt, Key::Down, Mods::default());
    assert_eq!(rt.state.cursor, Some(1 + cols));
    key(&mut rt, Key::Right, Mods { shift: true, ..Mods::default() });
    assert_eq!(rt.state.selected.len(), 2);
}

#[test]
fn search_finds_by_name_typo_and_synonym() {
    let (_dir, mut rt) = app_with(300);
    act(&mut rt, |s| {
        s.search = rune::TextEdit::new("arow");
        crate::actions::search_changed(s);
    });
    assert!(!rt.state.tiles.is_empty());
    assert!(rt.state.tiles.iter().any(|t| t.name.contains("arrow")));

    act(&mut rt, |s| {
        s.search = rune::TextEdit::new("zzzzqqq");
        crate::actions::search_changed(s);
    });
    assert!(rt.state.tiles.is_empty());
    assert!(rt.find("grid-empty").is_some());
}

#[test]
fn copy_puts_optimized_svg_on_the_clipboard() {
    let (_dir, mut rt) = app_with(10);
    let k0 = rt.state.tile_keys[0].clone();
    click(&mut rt, &k0);
    let (k, m) = cmd('c');
    key(&mut rt, k, m);
    let copied = rt.take_copy_request().expect("a copy");
    let text = copied.content().text().to_string();
    assert!(text.starts_with("<svg"), "{text}");

    let (k, mut m) = cmd('c');
    m.shift = true;
    key(&mut rt, k, m);
    let jsx = rt.take_copy_request().expect("a JSX copy");
    assert!(jsx.content().text().contains("{...props}"));
    // Copying counts as use.
    assert_eq!(rt.state.totals.recent, 1);
}

#[test]
fn trash_and_undo_from_the_keyboard() {
    let (_dir, mut rt) = app_with(20);
    let k0 = rt.state.tile_keys[0].clone();
    click(&mut rt, &k0);
    key(&mut rt, Key::Backspace, Mods { cmd: true, ..Mods::default() });
    assert_eq!(rt.state.tiles.len(), 19);
    assert_eq!(rt.state.totals.trash, 1);
    assert!(rt.state.notes.iter().any(|n| n.undo), "a note offers Undo");
    let (k, m) = cmd('z');
    key(&mut rt, k, m);
    assert_eq!(rt.state.tiles.len(), 20);
    assert_eq!(rt.state.totals.trash, 0);
    let (k, mut m) = cmd('z');
    m.shift = true;
    key(&mut rt, k, m);
    assert_eq!(rt.state.totals.trash, 1);
}

#[test]
fn dropping_files_imports_them_and_paste_adds_an_icon() {
    let (dir, mut rt) = app_with(0);
    assert!(rt.find("grid-empty").is_some());
    let drop = dir.path().join("drop");
    std::fs::create_dir_all(&drop).expect("drop");
    viyal_core::fixtures::write_folder(&drop, 5).expect("svgs");
    rt.drop_files(vec![drop], rt.find("grid"));
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.totals.all, 5);
    assert_eq!(rt.state.sets.len(), 1, "a dropped folder becomes a set");

    rt.paste(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M2 2h20v20H2z"/></svg>"#);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.totals.all, 6);
    assert!(rt.state.tiles.iter().any(|t| t.name == "Pasted icon"));
}

#[test]
fn import_icons_in_the_sidebar_opens_the_file_picker() {
    let (dir, mut rt) = app_with(0);
    let drop = dir.path().join("picked");
    std::fs::create_dir_all(&drop).expect("picked");
    viyal_core::fixtures::write_folder(&drop, 3).expect("svgs");
    click(&mut rt, "side-import");
    assert!(rt.file_dialog().is_some(), "the picker opens");
    assert!(rt.file_dialog_multiple(), "several files at once");
    rt.resolve_file_dialog_files(Some(vec![drop])).expect("answer");
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.totals.all, 3);

    click(&mut rt, "side-iconify");
    assert!(matches!(rt.state.modal, Some(crate::state::Modal::Iconify(_))));
}

#[test]
fn groups_tags_and_smart_collections() {
    let (_dir, mut rt) = app_with(30);
    click(&mut rt, "side-new-group");
    assert_eq!(rt.state.groups.len(), 1);
    assert!(rt.state.renaming.is_some(), "a new group starts renaming");
    act(&mut rt, |s| {
        s.rename_edit = rune::TextEdit::new("Brand");
        crate::actions::commit_rename(s);
    });
    assert_eq!(rt.state.groups[0].name, "Brand");

    let gid = rt.state.groups[0].id;
    let ids: Vec<_> = rt.state.tiles[..3].iter().map(|t| t.id).collect();
    act(&mut rt, |s| {
        crate::actions::apply(s, viyal_core::Change::AddToGroup(gid, ids.clone()));
        crate::actions::add_tag_named(s, "brand".into(), ids);
    });
    click(&mut rt, &format!("side-group-{gid}"));
    assert_eq!(rt.state.scope, Scope::Group(gid));
    assert_eq!(rt.state.tiles.len(), 3);

    let tag = rt.state.tags.iter().find(|t| t.name == "brand").map(|t| t.id).expect("tag");
    click(&mut rt, &format!("side-tag-{tag}"));
    assert_eq!(rt.state.tiles.len(), 3);

    click(&mut rt, "side-all");
    act(&mut rt, |s| {
        s.filter.styles.push(viyal_core::Style::Fill);
        crate::actions::save_smart(s, "Filled".into());
    });
    assert_eq!(rt.state.smart.len(), 1);
    assert!(matches!(rt.state.scope, Scope::Smart(_)));
    assert!(!rt.state.tiles.is_empty());
    assert!(rt.state.filter.is_empty(), "the collection holds the filter now");
}

#[test]
fn filter_popover_and_dialogs_open_and_close() {
    let (_dir, mut rt) = app_with(20);
    click(&mut rt, "filter-button");
    assert!(rt.state.filter_open);
    assert!(rt.find("f-stroke").is_some());
    click(&mut rt, "f-stroke");
    assert_eq!(rt.state.filter.styles, vec![viyal_core::Style::Stroke]);
    assert!(rt.state.tiles.len() < 20);

    let k0 = rt.state.tile_keys[0].clone();
    act(&mut rt, |s| s.filter_open = false);
    click(&mut rt, &k0);
    let (k, m) = cmd('e');
    key(&mut rt, k, m);
    assert!(matches!(rt.state.modal, Some(Modal::Export(_))));
    assert!(rt.find("ex-go").is_some());
    key(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.modal.is_none());
}

#[test]
fn export_writes_files() {
    let (dir, mut rt) = app_with(4);
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).expect("out");
    let ids: Vec<_> = rt.state.tiles.iter().map(|t| t.id).collect();
    let options = viyal_export::ExportOptions { svg: true, png: true, scales: vec![1, 2], ..Default::default() };
    crate::actions::export_to(&mut rt.state, ids, out.clone(), options);
    let files = std::fs::read_dir(&out).expect("out").count();
    assert_eq!(files, 4 * 3, "an SVG plus PNGs at 1x and 2x for each icon");
}

#[test]
fn iconify_installs_a_set_from_a_server() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    std::thread::spawn(move || {
        for stream in listener.incoming().take(3) {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = if req.starts_with("GET /collection?") {
                r#"{"prefix":"demo","uncategorized":["star","heart"],"categories":{"Shapes":["star"]}}"#.to_string()
            } else {
                r#"{"prefix":"demo","lastModified":42,"width":24,"height":24,"icons":{"star":{"body":"<path d='M12 2l3 7h7l-6 4 2 7-6-4-6 4 2-7-6-4h7z'/>"},"heart":{"body":"<path d='M12 21C5 15 2 11 2 7a5 5 0 0 1 10 0 5 5 0 0 1 10 0c0 4-3 8-10 14z'/>"}}}"#.to_string()
            };
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
        }
    });
    let (_dir, mut rt) = app_with(0);
    let client = viyal_iconify::Client::new(base, None);
    let download = client.fetch_set("demo", &mut |_, _| {}).expect("download");
    rt.state.modal = Some(Modal::Iconify(crate::fixtures::iconify_form()));
    let icons: Vec<viyal_core::SetIcon> = download
        .icons
        .iter()
        .map(|i| viyal_core::SetIcon { name: i.name.clone(), svg: i.svg.clone(), categories: download.categories.get(&i.name).cloned().unwrap_or_default() })
        .collect();
    let lib = Library::open(rt.state.root.clone().expect("root")).expect("library");
    let (set, report) = lib.install_set("demo", "Demo", download.version.as_deref(), &icons, &mut |_| {}).expect("install");
    assert_eq!(report.added, 2);
    act(&mut rt, crate::actions::refresh);
    assert!(rt.state.sets.iter().any(|s| s.id == set && s.iconify_prefix.as_deref() == Some("demo")));
    // Its category is now a search word for it.
    act(&mut rt, |s| {
        s.search = rune::TextEdit::new("shapes");
        crate::actions::search_changed(s);
    });
    assert_eq!(rt.state.tiles.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), vec!["star"]);
}

#[test]
fn every_scene_renders() {
    for (name, scene) in crate::SCENES {
        let mut rt = crate::app()
            .init(|| State::new(crate::db::Db::Closed { reason: String::new() }, crate::db::Inbox::default()))
            .headless_runtime(SIZE, Env::new(true, 1.0));
        scene(&mut rt.state);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("shell").is_some(), "scene {name} renders the window");
    }
}

/// Search stays under 50 ms on a 50,000-icon library. Slow to set up the first time, so run it
/// on purpose: `cargo test --release -p viyal-app -- --ignored search_is_fast`.
#[test]
#[ignore]
fn search_is_fast_on_50k_icons() {
    let lib = Library::open(crate::fixtures::library(50_000)).expect("library");
    for text in ["arrow", "arow", "bell plus", "zzzz", "a"] {
        let filter = viyal_core::Filter { text: text.into(), ..Default::default() };
        lib.query_tiles(Scope::All, &filter).expect("warm");
        let start = std::time::Instant::now();
        let n = lib.query_tiles(Scope::All, &filter).expect("query").len();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        println!("{text:>10}: {n:>6} results in {ms:.1} ms");
        assert!(ms < 50.0, "searching {text:?} took {ms:.1} ms");
    }
    let start = std::time::Instant::now();
    let all = lib.query_tiles(Scope::All, &viyal_core::Filter::default()).expect("all").len();
    println!("       all: {all:>6} tiles in {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
}

/// Frames until nothing moves: a press highlight fades in a few, a slide or spring takes many more.
fn frames_to_rest(rt: &mut Runtime<State>) -> usize {
    let mut n = 0;
    while rt.animating() && n < 240 {
        rt.frame(1.0 / 60.0);
        n += 1;
    }
    n
}

#[test]
fn nothing_animates() {
    let (_dir, mut rt) = app_with(30);
    let mut steps = Vec::new();
    click(&mut rt, "inspector-toggle");
    steps.push(("hide inspector", frames_to_rest(&mut rt)));
    click(&mut rt, "inspector-toggle");
    steps.push(("show inspector", frames_to_rest(&mut rt)));
    let k0 = rt.state.tile_keys[0].clone();
    click(&mut rt, &k0);
    steps.push(("select tile", frames_to_rest(&mut rt)));
    let (k, m) = cmd('e');
    key(&mut rt, k, m);
    steps.push(("open export", frames_to_rest(&mut rt)));
    key(&mut rt, Key::Escape, Mods::default());
    steps.push(("close export", frames_to_rest(&mut rt)));
    click(&mut rt, "filter-button");
    steps.push(("open filters", frames_to_rest(&mut rt)));
    act(&mut rt, |s| s.filter_open = false);
    steps.push(("close filters", frames_to_rest(&mut rt)));
    let set = rt.state.sets[0].id;
    click(&mut rt, &format!("side-set-{set}"));
    steps.push(("switch set", frames_to_rest(&mut rt)));
    key(&mut rt, Key::Backspace, Mods { cmd: true, ..Mods::default() });
    steps.push(("trash with toast", frames_to_rest(&mut rt)));
    println!("{steps:?}");
    for (what, n) in steps {
        assert!(n <= 8, "{what} kept moving for {n} frames");
    }
}
