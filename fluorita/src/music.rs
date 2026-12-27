//! The music list on a card: tracks grouped under their artist, 52 px rows with the
//! cover, the title over the album, the track number (the equaliser on the
//! playing row) and the duration.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

use celestina_app::{
    controls::{section_label, thumbnail, ThumbState},
    list::{list, Rows},
    ViewCx,
};
use celestina_app_kit::{animated::equalizer, selection};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{icon, opacity};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto, Position};

use crate::{
    library::{project::MusicRow, Library},
    thumbnails::{Pictures, Want},
};

/// A track row's cover: 36 px. Token candidate.
const COVER: f32 = 36.0;
/// An artist's section label row: the label with its inset and gap below, at the row's foot.
const HEADER_HEIGHT: f32 = 32.0;
/// The title's and the album's type sizes of a row. Token candidates.
const ALBUM_SIZE: f32 = 12.0;

/// One row of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// The artist the rows below belong to.
    Header(String),
    /// The track at this index of the library's music rows.
    Track(usize),
}

/// The rows in projection order with a header where the artist changes.
pub fn items(rows: &[MusicRow]) -> Vec<Item> {
    let mut out = Vec::with_capacity(rows.len() + 8);
    let mut artist: Option<&str> = None;
    for (index, row) in rows.iter().enumerate() {
        if artist != Some(row.artist.as_str()) {
            artist = Some(row.artist.as_str());
            out.push(Item::Header(row.artist.clone()));
        }
        out.push(Item::Track(index));
    }
    out
}

/// The music's area of the content.
pub fn area_key() -> Key {
    Key::named("fluorita-music")
}

pub fn list_key() -> Key {
    Key::named("fluorita-music-list")
}

