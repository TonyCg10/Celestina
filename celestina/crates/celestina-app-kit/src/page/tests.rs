//! Tests of the page kinds: the column split, the graph clamp.

use std::time::Instant;

use celestina_paint::Theme;
use celestina_ui::{view, Key, Tree, View};
use celestina_wayland::Rect;

use super::*;

fn start(width: f32) -> f32 {
    content_start(&Theme::dark(), width)
}

fn section(name: &str) -> View {
    view::col(Key::named(name)).height(50.0)
}

fn laid_out(root: View, size: (f32, f32)) -> Tree {
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(root, Instant::now());
    tree.layout_measured(size, |s, _, _| (8.0 * s.chars().count() as f32, 17.0));
    tree
}

fn rect(tree: &Tree, key: &str) -> Rect {
    let id = tree
        .node_by_key(Key::named(key))
        .unwrap_or_else(|| panic!("no node {key}"));
    tree.rect(id)
}

/// The area after the side list, on the content line.
fn placed(child: View) -> View {
    let mut main = view::col(Key::named("main")).grow().child(child);
    main.style.padding.left = taffy::LengthPercentage::length(inset(&Theme::dark()));
    main
}

/// Cards alone in a `content`-wide area, at x 0.
fn laid(content: f32, sections: Vec<(&str, usize)>) -> Tree {
    let cards = cards(
        "demo",
        content,
        sections
            .into_iter()
            .map(|(name, rows)| (section(name), rows))
            .collect(),
    );
    let root = view::col(Key::named("root"))
        .size(content, 600.0)
        .child(cards);
    laid_out(root, (content, 600.0))
}

fn names(n: usize) -> Vec<(&'static str, usize)> {
    ["a", "b", "c", "d", "e", "f"][..n]
        .iter()
        .map(|s| (*s, 1))
        .collect()
}

#[test]
fn columns_follow_the_width() {
    for (content, columns) in [(456.0, 1), (1016.0, 2), (1670.0, 3), (2300.0, 4)] {
        let tree = laid(content, names(6));
        let xs: std::collections::BTreeSet<i32> = ["a", "b", "c", "d", "e", "f"]
            .iter()
            .map(|k| rect(&tree, k).x as i32)
            .collect();
        assert_eq!(xs.len(), columns, "{content}");
        assert!(rect(&tree, "a").w >= 456.0 - 0.5, "{content}");
    }
}

#[test]
fn fewer_cards_stretch() {
    let tree = laid(2300.0, names(2));
    let (a, b) = (rect(&tree, "a"), rect(&tree, "b"));
    assert_eq!(a.w, (2300.0 - 24.0) / 2.0);
    assert_eq!(b.x + b.w, 2300.0);
}

#[test]
fn one_card_fills_the_page() {
    let tree = laid(1700.0, names(1));
    assert_eq!(rect(&tree, "a").w, 1700.0);
    assert_eq!(column_width(1700.0, 1), 1700.0);
}

#[test]
fn split_keeps_order_and_leaves_no_empty_column() {
    // Ties go left: 1 + 2 | 2 + 1 puts the middle section on the left.
    assert_eq!(split(&[1, 2, 1], 2), vec![2, 1]);
    assert_eq!(split(&[3, 2, 8], 2), vec![2, 1]);
    assert_eq!(split(&[5], 1), vec![1]);
    assert_eq!(split(&[9, 1, 1], 3), vec![1, 1, 1]);
    assert_eq!(split(&[1, 1, 1, 1, 1], 3), vec![2, 2, 1]);
    let tree = laid(1670.0, vec![("a", 3), ("b", 2), ("c", 8)]);
    let (a, b, c) = (rect(&tree, "a"), rect(&tree, "b"), rect(&tree, "c"));
    assert!(a.x < b.x && b.x < c.x);
}

#[test]
fn bare_cards_keep_the_section_gap() {
    let tree = laid(456.0, names(3));
    let (a, b, c) = (rect(&tree, "a"), rect(&tree, "b"), rect(&tree, "c"));
    assert_eq!(a.y, 0.0);
    assert_eq!(b.y - (a.y + a.h), 24.0);
    assert_eq!(c.y - (b.y + b.h), 24.0);
    let mut labelled = section("a");
    labelled.style.margin.top = taffy::LengthPercentageAuto::length(24.0);
    let stacked = stack("s", 456.0, vec![labelled, section("b")]);
    let tree = laid_out(
        view::col(Key::named("root"))
            .size(456.0, 600.0)
            .child(stacked),
        (456.0, 600.0),
    );
    assert_eq!(rect(&tree, "b").y - rect(&tree, "a").y, 74.0);
}

#[test]
fn content_width_is_the_room_right_of_the_line() {
    let theme = Theme::dark();
    assert_eq!(
        content_width(&theme, 1280.0),
        1280.0 - content_start(&theme, 1280.0) - theme.metrics.window_margin
    );
}

#[test]
fn graph_height_clamps() {
    assert_eq!(graph_height(500.0), 200.0);
    assert_eq!(graph_height(1000.0), 280.0);
    assert_eq!(graph_height(2000.0), 360.0);
}

#[test]
fn band_starts_at_the_content_line() {
    let width = 1280.0;
    let content = width - start(width);
    let main = placed(band("demo", content, section("wall")));
    let root = view::row(Key::named("root"))
        .size(width, 600.0)
        .child(view::col(Key::named("nav")).width(nav::width(nav::mode(width))))
        .child(main);
    let tree = laid_out(root, (width, 600.0));
    let band = rect(&tree, "demo-band-content");
    assert_eq!(band.x, start(width));
    assert_eq!(band.w, content);
    assert_eq!(rect(&tree, "wall").w, content);
}
