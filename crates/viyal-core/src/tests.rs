use std::time::Instant;

use super::*;

fn temp_lib() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path().join("Library.viyal")).unwrap();
    (dir, lib)
}

fn import_svg(lib: &Library, name: &str, svg: &str, target: &ImportTarget) -> IconId {
    let report = lib.import(&[ImportItem::bytes(name, svg.as_bytes().to_vec())], target, &mut |_| {}).unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    report.icon_ids[0]
}

const PLAIN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 4h16v16H4z"/></svg>"#;

fn svg_variant(i: usize) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M{i} 4h16v16H4z"/></svg>"#)
}

#[test]
fn import_folder_makes_sets_and_groups_and_dedupes() {
    let (dir, lib) = temp_lib();
    let src = dir.path().join("Lucide");
    std::fs::create_dir_all(src.join("arrows/small")).unwrap();
    std::fs::write(src.join("trash.svg"), svg_variant(1)).unwrap();
    std::fs::write(src.join("arrows/arrow-right.svg"), svg_variant(2)).unwrap();
    std::fs::write(src.join("arrows/small/arrow-left.svg"), svg_variant(3)).unwrap();
    std::fs::write(src.join("notes.txt"), "skip me").unwrap();
    std::fs::write(src.join(".hidden.svg"), svg_variant(4)).unwrap();

    let items = collect_paths(std::slice::from_ref(&src));
    assert_eq!(items.len(), 3);
    let report = lib.import(&items, &ImportTarget::default(), &mut |_| {}).unwrap();
    assert_eq!((report.added, report.duplicates, report.sets_created.len()), (3, 0, 1));

    let sets = lib.sets().unwrap();
    assert_eq!(sets.len(), 1);
    assert_eq!((sets[0].name.as_str(), sets[0].count), ("Lucide", 3));
    let groups = lib.groups().unwrap();
    let arrows = groups.iter().find(|g| g.name == "arrows").unwrap();
    let small = groups.iter().find(|g| g.name == "small").unwrap();
    assert_eq!(small.parent_id, Some(arrows.id));
    // A parent group shows icons from its subgroups too.
    assert_eq!(lib.query(Scope::Group(arrows.id), &Filter::default()).unwrap().len(), 2);
    assert_eq!(lib.query(Scope::Group(small.id), &Filter::default()).unwrap().len(), 1);

    let again = lib.import(&collect_paths(&[src]), &ImportTarget::default(), &mut |_| {}).unwrap();
    assert_eq!((again.added, again.duplicates), (0, 3));
    assert_eq!(lib.totals().unwrap().all, 3);
    assert_eq!(lib.sets().unwrap().len(), 1, "reimport reuses the set");
}

#[test]
fn same_content_in_two_sets_is_stored_once() {
    let (_dir, lib) = temp_lib();
    let a = lib.create_set("A").unwrap();
    let b = lib.create_set("B").unwrap();
    let ia = import_svg(&lib, "box", PLAIN, &ImportTarget { set: Some(a), group: None });
    let ib = import_svg(&lib, "box", PLAIN, &ImportTarget { set: Some(b), group: None });
    assert_ne!(ia, ib);
    let (x, y) = (lib.icon(ia).unwrap(), lib.icon(ib).unwrap());
    assert_eq!(lib.export_path(&x), lib.export_path(&y));
    let files = std::fs::read_dir(lib.root().join("originals").join(&x.hash[..2])).unwrap().count();
    assert_eq!(files, 1);
}

#[test]
fn originals_stay_byte_for_byte_and_scripts_are_stripped() {
    let (_dir, lib) = temp_lib();
    let evil = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><script>alert(1)</script><path onclick="x()" d="M4 4h16v16H4z"/></svg>"#;
    let id = import_svg(&lib, "evil", evil, &ImportTarget::default());
    let icon = lib.icon(id).unwrap();
    assert_eq!(std::fs::read_to_string(lib.original_path(&icon)).unwrap(), evil);
    let optimized = lib.svg_text(&icon).unwrap().unwrap();
    assert!(!optimized.contains("script") && !optimized.contains("onclick"), "{optimized}");
    let a = viyal_svg::rasterize(evil.as_bytes(), 64).unwrap();
    let b = viyal_svg::rasterize(optimized.as_bytes(), 64).unwrap();
    assert!(viyal_svg::mean_abs_diff(&a, &b).unwrap() < 0.5);
    assert!(lib.thumb_path(&icon).exists());
}

