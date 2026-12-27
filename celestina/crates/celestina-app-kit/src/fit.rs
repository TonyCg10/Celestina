//! The layout check of an app's pages and dialogs (feature `test-support`):
//! a view laid out at the window sizes and corner radii must not slide on a
//! resize, stay inside the window and out of its rounded corners, hold no
//! zero-sized scroll area, and keep a dialog's content inside its card.

use std::time::{Duration, Instant};

use celestina_paint::{Rect, TextStyle, Theme};
use celestina_tokens::{Density, Roundness};
use celestina_ui::{Key, NodeId, Tree, View};

use crate::page::content_start;

/// The window sizes every page is checked at, logical px.
pub const FIT_SIZES: [(f32, f32); 4] = [
    (720.0, 600.0),
    (1280.0, 720.0),
    (1920.0, 1080.0),
    (2560.0, 1440.0),
];

/// The window corner radii every page is checked at.
pub const FIT_RADII: [f32; 3] = [0.0, 32.0, 48.0];

/// The text scales the minimum size is checked at.
pub const FIT_SCALES: [f32; 2] = [1.0, 1.3];

/// What a resize pass moves the window by, to prove nothing slides.
const RESIZE_BY: (f32, f32) = (37.0, 23.0);
/// Slack for the layout's rounding.
const EPS: f32 = 0.5;

/// One thing the check found wrong; `Debug` names the node.
#[derive(Clone, Debug, PartialEq)]
pub enum FitFault {
    /// The node slid after the window's size changed and changed back.
    Slid(Key),
    /// The node's visible rect passes the window's edge.
    OutsideWindow(Key, Rect),
    /// A corner of the node's visible rect lies outside the window's arc.
    InCorner(Key, Rect),
    /// A clipping node with children has no width or no height.
    ZeroScroll(Key),
    /// A node of a dialog passes its card's inner rect.
    DialogOverflow(Key),
    /// A page's content does not start on the title's line.
    ContentStart { key: Key, x: f32, want: f32 },
    /// In a wide window the page stops short of the right edge without being
    /// centred (`DESIGN.md` §6.2 "Page kinds").
    EmptySide { right: f32, width: f32 },
    /// Two controls of the title band closer than `spacing.sm`, or of two
    /// heights (`DESIGN.md` §6.2, the bar).
    Bar(Key, Key),
    /// What [`check_fit`] found, and at which size, density and text scale;
    /// `fault` names the node.
    At {
        size: (f32, f32),
        radius: f32,
        density: Density,
        scale: f32,
        fault: Box<FitFault>,
    },
}

/// The width from which a page must reach the window's right side.
const WIDE_FROM: f32 = 1920.0;
/// How short of the edge, or off centre, a wide page may stop.
const SIDE_SLACK: f32 = 96.0;

/// 7 px per char at text scale 1; a text with a `max_width` wraps there,
/// 16 px a line.
fn measure(scale: f32, text: &str, max_width: Option<f32>) -> (f32, f32) {
    let wide = 7.0 * scale * text.chars().count() as f32;
    let line = 16.0 * scale;
    match max_width.filter(|m| *m > 0.0) {
        Some(m) if wide > m => (m, line * (wide / m).ceil()),
        _ => (wide, line),
    }
}

/// Whether `rect`, its own corners rounded by `own`, lies inside a window of
/// `window` size whose corners are rounded by `radius`.
pub fn inside_rounded(rect: Rect, own: f32, window: (f32, f32), radius: f32) -> bool {
    let reach = own.max(0.0) * (1.0 - std::f32::consts::FRAC_1_SQRT_2);
    let corners = [
        (rect.x + reach, rect.y + reach, false, false),
        (rect.x + rect.w - reach, rect.y + reach, true, false),
        (rect.x + reach, rect.y + rect.h - reach, false, true),
        (rect.x + rect.w - reach, rect.y + rect.h - reach, true, true),
    ];
    corners.into_iter().all(|(x, y, right, bottom)| {
        let cx = if right { window.0 - radius } else { radius };
        let cy = if bottom { window.1 - radius } else { radius };
        let in_arc_x = if right { x > cx } else { x < cx };
        let in_arc_y = if bottom { y > cy } else { y < cy };
        if !(in_arc_x && in_arc_y) {
            return true;
        }
        let (dx, dy) = (x - cx, y - cy);
        dx * dx + dy * dy <= (radius + EPS) * (radius + EPS)
    })
}

fn window_theme(radius: f32) -> Theme {
    let mut theme = Theme::dark();
    theme.metrics.radius.window = radius;
    theme
}

fn laid(tree: &mut Tree, view: View, size: (f32, f32), scale: f32, now: Instant) {
    tree.apply(view, now);
    tree.layout_measured(size, |text, _: &TextStyle, max| measure(scale, text, max));
}

