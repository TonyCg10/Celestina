//! The plates of a tree: marked boxes with their laid-out rect and radius, cut to what a
//! clipping ancestor shows, and none for a hidden or fully cut one.

use std::time::Instant;

use celestina_paint::{Rect, Role, TextStyle, Theme};
use celestina_ui::{view, Key, Tree, View};

fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn plate(name: &'static str, w: f32, h: f32) -> View {
    view::col(Key::named(name))
        .fill(Role::Card)
        .radius(20.0)
        .size(w, h)
        .glass_plate()
}

thread_local! {
    static NOW: std::cell::Cell<Instant> = std::cell::Cell::new(Instant::now());
}

fn laid_out(root: View) -> Tree {
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(root, NOW.get());
    tree.layout_measured((200.0, 200.0), measure);
    tree
}

#[test]
fn a_marked_box_is_a_plate_with_its_rect_and_radius() {
    let tree = laid_out(
        view::col(Key::named("root"))
            .child(plate("a", 100.0, 40.0))
            .child(
                view::col(Key::named("plain"))
                    .fill(Role::Card)
                    .size(50.0, 20.0),
            ),
    );
    let plates = tree.plates(NOW.get());
    assert_eq!(plates.len(), 1, "only the marked box");
    assert_eq!(
        plates[0],
        (
            Rect {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 40.0
            },
            20.0
        )
    );
}

#[test]
fn a_clipping_ancestor_cuts_the_plate_to_what_it_shows() {
    let area = view::col(Key::named("area"))
        .size(100.0, 30.0)
        .clip()
        .child(plate("tall", 100.0, 80.0));
    let tree = laid_out(view::col(Key::named("root")).child(area));
    let plates = tree.plates(NOW.get());
    assert_eq!(plates.len(), 1);
    assert_eq!((plates[0].0.w, plates[0].0.h), (100.0, 30.0));
}

#[test]
fn a_plate_cut_to_nothing_is_left_out() {
    let mut below = plate("below", 100.0, 40.0);
    below.style.margin.top = taffy::LengthPercentageAuto::length(60.0);
    let area = view::col(Key::named("area"))
        .size(100.0, 30.0)
        .clip()
        .child(below);
    let tree = laid_out(view::col(Key::named("root")).child(area));
    assert!(tree.plates(NOW.get()).is_empty());
}

#[test]
fn a_plate_follows_the_height_it_is_drawn_at() {
    let t0 = Instant::now();
    let card = |h: f32| {
        view::col(Key::named("root")).child(
            view::col(Key::named("card"))
                .fill(Role::Card)
                .radius(20.0)
                .size(100.0, h)
                .eases_height()
                .glass_plate(),
        )
    };
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(card(100.0), t0);
    tree.layout_measured((200.0, 200.0), measure);
    tree.apply(card(40.0), t0);
    tree.layout_measured((200.0, 200.0), measure);
    let at = t0 + std::time::Duration::from_millis(1);
    let drawn = tree.plates(at)[0].0.h;
    assert!(drawn > 40.0 && drawn <= 100.0, "still shrinking: {drawn}");
    let done = t0 + std::time::Duration::from_secs(5);
    assert_eq!(tree.plates(done)[0].0.h, 40.0);
}

#[test]
fn a_plate_drawn_at_no_opacity_is_left_out() {
    let mut tree =
        laid_out(view::col(Key::named("root")).child(plate("a", 100.0, 40.0).opacity_now(0.0)));
    assert!(tree.plates(NOW.get()).is_empty());
    tree.set_plate_edge(Some(celestina_paint::Color(1, 2, 3, 1.0)));
    assert!(tree.plate_edge().is_some());
}
