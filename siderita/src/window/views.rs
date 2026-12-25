//! The entries a window lists and how it shows them: list rows, the details
//! table and its sortable header, the empty state, and the formats of sizes
//! and dates (`siderita-qt-main-window.md` §6, §9).

use celestina_tokens::generated::{opacity, radius, size, spacing};
use std::{
    cmp::Ordering,
    collections::BTreeSet,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use celestina_app::{
    controls::ThumbState,
    list::{list, ListState, Rows},
    FieldId, Key, Rect, View,
};
use celestina_app_kit::grid::GridLayout;
use celestina_media::grid::{grid, GridState};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{fit_end, fit_middle, view, ButtonMask, Plate, PointerSpec};
use siderita_core::compare_names;
use siderita_parts::{selection::Placed, thumbnails::Pictures};
use taffy::LengthPercentageAuto;

use super::{
    icon::entry_icon,
    layout::{DETAILS_HEIGHT, FOOTER, ROW_HEIGHT},
    Frame,
};
use crate::copy;
pub use siderita_model::entry::{
    format_date, format_date_compact, Entry, EntryKind, Group, Sort, SortField, ViewMode,
};
pub use siderita_model::format::size as format_size;

/// Glyph tile of a row (token candidate: `glyphTile`).
const TILE: f32 = size::GLYPH_TILE;
/// Radius of a row's highlight and of the header's cells.
const ROW_RADIUS: f32 = radius::SM;
/// Where a row's text starts: tile at 14, gap 12.
const TEXT_X: f32 = 60.0;
/// A list row's plate pads its cells this much a side; the column titles'
/// strip pads its own the same.
const ROW_PLATE_PAD: f32 = 10.0;
/// The columns of the details table (token candidates).
const SIZE_COLUMN: f32 = 92.0;
const DATE_COLUMN: f32 = 150.0;
const TYPE_COLUMN: f32 = 96.0;
const COLUMN_GAP: f32 = spacing::MD;
/// Opacity of hidden and of cut entries.
pub const HIDDEN_OPACITY: f32 = opacity::DISABLED;
pub const CUT_OPACITY: f32 = opacity::UNAVAILABLE_CONTENT;
/// A rough glyph width, to cut a name before the window's text system
/// measures it (a view has no measure).
const GLYPH_WIDTH: f32 = 7.0;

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
fn name_node(entry: &Entry, shown: &str, style: TextStyle, renaming: bool, width: f32) -> View {
    if renaming {
        view::field(rename_key(), RENAME_FIELD, &entry.name(), style).width(width)
    } else {
        view::text(Key::named("siderita-row-name"), shown, style)
    }
}

/// What a row needs besides its entry.
#[derive(Clone, Copy)]
pub struct RowState {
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

fn cut_name(name: &str, room: f32) -> String {
    fit_middle(name, room, |t| t.chars().count() as f32 * GLYPH_WIDTH)
}

fn spacer(key: Key) -> View {
    view::col(key).grow()
}

/// A text in a column `width` wide, flush right.
fn right(key: Key, width: f32, text: View) -> View {
    view::row(key).width(width).child(spacer(key)).child(text)
}

fn cut_end(text: &str, room: f32) -> String {
    fit_end(text, room, |t| t.chars().count() as f32 * GLYPH_WIDTH)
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
    let tile = frame
        .centre(
            view::col(Key::named("siderita-row-tile"))
                .size(TILE, TILE)
                .clip(),
        )
        .child(entry_icon(
            Key::named("siderita-row-icon"),
            entry,
            if entry.is_folder() { TILE } else { 20.0 },
            frame.cx.theme,
        ));
    let tile = if state.starred {
        tile.child(star_badge(ROW_STAR, TILE, 1.0))
    } else {
        tile
    };
    let mut plate = frame
        .relative(frame.middle(view::row(key)))
        .radius(ROW_RADIUS)
        .plate(Plate::Row)
        .interactive()
        .padding_xy(ROW_PLATE_PAD, 0.0)
        .gap(COLUMN_GAP)
        .height(ROW_HEIGHT);
    if state.selected {
        plate = plate.fill(Role::BadgeAccentFill).child(
            view::col(Key::named("siderita-row-mark"))
                .size(3.0, 18.0)
                .radius(1.5)
                .fill(Role::Accent)
                .absolute(0.0, (ROW_HEIGHT - 18.0) / 2.0),
        );
    }
    if state.drop {
        plate = super::card::rim(plate);
    }
    plate = plate.child(tile);
    if state.details {
        let fixed = SIZE_COLUMN + DATE_COLUMN + TYPE_COLUMN + 3.0 * COLUMN_GAP;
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
            view::text(Key::named(name), &cut_end(text, DATE_COLUMN), muted)
        };
        plate = plate
            .child(
                view::col(Key::named("siderita-row-text"))
                    .grow()
                    .child(name_node(
                        entry,
                        &cut_name(&entry.name(), (room - fixed).max(60.0)),
                        name_style,
                        state.renaming,
                        (room - fixed).max(60.0),
                    )),
            )
            .child(right(
                Key::named("siderita-row-size"),
                SIZE_COLUMN,
                cell("siderita-row-size-text", &size),
            ))
            .child(
                view::row(Key::named("siderita-row-date"))
                    .width(DATE_COLUMN)
                    .child(cell("siderita-row-date-text", &date)),
            )
            .child(
                view::row(Key::named("siderita-row-type"))
                    .width(TYPE_COLUMN)
                    .child(cell("siderita-row-type-text", entry.type_label())),
            );
    } else {
        plate = plate.child(
            view::col(Key::named("siderita-row-text"))
                .gap(1.0)
                .child(name_node(
                    entry,
                    &cut_name(&entry.name(), room),
                    name_style,
                    state.renaming,
                    room,
                ))
                .child(view::text(
                    Key::named("siderita-row-sub"),
                    &cut_end(&entry.subtitle_line(), room),
                    muted,
                )),
        );
    }
    // The slot is the row's 52; the highlight inside is inset 4 each side.
    // The slot is the area of the row's right-click menu; its plate fills it.
    frame
        .relative(view::pointer_area(slot_key(&entry.path), right_button()))
        .padding_xy(super::layout::ROW_SLOT_INSET, 0.0)
        .height(ROW_HEIGHT)
        .opacity(look.opacity)
        .child(plate.grow())
}

/// The sortable header of the details table.
pub fn details_header(frame: &Frame<'_, '_>, sort: Sort, rect: Rect) -> View {
    let scale = &frame.cx.theme.type_scale;
    // The strip is a row's plate: its padding, the tile's room and the same
    // gaps, so every title starts where its column's cells start.
    let mut cells = frame
        .middle(view::row(Key::named("siderita-details-cells")))
        .gap(COLUMN_GAP)
        .grow()
        .child(view::col(Key::named("siderita-details-lead")).width(TILE));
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
            .radius(ROW_RADIUS)
            .plate(Plate::Control)
            .interactive()
            .height(rect.h);
        let cell = match field {
            SortField::Name => cell.grow().child(label).child(arrow),
            SortField::Size => cell
                .width(SIZE_COLUMN)
                .child(spacer(Key::indexed("siderita-details-gap", 1)))
                .child(arrow)
                .child(label),
            SortField::Date => cell.width(DATE_COLUMN).child(label).child(arrow),
            SortField::Type => cell.width(TYPE_COLUMN).child(label).child(arrow),
        };
        cells = cells.child(cell);
    }
    frame
        .relative(frame.middle(view::row(Key::named("siderita-details-header"))))
        .size(rect.w, DETAILS_HEIGHT)
        .fill(Role::ControlFill)
        .stroke(Role::Divider)
        .radius(ROW_RADIUS)
        .padding_xy(ROW_PLATE_PAD, 0.0)
        .absolute(rect.x, rect.y)
        .child(cells)
}

