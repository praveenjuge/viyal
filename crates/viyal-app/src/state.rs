//! Everything the window shows. Handlers change it; the view only reads it.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use rune::{Image, ImageCache, Pixels, TextEdit};
use rune_kit::shell::{PaneState, Reorder};
use viyal_core::{Change, Filter, Group, GroupId, Icon, IconId, IconSet, Progress, Scope, SmartCollection, Tag, Tile, Totals};

use crate::db::{Db, Inbox};

pub const ZOOM_MIN: f32 = 32.0;
pub const ZOOM_MAX: f32 = 160.0;
pub const ZOOM_DEFAULT: f32 = 56.0;
/// Cached thumbnail handles kept alive for the grid.
const THUMB_CACHE: usize = 1500;

/// The inspector's copy of the single selected icon.
#[derive(Clone, Debug)]
pub struct Detail {
    pub icon: Icon,
    pub set: Option<String>,
    pub tags: Vec<String>,
    pub groups: Vec<GroupId>,
    pub svg: Option<String>,
    pub original_bytes: u64,
}

/// A note in the corner that fades on its own.
#[derive(Clone, Debug)]
pub struct Note {
    pub id: u64,
    pub title: String,
    pub body: Option<String>,
    pub until: f64,
    /// Offers Undo for the last change.
    pub undo: bool,
}

