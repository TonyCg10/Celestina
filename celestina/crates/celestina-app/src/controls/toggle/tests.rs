use std::{cell::Cell, rc::Rc};

use celestina_paint::{Role, Seg, ShapePath};
use celestina_tokens::generated::{control, icon, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, UiEvent, View, ViewKind};

use super::*;
use crate::controls::testing::{Bench, Stage, XKB_KEY_RETURN, XKB_KEY_SPACE};

fn key() -> Key {
    Key::named("toggle")
}

const GLYPHS: [ToggleGlyph; 5] = [
    ToggleGlyph::Wifi,
    ToggleGlyph::Bluetooth,
    ToggleGlyph::Bell,
    ToggleGlyph::Speaker,
    ToggleGlyph::Microphone,
];

/// The glyphs the icon toggle drew before the speaker and the microphone
/// joined them (SC2), whose look the bare glyph keeps.
const SC2_GLYPHS: [ToggleGlyph; 3] = [ToggleGlyph::Wifi, ToggleGlyph::Bluetooth, ToggleGlyph::Bell];

/// A stage showing an icon toggle whose state the test holds in `on`.
fn icon_stage(glyph: ToggleGlyph, on: &Rc<Cell<bool>>, enabled: bool) -> Stage {
    let on = Rc::clone(on);
    Stage::new(move |cx| icon_toggle(key(), glyph, Label::new("Toggle"), on.get(), enabled, cx))
}

/// A stage showing a check capsule whose state the test holds in `on`.
fn capsule_stage(on: &Rc<Cell<bool>>, enabled: bool) -> Stage {
    let on = Rc::clone(on);
    Stage::new(move |cx| check_capsule(key(), on.get(), enabled, cx))
}

fn state(on: bool) -> Rc<Cell<bool>> {
    Rc::new(Cell::new(on))
}

/// Turns the control the bench shows on or off, as the app would after its
/// click, and draws the frame that follows.
fn set(bench: &mut Bench<Stage>, on: &Rc<Cell<bool>>, value: bool) {
    on.set(value);
    bench.frame();
}

fn parts(view: &View) -> &[DrawPart] {
    match &view.kind {
        ViewKind::Draw { parts, .. } => parts,
        _ => &[],
    }
}

/// The share of `role` in the colour of `ink`, at its alpha.
fn share_of(ink: Ink, role: Role) -> f32 {
    let from = if ink.role == role { 1.0 - ink.mix } else { 0.0 };
    let to = if ink.toward == role { ink.mix } else { 0.0 };
    (from + to) * ink.alpha
}

/// The inks of the plates the control draws, bottom first.
fn plates(bench: &Bench<Stage>) -> Vec<Ink> {
    parts(bench.view())
        .iter()
        .filter(|part| matches!(part.shape, DrawShape::Plate { .. }))
        .map(|part| part.ink)
        .collect()
}

/// The share of `role` in the plates, the upper ones over the lower.
fn plate(bench: &Bench<Stage>, role: Role) -> f32 {
    plates(bench).iter().fold(0.0, |under, ink| {
        under * (1.0 - ink.alpha) + share_of(*ink, role)
    })
}

/// The ink of the rim the control strokes now, if it shows one.
fn rim(bench: &Bench<Stage>) -> Option<Ink> {
    parts(bench.view()).iter().find_map(|part| {
        let shown = matches!(part.shape, DrawShape::Rim { .. }) && part.ink.alpha > 0.0;
        shown.then_some(part.ink)
    })
}

/// The role most of `ink` is in.
fn main_role(ink: Ink) -> Role {
    if ink.mix < 0.5 {
        ink.role
    } else {
        ink.toward
    }
}

/// The strokes the control draws, in order, with their ink and width.
fn lines(bench: &Bench<Stage>) -> Vec<(ShapePath, Ink, f32)> {
    parts(bench.view())
        .iter()
        .filter_map(|part| match &part.shape {
            DrawShape::Line { path, width } => Some((path.clone(), part.ink, *width)),
            _ => None,
        })
        .collect()
}

/// The length of a path of moves and lines.
fn length(path: &ShapePath) -> f32 {
    let mut at = (0.0, 0.0);
    let mut total = 0.0;
    for seg in path.segs() {
        match *seg {
            Seg::Move(x, y) => at = (x, y),
            Seg::Line(x, y) => {
                total += (x - at.0).hypot(y - at.1);
                at = (x, y);
            }
            Seg::Cubic { to, .. } => at = to,
            Seg::Close => {}
        }
    }
    total
}

/// The lowest y a path reaches at its points.
fn top(path: &ShapePath) -> f32 {
    path.segs()
        .iter()
        .filter_map(|seg| match *seg {
            Seg::Move(_, y) | Seg::Line(_, y) => Some(y),
            Seg::Cubic { to, .. } => Some(to.1),
            Seg::Close => None,
        })
        .fold(f32::MAX, f32::min)
}

fn clicks(bench: &Bench<Stage>) -> usize {
    bench
        .events()
        .iter()
        .filter(|ev| **ev == UiEvent::Click(key()))
        .count()
}

/// The Wi-Fi arcs as drawn now, from the inside out: their ink and the top
/// of each.
fn arcs(bench: &Bench<Stage>) -> Vec<(Ink, f32)> {
    lines(bench)
        .iter()
        .skip(1)
        .map(|(path, ink, _)| (*ink, top(path)))
        .collect()
}

