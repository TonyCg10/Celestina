//! The kept windows, opened: the thumbnails and titles of the minimized
//! windows under the Island, on a surface of their own. There is no frame:
//! the compositor's rule for [`NAMESPACE`] blurs what is behind and fades the
//! blur out over the margin, and the surface asks for no blur region.

use std::time::Instant;

use celestina_paint::{IconKey, Painter, PixmapId, Rect, Role, Theme, Weight};
use celestina_settings::island::IslandSettings;
use celestina_shell::{melibea::Window, thumbnail::BAKE_BORDER};
use celestina_tokens::generated::icon;
use celestina_ui::{
    view::{self, ViewKind},
    Interaction, Justify, Key, ListKey, Plate, Tree, UiEvent, View,
};
use celestina_wayland::{
    Anchoring, FrameCx, InputEvent, KeyboardInteractivity, Layer, LayerSpec, Margin, Modifiers,
    OutputId, SurfaceId,
};
use unicode_segmentation::UnicodeSegmentation;

use super::shadow::{OFFSET, REACH};
use crate::{
    copy,
    island::{
        pages::activity::truncate_title,
        view::{centred, text_style},
    },
    tray::menu::{XKB_KEY_DOWN, XKB_KEY_LEFT, XKB_KEY_RIGHT, XKB_KEY_TAB, XKB_KEY_UP},
};

/// The layer-shell namespace the compositor's rule names.
pub const NAMESPACE: &str = "celestina-island-scrim";

/// How much smaller the thumbnails get, step by step, until every row fits.
const SHRINK_STEP: f32 = 0.05;
const SMALLEST: f32 = 0.3;
/// What a box with nothing printable in its name shows.
const NO_INITIAL: &str = "?";

/// Where the thumbnails go on the surface, and how big it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub size: (u32, u32),
    /// Each window's thumbnail and title together, in surface coordinates.
    pub cells: Vec<Rect>,
    /// The box a thumbnail fits in, at the top of its cell.
    pub thumb: (f32, f32),
    pub columns: usize,
}

/// The height a title takes under its thumbnail.
fn caption_h(theme: &Theme) -> f32 {
    (theme.type_scale.caption * 1.5).ceil() + theme.spacing.xs
}

/// `count` thumbnails in centred rows on an output of `output` px, from `top`
/// down: at the size of the settings, smaller when the rows would pass the
/// output, and at the smallest only as many as fit. `caption` is the height of
/// a title.
#[must_use]
pub fn grid(
    count: usize,
    output: (f32, f32),
    top: f32,
    settings: &IslandSettings,
    caption: f32,
) -> Grid {
    let gap = settings.windows_gap as f32;
    let fade = settings.scrim_margin as f32;
    // What the thumbnails may take: the margin gives way before they do.
    let room = (
        (output.0 - 2.0 * gap).max(1.0),
        (output.1 - top - 2.0 * gap).max(1.0),
    );
    let full = (
        settings.windows_thumb_w as f32,
        settings.windows_thumb_h as f32,
    );
    let fitting = |length: f32, each: f32| (((length + gap) / (each + gap)) as usize).max(1);
    let mut share = 1.0;
    let (thumb, columns, rows_fit) = loop {
        let thumb = (
            (full.0 * share).round().clamp(1.0, room.0),
            (full.1 * share).round().max(1.0),
        );
        let columns = fitting(room.0, thumb.0);
        let rows_fit = fitting(room.1, thumb.1 + caption);
        if count.div_ceil(columns) <= rows_fit || share <= SMALLEST {
            break (thumb, columns, rows_fit);
        }
        share = (share - SHRINK_STEP).max(SMALLEST);
    };
    let count = count.min(columns.saturating_mul(rows_fit));
    let columns = columns.min(count).max(1);
    let rows = count.div_ceil(columns);
    let along = |n: usize, each: f32| n as f32 * each + n.saturating_sub(1) as f32 * gap;
    let cell = (thumb.0, thumb.1 + caption);
    let content = (along(columns, cell.0), along(rows, cell.1));
    let mut width = (content.0 + 2.0 * fade).min(output.0).max(1.0) as u32;
    // The compositor centres the surface: an odd rest would put it, and the
    // rectangle a window comes back from, half a pixel off.
    if (output.0.max(0.0) as u32).abs_diff(width) % 2 == 1 {
        width = width.saturating_sub(1).max(1);
    }
    let height = (gap + content.1 + fade.max(gap))
        .min(output.1 - top)
        .max(1.0) as u32;
    let cells = (0..count)
        .map(|n| {
            let (row, column) = (n / columns, n % columns);
            let here = (count - row * columns).min(columns);
            let left = (width as f32 - along(here, cell.0)) / 2.0;
            Rect {
                x: left + column as f32 * (cell.0 + gap),
                y: gap + row as f32 * (cell.1 + gap),
                w: cell.0,
                h: cell.1,
            }
        })
        .collect();
    Grid {
        size: (width, height),
        cells,
        thumb,
        columns,
    }
}

