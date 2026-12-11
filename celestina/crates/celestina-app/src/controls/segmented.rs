//! The segmented control: a card holding a row of labels, one of them
//! chosen.
#![forbid(unsafe_code)]

use celestina_paint::{Role, Weight};
use celestina_tokens::{border, control};
use celestina_ui::{view, Ink, Key, View};

use super::field::{centred, ghost_ink, part, plate, text_style};
use crate::ViewCx;

#[cfg(test)]
mod tests;

/// The key of option `index` of the control keyed `key`: what its
/// `UiEvent::Click` carries.
pub fn segment_key(key: &Key, index: usize) -> Key {
    Key::indexed(&format!("{key:?}"), index as u64)
}

/// A card `SEGMENT_HEIGHT` tall with one segment per `options`, `selected`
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
    let inner = cx.theme.radius_button - space.xs;
    let segments = options.iter().enumerate().map(|(index, label)| {
        let own = segment_key(&key, index);
        let chosen = index == selected;
        let ink = if chosen {
            Ink::of(Role::SurfaceSelected)
        } else {
            ghost_ink(cx, own, cx.lit(own), Role::RowPressed)
        };
        let style = if chosen {
            text_style(cx.theme.type_scale.body, Weight::Semibold, Role::TextHi)
        } else {
            text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextLo)
        };
        let before = index.checked_sub(1).map(|i| segment_key(&key, i));
        let after = (index + 1 < options.len()).then(|| segment_key(&key, index + 1));
        cx.neighbours(own, before, after);
        centred(view::draw(own, plate(inner, ink)))
            .radius(inner)
            .padding_xy(space.md, 0.0)
            .ring_outside(border::FOCUS)
            .child(view::text(part(own, "label"), label, style))
            .interactive()
            .focusable()
    });
    view::row(key)
        .fill(Role::Card)
        .radius(cx.theme.radius_button)
        .height(control::SEGMENT_HEIGHT)
        .padding(space.xs)
        .gap(space.sm)
        .children(segments)
}
