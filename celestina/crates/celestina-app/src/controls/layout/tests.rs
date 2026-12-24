use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{opacity, radius, spacing};
use celestina_ui::{view, Key, UiEvent, ViewKind};

use super::*;
use crate::controls::testing::{Bench, Stage, XKB_KEY_RETURN, XKB_KEY_SPACE};

fn key() -> Key {
    Key::named("row")
}

fn label(text: &str) -> View {
    view::text(
        Key::named("text"),
        text,
        celestina_paint::TextStyle {
            size: 13.0,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        },
    )
}

fn row_stage(state: RowState) -> Stage {
    Stage::new(move |cx| row(key(), vec![label("Wi-Fi")], state, cx))
}

#[test]
fn section_label_is_the_faint_upper_case_mini_text() {
    let stage = || Stage::new(|cx| section_label(Key::named("label"), "Network", cx));
    // The window's mini size at text scale 1 and at 1.3.
    for (mut bench, size) in [(Bench::new(stage()), 11.0), (Bench::larger(stage()), 14.0)] {
        bench.frame();
        let text = &bench.view().children[0];
        match &text.kind {
            ViewKind::Text { text, style, .. } => {
                assert_eq!(text, "NETWORK");
                assert_eq!(
                    (style.role, style.weight, style.size),
                    (Role::TextFaint, Weight::Label, size)
                );
            }
            other => panic!("not text: {other:?}"),
        }
        // The text itself starts at the inset: a text's own padding would
        // not move it.
        assert_eq!(bench.rect(text.key).x, 16.0);
    }
}

#[test]
fn two_section_labels_and_two_cards_keep_distinct_keys() {
    let bench = Bench::new(Stage::new(|cx| {
        view::col(Key::named("root"))
            .child(section_label(Key::named("label-one"), "One", cx))
            .child(section_label(Key::named("label-two"), "Two", cx))
            .child(card(
                Key::named("card-a"),
                vec![label("a").into_keyed("a")],
                cx,
            ))
            .child(card(
                Key::named("card-b"),
                vec![label("b").into_keyed("b")],
                cx,
            ))
    }));
    let keys: Vec<Key> = bench.view().children.iter().map(|c| c.key).collect();
    for (i, a) in keys.iter().enumerate() {
        for b in &keys[i + 1..] {
            assert_ne!(a, b);
        }
    }
}

#[test]
fn two_section_labels_with_one_text_and_distinct_keys_do_not_collide() {
    let bench = Bench::new(Stage::new(|cx| {
        view::col(Key::named("root"))
            .child(section_label(Key::named("first"), "Networks", cx))
            .child(section_label(Key::named("second"), "Networks", cx))
    }));
    let labels = &bench.view().children;
    assert_eq!(labels.len(), 2);
    assert_ne!(labels[0].key, labels[1].key);
    assert_ne!(labels[0].children[0].key, labels[1].children[0].key);
    assert_ne!(bench.rect(labels[0].key), bench.rect(labels[1].key));
}

trait Keyed {
    fn into_keyed(self, name: &str) -> View;
}

impl Keyed for View {
    fn into_keyed(mut self, name: &str) -> View {
        self.key = Key::named(name);
        self
    }
}

#[test]
fn card_is_a_level_one_surface_with_its_hairline() {
    for mut bench in [
        Bench::new(Stage::new(|cx| {
            card(Key::named("card"), vec![label("a")], cx)
        })),
        Bench::larger(Stage::new(|cx| {
            card(Key::named("card"), vec![label("a")], cx)
        })),
    ] {
        bench.frame();
        let view = bench.view();
        // It shrinks with the rows of a list that slide up.
        assert!(view.eases_height);
        assert!(view.glass_plate, "the compositor blurs behind a card");
        assert!(matches!(
            view.kind,
            ViewKind::Box { fill: Some(Role::Card), radius: r, .. } if r == radius::LG
        ));
        let id = bench.tree().node_by_key(view.key).expect("the card");
        assert_eq!(bench.tree().box_hairline(id), Some(Role::HairlineCard));
        assert_eq!(view.style.flex_direction, taffy::FlexDirection::Column);
        assert!(!view.interactive && !view.focusable);
        let rect = bench.rect(view.key);
        let inside = bench.rect(Key::named("text"));
        assert_eq!(inside.x - rect.x, spacing::CARD_INSET);
        assert_eq!(inside.y - rect.y, spacing::CARD_INSET);
    }
}

#[test]
fn row_has_the_token_height() {
    for mut bench in [
        Bench::new(row_stage(RowState::Control)),
        Bench::larger(row_stage(RowState::Control)),
    ] {
        bench.frame();
        let rect = bench.rect(key());
        assert_eq!(rect.h, spacing::ROW_HEIGHT);
        let text = bench.rect(Key::named("text"));
        assert_eq!(text.x - rect.x, spacing::SM);
        assert!((text.y + text.h / 2.0 - (rect.y + rect.h / 2.0)).abs() < 0.01);
    }
}

