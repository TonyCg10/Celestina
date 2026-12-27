//! The rows of the mouse pages: a title over its detail, the "Propio" mark
//! and its way back, and what stands at the end (drop-down, slider, check).

use celestina_app::controls::RowState;
use celestina_app::{
    controls::{
        check_capsule_mark, icon_button, row as focus_row, select, slider, tall_row, Label,
        SliderSpec,
    },
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, Key, View};
use taffy::{JustifyContent, LengthPercentage, LengthPercentageAuto};

use super::parts::{Node, Part};
use crate::{copy, look};

/// A fraction of the slider's shrink: the words yield only once it is at its least.
const WORDS_SHRINK: f32 = 0.01;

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

fn words(row: &Row<'_>, detail: Role, cx: &ViewCx<'_>) -> View {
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
                detail,
            )
            .wrap(),
        );
    }
    column.style.min_size.width = LengthPercentageAuto::length(0.0);
    if row.own {
        // Under the title, so it lines up whatever the control takes.
        column = column.child(
            view::row(indexed("turmalina-row-own", row.part)).child(look::pill(
                indexed("turmalina-row-pill", row.part),
                copy::OWN,
                cx,
            )),
        );
    }
    column
}

/// The way back to the base, on a row with its own value.
fn own_marks(row: &Row<'_>, cx: &ViewCx<'_>) -> Vec<View> {
    if !row.own {
        return Vec::new();
    }
    vec![icon_button(
        row.part.key(Node::Reset),
        "rotate-ccw",
        Label::new(copy::BACK_TO_ALL),
        true,
        cx,
    )]
}

fn frame(row: &Row<'_>, children: Vec<View>, cx: &ViewCx<'_>) -> View {
    let space = cx.theme.spacing;
    let tall = !row.detail.is_empty();
    let pad = if tall {
        control::TWO_LINE_ROW_PADDING
    } else {
        space.xs
    };
    let mut node = look::middle(
        view::row(indexed("turmalina-row", row.part))
            .padding_xy(space.sm, pad)
            .gap(space.md)
            .children(children),
    );
    let least = if tall {
        cx.theme.metrics.large_row
    } else {
        cx.theme.metrics.window_row
    };
    node.style.min_size.height = LengthPercentageAuto::length(least);
    if let Some(inset) = row.inset {
        node.style.padding.left = LengthPercentage::length(inset);
    }
    node
}

fn children(row: &Row<'_>, end: Vec<View>, cx: &ViewCx<'_>) -> Vec<View> {
    let mut all = lead(row, cx);
    all.push(words(row, Role::TextLo, cx));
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
    // The slider gives up width first, down to its least; the words shrink
    // only after it has, so a label or a detail never breaks for the track.
    let mut track = view::row(indexed("turmalina-row-slider-box", row.part))
        .width(look::SLIDER_WIDTH)
        .shrink(1.0);
    track.style.min_size.width = LengthPercentageAuto::length(look::SLIDER_LEAST);
    track = track.child(slider(row.part.key(Node::Main), spec, enabled, cx));
    let mut all = lead(row, cx);
    all.push(words(row, Role::TextLo, cx).shrink(WORDS_SHRINK));
    all.extend(own_marks(row, cx));
    all.extend([value, track]);
    let node = frame(row, all, cx);
    if enabled {
        node
    } else {
        look::dimmed(node)
    }
}

/// A row that toggles on a click anywhere on it.
pub fn toggle(row: &Row<'_>, on: bool, cx: &ViewCx<'_>) -> View {
    toned_toggle(row, on, Role::TextLo, cx)
}

/// [`toggle`] whose detail says something is wrong.
pub fn warned_toggle(row: &Row<'_>, on: bool, cx: &ViewCx<'_>) -> View {
    toned_toggle(row, on, Role::Warning, cx)
}

fn toned_toggle(row: &Row<'_>, on: bool, detail: Role, cx: &ViewCx<'_>) -> View {
    let key = row.part.key(Node::Main);
    let mut all = lead(row, cx);
    all.push(words(row, detail, cx));
    all.extend(own_marks(row, cx));
    all.push(check_capsule_mark(
        key,
        indexed("turmalina-row-check", row.part),
        on,
        true,
        cx,
    ));
    let mut node = if row.detail.is_empty() {
        focus_row(key, all, RowState::Control, cx)
    } else {
        tall_row(key, all, RowState::Control, cx)
    };
    if let Some(inset) = row.inset {
        node.style.padding.left = LengthPercentage::length(inset);
    }
    node
}

/// [`with_end`] whose detail says something is wrong.
pub fn warned_with_end(row: &Row<'_>, end: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut all = lead(row, cx);
    all.push(words(row, Role::Warning, cx));
    all.extend(end);
    frame(row, all, cx)
}

/// A row whose end is `end`: swatches, a segmented control, a button.
pub fn with_end(row: &Row<'_>, end: Vec<View>, cx: &ViewCx<'_>) -> View {
    frame(row, children(row, end, cx), cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_app::controls::testing::{laid_out, rect_of};
    use celestina_app::{ControlSurface, SurfaceLook};
    use celestina_paint::Theme;
    use celestina_ui::Tree;
    use std::time::Instant;

    /// A slider row in a 480 px column keeps its title and detail whole.
    #[test]
    fn slider_row_keeps_its_words_at_column_width() {
        let theme = Theme::dark();
        let tree = Tree::new(true, &theme);
        let size = (480.0, 800.0);
        let look = SurfaceLook {
            theme: &theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        for (title, detail) in [
            ("Velocidad", "De 200 a 8000 ppp"),
            ("Umbral del cambio", ""),
        ] {
            let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
                let row = Row {
                    part: Part::Threshold,
                    icon: Some("gauge"),
                    title,
                    detail,
                    own: false,
                    inset: None,
                    title_size: cx.theme.type_scale.row_title,
                };
                let spec = SliderSpec {
                    level: 3,
                    max: 10,
                    mark: None,
                    glyph: None,
                    muted: None,
                };
                let mut root = view::col(Key::named("probe")).width(456.0);
                root = root.child(level(&row, "800 ppp", &spec, true, cx));
                root
            });
            let tree = laid_out(view, size);
            let width = |name: &str| rect_of(&tree, indexed(name, Part::Threshold)).w;
            assert!(width("turmalina-row-title") >= 7.0 * title.chars().count() as f32);
            if !detail.is_empty() {
                assert!(width("turmalina-row-detail") >= 7.0 * detail.chars().count() as f32);
            }
            assert!(width("turmalina-row-slider-box") >= look::SLIDER_LEAST);
        }
    }
}