/// The arcs' tops when every arc rests on.
fn arc_tops_on() -> Vec<f32> {
    let bench = Bench::new(icon_stage(ToggleGlyph::Wifi, &state(true), true));
    arcs(&bench).iter().map(|(_, top)| *top).collect()
}

// --- the icon toggle -----------------------------------------------------

#[test]
fn icon_toggle_has_the_token_size() {
    for glyph in GLYPHS {
        for mut bench in [
            Bench::new(icon_stage(glyph, &state(false), true)),
            Bench::larger(icon_stage(glyph, &state(true), true)),
        ] {
            bench.frame();
            let rect = bench.rect(key());
            let side = control::ICON_TOGGLE_SIZE;
            assert_eq!((rect.w, rect.h), (side, side), "{glyph:?}");
        }
    }
}

#[test]
fn the_icon_toggle_shows_no_plate_at_rest() {
    for glyph in GLYPHS {
        for on in [false, true] {
            let bench = Bench::new(icon_stage(glyph, &state(on), true));
            assert_eq!(plates(&bench).len(), 1, "{glyph:?}");
            assert_eq!(plates(&bench)[0].alpha, 0.0, "{glyph:?} on: {on}");
        }
    }
}

#[test]
fn icon_toggle_reports_hover_and_press() {
    for glyph in GLYPHS {
        let mut bench = Bench::new(icon_stage(glyph, &state(false), true));
        bench.hover(key());
        assert!(bench.is_animating(), "{glyph:?}");
        bench.advance(150);
        assert_eq!(plate(&bench, Role::SurfaceHover), 1.0, "{glyph:?}");
        bench.press(key());
        bench.advance(150);
        // The preview's toggle keeps its hover plate while held down.
        assert_eq!(plate(&bench, Role::SurfaceHover), 1.0, "{glyph:?}");
        bench.release(key());
        assert_eq!(clicks(&bench), 1, "{glyph:?}");
        bench.leave();
        bench.advance(150);
        assert_eq!(plate(&bench, Role::SurfaceHover), 0.0, "{glyph:?}");
    }
}

#[test]
fn icon_toggle_is_reachable_and_activated_from_the_keyboard() {
    let mut bench = Bench::new(icon_stage(ToggleGlyph::Wifi, &state(false), true));
    assert_eq!(bench.focused(), None);
    bench.tab();
    assert_eq!(bench.focused(), Some(key()));
    let view = bench.view();
    assert!(view.interactive && view.focusable);
    assert!(view.ring_outset > 0.0, "the ring goes around the toggle");
    bench.key(XKB_KEY_RETURN);
    bench.key(XKB_KEY_SPACE);
    assert_eq!(
        bench.events(),
        [UiEvent::Activate(key()), UiEvent::Activate(key())]
    );
}

#[test]
fn icon_toggle_disabled_takes_no_input_and_no_focus() {
    for glyph in GLYPHS {
        let mut bench = Bench::new(icon_stage(glyph, &state(true), false));
        let view = bench.view();
        assert!(!view.interactive && !view.focusable, "{glyph:?}");
        assert_eq!(view.opacity, opacity::DISABLED, "{glyph:?}");
        bench.hover(key());
        bench.click(key());
        bench.tab();
        bench.key(XKB_KEY_RETURN);
        assert!(
            bench
                .events()
                .iter()
                .all(|ev| matches!(ev, UiEvent::HoverChanged(..))),
            "{glyph:?}"
        );
        assert_eq!(bench.focused(), None, "{glyph:?}");
        bench.advance(150);
        assert_eq!(plate(&bench, Role::SurfaceHover), 0.0, "{glyph:?}");
    }
}

#[test]
fn icon_toggle_does_not_animate_under_reduced_motion() {
    for glyph in GLYPHS {
        let on = state(false);
        let mut bench = Bench::reduced(icon_stage(glyph, &on, true));
        set(&mut bench, &on, true);
        assert!(!bench.is_animating(), "{glyph:?} turned on");
        // The bell also dims while on; its colour is what is read here.
        let glyph_ink = lines(&bench)[0].1.alpha(1.0);
        assert_eq!(share_of(glyph_ink, Role::AccentLink), 1.0, "{glyph:?}");
        set(&mut bench, &on, false);
        assert!(!bench.is_animating(), "{glyph:?} turned off");
        bench.hover(key());
        assert!(!bench.is_animating(), "{glyph:?} hovered");
        assert_eq!(plate(&bench, Role::SurfaceHover), 1.0, "{glyph:?}");
    }
}

#[test]
fn the_icon_toggle_glyph_turns_from_text_to_the_link_accent() {
    for glyph in GLYPHS {
        let on = state(false);
        let mut bench = Bench::new(icon_stage(glyph, &on, true));
        let (_, ink, width) = lines(&bench)[0].clone();
        assert_eq!(share_of(ink.alpha(1.0), Role::TextHi), 1.0, "{glyph:?}");
        // 2.5 grid units of a 20 px glyph.
        assert!((width - 2.5 * 20.0 / 24.0).abs() < 1e-4, "{width}");
        set(&mut bench, &on, true);
        bench.advance(100);
        let half = lines(&bench)[0].1;
        assert!((half.mix - 0.5).abs() < 0.05, "{glyph:?}: {half:?}");
        bench.advance(110);
        let lit = lines(&bench)[0].1.alpha(1.0);
        assert_eq!(share_of(lit, Role::AccentLink), 1.0, "{glyph:?}");
    }
}