#[test]
fn a_row_is_taller_when_its_content_is() {
    let bench = Bench::new(Stage::new(|cx| {
        row(key(), vec![label("a").height(80.0)], RowState::Control, cx)
    }));
    assert_eq!(bench.rect(key()).h, 80.0);
}

#[test]
fn row_reports_hover_and_press() {
    let mut bench = Bench::new(row_stage(RowState::Control));
    let id = bench.tree().node_by_key(key()).expect("the row");
    assert_eq!(bench.tree().box_roles(id), (None, None));
    bench.hover(key());
    assert_eq!(bench.tree().box_roles(id), (Some(Role::RowHover), None));
    bench.press(key());
    assert_eq!(bench.tree().box_roles(id), (Some(Role::RowPressed), None));
    bench.release(key());
    assert!(bench.events().contains(&UiEvent::Click(key())));
    assert_eq!(bench.tree().box_hairline(id), None, "a row has no hairline");
}

#[test]
fn row_is_reachable_and_activated_from_the_keyboard() {
    let mut bench = Bench::new(row_stage(RowState::Control));
    bench.tab();
    assert_eq!(bench.focused(), Some(key()));
    bench.key(XKB_KEY_RETURN);
    bench.key(XKB_KEY_SPACE);
    assert_eq!(
        bench.events(),
        [UiEvent::Activate(key()), UiEvent::Activate(key())]
    );
}

#[test]
fn row_disabled_takes_no_input_and_no_focus() {
    let mut bench = Bench::new(row_stage(RowState::Disabled));
    let view = bench.view_of(key()).expect("the row");
    assert!(!view.interactive && !view.focusable);
    assert_eq!(view.opacity, opacity::DISABLED_CONTENT);
    bench.hover(key());
    bench.click(key());
    bench.tab();
    bench.key(XKB_KEY_RETURN);
    assert!(bench.events().is_empty());
    assert_eq!(bench.focused(), None);
    let id = bench.tree().node_by_key(key()).expect("the row");
    assert_eq!(bench.tree().box_roles(id), (None, None));
}

#[test]
fn row_does_not_animate_under_reduced_motion() {
    let mut bench = Bench::reduced(row_stage(RowState::Control));
    bench.hover(key());
    bench.press(key());
    bench.leave();
    assert!(!bench.is_animating());
}

#[test]
fn section_label_sits_at_the_row_text() {
    let mut bench = Bench::new(Stage::new(|cx| {
        section_label(Key::named("label"), "Net", cx)
    }));
    bench.frame();
    let label = bench.view();
    assert_eq!(
        label.style.padding.left,
        taffy::LengthPercentage::length(16.0)
    );
    assert_eq!(
        label.style.padding.bottom,
        taffy::LengthPercentage::length(8.0)
    );
    let ViewKind::Text { style, .. } = &label.children[0].kind else {
        panic!("not text");
    };
    assert_eq!(style.weight, Weight::Label);
}

#[test]
fn section_spaces_24_from_the_previous() {
    let mut bench = Bench::new(Stage::new(|cx| {
        view::col(Key::named("root"))
            .child(first_section(
                Key::named("a"),
                "A",
                card(Key::named("card-a"), vec![label("a")], cx),
                cx,
            ))
            .child(section(
                Key::named("b"),
                "B",
                card(Key::named("card-b"), vec![label("b")], cx),
                cx,
            ))
    }));
    bench.frame();
    let (a, b) = (bench.rect(Key::named("a")), bench.rect(Key::named("b")));
    assert_eq!(
        a.y,
        bench.rect(Key::named("root")).y,
        "the first has no gap"
    );
    assert_eq!(b.y - (a.y + a.h), 24.0);
}

#[test]
fn static_row_is_full_ink_and_not_focusable() {
    let mut bench = Bench::new(row_stage(RowState::Static));
    let view = bench.view_of(key()).expect("the row");
    assert!(!view.interactive && !view.focusable);
    assert_eq!(view.opacity, 1.0);
    bench.tab();
    assert_eq!(bench.focused(), None);
}

#[test]
fn disabled_row_is_dimmed() {
    let bench = Bench::new(row_stage(RowState::Disabled));
    assert_eq!(
        bench.view_of(key()).expect("the row").opacity,
        opacity::DISABLED_CONTENT
    );
}

#[test]
fn row_grows_with_larger_text() {
    let mut bench = Bench::larger(Stage::new(|cx| {
        row(
            key(),
            vec![view::col(Key::named("two"))
                .children([label("one").height(26.0), label("two").height(26.0)])],
            RowState::Control,
            cx,
        )
    }));
    bench.frame();
    assert!(bench.rect(key()).h >= 52.0);
}
