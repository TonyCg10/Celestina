//! The text field, the password field and the drop-down's trigger, and the
//! ghost plate the select and the segmented control share.
//!
//! The text field is the toolkit's [`Field`](celestina_ui::Field) node inside
//! a flat box (the preview's `.fd`): the box draws the fill and the
//! hairline, the field draws its text and caret, and a line grows along the
//! box's lower edge while the field has the focus or shows an error. The
//! password field is the same box around the app's [`secret_field`] node,
//! which holds the focus and the keys and shows dots. The select is a
//! ghost capsule whose plate takes its states from the control's own
//! [`state_amounts`] glide.
#![forbid(unsafe_code)]

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::{border, control, icon, opacity};
use celestina_ui::{
    view, DrawPart, DrawShape, FieldId, Ink, Key, Motion, SecretFieldState, View, ViewKind,
};
use taffy::{AlignItems, Dimension, LengthPercentageAuto, Position};

use super::{state_amounts, StateRoles, SLOT_OWN};
use crate::{Glide, Lit, SecretInput, ViewCx};

#[cfg(test)]
mod tests;

/// The key of the part `name` of the control keyed `key`: the nodes a
/// control is made of are keyed from the key its app gave it.
pub(crate) fn part(key: Key, name: &str) -> Key {
    Key::named(&format!("{key:?}/{name}"))
}

/// The key of the line that shows a field's error.
fn error_key(key: Key) -> Key {
    part(key, "error")
}

/// A line of text in `role`.
pub(crate) fn text_style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// `view` laid over the whole of its parent, out of the flow.
fn cover(mut view: View) -> View {
    let edge = LengthPercentageAuto::length(0.0);
    view.style.position = Position::Absolute;
    view.style.inset = taffy::Rect {
        left: edge,
        right: edge,
        top: edge,
        bottom: edge,
    };
    view
}

/// `view` as the box its absolutely placed children are placed in.
fn holding(mut view: View) -> View {
    view.style.position = Position::Relative;
    view
}

/// `view` with its children centred across its row.
pub(crate) fn centred(mut view: View) -> View {
    view.style.align_items = AlignItems::CENTER;
    view
}

/// The ink of a plate that is nothing at rest: `SurfaceHover` that fades in
/// under the pointer and goes on to `pressed` while held, as the
/// preview's ghost plates do.
pub(crate) fn ghost_ink(cx: &ViewCx<'_>, key: Key, lit: Lit, pressed: Role) -> Ink {
    let (hover, press) = state_amounts(cx, key, 0, lit);
    StateRoles {
        rest: Role::SurfaceHover,
        hover: Role::SurfaceHover,
        pressed,
    }
    .ink((hover, press))
    .alpha(hover.max(press))
}

/// The plate of a control as wide as its content: the whole node in `ink`.
pub(crate) fn plate(radius: f32, ink: Ink) -> Vec<DrawPart> {
    vec![DrawPart {
        shape: DrawShape::Plate { radius },
        ink,
    }]
}

/// A flat box around a text field.
///
/// `key` is the field's own node, so `ViewCx::lit(key)` is its focus and the
/// app moves the focus with `AppCx::focus(key)`; the text lives in the
/// tree under `field`. Its height is the field token's, with or without an
/// `error`, which shows as a line of text below the box and keeps the
/// focus line under it in the danger tone. Typing reaches the app as
/// `UiEvent::FieldChanged(field)`; Enter as `UiEvent::Activate(key)`.
///
/// Disabled (`enabled` false) the box takes no pointer, no focus and no
/// keys, so the pointer over it stays an arrow, and it shows at the
/// disabled content opacity with no focus line, as the preview's board of
/// states draws it.
pub fn text_field(
    key: Key,
    field: FieldId,
    placeholder: &str,
    error: Option<&str>,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    let style = text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi);
    let mut input = view::field(key, field, placeholder, style).grow();
    input.style.min_size.width = LengthPercentageAuto::length(0.0);
    if !enabled {
        input.interactive = false;
        input.focusable = false;
    }
    let focused = enabled && cx.lit(key).focused;
    let frame = framed(key, vec![input], focused, error, cx);
    if enabled {
        frame
    } else {
        dimmed(frame, key)
    }
}

/// `frame` with its plate at the disabled content opacity: the error line
/// under it, if any, keeps its own.
fn dimmed(mut frame: View, key: Key) -> View {
    let plate = part(key, "plate");
    for child in &mut frame.children {
        if child.key == plate {
            child.opacity = opacity::DISABLED_CONTENT;
        }
    }
    frame
}

