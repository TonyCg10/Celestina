//! The history: the latest captures and recordings as rows of a list, each
//! with its thumbnail and four buttons (spec §5.2, the history card).
//!
//! [`History`] holds what the engine's capture worker reported (the entries,
//! latest first), the thumbnails the picture loader decoded for them and the
//! list's cursor. A click, a key or a button is a [`Reaction`]; the app turns
//! an [`Reaction::Act`] into the engine's history action, and the worker's
//! report brings the changed list back through [`History::set_entries`]. The
//! view is [`view`].
//!
//! The list is one Tab stop and its cursor names the focused row: Enter on
//! the list opens that row in Fluorita and Delete moves it to the trash, as
//! the Qt row did. Each row's buttons are controls of their own: on one of
//! them the same keys act on that button's row. A right press on a row, or
//! the Menu key, opens its context menu with the same four actions. Nothing
//! is deleted before the person answers the dialog ([`History::asking`]).

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    list::{ListOutcome, ListState, Rows},
    pictures::Loader,
    ImageCx, Key, MenuItem, Shortcut, TickCx, UiEvent,
};
use celestina_app_pieces::{cancel_key, confirm_key};
use celestina_ui::{KeyMods, ListKey, PointerButton, PointerPhase};
use selenita_core::{Entry, EntryKind};
use selenita_engine::capture::Action;

use crate::copy;

pub mod view;

#[cfg(test)]
mod tests;

/// The shortcut id of Delete, after the recording line's.
pub const KEY_TRASH: u16 = 7;

/// The xkb keysym of Delete.
const XKB_KEY_DELETE: u32 = 0xffff;

/// The size a thumbnail is decoded at: twice its 56 by 34 tile, so it stays
/// sharp at scale 2. Token candidate: no token names it.
pub const DECODE_PX: (u32, u32) = (112, 68);

/// How many thumbnails decode at once: the history shows few and small ones.
pub const DECODERS: usize = 2;

/// The xkb keysyms of the Menu key and of F10.
const XKB_KEY_MENU: u32 = 0xff67;
const XKB_KEY_F10: u32 = 0xffc7;

/// The shortcut ids of the Menu key and of Shift+F10.
pub const KEY_MENU: u16 = 8;
pub const KEY_MENU_F10: u16 = 9;

/// The prefix of the delete dialog's keys.
pub const DIALOG: &str = "selenita";

/// A row's height before the first view says the theme's.
pub const ROW_HEIGHT: f32 = celestina_tokens::generated::size::ROW_HEIGHT_LG; // style: allow default before a theme exists

/// The keys of the history's nodes.
pub fn list_key() -> Key {
    Key::named("selenita-history-list")
}

/// The identity of an entry's nodes: the hash of its id, which is also the
/// key the picture loader knows its thumbnail by. The history keeps at most a
/// hundred entries, so a collision is not a case worth a table.
fn identity(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub fn row_key(id: &str) -> Key {
    Key::indexed("selenita-history-row", identity(id))
}

pub fn open_key(id: &str) -> Key {
    Key::indexed("selenita-history-open", identity(id))
}

pub fn copy_key(id: &str) -> Key {
    Key::indexed("selenita-history-copy", identity(id))
}

pub fn show_key(id: &str) -> Key {
    Key::indexed("selenita-history-show", identity(id))
}

pub fn trash_key(id: &str) -> Key {
    Key::indexed("selenita-history-trash", identity(id))
}

/// The area around a row that takes the right press.
pub fn menu_key(id: &str) -> Key {
    Key::indexed("selenita-history-menu", identity(id))
}

/// The Menu key and Shift+F10: the context menu of the focused row.
pub fn menu_shortcuts() -> [Shortcut; 2] {
    let plain = |id, keysym, shift| Shortcut {
        id,
        keysym,
        ctrl: false,
        shift,
        alt: false,
    };
    [
        plain(KEY_MENU, XKB_KEY_MENU, false),
        plain(KEY_MENU_F10, XKB_KEY_F10, true),
    ]
}

/// Delete, which asks to delete the focused row.
pub fn shortcut() -> Shortcut {
    Shortcut {
        id: KEY_TRASH,
        keysym: XKB_KEY_DELETE,
        ctrl: false,
        shift: false,
        alt: false,
    }
}

/// What an event or a key did to the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reaction {
    /// Nothing the history owns.
    None,
    /// The cursor or the scroll moved: the window draws again.
    Changed,
    /// A row was clicked: the cursor is on it and the list takes the focus,
    /// so the keys that follow are the list's.
    Select,
    /// Open the context menu of a row, hung from this node.
    Menu(Key),
    /// Ask the engine to do this to the entry with this id.
    Act(Action, String),
}