#[test]
fn the_wifi_glyph_draws_its_dot_and_dims_and_lowers_its_arcs_when_off() {
    let on_tops = arc_tops_on();
    let bench = Bench::new(icon_stage(ToggleGlyph::Wifi, &state(false), true));
    let all = lines(&bench);
    assert_eq!(all.len(), 4, "the dot and three arcs");
    assert_eq!(all[0].1.alpha, 1.0, "the dot stays whole");
    let scale = 20.0 / 24.0;
    for (i, (ink, top)) in arcs(&bench).iter().enumerate() {
        assert!((ink.alpha - 0.2).abs() < 1e-4, "arc {i}: {ink:?}");
        assert!((top - on_tops[i] - 2.0 * scale).abs() < 1e-3, "arc {i}");
    }
    let bench = Bench::new(icon_stage(ToggleGlyph::Wifi, &state(true), true));
    for (i, (ink, _)) in arcs(&bench).iter().enumerate() {
        assert_eq!(ink.alpha, 1.0, "arc {i}");
    }
}

#[test]
fn the_wifi_arcs_rise_from_the_inside_out_when_it_turns_on() {
    let on_tops = arc_tops_on();
    let on = state(false);
    let mut bench = Bench::new(icon_stage(ToggleGlyph::Wifi, &on, true));
    let off = arcs(&bench);
    set(&mut bench, &on, true);
    // Past the middle arc's delay (80 ms), before the outer one's (160 ms).
    bench.advance(120);
    let now = arcs(&bench);
    assert!(now[0].0.alpha > off[0].0.alpha, "the inner arc brightens");
    assert!(now[0].1 < off[0].1, "the inner arc rises");
    assert!(now[1].0.alpha > off[1].0.alpha, "the middle arc started");
    let (outer, outer_off) = (now[2], off[2]);
    assert_eq!(
        (outer.0.alpha, outer.1),
        (outer_off.0.alpha, outer_off.1),
        "the outer arc has not moved yet"
    );
    // The inner arc's fade (180 ms) is over before its rise (300 ms).
    bench.advance(80);
    let now = arcs(&bench);
    assert_eq!(now[0].0.alpha, 1.0);
    assert!(now[0].1 > on_tops[0], "the inner arc still rises");
    assert!(now[2].0.alpha > off[2].0.alpha, "the outer arc started");
    assert!(bench.is_animating());
    // The outer arc lands 160 + 300 ms after the change.
    bench.advance(260);
    for (i, (ink, top)) in arcs(&bench).iter().enumerate() {
        assert_eq!(ink.alpha, 1.0, "arc {i}");
        assert!((top - on_tops[i]).abs() < 1e-3, "arc {i}");
    }
    assert!(!bench.is_animating());
}

#[test]
fn the_wifi_arcs_fall_together_when_it_turns_off() {
    let on = state(true);
    let mut bench = Bench::new(icon_stage(ToggleGlyph::Wifi, &on, true));
    set(&mut bench, &on, false);
    bench.advance(50);
    let now = arcs(&bench);
    for (i, (ink, _)) in now.iter().enumerate() {
        assert!(ink.alpha < 1.0, "arc {i} fades at once");
        assert!((ink.alpha - now[0].0.alpha).abs() < 1e-4, "arc {i}");
    }
    // All three land with the rise, 300 ms after the change.
    bench.advance(260);
    assert!(!bench.is_animating());
    for (i, (ink, _)) in arcs(&bench).iter().enumerate() {
        assert!((ink.alpha - 0.2).abs() < 1e-4, "arc {i}");
    }
}

#[test]
fn the_bluetooth_rune_dims_and_its_slash_is_drawn_when_it_turns_off() {
    let on = state(true);
    let mut bench = Bench::new(icon_stage(ToggleGlyph::Bluetooth, &on, true));
    let all = lines(&bench);
    assert_eq!(all.len(), 1, "on: the rune alone");
    assert_eq!(all[0].1.alpha, 1.0);
    set(&mut bench, &on, false);
    bench.advance(100);
    let all = lines(&bench);
    assert_eq!(all.len(), 2, "the slash is on its way");
    let rune = all[0].1.alpha;
    assert!((rune - 0.75).abs() < 0.02, "half way to .5: {rune}");
    // The whole slash is 18√2 grid units of a 20 px glyph.
    let whole = 18.0 * 2.0_f32.sqrt() * 20.0 / 24.0;
    let part = length(&all[1].0);
    assert!(part > 0.0 && part < whole - 1.0, "{part} of {whole}");
    bench.advance(100);
    assert!((lines(&bench)[0].1.alpha - 0.5).abs() < 1e-4, "dimmed");
    assert!(bench.is_animating(), "the slash is still being drawn");
    bench.advance(110);
    let all = lines(&bench);
    assert!((length(&all[1].0) - whole).abs() < 0.01);
    assert!(!bench.is_animating());
    // Turned on again, the slash is taken back the same way.
    set(&mut bench, &on, true);
    bench.advance(150);
    let all = lines(&bench);
    assert_eq!(all.len(), 2);
    assert!(length(&all[1].0) < whole - 1.0);
    bench.advance(160);
    assert_eq!(lines(&bench).len(), 1, "the slash is gone");
}

// --- the check capsule ---------------------------------------------------

#[test]
fn check_capsule_has_the_token_size() {
    for on in [false, true] {
        for mut bench in [
            Bench::new(capsule_stage(&state(on), true)),
            Bench::larger(capsule_stage(&state(on), true)),
        ] {
            bench.frame();
            let rect = bench.rect(key());
            assert_eq!(
                (rect.w, rect.h),
                (control::CHECK_CAPSULE_WIDTH, control::CHECK_CAPSULE_HEIGHT)
            );
        }
    }
}

