//! The sizes and small view pieces every page of Turmalina shares: text
//! styles, the device glyph, the dimmed look and the plate's rows.

use celestina_app::ViewCx;
use celestina_paint::{Color, Rect, Role, TextStyle, Weight};
use celestina_tokens::generated::{border, control, icon, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};
use turmalina_core::{Connection, Device, Kind, Rgb};

/// Token candidates: no token names these sizes.
pub const TILE: f32 = 72.0;
pub const TILE_RADIUS: f32 = 18.0;
pub const TILE_GLYPH: f32 = 40.0;
pub const KEY_CAP: f32 = 34.0;
pub const KEY_CAP_RADIUS: f32 = 9.0;
pub const SWATCH: f32 = 28.0;
/// The width of the chosen swatch's ring.
const SWATCH_RING: f32 = 2.0;
pub const NESTED_INSET: f32 = 42.0;
pub const VALUE_COLUMN: f32 = 64.0;
pub const SLIDER_WIDTH: f32 = 240.0;
/// The least a slider row lets its track shrink to.
pub const SLIDER_LEAST: f32 = 96.0;
/// The head's battery bar.
pub const BATTERY_BAR_WIDTH: f32 = 96.0;
pub const BATTERY_BAR_HEIGHT: f32 = 6.0;

pub use turmalina_core::device::LOW_BATTERY;

/// A text of `size`, `weight` and `role`.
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

/// `node` with its children centred across its axis.
pub fn middle(mut node: View) -> View {
    node.style.align_items = AlignItems::CENTER;
    node
}

/// `node` with its children centred on both axes.
pub fn centred(mut node: View) -> View {
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    node
}

/// `node` pushed to the end of its row.
pub fn at_end(mut node: View) -> View {
    node.style.margin.left = LengthPercentageAuto::auto();
    node
}

/// `node` shown as unavailable: the disabled opacity.
pub fn dimmed(node: View) -> View {
    node.opacity(opacity::DISABLED)
}

/// The icon that stands for `device`: its kind's, or its bus for the rest.
pub fn glyph(device: &Device) -> &'static str {
    match device.kind {
        Kind::Other => match device.connection {
            Connection::Bluetooth => "bluetooth",
            _ => "usb",
        },
        kind => kind_glyph(kind),
    }
}

/// The icon of a kind of device.
pub fn kind_glyph(kind: Kind) -> &'static str {
    match kind {
        Kind::Mouse => "mouse",
        Kind::Keyboard => "keyboard",
        Kind::Earbuds => "headphones",
        Kind::Gamepad => "gamepad-2",
        Kind::Other => "usb",
    }
}

/// The rows of a plate, one under another.
pub fn column(name: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    view::col(Key::named(name))
        .gap(cx.theme.spacing.xs)
        .children(rows)
}

/// A row of a plate that only shows: a title (with its detail under it) and
/// what stands at its end. Not focusable; `controls::row` is for what acts.
pub fn static_row(
    prefix: &str,
    index: u64,
    title: &str,
    detail: &str,
    end: Option<View>,
    cx: &ViewCx<'_>,
) -> View {
    icon_row(prefix, index, None, title, detail, end, cx)
}

/// [`static_row`] with a glyph before its words.
pub fn icon_row(
    prefix: &str,
    index: u64,
    glyph: Option<&'static str>,
    title: &str,
    detail: &str,
    end: Option<View>,
    cx: &ViewCx<'_>,
) -> View {
    let scale = &cx.theme.type_scale;
    let space = cx.theme.spacing;
    let mut column = view::col(Key::indexed(&format!("{prefix}-col"), index))
        .grow()
        .child(
            text(
                Key::indexed(&format!("{prefix}-title"), index),
                title,
                scale.body,
                Weight::Regular,
                Role::TextHi,
            )
            .elide(),
        );
    if !detail.is_empty() {
        column = column.child(
            text(
                Key::indexed(&format!("{prefix}-detail"), index),
                detail,
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )
            .wrap(),
        );
    }
    column.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let mut row = view::row(Key::indexed(&format!("{prefix}-row"), index))
        .padding_xy(
            space.sm,
            if detail.is_empty() {
                space.xs
            } else {
                control::TWO_LINE_ROW_PADDING
            },
        )
        .gap(space.md);
    if let Some(glyph) = glyph {
        row = row.child(
            view::icon(
                Key::indexed(&format!("{prefix}-icon"), index),
                glyph,
                icon::MD,
            )
            .tint(Role::TextHi),
        );
    }
    row = row.child(column);
    row.style.align_items = AlignItems::CENTER;
    let least = if detail.is_empty() {
        cx.theme.metrics.window_row
    } else {
        cx.theme.metrics.large_row
    };
    row.style.min_size.height = LengthPercentageAuto::length(least);
    match end {
        Some(end) => row.child(end),
        None => row,
    }
}

/// `node` with the room it has shared out: it grows and so does each child,
/// as a segmented control spread over its row.
pub fn stretched(mut node: View) -> View {
    node.style.flex_grow = 1.0;
    for child in &mut node.children {
        child.style.flex_grow = 1.0;
    }
    node
}

/// The small rounded tag of a row that is its own ("Propio").
pub const PILL_HEIGHT: f32 = 20.0;

pub fn pill(key: Key, words: &str, cx: &ViewCx<'_>) -> View {
    middle(
        view::row(key)
            .height(PILL_HEIGHT)
            .radius(PILL_HEIGHT / 2.0)
            .fill(Role::ControlFill)
            .padding_xy(cx.theme.spacing.sm, 0.0)
            .child(text(
                Key::named("turmalina-pill-text"),
                words,
                cx.theme.type_scale.mini,
                Weight::Regular,
                Role::TextLo,
            )),
    )
}

/// A round swatch of `rgb`, ringed in the text colour when `selected`. It
/// only draws: the caller makes it a control.
pub fn swatch(key: Key, rgb: Rgb, selected: bool) -> View {
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: SWATCH,
        h: SWATCH,
    };
    let radius = SWATCH / 2.0;
    let mut parts = vec![
        DrawPart {
            shape: DrawShape::Fill { rect, radius },
            ink: Ink::literal(Color(rgb.r, rgb.g, rgb.b, 1.0)),
        },
        DrawPart {
            shape: DrawShape::Edge {
                rect,
                radius,
                width: border::HAIRLINE,
            },
            ink: Ink::of(Role::DividerStrong),
        },
    ];
    if selected {
        parts.push(DrawPart {
            shape: DrawShape::Edge {
                rect,
                radius,
                width: SWATCH_RING,
            },
            ink: Ink::of(Role::TextHi),
        });
    }
    view::draw(key, parts).size(SWATCH, SWATCH).radius(radius)
}
