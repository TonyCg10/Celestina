//! Mouse gestures in the window's own order: the buttons and movements as the host hands them over, and what the page and the tabs get.

use berilo_engine::{Button, InputEvent};
use celestina_app::{App, AreaInput, Key, Modifiers, PointerPhase};

use super::{bench::*, page_key};

const RIGHT: u32 = 0x111;
const ESCAPE: u32 = 0xff1b;

fn send(b: &mut Bench, ev: AreaInput) {
    b.browser.area_input(page_key(), ev, &mut b.main.cx());
}

fn button(b: &mut Bench, pressed: bool, x: f32, y: f32) {
    send(
        b,
        AreaInput::Button {
            button: RIGHT,
            pressed,
            x,
            y,
        },
    );
}

fn motion(b: &mut Bench, x: f32, y: f32) {
    let phase = PointerPhase::Motion;
    send(b, AreaInput::Pointer { x, y, phase });
}

/// A right press at (300, 300), moved to `to` in small steps and released.
fn stroke(b: &mut Bench, to: (f32, f32)) {
    button(b, true, 300.0, 300.0);
    for step in 1..=10 {
        let at = step as f32 / 10.0;
        motion(b, 300.0 + to.0 * at, 300.0 + to.1 * at);
    }
    button(b, false, 300.0 + to.0, 300.0 + to.1);
}

/// The right button's presses and releases the page got.
fn rights(b: &Bench) -> Vec<(bool, f32, f32)> {
    b.browser
        .engine
        .inputs
        .iter()
        .filter_map(|input| match input {
            InputEvent::PointerButton {
                button: Button::Right,
                pressed,
                x,
                y,
                ..
            } => Some((*pressed, *x, *y)),
            _ => None,
        })
        .collect()
}

fn drawn(b: &mut Bench) -> bool {
    b.main.draw(&b.browser);
    b.main
        .tree
        .node_by_key(Key::named("gesture-trail"))
        .is_some()
}

#[test]
fn page_sees_no_press_of_a_gesture() {
    let mut b = Bench::new();
    stroke(&mut b, (-120.0, 0.0));
    assert_eq!(b.browser.engine.history, [false], "back");
    assert!(
        b.browser.engine.inputs.is_empty(),
        "{:?}",
        b.browser.engine.inputs
    );
    stroke(&mut b, (120.0, 0.0));
    assert_eq!(b.browser.engine.history, [false, true], "forward");
    assert!(b.browser.engine.inputs.is_empty());
}

#[test]
fn the_menu_opens_on_release() {
    let mut b = Bench::new();
    button(&mut b, true, 300.0, 300.0);
    motion(&mut b, 308.0, 304.0);
    assert!(b.browser.engine.inputs.is_empty(), "held");
    button(&mut b, false, 308.0, 304.0);
    // The engine opens the menu for this press and release.
    assert_eq!(rights(&b), [(true, 300.0, 300.0), (false, 300.0, 300.0)]);
    assert!(b.browser.engine.history.is_empty());
}

#[test]
fn a_gesture_down_opens_a_tab_and_down_right_closes_it() {
    let mut b = Bench::new();
    let first = b.browser.active();
    stroke(&mut b, (0.0, 120.0));
    let new = b.browser.active();
    assert!(new.is_some() && new != first, "{new:?}");
    button(&mut b, true, 300.0, 300.0);
    motion(&mut b, 300.0, 420.0);
    motion(&mut b, 420.0, 420.0);
    button(&mut b, false, 420.0, 420.0);
    assert!(new.is_some_and(|tab| b.browser.profile.tab(tab).is_none()));
}

#[test]
fn escape_and_lost_focus_give_the_gesture_up() {
    let mut b = Bench::new();
    b.main.draw(&b.browser);
    button(&mut b, true, 300.0, 300.0);
    assert!(!drawn(&mut b), "not yet a gesture");
    motion(&mut b, 180.0, 300.0);
    assert!(drawn(&mut b));
    assert!(b
        .browser
        .grab_key(ESCAPE, Modifiers::default(), &mut b.main.cx()));
    assert!(!drawn(&mut b));
    button(&mut b, false, 180.0, 300.0);
    assert!(b.browser.engine.history.is_empty());
    assert!(b.browser.engine.inputs.is_empty(), "nor the release");

    button(&mut b, true, 300.0, 300.0);
    motion(&mut b, 180.0, 300.0);
    send(&mut b, AreaInput::Focus(false));
    assert!(!drawn(&mut b));
    button(&mut b, false, 180.0, 300.0);
    assert!(b.browser.engine.history.is_empty());
    assert!(rights(&b).is_empty());
}

#[test]
fn with_gestures_off_the_press_is_the_pages_at_once() {
    let mut b = Bench::new();
    b.browser.settings.mouse_gestures = false;
    button(&mut b, true, 300.0, 300.0);
    assert_eq!(rights(&b), [(true, 300.0, 300.0)]);
    motion(&mut b, 180.0, 300.0);
    button(&mut b, false, 180.0, 300.0);
    assert_eq!(rights(&b).len(), 2);
    assert!(b.browser.engine.history.is_empty());
}
