//! The history's view: the card with its rows, each a thumbnail (or the film
//! glyph of a recording), the name over its details and the four buttons; or
//! the note that there is nothing yet.

use celestina_app::{
    controls::{card, icon_button, thumbnail, Label, ThumbState},
    list::{list, Rows},
    View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, control, icon, radius, size, spacing};
use celestina_ui::{fit_end, view, DrawPart, DrawShape, Ink, Key, Plate};
use chrono::{DateTime, Datelike, Local, Timelike};
use taffy::{AlignItems, LengthPercentageAuto, Position};

use super::{copy_key, list_key, open_key, row_key, show_key, trash_key, History, Row, ROW_HEIGHT};
use crate::copy;

/// The tile's size: the preview's 56 by 34. The glyph tile tokens name them.
const TILE: (f32, f32) = (size::GLYPH_TILE_LG, size::GLYPH_TILE);

/// The buttons' icons.
const OPEN_ICON: &str = "image";
const COPY_ICON: &str = "copy";
const SHOW_ICON: &str = "folder-open";
const TRASH_ICON: &str = "user-trash";
const FILM_ICON: &str = "film";
const EMPTY_ICON: &str = "image";

/// How wide a glyph of a name is, against the type's size. A view has no text
/// measure: the cut assumes this, a little more than a sans face's mean.
const GLYPH_WIDTH: f32 = 0.55;

/// The history card for a window `cx.size` wide, whose list may be `room` px
/// tall: it is as tall as its rows, or `room` and scrolls.
pub fn card_of(history: &History, cx: &ViewCx<'_>, room: f32) -> View {
    let key = Key::named("selenita-history");
    if history.rows.is_empty() {
        return card(key, vec![empty(cx)], cx);
    }
    let count = history.rows.len();
    let total = ROW_HEIGHT * count as f32;
    let viewport = total.min(room.max(ROW_HEIGHT));
    history.viewport.set(viewport);
    let rows = Rows::Uniform {
        count,
        height: ROW_HEIGHT,
    };
    let body = list(list_key(), &history.list, rows, viewport, |at| {
        history.rows.get(at).map_or_else(
            || view::row(Key::named("selenita-history-gap")),
            |row| row_view(history, row, at, cx),
        )
    });
    card(key, vec![body], cx)
}

/// The note in a card of its own height while there is nothing to list.
fn empty(cx: &ViewCx<'_>) -> View {
    let mut note = view::row(Key::named("selenita-history-empty"))
        .gap(spacing::SM)
        .padding_xy(spacing::SM, spacing::SM)
        .child(
            view::icon(
                Key::named("selenita-history-empty-icon"),
                EMPTY_ICON,
                icon::SM,
            )
            .tint(Role::TextLo),
        )
        .child(view::text(
            Key::named("selenita-history-empty-text"),
            copy::NO_CAPTURES,
            TextStyle {
                size: cx.theme.type_scale.body,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextLo,
            },
        ));
    note.style.align_items = AlignItems::CENTER;
    note
}