#[test]
fn the_check_capsule_on_and_off_differ() {
    let off = Bench::new(capsule_stage(&state(false), true));
    assert_eq!(plate(&off, Role::ControlFill), 1.0);
    assert_eq!(plate(&off, Role::Accent), 0.0);
    assert_eq!(rim(&off).map(main_role), Some(Role::HairlineControlStrong));
    assert!(lines(&off).is_empty(), "no check when off");
    let on = Bench::new(capsule_stage(&state(true), true));
    assert_eq!(plate(&on, Role::Accent), 1.0);
    assert_eq!(plate(&on, Role::ControlFill), 0.0);
    assert_eq!(rim(&on), None, "no hairline when on");
    let check = lines(&on);
    assert_eq!(check.len(), 1);
    let (path, ink, width) = &check[0];
    assert_eq!(share_of(*ink, Role::AccentInk), 1.0);
    // 3 grid units of a 16 px glyph; both legs whole (16√2 grid units).
    assert!((width - 2.0).abs() < 1e-4, "{width}");
    let whole = 16.0 * 2.0_f32.sqrt() * 16.0 / 24.0;
    assert!((length(path) - whole).abs() < 0.01);
}

#[test]
fn check_capsule_reports_hover_and_press() {
    for value in [false, true] {
        let (rest, hover) = if value {
            (Role::Accent, Role::AccentHover)
        } else {
            (Role::ControlFill, Role::ControlHover)
        };
        let mut bench = Bench::new(capsule_stage(&state(value), true));
        bench.hover(key());
        assert!(bench.is_animating());
        // The fill changes over the normal step.
        bench.advance(100);
        let half = plate(&bench, hover);
        assert!((half - 0.5).abs() < 0.05, "on {value}: {half}");
        bench.advance(110);
        assert_eq!(plate(&bench, hover), 1.0, "on {value}");
        assert_eq!(plate(&bench, rest), 0.0, "on {value}");
        bench.press(key());
        bench.advance(250);
        assert_eq!(plate(&bench, hover), 1.0, "on {value}: held down");
        bench.release(key());
        assert_eq!(clicks(&bench), 1, "on {value}");
    }
}

#[test]
fn the_check_capsule_keeps_its_strong_edge_when_pressed() {
    let mut bench = Bench::new(capsule_stage(&state(false), true));
    bench.hover(key());
    bench.advance(150);
    let edge = rim(&bench).map(|ink| (main_role(ink), ink.alpha));
    assert_eq!(edge, Some((Role::HairlineControlStrongHover, 1.0)));
    bench.press(key());
    bench.advance(150);
    let edge = rim(&bench).map(|ink| (main_role(ink), ink.alpha));
    assert_eq!(edge, Some((Role::HairlineControlStrongHover, 1.0)));
}

#[test]
fn check_capsule_is_reachable_and_activated_from_the_keyboard() {
    let mut bench = Bench::new(capsule_stage(&state(false), true));
    bench.tab();
    assert_eq!(bench.focused(), Some(key()));
    let view = bench.view();
    assert!(view.interactive && view.focusable);
    assert!(view.ring_outset > 0.0, "the ring goes around the capsule");
    bench.key(XKB_KEY_SPACE);
    assert_eq!(bench.events(), [UiEvent::Activate(key())]);
}

#[test]
fn check_capsule_disabled_takes_no_input_and_no_focus() {
    for value in [false, true] {
        let mut bench = Bench::new(capsule_stage(&state(value), false));
        let view = bench.view();
        assert!(!view.interactive && !view.focusable);
        assert_eq!(view.opacity, opacity::DISABLED);
        bench.hover(key());
        bench.click(key());
        bench.tab();
        bench.key(XKB_KEY_RETURN);
        assert!(bench.events().is_empty());
        assert_eq!(bench.focused(), None);
        bench.advance(250);
        assert_eq!(plate(&bench, Role::ControlHover), 0.0);
        assert_eq!(plate(&bench, Role::AccentHover), 0.0);
    }
}

#[test]
fn check_capsule_does_not_animate_under_reduced_motion() {
    let on = state(false);
    let mut bench = Bench::reduced(capsule_stage(&on, true));
    set(&mut bench, &on, true);
    assert!(!bench.is_animating());
    assert_eq!(plate(&bench, Role::Accent), 1.0);
    assert_eq!(lines(&bench).len(), 1);
    set(&mut bench, &on, false);
    assert!(!bench.is_animating());
    assert!(lines(&bench).is_empty());
    bench.hover(key());
    assert!(!bench.is_animating());
}

#[test]
fn the_check_is_drawn_on_the_standard_curve_when_it_turns_on() {
    let whole = 16.0 * 2.0_f32.sqrt() * 16.0 / 24.0;
    let on = state(false);
    let mut bench = Bench::new(capsule_stage(&on, true));
    set(&mut bench, &on, true);
    assert!(lines(&bench).is_empty(), "nothing drawn at the change");
    bench.advance(100);
    let early = length(&lines(&bench)[0].0);
    assert!(early > 0.0 && early < whole, "{early}");
    // The normal step is over, the check's .32 s are not.
    bench.advance(110);
    assert!(bench.is_animating());
    let later = length(&lines(&bench)[0].0);
    assert!(later > early, "{later} after {early}");
    bench.advance(120);
    assert!((length(&lines(&bench)[0].0) - whole).abs() < 0.01);
    // The fill took the normal step.
    assert_eq!(plate(&bench, Role::Accent), 1.0);
    assert!(!bench.is_animating());
}