/// The same box around a password field: its dots, never its text.
///
/// The field's node is [`secret_field`]'s, dressed: it covers the box and
/// keeps `input.key()`, so a click, Tab and the app's [`crate::App::secret`]
/// find it as they do the bare node. What it shows is
/// `input.state().dots()` bullets in the field's text style, or the
/// placeholder while nothing is typed. The box's line is the focus's
/// mark: the node's own ring would lie outside the box and is cut by it.
pub fn secret_text_field(
    input: &SecretInput,
    placeholder: &str,
    error: Option<&str>,
    cx: &ViewCx<'_>,
) -> View {
    secret_text_field_of(input.key(), input.state(), placeholder, error, cx)
}

/// [`secret_text_field`] over what it reads of the input: the node's `key`
/// and the `state` (how many dots). The node is [`crate::secret_field`]'s: a
/// focusable, interactive row keyed `key`. A tree owner that holds its
/// secret elsewhere builds it from the key and the state alone.
pub fn secret_text_field_of(
    key: Key,
    state: SecretFieldState,
    placeholder: &str,
    error: Option<&str>,
    cx: &ViewCx<'_>,
) -> View {
    let dots = state.dots();
    let shown = if dots == 0 {
        view::text(
            part(key, "text"),
            placeholder,
            text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextFaint),
        )
    } else {
        view::text(
            part(key, "text"),
            &"\u{2022}".repeat(dots),
            text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
        )
    };
    let mut node = view::row(key).interactive().focusable();
    node.kind = ViewKind::Draw {
        parts: Vec::new(),
        radius: control::FIELD_RADIUS,
    };
    let node = centred(cover(node))
        .padding_xy(control::TEXT_FIELD_PADDING_HORIZONTAL, 0.0)
        .ring_outside(border::FOCUS)
        .child(shown);
    framed(key, vec![node], cx.lit(key).focused, error, cx)
}

/// The box of a field: `content` over the fill and the hairline, the
/// focus line along its lower edge and the error below it.
fn framed(
    key: Key,
    content: Vec<View>,
    focused: bool,
    error: Option<&str>,
    cx: &ViewCx<'_>,
) -> View {
    let travel = Glide::standard(Motion::Normal.duration(&cx.theme.motion));
    let marked = focused || error.is_some();
    let share = cx.glide(key, SLOT_OWN, if marked { 1.0 } else { 0.0 }, travel);
    let tone = if error.is_some() {
        Role::Danger
    } else {
        Role::Accent
    };
    let mut line = view::row(part(key, "line"))
        .fill(tone)
        .height(control::FIELD_FOCUS_LINE)
        .still();
    line.style.size.width = Dimension::percent(share);
    line.style.position = Position::Absolute;
    line.style.inset.left = LengthPercentageAuto::length(0.0);
    line.style.inset.bottom = LengthPercentageAuto::length(0.0);

    let mut plate = holding(view::row(part(key, "plate")))
        .fill(Role::InputFill)
        .stroke(Role::HairlineControlStrong)
        .radius(control::FIELD_RADIUS)
        .clip()
        .height(control::FIELD_HEIGHT)
        .padding_xy(control::TEXT_FIELD_PADDING_HORIZONTAL, 0.0);
    plate.style.min_size.width = LengthPercentageAuto::length(0.0);
    let plate = plate.children(content).child(line);

    let mut frame = view::col(part(key, "frame"))
        .gap(cx.theme.spacing.xs)
        .child(plate);
    if let Some(error) = error {
        let style = text_style(
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::Danger,
        );
        frame = frame.child(view::text(error_key(key), error, style));
    }
    frame
}

/// The trigger of a drop-down: the current value and a chevron on a ghost
/// capsule. It only reports the click (`UiEvent::Click(key)`, or
/// `Activate(key)` from the keyboard); the app opens the menu. Disabled it
/// takes no pointer and no focus, and shows the control fill at the style's
/// disabled opacity.
pub fn select(key: Key, value: &str, enabled: bool, cx: &ViewCx<'_>) -> View {
    let lit = if enabled { cx.lit(key) } else { Lit::default() };
    let radius = control::CAPSULE_BUTTON_HEIGHT / 2.0;
    let (ink, ink_role) = if enabled {
        (ghost_ink(cx, key, lit, Role::ControlPressed), Role::TextHi)
    } else {
        (Ink::of(Role::ControlFill), Role::TextLo)
    };
    let label = view::text(
        part(key, "label"),
        value,
        text_style(cx.theme.type_scale.row_secondary, Weight::Regular, ink_role),
    );
    let chevron = view::icon(part(key, "chevron"), "chevron-down", icon::SM).tint(ink_role);
    let node = centred(view::draw(key, plate(radius, ink)))
        .radius(radius)
        .height(control::CAPSULE_BUTTON_HEIGHT)
        .padding_xy(control::BUTTON_PADDING_HORIZONTAL, 0.0)
        .ring_outside(border::FOCUS)
        .child(label)
        .child(chevron);
    if enabled {
        node.interactive().focusable()
    } else {
        node.opacity(opacity::DISABLED)
    }
}