#[test]
fn bad_files_are_reported_not_fatal() {
    let (_dir, lib) = temp_lib();
    let items = vec![
        ImportItem::bytes("good", PLAIN.as_bytes().to_vec()),
        ImportItem::bytes("text", b"hello".to_vec()),
        ImportItem::bytes("huge", vec![b' '; viyal_svg::MAX_ICON_BYTES + 1]),
    ];
    let r = lib.import(&items, &ImportTarget::default(), &mut |_| {}).unwrap();
    assert_eq!(r.added, 1);
    assert_eq!(r.failed.len(), 2);
}

#[test]
fn png_icons_import_with_size_and_thumbnail() {
    let (_dir, lib) = temp_lib();
    let png = viyal_svg::thumbnail_png(PLAIN.as_bytes(), true, 48).unwrap();
    let r = lib.import(&[ImportItem::bytes("square", png)], &ImportTarget::default(), &mut |_| {}).unwrap();
    let icon = lib.icon(r.icon_ids[0]).unwrap();
    assert_eq!((icon.kind, icon.width, icon.height), (Kind::Png, 48.0, 48.0));
    assert!(lib.thumb_path(&icon).exists());
    assert_eq!(lib.export_path(&icon), lib.original_path(&icon));
}

#[test]
fn search_by_name_prefix_tag_synonym_and_typo() {
    let (_dir, lib) = temp_lib();
    let t = ImportTarget::default();
    let trash = import_svg(&lib, "trash", &svg_variant(1), &t);
    let arrow = import_svg(&lib, "arrow right", &svg_variant(2), &t);
    let house = import_svg(&lib, "house", &svg_variant(3), &t);
    let q = |text: &str| lib.query(Scope::All, &Filter { text: text.into(), ..Filter::default() }).unwrap();

    assert_eq!(q("arrow"), vec![arrow]);
    assert_eq!(q("arr"), vec![arrow], "prefix");
    assert_eq!(q("right arrow"), vec![arrow], "any word order");
    assert_eq!(q("delete"), vec![trash], "synonym");
    assert_eq!(q("arow"), vec![arrow], "typo");
    assert!(q("zebra").is_empty());
    assert!(q("--").is_empty());

    let tag = lib.tag_id("navigation").unwrap();
    lib.add_tag(tag, &[house]).unwrap();
    assert_eq!(q("navig"), vec![house], "tags are searchable");
}

#[test]
fn filters_combine() {
    let (_dir, lib) = temp_lib();
    let a = lib.create_set("A").unwrap();
    let b = lib.create_set("B").unwrap();
    let stroke = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor"><path d="M4 4h16"/></svg>"#;
    let s1 = import_svg(&lib, "line one", stroke, &ImportTarget { set: Some(a), group: None });
    let _f1 = import_svg(&lib, "line two", PLAIN, &ImportTarget { set: Some(a), group: None });
    let _s2 = import_svg(&lib, "line three", &stroke.replace("M4", "M5"), &ImportTarget { set: Some(b), group: None });
    let f = Filter { text: "line".into(), sets: vec![a], styles: vec![Style::Stroke], kinds: vec![Kind::Svg], size: SizeRange::Medium, ..Filter::default() };
    assert_eq!(lib.query(Scope::All, &f).unwrap(), vec![s1]);
    assert_eq!(f.active_count(), 4);
    let big = Filter { size: SizeRange::Large, ..Filter::default() };
    assert!(lib.query(Scope::All, &big).unwrap().is_empty());
}

