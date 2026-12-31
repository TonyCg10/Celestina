//! The view pieces console mode and the window's pages both draw: a text, the
//! centring helpers and a program's cover or its placeholder.

use std::time::Duration;

use crate::copy;
use celestina_app::{controls::ImageHandle, Glide, ViewCx};
use celestina_paint::{Role, ShapePath, TextStyle, Weight};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View, FOCUS_WIDTH};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

use crate::covers::{at_most_twice_native, icon_draw_side, icon_side, Art};

/// A text of `size` in `weight` and `role`.
pub fn text(key: Key, words: &str, size: f32, weight: Weight, role: Role) -> View {
    view::text(
        key,
        words,
        TextStyle {
            size,
            weight,
            tabular: false,
            role,
        },
    )
}

/// A turn of the starting ring.
const RING_TURN: Duration = Duration::from_millis(900);
/// A pass of the starting bar's segment.
const BAR_PASS: Duration = Duration::from_millis(1400);
/// The segment's share of the bar.
const BAR_SEGMENT: f32 = 0.35;
/// The segments the ring's arc is drawn from.
const RING_STEPS: u8 = 24;

/// The mark of a game being opened: three quarters of a ring `size` across,
/// turning. It stands still under reduced motion.
pub fn busy_ring(key: Key, cx: &ViewCx<'_>, size: f32, width: f32, ink: Role) -> View {
    let turn = cx.phase(RING_TURN) * std::f32::consts::TAU;
    let (centre, radius) = (size / 2.0, (size - width) / 2.0);
    let mut path = ShapePath::new();
    for step in 0..=RING_STEPS {
        let angle = turn + f32::from(step) / f32::from(RING_STEPS) * 0.75 * std::f32::consts::TAU;
        let (x, y) = (centre + radius * angle.cos(), centre + radius * angle.sin());
        if step == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    let arc = DrawPart {
        shape: DrawShape::Line { path, width },
        ink: Ink::of(ink),
    };
    view::draw(key, vec![arc]).size(size, size)
}

/// The bar of a game being opened: a segment crossing it, eased. Under
/// reduced motion the segment waits outside and the bar is a plain track.
pub fn busy_bar(key: Key, cx: &ViewCx<'_>, width: f32, height: f32) -> View {
    let at = cx.phase(BAR_PASS);
    let eased = at * at * (3.0 - 2.0 * at);
    let segment = width * BAR_SEGMENT;
    // From just past the left end to past the right one.
    let x = segment * (-1.1 + 4.3 * eased);
    view::col(key)
        .size(width, height)
        .radius(height / 2.0)
        .fill(Role::ControlFill)
        .clip()
        .child(
            view::col(Key::named("busy-segment"))
                .size(segment, height)
                .radius(height / 2.0)
                .fill(Role::Accent)
                .absolute(x, 0.0),
        )
}

/// Centres what `node` holds on both axes.
pub fn centred(mut node: View) -> View {
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    node
}

/// `node`'s children aligned to the cross-axis centre.
pub fn middle(mut node: View) -> View {
    node.style.align_items = AlignItems::CENTER;
    node
}

/// `art` blurred by `sigma`, reaching `bleed` past every edge of the box
/// that holds it so the blur has no rim. The holder must be positioned
/// (`Position::Relative`, the default of a box) since the insets are
/// measured from it; a clipping holder cuts the overflow.
pub fn backdrop(key: Key, bleed: f32, sigma: f32, art: View) -> View {
    let mut node = view::col(key)
        .absolute(-bleed, -bleed)
        .blur_now(sigma)
        .child(art.grow());
    node.style.inset.right = LengthPercentageAuto::length(-bleed);
    node.style.inset.bottom = LengthPercentageAuto::length(-bleed);
    node
}

/// A program's own icon in a `side` square, never stretched past twice its
/// size; the gamepad glyph on a plate when it has none.
pub fn program_icon(
    key: Key,
    side: f32,
    corner: f32,
    scale: f32,
    picture: Option<ImageHandle>,
) -> View {
    let node = centred(view::col(key).size(side, side).radius(corner));
    match picture {
        Some(handle) => {
            let drawn = at_most_twice_native(side, handle.size, scale);
            node.child(
                view::picture(
                    Key::named("program-icon-picture"),
                    handle.id,
                    handle.size,
                    0.0,
                )
                .size(drawn, drawn)
                .at_once(),
            )
        }
        None => node.fill(Role::Card).glass_plate().child(
            view::icon(Key::named("program-icon-glyph"), "gamepad-2", side / 2.0)
                .tint(Role::TextFaint),
        ),
    }
}

/// The opacity of a hidden program's picture. Token candidate.
pub const HIDDEN_OPACITY: f32 = 0.45;

/// `node`, a [`cover`] or [`program_icon`], with its picture dimmed when the
/// program is hidden: its plate and any words stay readable.
pub fn dimmed(mut node: View, hidden: bool) -> View {
    if hidden {
        node.children = std::mem::take(&mut node.children)
            .into_iter()
            .map(|child| child.opacity_now(HIDDEN_OPACITY))
            .collect();
    }
    node
}

/// A cover of `width` × `height` with corners of `corner`: `picture` when the
/// loader has one, else the placeholder plate with only the glyph (the name
/// is under the tile, not on the plate).
pub fn cover(key: Key, size: (f32, f32), corner: f32, scale: f32, picture: Option<Art>) -> View {
    let (width, height) = size;
    let mut node = view::col(key)
        .size(width, height)
        .radius(corner)
        .fill(Role::Card)
        .clip();
    node.style.justify_content = JustifyContent::CENTER;
    node.style.align_items = AlignItems::CENTER;
    node = match picture {
        Some(Art::Cover(handle)) => {
            return node.child(
                view::picture(Key::named("cover-picture"), handle.id, handle.size, corner)
                    .size(width, height)
                    .at_once()
                    .absolute(0.0, 0.0),
            )
        }
        Some(Art::Fresh(handle)) => {
            return node.child(
                view::picture(Key::named("cover-picture"), handle.id, handle.size, corner)
                    .size(width, height)
                    .fades_in()
                    .absolute(0.0, 0.0),
            )
        }
        Some(Art::Icon(handle)) => {
            let side = icon_draw_side(size, handle.size, scale);
            node.child(
                view::picture(Key::named("cover-exe-icon"), handle.id, handle.size, 0.0)
                    .size(side, side)
                    .at_once(),
            )
        }
        None => node.glass_plate().child(
            view::icon(Key::named("cover-icon"), "gamepad-2", icon_side(size))
                .tint(Role::TextFaint),
        ),
    };
    node
}

/// "Cerrar el juego" as a round button, where a running game's "Jugar" stood:
/// the colours and the step of the shared destructive button.
pub fn close_button(key: Key, side: f32, glyph: f32, cx: &ViewCx<'_>) -> View {
    let lit = cx.lit(key);
    let fast = Glide::linear(cx.theme.motion.fast_time());
    let hover = cx.glide(key, 0, f32::from(u8::from(lit.hovered)), fast);
    let press = cx.glide(key, 1, f32::from(u8::from(lit.pressed)), fast);
    let plate = DrawPart {
        shape: DrawShape::Plate { radius: side / 2.0 },
        ink: if press > 0.0 {
            Ink::mixed(Role::DangerHover, Role::DangerPressed, press)
        } else {
            Ink::mixed(Role::Danger, Role::DangerHover, hover)
        },
    };
    centred(view::draw(key, vec![plate]))
        .size(side, side)
        .radius(side / 2.0)
        .ring_outside(FOCUS_WIDTH)
        .label(copy::CENTRE_CLOSE_GAME)
        .interactive()
        .focusable()
        .child(view::icon(Key::named("icon"), "power", glyph).tint(Role::DangerInk))
}