/// `proportion` fitted into the box of `cell`, centred, whole pixels.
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
        x: cell.x + ((thumb.0 - w) / 2.0).round(),
        y: cell.y + ((thumb.1 - h) / 2.0).round(),
        w,
        h,
    }
}

/// One kept window as the surface shows it.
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

/// The spec of the surface on `output`, `size` big. Its place under the Island
/// is its margin.
#[must_use]
pub fn spec(output: OutputId, size: (u32, u32)) -> LayerSpec {
    LayerSpec {
        output: Some(output),
        namespace: NAMESPACE,
        layer: Layer::Top,
        anchor: Anchoring::Top,
        size,
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::OnDemand,
    }
}

/// The view of `tiles` on `grid`; `shadows` holds one texture per tile.
fn body(tiles: &[Tile], grid: &Grid, shadows: &[Option<PixmapId>], theme: &Theme) -> View {
    let cells = tiles
        .iter()
        .zip(&grid.cells)
        .enumerate()
        .map(|(n, (t, cell))| {
            // Children of a cell are placed from its corner.
            let at = fitted(
                Rect {
                    x: 0.0,
                    y: 0.0,
                    ..*cell
                },
                grid.thumb,
                t.proportion,
            );
            let shadow = shadows.get(n).copied().flatten().map(|id| {
                let reach = REACH as f32;
                let size = (at.w + 2.0 * reach, at.h + 2.0 * reach);
                view::picture(
                    Key::named("kept-shadow"),
                    id,
                    (size.0 as u32, size.1 as u32),
                    0.0,
                )
                .size(size.0, size.1)
                .absolute(at.x - reach, at.y - reach + OFFSET)
            });
            let title = view::text(
                Key::named("kept-title"),
                &t.title,
                text_style(
                    theme.type_scale.caption,
                    Weight::Semibold,
                    false,
                    Role::TextHi,
                ),
            )
            .elide()
            .min_width(0.0);
            let caption = centred(view::row(Key::named("kept-caption")))
                .size(cell.w, cell.h - grid.thumb.1)
                .justify(Justify::Center)
                .absolute(0.0, grid.thumb.1)
                .child(title);
            view::row(tile_key(t.window))
                .size(cell.w, cell.h)
                .absolute(cell.x, cell.y)
                .radius(theme.radius_sm)
                .interactive()
                .focusable()
                .plate(Plate::Piece)
                .label(copy::bubble_restore(&t.title))
                .children(shadow)
                .child(face(t, at, theme))
                .child(caption)
        });
    view::col(Key::named("kept-windows"))
        .size(grid.size.0 as f32, grid.size.1 as f32)
        .children(cells)
}

