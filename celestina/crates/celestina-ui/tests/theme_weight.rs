//! A theme with another text weight shapes every text again; one with the same weight does not.

use std::{cell::Cell, time::Instant};

use celestina_paint::{MaterialStyle, Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key, Tree};

#[test]
fn a_new_text_weight_measures_the_text_again() {
    let measured = Cell::new(0_u32);
    let measure = |s: &str, _: &TextStyle, _: Option<f32>| {
        measured.set(measured.get() + 1);
        (7.0 * s.chars().count() as f32, 16.0)
    };
    let style = TextStyle {
        size: 13.0,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let mut tree = Tree::new(false, &Theme::dark());
    let root = || view::col(Key::named("root")).child(view::text(Key::named("t"), "hello", style));
    tree.apply(root(), Instant::now());
    tree.layout_measured((200.0, 100.0), measure);
    let first = measured.get();
    assert!(first > 0);
    tree.set_theme(&Theme::dark());
    tree.layout_measured((200.0, 100.0), measure);
    assert_eq!(
        measured.get(),
        first,
        "the same weight shapes nothing again"
    );
    let heavier = MaterialStyle {
        text_weight: 600,
        ..MaterialStyle::default()
    };
    tree.set_theme(&Theme::with_material(&heavier));
    tree.layout_measured((200.0, 100.0), measure);
    assert!(
        measured.get() > first,
        "a new weight measures the text again"
    );
}
