//! Small view pieces the pages share: texts, the "Propio" pill, centring and
//! the cover placeholder and text cut to a width.

use celestina_app::{
    modal::{sized, DialogSize},
    ViewCx,
};
use celestina_app_pieces::estimated_width;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, ButtonMask, Justify, Key, PointerSpec, View, ViewKind};
use taffy::{AlignItems, FlexDirection, JustifyContent};

use super::covers::{icon_draw_side, icon_side, Art};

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

/// A row's title over its secondary line, as the preview's `.col`.
pub fn title_over_detail(
    prefix: &str,
    index: u64,
    title: &str,
    detail: &str,
    cx: &ViewCx<'_>,
) -> View {
    title_over_detail_in(prefix, index, title, detail, Role::TextLo, cx)
}

/// [`title_over_detail`] with the secondary line in `detail_role` (a warning is amber).
pub fn title_over_detail_in(
    prefix: &str,
    index: u64,
    title: &str,
    detail: &str,
    detail_role: Role,
    cx: &ViewCx<'_>,
) -> View {
    let scale = &cx.theme.type_scale;
    let mut column = view::col(Key::indexed(&format!("{prefix}-col"), index))
        .grow()
        .min_width(0.0)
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
        let line = text(
            Key::indexed(&format!("{prefix}-detail"), index),
            detail,
            scale.row_secondary,
            Weight::Regular,
            detail_role,
        );
        // A path is cut in the middle; prose wraps.
        column = column.child(if detail.starts_with('/') || detail.starts_with('~') {
            line.elide_middle()
        } else {
            line.wrap()
        });
    }
    column
}

/// The key of the right-click area around the `index`-th of the `kind`s.
pub fn menu_key(kind: &str, index: usize) -> Key {
    Key::indexed(&format!("pirita-menu-{kind}"), index as u64)
}

/// `node` with a menu on its right click.
pub fn context(key: Key, node: View) -> View {
    let spec = PointerSpec {
        buttons: ButtonMask::RIGHT,
        ..PointerSpec::default()
    };
    view::pointer_area(key, spec).child(node.grow())
}

/// The small rounded tag of the preview's `.pill`.
pub fn pill(key: Key, words: &str, cx: &ViewCx<'_>) -> View {
    let mut pill = view::row(key)
        .height(PILL_HEIGHT)
        .radius(PILL_HEIGHT / 2.0)
        .fill(Role::ControlFill)
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .child(text(
            Key::named("pill-text"),
            words,
            cx.theme.type_scale.mini,
            Weight::Regular,
            Role::TextLo,
        ));
    pill.style.align_items = AlignItems::CENTER;
    pill
}

/// The pill's height. Token candidate.
pub const PILL_HEIGHT: f32 = 20.0;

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

/// The scroll area every page sits in.
pub fn page_scroll_key() -> Key {
    Key::named("pirita-page-scroll")
}

/// The room a page has: right of the line the title starts on, less the
/// window margin. A scroll area needs it set: its children are all absolute,
/// so it would otherwise be 0 px wide.
pub fn content_width(cx: &ViewCx<'_>) -> f32 {
    celestina_app::page::content_width(cx.theme, cx.size.0)
}

/// An upper bound of `view`'s width where it sets none: its own when fixed,
/// else its words at [`estimated_width`], its icons, gaps and padding. A bar
/// keeps this much for a control sized by its content.
pub fn width_bound(view: &View) -> f32 {
    let length = |raw: taffy::CompactLength| {
        (raw.tag() == taffy::CompactLength::LENGTH_TAG).then(|| raw.value())
    };
    if let Some(own) = length(view.style.size.width.into_raw()) {
        return own;
    }
    let inner = match &view.kind {
        ViewKind::Text { text, style, .. } => estimated_width(text, style.size),
        ViewKind::Icon { size, .. } => *size,
        _ => {
            let widths = view.children.iter().map(width_bound);
            if matches!(
                view.style.flex_direction,
                FlexDirection::Row | FlexDirection::RowReverse
            ) {
                let gap = length(view.style.gap.width.into_raw()).unwrap_or(0.0);
                widths.sum::<f32>() + gap * view.children.len().saturating_sub(1) as f32
            } else {
                widths.fold(0.0, f32::max)
            }
        }
    };
    let pad = |side: taffy::LengthPercentage| length(side.into_raw()).unwrap_or(0.0);
    inner + pad(view.style.padding.left) + pad(view.style.padding.right)
}

/// What a `tall_row` is tall: never under `large_row`, which holds its two lines.
pub fn tall_row_height(cx: &ViewCx<'_>) -> f32 {
    cx.theme.metrics.large_row
}

/// A dialog of the window: its title, the body's views and the buttons at
/// the bottom right, under the keys of `prefix`.
pub fn dialog(
    prefix: &str,
    title: &str,
    body: Vec<View>,
    buttons: Vec<View>,
    cx: &ViewCx<'_>,
) -> View {
    let heading = text(
        Key::named(&format!("{prefix}-title")),
        title,
        cx.theme.type_scale.title,
        Weight::Semibold,
        Role::TextHi,
    )
    .wrap();
    let actions = view::row(Key::named(&format!("{prefix}-buttons")))
        .gap(cx.theme.spacing.sm)
        .justify(Justify::End)
        .children(buttons);
    let column = view::col(Key::named(&format!("{prefix}-body")))
        .gap(cx.theme.spacing.sm)
        .child(heading)
        .children(body)
        .child(actions);
    sized(DialogSize::Base, column)
}

/// A wrapped line of a dialog's body.
pub fn line(prefix: &str, index: u64, words: &str, role: Role, cx: &ViewCx<'_>) -> View {
    let size = if role == Role::TextHi {
        cx.theme.type_scale.body
    } else {
        cx.theme.type_scale.row_secondary
    };
    text(
        Key::indexed(&format!("{prefix}-line"), index),
        words,
        size,
        Weight::Regular,
        role,
    )
    .wrap()
    .min_width(0.0)
}

/// The height of a dialog's scrolled list: its rows up to `most`, fewer in a
/// window too low for them and for the `around` rows' worth of the rest of
/// the dialog. Never under one row.
pub fn list_height(rows: usize, most: usize, row: f32, around: usize, cx: &ViewCx<'_>) -> f32 {
    let metrics = &cx.theme.metrics;
    let rest = around as f32 * metrics.field
        + 2.0 * cx.theme.type_scale.title * 1.4
        + 8.0 * cx.theme.spacing.lg;
    let wanted = rows.min(most) as f32 * row;
    wanted.min(cx.size.1 - rest).max(row)
}
