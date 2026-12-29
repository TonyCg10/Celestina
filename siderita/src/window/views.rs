//! The entries a window lists and how it shows them: list rows, the details
//! table and its sortable header, the empty state, and the formats of sizes
//! and dates (`siderita-qt-main-window.md` §6, §9).

use celestina_tokens::generated::{opacity, size};
use std::{
    cmp::Ordering,
    collections::BTreeSet,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    list::{list, ListState, Rows},
    FieldId, Key, Rect, View,
};
use celestina_app_kit::grid::GridLayout;
use celestina_media::grid::{grid, GridState};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, ButtonMask, Plate, PointerSpec};
use siderita_core::compare_names;
use siderita_parts::{
    selection::Placed,
    thumbnails::{art_tag, Pictures},
};
use taffy::LengthPercentageAuto;

use celestina_app_kit::selection;
use celestina_app_pieces::{state, tile_selected, State};
use celestina_ui::{Align, Justify, Track};

use super::{
    icon::entry_icon,
    layout::{footer, DETAILS_HEIGHT},
    Frame,
};
use crate::copy;
pub use siderita_model::entry::{
    format_date, format_date_compact, Entry, EntryKind, Group, Sort, SortField, ViewMode,
};
pub use siderita_model::format::size as format_size;

/// Glyph tile of a row (token candidate: `glyphTile`).
const TILE: f32 = size::GLYPH_TILE;
/// Where a row's text starts: tile at 14, gap 12.
const TEXT_X: f32 = 60.0;
/// A list row's plate pads its cells this much a side; the column titles'
/// strip pads its own the same.
const ROW_PLATE_PAD: f32 = 10.0;
/// The columns of the details table (token candidates).
const SIZE_COLUMN: f32 = 92.0;
const DATE_COLUMN: f32 = 150.0;
const TYPE_COLUMN: f32 = 96.0;
/// Opacity of hidden and of cut entries.
pub const HIDDEN_OPACITY: f32 = opacity::DISABLED;
pub const CUT_OPACITY: f32 = opacity::UNAVAILABLE_CONTENT;

/// A section header's height: `round(10 * scale) + 22` at scale 1 (token
/// candidate).
pub const SECTION_HEIGHT: f32 = 32.0;

/// What a row draws for an entry that is hidden or cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowLook {
    pub opacity: f32,
    pub italic: bool,
}

/// The look of a row: `dim` rows (a picker's unchoosable ones) are faded like
/// cut ones but keep an upright name.
pub fn look_of(entry: &Entry, cut: bool, dim: bool) -> RowLook {
    if dim {
        RowLook {
            opacity: row_look(entry, true).opacity,
            italic: false,
        }
    } else {
        row_look(entry, cut)
    }
}

/// Hidden entries at 0.5; cut ones at 0.4 with an italic name.
pub fn row_look(entry: &Entry, cut: bool) -> RowLook {
    RowLook {
        opacity: if cut {
            CUT_OPACITY
        } else if entry.hidden() {
            HIDDEN_OPACITY
        } else {
            1.0
        },
        italic: cut,
    }
}

fn path_hash(path: &Path) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.as_os_str().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// The key of the row of `path`.
pub fn entry_key(path: &Path) -> Key {
    Key::indexed("siderita-entry", path_hash(path))
}

/// The key of the 52 px slot that holds the row of `path`.
pub fn slot_key(path: &Path) -> Key {
    Key::indexed("siderita-row-slot", path_hash(path))
}

/// The area under the rows that takes what no row took: a right press (the
/// folder's own menu) and a left press (the rubber band, a click that clears).
pub fn background_key() -> Key {
    Key::named("siderita-list-background")
}