#[test]
fn the_check_is_taken_back_at_constant_speed_when_it_turns_off() {
    let on = state(true);
    let mut bench = Bench::new(capsule_stage(&on, true));
    set(&mut bench, &on, false);
    bench.advance(100);
    // Half of the 24 unit dash left: 12 grid units of a 16 px glyph.
    let half = length(&lines(&bench)[0].0);
    assert!((half - 12.0 * 16.0 / 24.0).abs() < 0.3, "{half}");
    assert!(rim(&bench).is_some(), "the hairline comes back");
    bench.advance(110);
    assert!(lines(&bench).is_empty());
    assert_eq!(plate(&bench, Role::ControlFill), 1.0);
    assert_eq!(
        rim(&bench).map(main_role),
        Some(Role::HairlineControlStrong)
    );
    assert!(!bench.is_animating());
}

// --- the glyph and the capsule mark alone -----------------------------------

fn row_key() -> Key {
    Key::named("row")
}

fn other_key() -> Key {
    Key::named("other")
}

/// A stage showing the bare glyph of `on`.
fn glyph_stage(glyph: ToggleGlyph, on: &Rc<Cell<bool>>) -> Stage {
    let on = Rc::clone(on);
    Stage::new(move |cx| icon_toggle_glyph(key(), glyph, on.get(), icon::MD, cx))
}

/// A column with two rows that take the pointer and `bare` beside them.
fn beside_rows(bare: View) -> View {
    let row = |key| view::row(key).size(80.0, 40.0).interactive();
    view::col(Key::named("form"))
        .child(row(row_key()))
        .child(row(other_key()))
        .child(bare)
}

/// The inks of the plates of the view keyed `key`.
fn plate_inks(bench: &Bench<Stage>, key: Key) -> Vec<Ink> {
    match &bench.view_of(key).expect("the control is drawn").kind {
        ViewKind::Draw { parts, .. } => parts
            .iter()
            .filter(|part| matches!(part.shape, DrawShape::Plate { .. }))
            .map(|part| part.ink)
            .collect(),
        other => panic!("not a drawing: {other:?}"),
    }
}

/// The share of `role` in the plates of the view keyed `key`, the upper over
/// the lower.
fn plate_of(bench: &Bench<Stage>, key: Key, role: Role) -> f32 {
    plate_inks(bench, key).iter().fold(0.0, |under, ink| {
        under * (1.0 - ink.alpha) + share_of(*ink, role)
    })
}

#[test]
fn the_glyph_has_no_plate_no_node_input_and_no_focus() {
    for glyph in GLYPHS {
        let mut bench = Bench::new(glyph_stage(glyph, &state(true)));
        assert!(plates(&bench).is_empty(), "{glyph:?}");
        assert!(!lines(&bench).is_empty(), "{glyph:?}");
        let view = bench.view();
        assert!(!view.interactive && !view.focusable, "{glyph:?}");
        assert_eq!(view.ring_outset, 0.0, "{glyph:?}");
        assert_eq!(view.opacity, 1.0, "{glyph:?}");
        let rect = bench.rect(key());
        assert_eq!((rect.w, rect.h), (icon::MD, icon::MD), "{glyph:?}");
        bench.hover(key());
        bench.click(key());
        bench.tab();
        bench.key(XKB_KEY_RETURN);
        bench.key(XKB_KEY_SPACE);
        assert!(bench.events().is_empty(), "{glyph:?}");
        assert_eq!(bench.focused(), None, "{glyph:?}");
    }
    // The size is the caller's: a bar piece's glyph is 18 px.
    let bench = Bench::new(Stage::new(|cx| {
        icon_toggle_glyph(key(), ToggleGlyph::Wifi, true, icon::SM, cx)
    }));
    assert_eq!(bench.rect(key()).w, icon::SM);
}

#[test]
fn the_glyph_shows_no_hover_of_its_own_or_of_a_row_beside_it() {
    for glyph in GLYPHS {
        let on = state(true);
        let mut bench = Bench::new(Stage::new({
            let on = Rc::clone(&on);
            move |cx| beside_rows(icon_toggle_glyph(key(), glyph, on.get(), icon::MD, cx))
        }));
        assert!(!bench.is_animating(), "{glyph:?} at rest");
        // The pointer over the glyph moves no frame: the plate under a
        // glyph is its owner's. A row's own plate glides to its hover and
        // back, then rests.
        bench.hover(key());
        assert!(!bench.is_animating(), "{glyph:?} hovered");
        for over in [other_key(), row_key()] {
            bench.hover(over);
            bench.advance(200);
            assert!(!bench.is_animating(), "{glyph:?} hovered");
        }
        bench.leave();
        bench.advance(200);
        assert!(!bench.is_animating(), "{glyph:?} left");
        assert!(plate_inks(&bench, key()).is_empty(), "{glyph:?}");
        assert_eq!(clicks(&bench), 0, "{glyph:?}");
    }
}

/// The lowest y the first stroke of the bell reaches: its body's lip, which
/// swings down on the side it tips towards.
fn lip(bench: &Bench<Stage>) -> f32 {
    let (path, _, _) = &lines(bench)[0];
    path.segs()
        .iter()
        .filter_map(|seg| match *seg {
            Seg::Move(_, y) | Seg::Line(_, y) => Some(y),
            Seg::Cubic { to, .. } => Some(to.1),
            Seg::Close => None,
        })
        .fold(f32::MIN, f32::max)
}