/// The empty state, centred in the card.
pub fn empty(frame: &Frame<'_, '_>, card: Rect, searching: bool) -> View {
    let scale = &frame.cx.theme.type_scale;
    let (title, hint) = if searching {
        (copy::EMPTY_SEARCH, copy::EMPTY_SEARCH_HINT)
    } else {
        (copy::EMPTY_FOLDER, copy::EMPTY_FOLDER_HINT)
    };
    frame
        .centre(view::col(Key::named("siderita-empty")))
        .size(card.w, card.h)
        .gap(8.0)
        .absolute(card.x, card.y)
        .child(view::text(
            Key::named("siderita-empty-title"),
            title,
            TextStyle {
                size: scale.header_collapsed,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextHi,
            },
        ))
        .child(view::text(
            Key::named("siderita-empty-hint"),
            hint,
            TextStyle {
                size: scale.row_secondary,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextLo,
            },
        ))
}

/// A section's header, its label as the Qt build's: uppercase, small,
/// 6 px above the header's bottom.
fn section_header(frame: &Frame<'_, '_>, group: Group, index: usize) -> View {
    let scale = &frame.cx.theme.type_scale;
    frame
        .relative(view::row(Key::indexed("siderita-section", index as u64)))
        .height(SECTION_HEIGHT)
        .padding_xy(14.0, 0.0)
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
pub fn item_tops(items: &[Option<usize>]) -> Vec<f32> {
    Rows::tops(items.iter().map(|item| match item {
        None => SECTION_HEIGHT,
        Some(_) => ROW_HEIGHT,
    }))
}

/// The list over `ordered` entries (refs), at `viewport`. Entries that carry
/// a section (a search's results) come under a header each.
pub fn body(
    frame: &Frame<'_, '_>,
    ordered: &[&Entry],
    marks: RowMarks<'_>,
    mode: ViewMode,
    state: &ListState,
    viewport: Rect,
    utc_offset: i64,
) -> View {
    let items = list_items(ordered);
    let mut tops = item_tops(&items);
    // The footer is a blank row, so the last entry clears the capsule.
    tops.push(tops.last().copied().unwrap_or(0.0) + FOOTER);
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
                },
            ),
            None => view::col(Key::named("siderita-list-footer")).height(FOOTER),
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
/// A caption glyph's width, for cutting a name into lines.
const CAPTION_GLYPH: f32 = 6.0;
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

