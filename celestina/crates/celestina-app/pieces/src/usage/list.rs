//! The usage list (unit USAGE of the Hematita plan; design §5.4): a folder's
//! children, biggest first, in the look of `CelestinaUsageList.qml`: icon,
//! name over a bar of the share in the entry's tone, and the size over the
//! share and detail, on the virtual [`list`](celestina_app::list). The product owns
//! what marking, entering and going up mean.
#![forbid(unsafe_code)]

use celestina_paint::{IconKey, Role, TextStyle, Weight};
use celestina_tokens::generated::{border, icon, radius, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, Plate, View, ViewKind};
use taffy::{AlignItems, JustifyContent};

use super::{part, Tone};
use celestina_app::list::{list, ListState, Rows};
use celestina_app::{Rect, ViewCx};

#[cfg(test)]
mod tests;

/// One entry of the folder.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageRow {
    /// The product's identity for it; the row's node is keyed so.
    pub key: Key,
    /// The icon before the name; none leaves its room empty.
    pub icon: Option<IconKey>,
    pub name: String,
    /// What follows the share, such as a file count; may be empty.
    pub detail: String,
    /// The size's text.
    pub size: String,
    /// Its part of the folder, 0..1.
    pub share: f32,
    pub tone: Tone,
    /// Drawn selected, its icon a check.
    pub marked: bool,
}

/// The width of the numbers column, px at text scale 1: wide enough for the
/// widest size the rows print. Token candidate.
const NUMBERS_WIDTH: f32 = 120.0;
/// The bar's height, px.
// style: allow the share bar's thickness, a drawing
const BAR_HEIGHT: f32 = spacing::XS;
/// The folder's rows in a panel `size` (width, height) px, the cursor and
/// scroll in `state`, or `empty` centred when there are no rows.
///
/// Rows are one window row tall and keyed by the product's keys,
/// so a refresh keeps the cursor, marks and scroll. The list is the one Tab
/// stop and the cursor row sits on the selected fill; the product feeds the
/// list its keys ([`ListState::key`]) and clicks.
pub fn usage_list(
    key: Key,
    state: &ListState,
    rows: &[UsageRow],
    size: (f32, f32),
    empty: &str,
    cx: &ViewCx<'_>,
) -> View {
    let panel = view::col(part(key, "panel"))
        .fill(Role::Card)
        .glass_plate()
        .radius(cx.theme.radius_lg)
        .size(size.0, size.1);
    if rows.is_empty() {
        let style = TextStyle {
            size: cx.theme.type_scale.row_secondary,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextLo,
        };
        let mut panel = panel.child(view::text(part(key, "empty"), empty, style));
        panel.style.align_items = AlignItems::CENTER;
        panel.style.justify_content = JustifyContent::CENTER;
        return panel;
    }
    // The list's inset inside its panel.
    let inset = cx.theme.spacing.sm;
    let inner = (
        (size.0 - 2.0 * inset).max(0.0),
        (size.1 - 2.0 * inset).max(0.0),
    );
    let numbers = NUMBERS_WIDTH * cx.text_scale;
    let name_room = (inner.0 - 4.0 * cx.theme.spacing.md - icon::SM - numbers).max(0.0);
    let cursor = state.cursor();
    let body = list(
        key,
        state,
        Rows::Uniform {
            count: rows.len(),
            height: cx.theme.metrics.window_row,
        },
        inner.1,
        |i| row_view(&rows[i], cursor == Some(i), name_room, numbers, cx),
    );
    panel.padding(inset).child(body)
}

fn row_view(row: &UsageRow, current: bool, name_room: f32, numbers: f32, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let text = |size: f32, tabular: bool, role: Role| TextStyle {
        size,
        weight: Weight::Regular,
        tabular,
        role,
    };
    let glyph = if row.marked {
        Some(IconKey::Semantic("check"))
    } else {
        row.icon.clone()
    };
    let lead = match glyph {
        Some(key) => View::new(
            part(row.key, "icon"),
            ViewKind::Icon {
                key,
                tint: Some(Role::TextLo),
                size: icon::SM,
            },
        )
        .size(icon::SM, icon::SM),
        None => view::col(part(row.key, "icon")).size(icon::SM, icon::SM),
    };

    let share = if row.share.is_finite() {
        row.share.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar = view::draw(
        part(row.key, "bar"),
        vec![
            DrawPart {
                shape: DrawShape::Fill {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w: name_room,
                        h: BAR_HEIGHT,
                    },
                    radius: radius::PILL,
                },
                ink: Ink::of(Role::ControlFill),
            },
            DrawPart {
                shape: DrawShape::Fill {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w: name_room * share,
                        h: BAR_HEIGHT,
                    },
                    radius: radius::PILL,
                },
                ink: Ink::of(row.tone.role()),
            },
        ],
    )
    .size(name_room, BAR_HEIGHT);
    let name = view::text(
        part(row.key, "name"),
        &row.name,
        text(scale.row_title, false, Role::TextHi),
    )
    .elide_middle();
    let mut middle = view::col(part(row.key, "main"))
        .width(name_room)
        .gap(cx.theme.spacing.xs)
        .child(name)
        .child(bar);
    middle.style.justify_content = JustifyContent::CENTER;

    let percent = if share > 0.0 && share < 0.005 {
        "<1 %".to_owned()
    } else {
        format!("{:.0} %", share * 100.0)
    };
    let under = if row.detail.is_empty() {
        percent
    } else {
        format!("{percent} · {}", row.detail)
    };
    let mut right = view::col(part(row.key, "numbers"))
        .width(numbers)
        .child(
            view::text(
                part(row.key, "size"),
                &row.size,
                text(scale.row_secondary, true, Role::TextHi),
            )
            .elide(),
        )
        .child(
            view::text(
                part(row.key, "detail"),
                &under,
                text(scale.caption, true, Role::TextLo),
            )
            .elide(),
        );
    right.style.align_items = AlignItems::FLEX_END;

    let mut node = view::row(row.key)
        .radius(cx.theme.metrics.radius.sm)
        .padding_xy(cx.theme.spacing.md, 0.0)
        .gap(cx.theme.spacing.md)
        .height(cx.theme.metrics.window_row)
        .plate(Plate::Row)
        .ring_outside(border::FOCUS)
        .interactive()
        .child(lead)
        .child(middle)
        .child(right);
    node.style.align_items = AlignItems::CENTER;
    if current || row.marked {
        node = node.fill(Role::SelectedWash);
    }
    node
}