#[test]
fn the_bell_tips_dims_and_is_struck_when_on() {
    let whole = 18.0 * 2.0_f32.sqrt() * 20.0 / 24.0;
    let on = state(false);
    let mut bench = Bench::new(glyph_stage(ToggleGlyph::Bell, &on));
    let all = lines(&bench);
    assert_eq!(all.len(), 2, "off: the body and the clapper, no strike");
    assert!(all.iter().all(|(_, ink, _)| ink.alpha == 1.0));
    let rest = lip(&bench);
    set(&mut bench, &on, true);
    // The strike waits 100 ms; the body is already tipping and dimming.
    bench.advance(50);
    assert_eq!(lines(&bench).len(), 2, "no strike yet");
    assert!(lip(&bench) > rest, "the lip swings down on the left");
    assert!(lines(&bench)[0].1.alpha < 1.0, "the body dims");
    bench.advance(100);
    let all = lines(&bench);
    assert_eq!(all.len(), 3, "the strike is on its way");
    assert!(length(&all[2].0) > 0.0 && length(&all[2].0) < whole - 1.0);
    // The opacity is linear over 200 ms: 150 ms in, three quarters of the
    // way from 1 to .5.
    assert!((all[0].1.alpha - 0.625).abs() < 0.02, "{}", all[0].1.alpha);
    assert_eq!(all[0].1.alpha, all[1].1.alpha, "the clapper goes with it");
    bench.advance(400);
    assert!(!bench.is_animating());
    let all = lines(&bench);
    assert!((all[0].1.alpha - 0.5).abs() < 1e-4);
    assert!((length(&all[2].0) - whole).abs() < 0.01, "struck through");
    // 10 degrees about (12, 3): the lip's lower corner (3, 17) lands at 18.35.
    let tipped = 3.0 + (14.0 * 10.0_f32.to_radians().cos() + 9.0 * 10.0_f32.to_radians().sin());
    assert!(
        (lip(&bench) - tipped * 20.0 / 24.0).abs() < 0.05,
        "{}",
        lip(&bench)
    );
    // Turned off, the strike goes at once and the bell rights itself.
    set(&mut bench, &on, false);
    bench.advance(60);
    assert!(
        length(&lines(&bench)[2].0) < whole - 1.0,
        "taken back from now"
    );
    bench.advance(400);
    assert_eq!(lines(&bench).len(), 2);
    assert!((lip(&bench) - rest).abs() < 1e-3);
    assert!(!bench.is_animating());
}

#[test]
fn the_bell_does_not_animate_under_reduced_motion() {
    let whole = 18.0 * 2.0_f32.sqrt() * 20.0 / 24.0;
    let on = state(false);
    let mut bench = Bench::reduced(glyph_stage(ToggleGlyph::Bell, &on));
    let rest = lip(&bench);
    set(&mut bench, &on, true);
    assert!(!bench.is_animating());
    let all = lines(&bench);
    assert_eq!(all.len(), 3);
    assert!((all[0].1.alpha - 0.5).abs() < 1e-4);
    assert!((length(&all[2].0) - whole).abs() < 0.01);
    assert!(lip(&bench) > rest + 0.5, "tipped at once");
    set(&mut bench, &on, false);
    assert!(!bench.is_animating());
    assert_eq!(lines(&bench).len(), 2);
    assert!((lip(&bench) - rest).abs() < 1e-3);
}

#[test]
fn the_check_capsule_mark_takes_no_input() {
    for value in [false, true] {
        let on = state(value);
        let mut bench = Bench::new(Stage::new({
            let on = Rc::clone(&on);
            move |cx| beside_rows(check_capsule_mark(row_key(), key(), on.get(), true, cx))
        }));
        let view = bench.view_of(key()).expect("the mark is drawn");
        assert!(!view.interactive && !view.focusable, "on {value}");
        assert_eq!(view.ring_outset, 0.0, "on {value}");
        assert_eq!(view.opacity, 1.0, "on {value}");
        let rect = bench.rect(key());
        assert_eq!(
            (rect.w, rect.h),
            (control::CHECK_CAPSULE_WIDTH, control::CHECK_CAPSULE_HEIGHT)
        );
        // The mark takes no focus and no click of its own.
        bench.click(key());
        bench.tab();
        assert_ne!(bench.focused(), Some(key()), "on {value}");
        // It takes the hover of the row it mirrors.
        let (rest, hover) = if value {
            (Role::Accent, Role::AccentHover)
        } else {
            (Role::ControlFill, Role::ControlHover)
        };
        bench.hover(other_key());
        bench.advance(250);
        assert_eq!(plate_of(&bench, key(), hover), 0.0, "on {value}: other row");
        bench.hover(row_key());
        bench.advance(250);
        assert_eq!(plate_of(&bench, key(), hover), 1.0, "on {value}");
        assert_eq!(plate_of(&bench, key(), rest), 0.0, "on {value}");
    }
    // Held, it shows at the disabled opacity and ignores the row's hover.
    let mut bench = Bench::new(Stage::new(|cx| {
        beside_rows(check_capsule_mark(row_key(), key(), false, false, cx))
    }));
    assert_eq!(
        bench.view_of(key()).map(|view| view.opacity),
        Some(opacity::DISABLED)
    );
    bench.hover(row_key());
    bench.advance(250);
    assert_eq!(plate_of(&bench, key(), Role::ControlHover), 0.0);
}

// --- the speaker and the microphone ----------------------------------------

/// The scale of a 20 px glyph: px per grid unit.
const MD_SCALE: f32 = 20.0 / 24.0;

