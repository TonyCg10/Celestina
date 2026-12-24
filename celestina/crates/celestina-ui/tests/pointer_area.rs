//! The pointer area: node-local press, drag and release with capture,
//! cursor regions, wheel with modifiers, double clicks, Escape and the
//! buttons it takes.

use std::time::{Duration, Instant};

use celestina_paint::{Rect, TextStyle, Theme};
use celestina_ui::{
    view, ButtonMask, CursorShape, Interaction, Key, KeyMods, PointerButton, PointerEvent,
    PointerPhase, PointerSpec, Tree, UiEvent, View,
};
use celestina_wayland::{InputEvent, Modifiers};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const XKB_KEY_ESCAPE: u32 = 0xff1b;
const XKB_KEY_SHIFT_L: u32 = 0xffe1;
const XKB_KEY_CONTROL_L: u32 = 0xffe3;

fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn area() -> Key {
    Key::named("area")
}

fn knob() -> Key {
    Key::named("knob")
}

fn lower() -> Key {
    Key::named("lower")
}

/// `area` at (20, 20) 100×80: regions Crosshair over its top left 20 px,
/// Move over its top left 40 px, Grab elsewhere, Grabbing while dragged;
/// an interactive `knob` 20 px square at (80, 60) inside it. `lower` at
/// (20, 100) 100×80 takes the right button only.
fn scene() -> View {
    let spec = PointerSpec {
        cursor: CursorShape::Grab,
        cursor_regions: vec![
            (rect(0.0, 0.0, 20.0, 20.0), CursorShape::Crosshair),
            (rect(0.0, 0.0, 40.0, 40.0), CursorShape::Move),
        ],
        drag_cursor: Some(CursorShape::Grabbing),
        buttons: ButtonMask::LEFT | ButtonMask::MIDDLE,
        wheel: true,
        focusable: true,
    };
    let lower_spec = PointerSpec {
        buttons: ButtonMask::RIGHT,
        ..PointerSpec::default()
    };
    view::col(Key::named("root"))
        .size(300.0, 300.0)
        .padding(20.0)
        .child(
            view::pointer_area(area(), spec).size(100.0, 80.0).child(
                view::row(knob())
                    .size(20.0, 20.0)
                    .absolute(60.0, 40.0)
                    .interactive(),
            ),
        )
        .child(view::pointer_area(lower(), lower_spec).size(100.0, 80.0))
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

fn setup() -> (Tree, Interaction, Instant) {
    let t0 = Instant::now();
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(scene(), t0);
    tree.layout_measured((300.0, 300.0), measure);
    (tree, Interaction::new(), t0)
}

fn motion(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerMotion { x, y }
}

fn press_button(x: f32, y: f32, button: u32) -> InputEvent {
    InputEvent::PointerPress {
        x,
        y,
        button,
        serial: 1,
    }
}

fn press(x: f32, y: f32) -> InputEvent {
    press_button(x, y, BTN_LEFT)
}

fn release(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerRelease {
        x,
        y,
        button: BTN_LEFT,
        serial: 2,
    }
}

fn wheel(x: f32, y: f32, vertical: f32, notches: f32) -> InputEvent {
    InputEvent::Axis {
        x,
        y,
        horizontal: 0.0,
        vertical,
        notches,
    }
}

fn key(keysym: u32, pressed: bool) -> InputEvent {
    InputEvent::Key {
        keysym,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        pressed,
        serial: 3,
    }
}

/// The pointer events of `out` for `key`.
fn of(key: Key, out: &[UiEvent]) -> Vec<PointerEvent> {
    out.iter()
        .filter_map(|ev| match ev {
            UiEvent::Pointer(k, p) if *k == key => Some(p.clone()),
            _ => None,
        })
        .collect()
}

fn phases(key: Key, out: &[UiEvent]) -> Vec<PointerPhase> {
    of(key, out).into_iter().map(|p| p.phase).collect()
}

/// Feeds `ev` and returns the area's pointer events.
fn feed(tree: &mut Tree, ix: &mut Interaction, ev: InputEvent, now: Instant) -> Vec<PointerEvent> {
    let out = ix.pointer(tree, &ev, now);
    of(area(), &out)
}

#[test]
fn press_move_release_arrive_node_local() {
    let (mut tree, mut ix, t0) = setup();
    let enter = feed(&mut tree, &mut ix, motion(30.0, 25.0), t0);
    assert_eq!(enter.len(), 1);
    assert_eq!(enter[0].phase, PointerPhase::Enter);
    assert_eq!(enter[0].pos, (10.0, 5.0));
    let moved = feed(&mut tree, &mut ix, motion(40.0, 30.0), t0);
    assert_eq!(moved[0].phase, PointerPhase::Move);
    assert_eq!(moved[0].pos, (20.0, 10.0));
    assert_eq!(moved[0].button, None);
    let pressed = feed(&mut tree, &mut ix, press(40.0, 30.0), t0);
    assert_eq!(pressed.len(), 1);
    assert_eq!(pressed[0].phase, PointerPhase::Press);
    assert_eq!(pressed[0].pos, (20.0, 10.0));
    assert_eq!(pressed[0].button, Some(PointerButton::Left));
    assert_eq!(pressed[0].clicks, 1);
    let dragged = feed(&mut tree, &mut ix, motion(50.0, 45.0), t0);
    assert_eq!(dragged[0].phase, PointerPhase::Drag);
    assert_eq!(dragged[0].pos, (30.0, 25.0));
    assert_eq!(dragged[0].button, Some(PointerButton::Left));
    let released = feed(&mut tree, &mut ix, release(50.0, 45.0), t0);
    assert_eq!(released.len(), 1);
    assert_eq!(released[0].phase, PointerPhase::Release);
    assert_eq!(released[0].pos, (30.0, 25.0));
    assert_eq!(released[0].clicks, 1);
    // An area neither recoils nor clicks.
    let out = ix.pointer(&mut tree, &press(40.0, 30.0), t0);
    let out2 = ix.pointer(&mut tree, &release(40.0, 30.0), t0);
    assert!(!out
        .iter()
        .chain(&out2)
        .any(|e| *e == UiEvent::Click(area())));
    let id = tree.node_by_key(area()).expect("area");
    assert_eq!(tree.highlight().pressed, None);
    assert_eq!(tree.scale(id, t0 + Duration::from_secs(1)), 1.0);
}

#[test]
fn capture_keeps_drag_outside_the_rect() {
    let (mut tree, mut ix, t0) = setup();
    ix.pointer(&mut tree, &motion(30.0, 30.0), t0);
    ix.pointer(&mut tree, &press(30.0, 30.0), t0);
    // Over `lower`, then off the surface's nodes: still the area's drag.
    let out = ix.pointer(&mut tree, &motion(60.0, 150.0), t0);
    assert_eq!(phases(area(), &out), vec![PointerPhase::Drag]);
    assert!(of(lower(), &out).is_empty(), "no enter while captured");
    let out = ix.pointer(&mut tree, &motion(250.0, 150.0), t0);
    assert_eq!(phases(area(), &out), vec![PointerPhase::Drag]);
    assert_eq!(of(area(), &out)[0].pos, (230.0, 130.0));
}

#[test]
fn release_outside_reports_negative_and_beyond_positions() {
    let (mut tree, mut ix, t0) = setup();
    ix.pointer(&mut tree, &motion(30.0, 30.0), t0);
    ix.pointer(&mut tree, &press(30.0, 30.0), t0);
    let drag = feed(&mut tree, &mut ix, motion(5.0, 2.0), t0);
    assert_eq!(drag[0].pos, (-15.0, -18.0));
    let out = ix.pointer(&mut tree, &release(290.0, 280.0), t0);
    let up = of(area(), &out);
    assert_eq!(up[0].phase, PointerPhase::Release);
    assert_eq!(up[0].pos, (270.0, 260.0));
    // Released outside: it leaves now.
    assert_eq!(up.last().map(|p| p.phase), Some(PointerPhase::Leave));
    let after = feed(&mut tree, &mut ix, motion(290.0, 281.0), t0);
    assert!(after.is_empty(), "no drag after the release: {after:?}");
}

#[test]
fn cursor_regions_switch_the_shape_on_the_same_motion() {
    let (mut tree, mut ix, t0) = setup();
    ix.pointer(&mut tree, &motion(25.0, 25.0), t0);
    assert_eq!(ix.cursor(&tree), Some(CursorShape::Crosshair));
    ix.pointer(&mut tree, &motion(50.0, 50.0), t0);
    assert_eq!(ix.cursor(&tree), Some(CursorShape::Move));
    ix.pointer(&mut tree, &motion(26.0, 26.0), t0);
    assert_eq!(ix.cursor(&tree), Some(CursorShape::Crosshair));
}

#[test]
fn regions_fall_back_to_the_area_cursor() {
    let (mut tree, mut ix, t0) = setup();
    ix.pointer(&mut tree, &motion(70.0, 70.0), t0);
    assert_eq!(ix.cursor(&tree), Some(CursorShape::Grab));
    // An area without regions or a drag cursor: its cursor, dragged too.
    ix.pointer(&mut tree, &motion(50.0, 150.0), t0);
    assert_eq!(ix.cursor(&tree), Some(CursorShape::Default));
}

#[test]
fn cursor_follows_hover_and_drag() {
    let (mut tree, mut ix, t0) = setup();
    ix.pointer(&mut tree, &motion(5.0, 5.0), t0);
    assert_eq!(ix.cursor(&tree), None, "over no area");
    ix.pointer(&mut tree, &motion(70.0, 70.0), t0);
    assert_eq!(ix.cursor(&tree), Some(CursorShape::Grab));
    ix.pointer(&mut tree, &press(70.0, 70.0), t0);
    assert_eq!(ix.cursor(&tree), Some(CursorShape::Grabbing));
    ix.pointer(&mut tree, &motion(5.0, 5.0), t0);
    assert_eq!(ix.cursor(&tree), Some(CursorShape::Grabbing), "captured");
    ix.pointer(&mut tree, &release(5.0, 5.0), t0);
    assert_eq!(ix.cursor(&tree), None);
}

#[test]
fn ctrl_wheel_reports_ctrl() {
    let (mut tree, mut ix, t0) = setup();
    ix.key(&mut tree, &key(XKB_KEY_CONTROL_L, true));
    let out = feed(&mut tree, &mut ix, wheel(70.0, 70.0, -15.0, -1.0), t0);
    let turn = out.last().expect("a wheel");
    assert!(matches!(turn.phase, PointerPhase::Wheel { .. }));
    assert_eq!(
        turn.mods,
        KeyMods {
            shift: false,
            ctrl: true
        }
    );
    ix.key(&mut tree, &key(XKB_KEY_CONTROL_L, false));
    let out = feed(&mut tree, &mut ix, wheel(70.0, 70.0, -15.0, -1.0), t0);
    assert_eq!(out.last().map(|p| p.mods), Some(KeyMods::default()));
}

#[test]
fn escape_cancels_a_capture() {
    let (mut tree, mut ix, t0) = setup();
    ix.pointer(&mut tree, &motion(30.0, 30.0), t0);
    ix.pointer(&mut tree, &press(30.0, 30.0), t0);
    ix.pointer(&mut tree, &motion(40.0, 35.0), t0);
    let out = ix.key(&mut tree, &key(XKB_KEY_ESCAPE, true));
    let cancel = of(area(), &out);
    assert_eq!(cancel.len(), 1);
    assert_eq!(cancel[0].phase, PointerPhase::Cancel);
    assert_eq!(cancel[0].pos, (20.0, 15.0));
    assert!(!out.contains(&UiEvent::Escape), "the cancel takes the key");
    let moved = feed(&mut tree, &mut ix, motion(41.0, 35.0), t0);
    assert_eq!(moved[0].phase, PointerPhase::Move);
    let released = feed(&mut tree, &mut ix, release(41.0, 35.0), t0);
    assert!(released.is_empty());
    // With nothing captured, Escape is Escape again.
    let out = ix.key(&mut tree, &key(XKB_KEY_ESCAPE, true));
    assert_eq!(out, vec![UiEvent::Escape]);
    // A pointer that leaves while captured cancels too.
    ix.pointer(&mut tree, &press(30.0, 30.0), t0);
    let out = ix.pointer(&mut tree, &InputEvent::PointerLeave, t0);
    assert_eq!(
        phases(area(), &out),
        vec![PointerPhase::Cancel, PointerPhase::Leave]
    );
}

#[test]
fn wheel_carries_modifiers_and_notches() {
    let (mut tree, mut ix, t0) = setup();
    ix.key(&mut tree, &key(XKB_KEY_SHIFT_L, true));
    let out = ix.pointer(&mut tree, &wheel(70.0, 70.0, 30.0, 2.0), t0);
    assert!(
        !out.iter().any(|e| matches!(e, UiEvent::Scroll(..))),
        "the area takes the wheel"
    );
    let turn = of(area(), &out).pop().expect("a wheel");
    assert_eq!(
        turn.phase,
        PointerPhase::Wheel {
            dx: 0.0,
            dy: 30.0,
            notches: 2.0
        }
    );
    assert_eq!(turn.pos, (50.0, 50.0));
    assert!(turn.mods.shift);
    // An area that does not take the wheel leaves it a scroll.
    let out = ix.pointer(
        &mut tree,
        &InputEvent::Axis {
            x: 50.0,
            y: 150.0,
            horizontal: 0.0,
            vertical: 30.0,
            notches: 2.0,
        },
        t0,
    );
    assert!(out.contains(&UiEvent::Scroll(lower(), 0.0, 30.0)));
}

#[test]
fn double_click_counts_two() {
    let (mut tree, mut ix, t0) = setup();
    let t1 = t0 + Duration::from_millis(150);
    ix.pointer(&mut tree, &motion(30.0, 30.0), t0);
    feed(&mut tree, &mut ix, press(30.0, 30.0), t0);
    feed(&mut tree, &mut ix, release(30.0, 30.0), t0);
    let second = feed(&mut tree, &mut ix, press(31.0, 30.0), t1);
    assert_eq!(second[0].clicks, 2);
    let up = feed(&mut tree, &mut ix, release(31.0, 30.0), t1);
    assert_eq!(up[0].clicks, 2);
    // Too late, or too far: one again.
    let late = t1 + Duration::from_secs(2);
    assert_eq!(
        feed(&mut tree, &mut ix, press(31.0, 30.0), late)[0].clicks,
        1
    );
    feed(&mut tree, &mut ix, release(31.0, 30.0), late);
    let far = feed(&mut tree, &mut ix, press(60.0, 30.0), late);
    assert_eq!(far[0].clicks, 1);
}

#[test]
fn an_interactive_child_takes_its_own_hits() {
    let (mut tree, mut ix, t0) = setup();
    ix.pointer(&mut tree, &motion(85.0, 65.0), t0);
    let out = ix.pointer(&mut tree, &press(85.0, 65.0), t0);
    assert!(of(area(), &out).is_empty());
    let out = ix.pointer(&mut tree, &release(85.0, 65.0), t0);
    assert!(out.contains(&UiEvent::Click(knob())));
    assert!(of(area(), &out).is_empty());
}

#[test]
fn right_button_ignored_unless_in_mask() {
    let (mut tree, mut ix, t0) = setup();
    let out = ix.pointer(&mut tree, &press_button(50.0, 50.0, BTN_RIGHT), t0);
    assert!(
        !of(area(), &out)
            .iter()
            .any(|p| p.phase == PointerPhase::Press),
        "{out:?}"
    );
    let out = ix.pointer(&mut tree, &press_button(50.0, 150.0, BTN_RIGHT), t0);
    let right = of(lower(), &out);
    assert_eq!(right.last().map(|p| p.phase), Some(PointerPhase::Press));
    assert_eq!(
        right.last().and_then(|p| p.button),
        Some(PointerButton::Right)
    );
    // A left press there is not in its mask.
    ix.pointer(
        &mut tree,
        &InputEvent::PointerRelease {
            x: 50.0,
            y: 150.0,
            button: BTN_RIGHT,
            serial: 4,
        },
        t0,
    );
    let out = ix.pointer(&mut tree, &press(50.0, 150.0), t0);
    assert!(of(lower(), &out).is_empty(), "{out:?}");
}

#[test]
fn a_letter_reaches_only_a_focused_area() {
    const XKB_KEY_M: u32 = 0x6d;
    let (mut tree, mut ix, t0) = setup();
    // Nothing focused: a letter is nobody's.
    assert!(ix.key(&mut tree, &key(XKB_KEY_M, true)).is_empty());
    ix.pointer(&mut tree, &motion(30.0, 30.0), t0);
    ix.pointer(&mut tree, &press(30.0, 30.0), t0);
    ix.pointer(&mut tree, &release(30.0, 30.0), t0);
    let out = ix.key(&mut tree, &key(XKB_KEY_M, true));
    assert_eq!(phases(area(), &out), vec![PointerPhase::Letter('m')]);
}

#[test]
fn a_held_letter_reports_once() {
    const XKB_KEY_M: u32 = 0x6d;
    let (mut tree, mut ix, t0) = setup();
    ix.pointer(&mut tree, &motion(30.0, 30.0), t0);
    ix.pointer(&mut tree, &press(30.0, 30.0), t0);
    ix.pointer(&mut tree, &release(30.0, 30.0), t0);
    let first = ix.key(&mut tree, &key(XKB_KEY_M, true));
    assert_eq!(phases(area(), &first), vec![PointerPhase::Letter('m')]);
    let repeat = InputEvent::KeyRepeat {
        keysym: XKB_KEY_M,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        serial: 3,
    };
    for _ in 0..3 {
        let out = ix.key(&mut tree, &repeat);
        assert!(phases(area(), &out).is_empty(), "{out:?}");
    }
}

#[test]
fn a_right_press_on_a_row_under_an_area_reaches_the_area() {
    let mut tree = Tree::new(false, &Theme::dark());
    let t0 = Instant::now();
    let spec = PointerSpec {
        buttons: ButtonMask::RIGHT,
        ..PointerSpec::default()
    };
    tree.apply(
        view::col(Key::named("root")).size(200.0, 100.0).child(
            view::pointer_area(Key::named("menu"), spec)
                .size(200.0, 40.0)
                .child(view::row(Key::named("plate")).grow().interactive()),
        ),
        t0,
    );
    tree.layout_measured((200.0, 100.0), measure);
    let mut ix = Interaction::new();
    let out = ix.pointer(&mut tree, &press_button(30.0, 20.0, BTN_RIGHT), t0);
    let seen = of(Key::named("menu"), &out);
    assert_eq!(seen.last().map(|p| p.phase), Some(PointerPhase::Press));
    assert_eq!(
        seen.last().and_then(|p| p.button),
        Some(PointerButton::Right)
    );
    // The row keeps the left button: a click, and no area event.
    ix.pointer(
        &mut tree,
        &InputEvent::PointerRelease {
            x: 30.0,
            y: 20.0,
            button: BTN_RIGHT,
            serial: 2,
        },
        t0,
    );
    let out = ix.pointer(&mut tree, &press(30.0, 20.0), t0);
    assert!(of(Key::named("menu"), &out).is_empty());
    let out = ix.pointer(&mut tree, &release(30.0, 20.0), t0);
    assert!(
        out.contains(&UiEvent::Click(Key::named("plate"))),
        "{out:?}"
    );
}