/// What the history needs of the window's painter at the start of a frame:
/// the toolkit's [`ImageCx`], or a stand-in in the tests.
pub trait Pictures {
    /// Uploads a straight RGBA8 picture; `None` when it cannot be.
    fn upload(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle>;

    /// Frees an uploaded picture.
    fn release(&mut self, picture: ImageHandle);
}

impl Pictures for ImageCx<'_> {
    fn upload(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle> {
        ImageCx::upload(self, rgba, size)
    }

    fn release(&mut self, picture: ImageHandle) {
        ImageCx::release(self, picture);
    }
}

/// What a decoder's thread calls when a thumbnail is ready, so the window
/// draws a frame that uploads it. The loop does not exist when the history
/// is built: the binary's setup connects it.
/// What a wake rings: the loop's message, once the loop runs.
type Ring = Arc<Mutex<Option<Box<dyn Fn() + Send>>>>;

#[derive(Clone, Default)]
pub struct Wake {
    ring: Ring,
}

impl Wake {
    /// The loop runs: from now on a ready thumbnail calls `ring`.
    pub fn connect(&self, ring: impl Fn() + Send + 'static) {
        *self.ring.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(ring));
    }

    pub(crate) fn call(&self) {
        if let Some(ring) = &*self.ring.lock().unwrap_or_else(PoisonError::into_inner) {
            ring();
        }
    }
}

/// One entry as the list holds it.
#[derive(Clone, Debug)]
struct Row {
    entry: Entry,
    id: String,
    key: u64,
}

impl Row {
    fn of(entry: Entry) -> Row {
        let id = entry.id();
        Row {
            key: identity(&id),
            entry,
            id,
        }
    }

    fn is_recording(&self) -> bool {
        self.entry.kind == EntryKind::Recording
    }

    /// Whether `key` is one of this row's nodes: the row itself or a button.
    fn owns(&self, key: Key) -> bool {
        [row_key, open_key, copy_key, show_key, trash_key, menu_key]
            .iter()
            .any(|of| of(&self.id) == key)
    }
}

/// The history's rows, their thumbnails and the list's cursor.
pub struct History {
    /// Latest first.
    rows: Vec<Row>,
    /// The thumbnail of each screenshot row, by its [`Row::key`]. A
    /// recording has none: the film glyph stands for it.
    thumbs: HashMap<u64, ThumbState>,
    list: ListState,
    loader: Loader,
    wake: Wake,
    /// Textures no row shows any more, freed at the next frame.
    release: Vec<ImageHandle>,
    /// The height the last view gave the list, which its keys page by.
    viewport: Cell<f32>,
    /// The height the last view gave a row.
    row_height: Cell<f32>,
    /// The id and file name of the entry the delete dialog asks about.
    asking: Option<(String, String)>,
    /// The id of the entry the open context menu belongs to.
    menu_for: Option<String>,
}

impl Default for History {
    fn default() -> Self {
        History::with_loader(crate::pictures::loader(DECODERS))
    }
}

impl History {
    /// A history whose thumbnails `loader` decodes (the tests' stand-in).
    pub fn with_loader(mut loader: Loader) -> History {
        let wake = Wake::default();
        let ring = wake.clone();
        loader.set_wake(move || ring.call());
        History {
            rows: Vec::new(),
            thumbs: HashMap::new(),
            list: ListState::new(),
            loader,
            wake,
            release: Vec::new(),
            viewport: Cell::new(ROW_HEIGHT * 4.0),
            row_height: Cell::new(ROW_HEIGHT),
            asking: None,
            menu_for: None,
        }
    }

