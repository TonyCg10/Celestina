//! The kept windows, opened: the thumbnails of the minimized windows as loose
//! pieces under the Island, with no glass. Each picture is opaque and its
//! title lies straight on the background, in the ink of the other menus.

use std::time::Instant;

use celestina_paint::{IconKey, PixmapId, Rect, Role, Theme, Weight};
use celestina_settings::island::IslandSettings;
use celestina_shell::{melibea::Window, thumbnail::BAKE_BORDER};
use celestina_tokens::generated::icon;
use celestina_ui::{
    view::{self, ViewKind},
    Interaction, Justify, Key, ListKey, NodeId, Tree, UiEvent, View,
};
use celestina_wayland::{InputEvent, Modifiers};
use unicode_segmentation::UnicodeSegmentation;

use super::shadow::{OFFSET, REACH};
use crate::{
    copy,
    island::{
        pages::activity::truncate_title,
        state::PAGE_MARGIN,
        view::{centred, text_style},
    },
    sheet::{
        geometry::{CAPSULE_BOTTOM, SIDE_MARGIN, WINDOW_TOP},
        BodyOutcome,
    },
    tray::menu::{XKB_KEY_DOWN, XKB_KEY_LEFT, XKB_KEY_RIGHT, XKB_KEY_TAB, XKB_KEY_UP},
};

/// How much smaller the thumbnails get, step by step, until every row fits.
const SHRINK_STEP: f32 = 0.05;
const SMALLEST: f32 = 0.3;
/// What a box with nothing printable in its name shows.
const NO_INITIAL: &str = "?";
/// The room beside a thumbnail that its title may take, on each side.
const CELL_PAD: f32 = 8.0;
/// The height a title takes under its thumbnail.
const CAPTION_H: f32 = 34.0;
/// The app's icon beside its title, and the space between them.
const CAPTION_ICON: f32 = 20.0;
const CAPTION_GAP: f32 = 8.0;
/// How much wider than its picture a title gets. With the pictures standing
/// on their titles it keeps every title inside the halo, which the
/// compositor draws around the pictures alone, at its shortest reach.
const CAPTION_PAST: f32 = 60.0;
/// The space over the first row, under the gap every menu keeps.
const LEAD: f32 = 4.0;

/// Where the thumbnails go in the body, and how big it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub size: (f32, f32),
    /// Each window's thumbnail and title together, in the body's coordinates.
    pub cells: Vec<Rect>,
    /// The box a thumbnail fits in, at the top of its cell.
    pub thumb: (f32, f32),
    pub columns: usize,
}

/// Where the body goes on its output, logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub output: (f32, f32),
    /// The space over the first row: a menu's window starts at a height of
    /// its own, whatever the Island's.
    pub lead: f32,
}

impl Place {
    /// Under an Island that ends at `island_bottom`.
    #[must_use]
    pub fn under(island_bottom: f32, output: (f32, f32), settings: &IslandSettings) -> Place {
        let lower = (island_bottom - CAPSULE_BOTTOM).max(0.0);
        let from_window = settings.windows_offset_y as f32 - (WINDOW_TOP - CAPSULE_BOTTOM);
        let lead = (LEAD + lower + from_window).ceil().max(0.0);
        Place {
            output,
            // Whatever the settings say, something of it is on the output.
            lead: lead.min(output.1 / 2.0),
        }
    }
}

