use celestina_paint::Seg;
use celestina_settings::{AnimationSpeed, Appearance};
use celestina_tokens::{icon, motion};
use celestina_ui::{DrawShape, Key, ViewKind};

use super::spinner;
use crate::controls::testing::{Bench, Stage};

fn key() -> Key {
    Key::named("busy")
}

fn stage() -> Stage {
    Stage::new(|cx| spinner(key(), cx))
}

fn shapes(bench: &Bench<Stage>) -> String {
    match &bench.view_of(key()).expect("the spinner shows").kind {
        ViewKind::Draw { parts, .. } => format!("{parts:?}"),
        other => panic!("not a drawing: {other:?}"),
    }
}

#[test]
fn spinner_has_the_token_size() {
    for bench in [Bench::new(stage()), Bench::larger(stage())] {
        let rect = bench.rect(key());
        assert_eq!((rect.w, rect.h), (icon::MD, icon::MD));
    }
}

#[test]
fn spinner_takes_no_input_and_no_focus() {
    let mut bench = Bench::new(stage());
    bench.hover(key());
    bench.click(key());
    bench.tab();
    assert_eq!(bench.focused(), None);
    assert!(bench.events().is_empty());
}

#[test]
fn spinner_turns_while_it_shows_and_keeps_frames_coming() {
    let mut bench = Bench::new(stage());
    let start = shapes(&bench);
    assert!(bench.is_animating());
    bench.advance(100);
    assert_ne!(shapes(&bench), start);
    assert!(bench.is_animating());
}

/// Where the first stroke of the spinner starts.
fn first_point(bench: &Bench<Stage>) -> (f32, f32) {
    match &bench.view_of(key()).expect("the spinner shows").kind {
        ViewKind::Draw { parts, .. } => match &parts[0].shape {
            DrawShape::Line { path, .. } => match path.segs()[0] {
                Seg::Move(x, y) => (x, y),
                other => panic!("a stroke starts with a move, not {other:?}"),
            },
            other => panic!("not a line: {other:?}"),
        },
        other => panic!("not a drawing: {other:?}"),
    }
}

#[test]
fn spinner_makes_half_a_turn_per_period_at_constant_speed() {
    let mut bench = Bench::new(stage());
    let centre = icon::MD / 2.0;
    let start = first_point(&bench);
    let radius = (start.0 - centre).hypot(start.1 - centre);
    let angle = |p: (f32, f32)| (p.1 - centre).atan2(p.0 - centre).to_degrees();
    let mut last = angle(start);
    // A quarter of the step turns the glyph a quarter of half a turn, each
    // time, clockwise on screen (y down: the angle grows). At the end of the
    // step it starts again from where the glyph, half a turn on, looks the
    // same.
    for _ in 0..3 {
        bench.advance(u64::from(motion::SPINNER_PERIOD_MS) / 4);
        let now = first_point(&bench);
        let turned = (angle(now) - last).rem_euclid(360.0);
        assert!((turned - 45.0).abs() < 0.5, "{turned}");
        assert!(((now.0 - centre).hypot(now.1 - centre) - radius).abs() < 0.01);
        last = angle(now);
    }
}

#[test]
fn spinner_stands_still_under_reduced_motion() {
    let mut bench = Bench::reduced(stage());
    let start = shapes(&bench);
    assert!(!bench.is_animating());
    bench.advance(100);
    bench.advance(300);
    assert_eq!(shapes(&bench), start);
    assert!(!bench.is_animating());
}

#[test]
fn spinner_keeps_turning_when_animations_are_instant() {
    let mut bench = Bench::with(
        stage(),
        Appearance {
            animation_speed: AnimationSpeed::Instant,
            ..Appearance::default()
        },
    );
    let start = shapes(&bench);
    bench.advance(u64::from(motion::SPINNER_PERIOD_MS) / 4);
    assert_ne!(shapes(&bench), start);
}
