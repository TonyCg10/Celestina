//! Tests of the grid and flex builders: grid tracks, spacer, item wrapping,
//! minimum width, margin, shrink, alignment and justification.
#![forbid(unsafe_code)]

use std::time::Instant;

use celestina_paint::{Rect, Theme};

use crate::{
    key::Key,
    testing::{body, fake_measure, id, AVAILABLE},
    tree::Tree,
    view::{self, Align, Justify, Track, View},
};

fn laid_out(root: View) -> Tree {
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(root, Instant::now());
    tree.layout_measured(AVAILABLE, fake_measure);
    tree
}

fn key(i: u64) -> Key {
    Key::indexed("item", i)
}

fn rect(tree: &Tree, i: u64) -> Rect {
    tree.rect(id(tree, key(i)))
}

fn item(i: u64, w: f32) -> View {
    view::row(key(i)).size(w, 10.0)
}

fn root() -> View {
    view::row(Key::named("root")).size(100.0, 40.0)
}

#[test]
fn fill_tracks_take_as_many_columns_as_fit() {
    let tree = laid_out(
        view::grid(Key::named("g"))
            .width(350.0)
            .columns(&[Track::Fill { min: 100.0 }])
            .children((0..4).map(|i| view::row(key(i)).height(10.0))),
    );
    for i in 0..3 {
        let r = rect(&tree, i);
        assert!((r.w - 116.67).abs() < 1.0, "{r:?}");
        assert!((r.x - 116.67 * i as f32).abs() < 1.0, "{r:?}");
        assert_eq!(r.y, 0.0);
    }
    assert_eq!((rect(&tree, 3).x, rect(&tree, 3).y), (0.0, 10.0));
}

#[test]
fn form_label_column_fits_the_longest_label() {
    let text = |i: u64, s: &str| view::text(key(i), s, body());
    let tree = laid_out(
        view::grid(Key::named("g"))
            .width(300.0)
            .columns(&[Track::Auto, Track::Share(1.0)])
            .children([
                text(0, "abcde"),
                text(1, "v"),
                text(2, "abcdefghi"),
                text(3, "w"),
            ]),
    );
    assert_eq!(rect(&tree, 1).x, 63.0);
    assert_eq!(rect(&tree, 3).x, 63.0);
}

#[test]
fn fixed_and_shared_tracks_split_the_rest() {
    let tree = laid_out(
        view::grid(Key::named("g"))
            .width(340.0)
            .columns(&[Track::Px(40.0), Track::Share(1.0), Track::Share(2.0)])
            .children((0..3).map(|i| view::row(key(i)).height(10.0))),
    );
    assert_eq!([0, 1, 2].map(|i| rect(&tree, i).w), [40.0, 100.0, 200.0]);
}

#[test]
fn spacer_pushes_to_the_end() {
    let tree =
        laid_out(root().children([item(0, 20.0), view::spacer(Key::named("s")), item(1, 20.0)]));
    assert_eq!(rect(&tree, 1).x, 80.0);
}

#[test]
fn wrap_items_breaks_the_row() {
    let tree = laid_out(root().wrap_items().children((0..3).map(|i| item(i, 40.0))));
    assert_eq!(rect(&tree, 1).y, 0.0);
    assert!(rect(&tree, 2).y > 0.0, "{:?}", rect(&tree, 2));
}

#[test]
fn min_width_zero_lets_a_child_shrink() {
    let held = |i: u64| view::row(key(i)).child(item(9, 150.0));
    let tree = laid_out(root().child(held(0)));
    assert_eq!(rect(&tree, 0).w, 150.0);
    let tree = laid_out(root().child(held(0).min_width(0.0)));
    assert_eq!(rect(&tree, 0).w, 100.0);
}

#[test]
fn shrink_zero_keeps_the_width_and_margin_moves_the_box() {
    let tree = laid_out(root().children([item(0, 80.0).shrink(0.0), item(1, 80.0)]));
    assert_eq!((rect(&tree, 0).w, rect(&tree, 1).w), (80.0, 20.0));
    let tree = laid_out(root().child(item(0, 20.0).margin(3.0, 0.0, 0.0, 7.0)));
    assert_eq!((rect(&tree, 0).x, rect(&tree, 0).y), (7.0, 3.0));
}

#[test]
fn align_and_justify_place_the_children() {
    let at = |a: Align, j: Justify| {
        let tree = laid_out(
            root()
                .align(a)
                .justify(j)
                .children([item(0, 20.0), item(1, 20.0)]),
        );
        (rect(&tree, 0).x, rect(&tree, 0).y, rect(&tree, 1).x)
    };
    assert_eq!(at(Align::Start, Justify::Start), (0.0, 0.0, 20.0));
    assert_eq!(at(Align::Center, Justify::Center), (30.0, 15.0, 50.0));
    assert_eq!(at(Align::End, Justify::End), (60.0, 30.0, 80.0));
    assert_eq!(at(Align::Stretch, Justify::Between), (0.0, 0.0, 80.0));
}