/// What a rename field is editing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renaming {
    Set(i64),
    Group(GroupId),
    Tag(i64),
    Smart(i64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewBg {
    #[default]
    Light,
    Dark,
    Checker,
}

#[derive(Clone, Debug, Default)]
pub struct ExportForm {
    pub svg: bool,
    pub png: bool,
    pub scales: [bool; 3],
    pub size: TextEdit,
    pub color: TextEdit,
    pub pattern: TextEdit,
    pub busy: bool,
}

impl ExportForm {
    pub fn new() -> Self {
        Self {
            svg: true,
            png: false,
            scales: [true, true, false],
            size: TextEdit::new("24"),
            color: TextEdit::new(""),
            pattern: TextEdit::new("{name}"),
            busy: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconifyPhase {
    Loading,
    Ready,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct IconifyForm {
    pub phase: IconifyPhase,
    pub sets: Vec<viyal_iconify::Collection>,
    pub search: TextEdit,
    /// Prefix being installed, with progress.
    pub installing: Option<(String, Progress)>,
}

impl IconifyForm {
    pub fn new() -> Self {
        Self { phase: IconifyPhase::Loading, sets: Vec::new(), search: TextEdit::new(""), installing: None }
    }
}

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Modal {
    Export(ExportForm),
    Iconify(IconifyForm),
    NewSmart(TextEdit),
    EmptyTrash,
    QuickLook,
}

pub struct State {
    pub db: Db,
    pub inbox: Inbox,
    pub root: Option<PathBuf>,
    pub images: Option<ImageCache>,
    thumbs: RefCell<HashMap<(String, u32), (Image, u64)>>,
    thumb_tick: std::cell::Cell<u64>,
    pub now: f64,

    // Sidebar data.
    pub sets: Vec<IconSet>,
    pub groups: Vec<Group>,
    pub tags: Vec<Tag>,
    pub smart: Vec<SmartCollection>,
    pub totals: Totals,
    pub collapsed: HashSet<&'static str>,
    pub expanded_groups: HashSet<GroupId>,
    pub group_reorder: Reorder,
    pub renaming: Option<Renaming>,
    pub rename_edit: TextEdit,

    // What the grid shows.
    pub scope: Scope,
    pub search: TextEdit,
    pub filter: Filter,
    pub filter_open: bool,
    pub tiles: Vec<Tile>,
    pub tile_keys: Vec<String>,
    pub index_of: HashMap<IconId, usize>,
    pub query_gen: u64,
    pub loaded: bool,
    pub grid_width: f32,
    pub zoom: f32,
    pub selected: HashSet<IconId>,
    /// Bumped on every selection change so the grid rebuilds its tiles.
    pub sel_gen: u64,
    /// The window's appearance at the last frame, for the same reason.
    pub dark: bool,
    pub cursor: Option<usize>,
    pub anchor: Option<usize>,
    pub drop_target: Option<String>,
    /// Icons being dragged out of the grid, so a drop back on the sidebar files them.
    pub dragging_ids: Option<Vec<IconId>>,

    // Inspector.
    pub sidebar_pane: PaneState,
    pub inspector_pane: PaneState,
    pub detail: Option<Detail>,
    pub name_edit: TextEdit,
    pub notes_edit: TextEdit,
    pub tag_edit: TextEdit,
    pub preview_bg: PreviewBg,
    pub show_source: bool,
    pub preview: Pixels,

    // Everything else.
    pub undo: Vec<Change>,
    pub redo: Vec<Change>,
    pub notes: Vec<Note>,
    pub note_seq: u64,
    pub modal: Option<Modal>,
    pub updater: Option<crate::update::Updater>,
    /// A "Check for Updates" is waiting on its answer, which then shows as a note.
    pub update_check_pending: bool,
    pub importing: Option<Progress>,
    pub error: Option<String>,
}

impl State {
    pub fn new(db: Db, inbox: Inbox) -> Self {
        let root = db.root();
        let error = db.closed_reason().map(|r| format!("Viyal couldn't open its library: {r}"));
        Self {
            db,
            inbox,
            root,
            images: None,
            thumbs: RefCell::new(HashMap::new()),
            thumb_tick: std::cell::Cell::new(0),
            now: 0.0,
            sets: Vec::new(),
            groups: Vec::new(),
            tags: Vec::new(),
            smart: Vec::new(),
            totals: Totals::default(),
            collapsed: HashSet::new(),
            expanded_groups: HashSet::new(),
            group_reorder: Reorder::new(),
            renaming: None,
            rename_edit: TextEdit::new(""),
            scope: Scope::All,
            search: TextEdit::new(""),
            filter: Filter::default(),
            filter_open: false,
            tiles: Vec::new(),
            tile_keys: Vec::new(),
            index_of: HashMap::new(),
            query_gen: 0,
            loaded: false,
            grid_width: 0.0,
            zoom: ZOOM_DEFAULT,
            selected: HashSet::new(),
            sel_gen: 0,
            dark: false,
            cursor: None,
            anchor: None,
            drop_target: None,
            dragging_ids: None,
            sidebar_pane: PaneState::new(220.0).range(180.0, 320.0),
            inspector_pane: PaneState::new(280.0).range(240.0, 400.0),
            detail: None,
            name_edit: TextEdit::new(""),
            notes_edit: TextEdit::new(""),
            tag_edit: TextEdit::new(""),
            preview_bg: PreviewBg::Light,
            show_source: false,
            preview: Pixels::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            notes: Vec::new(),
            note_seq: 0,
            modal: None,
            updater: None,
            update_check_pending: false,
            importing: None,
            error,
        }
    }

    pub fn set_tiles(&mut self, tiles: Vec<Tile>) {
        self.tile_keys = tiles.iter().map(|t| format!("tile-{}", t.id)).collect();
        self.index_of = tiles.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        self.tiles = tiles;
        self.selected.retain(|id| self.index_of.contains_key(id));
        self.sel_gen += 1;
        self.cursor = self.cursor.filter(|&c| c < self.tiles.len());
        self.anchor = self.anchor.filter(|&c| c < self.tiles.len());
        self.loaded = true;
    }

    /// Selected ids in grid order.
    pub fn selection(&self) -> Vec<IconId> {
        let mut ids: Vec<IconId> = self.selected.iter().copied().collect();
        ids.sort_by_key(|id| self.index_of.get(id).copied().unwrap_or(usize::MAX));
        ids
    }

    pub fn single(&self) -> Option<IconId> {
        (self.selected.len() == 1).then(|| self.selected.iter().next().copied()).flatten()
    }

    /// The thumbnail's pixels, loading it in the background the first time.
    /// The icon drawn `side` points wide. SVGs rasterize from their own file at that size
    /// (rounded up to 32-point steps, at 2x for Retina screens), so they stay sharp at every
    /// zoom; PNGs load their original.
    pub fn thumb(&self, tile: &Tile, side: f32) -> Option<Pixels> {
        let cache = self.images.as_ref()?;
        let root = self.root.as_ref()?;
        let tick = self.thumb_tick.get() + 1;
        self.thumb_tick.set(tick);
        let step = if tile.kind == viyal_core::Kind::Svg { ((side / 32.0).ceil() * 32.0).max(32.0) as u32 } else { 0 };
        let key = (tile.hash.clone(), step);
        let mut thumbs = self.thumbs.borrow_mut();
        if let Some((img, used)) = thumbs.get_mut(&key) {
            *used = tick;
            return Some(img.pixels().clone());
        }
        let path = viyal_core::export_path_for(root, &tile.hash, tile.kind);
        let img = cache.file(path, step.max(32) as f32, 2.0);
        let px = img.pixels().clone();
        thumbs.insert(key, (img, tick));
        if thumbs.len() > THUMB_CACHE {
            let mut ages: Vec<(u64, (String, u32))> = thumbs.iter().map(|(k, (_, t))| (*t, k.clone())).collect();
            ages.sort_unstable();
            for (_, k) in ages.into_iter().take(THUMB_CACHE / 4) {
                thumbs.remove(&k);
            }
        }
        Some(px)
    }

    /// Drops every cached handle (after a library change rewrote thumbnails).
    pub fn forget_thumbs(&mut self) {
        self.thumbs.borrow_mut().clear();
    }

    pub fn update_status(&self) -> Option<crate::update::Status> {
        self.updater.as_ref().and_then(crate::update::Updater::status)
    }

    pub fn note(&mut self, title: impl Into<String>, body: Option<String>, undo: bool) {
        self.note_seq += 1;
        let id = self.note_seq;
        self.notes.retain(|n| !n.undo || !undo);
        self.notes.push(Note { id, title: title.into(), body, until: self.now + 5.0, undo });
        if self.notes.len() > 3 {
            self.notes.remove(0);
        }
    }

    pub fn group_name(&self, id: GroupId) -> Option<&str> {
        self.groups.iter().find(|g| g.id == id).map(|g| g.name.as_str())
    }

    pub fn scope_title(&self) -> String {
        match self.scope {
            Scope::All => "All Icons".into(),
            Scope::Recent => "Recent".into(),
            Scope::Trash => "Trash".into(),
            Scope::Set(id) => self.sets.iter().find(|x| x.id == id).map_or("Set".into(), |x| x.name.clone()),
            Scope::Group(id) => self.group_name(id).unwrap_or("Group").to_string(),
            Scope::Tag(id) => self.tags.iter().find(|x| x.id == id).map_or("Tag".into(), |x| x.name.clone()),
            Scope::Smart(id) => self.smart.iter().find(|x| x.id == id).map_or("Collection".into(), |x| x.name.clone()),
        }
    }
}
