//! Keys nothing focused took: grid navigation and the app's shortcuts.

use rune::{Key, KeyEvent, Tx};

use crate::actions::{self, CopyAs};
use crate::state::{Modal, State, ZOOM_MAX, ZOOM_MIN};

pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // Text fields keep their own keys.
    if tx.text_focused() {
        return false;
    }
    let m = ev.mods;
    if s.modal.is_some() {
        if ev.key == Key::Escape || (matches!(s.modal, Some(Modal::QuickLook)) && ev.key == Key::Text(" ".into())) {
            s.modal = None;
            return true;
        }
        return false;
    }
    let cols = actions::columns(s) as isize;
    match &ev.key {
        Key::Left => actions::move_cursor(s, -1, m.shift, tx),
        Key::Right => actions::move_cursor(s, 1, m.shift, tx),
        Key::Up => actions::move_cursor(s, -cols, m.shift, tx),
        Key::Down => actions::move_cursor(s, cols, m.shift, tx),
        Key::Home => actions::move_cursor(s, -(s.tiles.len() as isize), m.shift, tx),
        Key::End => actions::move_cursor(s, s.tiles.len() as isize, m.shift, tx),
        Key::Escape => {
            if !s.search.text.is_empty() {
                actions::clear_search(s);
            } else {
                actions::select_none(s);
            }
        }
        Key::Text(t) if t == " " && !s.selected.is_empty() => s.modal = Some(Modal::QuickLook),
        Key::Backspace | Key::Delete if m.cmd => actions::trash_selected(s),
        _ => return command(s, ev, tx),
    }
    true
}

/// ⌘ shortcuts, shared with the menu bar.
pub fn command(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let m = ev.mods;
    if ev.is_command('c') && m.shift && m.alt {
        actions::copy(s, CopyAs::Tailwind, tx);
    } else if ev.is_command('c') && m.shift {
        actions::copy(s, CopyAs::Jsx, tx);
    } else if ev.is_command('c') {
        actions::copy(s, CopyAs::Svg, tx);
    } else if ev.is_command('a') {
        actions::select_all(s);
    } else if ev.is_command('f') {
        tx.focus("search", true);
    } else if ev.is_command('e') {
        actions::open_export(s);
    } else if ev.is_command('i') {
        s.inspector_pane.toggle();
    } else if ev.is_command('z') && m.shift {
        actions::redo(s);
    } else if ev.is_command('z') {
        actions::undo(s);
    } else if ev.is_command('n') && m.alt {
        actions::new_group(s, None);
    } else if ev.is_command('=') || ev.is_command('+') {
        s.zoom = (s.zoom + 16.0).min(ZOOM_MAX);
    } else if ev.is_command('-') {
        s.zoom = (s.zoom - 16.0).max(ZOOM_MIN);
    } else {
        return false;
    }
    true
}
