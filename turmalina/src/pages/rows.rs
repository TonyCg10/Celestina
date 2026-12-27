//! The rows of the mouse pages: a title over its detail, the "Propio" mark
//! and its way back, and what stands at the end (drop-down, slider, check).

use celestina_app::controls::RowState;
use celestina_app::{
    controls::{
        check_capsule_mark, icon_button, row as focus_row, select, slider, Label, SliderSpec,
    },
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key, View};
use taffy::{JustifyContent, LengthPercentage, LengthPercentageAuto};

use super::parts::{Node, Part};
use crate::{copy, look};

/// What a row says of itself.
pub struct Row<'a> {
    pub part: Part,
    pub icon: Option<&'static str>,
    pub title: &'a str,
    pub detail: &'a str,
    /// The row's value is its own in the profile being edited.
    pub own: bool,
    /// The left padding of a nested row; `None` for a plain one.
    pub inset: Option<f32>,
    pub title_size: f32,
}

fn indexed(name: &str, part: Part) -> Key {
    Key::indexed(name, part.code())
}

fn lead(row: &Row<'_>, cx: &ViewCx<'_>) -> Vec<View> {
    let _ = cx;
    row.icon
        .map(|name| {
            vec![
                view::icon(indexed("turmalina-row-icon", row.part), name, icon::MD)
                    .tint(Role::TextHi),
            ]
        })
        .unwrap_or_default()
}

fn words(row: &Row<'_>, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let mut column = view::col(indexed("turmalina-row-col", row.part))
        .grow()
        .child(
            look::text(
                indexed("turmalina-row-title", row.part),
                row.title,
                row.title_size,
                Weight::Regular,
                Role::TextHi,
            )
            .elide(),
        );
    if !row.detail.is_empty() {
        column = column.child(
            look::text(
                indexed("turmalina-row-detail", row.part),
                row.detail,
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )
            .wrap(),
        );
    }
    column.style.min_size.width = LengthPercentageAuto::length(0.0);
    column
}

/// The "Propio" pill and the way back to the base.
fn own_marks(row: &Row<'_>, cx: &ViewCx<'_>) -> Vec<View> {
    if !row.own {
        return Vec::new();
    }
    vec![
        look::pill(indexed("turmalina-row-pill", row.part), copy::OWN, cx),
        icon_button(
            row.part.key(Node::Reset),
            "rotate-ccw",
            Label::new(copy::BACK_TO_ALL),
            true,
            cx,
        ),
    ]
}

fn frame(row: &Row<'_>, children: Vec<View>, cx: &ViewCx<'_>) -> View {
    let space = cx.theme.spacing;
    let mut node = look::middle(
        view::row(indexed("turmalina-row", row.part))
            .padding_xy(space.sm, space.xs)
            .gap(space.md)
            .children(children),
    );
    node.style.min_size.height = LengthPercentageAuto::length(cx.theme.metrics.window_row);
    if let Some(inset) = row.inset {
        node.style.padding.left = LengthPercentage::length(inset);
    }
    node
}

fn children(row: &Row<'_>, end: Vec<View>, cx: &ViewCx<'_>) -> Vec<View> {
    let mut all = lead(row, cx);
    all.push(words(row, cx));
    all.extend(own_marks(row, cx));
    all.extend(end);
    all
}

/// A row with a drop-down: its trigger is the part's main key.
pub fn dropdown(row: &Row<'_>, value: &str, cx: &ViewCx<'_>) -> View {
    let end = vec![select(row.part.key(Node::Main), value, true, cx)];
    frame(row, children(row, end, cx), cx)
}

/// A row with a slider and its value in the value column.
pub fn level(
    row: &Row<'_>,
    shown: &str,
    spec: &SliderSpec,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    let mut value =
        view::row(indexed("turmalina-row-value-column", row.part)).width(look::VALUE_COLUMN);
    value.style.justify_content = JustifyContent::END;
    let value = value.child(look::text(
        indexed("turmalina-row-value", row.part),
        shown,
        cx.theme.type_scale.body,
        Weight::Regular,
        Role::TextHi,
    ));
    let mut track =
        view::row(indexed("turmalina-row-slider-box", row.part)).width(look::SLIDER_WIDTH);
    track = track.child(slider(row.part.key(Node::Main), spec, enabled, cx));
    let node = frame(row, children(row, vec![value, track], cx), cx);
    if enabled {
        node
    } else {
        look::dimmed(node)
    }
}

/// A row that toggles on a click anywhere on it.
pub fn toggle(row: &Row<'_>, on: bool, cx: &ViewCx<'_>) -> View {
    let key = row.part.key(Node::Main);
    let mut all = lead(row, cx);
    all.push(words(row, cx));
    all.extend(own_marks(row, cx));
    all.push(check_capsule_mark(
        key,
        indexed("turmalina-row-check", row.part),
        on,
        true,
        cx,
    ));
    let mut node = focus_row(key, all, RowState::Control, cx);
    if let Some(inset) = row.inset {
        node.style.padding.left = LengthPercentage::length(inset);
    }
    node
}

/// A row whose end is `end`: swatches, a segmented control, a button.
pub fn with_end(row: &Row<'_>, end: Vec<View>, cx: &ViewCx<'_>) -> View {
    frame(row, children(row, end, cx), cx)
}
