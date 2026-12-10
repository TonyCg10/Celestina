//! The capture menu's view: the subtitle, then the groups of rows with a
//! divider between two, and the size it takes.

use celestina_paint::{Role, Theme, Weight};
use celestina_ui::{view, Key, Plate, View};

use super::{CaptureAction, MENU_W};
use crate::{
    copy,
    island::view::{centred, text_style},
    pieces::screenshot,
    sheet::subtitle::{subtitle, SUBTITLE_H},
};

/// A row's icon, logical px.
const ICON: f32 = 18.0;
/// The divider's thickness, logical px.
const DIVIDER_H: f32 = 1.0;

/// The menu card.
#[must_use]
pub fn menu_key() -> Key {
    Key::named("capture-menu")
}

/// The divider before group `n` (1 or 2), with its margins.
#[must_use]
pub fn divider_key(n: usize) -> Key {
    Key::indexed("capture-divider", n as u64)
}

/// A row's label.
#[must_use]
pub fn label_key(action: CaptureAction) -> Key {
    Key::indexed("capture-label", action as u64)
}

/// A row's key letter.
#[must_use]
pub fn hint_key(action: CaptureAction) -> Key {
    Key::indexed("capture-hint", action as u64)
}

/// The menu's size: the subtitle, the rows, a divider (with its margins)
/// between two groups and the body's padding (`xs` on top, `sm` below and at
/// the sides).
#[must_use]
pub fn list_size(theme: &Theme, recording: bool) -> (f32, f32) {
    let groups = CaptureAction::groups(recording);
    let rows: usize = groups.iter().map(|group| group.len()).sum();
    let dividers = groups.len() - 1;
    (
        MENU_W,
        theme.spacing.xs
            + SUBTITLE_H
            + rows as f32 * theme.row_height
            + dividers as f32 * (DIVIDER_H + 2.0 * theme.spacing.xs)
            + theme.spacing.sm,
    )
}

/// The menu; the record group is the stop row alone while `recording`.
#[must_use]
pub fn view(theme: &Theme, recording: bool) -> View {
    let (w, h) = list_size(theme, recording);
    let mut card = view::col(menu_key()).size(w, h).padding_sides(
        theme.spacing.xs,
        theme.spacing.sm,
        theme.spacing.sm,
    );
    card = card.child(subtitle(
        theme,
        &screenshot::face(recording),
        copy::PIECE_CAPTURE,
        None,
    ));
    for (n, group) in CaptureAction::groups(recording).into_iter().enumerate() {
        if n > 0 {
            card = card.child(divider(theme, n));
        }
        for action in group {
            card = card.child(row(theme, *action, recording));
        }
    }
    card
}

fn row(theme: &Theme, action: CaptureAction, recording: bool) -> View {
    // The stop row is the one thing in the menu that is under way: it takes
    // the danger tone the piece shows.
    let ink = if recording && action == CaptureAction::Record {
        Role::Danger
    } else {
        Role::TextHi
    };
    centred(view::row(action.key()))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.radius_button)
        .interactive()
        .plate(Plate::Row)
        .focusable()
        .child(view::icon(Key::named("capture-icon"), action.icon(recording), ICON).tint(ink))
        .child(
            view::text(
                label_key(action),
                action.label(recording),
                text_style(theme.type_scale.body, Weight::Regular, false, ink),
            )
            .grow(),
        )
        .child(view::text(
            hint_key(action),
            action.hint(),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ))
}

fn divider(theme: &Theme, n: usize) -> View {
    view::col(divider_key(n))
        .padding_xy(0.0, theme.spacing.xs)
        .child(
            view::row(Key::named("capture-divider-line"))
                .height(DIVIDER_H)
                .fill(Role::Divider),
        )
}