/// The least x a path reaches at its points.
fn left(path: &ShapePath) -> f32 {
    path.segs()
        .iter()
        .filter_map(|seg| match *seg {
            Seg::Move(x, _) | Seg::Line(x, _) => Some(x),
            Seg::Cubic { to, .. } => Some(to.0),
            Seg::Close => None,
        })
        .fold(f32::MAX, f32::min)
}

#[test]
fn the_speaker_folds_its_waves_then_draws_the_cross() {
    // Each stroke of the cross is 6√2 grid units, under its 9 unit dash.
    let stroke = 6.0 * 2.0_f32.sqrt() * MD_SCALE;
    let on = state(false);
    let mut bench = Bench::new(glyph_stage(ToggleGlyph::Speaker, &on));
    let all = lines(&bench);
    assert_eq!(all.len(), 3, "unmuted: the body and two waves, no cross");
    assert!(all.iter().all(|(_, ink, _)| ink.alpha == 1.0));
    let rest: Vec<f32> = all.iter().map(|(path, _, _)| left(path)).collect();
    set(&mut bench, &on, true);
    // 50 ms in: the far wave folds at once, the near one waits 70 ms; the
    // first stroke of the cross is drawn at once, the second waits 100 ms.
    bench.advance(50);
    let all = lines(&bench);
    assert_eq!(all.len(), 4, "the first stroke of the cross is on its way");
    assert_eq!(all[0].1.alpha, 1.0, "the body stays whole");
    assert_eq!(all[1].1.alpha, 1.0, "the near wave has not moved yet");
    assert_eq!(left(&all[1].0), rest[1]);
    let far = all[2].1.alpha;
    // Linear over 180 ms: 50 ms in, 1 - 50/180.
    assert!((far - (1.0 - 50.0 / 180.0)).abs() < 0.02, "{far}");
    assert!(left(&all[2].0) < rest[2], "the far wave moves left");
    let first = length(&all[3].0);
    assert!(first > 0.0 && first < stroke - 0.5, "{first} of {stroke}");
    bench.advance(100);
    let all = lines(&bench);
    assert_eq!(all.len(), 5, "the second stroke is on its way");
    assert!(all[1].1.alpha < 1.0, "the near wave folds");
    assert!(left(&all[1].0) < rest[1]);
    assert!(length(&all[4].0) < length(&all[3].0), "the second follows");
    // The near wave lands 70 + 300 ms after the change.
    bench.advance(230);
    assert!(!bench.is_animating());
    let all = lines(&bench);
    assert_eq!(all.len(), 5);
    for (i, wave) in [1, 2].into_iter().enumerate() {
        assert_eq!(all[wave].1.alpha, 0.0, "wave {i} faded out");
        let moved = left(&all[wave].0) - rest[wave];
        assert!((moved + 5.0 * MD_SCALE).abs() < 1e-3, "wave {i}: {moved}");
    }
    for cross in &all[3..] {
        assert!((length(&cross.0) - stroke).abs() < 0.01, "drawn whole");
    }
    // Unmuted, the near wave comes back at once, the far one 80 ms later,
    // and the cross is taken back at once.
    set(&mut bench, &on, false);
    bench.advance(50);
    let all = lines(&bench);
    assert!(all[1].1.alpha > 0.0, "the near wave comes back");
    assert_eq!(all[2].1.alpha, 0.0, "the far wave waits");
    assert!((left(&all[2].0) - rest[2] + 5.0 * MD_SCALE).abs() < 1e-3);
    assert_eq!(all.len(), 5);
    for cross in &all[3..] {
        assert!(length(&cross.0) < stroke - 0.5, "taken back from now");
    }
    // The far wave lands 80 + 300 ms after the change.
    bench.advance(340);
    assert!(!bench.is_animating());
    let all = lines(&bench);
    assert_eq!(all.len(), 3, "the cross is gone");
    for (i, (path, ink, _)) in all.iter().enumerate() {
        assert_eq!(ink.alpha, 1.0, "line {i}");
        assert!((left(path) - rest[i]).abs() < 1e-3, "line {i}");
    }
}

#[test]
fn the_microphone_dims_and_is_struck() {
    let whole = 18.0 * 2.0_f32.sqrt() * MD_SCALE;
    let on = state(false);
    let mut bench = Bench::new(glyph_stage(ToggleGlyph::Microphone, &on));
    let all = lines(&bench);
    assert_eq!(all.len(), 3, "unmuted: stand, cradle and capsule, no slash");
    assert!(all.iter().all(|(_, ink, _)| ink.alpha == 1.0));
    set(&mut bench, &on, true);
    bench.advance(100);
    let all = lines(&bench);
    assert_eq!(all.len(), 4, "the slash is on its way at once");
    for (i, (_, ink, _)) in all.iter().take(3).enumerate() {
        // Linear over 200 ms: half way to .5.
        assert!((ink.alpha - 0.75).abs() < 0.02, "part {i}: {}", ink.alpha);
    }
    assert_eq!(all[3].1.alpha, 1.0, "the slash is not dimmed");
    let part = length(&all[3].0);
    assert!(part > 0.0 && part < whole - 1.0, "{part} of {whole}");
    bench.advance(110);
    assert!((lines(&bench)[0].1.alpha - 0.5).abs() < 1e-4, "dimmed");
    assert!(bench.is_animating(), "the slash is still being drawn");
    bench.advance(100);
    assert!(!bench.is_animating());
    assert!((length(&lines(&bench)[3].0) - whole).abs() < 0.01);
    // Unmuted, the slash is taken back at once and the body brightens.
    set(&mut bench, &on, false);
    bench.advance(100);
    let all = lines(&bench);
    assert_eq!(all.len(), 4);
    assert!(length(&all[3].0) < whole - 1.0);
    assert!(all[0].1.alpha > 0.5 && all[0].1.alpha < 1.0);
    bench.advance(210);
    assert!(!bench.is_animating());
    let all = lines(&bench);
    assert_eq!(all.len(), 3, "the slash is gone");
    assert!(all.iter().all(|(_, ink, _)| ink.alpha == 1.0));
}