/// `count` thumbnails in centred rows at `place`: at the size of the
/// settings, smaller when the rows would pass the output, and at the smallest
/// only as many as fit.
#[must_use]
pub fn grid(count: usize, place: &Place, settings: &IslandSettings) -> Grid {
    let gap = settings.windows_gap as f32;
    let room = (
        (place.output.0 - 2.0 * SIDE_MARGIN).max(1.0),
        (place.output.1 - WINDOW_TOP - PAGE_MARGIN - place.lead).max(1.0),
    );
    let full = (
        settings.windows_thumb_w as f32,
        settings.windows_thumb_h as f32,
    );
    let fitting = |length: f32, each: f32| (((length + gap) / (each + gap)) as usize).max(1);
    let mut share = 1.0;
    let (thumb, columns, rows_fit) = loop {
        let thumb = (
            (full.0 * share)
                .round()
                .min(room.0 - 2.0 * CELL_PAD)
                .max(1.0),
            (full.1 * share).round().max(1.0),
        );
        let columns = fitting(room.0, thumb.0 + 2.0 * CELL_PAD);
        let rows_fit = fitting(room.1, thumb.1 + CAPTION_H);
        if count.div_ceil(columns) <= rows_fit || share <= SMALLEST {
            break (thumb, columns, rows_fit);
        }
        share = (share - SHRINK_STEP).max(SMALLEST);
    };
    let count = count.min(columns.saturating_mul(rows_fit));
    let columns = columns.min(count).max(1);
    let rows = count.div_ceil(columns);
    let along = |n: usize, each: f32| n as f32 * each + n.saturating_sub(1) as f32 * gap;
    let cell = (thumb.0 + 2.0 * CELL_PAD, thumb.1 + CAPTION_H);
    let mut width = along(columns, cell.0);
    // The window is centred: an odd rest would put it, and the rectangle a
    // window comes back from, half a pixel off.
    if (place.output.0 - width) % 2.0 != 0.0 {
        width += 1.0;
    }
    let cells = (0..count)
        .map(|n| {
            let (row, column) = (n / columns, n % columns);
            let here = (count - row * columns).min(columns);
            let left = ((width - along(here, cell.0)) / 2.0).floor();
            Rect {
                x: left + column as f32 * (cell.0 + gap),
                y: place.lead + row as f32 * (cell.1 + gap),
                w: cell.0,
                h: cell.1,
            }
        })
        .collect();
    Grid {
        size: (width, place.lead + along(rows, cell.1)),
        cells,
        thumb,
        columns,
    }
}

/// `proportion` fitted into the box of `cell`, centred across and standing on
/// its title, whole pixels.
fn fitted(cell: Rect, thumb: (f32, f32), proportion: (f32, f32)) -> Rect {
    let sound = |side: f32| side.is_finite() && side > 0.0;
    let (w, h) = if sound(proportion.0) && sound(proportion.1) {
        let scale = (thumb.0 / proportion.0).min(thumb.1 / proportion.1);
        (
            (proportion.0 * scale).round().max(1.0),
            (proportion.1 * scale).round().max(1.0),
        )
    } else {
        thumb
    };
    Rect {
        x: cell.x + ((cell.w - w) / 2.0).round(),
        y: cell.y + thumb.1 - h,
        w,
        h,
    }
}

/// One kept window as the body shows it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tile {
    pub window: u64,
    pub title: String,
    pub icon: Option<String>,
    pub initial: String,
    /// Its picture's sides, or its tile's.
    pub proportion: (f32, f32),
    /// The uploaded picture and its size without the baked border.
    pub picture: Option<(PixmapId, (u32, u32))>,
}

impl Tile {
    pub fn new(
        window: &Window,
        proportion: (f32, f32),
        picture: Option<(PixmapId, (u32, u32))>,
    ) -> Tile {
        let filled = |text: &Option<String>| text.clone().filter(|t| !t.is_empty());
        let title = truncate_title(
            &filled(&window.title)
                .or_else(|| filled(&window.app_id))
                .unwrap_or_else(|| copy::WINDOW_UNTITLED.to_owned()),
        );
        let initial = title
            .graphemes(true)
            .find(|g| g.chars().any(|c| !c.is_whitespace() && !c.is_control()))
            .map_or_else(|| NO_INITIAL.to_owned(), str::to_uppercase);
        Tile {
            window: window.id,
            title,
            icon: filled(&window.icon_name),
            initial,
            proportion,
            picture,
        }
    }
}

/// The thumbnail of `window`, with its title.
#[must_use]
pub fn tile_key(window: u64) -> Key {
    Key::indexed("kept-window", window)
}