/// Checks `build` at every size of [`FIT_SIZES`] and radius of [`FIT_RADII`]
/// at normal density, and at the app's `min_size` in every density and text
/// scale of [`FIT_SCALES`]. Empty when it fits.
pub fn check_fit(
    build: &dyn Fn(&Theme, (f32, f32)) -> View,
    min_size: (f32, f32),
) -> Vec<FitFault> {
    let normal = FIT_SIZES.map(|size| (size, Density::Normal, 1.0));
    let smallest = Density::ALL
        .into_iter()
        .flat_map(|density| FIT_SCALES.map(|scale| (min_size, density, scale)));
    let mut faults = Vec::new();
    for (size, density, scale) in normal.into_iter().chain(smallest) {
        for radius in FIT_RADII {
            let mut theme = Theme::with_look(&Default::default(), density, Roundness::Current)
                .windowed()
                .scaled(f64::from(scale));
            theme.metrics.radius.window = radius;
            let found = faults_in(build, &theme, size, radius, scale);
            faults.extend(found.into_iter().map(|fault| FitFault::At {
                size,
                radius,
                density,
                scale,
                fault: Box::new(fault),
            }));
        }
    }
    faults
}

/// Lays `build` out at `size` in a window rounded by `radius`, in the default
/// theme, and returns what is wrong with it (empty when it fits).
pub fn check_fit_at(
    build: &dyn Fn(&Theme, (f32, f32)) -> View,
    size: (f32, f32),
    radius: f32,
) -> Vec<FitFault> {
    faults_in(build, &window_theme(radius), size, radius, 1.0)
}

fn faults_in(
    build: &dyn Fn(&Theme, (f32, f32)) -> View,
    theme: &Theme,
    size: (f32, f32),
    radius: f32,
    scale: f32,
) -> Vec<FitFault> {
    let mut tree = Tree::new(false, theme);
    let t0 = Instant::now();
    let mut faults = Vec::new();
    laid(&mut tree, build(theme, size), size, scale, t0);
    check_geometry(&tree, theme, size, radius, t0, &mut faults);
    check_wide(&tree, theme, size, t0, &mut faults);
    check_bar(&tree, theme, t0, &mut faults);

    // A size change and back: nothing may start a slide.
    let bigger = (size.0 + RESIZE_BY.0, size.1 + RESIZE_BY.1);
    let t1 = t0 + Duration::from_millis(1);
    laid(&mut tree, build(theme, bigger), bigger, scale, t1);
    let t2 = t1 + Duration::from_millis(1);
    laid(&mut tree, build(theme, size), size, scale, t2);
    let later = t2 + Duration::from_millis(50);
    for id in tree.paint_order() {
        if tree.offset(id, t2) != (0.0, 0.0) || tree.offset(id, later) != (0.0, 0.0) {
            faults.push(FitFault::Slid(tree.key_of(id)));
        }
    }
    faults
}

fn check_geometry(
    tree: &Tree,
    theme: &Theme,
    size: (f32, f32),
    radius: f32,
    now: Instant,
    faults: &mut Vec<FitFault>,
) {
    let card_key = Key::named("app-modal-card");
    for id in tree.paint_order() {
        let key = tree.key_of(id);
        if tree.clips(id) && !tree.painted_children(id, now).is_empty() {
            let rect = tree.painted_rect(id, now);
            if rect.w <= 0.0 || rect.h <= 0.0 {
                faults.push(FitFault::ZeroScroll(key));
            }
        }
        let Some(seen) = tree.visible_rect(id, now) else {
            continue;
        };
        if tree.paints(id) && !covers_window(seen, size) {
            let out = seen.x < -EPS
                || seen.y < -EPS
                || seen.x + seen.w > size.0 + EPS
                || seen.y + seen.h > size.1 + EPS;
            if out {
                faults.push(FitFault::OutsideWindow(key, seen));
            } else if !scrolled_out(seen, tree.painted_rect(id, now))
                && !in_bottom_scroll(tree, id, size, now)
                && !inside_rounded(seen, tree.corner_radius(id), size, radius)
            {
                faults.push(FitFault::InCorner(key, seen));
            }
        }
        if let Some(card) = ancestor_keyed(tree, id, card_key) {
            let pad = theme.spacing.lg;
            let inner = tree.rect(card);
            let (left, top) = (inner.x + pad, inner.y + pad);
            let (right, bottom) = (inner.x + inner.w - pad, inner.y + inner.h - pad);
            if seen.x < left - EPS
                || seen.y < top - EPS
                || seen.x + seen.w > right + EPS
                || seen.y + seen.h > bottom + EPS
            {
                faults.push(FitFault::DialogOverflow(key));
            }
        }
    }
}

