//! The capture menu's view: the subtitle, the shots and the recordings as
//! tiles and the tools as bubbles, and the size it takes.

use celestina_paint::{Role, Theme};
use celestina_ui::{view, Key, View};

use super::{CaptureAction, MENU_W};
use crate::{
    copy,
    pieces::screenshot,
    sheet::{
        subtitle::{subtitle, SUBTITLE_H},
        tile,
    },
};

/// The menu card.
#[must_use]
pub fn menu_key() -> Key {
    Key::named("capture-menu")
}

/// The record group's tiles in one line.
const RECORDS_IN_LINE: usize = 2;

/// The menu's size: the subtitle, a line of tiles for the shots and the ones
/// the record group takes, the line of bubbles and the body's padding (`xs` on
/// top, `sm` below and at the sides).
#[must_use]
pub fn list_size(theme: &Theme, recording: bool) -> (f32, f32) {
    let [_, records, _] = CaptureAction::groups(recording);
    let lines = 1 + records.len().div_ceil(RECORDS_IN_LINE);
    let h = theme.spacing.xs
        + SUBTITLE_H
        + lines as f32 * (tile::TALL_H + tile::GAP)
        + tile::GAP
        + tile::BUBBLE
        + theme.spacing.sm;
    (MENU_W, h)
}

/// The menu; the record group is the stop tile alone while `recording`.
#[must_use]
pub fn view(theme: &Theme, recording: bool) -> View {
    let (w, h) = list_size(theme, recording);
    let [shots, records, tools] = CaptureAction::groups(recording);
    let tall = |action: &CaptureAction, in_line: usize| {
        // The stop tile is the one thing in the menu that is under way: it
        // takes the danger tone the piece shows.
        let ink = if recording && *action == CaptureAction::Record {
            Role::Danger
        } else {
            Role::TextHi
        };
        let piece = tile::tall(
            theme,
            action.key(),
            action.icon(recording),
            ink,
            action.label(recording),
        );
        // The tiles of a line share it evenly.
        let gaps = tile::GAP * in_line.saturating_sub(1) as f32;
        let width = (w - 2.0 * theme.spacing.sm - gaps) / in_line.max(1) as f32;
        tile::keyed(theme, piece, action.hint(recording), width)
    };
    let bubble = |action: &CaptureAction| {
        let piece = tile::bubble(
            theme,
            action.key(),
            action.icon(recording),
            (Role::TextHi, Role::TextHi),
            action.label(recording),
        );
        tile::keyed(theme, piece, action.hint(recording), tile::BUBBLE)
    };
    let records = records
        .chunks(RECORDS_IN_LINE)
        .enumerate()
        .map(|(n, pair)| {
            tile::line(Key::indexed("capture-records", n as u64), false)
                .children(pair.iter().map(|a| tall(a, pair.len())))
        });
    view::col(menu_key())
        .size(w, h)
        .padding_sides(theme.spacing.xs, theme.spacing.sm, theme.spacing.sm)
        .gap(tile::GAP)
        .child(subtitle(
            theme,
            &screenshot::face(),
            copy::PIECE_CAPTURE,
            None,
        ))
        .child(
            tile::line(Key::named("capture-shots"), false)
                .children(shots.iter().map(|a| tall(a, shots.len()))),
        )
        .children(records)
        .child(tile::line(Key::named("capture-tools"), true).children(tools.iter().map(bubble)))
}
