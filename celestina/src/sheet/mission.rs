//! The mini mission control (CEL-D-022): one row per workspace that holds
//! windows, each window a tile as wide as its aspect asks, the rows wrapped
//! into lines when their tiles do not fit. [`layout`] gives the numbers,
//! logical px, and [`mission_view`] draws them from
//! [`crate::island::workspaces::mission_rows`]. Neither measures text: the
//! caller cuts the titles. [`MissionBody`] is the sheet body that holds the
//! view, cuts the titles and answers the pointer and the keyboard. A tile
//! whose window has a picture ([`Shot`], CEL-D-023) draws it over its icon;
//! the body only draws the pictures, the Island owns them.

use std::collections::HashMap;
use std::time::Instant;

use celestina_paint::{Painter, PixmapId, Role, TextStyle, Theme, Weight};
use celestina_ui::{fit_end, view, Held, Interaction, Key, Tree, UiEvent, View};
use celestina_wayland::InputEvent;
use taffy::{AlignItems, FlexWrap, JustifyContent};

use crate::{
    capture::windows::ShotWish,
    copy,
    island::{
        pages::activity::truncate_title,
        view::{centred, text_style},
        workspaces::{MissionRow, MissionWindow},
    },
    notifications::banners::line,
    pieces::workspaces,
    sheet::{
        shots::{self, ShotHolder},
        subtitle::{subtitle, SUBTITLE_H},
        workspaces::{current_row, window_icon},
        BodyOutcome, Measure,
    },
};

/// The narrowest and the widest the body gets.
pub const MIN_W: f32 = 280.0;
pub const MAX_W: f32 = 520.0;
/// The height of a tile's picture.
pub const PICTURE_H: f32 = 64.0;
/// The application icon's size in the picture and beside the title.
pub const APP_ICON: f32 = 24.0;
pub const TITLE_ICON: f32 = 14.0;
/// The gap between the picture and the title line, and between the title
/// line's icon and its text.
pub const CAPTION_GAP: f32 = 4.0;
pub const TITLE_GAP: f32 = 4.0;
/// The gap between tiles, along a line and between two lines.
pub const TILE_GAP: f32 = 8.0;
/// A row's padding on every side, and the gap after it.
pub const ROW_PAD: f32 = 8.0;
pub const ROW_GAP: f32 = 2.0;
/// The width of the workspace's number and the gap before the tiles.
pub const NUMBER_W: f32 = 18.0;
pub const NUMBER_GAP: f32 = 8.0;
/// The padding around the rows, and above the subtitle.
pub const PAD: f32 = 8.0;
pub const TOP_PAD: f32 = 4.0;
/// The aspect a tile takes for a window without a usable size.
pub const UNSIZED: (i32, i32) = (16, 10);
/// The narrowest tile a row with room for it draws.
const MIN_TILE_W: f32 = 64.0;
/// What a row spends of its width on anything but its tiles.
const ROW_CHROME: f32 = 2.0 * ROW_PAD + NUMBER_W + NUMBER_GAP;
/// The tiles' room in a row of the widest body.
const ROOM_MAX: f32 = MAX_W - 2.0 * PAD - ROW_CHROME;

/// The title line's height: one line of the caption.
#[must_use]
pub fn title_h(theme: &Theme) -> f32 {
    line(theme.type_scale.caption)
}

/// A tile's height: the picture and its title line.
#[must_use]
pub fn tile_h(theme: &Theme) -> f32 {
    PICTURE_H + CAPTION_GAP + title_h(theme)
}

/// The outline of the focused window's picture.
const FOCUS_STROKE_W: f32 = 1.5;
/// How far beyond a tile its keyboard focus ring reaches: half the gap
/// between tiles, clear of the caption and of the focused window's outline.
const FOCUS_RING_OUTSET: f32 = 4.0;

/// A window's picture as a tile draws it: the texture and its size in
/// pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: PixmapId,
    pub size: (u32, u32),
}

/// The pictures of the tiles, by window id.
pub type Shots = HashMap<u64, Shot>;

/// How a tile is held: the pointer lifts its picture, never the tile itself.
const QUIET: Held = Held {
    quiet: true,
    inside: 1.0,
};

/// The mission control's root.
#[must_use]
pub fn list_key() -> Key {
    Key::named("mc-list")
}

/// The row of `workspace`.
#[must_use]
pub fn row_key(workspace: u64) -> Key {
    Key::indexed("mc-row", workspace)
}

/// The box of the number of `workspace`.
#[must_use]
pub fn number_key(workspace: u64) -> Key {
    Key::indexed("mc-number", workspace)
}

/// The tiles of `workspace`.
#[must_use]
pub fn tiles_key(workspace: u64) -> Key {
    Key::indexed("mc-tiles", workspace)
}

/// The tile of `window`.
#[must_use]
pub fn tile_key(window: u64) -> Key {
    Key::indexed("mc-tile", window)
}

/// The picture of the tile of `window`.
#[must_use]
pub fn picture_key(window: u64) -> Key {
    Key::indexed("mc-picture", window)
}

/// The picture of `window` in its tile's picture box.
#[must_use]
pub fn shot_key(window: u64) -> Key {
    Key::indexed("mc-shot", window)
}

/// What lies over the picture of `window`: the hover and the focus outline.
#[must_use]
pub fn shot_over_key(window: u64) -> Key {
    Key::indexed("mc-shot-over", window)
}

/// The count of windows beside the subtitle.
#[must_use]
pub fn count_key() -> Key {
    Key::named("mc-count")
}

/// The width of the tile of a window of `size` in a row with `room` for its
/// tiles: the picture's height times the window's aspect ([`UNSIZED`] when a
/// side is not positive), 64 at least and never more than `room`.
#[must_use]
pub fn tile_width(size: (i32, i32), room: f32) -> f32 {
    let (w, h) = if size.0 > 0 && size.1 > 0 {
        size
    } else {
        UNSIZED
    };
    let asked = (f64::from(PICTURE_H) * f64::from(w) / f64::from(h)).round() as f32;
    let width = if asked.is_finite() {
        asked.max(MIN_TILE_W)
    } else {
        MIN_TILE_W
    };
    width.min(room.max(0.0))
}

/// Where the mission control's rows and tiles go, logical px.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The body's size.
    pub size: (f32, f32),
    /// The room a row has for its tiles.
    pub room: f32,
    /// Every tile's window id and width, in row order.
    pub tiles: Vec<(u64, f32)>,
    /// How many lines each row's tiles take.
    pub lines: Vec<usize>,
}