/// The picture of a thumbnail, or the box that stands for it.
#[must_use]
pub fn face_key() -> Key {
    Key::named("kept-face")
}

/// The title under a thumbnail.
#[must_use]
pub fn caption_key() -> Key {
    Key::named("kept-caption")
}

/// What a piece of this body paints apart from its title.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Face {
    /// Its rect from the corner of the window's own node.
    pub rect: Rect,
    pub radius: f32,
    /// A picture covers it: nothing behind it shows.
    pub opaque: bool,
}

/// The app's icon at `size`.
fn app_icon(key: &'static str, name: &str, size: f32) -> View {
    View::new(
        Key::named(key),
        ViewKind::Icon {
            key: IconKey::Theme(name.to_owned()),
            tint: None,
            size,
        },
    )
    .size(size, size)
}

/// The view of `tiles` on `grid`; `shadows` holds one texture per tile, and
/// the window `gone` is left out with its place.
fn view_of(
    tiles: &[Tile],
    grid: &Grid,
    shadows: &[Option<PixmapId>],
    gone: Option<u64>,
    theme: &Theme,
) -> View {
    let cells = tiles
        .iter()
        .zip(&grid.cells)
        .enumerate()
        .filter(|(_, (t, _))| gone != Some(t.window))
        .map(|(n, (t, cell))| {
            // Children of a cell are placed from its corner.
            let corner = Rect {
                x: 0.0,
                y: 0.0,
                ..*cell
            };
            let at = fitted(corner, grid.thumb, t.proportion);
            view::row(tile_key(t.window))
                .size(cell.w, cell.h)
                .absolute(cell.x, cell.y)
                .tile(celestina_ui::Tile::Plain {
                    radius: theme.radius_md,
                })
                .interactive()
                .focusable()
                .label(copy::bubble_restore(&t.title))
                .child(face(t, at, shadows.get(n).copied().flatten(), theme))
                .child(caption(t, at, corner, grid.thumb.1, theme))
        });
    view::col(Key::named("kept-windows"))
        .size(grid.size.0, grid.size.1)
        .children(cells)
}

/// The app's icon and the title, under the picture `at` of `cell`.
fn caption(tile: &Tile, at: Rect, cell: Rect, top: f32, theme: &Theme) -> View {
    let title = view::text(
        Key::named("kept-title"),
        &tile.title,
        text_style(theme.type_scale.body, Weight::Bare, false, Role::TextHi),
    )
    .elide()
    .min_width(0.0);
    let w = cell.w.min(at.w + CAPTION_PAST);
    let icon = tile.icon.as_ref();
    centred(view::row(caption_key()))
        .size(w, CAPTION_H)
        .gap(CAPTION_GAP)
        .justify(Justify::Center)
        .absolute(cell.x + (cell.w - w) / 2.0, top)
        .children(icon.map(|name| app_icon("kept-title-icon", name, CAPTION_ICON)))
        .child(title)
}

/// The picture of `tile` at `at` over its shadow, or a box with its icon
/// while it has none: that one is glass, as the tiles of the other menus.
fn face(tile: &Tile, at: Rect, shadow: Option<PixmapId>, theme: &Theme) -> View {
    let whole = centred(view::row(face_key()))
        .size(at.w, at.h)
        .absolute(at.x, at.y);
    if let Some((id, (w, h))) = tile.picture {
        let shadow = shadow.map(|id| {
            let reach = REACH as f32;
            let size = (at.w + 2.0 * reach, at.h + 2.0 * reach);
            let sides = (size.0 as u32, size.1 as u32);
            view::picture(Key::named("kept-shadow"), id, sides, 0.0)
                .size(size.0, size.1)
                .absolute(-reach, OFFSET - reach)
        });
        // The baked border lies outside the picture's own edge.
        let edge = BAKE_BORDER as f32;
        let pad = (edge * at.w / w.max(1) as f32, edge * at.h / h.max(1) as f32);
        let sides = (w + 2 * BAKE_BORDER, h + 2 * BAKE_BORDER);
        return whole.children(shadow).child(
            view::picture(Key::named("kept-picture"), id, sides, 0.0)
                .size(at.w + 2.0 * pad.0, at.h + 2.0 * pad.1)
                .absolute(-pad.0, -pad.1),
        );
    }
    let mark = match &tile.icon {
        Some(name) => app_icon("kept-icon", name, (icon::LG * 2.0).min(at.w).min(at.h)),
        None => view::text(
            Key::named("kept-initial"),
            &tile.initial,
            text_style(
                theme.type_scale.title,
                Weight::Semibold,
                false,
                Role::TextHi,
            ),
        ),
    };
    whole.justify(Justify::Center).child(mark)
}

