//! Libraries for scenes and tests, generated once under `target/viyal-fixtures`.

use std::path::PathBuf;

use viyal_core::{ImportTarget, Library};

use crate::state::{IconifyForm, IconifyPhase};

fn base() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target")), PathBuf::from)
        .join("viyal-fixtures")
}

/// A library holding `count` generated icons spread over a few sets, built on first use.
pub fn library(count: usize) -> PathBuf {
    let root = base().join(format!("library-{count}.viyal"));
    let done = root.join(".ready");
    if done.exists() {
        return root;
    }
    let _ = std::fs::remove_dir_all(&root);
    let src = base().join(format!("source-{count}"));
    let _ = std::fs::remove_dir_all(&src);
    std::fs::create_dir_all(&src).expect("fixture folder");
    if count > 0 {
        viyal_core::fixtures::write_folder(&src, count).expect("fixture icons");
    }
    let lib = Library::open(&root).expect("fixture library");
    if count > 0 {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&src).expect("fixture folder").filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        let items = viyal_core::collect_paths(&paths);
        lib.import(&items, &ImportTarget::default(), &mut |_| {}).expect("fixture import");
        let lines = lib.create_group(None, "Product").expect("group");
        lib.create_group(Some(lines), "Navigation").expect("group");
        lib.create_group(None, "Marketing").expect("group");
        let tag = lib.tag_id("favorite").expect("tag");
        lib.add_tag(tag, &(1..=12).collect::<Vec<_>>()).expect("tag icons");
        lib.tag_id("outline").expect("tag");
    }
    std::fs::write(&done, b"").expect("fixture marker");
    let _ = std::fs::remove_dir_all(&src);
    root
}

/// A few sets for the Iconify browser's scene, so it renders without the network.
pub fn iconify_form() -> IconifyForm {
    let mut form = IconifyForm::new();
    form.phase = IconifyPhase::Ready;
    form.sets = [("lucide", "Lucide", 1650, "ISC"), ("tabler", "Tabler Icons", 5900, "MIT"), ("ph", "Phosphor", 9072, "MIT"), ("heroicons", "HeroIcons", 1288, "MIT"), ("mdi", "Material Design Icons", 7447, "Apache 2.0")]
        .into_iter()
        .map(|(prefix, name, total, license)| viyal_iconify::Collection {
            prefix: prefix.into(),
            name: name.into(),
            total,
            license: viyal_iconify::License { title: license.into(), ..Default::default() },
            ..Default::default()
        })
        .collect();
    form
}