fn path_hash(path: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

pub fn track_key(path: &Path) -> Key {
    Key::indexed("fluorita-track", path_hash(path))
}

pub fn equaliser_key(path: &Path) -> Key {
    Key::indexed("fluorita-track-equaliser", path_hash(path))
}

/// The loader's key of a track's cover.
pub fn cover_hash(path: &Path) -> u64 {
    path_hash(path)
}

/// The heights of the list's rows.
pub fn heights(items: &[Item], row_height: f32) -> Vec<f32> {
    items
        .iter()
        .map(|item| match item {
            Item::Header(_) => HEADER_HEIGHT,
            Item::Track(_) => row_height,
        })
        .collect()
}

fn cover(row: &MusicRow, pictures: &Pictures, cx: &ViewCx<'_>) -> View {
    let key = Key::indexed("fluorita-track-cover", path_hash(&row.path));
    match pictures.state(path_hash(&row.path)) {
        state @ ThumbState::Ready(_) => thumbnail(key, state, false, (COVER, COVER), cx),
        _ => {
            let mut plate = view::col(key)
                .size(COVER, COVER)
                .radius(cx.theme.metrics.radius.sm)
                .fill(Role::ControlFill)
                .child(
                    view::icon(Key::named("file-music"), "file-music", icon::MD).tint(Role::TextLo),
                );
            plate.style.align_items = AlignItems::CENTER;
            plate.style.justify_content = JustifyContent::CENTER;
            plate
        }
    }
}

fn track_row(row: &MusicRow, playing: bool, pictures: &Pictures, cx: &ViewCx<'_>) -> View {
    let key = track_key(&row.path);
    let theme = cx.theme;
    let title = TextStyle {
        size: theme.type_scale.row_title,
        weight: if playing {
            Weight::Semibold
        } else {
            Weight::Regular
        },
        tabular: false,
        role: if playing {
            Role::AccentLink
        } else {
            Role::TextHi
        },
    };
    let album = TextStyle {
        size: ALBUM_SIZE,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextLo,
    };
    let number = TextStyle {
        size: theme.type_scale.row_secondary,
        weight: Weight::Regular,
        tabular: true,
        role: Role::TextLo,
    };
    let names = view::col(Key::indexed("fluorita-track-names", path_hash(&row.path)))
        .child(
            view::text(
                Key::indexed("fluorita-track-title", path_hash(&row.path)),
                &row.title,
                title,
            )
            .elide(),
        )
        .child(
            view::text(
                Key::indexed("fluorita-track-album", path_hash(&row.path)),
                &row.album,
                album,
            )
            .elide(),
        )
        .min_width(0.0);
    let mut spacer = view::row(Key::indexed("fluorita-track-space", path_hash(&row.path))).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut line = view::row(key)
        .height(theme.metrics.large_row)
        .radius(theme.radius_md)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .plate(Plate::Row)
        .interactive()
        .focusable()
        .child(cover(row, pictures, cx))
        .child(names)
        .child(spacer);
    if playing {
        // Else the mark spans the window, not the row.
        line.style.position = Position::Relative;
        let id = path_hash(&row.path);
        let mut mark = selection::mark(Key::indexed("fluorita-track-mark", id), theme.radius_md)
            .fill(Role::SelectedWash)
            .absolute(0.0, 0.0);
        mark.style.inset.right = LengthPercentageAuto::length(0.0);
        mark.style.inset.bottom = LengthPercentageAuto::length(0.0);
        line = line.child(mark).child(equalizer(
            equaliser_key(&row.path),
            Role::AccentLink,
            true,
            cx,
        ));
    } else if let Some(n) = row.number {
        line = line.child(view::text(
            Key::indexed("fluorita-track-number", path_hash(&row.path)),
            &n.to_string(),
            number,
        ));
    }
    if let Some(length) = row.duration {
        line = line.child(view::text(
            Key::indexed("fluorita-track-length", path_hash(&row.path)),
            &celestina_media::media_cell::duration_text(length),
            number,
        ));
    }
    line.style.align_items = AlignItems::CENTER;
    if !row.available {
        line = line.opacity(opacity::DISABLED_CONTENT);
    }
    line
}

/// The list's viewport in an area `height` tall: the card's padding is
/// above and below it.
pub fn viewport(height: f32, plate_padding: f32) -> f32 {
    (height - 2.0 * plate_padding).max(0.0)
}

/// The list on a card filling an area of `size`.
pub fn view(library: &Library, pictures: &Pictures, size: (f32, f32), cx: &ViewCx<'_>) -> View {
    let padding = cx.theme.metrics.plate_padding;
    let viewport = viewport(size.1, padding);
    let rows = library.music();
    let entries = items(rows);
    let tops = Rows::tops(heights(&entries, cx.theme.metrics.large_row));
    let body = list(
        list_key(),
        &library.list,
        Rows::Varied(&tops),
        viewport,
        |index| match &entries[index] {
            Item::Header(artist) => {
                let mut header = view::col(Key::indexed("fluorita-music-header", index as u64))
                    .height(HEADER_HEIGHT)
                    .child(section_label(
                        Key::indexed("fluorita-music-artist", index as u64),
                        artist,
                        cx,
                    ));
                header.style.justify_content = JustifyContent::FLEX_END;
                header
            }
            Item::Track(track) => {
                let row = &rows[*track];
                let playing = library.playing() == Some(row.path.as_path());
                track_row(row, playing, pictures, cx)
            }
        },
    );
    view::col(area_key())
        .size(size.0, size.1)
        .fill(Role::Card)
        .glass_plate()
        .radius(cx.theme.radius_lg)
        .padding(padding)
        .child(body)
}

/// The covers the rows in view want, with a screenful of margin: twice the
/// cover's side, as the picture's size in device pixels.
pub fn wants(library: &Library, height: f32, row_height: f32) -> Vec<Want> {
    let rows = library.music();
    let entries = items(rows);
    let offset = library.list.scroll().offset();
    let (from, to) = (offset - height, offset + 2.0 * height);
    let side = (COVER * 2.0) as u32;
    let mut top = 0.0;
    let mut out = Vec::new();
    for (item, row_height) in entries.iter().zip(heights(&entries, row_height)) {
        let bottom = top + row_height;
        if bottom >= from && top <= to {
            if let Item::Track(index) = item {
                let row = &rows[*index];
                out.push(Want {
                    key: cover_hash(&row.path),
                    path: row.path.clone(),
                    target: (side, side),
                });
            }
        }
        top = bottom;
    }
    out
}