/// The area under the rows, as wide and as tall as the viewport. It sits
/// inside the scroll area, between its wheel catcher and its content: the
/// catcher is interactive and would otherwise take every press that no row
/// does, and the rows, drawn after the area, still take theirs.
fn background(viewport_h: f32) -> View {
    let spec = PointerSpec {
        buttons: ButtonMask::LEFT | ButtonMask::RIGHT,
        ..PointerSpec::default()
    };
    let mut area = view::pointer_area(background_key(), spec)
        .height(viewport_h)
        .absolute(0.0, 0.0);
    area.style.inset.right = LengthPercentageAuto::length(0.0);
    area
}

/// `scroll`, the list's scroll area, with the background area under its
/// rows, placed over `viewport`.
fn placed(mut scroll: View, viewport: Rect) -> View {
    let at = 1.min(scroll.children.len());
    scroll.children.insert(at, background(viewport.h));
    view::col(Key::named("siderita-list-wrap"))
        .size(viewport.w, viewport.h)
        .absolute(viewport.x, viewport.y)
        .child(scroll.width(viewport.w))
}

/// What takes the right button only: a context menu's trigger, its left
/// button and hover left to what lies under it.
fn right_button() -> PointerSpec {
    PointerSpec {
        buttons: ButtonMask::RIGHT,
        ..PointerSpec::default()
    }
}

/// The key of the header cell of `field`.
pub fn header_key(field: SortField) -> Key {
    Key::indexed("siderita-details-header", field as u64)
}

/// The field whose header cell is keyed `key`.
pub fn header_field(key: Key) -> Option<SortField> {
    SortField::ALL.into_iter().find(|f| header_key(*f) == key)
}

pub fn list_key() -> Key {
    Key::named("siderita-list")
}

/// Natural order of the entries' file names (`compare_names`).
pub fn by_name(a: &Entry, b: &Entry) -> Ordering {
    fn name(e: &Entry) -> &std::ffi::OsStr {
        e.path.file_name().unwrap_or(e.path.as_os_str())
    }
    compare_names(name(a), name(b))
}

/// The indices of `entries` in the order shown: folders first, then by
/// `sort`, ties by name; hidden ones only when `show_hidden`.
pub fn order(entries: &[Entry], sort: Sort, show_hidden: bool) -> Vec<usize> {
    let mut shown: Vec<usize> = (0..entries.len())
        .filter(|&i| show_hidden || !entries[i].hidden())
        .collect();
    shown.sort_by(|&i, &j| {
        let (a, b) = (&entries[i], &entries[j]);
        let groups = b.is_folder().cmp(&a.is_folder());
        if groups != Ordering::Equal {
            return groups;
        }
        let field = match sort.field {
            SortField::Name => by_name(a, b),
            SortField::Size => a.size.cmp(&b.size),
            SortField::Date => a.modified.cmp(&b.modified),
            SortField::Type => a.type_label().cmp(b.type_label()),
        };
        let field = if sort.ascending {
            field
        } else {
            field.reverse()
        };
        field.then_with(|| by_name(a, b))
    });
    shown
}

/// The entries the list marks: selected, cut, and the one whose name is
/// being edited.
#[derive(Clone, Copy)]
pub struct RowMarks<'a> {
    pub selected: &'a BTreeSet<PathBuf>,
    pub cut: &'a BTreeSet<PathBuf>,
    /// Entries drawn dim and inert, without the cut look's italic.
    pub dim: &'a BTreeSet<PathBuf>,
    pub renaming: Option<&'a Path>,
    /// The folder a drag is over.
    pub drop: Option<&'a Path>,
    /// Favourites: they wear a star on their tile.
    pub starred: &'a BTreeSet<PathBuf>,
}

/// The in-place name field of an entry (`F2`).
pub const RENAME_FIELD: FieldId = FieldId(0x5344_0003);

pub fn rename_key() -> Key {
    Key::named("siderita-row-rename")
}

