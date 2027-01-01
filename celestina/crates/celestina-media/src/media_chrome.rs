//! The chrome over media: liquid glass capsules with icon buttons, the side arrows
//! and the filmstrip, and where they sit on the stage.
#![forbid(unsafe_code)]

use celestina_app::controls::ThumbState;
use celestina_app_kit::media::Size;
use celestina_paint::{Role, Theme};
use celestina_tokens::generated::{border, icon, radius};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, LabelText, View};
use taffy::{AlignItems, JustifyContent};

use crate::media_cell::part;

/// The height of a capsule and the side of an arrow. Token candidates.
pub const CAPSULE_HEIGHT: f32 = 40.0;
/// A button inside a capsule: a disc a little under the capsule's height.
const BUTTON: f32 = 32.0;
/// Space between the chrome and the stage's edge.
pub const INSET: f32 = 16.0;
/// A filmstrip frame and its corner radius. Token candidates.
pub const FRAME: (f32, f32) = (72.0, 48.0);
const FRAME_RADIUS: f32 = 6.0;
const STRIP_PADDING: f32 = 6.0;
const STRIP_GAP: f32 = 6.0;
/// How many frames a strip fits on a stage `width` px wide, [`INSET`] from
/// both sides; one at least.
pub fn frames_in(width: f32) -> usize {
    let room = width - 2.0 * INSET - 2.0 * STRIP_PADDING + STRIP_GAP;
    (room / (FRAME.0 + STRIP_GAP)).max(1.0) as usize
}

/// The current frame's ring, drawn inside its edge.
const RING: f32 = 2.0;
/// The strip's height: a frame and its padding.
pub const FILMSTRIP_HEIGHT: f32 = FRAME.1 + 2.0 * STRIP_PADDING;

/// A capsule's end padding and the gap between its controls.
const CAPSULE_GAP: f32 = 4.0;

/// Which side an arrow is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
}

/// A capsule of liquid glass, 40 high, holding `children` in a row.
pub fn media_capsule(key: Key, children: Vec<View>) -> View {
    let mut capsule = view::row(key)
        .liquid()
        .radius(radius::PILL)
        .height(CAPSULE_HEIGHT)
        .padding_xy(CAPSULE_GAP, 0.0)
        .gap(CAPSULE_GAP)
        .children(children);
    capsule.style.align_items = AlignItems::CENTER;
    capsule
}

/// An icon button for a capsule, in `mediaScrimInk`; `on` shows it switched
/// on (`badgeAccentFill` under an `accentLink` glyph, on a `mediaScrim`
/// plate). `label` names it.
pub fn media_button(key: Key, name: &'static str, label: impl Into<LabelText>, on: bool) -> View {
    let mut node = view::row(key);
    let tint = if on {
        // Over `mediaScrim`, so the accent reads on glass over a light picture.
        let plate = |role| DrawPart {
            shape: DrawShape::Plate {
                radius: BUTTON / 2.0,
            },
            ink: Ink::of(role),
        };
        node = node.child(
            view::draw(
                part(key, "on"),
                vec![plate(Role::MediaScrim), plate(Role::BadgeAccentFill)],
            )
            .size(BUTTON, BUTTON)
            .absolute(0.0, 0.0),
        );
        Role::AccentLink
    } else {
        Role::MediaScrimInk
    };
    let mut button = node
        .size(BUTTON, BUTTON)
        .radius(BUTTON / 2.0)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
        .label(label)
        .child(view::icon(part(key, "icon"), name, icon::MD).tint(tint));
    button.style.align_items = AlignItems::CENTER;
    button.style.justify_content = JustifyContent::CENTER;
    button
}

