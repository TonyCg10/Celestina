//! Page kinds of an app window: cards in as many columns as fit, bands, and
//! the height of a graph.

use celestina_paint::Theme;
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

/// The room a page has: from [`content_start`] to the window margin on the
/// right, in a window `window_width` wide.
pub fn content_width(theme: &Theme, window_width: f32) -> f32 {
    (window_width - content_start(theme, window_width) - content_end(theme)).max(0.0)
}

/// The room between the content's right end and the window's edge: the title
/// band's, so what ends each of them lines up.
pub fn content_end(theme: &Theme) -> f32 {
    crate::size::corner_inset(theme.metrics.radius.window).max(theme.metrics.window_margin)
}

/// How many columns `cards` cards get in `content_width`: as many as keep each
/// at `CONTENT_COLUMN_MIN` or more, never more than cards, at least one.
fn columns(content_width: f32, cards: usize) -> usize {
    let gap = control::CONTENT_COLUMN_GAP;
    let fit = ((content_width + gap) / (control::CONTENT_COLUMN_MIN + gap)).floor();
    (fit.max(1.0) as usize).min(cards.max(1))
}

/// The sizes of `n` contiguous groups of `weights`, in order, whose tallest
/// group is the smallest; of equal splits, the one with more on the left.
/// Needs `n <= weights.len()`; no group is empty.
fn split(weights: &[usize], n: usize) -> Vec<usize> {
    fn best(weights: &[usize], n: usize) -> (usize, Vec<usize>) {
        if n == 1 {
            return (weights.iter().sum(), vec![weights.len()]);
        }
        let mut found: Option<(usize, Vec<usize>)> = None;
        for first in (1..=weights.len() - (n - 1)).rev() {
            let (rest, mut sizes) = best(&weights[first..], n - 1);
            let tallest = rest.max(weights[..first].iter().sum());
            if found.as_ref().is_none_or(|(t, _)| tallest < *t) {
                sizes.insert(0, first);
                found = Some((tallest, sizes));
            }
        }
        found.expect("n <= weights.len()")
    }
    best(weights, n).1
}

/// The width of a column of [`cards`] for `content_width` and `sections`
/// cards: the room less the gaps, shared by as many columns as
/// `CONTENT_COLUMN_MIN` allows. No maximum: one card fills the page.
pub fn column_width(content_width: f32, sections: usize) -> f32 {
    let n = columns(content_width, sections);
    (content_width - control::CONTENT_COLUMN_GAP * (n - 1) as f32) / n as f32
}

/// `views` as one column `width` wide, `SECTION_GAP` apart. A view's own
/// top margin (a `controls::section` has one) is zeroed: the gap does it.
pub fn stack(prefix: &str, width: f32, views: Vec<View>) -> View {
    let views = views.into_iter().map(|mut v| {
        v.style.margin.top = taffy::LengthPercentageAuto::length(0.0);
        v
    });
    view::col(Key::named(&format!("{prefix}-stack")))
        .width(width)
        .gap(control::SECTION_GAP)
        .children(views)
}

/// `sections` (each the view of `controls::section` and its row count, the
/// weight of the split) as cards, keeping their order, in the columns of
/// [`column_width`]: the groups balance by weight, contiguous. `SECTION_GAP`
/// separates stacked cards and columns. It has no inset of its own: place it
/// on the content line ([`content_start`]), as a page frame does. Only cards
/// go in: a bare button or note belongs above or below, full width.
pub fn cards(prefix: &str, content_width: f32, sections: Vec<(View, usize)>) -> View {
    let mut root = view::row(Key::named(&format!("{prefix}-cards"))).gap(control::SECTION_GAP);
    root.style.align_items = AlignItems::START;
    let n = columns(content_width, sections.len());
    let width = column_width(content_width, sections.len());
    let weights: Vec<usize> = sections.iter().map(|(_, w)| *w).collect();
    let mut views = sections.into_iter().map(|(v, _)| v);
    for (index, size) in split(&weights, n).into_iter().enumerate() {
        let column: Vec<View> = views.by_ref().take(size).collect();
        let mut column = stack(&format!("{prefix}-cards-column-{index}"), width, column);
        column.key = Key::indexed(&format!("{prefix}-cards-column"), index as u64);
        root = root.child(column);
    }
    root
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

/// How high a graph `width` wide is: `GRAPH_HEIGHT_RATIO` of it, kept
/// between `GRAPH_HEIGHT_MIN` and `GRAPH_HEIGHT_MAX`.
pub fn graph_height(width: f32) -> f32 {
    (width * control::GRAPH_HEIGHT_RATIO)
        .clamp(control::GRAPH_HEIGHT_MIN, control::GRAPH_HEIGHT_MAX)
}

#[cfg(test)]
mod tests;