/// The row's name, or its in-place field `width` wide while it is renamed;
/// the field's hint is the old name.
fn name_node(entry: &Entry, style: TextStyle, renaming: bool, width: f32) -> View {
    if renaming {
        view::field(rename_key(), RENAME_FIELD, &entry.name(), style).width(width)
    } else {
        view::text(Key::named("siderita-row-name"), &entry.name(), style).elide_middle()
    }
}

/// What a row needs besides its entry.
#[derive(Clone, Copy)]
pub struct RowState {
    /// The file's own picture, shown in the tile once ready.
    pub thumb: ThumbState,
    pub selected: bool,
    pub cut: bool,
    pub dim: bool,
    pub renaming: bool,
    pub drop: bool,
    pub starred: bool,
    pub details: bool,
    pub width: f32,
    pub utc_offset: i64,
}

/// The favourite star's disc in a row and in a grid cell (Qt's 13 and 19).
const ROW_STAR: f32 = 13.0;
const CELL_STAR: f32 = 19.0;
/// The corner of a document's type tag. Token candidate.
const TAG_RADIUS: f32 = 5.0;

/// The star a favourite wears in the lower right of its `tile`-wide tile,
/// `margin` in: a dark disc so it reads over a glyph or a photo alike.
fn star_badge(diameter: f32, tile: f32, margin: f32) -> View {
    let at = tile - diameter - margin;
    let mut disc = view::col(Key::named("siderita-star"))
        .size(diameter, diameter)
        .radius(diameter / 2.0)
        .fill(Role::MediaScrim)
        .absolute(at, at);
    disc.style.align_items = taffy::AlignItems::CENTER;
    disc.style.justify_content = taffy::JustifyContent::CENTER;
    disc.child(
        view::icon(
            Key::named("siderita-star-glyph"),
            "star",
            (diameter * 0.72).round(),
        )
        .tint(Role::GlyphAccentAmber),
    )
}

/// A document's type, in an accent capsule in the lower right of its cell's
/// picture.
fn type_tag(frame: &Frame<'_, '_>, tag: &str) -> View {
    let style = TextStyle {
        // One under the smallest label, so it follows the text scale.
        size: frame.cx.theme.type_scale.mini - 1.0,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::AccentInk,
    };
    let mut plate = view::row(Key::named("siderita-cell-tag"))
        .radius(TAG_RADIUS)
        .fill(Role::Accent)
        .padding_xy(5.0, 2.0) // style: allow fixed grid cell geometry
        .absolute(0.0, 0.0);
    plate.style.inset.left = LengthPercentageAuto::auto();
    plate.style.inset.top = LengthPercentageAuto::auto();
    plate.style.inset.right = LengthPercentageAuto::length(0.0);
    plate.style.inset.bottom = LengthPercentageAuto::length(0.0);
    plate.child(view::text(Key::named("siderita-cell-tag-text"), tag, style))
}

/// The picture of an entry filling its `side`-wide tile.
fn tile_picture(key: &str, handle: ImageHandle, side: f32, radius: f32) -> View {
    view::picture(Key::named(key), handle.id, handle.size, radius)
        .size(side, side)
        .at_once()
        .absolute(0.0, 0.0)
}

/// The columns of the details table: tile, name, size, date and type.
fn tracks() -> [Track; 5] {
    [
        Track::Px(TILE),
        Track::Share(1.0),
        Track::Px(SIZE_COLUMN),
        Track::Px(DATE_COLUMN),
        Track::Px(TYPE_COLUMN),
    ]
}

