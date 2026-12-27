//! Tests of the page kinds: the column split, the welcome block, the graph clamp.

use std::time::Instant;

use celestina_paint::Theme;
use celestina_tokens::generated::spacing;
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

/// The cards in a window `width` wide, placed after the side list as an app does.
fn page(width: f32, sections: Vec<(&str, usize)>) -> Tree {
    let content = width - start(width);
    let cards = cards(
        "demo",
        content,
        sections
            .into_iter()
            .map(|(name, rows)| (section(name), rows))
            .collect(),
    );
    let main = placed(cards);
    let root = view::row(Key::named("root"))
        .size(width, 600.0)
        .child(view::col(Key::named("nav")).width(nav::width(nav::mode(width))))
        .child(main);
    laid_out(root, (width, 600.0))
}

#[test]
fn one_column_below_1180() {
    let width = 1179.0 + start(1179.0);
    let tree = page(width, vec![("a", 3), ("b", 2)]);
    let a = rect(&tree, "a");
    assert!(a.w <= 760.0);
    assert_eq!(a.x, start(width));
    assert_eq!(rect(&tree, "b").x, a.x);
}

#[test]
fn two_columns_from_1180() {
    let width = 2320.0 + start(2320.0);
    let tree = page(width, vec![("a", 3), ("b", 8)]);
    let (a, b) = (rect(&tree, "a"), rect(&tree, "b"));
    assert_eq!((a.w, b.w), (760.0, 760.0));
    assert_eq!(b.x - (a.x + a.w), 24.0);
    assert_eq!(b.x + b.w - a.x, 1544.0);
}

#[test]
fn cards_keep_order_across_the_split() {
    let width = 2320.0 + start(2320.0);
    let tree = page(width, vec![("a", 3), ("b", 2), ("c", 8)]);
    let (a, b, c) = (rect(&tree, "a"), rect(&tree, "b"), rect(&tree, "c"));
    assert_eq!(a.x, b.x);
    assert!(b.y > a.y);
    assert!(c.x > a.x);
    // Ties go left: 1 + 2 | 2 + 1 puts the middle section on the left.
    assert_eq!(split_at(&[1, 2, 1]), 2);
    assert_eq!(split_at(&[3, 2, 8]), 2);
    assert_eq!(split_at(&[5]), 1);
}

#[test]
fn welcome_is_560_at_22_percent() {
    let theme = Theme::dark();
    let page = welcome(
        &theme,
        "demo",
        (1200.0, 900.0),
        "Titulo",
        "Texto",
        vec![],
        None,
    );
    let root = view::col(Key::named("root"))
        .size(1200.0, 900.0)
        .child(view::col(Key::named("top")).height(spacing::TOP_BAR_HEIGHT));
    let root = root.child(page);
    let tree = laid_out(root, (1200.0, 900.0));
    let block = rect(&tree, "demo-welcome");
    assert_eq!(block.w, 560.0);
    assert_eq!(block.x, (1200.0 - 560.0) / 2.0);
    let top = 0.22 * (900.0 - spacing::TOP_BAR_HEIGHT);
    assert!(
        (block.y - (spacing::TOP_BAR_HEIGHT + top)).abs() <= 0.5,
        "y {} top {top}",
        block.y
    );
}

#[test]
fn welcome_widens_from_1600() {
    let theme = Theme::dark();
    let page = welcome(
        &theme,
        "demo",
        (1600.0, 900.0),
        "Titulo",
        "Texto",
        vec![],
        None,
    );
    let tree = laid_out(
        view::col(Key::named("root"))
            .size(1600.0, 900.0)
            .child(page),
        (1600.0, 900.0),
    );
    assert_eq!(rect(&tree, "demo-welcome").w, 640.0);
}

#[test]
fn welcome_shrinks_to_a_narrow_area() {
    let theme = Theme::dark();
    let lead = "Un texto largo que no cabe en una sola linea del bloque estrecho";
    let page = welcome(&theme, "demo", (480.0, 900.0), "Titulo", lead, vec![], None);
    let tree = laid_out(
        view::col(Key::named("root")).size(480.0, 900.0).child(page),
        (480.0, 900.0),
    );
    let block = rect(&tree, "demo-welcome");
    assert!(block.w <= 480.0 - 2.0 * spacing::LG, "block {}", block.w);
    assert!(block.x >= spacing::LG - 0.5);
    let lead = rect(&tree, "demo-welcome-lead");
    assert!(lead.x + lead.w <= block.x + block.w + 0.5);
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

#[test]
fn welcome_lead_wraps() {
    let theme = Theme::dark();
    let page = welcome(
        &theme,
        "demo",
        (900.0, 700.0),
        "Titulo",
        "Lead",
        vec![],
        None,
    );
    let lead = &page.children[0].children[1];
    assert!(matches!(
        lead.kind,
        celestina_ui::ViewKind::Text {
            fit: celestina_ui::TextFit::Wrap { max_lines: None },
            ..
        }
    ));
}