/// The picture of `tile` at `at`, or a box with its icon while it has none.
fn face(tile: &Tile, at: Rect, theme: &Theme) -> View {
    if let Some((id, (w, h))) = tile.picture {
        // The baked border lies outside the picture's own edge.
        let edge = BAKE_BORDER as f32;
        let pad = (edge * at.w / w.max(1) as f32, edge * at.h / h.max(1) as f32);
        return view::picture(
            Key::named("kept-picture"),
            id,
            (w + 2 * BAKE_BORDER, h + 2 * BAKE_BORDER),
            0.0,
        )
        .size(at.w + 2.0 * pad.0, at.h + 2.0 * pad.1)
        .absolute(at.x - pad.0, at.y - pad.1);
    }
    let mark = match &tile.icon {
        Some(name) => {
            let size = (icon::LG * 2.0).min(at.w).min(at.h);
            View::new(
                Key::named("kept-icon"),
                ViewKind::Icon {
                    key: IconKey::Theme(name.clone()),
                    tint: None,
                    size,
                },
            )
            .size(size, size)
        }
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
    centred(view::row(Key::named("kept-box")))
        .size(at.w, at.h)
        .absolute(at.x, at.y)
        .radius(theme.radius_sm)
        .justify(Justify::Center)
        .fill(Role::Canvas)
        .stroke(Role::DividerStrong)
        .child(mark)
}

/// What an input on the surface asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Bring `window` back from `from`, in the output's coordinates.
    Restore {
        window: u64,
        from: Rect,
    },
    CloseWindow(u64),
    Dismiss,
}

/// The thumbnails on screen: where they are and what they show.
#[derive(Debug)]
pub struct Scrim {
    pub output: OutputId,
    pub output_name: String,
    pub surface: SurfaceId,
    /// Under it, over everything else: a press beside the thumbnails, on the
    /// Island too, only closes them.
    pub catcher: SurfaceId,
    /// Its output's size and where the surface starts, below the Island.
    pub(super) place: Place,
    grid: Grid,
    windows: Vec<u64>,
    proportions: Vec<(f32, f32)>,
    /// The margin and size last asked for.
    asked: Option<(u32, (u32, u32))>,
    tree: Tree,
    pointer: Interaction,
}

/// Where the surface goes on its output, logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub output: (f32, f32),
    pub top: u32,
}

impl Place {
    /// Under an Island that ends at `island_bottom`.
    #[must_use]
    pub fn under(island_bottom: f32, output: (u32, u32), settings: &IslandSettings) -> Place {
        let top = island_bottom.max(0.0).ceil() as u32 + settings.windows_offset_y;
        Place {
            output: (output.0 as f32, output.1 as f32),
            // Whatever the settings say, something of it is on the output.
            top: top.min(output.1 / 2),
        }
    }

    /// The grid of `count` windows here.
    #[must_use]
    pub fn grid(&self, count: usize, settings: &IslandSettings, theme: &Theme) -> Grid {
        grid(
            count,
            self.output,
            self.top as f32,
            settings,
            caption_h(theme),
        )
    }
}

/// The thumbnails fade in as they open.
fn entering_tree(reduced: bool, theme: &Theme) -> Tree {
    let mut tree = Tree::new(reduced, theme);
    tree.fade_in_first();
    tree
}

impl Scrim {
    pub(super) fn new(
        (output, output_name): (OutputId, String),
        surface: SurfaceId,
        catcher: SurfaceId,
        place: Place,
        theme: &Theme,
        reduced: bool,
    ) -> Scrim {
        Scrim {
            output,
            output_name,
            surface,
            catcher,
            place,
            grid: Grid {
                size: (1, 1),
                cells: Vec::new(),
                thumb: (1.0, 1.0),
                columns: 1,
            },
            windows: Vec::new(),
            proportions: Vec::new(),
            asked: None,
            tree: entering_tree(reduced, theme),
            pointer: Interaction::new(),
        }
    }

    /// Lays `tiles` out; `shadow` gives the texture under a box of its size.
    pub(super) fn show(
        &mut self,
        tiles: &[Tile],
        settings: &IslandSettings,
        theme: &Theme,
        now: Instant,
        mut shadow: impl FnMut((u32, u32)) -> Option<PixmapId>,
    ) {
        self.grid = self.place.grid(tiles.len(), settings, theme);
        self.windows = tiles.iter().map(|t| t.window).collect();
        self.proportions = tiles.iter().map(|t| t.proportion).collect();
        let shadows: Vec<_> = tiles
            .iter()
            .zip(&self.grid.cells)
            .map(|(t, cell)| {
                let at = fitted(*cell, self.grid.thumb, t.proportion);
                shadow((at.w as u32, at.h as u32))
            })
            .collect();
        let view = body(tiles, &self.grid, &shadows, theme);
        self.tree.apply(view, now);
    }

