//! The menu bar. Shortcuts here are the same ones `keys` handles when the grid has focus.

use rune::{MenuItem, Tx};

use crate::actions::{self, CopyAs};
use crate::state::{State, ZOOM_MAX, ZOOM_MIN};

/// `menu: None` keeps the item in the app menu; naming "Viyal" would add a second top-level menu.
fn item(title: &str, id: &str, menu: impl Into<Option<&'static str>>, keys: Option<&str>, action: fn(&mut State, &mut Tx)) -> MenuItem<State> {
    let mut it = MenuItem::new(title, action).id(id);
    if let Some(m) = menu.into() {
        it = it.menu(m);
    }
    if let Some(k) = keys
        && let Ok(sc) = k.parse()
    {
        it = it.key_equivalent(sc);
    }
    it
}

pub fn items() -> Vec<MenuItem<State>> {
    vec![
        item("Check for Updates…", "check-updates", None, None, |s, _| actions::check_updates(s)).after("orderFrontStandardAboutPanel:"),
        item("Import…", "import", "File", Some("cmd+o"), actions::choose_files),
        item("Browse Iconify…", "iconify", "File", Some("cmd+shift+o"), |s, _| actions::open_iconify(s)),
        item("Export…", "export", "File", Some("cmd+e"), |s, _| actions::open_export(s)),
        MenuItem::separator().menu("File"),
        item("New Group", "new-group", "File", Some("cmd+alt+n"), |s, _| actions::new_group(s, None)),
        item("New Set", "new-set", "File", None, |s, _| actions::new_set(s)),
        item("Undo", "undo", "Edit", Some("cmd+z"), |s, _| actions::undo(s)),
        item("Redo", "redo", "Edit", Some("cmd+shift+z"), |s, _| actions::redo(s)),
        MenuItem::separator().menu("Edit"),
        item("Copy SVG", "copy-svg", "Edit", Some("cmd+c"), |s, tx| actions::copy(s, CopyAs::Svg, tx)),
        item("Copy JSX", "copy-jsx", "Edit", Some("cmd+shift+c"), |s, tx| actions::copy(s, CopyAs::Jsx, tx)),
        item("Select All", "select-all", "Edit", Some("cmd+a"), |s, _| actions::select_all(s)),
        item("Move to Trash", "trash", "Edit", Some("cmd+backspace"), |s, _| actions::trash_selected(s)),
        MenuItem::separator().menu("Edit"),
        item("Find", "find", "Edit", Some("cmd+f"), |_, tx| tx.focus("search", true)),
        item("Bigger Icons", "zoom-in", "View", Some("cmd+="), |s, _| s.zoom = (s.zoom + 16.0).min(ZOOM_MAX)),
        item("Smaller Icons", "zoom-out", "View", Some("cmd+-"), |s, _| s.zoom = (s.zoom - 16.0).max(ZOOM_MIN)),
        MenuItem::separator().menu("View"),
        item("Show Sidebar", "toggle-sidebar", "View", Some("cmd+ctrl+s"), |s, _| s.sidebar_pane.toggle()),
        item("Show Inspector", "toggle-inspector", "View", Some("cmd+i"), |s, _| s.inspector_pane.toggle()),
    ]
}