/// The layout of `rows`: the body is as wide as its widest row on one line,
/// between [`MIN_W`] and [`MAX_W`], and as tall as the subtitle, the rows
/// with their lines, the gap after each of them and the padding.
#[must_use]
pub fn layout(theme: &Theme, rows: &[MissionRow]) -> Layout {
    let widths: Vec<Vec<f32>> = rows
        .iter()
        .map(|row| {
            row.windows
                .iter()
                .map(|window| tile_width(window.size, ROOM_MAX))
                .collect()
        })
        .collect();
    let widest = widths
        .iter()
        .map(|row| {
            let gaps = row.len().saturating_sub(1) as f32;
            ROW_CHROME + row.iter().sum::<f32>() + TILE_GAP * gaps
        })
        .fold(0.0, f32::max);
    let width = (widest + 2.0 * PAD).clamp(MIN_W, MAX_W);
    // No tile is wider than this: the body holds the widest of them up to
    // [`MAX_W`], where the room is [`ROOM_MAX`].
    let room = width - 2.0 * PAD - ROW_CHROME;
    let lines: Vec<usize> = widths.iter().map(|row| line_count(row, room)).collect();
    let rows_h: f32 = lines
        .iter()
        .map(|&n| {
            let n = n as f32;
            2.0 * ROW_PAD + n * tile_h(theme) + (n - 1.0) * TILE_GAP + ROW_GAP
        })
        .sum();
    let tiles = rows
        .iter()
        .flat_map(|row| &row.windows)
        .map(|window| window.id)
        .zip(widths.into_iter().flatten())
        .collect();
    Layout {
        size: (width, TOP_PAD + SUBTITLE_H + rows_h + PAD),
        room,
        tiles,
        lines,
    }
}

/// How many lines tiles of `widths` take in `room`: a line takes tiles while
/// they and their gaps fit, and always at least one. A row has at least one
/// line.
fn line_count(widths: &[f32], room: f32) -> usize {
    let mut lines = 1;
    let mut used: Option<f32> = None;
    for &width in widths {
        used = Some(match used {
            Some(line) if line + TILE_GAP + width <= room => line + TILE_GAP + width,
            Some(_) => {
                lines += 1;
                width
            }
            None => width,
        });
    }
    lines
}

/// The body: the subtitle with `count`, the output's windows, then one row
/// per entry of `rows`, in the order given, sized by `layout`, which is
/// [`layout`] of the same rows. `titles` are the cut titles in the order of
/// [`Layout::tiles`]; a window without one shows its whole title. `hovered` is
/// the window under the pointer. A tile with an entry in `shots` draws that
/// picture.
#[must_use]
pub fn mission_view(
    theme: &Theme,
    rows: &[MissionRow],
    count: usize,
    layout: &Layout,
    titles: &[String],
    hovered: Option<u64>,
    shots: &Shots,
) -> View {
    let count = view::text(
        count_key(),
        &copy::window_count(count),
        text_style(
            theme.type_scale.caption,
            Weight::Regular,
            true,
            Role::TextLo,
        ),
    );
    let mut list = view::col(list_key())
        .width(layout.size.0)
        .padding_sides(TOP_PAD, PAD, PAD)
        .gap(ROW_GAP)
        .child(subtitle(
            theme,
            &workspaces::face(),
            copy::WORKSPACES_FALLBACK,
            Some(count),
        ));
    for row in rows {
        list = list.child(row_view(theme, row, layout, titles, hovered, shots));
    }
    list
}

/// A workspace's number and its tiles; the active one is marked.
fn row_view(
    theme: &Theme,
    row: &MissionRow,
    layout: &Layout,
    titles: &[String],
    hovered: Option<u64>,
    shots: &Shots,
) -> View {
    let mut number = centred(view::row(number_key(row.id)))
        .size(NUMBER_W, PICTURE_H)
        .child(view::text(
            Key::indexed("mc-number-text", row.id),
            &row.idx.to_string(),
            text_style(theme.type_scale.body, Weight::Regular, true, Role::TextLo),
        ));
    number.style.justify_content = JustifyContent::CENTER;
    let mut tiles = view::row(tiles_key(row.id))
        .width(layout.room)
        .gap(TILE_GAP);
    tiles.style.flex_wrap = FlexWrap::Wrap;
    for window in &row.windows {
        let placed = layout
            .tiles
            .iter()
            .enumerate()
            .find(|(_, (id, _))| *id == window.id);
        let width = placed.map_or_else(
            || tile_width(window.size, layout.room),
            |(_, &(_, width))| width,
        );
        let title = placed
            .and_then(|(n, _)| titles.get(n))
            .map_or(window.title.as_str(), String::as_str);
        tiles = tiles.child(tile_view(
            theme,
            window,
            width,
            title,
            hovered == Some(window.id),
            shots.get(&window.id),
        ));
    }
    let mut v = view::row(row_key(row.id))
        .padding(ROW_PAD)
        .gap(NUMBER_GAP)
        .radius(theme.radius_button);
    v.style.align_items = AlignItems::FLEX_START;
    v = v.child(number).child(tiles);
    if row.active {
        let mark = Key::indexed("mission-row-mark", row.id);
        v = current_row(v, mark, theme.radius_button);
    }
    v
}

/// A window's tile: its picture, which holds the application's icon, and the
/// title line under it. With a `shot` the picture box also holds the window's
/// picture over the icon and, over that, the hover and the focus outline.
fn tile_view(
    theme: &Theme,
    window: &MissionWindow,
    width: f32,
    title: &str,
    hovered: bool,
    shot: Option<&Shot>,
) -> View {
    let icon = window.icon.as_deref();
    let fill = if hovered {
        Role::ControlHover
    } else {
        Role::ControlFill
    };
    let mut picture = centred(view::row(picture_key(window.id)))
        .size(width, PICTURE_H)
        .radius(theme.radius_sm)
        .fill(fill)
        .child(window_icon(
            Key::indexed("mc-icon", window.id),
            icon,
            APP_ICON,
        ));
    picture.style.justify_content = JustifyContent::CENTER;
    if window.focused {
        picture = picture.stroke(Role::Accent).stroke_width(FOCUS_STROKE_W);
    }
    if let Some(shot) = shot {
        picture = picture.children(shot_views(theme, window, width, hovered, shot));
    }
    let caption = centred(view::row(Key::indexed("mc-caption", window.id)))
        .height(title_h(theme))
        .padding_xy(TITLE_GAP, 0.0)
        .gap(TITLE_GAP)
        .child(window_icon(
            Key::indexed("mc-caption-icon", window.id),
            icon,
            TITLE_ICON,
        ))
        .child(view::text(
            Key::indexed("mc-title", window.id),
            title,
            caption_style(theme),
        ));
    view::col(tile_key(window.id))
        .width(width)
        .gap(CAPTION_GAP)
        .radius(theme.radius_sm)
        .interactive()
        .focusable()
        .ring_outside(FOCUS_RING_OUTSET)
        .child(picture)
        .child(caption)
}

/// A tile's picture and what lies over it, both covering the picture box
/// and appearing and leaving at once.
fn shot_views(
    theme: &Theme,
    window: &MissionWindow,
    width: f32,
    hovered: bool,
    shot: &Shot,
) -> [View; 2] {
    let picture = view::picture(shot_key(window.id), shot.id, shot.size, theme.radius_sm);
    let mut over = view::row(shot_over_key(window.id)).radius(theme.radius_sm);
    if hovered {
        over = over.fill(Role::ControlFill);
    }
    if window.focused {
        over = over.stroke(Role::Accent).stroke_width(FOCUS_STROKE_W);
    }
    [picture, over].map(|v| v.size(width, PICTURE_H).absolute(0.0, 0.0).at_once())
}

/// The style of a tile's title.
fn caption_style(theme: &Theme) -> TextStyle {
    text_style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextHi,
    )
}