#[test]
fn the_speaker_and_the_microphone_change_at_once_under_reduced_motion() {
    for glyph in [ToggleGlyph::Speaker, ToggleGlyph::Microphone] {
        let on = state(false);
        let mut bench = Bench::reduced(glyph_stage(glyph, &on));
        let rest = lines(&bench);
        set(&mut bench, &on, true);
        assert!(!bench.is_animating(), "{glyph:?} muted");
        let all = lines(&bench);
        let whole = |dash_units: f32| dash_units * 2.0_f32.sqrt() * MD_SCALE;
        if glyph == ToggleGlyph::Speaker {
            assert_eq!(all.len(), 5, "the cross whole at once");
            assert!(all[1..3].iter().all(|(_, ink, _)| ink.alpha == 0.0));
            for cross in &all[3..] {
                assert!((length(&cross.0) - whole(6.0)).abs() < 0.01);
            }
        } else {
            assert_eq!(all.len(), 4, "struck at once");
            assert!(all[..3]
                .iter()
                .all(|(_, ink, _)| (ink.alpha - 0.5).abs() < 1e-4));
            assert!((length(&all[3].0) - whole(18.0)).abs() < 0.01);
        }
        set(&mut bench, &on, false);
        assert!(!bench.is_animating(), "{glyph:?} unmuted");
        assert_eq!(lines(&bench), rest, "{glyph:?} back at rest at once");
    }
}

/// A stage showing the bare glyph of `on` in the fixed ink `role`.
fn fixed_stage(glyph: ToggleGlyph, on: &Rc<Cell<bool>>, role: Role) -> Stage {
    let on = Rc::clone(on);
    Stage::new(move |cx| icon_toggle_glyph_in(key(), glyph, on.get(), icon::SM, role, cx))
}

/// Every stroke the bench draws is wholly in `role`, whatever its alpha.
fn all_in(bench: &Bench<Stage>, role: Role) -> bool {
    lines(bench)
        .iter()
        .all(|(_, ink, _)| share_of(ink.alpha(1.0), role) == 1.0)
}

#[test]
fn a_glyph_in_a_fixed_ink_never_mixes() {
    for glyph in GLYPHS {
        for role in [Role::TextHi, Role::TextFaint, Role::Accent] {
            for start in [false, true] {
                let on = state(start);
                let mut bench = Bench::new(fixed_stage(glyph, &on, role));
                assert_eq!(bench.rect(key()).w, icon::SM, "{glyph:?}");
                assert!(all_in(&bench, role), "{glyph:?} {role:?} at rest");
                set(&mut bench, &on, !start);
                // Half way through the colour's normal step, and later.
                for step in [100, 110, 400] {
                    bench.advance(step);
                    assert!(all_in(&bench, role), "{glyph:?} {role:?} +{step}");
                }
                assert!(!bench.is_animating(), "{glyph:?} {role:?}");
            }
        }
    }
}

/// The strokes of `bench` with their colour taken out: path, alpha, width.
fn shapes(bench: &Bench<Stage>) -> Vec<(ShapePath, f32, f32)> {
    lines(bench)
        .into_iter()
        .map(|(path, ink, width)| (path, ink.alpha, width))
        .collect()
}

#[test]
fn the_bare_glyph_keeps_its_mixed_ink_and_its_motion() {
    for glyph in SC2_GLYPHS {
        let on = state(false);
        let mut mixed = Bench::new(glyph_stage(glyph, &on));
        let fixed_on = state(false);
        let mut fixed = Bench::new(Stage::new({
            let on = Rc::clone(&fixed_on);
            move |cx| icon_toggle_glyph_in(key(), glyph, on.get(), icon::MD, Role::TextHi, cx)
        }));
        let ink = lines(&mixed)[0].1.alpha(1.0);
        assert_eq!((ink.role, ink.toward), (Role::TextHi, Role::AccentLink));
        assert_eq!(share_of(ink, Role::TextHi), 1.0, "{glyph:?} off");
        set(&mut mixed, &on, true);
        set(&mut fixed, &fixed_on, true);
        for (step, mix) in [(50, 0.25), (50, 0.5), (110, 1.0), (300, 1.0)] {
            mixed.advance(step);
            fixed.advance(step);
            let ink = lines(&mixed)[0].1;
            assert_eq!((ink.role, ink.toward), (Role::TextHi, Role::AccentLink));
            assert!((ink.mix - mix).abs() < 0.05, "{glyph:?}: {ink:?}");
            // The ink is the only difference: the strokes move as one.
            assert_eq!(shapes(&mixed), shapes(&fixed), "{glyph:?}");
        }
        assert!(!mixed.is_animating(), "{glyph:?}");
        set(&mut mixed, &on, false);
        mixed.advance(100);
        let ink = lines(&mixed)[0].1;
        assert!((ink.mix - 0.5).abs() < 0.05, "{glyph:?} back: {ink:?}");
    }
}