    pub(super) fn set_look(&mut self, theme: &Theme, reduced: bool) {
        self.tree.set_theme(theme);
        self.tree.set_reduced_motion(reduced);
    }

    /// The margin and the size to ask for, when they are not the last asked.
    fn take_due(&mut self) -> Option<(u32, (u32, u32))> {
        let due = (self.place.top, self.grid.size);
        (self.asked != Some(due)).then(|| {
            self.asked = Some(due);
            due
        })
    }

    pub(super) fn paint(&mut self, cx: &mut FrameCx<'_>, painter: &mut Painter) {
        if let Some((top, size)) = self.take_due() {
            cx.ctl.set_layer_margin(Margin {
                top: i32::try_from(top).unwrap_or(0),
                right: 0,
                bottom: 0,
                left: 0,
            });
            cx.ctl.set_layer_size(size);
        }
        let dpr = cx.scale as f32;
        // A layer surface starts with no blur and no input: both are declared.
        let whole = [Rect::whole(cx.size)];
        cx.ctl.set_blur_region(&whole);
        cx.ctl.set_input_region(&whole);
        painter.begin(cx.size, dpr, cx.blur_available);
        self.tree.layout(cx.size, painter.text(), dpr);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "kept windows: layout fault");
        }
        self.tree.paint(painter, cx.now);
        painter.end();
        if self.tree.is_animating(cx.now) {
            cx.ctl.request_redraw();
        }
    }

    /// The thumbnail of `window` in its output's coordinates.
    #[must_use]
    pub fn thumbnail(&self, window: u64) -> Option<Rect> {
        let at = self.windows.iter().position(|id| *id == window)?;
        let cell = *self.grid.cells.get(at)?;
        let thumb = fitted(cell, self.grid.thumb, *self.proportions.get(at)?);
        Some(Rect {
            x: thumb.x + (self.place.output.0 - self.grid.size.0 as f32) / 2.0,
            y: thumb.y + self.place.top as f32,
            ..thumb
        })
    }

    fn window_of(&self, key: Key) -> Option<u64> {
        self.windows.iter().copied().find(|id| tile_key(*id) == key)
    }

    /// Puts the focus on the thumbnail `at`, and shows it: on its own only Tab
    /// does.
    fn focus(&mut self, at: usize) {
        let Some(window) = self.windows.get(at) else {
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
        self.pointer.focus_key(&mut self.tree, tile_key(*window));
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
            ListKey::Delete => return self.windows.get(at).copied().map(Act::CloseWindow),
            _ => at,
        };
        self.focus(to.min(last));
        None
    }

    /// What `ev` asks for.
    pub(super) fn input(&mut self, ev: &InputEvent, now: Instant) -> Option<Act> {
        match *ev {
            InputEvent::FocusLost => return Some(Act::Dismiss),
            InputEvent::PointerPress { x, y, .. }
                if !self.grid.cells.iter().any(|cell| cell.contains(x, y)) =>
            {
                return Some(Act::Dismiss);
            }
            _ => {}
        }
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
        events.into_iter().find_map(|event| match event {
            UiEvent::Escape => Some(Act::Dismiss),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let window = self.window_of(key)?;
                let from = self.thumbnail(window)?;
                Some(Act::Restore { window, from })
            }
            UiEvent::MiddleClick(key) => self.window_of(key).map(Act::CloseWindow),
            UiEvent::Key(key, list, _) => {
                let window = self.window_of(key)?;
                let at = self.windows.iter().position(|id| *id == window)?;
                self.list_key(at, list)
            }
            _ => None,
        })
    }
}

#[cfg(test)]
#[path = "scrim_tests.rs"]
mod tests;