#[test]
fn organization_persists_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Library.viyal");
    let (icon, group, child, tag, smart) = {
        let lib = Library::open(&root).unwrap();
        let icon = import_svg(&lib, "star", PLAIN, &ImportTarget::default());
        let group = lib.create_group(None, "Favourites").unwrap();
        let child = lib.create_group(Some(group), "Gold").unwrap();
        lib.add_to_group(child, &[icon]).unwrap();
        let tag = lib.tag_id("shiny").unwrap();
        lib.add_tag(tag, &[icon]).unwrap();
        let smart = lib.create_smart_collection("Shiny stars", &Filter { text: "star".into(), tags: vec![tag], ..Filter::default() }).unwrap();
        lib.rename_icon(icon, "gold star").unwrap();
        lib.set_notes(icon, "From the 2026 pack").unwrap();
        (icon, group, child, tag, smart)
    };
    let lib = Library::open(&root).unwrap();
    assert_eq!(lib.icon(icon).unwrap().name, "gold star");
    assert_eq!(lib.icon(icon).unwrap().notes, "From the 2026 pack");
    assert_eq!(lib.icon_tags(icon).unwrap(), vec!["shiny"]);
    assert_eq!(lib.query(Scope::Group(group), &Filter::default()).unwrap(), vec![icon]);
    assert_eq!(lib.query(Scope::Group(child), &Filter::default()).unwrap(), vec![icon]);
    assert_eq!(lib.query(Scope::Tag(tag), &Filter::default()).unwrap(), vec![icon]);
    assert_eq!(lib.query(Scope::Smart(smart), &Filter::default()).unwrap(), vec![icon]);
    assert_eq!(lib.smart_collections().unwrap()[0].name, "Shiny stars");
}

#[test]
fn groups_reorder_and_refuse_cycles() {
    let (_dir, lib) = temp_lib();
    let a = lib.create_group(None, "A").unwrap();
    let b = lib.create_group(None, "B").unwrap();
    let c = lib.create_group(Some(a), "C").unwrap();
    lib.move_group(b, None, 0).unwrap();
    let top: Vec<_> = lib.groups().unwrap().into_iter().filter(|g| g.parent_id.is_none()).map(|g| g.name).collect();
    assert_eq!(top, vec!["B", "A"]);
    assert!(lib.move_group(a, Some(c), 0).is_err());
    lib.delete_group(a).unwrap();
    assert!(lib.groups().unwrap().iter().all(|g| g.id != c), "subgroups go with their parent");
}

#[test]
fn bulk_edits_on_a_thousand_icons_and_undo() {
    let (_dir, lib) = temp_lib();
    let items: Vec<_> = (0..1000).map(|i| ImportItem::bytes(format!("icon {i}"), svg_variant(i).into_bytes())).collect();
    let ids = lib.import(&items, &ImportTarget::default(), &mut |_| {}).unwrap().icon_ids;
    assert_eq!(ids.len(), 1000);
    let set = lib.create_set("Moved").unwrap();
    let group = lib.create_group(None, "Bulk").unwrap();
    let tag = lib.tag_id("bulk").unwrap();

    let started = Instant::now();
    let undo_tag = Change::AddTag(tag, ids.clone()).apply(&lib).unwrap();
    let undo_move = Change::MoveSets(ids.iter().map(|&i| (i, Some(set))).collect()).apply(&lib).unwrap();
    let undo_group = Change::AddToGroup(group, ids.clone()).apply(&lib).unwrap();
    assert!(started.elapsed().as_secs_f32() < 5.0);
    assert_eq!(lib.query(Scope::Tag(tag), &Filter::default()).unwrap().len(), 1000);
    assert_eq!(lib.query(Scope::Set(set), &Filter::default()).unwrap().len(), 1000);
    assert_eq!(lib.query(Scope::Group(group), &Filter::default()).unwrap().len(), 1000);

    let undo_trash = Change::Trash(ids.clone()).apply(&lib).unwrap();
    assert_eq!(lib.totals().unwrap(), Totals { all: 0, recent: 0, trash: 1000 });
    assert!(lib.query(Scope::Tag(tag), &Filter::default()).unwrap().is_empty(), "trashed icons leave tags");
    assert!(lib.query(Scope::Group(group), &Filter::default()).unwrap().is_empty(), "and groups");
    undo_trash.apply(&lib).unwrap();
    assert_eq!(lib.query(Scope::Group(group), &Filter::default()).unwrap().len(), 1000, "undo brings them back");

    undo_group.apply(&lib).unwrap();
    undo_move.apply(&lib).unwrap();
    undo_tag.apply(&lib).unwrap();
    assert!(lib.query(Scope::Tag(tag), &Filter::default()).unwrap().is_empty());
    assert!(lib.query(Scope::Set(set), &Filter::default()).unwrap().is_empty());
}