/// The row at place `at`: a divider over it but the first, the tile, the
/// name and details, and the buttons.
fn row_view(history: &History, row: &Row, at: usize, cx: &ViewCx<'_>) -> View {
    let buttons = buttons(row, cx);
    let button_count = if row.is_recording() { 3.0 } else { 4.0 };
    let actions = button_count * control::ICON_BUTTON_SIZE + (button_count - 1.0) * spacing::XS;
    let room = cx.size.0
        - 2.0 * size::WINDOW_MARGIN
        - 2.0 * spacing::CARD_INSET
        - 2.0 * spacing::SM
        - TILE.0
        - 2.0 * spacing::MD
        - actions;
    let taken = taken_text(row);
    let details = copy::details(&copy::size(row.entry.size), &taken);
    let name = row
        .entry
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let title = cx.theme.type_scale.row_title;
    let shown = fit_end(&name, room, |text| {
        text.chars().count() as f32 * title * GLYPH_WIDTH
    });
    let texts = view::col(Key::indexed("selenita-history-texts", row.key))
        .child(view::text(
            Key::indexed("selenita-history-name", row.key),
            &shown,
            TextStyle {
                size: title,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextHi,
            },
        ))
        .child(view::text(
            Key::indexed("selenita-history-details", row.key),
            &details,
            TextStyle {
                size: cx.theme.type_scale.row_secondary,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextLo,
            },
        ))
        .grow();
    let mut node = view::row(row_key(&row.id))
        .height(ROW_HEIGHT)
        .radius(cx.theme.radius_md)
        .padding_xy(spacing::SM, 0.0)
        .gap(spacing::MD)
        .plate(Plate::Row)
        .ring_outside(border::FOCUS)
        .interactive()
        .label(copy::entry_label(
            &name,
            row.is_recording(),
            &copy::size(row.entry.size),
            &taken,
        ))
        .child(tile(history, row, cx))
        .child(texts)
        .child(buttons);
    node.style.align_items = AlignItems::CENTER;
    node.style.position = Position::Relative;
    if at > 0 {
        let mut line = view::row(Key::indexed("selenita-history-divider", row.key))
            .height(1.0)
            .fill(Role::Divider)
            .absolute(spacing::SM, 0.0);
        line.style.inset.right = LengthPercentageAuto::length(spacing::SM);
        node = node.child(line);
    }
    node
}

/// The thumbnail of a picture, or the film glyph of a recording. The tile is
/// not a control: the row and its buttons take the pointer and the keys.
fn tile(history: &History, row: &Row, cx: &ViewCx<'_>) -> View {
    let key = Key::indexed("selenita-history-tile", row.key);
    if row.is_recording() {
        let mut film = view::draw(
            key,
            vec![DrawPart {
                shape: DrawShape::Plate { radius: radius::SM },
                ink: Ink::of(Role::ControlFill),
            }],
        )
        .size(TILE.0, TILE.1)
        .radius(radius::SM)
        .child(view::icon(Key::named("film"), FILM_ICON, icon::MD).tint(Role::TextLo));
        film.style.align_items = AlignItems::CENTER;
        film.style.justify_content = taffy::JustifyContent::CENTER;
        return film;
    }
    let state = history.thumb_of(&row.id).unwrap_or(ThumbState::Loading);
    let mut tile = thumbnail(key, state, false, TILE, cx);
    tile.interactive = false;
    tile.focusable = false;
    tile
}

/// The row's buttons, always shown: open in Fluorita, copy (a picture's
/// only), show in Siderita and trash.
fn buttons(row: &Row, cx: &ViewCx<'_>) -> View {
    let id = &row.id;
    let mut group = view::row(Key::indexed("selenita-history-actions", row.key))
        .gap(spacing::XS)
        .child(icon_button(
            open_key(id),
            OPEN_ICON,
            Label::new(copy::OPEN_IN_FLUORITA).key(copy::KEY_ENTER),
            true,
            cx,
        ));
    if !row.is_recording() {
        group = group.child(icon_button(
            copy_key(id),
            COPY_ICON,
            Label::new(copy::COPY_ENTRY),
            true,
            cx,
        ));
    }
    group = group
        .child(icon_button(
            show_key(id),
            SHOW_ICON,
            Label::new(copy::SHOW_IN_SIDERITA),
            true,
            cx,
        ))
        .child(icon_button(
            trash_key(id),
            TRASH_ICON,
            Label::new(copy::TRASH).key(copy::KEY_TRASH),
            true,
            cx,
        ));
    group.style.align_items = AlignItems::CENTER;
    group
}

/// When a row's entry was taken, in the system's time zone, as a row shows
/// it.
fn taken_text(row: &Row) -> String {
    let local: DateTime<Local> = row.entry.taken_at.into();
    copy::taken(local.day(), local.month(), local.hour(), local.minute())
}
