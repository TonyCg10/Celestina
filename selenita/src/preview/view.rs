//! The corner preview's view: the picture or the film glyph in a frame, the
//! length pill of a recording, the × under the pointer, the five seconds'
//! line and the error line (the approved preview's board 5).
//!
//! The layer's glass (level 3, the hairline, the large radius) is the
//! host's: [`LayerSpec::blur`](celestina_app::LayerSpec). The view only
//! fades its content in and out.

use celestina_app::{
    controls::{icon_button, Label, ThumbState},
    Glide, View, ViewCx,
};
use celestina_paint::{Rect, Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{icon, motion, radius, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, SWAP_BLUR};
use selenita_core::poster::clock_text;
use selenita_core::EntryKind;
use taffy::{AlignItems, FlexDirection, JustifyContent};

use super::{card_key, close_key, Preview, WIDTH};
use crate::copy;

/// The frame's inset from the layer's edge: `spacing.sm`, so the frame's
/// `radius.md` is concentric with the layer's `radius.lg`.
const INSET: f32 = spacing::SM; // style: allow fixed layer geometry
/// The thickness of the five seconds' line. Token candidate: the approved
/// preview's 2 px.
const LINE_HEIGHT: f32 = 2.0;
/// The slot of the × button's fade in [`ViewCx::glide`].
const CLOSE_SLOT: u8 = 0;
/// The seconds the line counts, for its steps under reduced motion.
const SECONDS: f32 = 5.0;

const FILM_ICON: &str = "film";
const CLOSE_ICON: &str = "x";
const ERROR_ICON: &str = "circle-alert";

/// The frame's size inside a layer `height` high.
pub fn frame_size(height: u32) -> (f32, f32) {
    (WIDTH - 2.0 * INSET, height as f32 - 2.0 * INSET)
}

/// The view of the preview's layer, `None` when nothing is shown.
pub fn layer(preview: &Preview, cx: &ViewCx<'_>) -> Option<View> {
    let height = preview.height()?;
    let (width_in, height_in) = frame_size(height);
    // The card fades and sharpens in where it is by the tree's swap; on its
    // way out it fades and blurs with the exit's own clock, as a notice.
    let mut frame = frame(preview, cx, (width_in, height_in))
        .size(width_in, height_in)
        .absolute(INSET, INSET)
        .fades_in();
    // Whole until it leaves, even before the first tick times its entry.
    if preview.leaving() {
        let shown = preview.progress();
        frame = frame.opacity_now(shown).blur_now(SWAP_BLUR * (1.0 - shown));
    }
    Some(
        view::col(Key::named("selenita-preview-root"))
            .size(WIDTH, height as f32)
            .child(frame),
    )
}

/// The card: what a click edits and a drag carries.
fn frame(preview: &Preview, cx: &ViewCx<'_>, (w, h): (f32, f32)) -> View {
    let mut card = view::col(card_key())
        .fill(Role::ControlFill)
        .radius(cx.theme.radius_md)
        .clip()
        .interactive()
        .label(copy::PREVIEW);
    card.style.align_items = AlignItems::CENTER;
    card.style.justify_content = JustifyContent::CENTER;
    match preview.picture() {
        ThumbState::Ready(handle) => {
            card = card.child(
                view::picture(
                    Key::named("selenita-preview-picture"),
                    handle.id,
                    handle.size,
                    0.0,
                )
                .size(w, h)
                .at_once()
                .absolute(0.0, 0.0),
            );
        }
        ThumbState::Failed => {
            card = card.child(
                view::icon(Key::named("selenita-preview-glyph"), FILM_ICON, icon::LG)
                    .tint(Role::TextLo),
            );
        }
        ThumbState::Loading => {}
    }
    card = card.child(overlay(preview, cx.theme, (w, h)));
    if let Some(left) = preview.hold_left() {
        card = card.child(countdown(left, w, cx.reduced_motion));
    }
    card.child(close_button(preview, cx, w))
}

/// The line of the five seconds: drawn at its exact, fractional width, so it
/// shortens smoothly rather than a pixel at a time. Under reduced motion it
/// drops a fifth each second instead.
fn countdown(left: f32, width: f32, reduced: bool) -> View {
    let left = if reduced {
        (left * SECONDS).ceil() / SECONDS
    } else {
        left
    };
    view::draw(
        Key::named("selenita-preview-line"),
        vec![DrawPart {
            shape: DrawShape::Fill {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: (width * left).max(0.0),
                    h: LINE_HEIGHT,
                },
                radius: 0.0,
            },
            ink: Ink::of(Role::TextHi),
        }],
    )
    .size(width, LINE_HEIGHT)
    .absolute(0.0, 0.0)
    .at_once()
}