/// What an input on the thumbnails asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Bring `window` back from `from`: in the body's coordinates as the body
    /// says it, in the output's as the Island hands it on.
    Restore {
        window: u64,
        from: Rect,
    },
    CloseWindow(u64),
}

/// The thumbnails on screen: a menu of the Island.
#[derive(Debug)]
pub struct KeptBody {
    theme: Theme,
    tiles: Vec<Tile>,
    shadows: Vec<Option<PixmapId>>,
    grid: Grid,
    /// The window a click brought back: the real one flies from its place.
    gone: Option<u64>,
    tree: Tree,
    pointer: Interaction,
}

impl KeptBody {
    pub(super) fn new(
        tiles: Vec<Tile>,
        place: &Place,
        settings: &IslandSettings,
        theme: &Theme,
        reduced: bool,
        now: Instant,
    ) -> KeptBody {
        let mut body = KeptBody {
            theme: theme.clone(),
            grid: grid(tiles.len(), place, settings),
            shadows: Vec::new(),
            tiles,
            gone: None,
            tree: Tree::new(reduced, theme),
            pointer: Interaction::new(),
        };
        body.build(now);
        body
    }

    fn build(&mut self, now: Instant) {
        let view = view_of(
            &self.tiles,
            &self.grid,
            &self.shadows,
            self.gone,
            &self.theme,
        );
        self.tree.apply(view, now);
    }

    /// Takes in what the windows are now; `shadow` gives the texture under a
    /// picture of its size.
    pub(super) fn show(
        &mut self,
        tiles: Vec<Tile>,
        place: &Place,
        settings: &IslandSettings,
        reduced: bool,
        now: Instant,
        mut shadow: impl FnMut((u32, u32)) -> Option<PixmapId>,
    ) {
        self.tree.set_reduced_motion(reduced);
        let grid = grid(tiles.len(), place, settings);
        let shadows: Vec<_> = tiles
            .iter()
            .zip(&grid.cells)
            .map(|(t, cell)| {
                let at = fitted(*cell, grid.thumb, t.proportion);
                t.picture.and_then(|_| shadow((at.w as u32, at.h as u32)))
            })
            .collect();
        if (&tiles, &grid, &shadows) != (&self.tiles, &self.grid, &self.shadows) {
            (self.tiles, self.grid, self.shadows) = (tiles, grid, shadows);
            self.build(now);
        }
    }

