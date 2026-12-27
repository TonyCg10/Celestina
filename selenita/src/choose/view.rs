//! The chooser's view: the question, the monitors laid out as they sit on the
//! desk and the two buttons.

use celestina_app::{
    controls::{button, ButtonKind, ImageHandle, ThumbState},
    page, ViewCx,
};
use celestina_app_pieces::{self as pieces, cancel_key, Actions};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Align, Justify, Key, View};
use selenita_core::niri::Output;

use super::{layout, share_key, tile_key, Chooser, Screen, PREFIX};
use crate::copy;

/// A line of text over its type size, for the room the text takes.
const LINE: f32 = 1.4;
/// The lines the question may wrap to.
const BODY_LINES: f32 = 2.0;

/// The monitor's model, else its maker; `None` when niri gives neither.
fn model_of(output: &Output) -> Option<&str> {
    [&output.model, &output.make]
        .into_iter()
        .map(String::as_str)
        .find(|text| !text.is_empty() && *text != "Unknown")
}

/// The whole window.
pub fn window(chooser: &Chooser, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let (width, height) = cx.size;
    let pad = page::inset(theme);
    let inner = (width - 2.0 * pad).max(0.0);
    let line = |size: f32| (size * LINE).ceil();
    // What the dialog holds besides the monitors.
    let chrome = 2.0 * pad
        + line(theme.type_scale.title)
        + BODY_LINES * line(theme.type_scale.body)
        + 3.0 * theme.spacing.md
        + theme.control.capsule_height;
    let prose = TextStyle {
        size: theme.type_scale.body,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let body = view::col(Key::named("selenita-share-question"))
        .gap(theme.spacing.md)
        .child(
            view::text(Key::named("selenita-share-body"), copy::SHARE_BODY, prose)
                .wrap()
                .min_width(0.0),
        )
        .child(stage(chooser, (inner, (height - chrome).max(0.0)), cx));
    let cancel = button(
        cancel_key(PREFIX),
        pieces::copy::CANCEL,
        ButtonKind::Cancel,
        true,
        cx,
    );
    let share = button(
        share_key(),
        copy::SHARE,
        ButtonKind::Main,
        chooser.chosen().is_some(),
        cx,
    );
    let actions = Actions {
        apart: None,
        end: vec![cancel, share],
    };
    view::col(Key::named("selenita-share-root"))
        .size(width, height)
        .padding(pad)
        .child(pieces::dialog(PREFIX, copy::SHARE_TITLE, body, actions, cx))
}

/// The monitors, centred in `room`.
fn stage(chooser: &Chooser, room: (f32, f32), cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let outputs = chooser.outputs();
    let line = (theme.type_scale.row_secondary * LINE).ceil();
    let pad = theme.spacing.sm;
    let inside = theme.spacing.xs;
    // What a tile adds under and over its picture: the two names.
    let extra = 2.0 * pad + 2.0 * inside + 2.0 * line;
    let rows = layout::rows(&outputs);
    let below = (rows.iter().max().copied().unwrap_or(0) + 1) as f32;
    let area = (
        (room.0 - 2.0 * pad).max(0.0),
        (room.1 - below * extra).max(0.0),
    );
    let rects = layout::placed(&outputs, area, 2.0 * pad + inside);
    let top = rects.iter().map(|r| r.y).fold(f32::INFINITY, f32::min);
    let tops: Vec<f32> = rects
        .iter()
        .zip(&rows)
        .map(|(rect, row)| rect.y - top + *row as f32 * extra)
        .collect();
    let tall = rects
        .iter()
        .zip(&tops)
        .map(|(rect, y)| y + rect.h + extra)
        .fold(0.0, f32::max);
    let tiles = chooser
        .screens()
        .iter()
        .zip(&rects)
        .zip(&tops)
        .enumerate()
        .map(|(at, ((screen, rect), y))| {
            let tile = tile(at, screen, (rect.w, rect.h), line, cx)
                .size(rect.w + 2.0 * pad, rect.h + extra)
                .absolute(rect.x, *y);
            // The mark goes on after the place, so it keeps to the tile.
            if chooser.chosen() == Some(at) {
                pieces::tile_selected(tile, theme)
            } else {
                tile
            }
        });
    let canvas = view::col(Key::named("selenita-share-desk")).size(room.0, tall);
    let mut stage = view::col(Key::named("selenita-share-stage"))
        .size(room.0, room.1)
        .justify(Justify::Center)
        .child(canvas.children(tiles));
    stage.style.flex_shrink = 0.0;
    stage
}

/// One monitor: its picture over its model and its connector.
fn tile(at: usize, screen: &Screen, picture: (f32, f32), line: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let name = &screen.output.name;
    let model = model_of(&screen.output);
    let words = TextStyle {
        size: theme.type_scale.row_secondary,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let text = |part: &'static str, text: &str| {
        view::text(Key::indexed(part, at as u64), text, words)
            .elide()
            .height(line)
            .max_width(picture.0)
    };
    let label = model.map_or_else(|| name.clone(), |model| format!("{model}, {name}"));
    view::col(tile_key(at))
        .padding(theme.spacing.sm)
        .gap(theme.spacing.xs)
        .align(Align::Center)
        .radius(theme.metrics.radius.md)
        .interactive()
        .focusable()
        .label(label)
        .child(thumbnail(at, screen.thumb, picture, cx))
        .children(model.map(|model| text("selenita-share-model", model)))
        .child(text("selenita-share-connector", name))
}

/// The monitor's picture, or its glyph while there is none.
fn thumbnail(at: usize, thumb: ThumbState, size: (f32, f32), cx: &ViewCx<'_>) -> View {
    let key = Key::indexed("selenita-share-thumb", at as u64);
    let radius = cx.theme.metrics.radius.sm;
    if let ThumbState::Ready(ImageHandle { id, size: pixels }) = thumb {
        return view::picture(key, id, pixels, radius).size(size.0, size.1);
    }
    view::col(key)
        .size(size.0, size.1)
        .radius(radius)
        .fill(Role::ControlFill)
        .align(Align::Center)
        .justify(Justify::Center)
        .child(
            view::icon(
                Key::indexed("selenita-share-glyph", at as u64),
                "monitor",
                icon::MD,
            )
            .tint(Role::TextLo),
        )
}
