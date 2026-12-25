//! The gallery (G1): square cells of the selected folder's pictures and
//! films in a virtual grid.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    path::Path,
};

use celestina_app::{controls::ThumbState, ViewCx};
use celestina_app_kit::grid::GridLayout;
use celestina_media::{
    grid::grid,
    media_cell::{media_cell, GlanceLook, MediaCell, MediaKind as CellKind},
};
use celestina_ui::{view, Key, View};
use fluorita_core::MediaKind;
use taffy::AlignItems;

use crate::{
    library::Library,
    thumbnails::{Pictures, Want},
};

/// The cells: 170 to 240 wide, 8 apart, square. Token candidates.
pub const LAYOUT: GridLayout = GridLayout {
    min_cell: 170.0,
    max_cell: 240.0,
    gap: 8.0,
    aspect: 1.0,
};

/// The sides of the picture asked for a cell, at the most: the `large`
/// thumbnail's. Smaller cells ask for their own size.
const THUMB_MAX: f32 = 256.0;

/// The gallery's area of the content.
pub fn area_key() -> Key {
    Key::named("fluorita-gallery")
}

/// The grid inside it: the one tab stop and the key of the cursor's keys.
pub fn grid_key() -> Key {
    Key::named("fluorita-gallery-grid")
}

pub fn cell_hash(path: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

/// The key of the cell of `path`: the item's identity, never its place.
pub fn cell_key(path: &Path) -> Key {
    Key::indexed("fluorita-cell", cell_hash(path))
}

/// How a content area `height` tall is shared when it holds pictures, music
/// or both: two thirds and one third when both.
pub fn split(height: f32, gallery: bool, music: bool) -> (f32, f32) {
    match (gallery, music) {
        (true, true) => (
            (height * 2.0 / 3.0).round(),
            height - (height * 2.0 / 3.0).round(),
        ),
        (true, false) => (height, 0.0),
        (false, true) => (0.0, height),
        (false, false) => (0.0, 0.0),
    }
}

/// The indices of the cells the grid builds in an area of `size`, with a row
/// of margin each side: the ones whose pictures are wanted.
pub fn visible(library: &Library, size: (f32, f32)) -> Range<usize> {
    let count = library.gallery().len();
    let cols = LAYOUT.columns(size.0);
    let row = LAYOUT.cell_size(size.0).1 + LAYOUT.gap;
    if count == 0 || row <= 0.0 {
        return 0..0;
    }
    let offset = library.grid.scroll().offset();
    let first = ((offset / row).floor() as usize).saturating_sub(1);
    let last = ((offset + size.1) / row).ceil() as usize + 1;
    (first * cols).min(count)..(last * cols).min(count)
}

/// The pictures the visible cells want, `target` px each.
pub fn wants(library: &Library, size: (f32, f32)) -> Vec<Want> {
    let cell = LAYOUT.cell_size(size.0);
    let side = cell.0.max(cell.1).clamp(32.0, THUMB_MAX).ceil() as u32;
    let range = visible(library, size);
    library.gallery()[range]
        .iter()
        .map(|row| Want {
            key: cell_hash(&row.path),
            path: row.path.clone(),
            target: (side, side),
        })
        .collect()
}

/// What a cell of `kind` shows for a picture in `state`: a film or a track
/// whose poster is not made yet keeps pulsing rather than looking broken.
fn shown(kind: MediaKind, state: ThumbState) -> ThumbState {
    match (kind, state) {
        (MediaKind::Image, state) => state,
        (_, ThumbState::Failed) => ThumbState::Loading,
        (_, state) => state,
    }
}

/// The grid of the gallery in an area of `size`; `glance` is the film
/// playing in its cell and how it looks.
pub fn view(
    library: &Library,
    pictures: &Pictures,
    glance: Option<(&Path, GlanceLook)>,
    size: (f32, f32),
    cx: &ViewCx<'_>,
) -> View {
    let rows = library.gallery();
    let selecting = library.selection_count() > 0;
    let grid = grid(
        grid_key(),
        &library.grid,
        rows.len(),
        &LAYOUT,
        size,
        |index, cell_size| {
            let row = &rows[index];
            let is_film = row.kind == MediaKind::Video;
            let missing = (!row.available).then_some(if is_film {
                CellKind::Film
            } else {
                CellKind::Image
            });
            let thumb = shown(row.kind, pictures.state(cell_hash(&row.path)));
            let cell = MediaCell {
                thumb,
                duration: row.duration.filter(|_| is_film),
                missing,
                selected: library.is_selected(&row.path),
                show_check: selecting,
                cursor: false,
                glance: glance
                    .filter(|(path, _)| *path == row.path.as_path())
                    .map(|(_, look)| look),
            };
            media_cell(cell_key(&row.path), &cell, cell_size, cx).label(row.name.clone())
        },
    );
    let mut area = view::col(area_key()).size(size.0, size.1).child(grid);
    area.style.align_items = AlignItems::STRETCH;
    area
}