/// One row of the list or of the details table.
pub fn row(frame: &Frame<'_, '_>, entry: &Entry, state: RowState) -> View {
    let key = entry_key(&entry.path);
    let scale = &frame.cx.theme.type_scale;
    let look = look_of(entry, state.cut, state.dim);
    let name_style = TextStyle {
        size: scale.body,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let muted = TextStyle {
        size: scale.caption,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextLo,
    };
    let room = state.width - TEXT_X - 24.0;
    let row_height = frame.cx.theme.metrics.large_row;
    let corner = frame.cx.theme.radius_sm;
    let tile = frame.centre(
        view::col(Key::named("siderita-row-tile"))
            .size(TILE, TILE)
            .clip(),
    );
    let tile = match state.thumb {
        ThumbState::Ready(handle) => tile.child(tile_picture(
            "siderita-row-picture",
            handle,
            TILE,
            frame.cx.theme.radius_xs,
        )),
        _ => tile.child(entry_icon(
            Key::named("siderita-row-icon"),
            entry,
            if entry.is_folder() { TILE } else { 20.0 },
            frame.cx.theme,
        )),
    };
    let tile = if state.starred {
        tile.child(star_badge(ROW_STAR, TILE, 1.0))
    } else {
        tile
    };
    let mut plate = frame
        .relative(frame.middle(view::row(key)))
        .radius(corner)
        .plate(Plate::Row)
        .interactive()
        .padding_xy(ROW_PLATE_PAD, 0.0)
        .gap(frame.cx.theme.spacing.md)
        .height(row_height);
    if state.selected {
        plate = plate.child(current_mark("siderita-row-mark", corner));
    }
    if state.drop {
        plate = super::card::rim(plate);
    }
    plate = plate.child(tile);
    if state.details {
        let fixed = SIZE_COLUMN + DATE_COLUMN + TYPE_COLUMN + 3.0 * frame.cx.theme.spacing.md;
        let size = if entry.is_folder() {
            copy::NO_SIZE.to_owned()
        } else {
            format_size(entry.size)
        };
        let date = entry
            .modified
            .map(|m| format_date(m, state.utc_offset))
            .unwrap_or_default();
        let cell = |name: &'static str, text: &str| {
            view::text(Key::named(name), text, muted)
                .elide()
                .min_width(0.0)
        };
        plate.style.display = taffy::Display::Grid;
        let size = view::row(Key::named("siderita-row-size"))
            .justify(Justify::End)
            .child(cell("siderita-row-size-text", &size));
        plate = plate
            .columns(&tracks())
            .child(
                view::col(Key::named("siderita-row-text"))
                    .min_width(0.0)
                    .child(name_node(
                        entry,
                        name_style,
                        state.renaming,
                        (room - fixed).max(60.0),
                    )),
            )
            .child(size)
            .child(cell("siderita-row-date-text", &date))
            .child(cell("siderita-row-type-text", entry.type_label()));
    } else {
        plate = plate.child(
            view::col(Key::named("siderita-row-text"))
                .grow()
                .min_width(0.0)
                .gap(1.0)
                .child(name_node(entry, name_style, state.renaming, room))
                .child(
                    view::text(
                        Key::named("siderita-row-sub"),
                        &entry.subtitle_line(),
                        muted,
                    )
                    .elide(),
                ),
        );
    }
    // The slot is the row's 52; the highlight inside is inset 4 each side.
    // The slot is the area of the row's right-click menu; its plate fills it.
    frame
        .relative(view::pointer_area(slot_key(&entry.path), right_button()))
        .padding_xy(super::layout::ROW_SLOT_INSET, 0.0)
        .height(row_height)
        .opacity(look.opacity)
        .child(plate.grow())
}

/// The accent wash and leading bar of the current row, over its plate.
pub(super) fn current_mark(name: &str, radius: f32) -> View {
    let mut mark = selection::mark(Key::named(name), radius)
        .fill(Role::SelectedWash)
        .absolute(0.0, 0.0);
    mark.style.inset.right = LengthPercentageAuto::length(0.0);
    mark.style.inset.bottom = LengthPercentageAuto::length(0.0);
    mark
}