/// The mini mission control shown as a capsule sheet: the view's tree and its
/// pointer and keyboard state. A tile chosen is a window to focus.
pub struct MissionBody {
    theme: Theme,
    rows: Vec<MissionRow>,
    /// The output's windows, which may be more than `rows` hold.
    count: usize,
    /// [`layout`] of `rows`.
    layout: Layout,
    /// The titles the tiles show, in the order of [`Layout::tiles`].
    titles: Vec<String>,
    /// The titles are not cut to the tiles shown now: new rows or a new theme
    /// came in since the last [`MissionBody::fit`].
    uncut: bool,
    /// The window whose tile is under the pointer.
    hovered: Option<u64>,
    /// The process-unique number of this opening of the menu.
    opening: u64,
    /// The pictures the tiles draw.
    shots: Shots,
    tree: Tree,
    input: Interaction,
}

impl std::fmt::Debug for MissionBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ids: Vec<u64> = self.layout.tiles.iter().map(|&(id, _)| id).collect();
        f.debug_struct("MissionBody")
            .field("size", &self.layout.size)
            .field("tiles", &ids)
            .finish_non_exhaustive()
    }
}

impl MissionBody {
    /// The body showing `rows` under a count of `count` windows. The titles
    /// are cut to their tiles at the next [`MissionBody::fit`].
    #[must_use]
    pub fn new(
        theme: &Theme,
        reduced: bool,
        rows: Vec<MissionRow>,
        count: usize,
        now: Instant,
    ) -> Self {
        let mut body = MissionBody {
            theme: theme.clone(),
            rows: Vec::new(),
            count: 0,
            layout: layout(theme, &[]),
            titles: Vec::new(),
            uncut: true,
            hovered: None,
            opening: shots::next_opening(),
            shots: Shots::new(),
            tree: Tree::new(reduced, theme),
            input: Interaction::new(),
        };
        body.apply(rows, count, now);
        body
    }

    /// Shows `rows` and `count`: what the pointer and keyboard held stays, the sheet
    /// follows the new size. A window with the same title keeps its cut until
    /// the next fit.
    pub fn apply(&mut self, rows: Vec<MissionRow>, count: usize, now: Instant) {
        let next = layout(&self.theme, &rows);
        let titles = rows
            .iter()
            .flat_map(|row| &row.windows)
            .map(|window| {
                self.cut_of(window)
                    .map_or_else(|| truncate_title(&window.title), str::to_owned)
            })
            .collect();
        let old = std::mem::replace(&mut self.layout, next);
        // The same rows keep their cuts: nothing is measured again.
        self.uncut |= self.rows != rows;
        self.rows = rows;
        self.count = count;
        self.titles = titles;
        self.hovered = self.hovered.filter(|&id| self.shows(id));
        self.show(now);
        let highlight = self.tree.highlight();
        for (id, _) in old.tiles {
            let key = tile_key(id);
            // A tile that goes while the pointer is on it stays quiet as it
            // fades out.
            let lit = [highlight.hovered, highlight.pressed]
                .into_iter()
                .flatten()
                .any(|node| self.tree.key_of(node) == key);
            if !lit {
                self.tree.set_held(key, None);
            }
        }
        for &(id, _) in &self.layout.tiles {
            self.tree.set_held(tile_key(id), Some(QUIET));
        }
    }

    /// The body's size, logical px.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        self.layout.size
    }

    /// This opening of the menu: a number no other body of the process has,
    /// from 1.
    #[must_use]
    pub fn opening(&self) -> u64 {
        self.opening
    }

    /// Draws `shot` in the tile of `window`; `false`, and nothing kept, when
    /// the window has no tile.
    pub fn set_shot(&mut self, window: u64, shot: Shot, now: Instant) -> bool {
        if !self.shows(window) {
            return false;
        }
        self.shots.insert(window, shot);
        self.show(now);
        true
    }

    /// Whether a picture is kept for `window` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn has_shot(&self, window: u64) -> bool {
        self.shots.contains_key(&window)
    }

    /// Forgets the pictures of windows whose tile has gone and has faded
    /// out by `now` (nothing draws them any more); the windows forgotten.
    pub fn take_gone_shots(&mut self, now: Instant) -> Vec<u64> {
        let faded = |window: u64| {
            self.tree
                .node_by_key(tile_key(window))
                .is_none_or(|node| self.tree.effective_opacity(node, now) <= 0.0)
        };
        let gone: Vec<u64> = self
            .shots
            .keys()
            .copied()
            .filter(|&window| !self.shows(window) && faded(window))
            .collect();
        for window in &gone {
            self.shots.remove(window);
        }
        gone
    }

    /// Forgets every picture: the tiles show their icons again.
    pub fn clear_shots(&mut self, now: Instant) {
        if !self.shots.is_empty() {
            self.shots.clear();
            self.show(now);
        }
    }

    /// The tiles in the order shown, each with its picture box in device
    /// pixels at `dpr` (1 when it is not a positive number):
    /// `ceil(width * dpr)` by `ceil(64 * dpr)`.
    #[must_use]
    pub fn wishes(&self, dpr: f32) -> Vec<ShotWish> {
        let dpr = if dpr.is_finite() && dpr > 0.0 {
            dpr
        } else {
            1.0
        };
        let device = |logical: f32| (logical * dpr).ceil() as u32;
        self.layout
            .tiles
            .iter()
            .map(|&(window, width)| ShotWish {
                window,
                tile: (device(width), device(PICTURE_H)),
            })
            .collect()
    }

    /// The titles the tiles show, in row order (tests).
    #[cfg(test)]
    #[must_use]
    pub fn titles(&self) -> &[String] {
        &self.titles
    }

    /// The view the tree was last built from (tests).
    #[cfg(test)]
    #[must_use]
    pub fn shown_view(&self) -> View {
        mission_view(
            &self.theme,
            &self.rows,
            self.count,
            &self.layout,
            &self.titles,
            self.hovered,
            &self.shots,
        )
    }

    /// The cut title shown for `window`, when it was shown with the same
    /// title.
    fn cut_of(&self, window: &MissionWindow) -> Option<&str> {
        self.rows
            .iter()
            .flat_map(|row| &row.windows)
            .zip(&self.titles)
            .find(|(old, _)| old.id == window.id && old.title == window.title)
            .map(|(_, cut)| cut.as_str())
    }

    /// Whether `window` has a tile.
    fn shows(&self, window: u64) -> bool {
        self.layout.tiles.iter().any(|&(id, _)| id == window)
    }

    /// The window of the tile keyed `key`, when it is one.
    fn window_of(&self, key: Key) -> Option<u64> {
        self.layout
            .tiles
            .iter()
            .map(|&(id, _)| id)
            .find(|&id| tile_key(id) == key)
    }

    /// Builds the tree from the rows, the titles and the hovered tile.
    fn show(&mut self, now: Instant) {
        let view = mission_view(
            &self.theme,
            &self.rows,
            self.count,
            &self.layout,
            &self.titles,
            self.hovered,
            &self.shots,
        );
        self.tree.apply(view, now);
    }

    /// Cuts every title to the width of its tile with `measure`; whether a
    /// title changed. With the same rows and theme as the last fit nothing is
    /// measured; any change of them measures every title again.
    pub fn fit(&mut self, now: Instant, measure: &mut Measure<'_>) -> bool {
        if !std::mem::take(&mut self.uncut) {
            return false;
        }
        let style = caption_style(&self.theme);
        let titles: Vec<String> = self
            .rows
            .iter()
            .flat_map(|row| &row.windows)
            .zip(&self.layout.tiles)
            .map(|(window, &(_, width))| {
                // The caption keeps clear of the tile's hover fill.
                let room = (width - TITLE_ICON - 3.0 * TITLE_GAP).max(0.0);
                fit_end(&truncate_title(&window.title), room, |text| {
                    measure(text, &style, None).0
                })
            })
            .collect();
        if titles == self.titles {
            return false;
        }
        self.titles = titles;
        self.show(now);
        true
    }

    /// Takes in a new theme; whether it changed.
    pub(super) fn set_theme(&mut self, theme: &Theme, now: Instant) -> bool {
        if *theme == self.theme {
            return false;
        }
        self.theme = theme.clone();
        self.layout = layout(theme, &self.rows);
        self.uncut = true;
        self.tree.set_theme(theme);
        self.show(now);
        true
    }

    pub(super) fn input(&mut self, ev: &InputEvent, now: Instant) -> BodyOutcome {
        let before = self.tree.highlight();
        let events = match ev {
            InputEvent::Key { .. } | InputEvent::KeyRepeat { .. } | InputEvent::FocusLost => {
                self.input.key(&mut self.tree, ev)
            }
            InputEvent::PopupClosed { .. } | InputEvent::FocusEnter { .. } => Vec::new(),
            _ => self.input.pointer(&mut self.tree, ev, now),
        };
        let mut changed = events.iter().any(|e| !matches!(e, UiEvent::Key(..)))
            || self.tree.highlight() != before;
        for event in events {
            match event {
                UiEvent::Escape => return BodyOutcome::Close,
                UiEvent::Click(key) | UiEvent::Activate(key) => {
                    if let Some(id) = self.window_of(key) {
                        return BodyOutcome::FocusWindow(id);
                    }
                }
                UiEvent::HoverChanged(..)
                | UiEvent::Scroll(..)
                | UiEvent::FieldChanged(_)
                | UiEvent::SliderChanged(..)
                | UiEvent::Key(..)
                | UiEvent::DragStart(_)
                | UiEvent::DragEnded { .. }
                | UiEvent::DropHover { .. }
                | UiEvent::EditorChanged(_)
                | UiEvent::MiddleClick(_)
                | UiEvent::Dropped { .. }
                | UiEvent::NoticeAction(_)
                | UiEvent::Pointer(..) => {}
            }
        }
        let hovered = self
            .tree
            .highlight()
            .hovered
            .and_then(|node| self.window_of(self.tree.key_of(node)));
        if hovered != self.hovered {
            self.hovered = hovered;
            self.show(now);
            changed = true;
        }
        BodyOutcome::Keep { changed }
    }

    /// Lays the body out in its own size with `lay`.
    pub(super) fn layout(&mut self, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        lay(&mut self.tree, self.layout.size);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "mission control sheet: layout fault");
        }
    }

    pub(super) fn paint(&mut self, painter: &mut Painter, now: Instant) {
        self.tree.paint(painter, now);
    }

    pub(super) fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    pub(super) fn tree(&self) -> &Tree {
        &self.tree
    }

    pub(super) fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now)
    }
}

