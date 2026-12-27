//! The history's view: the card with its rows, each a thumbnail (or the film
//! glyph of a recording), the name over its details and the four buttons; or
//! the note that there is nothing yet.

use celestina_app::{
    controls::{card, icon_button, thumbnail, Label, ThumbState},
    list::{list, Rows},
    View, ViewCx,
};
use celestina_app_kit::selection;
use celestina_app_pieces::{state, State};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, icon, size};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, Plate, PointerSpec};
use chrono::{DateTime, Datelike, Local, Timelike};
use taffy::{AlignItems, LengthPercentageAuto, Position};

use super::{
    copy_key, list_key, menu_key, open_key, row_key, show_key, trash_key, History, Row, DIALOG,
};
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

/// The history card for a window `cx.size` wide, whose list may be `room` px
/// tall: it is as tall as its rows, or `room` and scrolls.
pub fn card_of(history: &History, cx: &ViewCx<'_>, room: f32) -> View {
    let key = Key::named("selenita-history");
    if history.rows.is_empty() {
        return card(key, vec![empty(cx)], cx);
    }
    let count = history.rows.len();
    let height = cx.theme.metrics.large_row;
    history.row_height.set(height);
    let total = height * count as f32;
    let viewport = total.min(room.max(height));
    history.viewport.set(viewport);
    let rows = Rows::Uniform { count, height };
    let body = list(list_key(), &history.list, rows, viewport, |at| {
        history.rows.get(at).map_or_else(
            || view::row(Key::named("selenita-history-gap")),
            |row| row_view(history, row, at, cx),
        )
    });
    card(key, vec![body], cx)
}

/// What the card shows while there is nothing to list.
fn empty(cx: &ViewCx<'_>) -> View {
    let spec = State {
        icon: EMPTY_ICON,
        busy: false,
        phrase: copy::NO_CAPTURES,
        explanation: None,
        action: None,
    };
    state(DIALOG, spec, cx)
}

/// The row at place `at`: a divider over it but the first, the tile, the
/// name and details, and the buttons.
fn row_view(history: &History, row: &Row, at: usize, cx: &ViewCx<'_>) -> View {
    let buttons = buttons(row, cx).shrink(0.0);
    let gaps = &cx.theme.spacing;
    let taken = taken_text(row);
    let details = copy::details(&copy::size(row.entry.size), &taken);
    let name = row
        .entry
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = |part, text: &str, size, role| {
        view::text(
            Key::indexed(part, row.key),
            text,
            TextStyle {
                size,
                weight: Weight::Regular,
                tabular: false,
                role,
            },
        )
    };
    let texts = view::col(Key::indexed("selenita-history-texts", row.key))
        .child(
            text(
                "selenita-history-name",
                &name,
                cx.theme.type_scale.row_title,
                Role::TextHi,
            )
            .elide_middle(),
        )
        .child(
            text(
                "selenita-history-details",
                &details,
                cx.theme.type_scale.row_secondary,
                Role::TextLo,
            )
            .elide(),
        )
        .grow()
        .min_width(0.0);
    let mut node = view::row(row_key(&row.id))
        .height(cx.theme.metrics.large_row)
        .radius(cx.theme.radius_md)
        .padding_xy(gaps.sm, 0.0)
        .gap(gaps.md)
        .plate(Plate::Row)
        .ring_outside(border::FOCUS)
        .interactive()
        .label(copy::entry_label(
            &name,
            row.is_recording(),
            &copy::size(row.entry.size),
            &taken,
        ))
        .children(mark(history, row, at, cx))
        .child(tile(history, row, cx).shrink(0.0))
        .child(texts)
        .child(buttons);
    node.style.align_items = AlignItems::CENTER;
    node.style.position = Position::Relative;
    if at > 0 {
        let mut line = view::row(Key::indexed("selenita-history-divider", row.key))
            .height(1.0)
            .fill(Role::Divider)
            .absolute(gaps.sm, 0.0);
        line.style.inset.right = LengthPercentageAuto::length(gaps.sm);
        node = node.child(line);
    }
    // The wrapper takes the right press; the list rings it, being the row's
    // outermost node.
    let spec = PointerSpec {
        buttons: celestina_ui::ButtonMask::RIGHT,
        ..PointerSpec::default()
    };
    view::pointer_area(menu_key(&row.id), spec)
        .radius(cx.theme.radius_md)
        .ring_outside(border::FOCUS)
        .child(node.grow().min_width(0.0))
}

/// The wash and the leading bar of the cursor's row.
fn mark(history: &History, row: &Row, at: usize, cx: &ViewCx<'_>) -> Option<View> {
    (history.cursor() == Some(at)).then(|| {
        let key = Key::indexed("selenita-history-selected", row.key);
        let mut mark = selection::mark(key, cx.theme.radius_md)
            .fill(Role::SelectedWash)
            .absolute(0.0, 0.0);
        mark.style.inset.right = LengthPercentageAuto::length(0.0);
        mark.style.inset.bottom = LengthPercentageAuto::length(0.0);
        mark
    })
}

/// The thumbnail of a picture, or the film glyph of a recording. The tile is
/// not a control: the row and its buttons take the pointer and the keys.
fn tile(history: &History, row: &Row, cx: &ViewCx<'_>) -> View {
    let key = Key::indexed("selenita-history-tile", row.key);
    if row.is_recording() {
        let mut film = view::draw(
            key,
            vec![DrawPart {
                shape: DrawShape::Plate {
                    radius: cx.theme.metrics.radius.sm,
                },
                ink: Ink::of(Role::ControlFill),
            }],
        )
        .size(TILE.0, TILE.1)
        .radius(cx.theme.metrics.radius.sm)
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
        .gap(cx.theme.spacing.xs)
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