/// A 40 px disc of liquid glass with a chevron: the previous or next item. Place it
/// with [`arrow_at`]; its label is the app's (`"Anterior"`, `"Siguiente"`).
pub fn media_arrow(key: Key, dir: Dir, label: impl Into<LabelText>) -> View {
    let name = match dir {
        Dir::Left => "chevron-left",
        Dir::Right => "chevron-right",
    };
    let mut arrow = view::row(key)
        .size(CAPSULE_HEIGHT, CAPSULE_HEIGHT)
        .liquid()
        .radius(CAPSULE_HEIGHT / 2.0)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
        .label(label)
        .child(view::icon(part(key, "icon"), name, icon::MD).tint(Role::MediaScrimInk));
    arrow.style.align_items = AlignItems::CENTER;
    arrow.style.justify_content = JustifyContent::CENTER;
    arrow
}

/// An arrow's top left corner on a stage of `view` px: [`INSET`] from its
/// side, centred in height.
pub fn arrow_at(view: Size, dir: Dir) -> (f32, f32) {
    let x = match dir {
        Dir::Left => INSET,
        Dir::Right => view.0 - INSET - CAPSULE_HEIGHT,
    };
    (x, (view.1 - CAPSULE_HEIGHT) / 2.0)
}

/// The top row of the chrome: `left` at the stage's left, `right` at its
/// right, both [`INSET`] from the edges and the top.
pub fn chrome_top(key: Key, width: f32, left: Option<View>, right: Option<View>) -> View {
    let mut row = view::row(key)
        .width(width)
        .padding_xy(INSET, 0.0)
        .absolute(0.0, INSET);
    row.style.justify_content = JustifyContent::SPACE_BETWEEN;
    row.style.align_items = AlignItems::START;
    // An absent side keeps its place with an empty box, so the other stays
    // at its edge.
    let side =
        |slot: &'static str, v: Option<View>| v.unwrap_or_else(|| view::row(part(key, slot)));
    row.child(side("left", left)).child(side("right", right))
}

/// `child`, `height` px tall, centred at the foot of a stage of `view` px,
/// [`INSET`] above its bottom edge.
pub fn chrome_bottom(key: Key, view: Size, height: f32, child: View) -> View {
    let mut row = view::row(key)
        .width(view.0)
        .absolute(0.0, view.1 - INSET - height);
    row.style.justify_content = JustifyContent::CENTER;
    row.child(child)
}

/// The filmstrip: a capsule at the stage's foot with the folder's frames
/// around the current one. Each frame is keyed by the app (a click opens
/// it); the current one wears the shared selection, the accent wash and a
/// 2 px outline inside its edge, keyed [`current_ring`].
pub fn filmstrip(theme: &Theme, key: Key, frames: &[(Key, ThumbState)], current: usize) -> View {
    let mut strip = view::row(key)
        .liquid()
        .radius(theme.radius_md)
        .padding(STRIP_PADDING)
        .gap(STRIP_GAP);
    strip.style.align_items = AlignItems::CENTER;
    for (i, (frame_key, thumb)) in frames.iter().enumerate() {
        strip = strip.child(frame(*frame_key, *thumb, i == current));
    }
    strip
}

/// The key of the ring on the filmstrip frame keyed `frame`.
pub fn current_ring(frame: Key) -> Key {
    part(frame, "ring")
}

fn frame(key: Key, thumb: ThumbState, current: bool) -> View {
    let mut node = view::col(key)
        .size(FRAME.0, FRAME.1)
        .fill(Role::ControlFill)
        .radius(FRAME_RADIUS)
        .clip()
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable();
    if let ThumbState::Ready(handle) = thumb {
        node = node.child(
            view::picture(part(key, "picture"), handle.id, handle.size, FRAME_RADIUS)
                .size(FRAME.0, FRAME.1)
                .at_once()
                .absolute(0.0, 0.0),
        );
    }
    if current {
        node = node.child(
            view::draw(
                current_ring(key),
                vec![
                    DrawPart {
                        shape: DrawShape::Plate {
                            radius: FRAME_RADIUS,
                        },
                        ink: Ink::of(Role::SelectedWash),
                    },
                    DrawPart {
                        shape: DrawShape::Rim {
                            radius: FRAME_RADIUS,
                            width: RING,
                        },
                        ink: Ink::of(Role::SelectedBar),
                    },
                ],
            )
            .size(FRAME.0, FRAME.1)
            .absolute(0.0, 0.0),
        );
    }
    node
}
