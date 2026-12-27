//! The list row: a lead, a title over an optional detail, controls at the end
//! and the mark of the selected one.

use celestina_app::controls::{row as plate_row, RowState};
use celestina_app::ViewCx;
use celestina_app_kit::selection;
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, Align, Justify, Key, View};
use taffy::{LengthPercentageAuto, Position};

use crate::{part, style};

/// What stands before the title.
// A lead is built, moved into its row and dropped within one frame.
#[allow(clippy::large_enum_variant)]
pub enum Lead<'a> {
    None,
    Icon(&'static str),
    /// A tile with a letter or two, such as an initial.
    Badge(&'a str),
    View(View),
}

/// How a detail wider than the row is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    End,
    /// Paths and file names.
    Middle,
    /// Prose.
    Wrap,
}

pub struct RowSpec<'a> {
    pub lead: Lead<'a>,
    pub title: &'a str,
    pub detail: Option<&'a str>,
    pub detail_cut: Cut,
    pub selected: bool,
    /// Off, the row is dimmed and takes no input.
    pub enabled: bool,
    pub trailing: Vec<View>,
}

/// A control keyed `key`, a window row tall, or a large one with a detail;
/// taller when its content is.
pub fn row(key: Key, spec: RowSpec<'_>, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let lead = match spec.lead {
        Lead::None => None,
        Lead::Icon(name) => Some(view::icon(part(key, "icon"), name, icon::MD).tint(Role::TextHi)),
        Lead::Badge(text) => Some(badge(key, text, cx)),
        Lead::View(view) => Some(view),
    };
    let title = style(theme.type_scale.row_title, Weight::Regular, Role::TextHi);
    let mut words = view::col(part(key, "words"))
        .grow()
        .min_width(0.0)
        .child(view::text(part(key, "title"), spec.title, title).elide());
    if let Some(detail) = spec.detail {
        let small = style(
            theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        );
        let line = view::text(part(key, "detail"), detail, small);
        words = words.child(match spec.detail_cut {
            Cut::End => line.elide(),
            Cut::Middle => line.elide_middle(),
            Cut::Wrap => line.wrap(),
        });
    }
    let mark = spec.selected.then(|| {
        let mark = selection::mark(part(key, "selected"), theme.radius_md);
        let mut mark = mark.fill(Role::SelectedWash).absolute(0.0, 0.0);
        mark.style.inset.right = LengthPercentageAuto::length(0.0);
        mark.style.inset.bottom = LengthPercentageAuto::length(0.0);
        mark
    });
    let trailing = spec.trailing.into_iter().map(|view| view.shrink(0.0));
    let children = mark
        .into_iter()
        .chain(lead.map(|view| view.shrink(0.0)))
        .chain([words])
        .chain(trailing)
        .collect();
    let state = if spec.enabled {
        RowState::Control
    } else {
        RowState::Disabled
    };
    let mut node = plate_row(key, children, state, cx);
    // Else the mark spans the window, not the row.
    node.style.position = Position::Relative;
    if spec.detail.is_some() {
        node.style.min_size.height = LengthPercentageAuto::length(theme.metrics.large_row);
        node = node.padding_xy(theme.spacing.sm, control::TWO_LINE_ROW_PADDING);
    }
    node
}

fn badge(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    let side = control::ICON_BUTTON_SIZE;
    let caption = style(cx.theme.type_scale.caption, Weight::Semibold, Role::TextHi);
    view::col(part(key, "badge"))
        .size(side, side)
        .radius(cx.theme.metrics.radius.sm)
        .fill(Role::ControlFill)
        .align(Align::Center)
        .justify(Justify::Center)
        .child(view::text(part(key, "badge-text"), text, caption))
}