/// A name in at most two lines of `per` glyphs: the first breaks after a
/// separator when one is near, the second is cut at the end.
fn name_lines(name: &str, per: usize) -> (String, Option<String>) {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= per {
        return (name.to_owned(), None);
    }
    let cut = chars[..per]
        .iter()
        .rposition(|c| matches!(c, ' ' | '-' | '_' | '.'))
        .map(|at| at + 1)
        .filter(|at| *at > per / 2)
        .unwrap_or(per);
    let first: String = chars[..cut].iter().collect();
    let rest: String = chars[cut..].iter().collect();
    let room = per as f32 * CAPTION_GLYPH;
    let rest = fit_end(&rest, room, |t| t.chars().count() as f32 * CAPTION_GLYPH);
    (first.trim_end().to_owned(), Some(rest))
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
    let room = (size.0 - CELL_NAME_MARGIN).max(CAPTION_GLYPH);
    let (tile_side, glyph) = cell_tile(size.0);
    let tile = frame
        .centre(view::col(Key::named("siderita-cell-tile")))
        .size(tile_side, tile_side)
        .radius(radius::SM)
        .clip();
    let tile = match state.thumb {
        ThumbState::Ready(handle) => tile.child(
            view::picture(
                Key::named("siderita-cell-picture"),
                handle.id,
                handle.size,
                radius::SM,
            )
            .size(tile_side, tile_side)
            .at_once()
            .absolute(0.0, 0.0),
        ),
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
    let name = entry.name();
    let mut text = view::col(Key::named("siderita-cell-text")).width(room);
    text.style.align_items = taffy::AlignItems::CENTER;
    if state.renaming {
        text = text.child(view::field(rename_key(), RENAME_FIELD, &name, style).width(room));
    } else {
        let (first, second) = name_lines(&name, (room / CAPTION_GLYPH) as usize);
        text = text.child(view::text(Key::named("siderita-cell-name"), &first, style));
        if let Some(second) = second {
            text = text.child(view::text(
                Key::named("siderita-cell-name-2"),
                &second,
                style,
            ));
        }
    }
    let mut plate = frame
        .relative(view::col(entry_key(&entry.path)))
        .radius(ROW_RADIUS)
        .plate(Plate::Row)
        .interactive()
        .padding_xy(0.0, 8.0)
        .gap(8.0);
    plate.style.align_items = taffy::AlignItems::CENTER;
    if state.selected {
        plate = plate.fill(Role::BadgeAccentFill).stroke(Role::Divider);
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
                .height(FOOTER)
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
pub fn row_places(ordered: &[&Entry], width: f32) -> Vec<Placed> {
    let items = list_items(ordered);
    let tops = item_tops(&items);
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
                    h: ROW_HEIGHT,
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
        .radius(3.0)
        .fill(Role::AccentSoft)
        .stroke(Role::Accent)
        .stroke_width(1.0)
        .absolute(viewport.x + x0, viewport.y + y0)
}