/// Mission control always wants the pictures of its tiles.
impl ShotHolder for MissionBody {
    fn opening(&self) -> u64 {
        MissionBody::opening(self)
    }

    fn ready(&self, _now: Instant) -> bool {
        true
    }

    fn wishes(&self, dpr: f32) -> Vec<ShotWish> {
        MissionBody::wishes(self, dpr)
    }

    fn set_shot(&mut self, window: u64, shot: Shot, now: Instant) -> bool {
        MissionBody::set_shot(self, window, shot, now)
    }

    fn take_gone_shots(&mut self, now: Instant) -> Vec<u64> {
        MissionBody::take_gone_shots(self, now)
    }

    fn forget_shot(&mut self, window: u64, now: Instant) {
        if self.shots.remove(&window).is_some() {
            self.show(now);
        }
    }

    fn clear_shots(&mut self, now: Instant) {
        MissionBody::clear_shots(self, now);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_paint::{IconKey, Rect, TextStyle};
    use celestina_ui::{Tree, ViewKind, ELLIPSIS};
    use celestina_wayland::{InputEvent, Modifiers};

    use super::*;
    use crate::{
        island::{
            pages::activity::MAX_TITLE_GRAPHEMES,
            workspaces::{mission_rows, MissionWindow},
        },
        providers::niri::{NiriModel, Window, Workspace},
        sheet::subtitle,
    };

    fn row(id: u64, idx: u8, active: bool, sizes: &[(i32, i32)]) -> MissionRow {
        MissionRow {
            id,
            idx,
            active,
            windows: (0u64..)
                .zip(sizes)
                .map(|(n, &size)| MissionWindow {
                    id: id * 100 + n,
                    title: String::new(),
                    icon: None,
                    focused: false,
                    size,
                })
                .collect(),
        }
    }

    #[test]
    fn tile_width_follows_the_aspect() {
        for (size, width) in [
            ((1240, 1000), 79.0),
            ((600, 1000), 64.0),
            ((1840, 1000), 118.0),
            ((1600, 1000), 102.0),
            ((0, 0), 102.0),
            ((-5, 10), 102.0),
            ((10, -5), 102.0),
            ((i32::MIN, i32::MIN), 102.0),
            ((10000, 100), 462.0),
            ((i32::MAX, 1), 462.0),
            ((1, i32::MAX), 64.0),
            ((i32::MAX, i32::MAX), 64.0),
        ] {
            assert_eq!(tile_width(size, 462.0), width, "{size:?}");
        }
        assert_eq!(tile_width((1600, 1000), 50.0), 50.0);
        assert_eq!(tile_width((1600, 1000), -3.0), 0.0);
    }

    #[test]
    fn the_previews_four_workspaces_make_a_286_by_452_window() {
        let rows = [
            row(1, 1, true, &[(1240, 1000), (600, 1000)]),
            row(2, 2, false, &[(1840, 1000)]),
            row(3, 3, false, &[(1220, 1000), (600, 1000), (600, 1000)]),
            row(5, 5, false, &[(1840, 1000), (1600, 1000)]),
        ];
        let l = layout(&Theme::dark(), &rows);
        assert_eq!(l.size, (286.0, 452.0));
        assert_eq!(l.room, 228.0);
        assert_eq!(l.lines, [1, 1, 1, 1]);
        assert_eq!(
            l.tiles,
            [
                (100, 79.0),
                (101, 64.0),
                (200, 118.0),
                (300, 78.0),
                (301, 64.0),
                (302, 64.0),
                (500, 118.0),
                (501, 102.0),
            ]
        );
    }

    #[test]
    fn a_row_wraps_when_its_tiles_do_not_fit() {
        let l = layout(&Theme::dark(), &[row(1, 1, true, &[(1600, 1000); 7])]);
        assert_eq!(l.size, (520.0, 242.0));
        assert_eq!(l.room, 462.0);
        // Four tiles, then three.
        assert_eq!(l.lines, [2]);
    }

    #[test]
    fn a_line_takes_the_tiles_that_fill_the_room_exactly() {
        // 462 = 150 + 8 + 146 + 8 + 150: three tiles on one line, the
        // fourth on the next.
        let sizes = [(150, 64), (146, 64), (150, 64), (64, 64)];
        let l = layout(&Theme::dark(), &[row(1, 1, true, &sizes)]);
        assert_eq!(l.room, 462.0);
        assert_eq!(l.lines, [2]);
        assert_eq!(
            layout(&Theme::dark(), &[row(1, 1, true, &sizes[..3])]).lines,
            [1]
        );
    }

    #[test]
    fn a_small_content_keeps_the_minimum_width() {
        let l = layout(&Theme::dark(), &[row(1, 1, true, &[(1000, 1000)])]);
        assert_eq!(l.size, (280.0, 152.0));
        assert_eq!(l.lines, [1]);
    }

    #[test]
    fn no_tile_is_wider_than_its_room() {
        let cases: [&[(i32, i32)]; 4] = [
            &[(10000, 100)],
            &[(i32::MAX, 1), (1, i32::MAX), (0, 0)],
            &[(1600, 1000), (i32::MIN, i32::MAX), (600, 1000)],
            &[(3400, 1000)],
        ];
        for sizes in cases {
            let l = layout(
                &Theme::dark(),
                &[row(1, 1, true, sizes), row(2, 2, false, &[(1600, 1000)])],
            );
            assert!(l.size.0.is_finite() && l.size.1.is_finite() && l.room.is_finite());
            for (id, width) in &l.tiles {
                assert!(width.is_finite() && *width <= l.room, "{id}: {width}");
            }
        }
    }

    #[test]
    fn no_rows_is_only_the_chrome() {
        let l = layout(&Theme::dark(), &[]);
        assert_eq!(l.size, (280.0, 52.0));
        assert!(l.tiles.is_empty() && l.lines.is_empty());
    }

    #[test]
    fn a_row_without_windows_takes_one_line() {
        let l = layout(&Theme::dark(), &[row(1, 1, true, &[])]);
        assert_eq!(l.size, (280.0, 152.0));
        assert_eq!(l.lines, [1]);
    }

    /// The preview's four workspaces: workspace 1 active, window 100 focused
    /// and the only one with a `.desktop` icon.
    fn preview() -> [MissionRow; 4] {
        let mut rows = [
            row(1, 1, true, &[(1240, 1000), (600, 1000)]),
            row(2, 2, false, &[(1840, 1000)]),
            row(3, 3, false, &[(1220, 1000), (600, 1000), (600, 1000)]),
            row(5, 5, false, &[(1840, 1000), (1600, 1000)]),
        ];
        let first = &mut rows[0].windows[0];
        first.title = "Claude".to_owned();
        first.icon = Some("claude-desktop".to_owned());
        first.focused = true;
        rows
    }

    /// The windows `rows` hold.
    fn count_of(rows: &[MissionRow]) -> usize {
        rows.iter().map(|row| row.windows.len()).sum()
    }

    fn view_of(rows: &[MissionRow], titles: &[String], hovered: Option<u64>) -> View {
        shot_view(rows, titles, hovered, &Shots::new())
    }

    fn shot_view(
        rows: &[MissionRow],
        titles: &[String],
        hovered: Option<u64>,
        shots: &Shots,
    ) -> View {
        mission_view(
            &Theme::dark(),
            rows,
            count_of(rows),
            &layout(&Theme::dark(), rows),
            titles,
            hovered,
            shots,
        )
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    fn node(v: &View, key: Key) -> &View {
        find(v, key).expect("node")
    }

    fn text_of(v: &View) -> (&str, TextStyle) {
        match &v.kind {
            ViewKind::Text { text, style, .. } => (text, *style),
            other => panic!("not text: {other:?}"),
        }
    }

    /// A box's fill, stroke, stroke width and radius.
    fn paint_of(v: &View) -> (Option<Role>, Option<Role>, f32, f32) {
        match v.kind {
            ViewKind::Box {
                fill,
                stroke,
                stroke_width,
                radius,
                ..
            } => (fill, stroke, stroke_width, radius),
            ref other => panic!("not a box: {other:?}"),
        }
    }

    fn sized(v: &View, w: f32, h: f32) -> bool {
        v.style.size.width == taffy::Dimension::length(w)
            && v.style.size.height == taffy::Dimension::length(h)
    }

    #[test]
    fn the_subtitle_counts_the_windows() {
        let theme = Theme::dark();
        let v = view_of(&preview(), &[], None);
        assert_eq!(v.key, list_key());
        let sub = &v.children[0];
        assert_eq!(sub.key, subtitle::row_key());
        assert!(matches!(
            node(sub, subtitle::icon_key()).kind,
            ViewKind::Icon {
                key: IconKey::Semantic("view-grid"),
                ..
            }
        ));
        assert_eq!(
            text_of(node(sub, subtitle::text_key())).0,
            copy::WORKSPACES_FALLBACK
        );
        let trailing = sub.children.last().expect("trailing");
        assert_eq!(trailing.key, count_key());
        let (text, style) = text_of(trailing);
        assert_eq!(text, copy::window_count(8));
        assert_eq!(style.size, theme.type_scale.caption);
        assert_eq!(style.size, 11.0);
        assert_eq!(style.role, Role::TextLo);
        assert!(style.tabular);
        let keys: Vec<Key> = v.children[1..].iter().map(|c| c.key).collect();
        assert_eq!(keys, [1, 2, 3, 5].map(row_key));
    }

    #[test]
    fn a_row_shows_its_number_and_the_active_one_is_marked() {
        let theme = Theme::dark();
        let v = view_of(&preview(), &[], None);
        let active = node(&v, row_key(1));
        assert_eq!(
            paint_of(active),
            (Some(Role::SelectedWash), None, 1.0, theme.radius_button)
        );
        let other = node(&v, row_key(2));
        assert_eq!(paint_of(other), (None, None, 1.0, theme.radius_button));
        for r in [active, other] {
            assert!(!r.interactive && !r.focusable);
            assert_eq!(r.style.align_items, AlignItems::FLEX_START);
        }
        let keys: Vec<Key> = active.children.iter().map(|c| c.key).collect();
        let mark = Key::indexed("mission-row-mark", 1);
        assert_eq!(keys, [number_key(1), tiles_key(1), mark]);

        // A named workspace shows its index, not its name.
        let model = NiriModel {
            workspaces: vec![Workspace {
                id: 3,
                idx: 3,
                name: Some("web".to_owned()),
                output: Some("DP-1".to_owned()),
                is_active: false,
                is_focused: false,
                columns: 0,
            }],
            windows: vec![Window {
                id: 30,
                workspace_id: Some(3),
                ..Default::default()
            }],
            ..Default::default()
        };
        let v = view_of(&mission_rows(&model, "DP-1"), &[], None);
        let number = node(&v, number_key(3));
        assert!(sized(number, 18.0, PICTURE_H));
        assert!(!number.interactive && !number.focusable);
        assert_eq!(number.style.align_items, AlignItems::CENTER);
        assert_eq!(number.style.justify_content, JustifyContent::CENTER);
        assert_eq!(number.children.len(), 1);
        let (text, style) = text_of(&number.children[0]);
        assert_eq!((text, style.role), ("3", Role::TextLo));
        assert_eq!((style.size, style.tabular), (theme.type_scale.body, true));
    }

    #[test]
    fn a_tile_is_a_picture_with_its_icon_and_a_titled_caption() {
        let theme = Theme::dark();
        let titles = ["Cla\u{2026}".to_owned()];
        let v = view_of(&preview(), &titles, None);
        let tile = node(&v, tile_key(100));
        assert!(tile.interactive && tile.focusable);
        assert_eq!(tile.style.size.width, taffy::Dimension::length(79.0));
        assert_eq!(paint_of(tile), (None, None, 1.0, theme.radius_sm));
        let keys: Vec<Key> = tile.children.iter().map(|c| c.key).collect();
        assert_eq!(keys, [picture_key(100), Key::indexed("mc-caption", 100)]);

        let picture = node(tile, picture_key(100));
        assert!(sized(picture, 79.0, 64.0));
        let (fill, _, _, radius) = paint_of(picture);
        assert_eq!((fill, radius), (Some(Role::ControlFill), 8.0));
        assert_eq!(picture.style.align_items, AlignItems::CENTER);
        assert_eq!(picture.style.justify_content, JustifyContent::CENTER);
        let icon = node(picture, Key::indexed("mc-icon", 100));
        assert!(sized(icon, 24.0, 24.0));
        assert!(matches!(
            icon.kind,
            ViewKind::Icon { key: IconKey::Theme(_), tint: None, size } if size == 24.0
        ));

        let caption = node(tile, Key::indexed("mc-caption", 100));
        assert_eq!(caption.style.size.height, taffy::Dimension::length(14.0));
        assert_eq!(caption.style.align_items, AlignItems::CENTER);
        let keys: Vec<Key> = caption.children.iter().map(|c| c.key).collect();
        assert_eq!(
            keys,
            [
                Key::indexed("mc-caption-icon", 100),
                Key::indexed("mc-title", 100)
            ]
        );
        assert!(sized(&caption.children[0], 14.0, 14.0));
        assert!(matches!(
            caption.children[0].kind,
            ViewKind::Icon { key: IconKey::Theme(_), tint: None, size } if size == 14.0
        ));
        let (text, style) = text_of(&caption.children[1]);
        assert_eq!(text, "Cla\u{2026}");
        assert_eq!(style.size, theme.type_scale.caption);
        assert_eq!((style.size, style.role), (11.0, Role::TextHi));

        // A window with no icon takes the fallback, in both places.
        for key in ["mc-icon", "mc-caption-icon"] {
            assert!(matches!(
                node(&v, Key::indexed(key, 101)).kind,
                ViewKind::Icon {
                    key: IconKey::Semantic("app-window"),
                    tint: Some(Role::TextLo),
                    ..
                }
            ));
        }
    }

    #[test]
    fn titles_follow_the_layouts_order_and_a_missing_one_is_whole() {
        let mut rows = preview();
        rows[1].windows[0].title = "niri Wiki".to_owned();
        rows[3].windows[1].title = "htop in a terminal".to_owned();
        let titles: Vec<String> = (0..7).map(|n| format!("cut {n}")).collect();
        let v = view_of(&rows, &titles, None);
        let title = |id| text_of(node(&v, Key::indexed("mc-title", id))).0;
        for (n, (id, _)) in layout(&Theme::dark(), &rows)
            .tiles
            .iter()
            .take(7)
            .enumerate()
        {
            assert_eq!(title(*id), titles[n]);
        }
        assert_eq!(title(501), "htop in a terminal");
        assert_eq!(
            text_of(node(
                &view_of(&rows, &[], None),
                Key::indexed("mc-title", 200)
            ))
            .0,
            "niri Wiki"
        );
    }

    #[test]
    fn the_keyboard_ring_goes_around_the_whole_tile() {
        let v = view_of(&preview(), &[], None);
        assert_eq!(node(&v, tile_key(100)).ring_outset, 4.0);
        // Only the tile takes the focus, and its ring clears the next one.
        assert_eq!(node(&v, picture_key(100)).ring_outset, 0.0);
        assert!(2.0 * node(&v, tile_key(100)).ring_outset <= TILE_GAP);
    }

    #[test]
    fn the_focused_picture_has_a_one_and_a_half_px_accent_outline() {
        let v = view_of(&preview(), &[], None);
        let (_, stroke, width, _) = paint_of(node(&v, picture_key(100)));
        assert_eq!((stroke, width), (Some(Role::Accent), 1.5));
        assert_eq!(paint_of(node(&v, picture_key(101))).1, None);
    }

    #[test]
    fn the_hovered_picture_lightens() {
        let rows = preview();
        let v = view_of(&rows, &[], Some(101));
        for window in rows.iter().flat_map(|r| &r.windows) {
            let expected = if window.id == 101 {
                Role::ControlHover
            } else {
                Role::ControlFill
            };
            assert_eq!(
                paint_of(node(&v, picture_key(window.id))).0,
                Some(expected),
                "{}",
                window.id
            );
        }
    }

    /// A picture of 640 by 512 for window 100 (79 px wide, focused).
    fn shot_of_100() -> Shots {
        Shots::from([(
            100,
            Shot {
                id: PixmapId(7),
                size: (640, 512),
            },
        )])
    }

    fn absolute_at_origin(v: &View) -> bool {
        v.style.position == taffy::Position::Absolute
            && v.style.inset.left == taffy::LengthPercentageAuto::length(0.0)
            && v.style.inset.top == taffy::LengthPercentageAuto::length(0.0)
    }

    #[test]
    fn a_tile_with_a_picture_draws_it_under_the_outline() {
        let theme = Theme::dark();
        let rows = preview();
        let v = shot_view(&rows, &[], None, &shot_of_100());
        let picture = node(&v, picture_key(100));
        // The box and its icon stay; the picture, then what lies over it.
        let keys: Vec<Key> = picture.children.iter().map(|c| c.key).collect();
        assert_eq!(
            keys,
            [
                Key::indexed("mc-icon", 100),
                shot_key(100),
                shot_over_key(100)
            ]
        );
        let shot = node(picture, shot_key(100));
        assert!(sized(shot, 79.0, PICTURE_H) && absolute_at_origin(shot));
        assert!(shot.at_once && !shot.interactive && !shot.focusable);
        assert!(matches!(
            shot.kind,
            ViewKind::Picture { id: PixmapId(7), size: (640, 512), radius }
                if radius == theme.radius_sm
        ));
        let over = node(picture, shot_over_key(100));
        assert!(sized(over, 79.0, PICTURE_H) && absolute_at_origin(over));
        assert!(over.at_once && !over.interactive && !over.focusable);
        assert_eq!(
            paint_of(over),
            (None, Some(Role::Accent), 1.5, theme.radius_sm)
        );
        // The caption does not change.
        let plain = view_of(&rows, &[], None);
        let caption = Key::indexed("mc-caption", 100);
        assert_eq!(node(&v, caption), node(&plain, caption));
    }

    #[test]
    fn hover_lightens_over_the_picture_and_focus_strokes_it() {
        let theme = Theme::dark();
        let mut rows = preview();
        let v = shot_view(&rows, &[], Some(100), &shot_of_100());
        assert_eq!(
            paint_of(node(&v, shot_over_key(100))),
            (
                Some(Role::ControlFill),
                Some(Role::Accent),
                1.5,
                theme.radius_sm
            )
        );
        rows[0].windows[0].focused = false;
        let v = shot_view(&rows, &[], Some(100), &shot_of_100());
        assert_eq!(
            paint_of(node(&v, shot_over_key(100))),
            (Some(Role::ControlFill), None, 1.0, theme.radius_sm)
        );
        let v = shot_view(&rows, &[], None, &shot_of_100());
        assert_eq!(
            paint_of(node(&v, shot_over_key(100))),
            (None, None, 1.0, theme.radius_sm)
        );
    }

    #[test]
    fn a_tile_without_a_picture_is_unchanged() {
        let rows = preview();
        let plain = view_of(&rows, &[], Some(101));
        let with = shot_view(&rows, &[], Some(101), &shot_of_100());
        for window in rows.iter().flat_map(|r| &r.windows).skip(1) {
            let key = tile_key(window.id);
            assert_eq!(node(&with, key), node(&plain, key), "{}", window.id);
        }
        // A picture of a window with no tile changes nothing.
        let stray = Shots::from([(
            999,
            Shot {
                id: PixmapId(9),
                size: (8, 8),
            },
        )]);
        assert_eq!(shot_view(&rows, &[], Some(101), &stray), plain);
    }

    #[test]
    fn the_wishes_are_the_tiles_in_order_in_device_pixels() {
        let body = body_of(&preview(), Instant::now());
        let wishes = body.wishes(1.5);
        let expected: Vec<ShotWish> = layout(&Theme::dark(), &preview())
            .tiles
            .iter()
            .map(|&(window, width)| ShotWish {
                window,
                tile: ((width * 1.5).ceil() as u32, 96),
            })
            .collect();
        assert_eq!(wishes, expected);
        assert_eq!(wishes[0].tile, (119, 96));
        assert_eq!(body.wishes(1.0)[0].tile, (79, 64));
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(body.wishes(bad)[0].tile, (79, 64), "{bad}");
        }
    }

    #[test]
    fn a_shot_goes_only_on_a_tile_and_clearing_takes_every_one_away() {
        let now = Instant::now();
        let mut body = body_of(&preview(), now);
        let shot = Shot {
            id: PixmapId(3),
            size: (4, 4),
        };
        assert!(!body.set_shot(999, shot, now), "no tile");
        assert!(body.set_shot(101, shot, now));
        assert!(find(&body.shown_view(), shot_key(101)).is_some());
        assert!(body.tree().node_by_key(shot_key(101)).is_some());
        body.clear_shots(now);
        assert!(find(&body.shown_view(), shot_key(101)).is_none());
        let other = body_of(&preview(), now);
        assert!(other.opening() > body.opening() && body.opening() >= 1);
    }

    fn laid_out(rows: &[MissionRow]) -> Tree {
        let theme = Theme::dark();
        let mut tree = Tree::new(false, &theme);
        tree.apply(view_of(rows, &[], None), Instant::now());
        tree.layout_measured((520.0, 1000.0), |s: &str, _: &TextStyle, _| {
            (7.0 * s.chars().count() as f32, 16.0)
        });
        tree
    }

    fn rect_of(tree: &Tree, key: Key) -> Rect {
        tree.rect(tree.node_by_key(key).expect("node"))
    }

    #[test]
    fn the_laid_out_tree_is_the_layout() {
        let seven = [row(1, 1, true, &[(1600, 1000); 7])];
        for rows in [&preview()[..], &seven[..]] {
            let l = layout(&Theme::dark(), rows);
            let tree = laid_out(rows);
            let root = rect_of(&tree, list_key());
            assert_eq!((root.w, root.h), l.size);
            for &(id, width) in &l.tiles {
                let tile = rect_of(&tree, tile_key(id));
                assert_eq!(
                    (tile.w, tile.h),
                    (width, tile_h(&Theme::dark())),
                    "tile {id}"
                );
            }
            for r in rows {
                assert_eq!(rect_of(&tree, tiles_key(r.id)).w, l.room);
            }
        }
        // Four tiles on the first line, the fifth under the first.
        let tree = laid_out(&seven);
        let tile = |id| rect_of(&tree, tile_key(id));
        assert_eq!(tile(103).y, tile(100).y);
        assert_eq!(tile(104).y, tile(100).y + tile_h(&Theme::dark()) + TILE_GAP);
        assert_eq!(tile(104).x, tile(100).x);
    }

    /// 7 px per char, 16 px tall.
    fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (7.0 * s.chars().count() as f32, 16.0)
    }

