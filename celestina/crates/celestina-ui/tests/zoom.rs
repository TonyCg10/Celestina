//! A node's zoom: a view says a scale about the node's centre, a change runs
//! on the open spring as a turn does, reduced motion makes it one step, and a
//! node at rest asks for no frame.

use std::time::{Duration, Instant};

use celestina_paint::{TextStyle, Theme};
use celestina_ui::{view, Key, NodeId, Tree, View};

const SLOW: Duration = Duration::from_millis(350);

fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn glyph(zoom: f32) -> View {
    view::col(Key::named("root"))
        .child(view::icon(Key::named("glyph"), "chevron-up", 18.0).zoom(zoom))
}

fn apply(tree: &mut Tree, zoom: f32, now: Instant) {
    tree.apply(glyph(zoom), now);
    tree.layout_measured((100.0, 100.0), measure);
}

fn tree_at(zoom: f32, reduced: bool, t0: Instant) -> Tree {
    let mut tree = Tree::new(reduced, &Theme::dark());
    apply(&mut tree, zoom, t0);
    tree
}

fn node(tree: &Tree) -> NodeId {
    tree.node_by_key(Key::named("glyph")).expect("glyph node")
}

#[test]
fn a_new_node_starts_at_its_zoom() {
    let t0 = Instant::now();
    let tree = tree_at(0.6, false, t0);
    assert_eq!(tree.zoom(node(&tree), t0), 0.6);
    assert!(!tree.is_animating(t0));
}

#[test]
fn a_changed_zoom_runs_on_the_open_spring() {
    let t0 = Instant::now();
    let mut tree = tree_at(0.6, false, t0);
    apply(&mut tree, 1.0, t0);
    let id = node(&tree);
    assert_eq!(tree.zoom(id, t0), 0.6, "it starts where it was");
    assert!(tree.is_animating(t0));
    let past = (1..35)
        .map(|i| tree.zoom(id, t0 + SLOW * i / 35))
        .fold(0.0_f32, f32::max);
    assert!(past > 1.0, "the overshoot: {past}");
    assert_eq!(tree.zoom(id, t0 + SLOW), 1.0);
    assert!(!tree.is_animating(t0 + SLOW), "at rest: no frames");
}

#[test]
fn reduced_motion_zooms_at_once() {
    let t0 = Instant::now();
    let mut tree = tree_at(0.6, true, t0);
    apply(&mut tree, 1.0, t0);
    assert_eq!(tree.zoom(node(&tree), t0), 1.0);
    assert!(!tree.is_animating(t0));
}

#[test]
fn a_zoom_that_is_not_a_scale_is_none() {
    let t0 = Instant::now();
    for bad in [f32::NAN, f32::INFINITY, -1.0] {
        let tree = tree_at(bad, false, t0);
        assert_eq!(tree.zoom(node(&tree), t0), 1.0, "{bad}");
    }
}