/// The pill of a recording and the error line, at the frame's foot.
fn overlay(preview: &Preview, theme: &Theme, (w, h): (f32, f32)) -> View {
    let gaps = &theme.spacing;
    let mut foot = view::col(Key::named("selenita-preview-foot"))
        .size(w, h)
        .padding(gaps.sm)
        .gap(gaps.xs)
        .absolute(0.0, 0.0);
    foot.style.flex_direction = FlexDirection::Column;
    foot.style.justify_content = JustifyContent::FLEX_END;
    foot.style.align_items = AlignItems::FLEX_START;
    if let Some(published) = preview.published() {
        if published.kind == EntryKind::Recording {
            foot = foot.child(length_pill(published.length.map(clock_text), theme));
        }
    }
    if let Some(message) = preview.error() {
        foot = foot.child(error_line(message, w - 2.0 * gaps.sm, theme));
    }
    foot
}

/// The film glyph and the length over a picture.
fn length_pill(length: Option<String>, theme: &Theme) -> View {
    let mut pill = view::row(Key::named("selenita-preview-pill"))
        .fill(Role::MediaScrim)
        .radius(radius::PILL)
        .padding_xy(theme.spacing.sm, theme.spacing.xs)
        .gap(theme.spacing.xs)
        .child(
            view::icon(Key::named("selenita-preview-film"), FILM_ICON, icon::SM).tint(Role::TextHi),
        );
    pill.style.align_items = AlignItems::CENTER;
    if let Some(length) = length {
        pill = pill.child(view::text(
            Key::named("selenita-preview-length"),
            &length,
            caption(theme, Role::TextHi, true),
        ));
    }
    pill
}

/// Why Fluorita did not open, over the picture's foot.
fn error_line(message: &str, width: f32, theme: &Theme) -> View {
    let mut line = view::row(Key::named("selenita-preview-error"))
        .fill(Role::MediaScrim)
        .radius(theme.metrics.radius.sm)
        .padding_xy(theme.spacing.sm, theme.spacing.xs)
        .gap(theme.spacing.sm)
        .child(
            view::icon(
                Key::named("selenita-preview-error-icon"),
                ERROR_ICON,
                icon::SM,
            )
            .tint(Role::Danger),
        )
        .child(
            view::text(
                Key::named("selenita-preview-error-text"),
                message,
                caption(theme, Role::Danger, false),
            )
            .wrap_lines(2)
            .max_width(width - 3.0 * theme.spacing.sm - icon::SM),
        );
    line.style.align_items = AlignItems::CENTER;
    line
}

/// The × at the frame's top right: it shows while the pointer is on the
/// preview and fades with `motion.fast`.
fn close_button(preview: &Preview, cx: &ViewCx<'_>, frame_w: f32) -> View {
    let target = if preview.is_held() { 1.0 } else { 0.0 };
    let shown = cx.glide(
        Key::named("selenita-preview-close-fade"),
        CLOSE_SLOT,
        target,
        Glide::linear(std::time::Duration::from_millis(u64::from(motion::FAST_MS))),
    );
    icon_button(
        close_key(),
        CLOSE_ICON,
        Label::new(copy::CLOSE_PREVIEW),
        true,
        cx,
    )
    .absolute(
        frame_w - cx.theme.spacing.sm - celestina_tokens::generated::control::ICON_BUTTON_SIZE,
        cx.theme.spacing.sm,
    )
    .opacity(shown)
}

fn caption(theme: &Theme, role: Role, tabular: bool) -> TextStyle {
    TextStyle {
        size: theme.type_scale.caption,
        weight: Weight::Regular,
        tabular,
        role,
    }
}