#[test]
fn empty_trash_removes_unshared_files() {
    let (_dir, lib) = temp_lib();
    let id = import_svg(&lib, "gone", PLAIN, &ImportTarget::default());
    let icon = lib.icon(id).unwrap();
    lib.trash(&[id]).unwrap();
    assert_eq!(lib.empty_trash().unwrap(), 1);
    assert!(!lib.original_path(&icon).exists());
    assert!(matches!(lib.icon(id), Err(Error::NotFound)));
}

#[test]
fn recent_lists_used_icons_newest_first() {
    let (_dir, lib) = temp_lib();
    let a = import_svg(&lib, "a", &svg_variant(1), &ImportTarget::default());
    let b = import_svg(&lib, "b", &svg_variant(2), &ImportTarget::default());
    lib.touch(&[a]).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    lib.touch(&[b]).unwrap();
    assert_eq!(lib.query(Scope::Recent, &Filter::default()).unwrap(), vec![b, a]);
}

#[test]
fn iconify_updates_keep_tags_and_groups() {
    let (_dir, lib) = temp_lib();
    let set = lib.iconify_set("lucide", "Lucide", Some("1.0")).unwrap();
    let item = |svg: &str| ImportItem { source_key: Some("lucide:box".into()), ..ImportItem::bytes("box", svg.as_bytes().to_vec()) };
    let target = ImportTarget { set: Some(set), group: None };
    let id = lib.import(&[item(PLAIN)], &target, &mut |_| {}).unwrap().icon_ids[0];
    let tag = lib.tag_id("kept").unwrap();
    lib.add_tag(tag, &[id]).unwrap();
    let r = lib.import(&[item(&svg_variant(9))], &target, &mut |_| {}).unwrap();
    assert_eq!((r.updated, r.icon_ids[0]), (1, id));
    assert_eq!(lib.icon_tags(id).unwrap(), vec!["kept"]);
    assert_eq!(lib.iconify_set("lucide", "Lucide", Some("1.1")).unwrap(), set);
}

#[test]
fn import_5000_svgs_quickly() {
    let (dir, lib) = temp_lib();
    let src = dir.path().join("src");
    fixtures::write_folder(&src, 5000).unwrap();
    let started = Instant::now();
    let mut reports = 0;
    let report = lib.import(&collect_paths(std::slice::from_ref(&src)), &ImportTarget::default(), &mut |_| reports += 1).unwrap();
    let took = started.elapsed();
    assert_eq!(report.added, 5000, "{:?}", report.failed.first());
    assert!(reports >= 25, "progress every 200: {reports}");
    // Debug builds of the workspace are unoptimized; the 30 s gate applies to `--release`.
    let limit = if cfg!(debug_assertions) { 120.0 } else { 30.0 };
    assert!(took.as_secs_f32() < limit, "import took {took:?}");
    eprintln!("imported 5000 SVGs in {took:?}");
    let again = lib.import(&collect_paths(&[src]), &ImportTarget::default(), &mut |_| {}).unwrap();
    assert_eq!((again.added, again.duplicates), (0, 5000));
}
