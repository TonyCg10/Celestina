//! The animated icons' tests: they move with the clock and stand still when idle or under reduced motion.
use celestina_paint::Role;
use celestina_ui::{Key, ViewKind};

use crate::controls::testing::{Bench, Stage};
use celestina_app_kit::animated::{equalizer, pulsing_dot, ringing_bell, ringing_phone};

fn key() -> Key {
    Key::named("moving")
}

fn shapes(bench: &Bench<Stage>) -> String {
    match &bench.view_of(key()).expect("the icon shows").kind {
        ViewKind::Draw { parts, .. } => format!("{parts:?}"),
        other => panic!("not a drawing: {other:?}"),
    }
}

#[test]
fn a_ringing_bell_moves_and_an_idle_one_does_not() {
    let mut ringing = Bench::new(Stage::new(|cx| {
        ringing_bell(key(), 18.0, Role::TextHi, true, cx)
    }));
    let start = shapes(&ringing);
    assert!(ringing.is_animating());
    ringing.advance(160);
    assert_ne!(shapes(&ringing), start);

    let mut idle = Bench::new(Stage::new(|cx| {
        ringing_bell(key(), 18.0, Role::TextHi, false, cx)
    }));
    let still = shapes(&idle);
    assert!(!idle.is_animating());
    idle.advance(160);
    assert_eq!(shapes(&idle), still);
}

#[test]
fn a_ringing_handset_moves() {
    let mut bench = Bench::new(Stage::new(|cx| {
        ringing_phone(key(), 24.0, Role::TextHi, true, cx)
    }));
    let start = shapes(&bench);
    bench.advance(160);
    assert_ne!(shapes(&bench), start);
}

#[test]
fn the_equalizer_beats_while_playing_and_lies_flat_while_not() {
    let mut playing = Bench::new(Stage::new(|cx| equalizer(key(), Role::Success, true, cx)));
    let start = shapes(&playing);
    assert!(playing.is_animating());
    playing.advance(225);
    assert_ne!(shapes(&playing), start);

    let mut paused = Bench::new(Stage::new(|cx| equalizer(key(), Role::Success, false, cx)));
    let flat = shapes(&paused);
    assert!(!paused.is_animating());
    paused.advance(225);
    assert_eq!(shapes(&paused), flat);
}

#[test]
fn the_pulsing_dot_dims_and_comes_back() {
    let mut bench = Bench::new(Stage::new(|cx| pulsing_dot(key(), 8.0, Role::Success, cx)));
    let opacity = |bench: &Bench<Stage>| bench.view_of(key()).expect("the dot shows").opacity;
    assert!((opacity(&bench) - 1.0).abs() < 1e-3);
    bench.advance(700);
    assert!(opacity(&bench) < 0.4);
    assert!(bench.is_animating());
}

#[test]
fn every_moving_icon_stops_under_reduced_motion() {
    let stages: [fn() -> Stage; 4] = [
        || Stage::new(|cx| ringing_bell(key(), 18.0, Role::TextHi, true, cx)),
        || Stage::new(|cx| ringing_phone(key(), 24.0, Role::TextHi, true, cx)),
        || Stage::new(|cx| equalizer(key(), Role::Success, true, cx)),
        || Stage::new(|cx| pulsing_dot(key(), 8.0, Role::Success, cx)),
    ];
    for stage in stages {
        let mut bench = Bench::reduced(stage());
        assert!(!bench.is_animating());
        bench.advance(300);
        assert!(!bench.is_animating());
    }
}
