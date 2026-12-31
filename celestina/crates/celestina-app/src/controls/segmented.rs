//! The segmented control: a card holding a row of labels (or of icons), one
//! of them chosen.
#![forbid(unsafe_code)]

use celestina_paint::{Role, Weight};
use celestina_tokens::{border, icon};
use celestina_ui::{view, Ink, Key, View};
use taffy::{Dimension, JustifyContent, LengthPercentageAuto, Position};

use super::field::{centred, ghost_ink, part, plate, text_style};
use super::Label;
use crate::ViewCx;

#[cfg(test)]
mod tests;

/// The key of option `index` of the control keyed `key`: what its
/// `UiEvent::Click` carries.
pub fn segment_key(key: &Key, index: usize) -> Key {
    Key::indexed(&format!("{key:?}"), index as u64)
}

/// A card `control.capsule_height` tall with one segment per `options`, `selected`
/// being the chosen one (an index past the end chooses none). The app owns
/// `selected`.
///
/// A click on segment `i` reaches the app as
/// `UiEvent::Click(segment_key(&key, i))`. From the keyboard, Tab walks the
/// segments, Enter or Space on one is `UiEvent::Activate` of its key, and
/// the Left and Right arrows move the focus to the segment beside it and
/// choose it (`UiEvent::Activate` of that segment's key); they stop at the
/// ends.
pub fn segmented(key: Key, options: &[&str], selected: usize, cx: &ViewCx<'_>) -> View {
    let space = cx.theme.spacing;
    card(
        key,
        options.len(),
        selected,
        cx,
        |segment, index, chosen| {
            let style = if chosen {
                text_style(cx.theme.type_scale.body, Weight::Semibold, Role::TextHi)
            } else {
                text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextLo)
            };
            let words = part(segment.key, "label");
            let text = options.get(index).copied().unwrap_or_default();
            segment
                .padding_xy(space.md, 0.0)
                .child(view::text(words, text, style).elide())
        },
    )
}

/// [`segmented`] with an icon for each segment instead of words: `items` is
/// each segment's icon name and its [`Label`], which the popup shows on
/// hover (an icon alone says nothing). The chosen icon is drawn in the
/// accent. Keys, keyboard and activation are those of [`segmented`].
pub fn segmented_icons(
    key: Key,
    items: &[(&'static str, Label)],
    selected: usize,
    cx: &ViewCx<'_>,
) -> View {
    let space = cx.theme.spacing;
    card(key, items.len(), selected, cx, |segment, index, chosen| {
        let Some((name, label)) = items.get(index) else {
            return segment;
        };
        let tint = if chosen {
            Role::AccentLink
        } else {
            Role::TextHi
        };
        let glyph = view::icon(part(segment.key, "icon"), name, icon::SM).tint(tint);
        segment
            .padding_xy(space.sm, 0.0)
            .label(label.text(true))
            .child(glyph)
    })
}

/// [`segmented`] as the tabs of a panel: each segment has its icon and its
/// label, all as wide as each other across the control, which is a plate of
/// the window ([`View::glass_plate`]). `items` is each segment's icon name
/// and label. Keys, keyboard and activation are those of [`segmented`].
pub fn segmented_tabs(
    key: Key,
    items: &[(&'static str, &str)],
    selected: usize,
    cx: &ViewCx<'_>,
) -> View {
    let space = cx.theme.spacing;
    let tabs = card(key, items.len(), selected, cx, |segment, index, chosen| {
        let Some((name, text)) = items.get(index) else {
            return segment;
        };
        let (weight, role) = if chosen {
            (Weight::Semibold, Role::TextHi)
        } else {
            (Weight::Regular, Role::TextLo)
        };
        let style = text_style(cx.theme.type_scale.body, weight, role);
        let glyph = view::icon(part(segment.key, "icon"), name, icon::SM).tint(role);
        let words = view::text(part(segment.key, "label"), text, style).elide();
        let mut segment = segment
            .grow()
            .min_width(0.0)
            .padding_xy(space.sm, 0.0)
            .gap(space.sm)
            .child(glyph)
            .child(words);
        segment.style.flex_basis = Dimension::length(0.0);
        segment.style.justify_content = JustifyContent::CENTER;
        segment
    });
    tabs.glass_plate()
}

/// The key of the selected plate of the control keyed `key`.
pub(crate) fn selected_key(key: &Key) -> Key {
    part(*key, "selected")
}

/// The plate of the chosen segment, under its content: one key whichever
/// segment holds it, so a new choice slides it there from the old one
/// ([`View::slides`]); the labels change at once.
fn selected_plate(key: &Key, radius: f32) -> View {
    let mut plate = view::draw(
        selected_key(key),
        plate(radius, Ink::of(Role::SelectedWash)),
    )
    .absolute(0.0, 0.0)
    .slides()
    .at_once();
    plate.style.inset.right = LengthPercentageAuto::length(0.0);
    plate.style.inset.bottom = LengthPercentageAuto::length(0.0);
    plate
}

/// The card of a segmented control and the plate, focus ring and
/// neighbours of each of its `count` segments; `fill` puts the content in
/// segment `index` (`chosen` or not).
fn card(
    key: Key,
    count: usize,
    selected: usize,
    cx: &ViewCx<'_>,
    fill: impl Fn(View, usize, bool) -> View,
) -> View {
    let space = cx.theme.spacing;
    let inner = cx.theme.radius_button - space.xs;
    let segments = (0..count).map(|index| {
        let own = segment_key(&key, index);
        let chosen = index == selected;
        // The chosen segment's plate is its child, which keeps no hover.
        let ink = if chosen {
            Ink::of(Role::SelectedWash).alpha(0.0)
        } else {
            ghost_ink(cx, own, cx.lit(own), Role::RowPressed)
        };
        let before = index.checked_sub(1).map(|i| segment_key(&key, i));
        let after = (index + 1 < count).then(|| segment_key(&key, index + 1));
        cx.neighbours(own, before, after);
        let mut segment = centred(view::draw(own, plate(inner, ink)))
            .radius(inner)
            .ring_outside(border::FOCUS)
            .interactive()
            .focusable();
        segment.style.position = Position::Relative;
        if chosen {
            segment = segment.child(selected_plate(&key, inner));
        }
        fill(segment, index, chosen)
    });
    view::row(key)
        .fill(Role::Card)
        .radius(cx.theme.radius_button)
        .height(cx.theme.control.capsule_height)
        .padding(space.xs)
        .gap(space.sm)
        .children(segments)
}
