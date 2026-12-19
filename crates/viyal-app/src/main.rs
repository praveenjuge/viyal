//! Viyal: a fast, local icon library for macOS.

#![forbid(unsafe_code)]

mod actions;
mod db;
mod fixtures;
mod keys;
mod menu;
mod state;
mod update;
mod view;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;

use rune::{App, AppSpec, ImageCache, Tx, Waker};

use crate::db::{Db, Inbox};
use crate::state::State;

/// The library to open: `VIYAL_LIBRARY` when set, else the one in Application Support.
fn library_root() -> PathBuf {
    std::env::var_os("VIYAL_LIBRARY").map_or_else(viyal_core::default_root, PathBuf::from)
}

fn init() -> State {
    let inbox = Inbox::default();
    let db = Db::spawn(library_root(), inbox.clone());
    let mut s = State::new(db, inbox);
    actions::refresh(&mut s);
    s
}

fn setup(s: &mut State, waker: Waker) {
    s.inbox.set_waker(waker.clone());
    s.images = Some(ImageCache::new(waker.clone()));
    s.updater = update::Updater::start(waker);
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    s.now = now;
    let mut changed = db::drain(s);
    changed |= actions::poll_updates(s, tx);
    // Results arriving from the library thread land at once.
    tx.instant();
    let before = s.notes.len();
    s.notes.retain(|n| n.until > now);
    changed |= s.notes.len() != before;
    if let Some(next) = s.notes.iter().map(|n| n.until).reduce(f64::min) {
        tx.wake_at(next);
    }
    changed
}

/// A state for scenes and tests: an inline library at `root` and thumbnails loaded right away.
pub fn inline_state(root: PathBuf) -> State {
    let inbox = Inbox::default();
    let mut s = State::new(Db::inline(root), inbox);
    s.images = Some(ImageCache::new(Arc::new(|| {})));
    actions::refresh(&mut s);
    s
}

type Scene = (&'static str, fn(&mut State));

const SCENES: &[Scene] = &[
    ("empty", |s| *s = inline_state(fixtures::library(0))),
    ("library-500", |s| *s = inline_state(fixtures::library(500))),
    ("library-50k", |s| *s = inline_state(fixtures::library(50_000))),
    ("selected", |s| {
        *s = inline_state(fixtures::library(500));
        actions::press_tile(s, 3, rune::Mods::default());
    }),
    ("zoomed", |s| {
        *s = inline_state(fixtures::library(500));
        s.zoom = state::ZOOM_MAX;
    }),
    ("checker", |s| {
        *s = inline_state(fixtures::library(500));
        actions::press_tile(s, 3, rune::Mods::default());
        s.preview_bg = state::PreviewBg::Checker;
    }),
    ("multi", |s| {
        *s = inline_state(fixtures::library(500));
        for i in 0..6 {
            actions::press_tile(s, i, rune::Mods { cmd: true, ..rune::Mods::default() });
        }
    }),
    ("search", |s| {
        *s = inline_state(fixtures::library(500));
        s.search = rune::TextEdit::new("arow");
        actions::refresh_grid(s);
    }),
    ("filters", |s| {
        *s = inline_state(fixtures::library(500));
        s.filter.styles.push(viyal_core::Style::Stroke);
        actions::refresh_grid(s);
        s.filter_open = true;
    }),
    ("export", |s| {
        *s = inline_state(fixtures::library(500));
        actions::press_tile(s, 0, rune::Mods::default());
        actions::open_export(s);
    }),
    ("iconify", |s| {
        *s = inline_state(fixtures::library(0));
        s.modal = Some(state::Modal::Iconify(fixtures::iconify_form()));
    }),
    ("empty-trash", |s| {
        *s = inline_state(fixtures::library(500));
        s.modal = Some(state::Modal::EmptyTrash);
    }),
    ("error", |s| {
        *s = State::new(Db::Closed { reason: "The disk is full.".into() }, Inbox::default());
        s.loaded = true;
    }),
];

pub fn app() -> App<State> {
    let spec = AppSpec::<State> {
        min_size: Some((720.0, 480.0)),
        scenes: SCENES,
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(keys::on_key),
        ..AppSpec::new("Viyal", (1180.0, 760.0), init, view::view)
    };
    rune::set_app_id("com.praveenjuge.viyal");
    // The split view's title band is centred 24 points down; the traffic lights sit on that line.
    // Only its empty parts move the window, so the slider and search take their own drags.
    let app = App::new(spec).chrome(rune::Chrome { traffic_lights: Some((16.0, 17.0)), drag_regions: true, ..rune::Chrome::DEFAULT });
    menu::items().into_iter().fold(app, App::menu_item)
}

fn main() {
    update::run_if_asked();
    app().run();
}
