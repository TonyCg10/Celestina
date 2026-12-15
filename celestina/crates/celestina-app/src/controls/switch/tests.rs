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