    /// What the binary's setup connects to the loop.
    pub fn wake(&self) -> Wake {
        self.wake.clone()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The row the cursor is on.
    pub fn cursor(&self) -> Option<usize> {
        self.list.cursor().filter(|at| *at < self.rows.len())
    }

    /// The state of the thumbnail of the entry `id`; `None` for a recording
    /// or an entry the history does not hold.
    pub fn thumb_of(&self, id: &str) -> Option<ThumbState> {
        self.thumbs.get(&identity(id)).copied()
    }

    /// Whether a thumbnail has been asked of the loader and not taken yet.
    pub fn decoding(&self) -> bool {
        self.loader.pending() > 0
    }

    /// The history as the engine reports it now: the rows are the entries,
    /// newest first; a thumbnail is asked for each new screenshot and the
    /// ones of rows that went are freed; the cursor keeps its place.
    pub fn set_entries(&mut self, mut entries: Vec<Entry>) {
        // The engine's order is the latest first; a stable sort keeps it
        // for entries taken in the same second.
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.taken_at));
        self.rows = entries.into_iter().map(Row::of).collect();
        let kept: HashSet<u64> = self
            .rows
            .iter()
            .filter(|row| !row.is_recording())
            .map(|row| row.key)
            .collect();
        let gone: Vec<u64> = self
            .thumbs
            .keys()
            .copied()
            .filter(|key| !kept.contains(key))
            .collect();
        for key in gone {
            self.loader.cancel(key);
            if let Some(ThumbState::Ready(handle)) = self.thumbs.remove(&key) {
                self.release.push(handle);
            }
        }
        for row in self.rows.iter().filter(|row| !row.is_recording()) {
            if let std::collections::hash_map::Entry::Vacant(slot) = self.thumbs.entry(row.key) {
                slot.insert(ThumbState::Loading);
                self.loader
                    .request(row.key, row.entry.path.clone(), DECODE_PX);
            }
        }
        let held = |id: &str| self.rows.iter().any(|row| row.id == id);
        if self.asking.as_ref().is_some_and(|(id, _)| !held(id)) {
            self.asking = None;
        }
        let last = self.rows.len().checked_sub(1);
        let cursor = self.list.cursor().zip(last).map(|(at, last)| at.min(last));
        self.list.set_cursor(cursor);
    }

    /// The start of a frame: frees what no row shows and uploads what the
    /// loader decoded. An upload the window refuses is an unreadable tile.
    pub fn images(&mut self, cx: &mut dyn Pictures) {
        for handle in self.release.drain(..) {
            cx.release(handle);
        }
        for (key, state) in self.loader.poll_with(|rgba, size| cx.upload(rgba, size)) {
            match (self.thumbs.get_mut(&key), state) {
                (Some(slot), ThumbState::Ready(handle)) => *slot = ThumbState::Ready(handle),
                (Some(slot), _) => *slot = ThumbState::Failed,
                // The thumbnail of a row that went while it decoded.
                (None, ThumbState::Ready(handle)) => cx.release(handle),
                (None, _) => {}
            }
        }
    }

    /// A frame: the scroll follows its destination. [`ImageCx`] is the
    /// window's, [`TickCx`] the clock's.
    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        if !self.rows.is_empty() {
            self.list.scroll_mut().follow(list_key(), cx);
        }
    }

    /// The file name the delete dialog asks about, while it is open.
    pub fn asking(&self) -> Option<&str> {
        self.asking.as_ref().map(|(_, name)| name.as_str())
    }

    /// Escape on the delete dialog; whether it was open.
    pub fn dismiss(&mut self) -> bool {
        self.asking.take().is_some()
    }

    /// Opens the delete dialog for the entry `id`.
    fn ask(&mut self, id: &str) -> Reaction {
        let Some(row) = self.rows.iter().find(|row| row.id == id) else {
            return Reaction::None;
        };
        let name = row
            .entry
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.asking = Some((row.id.clone(), name));
        Reaction::Changed
    }

    /// The row `focused` points at: the list's cursor row, or the row of the
    /// focused button.
    fn focused_row(&self, focused: Option<Key>) -> Option<&Row> {
        match focused {
            Some(key) if key == list_key() => self.at_cursor(),
            Some(key) => self.rows.iter().find(|row| row.owns(key)),
            None => None,
        }
    }

    /// The Menu key with `focused` holding the keyboard focus.
    pub fn menu(&mut self, focused: Option<Key>) -> Reaction {
        let Some(id) = self.focused_row(focused).map(|row| row.id.clone()) else {
            return Reaction::None;
        };
        let anchor = menu_key(&id);
        self.menu_for = Some(id);
        Reaction::Menu(anchor)
    }

    /// The entries of the open context menu: the row's own actions.
    pub fn menu_items(&self) -> Vec<MenuItem> {
        self.menu_actions()
            .into_iter()
            .map(|(label, _)| MenuItem {
                label: label.to_owned(),
                ..MenuItem::default()
            })
            .collect()
    }

    /// The label of each action of the menu's row and the button it stands for.
    fn menu_actions(&self) -> Vec<(&'static str, Key)> {
        let row = self
            .menu_for
            .as_ref()
            .and_then(|id| self.rows.iter().find(|row| row.id == *id));
        let Some(row) = row else {
            return Vec::new();
        };
        let id = &row.id;
        let mut actions = vec![(copy::OPEN_IN_FLUORITA, open_key(id))];
        if !row.is_recording() {
            actions.push((copy::COPY_ENTRY, copy_key(id)));
        }
        actions.push((copy::SHOW_IN_SIDERITA, show_key(id)));
        actions.push((copy::TRASH, trash_key(id)));
        actions
    }

    /// Entry `index` of the context menu was chosen.
    pub fn picked(&mut self, index: usize) -> Reaction {
        let chosen = self.menu_actions().get(index).map(|(_, key)| *key);
        self.menu_for = None;
        chosen.map_or(Reaction::None, |key| self.pressed(key, true))
    }

    /// The reaction to one event of the window.
    pub fn event(&mut self, ev: &UiEvent) -> Reaction {
        match *ev {
            UiEvent::Click(key) | UiEvent::Activate(key) if key == confirm_key(DIALOG) => self
                .asking
                .take()
                .map_or(Reaction::None, |(id, _)| Reaction::Act(Action::Delete, id)),
            UiEvent::Click(key) | UiEvent::Activate(key) if key == cancel_key(DIALOG) => {
                self.dismiss();
                Reaction::Changed
            }
            UiEvent::Pointer(key, ref press)
                if press.phase == PointerPhase::Press
                    && press.button == Some(PointerButton::Right) =>
            {
                let row = self.rows.iter().position(|row| menu_key(&row.id) == key);
                let Some(at) = row else {
                    return Reaction::None;
                };
                self.list.set_cursor(Some(at));
                self.menu_for = self.rows.get(at).map(|row| row.id.clone());
                Reaction::Menu(key)
            }
            UiEvent::Activate(key) if key == list_key() => self
                .at_cursor()
                .map_or(Reaction::None, |row| act(Action::OpenInFluorita, row)),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                self.pressed(key, matches!(ev, UiEvent::Click(_)))
            }
            // Only a wheel over the list or one of its rows moves it.
            UiEvent::Scroll(key, _, dy)
                if key == list_key() || self.rows.iter().any(|row| row.owns(key)) =>
            {
                self.list.scroll_mut().wheel(dy);
                Reaction::Changed
            }
            UiEvent::Key(key, pressed, mods) if key == list_key() => self.walked(pressed, mods),
            _ => Reaction::None,
        }
    }

    /// The reaction to Delete with `focused` holding the keyboard focus: ask
    /// about the list's cursor row, or the row of the focused button; nothing
    /// when the focus is elsewhere.
    pub fn trash(&mut self, focused: Option<Key>) -> Reaction {
        let id = self.focused_row(focused).map(|row| row.id.clone());
        id.map_or(Reaction::None, |id| self.ask(&id))
    }

    fn at_cursor(&self) -> Option<&Row> {
        self.cursor().and_then(|at| self.rows.get(at))
    }

    /// A click or an activation on the node keyed `key`; `click` says which.
    fn pressed(&mut self, key: Key, click: bool) -> Reaction {
        let Some((at, row)) = self.rows.iter().enumerate().find(|(_, row)| row.owns(key)) else {
            return Reaction::None;
        };
        if key == open_key(&row.id) {
            return act(Action::OpenInFluorita, row);
        }
        if key == copy_key(&row.id) {
            // Only a picture goes to the clipboard.
            return if row.is_recording() {
                Reaction::None
            } else {
                act(Action::Copy, row)
            };
        }
        if key == show_key(&row.id) {
            return act(Action::ShowInSiderita, row);
        }
        if key == trash_key(&row.id) {
            let id = row.id.clone();
            return self.ask(&id);
        }
        // The row's open ground: only a click selects it.
        if click {
            self.list.set_cursor(Some(at));
            return Reaction::Select;
        }
        Reaction::None
    }

    /// A list key (arrows, Home, End, pages) moves the cursor.
    fn walked(&mut self, pressed: ListKey, mods: KeyMods) -> Reaction {
        let rows = Rows::Uniform {
            count: self.rows.len(),
            height: self.row_height.get(),
        };
        match self.list.key(pressed, mods, rows, self.viewport.get()) {
            ListOutcome::Moved => Reaction::Changed,
            ListOutcome::Unused => Reaction::None,
        }
    }
}

fn act(action: Action, row: &Row) -> Reaction {
    Reaction::Act(action, row.id.clone())
}
