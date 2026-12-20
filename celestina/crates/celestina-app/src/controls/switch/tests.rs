//! The icon switch's tests: its plate and icon by state, the keyboard and the disabled look.
use celestina_paint::Role;
use celestina_tokens::generated::{control, opacity};
use celestina_ui::{Key, UiEvent, ViewKind};

use super::*;
use crate::controls::testing::{Bench, Stage, XKB_KEY_RETURN};

fn key() -> Key {
    Key::named("switch")
}

fn stage(on: bool, enabled: bool) -> Stage {
    Stage::new(move |cx| icon_switch(key(), "copy", Label::new("Copies"), on, enabled, cx))
}

/// The fill of the switch's plate.
fn fill_of(bench: &Bench<Stage>) -> Option<Role> {
    match &bench.view().kind {
        ViewKind::Box { fill, .. } => *fill,
        other => panic!("not a box: {other:?}"),
    }
}

/// The ink of the switch's icon.
fn icon_ink(bench: &Bench<Stage>) -> Role {
    match &bench.view_of(Key::named("icon")).expect("the icon").kind {
        ViewKind::Icon { tint, .. } => tint.expect("a tinted icon"),
        other => panic!("not an icon: {other:?}"),
    }
}

#[test]
fn icon_switch_on_draws_the_selected_plate_and_accent_icon() {
    let bench = Bench::new(stage(true, true));
    assert_eq!(fill_of(&bench), Some(Role::SurfaceSelected));
    assert_eq!(icon_ink(&bench), Role::AccentLink);
    let rect = bench.rect(key());
    assert_eq!(
        (rect.w, rect.h),
        (control::ICON_BUTTON_SIZE, control::ICON_BUTTON_SIZE)
    );
}

#[test]
fn icon_switch_off_draws_the_low_icon() {
    let bench = Bench::new(stage(false, true));
    assert_eq!(fill_of(&bench), None);
    assert_eq!(icon_ink(&bench), Role::TextLo);
}

#[test]
fn icon_switch_activates_from_the_keyboard() {
    let mut bench = Bench::new(stage(false, true));
    bench.tab();
    assert_eq!(bench.focused(), Some(key()));
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.events(), [UiEvent::Activate(key())]);
}

#[test]
fn a_disabled_icon_switch_is_dimmed_hover_only_and_carries_its_label() {
    let mut bench = Bench::new(stage(true, false));
    assert_eq!(bench.view().opacity, opacity::DISABLED);
    assert!(bench.view().hover_only && !bench.view().interactive);
    bench.click(key());
    bench.tab();
    assert!(
        bench
            .events()
            .iter()
            .all(|ev| matches!(ev, UiEvent::HoverChanged(..))),
        "a hover is all a disabled control answers"
    );
    assert_eq!(bench.focused(), None);
    assert_eq!(
        bench.tree().label_of(key()).map(|l| l.as_str()),
        Some("Copies")
    );
}

#[test]
fn the_plate_glides_in_and_out_over_100_ms() {
    use std::{cell::Cell, rc::Rc};
    let on = Rc::new(Cell::new(false));
    let shared = Rc::clone(&on);
    let mut bench = Bench::new(Stage::new(move |cx| {
        icon_switch(key(), "copy", Label::new("Copies"), shared.get(), true, cx)
    }));
    let plate = |bench: &Bench<Stage>| bench.view_of(Key::named("plate")).map(|v| v.opacity);
    assert_eq!((fill_of(&bench), plate(&bench)), (None, None));
    on.set(true);
    bench.advance(0);
    bench.advance(50);
    let half = plate(&bench).expect("the plate on its way");
    assert!(half > 0.0 && half < 1.0, "{half}");
    assert_eq!(fill_of(&bench), None);
    assert_eq!(
        icon_ink(&bench),
        Role::AccentLink,
        "the ink changes at once"
    );
    bench.advance(100);
    assert_eq!(
        (fill_of(&bench), plate(&bench)),
        (Some(Role::SurfaceSelected), None)
    );
    on.set(false);
    bench.advance(0);
    bench.advance(50);
    assert!(plate(&bench).is_some_and(|o| o > 0.0 && o < 1.0));
    bench.advance(100);
    assert_eq!((fill_of(&bench), plate(&bench)), (None, None));
}

#[test]
fn the_plate_steps_under_reduced_motion() {
    use std::{cell::Cell, rc::Rc};
    let on = Rc::new(Cell::new(false));
    let shared = Rc::clone(&on);
    let mut bench = Bench::reduced(Stage::new(move |cx| {
        icon_switch(key(), "copy", Label::new("Copies"), shared.get(), true, cx)
    }));
    on.set(true);
    bench.advance(0);
    assert_eq!(fill_of(&bench), Some(Role::SurfaceSelected));
}