    fn lay(body: &mut MissionBody) {
        body.layout(&mut |tree, size| tree.layout_measured(size, measure));
    }

    fn body_of(rows: &[MissionRow], now: Instant) -> MissionBody {
        let mut body = MissionBody::new(&Theme::dark(), false, rows.to_vec(), count_of(rows), now);
        lay(&mut body);
        body
    }

    fn body_rect(body: &MissionBody, key: Key) -> Rect {
        let tree = body.tree();
        tree.rect(tree.node_by_key(key).expect("node"))
    }

    fn centre(body: &MissionBody, key: Key) -> (f32, f32) {
        let r = body_rect(body, key);
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    fn motion((x, y): (f32, f32)) -> InputEvent {
        InputEvent::PointerMotion { x, y }
    }

    /// A left press and release at one point; what the release asks.
    fn click(body: &mut MissionBody, (x, y): (f32, f32), now: Instant) -> BodyOutcome {
        let button = celestina_ui::BTN_LEFT;
        body.input(
            &InputEvent::PointerPress {
                x,
                y,
                button,
                serial: 1,
            },
            now,
        );
        body.input(
            &InputEvent::PointerRelease {
                x,
                y,
                button,
                serial: 2,
            },
            now,
        )
    }

    fn key(keysym: u32) -> InputEvent {
        InputEvent::Key {
            keysym,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 1,
        }
    }

    const TAB: u32 = 0xff09;
    const RETURN: u32 = 0xff0d;
    const ESCAPE: u32 = 0xff1b;

    fn picture_fill(body: &MissionBody, id: u64) -> Option<Role> {
        let tree = body.tree();
        tree.box_roles(tree.node_by_key(picture_key(id)).expect("picture"))
            .0
    }

    fn tile_roles(body: &MissionBody, id: u64) -> (Option<Role>, Option<Role>) {
        let tree = body.tree();
        tree.box_roles(tree.node_by_key(tile_key(id)).expect("tile"))
    }

    fn focused_key(body: &MissionBody) -> Option<Key> {
        let tree = body.tree();
        tree.highlight().focused.map(|id| tree.key_of(id))
    }

    #[test]
    fn a_tile_click_is_a_window_to_focus() {
        let now = Instant::now();
        let mut body = body_of(&preview(), now);
        let at = centre(&body, tile_key(101));
        assert_eq!(click(&mut body, at, now), BodyOutcome::FocusWindow(101));

        let row = body_rect(&body, row_key(1));
        let padding = (row.x + 2.0, row.y + 2.0);
        for at in [
            padding,
            centre(&body, number_key(1)),
            centre(&body, subtitle::row_key()),
        ] {
            let mut body = body_of(&preview(), now);
            assert!(
                matches!(click(&mut body, at, now), BodyOutcome::Keep { .. }),
                "{at:?}"
            );
        }
    }

    #[test]
    fn the_keyboard_reaches_a_tile() {
        let now = Instant::now();
        let mut body = body_of(&preview(), now);
        assert_eq!(
            body.input(&key(TAB), now),
            BodyOutcome::Keep { changed: true }
        );
        assert_eq!(focused_key(&body), Some(tile_key(100)));
        assert_eq!(body.input(&key(RETURN), now), BodyOutcome::FocusWindow(100));
        assert_eq!(body.input(&key(ESCAPE), now), BodyOutcome::Close);
    }

    #[test]
    fn hover_lightens_only_the_picture() {
        let now = Instant::now();
        let mut body = body_of(&preview(), now);
        let at = centre(&body, tile_key(101));
        assert_eq!(
            body.input(&motion(at), now),
            BodyOutcome::Keep { changed: true }
        );
        assert_eq!(tile_roles(&body, 101), (None, None));
        assert_eq!(picture_fill(&body, 101), Some(Role::ControlHover));
        assert_eq!(picture_fill(&body, 100), Some(Role::ControlFill));
        // Pressed, the tile still takes no lift of its own.
        body.input(
            &InputEvent::PointerPress {
                x: at.0,
                y: at.1,
                button: celestina_ui::BTN_LEFT,
                serial: 1,
            },
            now,
        );
        assert_eq!(tile_roles(&body, 101), (None, None));

        // Off every tile: on the subtitle, then out of the body.
        for ev in [
            motion(centre(&body, subtitle::row_key())),
            InputEvent::PointerLeave,
        ] {
            body.input(&motion(at), now);
            assert_eq!(body.input(&ev, now), BodyOutcome::Keep { changed: true });
            for &(id, _) in &body.layout.tiles {
                assert_eq!(picture_fill(&body, id), Some(Role::ControlFill), "{id}");
            }
        }
    }

    #[test]
    fn titles_are_cut_to_their_tile() {
        let now = Instant::now();
        let long = "abcdefghij".repeat(4);
        let mut rows = preview();
        rows[0].windows[1].title = long.clone();
        let mut body = body_of(&rows, now);
        assert!(body.fit(now, &mut measure));
        assert!(!body.fit(now, &mut measure), "the same cuts change nothing");
        assert_eq!(body.layout.tiles[1], (101, 64.0));
        let cut = body.titles[1].clone();
        assert!(measure(&cut, &caption_style(&Theme::dark()), None).0 <= 46.0);
        let start = cut.strip_suffix(ELLIPSIS).expect("an ellipsis");
        assert!(!start.is_empty() && long.starts_with(start), "{cut}");
        // The view shows the cut.
        lay(&mut body);
        let title = body_rect(&body, Key::indexed("mc-title", 101));
        assert_eq!(
            title.w,
            measure(&cut, &caption_style(&Theme::dark()), None).0
        );

        // A 5 MiB title, on the narrowest tile and on the widest.
        let huge = "x".repeat(5 << 20);
        for size in [(600, 1000), (10000, 100)] {
            let mut one = [row(1, 1, true, &[size])];
            one[0].windows[0].title = huge.clone();
            let mut longest = 0;
            let mut counted = |s: &str, style: &TextStyle, max| {
                longest = longest.max(s.chars().count());
                measure(s, style, max)
            };
            let mut body = MissionBody::new(&Theme::dark(), false, one.to_vec(), 1, now);
            assert!(body.titles[0].chars().count() <= MAX_TITLE_GRAPHEMES);
            body.fit(now, &mut counted);
            assert!(longest <= MAX_TITLE_GRAPHEMES, "{longest}");
            assert!(body.titles[0].chars().count() <= MAX_TITLE_GRAPHEMES);
            assert!(body.titles[0].ends_with(ELLIPSIS));
        }
    }

    #[test]
    fn a_fit_with_nothing_new_measures_nothing() {
        let now = Instant::now();
        let mut body = body_of(&preview(), now);
        let mut calls = 0;
        let mut counted = |s: &str, style: &TextStyle, max| {
            calls += 1;
            measure(s, style, max)
        };
        body.fit(now, &mut counted);
        let first = calls;
        assert!(first > 0);
        body.fit(now, &mut |s: &str, style: &TextStyle, max| {
            panic!("measured {s:?} again: {style:?} {max:?}")
        });
        // The views are built again with the same windows.
        body.apply(preview().to_vec(), count_of(&preview()), now);
        body.fit(now, &mut |s: &str, style: &TextStyle, max| {
            panic!("measured the same rows {s:?}: {style:?} {max:?}")
        });
        let mut changed = preview();
        changed[0].windows[0].focused = false;
        body.apply(changed.to_vec(), count_of(&changed), now);
        let mut again = 0;
        body.fit(now, &mut |s: &str, style: &TextStyle, max| {
            again += 1;
            measure(s, style, max)
        });
        assert_eq!(again, first, "new rows are measured once more");
    }

    #[test]
    fn applying_new_rows_keeps_the_focus_and_follows_the_size() {
        let now = Instant::now();
        let mut rows = preview();
        rows[1].windows[0].title = "abcdefghij".repeat(4);
        let mut body = body_of(&rows, now);
        body.fit(now, &mut measure);
        let cut = body.titles[2].clone();
        body.input(&key(TAB), now);
        let at = centre(&body, tile_key(101));
        body.input(&motion(at), now);
        assert_eq!(body.hovered, Some(101));
        let before = body.size();

        let mut next = rows.to_vec();
        next[0].windows.remove(1);
        next[3].windows.push(MissionWindow {
            id: 502,
            title: "new".to_owned(),
            icon: None,
            focused: false,
            size: (1600, 1000),
        });
        body.apply(next.clone(), count_of(&next), now);
        // The tile that fades out under the pointer takes no lift either.
        assert_eq!(tile_roles(&body, 101), (None, None));
        lay(&mut body);
        assert_eq!(focused_key(&body), Some(tile_key(100)));
        assert_ne!(body.size(), before);
        assert_eq!(body.size(), layout(&Theme::dark(), &next).size);
        assert_eq!(body.hovered, None);
        assert_eq!(tile_roles(&body, 502), (None, None));
        // An unchanged title keeps its cut, now one place earlier.
        assert_eq!(body.titles[1], cut);
        assert_eq!(body.titles.last().map(String::as_str), Some("new"));
    }

    #[test]
    fn a_new_theme_shows_the_view_again_once() {
        let now = Instant::now();
        let mut body = body_of(&preview(), now);
        let dark = Theme::dark();
        assert!(!body.set_theme(&dark, now));
        let mut other = Theme::dark();
        other.type_scale.caption += 1.0;
        assert!(body.set_theme(&other, now));
        assert!(!body.set_theme(&other, now));
        // The lines, and so the height, follow the caption size.
        assert_eq!(body.size(), layout(&other, &preview()).size);
        assert_ne!(body.size(), layout(&dark, &preview()).size);
        lay(&mut body);
        assert_eq!(tile_roles(&body, 100), (None, None));
    }

    #[test]
    fn the_body_debugs_as_its_size_and_tile_ids() {
        let body = body_of(&preview(), Instant::now());
        let text = format!("{body:?}");
        assert!(text.contains("286.0") && text.contains("501"), "{text}");
        assert!(!text.contains("Claude"), "no title: {text}");
    }
}