/// The sortable header of the details table.
pub fn details_header(frame: &Frame<'_, '_>, sort: Sort, rect: Rect) -> View {
    let scale = &frame.cx.theme.type_scale;
    // The strip is a row's plate: the same padding and tracks, so every
    // title starts where its column's cells start.
    let mut cells = view::grid(Key::named("siderita-details-cells"))
        .columns(&tracks())
        .align(Align::Center)
        .gap(frame.cx.theme.spacing.md)
        .grow()
        .child(view::col(Key::named("siderita-details-lead")));
    let corner = frame.cx.theme.radius_sm;
    for field in SortField::ALL {
        let active = field == sort.field;
        let style = TextStyle {
            size: scale.caption,
            weight: Weight::Semibold,
            tabular: false,
            role: if active { Role::TextHi } else { Role::TextLo },
        };
        let arrow = view::icon(
            Key::indexed("siderita-details-arrow", field as u64),
            if sort.ascending {
                "view-sort-ascending"
            } else {
                "view-sort-descending"
            },
            18.0,
        )
        .tint(Role::TextHi)
        .opacity(if active { 1.0 } else { 0.0 });
        let label = view::text(
            Key::indexed("siderita-details-label", field as u64),
            field.label(),
            style,
        );
        let cell = frame
            .middle(view::row(header_key(field)))
            .radius(corner)
            .plate(Plate::Control)
            .interactive()
            .height(rect.h);
        let cell = match field {
            SortField::Size => cell.justify(Justify::End).child(arrow).child(label),
            _ => cell.child(label).child(arrow),
        };
        cells = cells.child(cell);
    }
    frame
        .relative(frame.middle(view::row(Key::named("siderita-details-header"))))
        .size(rect.w, DETAILS_HEIGHT)
        .fill(Role::ControlFill)
        .stroke(Role::Divider)
        .radius(corner)
        .padding_xy(ROW_PLATE_PAD, 0.0)
        .absolute(rect.x, rect.y)
        .child(cells)
}

/// The empty state, centred in the card.
pub fn empty(frame: &Frame<'_, '_>, card: Rect, searching: bool) -> View {
    let (icon, phrase, hint) = if searching {
        ("search", copy::EMPTY_SEARCH, copy::EMPTY_SEARCH_HINT)
    } else {
        ("folder", copy::EMPTY_FOLDER, copy::EMPTY_FOLDER_HINT)
    };
    let shown = State {
        icon,
        busy: false,
        phrase,
        explanation: Some(hint),
        action: None,
    };
    view::col(Key::named("siderita-empty"))
        .size(card.w, card.h)
        .absolute(card.x, card.y)
        .child(state("siderita-empty", shown, frame.cx))
}

/// A section's header, its label as the Qt build's: uppercase, small,
/// 6 px above the header's bottom.
fn section_header(frame: &Frame<'_, '_>, group: Group, index: usize) -> View {
    let scale = &frame.cx.theme.type_scale;
    frame
        .relative(view::row(Key::indexed("siderita-section", index as u64)))
        .height(SECTION_HEIGHT)
        .padding_xy(14.0, 0.0) // style: allow off the spacing ladder
        .child(
            view::text(
                Key::named("siderita-section-label"),
                &group.title().to_uppercase(),
                TextStyle {
                    size: scale.mini,
                    weight: Weight::Semibold,
                    tabular: false,
                    role: Role::TextFaint,
                },
            )
            .absolute(14.0, SECTION_HEIGHT - 6.0 - scale.mini * 1.4),
        )
}

/// The rows of the list for `ordered`: an entry's index, or `None` for the
/// header of the section the next entries open (those that carry a section,
/// a search's results).
pub fn list_items(ordered: &[&Entry]) -> Vec<Option<usize>> {
    let mut items = Vec::with_capacity(ordered.len() + 2);
    let mut last = None;
    for (i, entry) in ordered.iter().enumerate() {
        if entry.section.is_some() && entry.section != last {
            items.push(None);
        }
        last = entry.section;
        items.push(Some(i));
    }
    items
}

