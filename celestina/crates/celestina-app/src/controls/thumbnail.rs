//! The picture thumbnail (unit IMG of the Cuprita plan, the preview's `.th`):
//! a 16:9 tile that shows a decoded picture, a loading pulse or an unreadable
//! mark, and the accent ring and check badge of the tile chosen in its group.
//! The app decodes on a worker (`celestina-image`) and tells the control what
//! it has; the control owns no decoding and no file.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_paint::{PixmapId, Role};
use celestina_tokens::generated::{border, icon, radius};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};
use taffy::{AlignItems, JustifyContent};

use super::state_amounts;
use crate::glyph::{self, Placing};
use crate::{Lit, Rect, ViewCx};

#[cfg(test)]
mod tests;

/// The gap between a tile and its selection ring, px (the preview's
/// `outline-offset`).
const RING_OFFSET: f32 = 1.0;
/// The side of the badge on the chosen tile, px, and its distance from the
/// tile's right and bottom edges.
const BADGE_SIZE: f32 = 20.0;
const BADGE_INSET: f32 = 6.0;
/// The side of the badge's check, px, and its stroke in grid units (the
/// preview's `.bdg svg`).
const CHECK_SIZE: f32 = 12.0;
const CHECK_STROKE: f32 = 3.5;
/// A full breath of the loading pulse: the preview's 1.2 s `alternate`
/// animation goes there and back.
const PULSE_PERIOD: Duration = Duration::from_millis(2_400);

/// A picture uploaded to the window's painter, and its size in pixels (the
/// control covers its tile with it and crops what overflows).
///
/// It is `Copy`: copies are the same picture, and only [`ImageCx::release`]
/// frees it, once for all of them (a second release is harmless). The id is
/// the window's own: the painter is made once per window and never reused, so
/// a handle is never mistaken for another picture's.
///
/// [`ImageCx::release`]: crate::ImageCx::release
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageHandle {
    pub id: PixmapId,
    pub size: (u32, u32),
}

/// What the app has for a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbState {
    /// The worker has not answered: a pulsing placeholder.
    Loading,
    /// The picture is uploaded.
    Ready(ImageHandle),
    /// The file could not be decoded: an unreadable mark.
    Failed,
}

/// The height of a tile `width` wide: 16:9, rounded to a whole pixel.
pub fn thumbnail_height(width: f32) -> f32 {
    (width * 9.0 / 16.0).round()
}

/// The ring `rect` grown by `by` px on every side.
fn grown((w, h): (f32, f32), by: f32) -> Rect {
    Rect {
        x: -by,
        y: -by,
        w: w + 2.0 * by,
        h: h + 2.0 * by,
    }
}

/// How far into the loading pulse the window's clock is, 0 (the pressed
/// control fill) to 1 (the control fill): there and back, eased. Under
/// reduced motion the clock stands at 0 and so does the pulse.
fn pulse(cx: &ViewCx<'_>) -> f32 {
    let there_and_back = 1.0 - (2.0 * cx.phase(PULSE_PERIOD) - 1.0).abs();
    there_and_back * there_and_back * (3.0 - 2.0 * there_and_back)
}

/// A `size` (width, height) tile in `image`'s state. `selected` is the tile
/// the person chose in its group: an accent ring 1 px outside the tile and a
/// check badge on its lower right.
///
/// Only a ready tile takes the pointer and the keyboard: its click and
/// activation reach the app as for any control, it shows a hairline ring
/// under the pointer, and the tree recoils it under a press. A loading or
/// unreadable tile is a placeholder that cannot be chosen. The ring of the
/// keyboard focus lies where the selection ring does.
///
/// Margin: the selection and focus ring (1 px offset plus its 2 px stroke)
/// and the hover hairline draw outside the tile's box, up to 3 px beyond it.
/// The caller leaves at least 3 px of free space around each tile (the gap
/// of its grid, and the padding of the container) or the ring is clipped by
/// the neighbour or the container's edge.
pub fn thumbnail(
    key: Key,
    image: ThumbState,
    selected: bool,
    size: (f32, f32),
    cx: &ViewCx<'_>,
) -> View {
    let round = radius::SM;
    let ready = matches!(image, ThumbState::Ready(_));
    let lit = if ready { cx.lit(key) } else { Lit::default() };
    let (hover, press) = state_amounts(cx, key, 0, lit);

    let plate = match image {
        ThumbState::Loading => Ink::mixed(Role::ControlPressed, Role::ControlFill, pulse(cx)),
        // Under a picture the plate never shows; it is the tile's own fill if
        // the picture is released.
        ThumbState::Failed | ThumbState::Ready(_) => Ink::of(Role::ControlFill),
    };
    let mut parts = vec![DrawPart {
        shape: DrawShape::Plate { radius: round },
        ink: plate,
    }];
    // The hairline under the pointer, just outside the tile.
    if ready {
        parts.push(DrawPart {
            shape: DrawShape::Edge {
                rect: grown(size, border::HAIRLINE),
                radius: round + border::HAIRLINE,
                width: border::HAIRLINE,
            },
            ink: Ink::of(Role::HairlineControlHover).alpha(hover * (1.0 - press)),
        });
    }
    let ring = RING_OFFSET + border::FOCUS;
    if selected {
        parts.push(DrawPart {
            shape: DrawShape::Edge {
                rect: grown(size, ring),
                radius: round + ring,
                width: border::FOCUS,
            },
            ink: Ink::of(Role::Accent),
        });
    }

    let mut node = view::draw(key, parts)
        .size(size.0, size.1)
        .radius(round)
        .ring_outside(ring);
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    match image {
        ThumbState::Loading => {}
        ThumbState::Failed => {
            node = node.child(
                view::icon(Key::named("unreadable"), "circle-alert", icon::MD).tint(Role::TextLo),
            );
        }
        ThumbState::Ready(handle) => {
            // The picture replaces the pulse in place: no fade between them.
            node = node
                .child(
                    view::picture(Key::named("picture"), handle.id, handle.size, round)
                        .size(size.0, size.1)
                        .at_once()
                        .absolute(0.0, 0.0),
                )
                .interactive()
                .focusable();
        }
    }
    if selected {
        node = node.child(badge(size));
    }
    node
}

/// The accent disc with a check at the tile's lower right.
fn badge((w, h): (f32, f32)) -> View {
    let round = BADGE_SIZE / 2.0;
    let placing = Placing::fitted(
        CHECK_SIZE,
        (
            (BADGE_SIZE - CHECK_SIZE) / 2.0,
            (BADGE_SIZE - CHECK_SIZE) / 2.0,
        ),
    );
    let mut parts = vec![DrawPart {
        shape: DrawShape::Plate { radius: round },
        ink: Ink::of(Role::Accent),
    }];
    if let Some(path) = glyph::drawn(&glyph::CHECK, glyph::CHECK_DASH, 1.0, placing) {
        parts.push(DrawPart {
            shape: DrawShape::Line {
                path,
                width: CHECK_STROKE * placing.scale,
            },
            ink: Ink::of(Role::AccentInk),
        });
    }
    view::draw(Key::named("badge"), parts)
        .size(BADGE_SIZE, BADGE_SIZE)
        .absolute(w - BADGE_INSET - BADGE_SIZE, h - BADGE_INSET - BADGE_SIZE)
}