    /// Takes in a new theme; whether the look changed.
    pub fn set_theme(&mut self, theme: &Theme, now: Instant) -> bool {
        if self.theme == *theme {
            return false;
        }
        self.theme = theme.clone();
        self.tree.set_theme(theme);
        self.build(now);
        true
    }

    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        self.grid.size
    }

    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    pub fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    /// Lays the thumbnails out with `lay`.
    pub fn layout(&mut self, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        lay(&mut self.tree, self.grid.size);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "kept windows: layout fault");
        }
    }

    /// What the window of the node `id` paints over its title.
    pub(crate) fn face_of(&self, id: NodeId) -> Option<Face> {
        let window = self.window_of(self.tree.key_of(id))?;
        let tile = self.tiles.iter().find(|t| t.window == window)?;
        let (own, face) = (
            self.tree.rect(id),
            self.tree.rect(self.tree.child_keyed(id, face_key())?),
        );
        Some(Face {
            rect: Rect {
                x: face.x - own.x,
                y: face.y - own.y,
                ..face
            },
            radius: self.theme.radius_md,
            opaque: tile.picture.is_some(),
        })
    }

    /// The thumbnail of `window` in the body's coordinates.
    #[must_use]
    pub fn thumbnail(&self, window: u64) -> Option<Rect> {
        let at = self.place_of(window)?;
        let cell = *self.grid.cells.get(at)?;
        Some(fitted(cell, self.grid.thumb, self.tiles[at].proportion))
    }

    fn place_of(&self, window: u64) -> Option<usize> {
        self.tiles.iter().position(|t| t.window == window)
    }

    fn window_of(&self, key: Key) -> Option<u64> {
        let mut windows = self.tiles.iter().map(|t| t.window);
        windows.find(|id| tile_key(*id) == key)
    }

    /// Puts the focus on the thumbnail `at`, and shows it: on its own only Tab
    /// does.
    fn focus(&mut self, at: usize) {
        let Some(window) = self.tiles.get(at).map(|t| t.window) else {
            return;
        };
        let tab = InputEvent::Key {
            keysym: XKB_KEY_TAB,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 0,
        };
        self.pointer.note_key(&mut self.tree, &tab);
        self.pointer.focus_key(&mut self.tree, tile_key(window));
    }

    /// A list key on the thumbnail `at`.
    fn list_key(&mut self, at: usize, key: ListKey) -> Option<Act> {
        let last = self.grid.cells.len().saturating_sub(1);
        let columns = self.grid.columns;
        let to = match key {
            ListKey::Left => at.saturating_sub(1),
            ListKey::Right => at + 1,
            ListKey::Up => at.checked_sub(columns).unwrap_or(at),
            ListKey::Down if at + columns <= last => at + columns,
            ListKey::Home => 0,
            ListKey::End => last,
            ListKey::Delete => return self.tiles.get(at).map(|t| Act::CloseWindow(t.window)),
            _ => at,
        };
        self.focus(to.min(last));
        None
    }

    fn restore(&mut self, window: u64, now: Instant) -> Option<Act> {
        let from = self.thumbnail(window)?;
        self.gone = Some(window);
        self.build(now);
        Some(Act::Restore { window, from })
    }

    /// Handles `ev`, in the body's coordinates.
    pub fn input(&mut self, ev: &InputEvent, now: Instant) -> BodyOutcome {
        // The space between the thumbnails is as good as the space around them.
        if let InputEvent::PointerPress { x, y, .. } = *ev {
            if !self.grid.cells.iter().any(|cell| cell.contains(x, y)) {
                return BodyOutcome::Close;
            }
        }
        let lit = self.tree.highlight();
        let mut events = self.pointer.pointer(&mut self.tree, ev, now);
        events.extend(self.pointer.key(&mut self.tree, ev));
        if let InputEvent::Key {
            keysym: XKB_KEY_LEFT | XKB_KEY_RIGHT | XKB_KEY_UP | XKB_KEY_DOWN,
            pressed: true,
            ..
        } = ev
        {
            // Nothing has the focus yet: an arrow starts at the newest.
            if events.is_empty() {
                self.focus(0);
            }
        }
        if events.iter().any(|event| matches!(event, UiEvent::Escape)) {
            return BodyOutcome::Close;
        }
        let act = events.into_iter().find_map(|event| match event {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let window = self.window_of(key)?;
                self.restore(window, now)
            }
            UiEvent::MiddleClick(key) => self.window_of(key).map(Act::CloseWindow),
            UiEvent::Key(key, list, _) => {
                let at = self.place_of(self.window_of(key)?)?;
                self.list_key(at, list)
            }
            _ => None,
        });
        act.map_or(
            BodyOutcome::Keep {
                changed: lit != self.tree.highlight(),
            },
            BodyOutcome::Kept,
        )
    }
}

#[cfg(test)]
#[path = "body_tests.rs"]
mod tests;