/// The tops of `items`' rows.
pub fn item_tops(items: &[Option<usize>], row_height: f32) -> Vec<f32> {
    Rows::tops(items.iter().map(|item| match item {
        None => SECTION_HEIGHT,
        Some(_) => row_height,
    }))
}

/// The indexes of the entries whose rows are within one row of the `height`
/// of the list shown at `offset`.
pub fn rows_in_view(ordered: &[&Entry], row_height: f32, offset: f32, height: f32) -> Vec<usize> {
    let items = list_items(ordered);
    let tops = item_tops(&items, row_height);
    items
        .iter()
        .zip(tops)
        .filter(|(_, top)| *top + 2.0 * row_height > offset && *top < offset + height + row_height)
        .filter_map(|(item, _)| *item)
        .collect()
}

/// The entries whose pictures the view shows now: the grid's cells with a row
/// of margin, or the list's rows.
pub fn cells_in_view(
    listed: &[&Entry],
    grid: bool,
    area: Rect,
    offset: f32,
    large_row: f32,
) -> Vec<usize> {
    if !grid {
        return rows_in_view(listed, large_row, offset, area.h);
    }
    let cols = GRID.columns(area.w);
    let (_, row) = GRID.cell_size(area.w);
    if row <= 0.0 {
        return Vec::new();
    }
    let first = ((offset / row).floor() as usize).saturating_sub(1);
    let last = ((offset + area.h) / row).ceil() as usize + 1;
    ((first * cols).min(listed.len())..(last * cols).min(listed.len())).collect()
}

/// The list over `ordered` entries (refs), at `viewport`. Entries that carry
/// a section (a search's results) come under a header each.
pub fn body(
    frame: &Frame<'_, '_>,
    ordered: &[&Entry],
    marks: RowMarks<'_>,
    mode: ViewMode,
    state: &ListState,
    pictures: &Pictures,
    viewport: Rect,
    utc_offset: i64,
) -> View {
    let items = list_items(ordered);
    let mut tops = item_tops(&items, frame.cx.theme.metrics.large_row);
    // The footer is a blank row, so the last entry clears the capsule.
    tops.push(tops.last().copied().unwrap_or(0.0) + footer(frame.cx.theme.metrics.button));
    let rows = Rows::Varied(&tops);
    let view = list(list_key(), state, rows, viewport.h, |i| {
        match items.get(i) {
            Some(None) => {
                let group = items
                    .get(i + 1)
                    .copied()
                    .flatten()
                    .and_then(|e| ordered[e].section);
                match group {
                    Some(group) => section_header(frame, group, i),
                    None => view::col(Key::indexed("siderita-section", i as u64)),
                }
            }
            Some(Some(e)) => row(
                frame,
                ordered[*e],
                RowState {
                    selected: marks.selected.contains(&ordered[*e].path),
                    cut: marks.cut.contains(&ordered[*e].path),
                    dim: marks.dim.contains(&ordered[*e].path),
                    renaming: marks.renaming == Some(ordered[*e].path.as_path()),
                    drop: marks.drop == Some(ordered[*e].path.as_path()),
                    starred: marks.starred.contains(&ordered[*e].path),
                    details: mode == ViewMode::Details,
                    width: viewport.w,
                    utc_offset,
                    thumb: pictures.state(picture_key(&ordered[*e].path)),
                },
            ),
            None => view::col(Key::named("siderita-list-footer"))
                .height(footer(frame.cx.theme.metrics.button)),
        }
    });
    placed(view, viewport)
}

/// A grid cell (token candidates: `gridCell`): 104 × 132 at the least, the
/// glyph tile 72, the glyph in it 54, the name under it. Up to 144 wide the
/// cell stretches to fill the row and the tile and glyph grow with it.
pub const CELL: (f32, f32) = (104.0, 132.0);
const CELL_TILE: f32 = 72.0;
const CELL_GLYPH: f32 = 54.0;
/// The plate sits 5 px inside the cell on every side.
const CELL_INSET: f32 = 5.0;
/// The room a name keeps either side inside the cell.
const CELL_NAME_MARGIN: f32 = 22.0;
/// The side of the pictures asked for a tile: twice the tile, for density.
pub const THUMB_SIDE: u32 = 144;

