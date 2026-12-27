//! Page kinds of an app window: cards in one or two columns, the welcome
//! block of an empty window, and the height of a graph.

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::control;
use celestina_ui::{view, Key, View};
use taffy::AlignItems;

use crate::nav;

/// How far the bar's title and the page under it sit from the side list's
/// edge (the window's, with no list): the window margin and a plate's padding.
pub fn inset(theme: &Theme) -> f32 {
    theme.metrics.window_margin + theme.metrics.plate_padding
}

/// The x, in window coordinates, where a page's content starts: after the side
/// list, on the line the bar title sits on.
pub fn content_start(theme: &Theme, window_width: f32) -> f32 {
    nav::width(nav::mode(window_width)) + inset(theme)
}

/// The index at which `rows` (a row count per section) splits into a left
/// and a right column with the summed counts closest to equal; of two equally
/// good splits, the one that keeps more sections on the left.
fn split_at(rows: &[usize]) -> usize {
    let total: usize = rows.iter().sum();
    let mut left = 0;
    let mut best = (usize::MAX, rows.len());
    for (index, count) in rows.iter().enumerate().take(rows.len().saturating_sub(1)) {
        left += count;
        let apart = left.abs_diff(total - left);
        if apart <= best.0 {
            best = (apart, index + 1);
        }
    }
    best.1
}

/// The width of the first column of [`cards`] for `content_width` and
/// `sections` sections: two columns from `CONTENT_COLUMNS_FROM` when there are
/// at least two sections, else one, each at most `CONTENT_COLUMN_MAX`.
pub fn column_width(content_width: f32, sections: usize) -> f32 {
    if content_width >= control::CONTENT_COLUMNS_FROM && sections >= 2 {
        ((content_width - control::CONTENT_COLUMN_GAP) / 2.0).min(control::CONTENT_COLUMN_MAX)
    } else {
        content_width.min(control::CONTENT_COLUMN_MAX)
    }
}

/// `sections` (each the view of `controls::section` and its row count) as
/// cards, keeping their order. Under `CONTENT_COLUMNS_FROM` of `content_width`
/// (the room right of [`content_start`]) they are one column of at most
/// `CONTENT_COLUMN_MAX`; from it, two columns of at most that, `CONTENT_COLUMN_GAP`
/// apart, split where the row counts balance. It has no inset of its own:
/// place it on the content line ([`content_start`]), as a page frame does.
pub fn cards(prefix: &str, content_width: f32, sections: Vec<(View, usize)>) -> View {
    let mut root =
        view::row(Key::named(&format!("{prefix}-cards"))).gap(control::CONTENT_COLUMN_GAP);
    root.style.align_items = AlignItems::START;
    // A column starts at its top: the gap `controls::section` puts above a
    // section is for the one that follows another.
    let column = |index: usize, width: f32, mut views: Vec<View>| {
        if let Some(first) = views.first_mut() {
            first.style.margin.top = taffy::LengthPercentageAuto::length(0.0);
        }
        view::col(Key::indexed(
            &format!("{prefix}-cards-column"),
            index as u64,
        ))
        .width(width)
        .children(views)
    };
    let two = content_width >= control::CONTENT_COLUMNS_FROM && sections.len() >= 2;
    let width = column_width(content_width, sections.len());
    if !two {
        return root.child(column(
            0,
            width,
            sections.into_iter().map(|(v, _)| v).collect(),
        ));
    }
    let rows: Vec<usize> = sections.iter().map(|(_, count)| *count).collect();
    let at = split_at(&rows);
    let mut left = Vec::new();
    let mut right = Vec::new();
    for (index, (section, _)) in sections.into_iter().enumerate() {
        if index < at {
            left.push(section);
        } else {
            right.push(section);
        }
    }
    root.child(column(0, width, left))
        .child(column(1, width, right))
}

/// `view` as a full-width section of a page, `content_width` wide with no cap
/// to a card column, and no inset of its own (as [`cards`]). For a grid of
/// pictures that takes the room the window gives.
pub fn band(prefix: &str, content_width: f32, view: View) -> View {
    let mut root = view::row(Key::named(&format!("{prefix}-band")));
    root.style.align_items = AlignItems::START;
    root.child(
        view::col(Key::named(&format!("{prefix}-band-content")))
            .width(content_width)
            .child(view),
    )
}

/// The welcome page of a window with nothing open: `title`, `lead`, the
/// `actions` in one row at their own width (the main one first) and `below`
/// under them. A block of `WELCOME_WIDTH` (`WELCOME_WIDTH_WIDE` from
/// `WELCOME_WIDE_FROM` of window width) at most, centred in the area it is
/// placed in and shrinking with it (`spacing.lg` stays free at each side), its top at `WELCOME_TOP_RATIO` of the body's height.
pub fn welcome(
    theme: &Theme,
    prefix: &str,
    window: (f32, f32),
    title: &str,
    lead: &str,
    actions: Vec<View>,
    below: Option<View>,
) -> View {
    let width = if window.0 >= control::WELCOME_WIDE_FROM {
        control::WELCOME_WIDTH_WIDE
    } else {
        control::WELCOME_WIDTH
    };
    let body_height = (window.1 - theme.metrics.title_band).max(0.0);
    let title_style = TextStyle {
        size: theme.type_scale.title,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    let lead_style = TextStyle {
        size: theme.type_scale.body,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextLo,
    };
    // The lead takes the block's width and wraps there.
    let mut lead = view::text(
        Key::named(&format!("{prefix}-welcome-lead")),
        lead,
        lead_style,
    )
    .wrap();
    lead.style.size.width = taffy::Dimension::percent(1.0);
    let mut block = view::col(Key::named(&format!("{prefix}-welcome")))
        .gap(theme.spacing.md)
        .child(view::text(
            Key::named(&format!("{prefix}-welcome-title")),
            title,
            title_style,
        ))
        .child(lead);
    block.style.size.width = taffy::Dimension::percent(1.0);
    block.style.max_size.width = taffy::LengthPercentageAuto::length(width);
    let mut buttons = view::row(Key::named(&format!("{prefix}-welcome-actions")))
        .gap(theme.spacing.sm)
        .children(actions);
    buttons.style.align_items = AlignItems::CENTER;
    block = block.child(buttons);
    if let Some(below) = below {
        let mut below = below;
        below.style.margin.top = taffy::LengthPercentageAuto::length(theme.spacing.lg);
        block = block.child(below);
    }
    let mut page = view::col(Key::named(&format!("{prefix}-welcome-page")))
        .grow()
        .child(block);
    page.style.align_items = AlignItems::CENTER;
    page.style.padding.left = taffy::LengthPercentage::length(theme.spacing.lg);
    page.style.padding.right = taffy::LengthPercentage::length(theme.spacing.lg);
    page.style.padding.top =
        taffy::LengthPercentage::length(control::WELCOME_TOP_RATIO * body_height);
    page
}

/// How high a graph `width` wide is: `GRAPH_HEIGHT_RATIO` of it, kept
/// between `GRAPH_HEIGHT_MIN` and `GRAPH_HEIGHT_MAX`.
pub fn graph_height(width: f32) -> f32 {
    (width * control::GRAPH_HEIGHT_RATIO)
        .clamp(control::GRAPH_HEIGHT_MIN, control::GRAPH_HEIGHT_MAX)
}

#[cfg(test)]
mod tests;