/// What is drawn under the title band and right of the content line must
/// reach the right side of a wide window, or sit centred in it.
fn check_wide(
    tree: &Tree,
    theme: &Theme,
    size: (f32, f32),
    now: Instant,
    faults: &mut Vec<FitFault>,
) {
    if size.0 < WIDE_FROM {
        return;
    }
    let start = content_start(theme, size.0);
    let (mut left, mut right) = (f32::MAX, 0.0_f32);
    for id in tree.paint_order() {
        let Some(seen) = tree.visible_rect(id, now) else {
            continue;
        };
        let content = seen.x >= start - EPS && seen.y >= theme.metrics.title_band - EPS;
        if content && tree.paints(id) {
            left = left.min(seen.x);
            right = right.max(seen.x + seen.w);
        }
    }
    // Centred in the page (a start screen), or, well clear of the content
    // line, in the window (a dialog).
    let spare = size.0 - right;
    let in_page = (left - start - spare).abs() <= SIDE_SLACK;
    let in_window = left > start + SIDE_SLACK && (left - spare).abs() <= SIDE_SLACK;
    let centred = in_page || in_window;
    if right > 0.0 && right < size.0 - SIDE_SLACK && !centred {
        faults.push(FitFault::EmptySide {
            right,
            width: size.0,
        });
    }
}

/// The controls of the title band share one height and keep `spacing.sm`
/// apart. The options of one painted capsule (a segmented) touch and count as
/// high as the capsule; a bare row of buttons gets no such pass.
fn check_bar(tree: &Tree, theme: &Theme, now: Instant, faults: &mut Vec<FitFault>) {
    let mut controls: Vec<(NodeId, Rect)> = tree
        .paint_order()
        .into_iter()
        .filter(|id| tree.takes_focus(*id))
        .filter_map(|id| tree.visible_rect(id, now).map(|r| (id, r)))
        .filter(|(_, r)| r.y + r.h <= theme.metrics.title_band + EPS)
        .collect();
    controls.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let capsule = |id: NodeId| {
        tree.parent_of(id)
            .filter(|p| tree.paints(*p) && tree.rect(*p).h <= theme.metrics.button + EPS)
    };
    for pair in controls.windows(2) {
        let ((a, ra), (b, rb)) = (pair[0], pair[1]);
        let gap = rb.x - (ra.x + ra.w);
        let grouped = capsule(a).is_some() && capsule(a) == capsule(b);
        let height = |id: NodeId, own: f32| capsule(id).map_or(own, |p| tree.rect(p).h.max(own));
        let crowded = gap < theme.spacing.sm - EPS && !grouped;
        if crowded || (height(a, ra.h) - height(b, rb.h)).abs() > EPS {
            faults.push(FitFault::Bar(tree.key_of(a), tree.key_of(b)));
        }
    }
}

/// Content a clipping ancestor cuts (a scrolled page, a rounded frame) shows
/// only the part inside the clip, which the clip already rounds: it is not a
/// node placed in the corner.
fn scrolled_out(seen: Rect, own: Rect) -> bool {
    seen.w < own.w - EPS || seen.h < own.h - EPS
}

/// A clipping area that runs down to the window's bottom edge, or a node
/// inside one: a scrolled page or editor, whose content scrolling moves out
/// of the corner and whose own corners the window clips.
fn in_bottom_scroll(tree: &Tree, id: NodeId, size: (f32, f32), now: Instant) -> bool {
    let mut up = Some(id);
    while let Some(parent) = up {
        let area = tree.painted_rect(parent, now);
        if tree.clips(parent) && !covers_window(area, size) && area.y + area.h >= size.1 - EPS {
            return true;
        }
        up = tree.parent_of(parent);
    }
    false
}

/// A background as large as the window: niri clips it, it is not a fault.
fn covers_window(rect: Rect, size: (f32, f32)) -> bool {
    rect.w >= size.0 - EPS && rect.h >= size.1 - EPS
}

/// The nearest strict ancestor of `id` keyed `key`.
fn ancestor_keyed(tree: &Tree, id: NodeId, key: Key) -> Option<NodeId> {
    let mut up = tree.parent_of(id);
    while let Some(parent) = up {
        if tree.key_of(parent) == key {
            return Some(parent);
        }
        up = tree.parent_of(parent);
    }
    None
}

/// `None` when the node keyed `content` starts at the line the bar's title
/// sits on in a window `width` wide.
pub fn starts_at_title(tree: &Tree, content: Key, width: f32) -> Option<FitFault> {
    // The line of the default density, which the app checks run at.
    let want = content_start(&Theme::dark(), width);
    let id = tree.node_by_key(content)?;
    let x = tree.rect(id).x;
    ((x - want).abs() > EPS).then_some(FitFault::ContentStart {
        key: content,
        x,
        want,
    })
}

#[cfg(test)]
mod tests;