/// The cells: 104 to 144 wide, as many as the row holds, each 104 ÷ 132 so
/// the height follows the width, and no gap (the plate's inset is the gap).
pub const GRID: GridLayout = GridLayout {
    min_cell: CELL.0,
    max_cell: 144.0,
    gap: 0.0,
    aspect: CELL.0 / CELL.1,
};

/// The glyph tile and the glyph in it for a cell `width` wide: 72 and 54 at
/// the 104 minimum, growing with the cell.
pub fn cell_tile(width: f32) -> (f32, f32) {
    let scale = width / CELL.0;
    ((CELL_TILE * scale).round(), (CELL_GLYPH * scale).round())
}

/// The key of a cell's picture request, which is also its entry's.
pub fn picture_key(path: &Path) -> u64 {
    path_hash(path)
}

/// What a grid cell shows besides its entry.
#[derive(Clone, Copy)]
pub struct CellState {
    pub selected: bool,
    pub cut: bool,
    pub dim: bool,
    pub renaming: bool,
    pub drop: bool,
    pub starred: bool,
    pub thumb: ThumbState,
}

/// One cell of the grid: a slot that takes the right button around a plate
/// that takes the left, as a list row does.
pub fn cell(frame: &Frame<'_, '_>, entry: &Entry, state: CellState, size: (f32, f32)) -> View {
    let scale = &frame.cx.theme.type_scale;
    let look = look_of(entry, state.cut, state.dim);
    let style = TextStyle {
        size: scale.caption,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let room = (size.0 - CELL_NAME_MARGIN).max(0.0);
    let (tile_side, glyph) = cell_tile(size.0);
    let tile = frame
        .centre(view::col(Key::named("siderita-cell-tile")))
        .size(tile_side, tile_side)
        .radius(frame.cx.theme.radius_sm)
        .clip();
    let mut tag = None;
    let tile = match state.thumb {
        ThumbState::Ready(handle) => {
            tag = art_tag(&entry.path).filter(|_| !entry.is_folder());
            tile.child(tile_picture(
                "siderita-cell-picture",
                handle,
                tile_side,
                frame.cx.theme.radius_sm,
            ))
        }
        _ => tile.child(entry_icon(
            Key::named("siderita-cell-icon"),
            entry,
            glyph,
            frame.cx.theme,
        )),
    };
    let tile = if state.starred {
        tile.child(star_badge(CELL_STAR, tile_side, 2.0))
    } else {
        tile
    };
    let tile = match tag {
        Some(tag) => tile.child(type_tag(frame, tag)),
        None => tile,
    };
    let name = entry.name();
    let mut text = view::col(Key::named("siderita-cell-text")).width(room);
    text.style.align_items = taffy::AlignItems::CENTER;
    if state.renaming {
        text = text.child(view::field(rename_key(), RENAME_FIELD, &name, style).width(room));
    } else {
        text = text.child(
            view::text(Key::named("siderita-cell-name"), &name, style)
                .max_width(room)
                .wrap_lines_middle(2),
        );
    }
    let mut plate = frame
        .relative(view::col(entry_key(&entry.path)))
        .radius(frame.cx.theme.radius_sm)
        .plate(Plate::Row)
        .interactive()
        .padding_xy(0.0, 8.0) // style: allow fixed grid cell geometry
        .gap(8.0); // style: allow fixed grid cell geometry
    plate.style.align_items = taffy::AlignItems::CENTER;
    if state.selected {
        plate = tile_selected(plate, frame.cx.theme);
    }
    if state.drop {
        plate = super::card::rim(plate);
    }
    frame
        .relative(view::pointer_area(slot_key(&entry.path), right_button()))
        .size(size.0, size.1)
        .padding(CELL_INSET)
        .opacity(look.opacity)
        .child(plate.grow().child(tile).child(text))
}

/// The grid over `ordered` entries at `viewport`: cells of [`GRID`],
/// the cursor's cell ringed, the room the capsule needs under the last row.
pub fn grid_body(
    frame: &Frame<'_, '_>,
    ordered: &[&Entry],
    marks: RowMarks<'_>,
    state: &GridState,
    pictures: &Pictures,
    viewport: Rect,
) -> View {
    let layout = GRID;
    let count = ordered.len();
    let mut view = grid(
        list_key(),
        state,
        count,
        &layout,
        (viewport.w, viewport.h),
        |i, size| {
            let entry = ordered[i];
            cell(
                frame,
                entry,
                CellState {
                    selected: marks.selected.contains(&entry.path),
                    cut: marks.cut.contains(&entry.path),
                    dim: marks.dim.contains(&entry.path),
                    renaming: marks.renaming == Some(entry.path.as_path()),
                    drop: marks.drop == Some(entry.path.as_path()),
                    starred: marks.starred.contains(&entry.path),
                    thumb: pictures.state(picture_key(&entry.path)),
                },
                size,
            )
        },
    );
    // The blank row that clears the capsule, at its real height: appended to
    // the content column inside the scroll area (child 1; its child 0).
    if let Some(body) = view
        .children
        .get_mut(1)
        .and_then(|content| content.children.first_mut())
    {
        body.children.push(
            view::col(Key::named("siderita-grid-footer"))
                .height(footer(frame.cx.theme.metrics.button))
                .width(viewport.w),
        );
    }
    placed(view, viewport)
}

/// The rectangles of `ordered` entries in the grid's content.
pub fn grid_places(ordered: &[&Entry], width: f32) -> Vec<Placed> {
    let layout = GRID;
    let cols = layout.columns(width);
    let size = layout.cell_size(width);
    ordered
        .iter()
        .enumerate()
        .map(|(i, entry)| Placed {
            path: entry.path.clone(),
            rect: Rect {
                x: (i % cols) as f32 * size.0 + CELL_INSET,
                y: (i / cols) as f32 * size.1 + CELL_INSET,
                w: size.0 - 2.0 * CELL_INSET,
                h: size.1 - 2.0 * CELL_INSET,
            },
        })
        .collect()
}

/// The rectangles of the list's rows in its content, `width` wide.
pub fn row_places(ordered: &[&Entry], width: f32, row_height: f32) -> Vec<Placed> {
    let items = list_items(ordered);
    let tops = item_tops(&items, row_height);
    items
        .iter()
        .enumerate()
        .filter_map(|(at, item)| {
            let entry = ordered.get((*item)?)?;
            Some(Placed {
                path: entry.path.clone(),
                rect: Rect {
                    x: 0.0,
                    y: *tops.get(at)?,
                    w: width,
                    h: row_height,
                },
            })
        })
        .collect()
}

/// The rubber band over the viewport: `band` is in content coordinates, the
/// list is scrolled by `offset`, and what falls outside `viewport` is cut.
pub fn band_overlay(band: Rect, offset: f32, viewport: Rect) -> View {
    let x0 = band.x.clamp(0.0, viewport.w);
    let x1 = (band.x + band.w).clamp(0.0, viewport.w);
    let y0 = (band.y - offset).clamp(0.0, viewport.h);
    let y1 = (band.y + band.h - offset).clamp(0.0, viewport.h);
    view::col(Key::named("siderita-band"))
        .size((x1 - x0).max(0.0), (y1 - y0).max(0.0))
        .radius(3.0) // style: allow fixed geometry
        .fill(Role::AccentSoft)
        .stroke(Role::Accent)
        .stroke_width(1.0)
        .absolute(viewport.x + x0, viewport.y + y0)
}
