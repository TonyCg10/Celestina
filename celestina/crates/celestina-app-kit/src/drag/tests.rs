//! Tests of `DragWatch`: the threshold, the press a drag needs, and the end.

use super::*;

const S: SurfaceId = SurfaceId(1);
const OTHER: SurfaceId = SurfaceId(2);

fn press(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerPress {
        x,
        y,
        button: BTN_LEFT,
        serial: 77,
    }
}

fn ask(key: Key) -> DragAsk {
    DragAsk {
        key,
        mime: "text/uri-list",
        bytes: b"file:///a\r\n".to_vec(),
        icon: None,
    }
}

#[test]
fn a_press_moved_past_the_threshold_starts_once() {
    let key = Key::named("tile");
    let mut watch = DragWatch::default();
    watch.pointer(S, &press(10.0, 10.0), Some(key));
    let near = InputEvent::PointerMotion { x: 12.0, y: 12.0 };
    assert_eq!(watch.pointer(S, &near, Some(key)), None);
    let far = InputEvent::PointerMotion { x: 20.0, y: 10.0 };
    assert_eq!(
        watch.pointer(S, &far, Some(key)),
        Some(UiEvent::DragStart(key))
    );
    let farther = InputEvent::PointerMotion { x: 40.0, y: 10.0 };
    assert_eq!(watch.pointer(S, &farther, Some(key)), None);
}

#[test]
fn a_drag_outside_a_press_is_refused() {
    let key = Key::named("tile");
    let mut watch = DragWatch::default();
    assert_eq!(watch.start(S, &ask(key)), None, "no press at all");

    watch.pointer(S, &press(0.0, 0.0), Some(key));
    assert_eq!(
        watch.start(S, &ask(Key::named("other"))),
        None,
        "another node"
    );
    assert_eq!(watch.start(OTHER, &ask(key)), None, "another surface");

    let release = InputEvent::PointerRelease {
        x: 0.0,
        y: 0.0,
        button: BTN_LEFT,
        serial: 78,
    };
    watch.pointer(S, &release, None);
    assert_eq!(watch.start(S, &ask(key)), None, "after the release");
    assert_eq!(watch.held(), None);
}

#[test]
fn a_held_press_starts_with_its_serial_and_its_end_names_the_node() {
    let key = Key::named("tile");
    let mut watch = DragWatch::default();
    watch.pointer(S, &press(0.0, 0.0), Some(key));
    assert_eq!(watch.held(), Some(key));
    assert_eq!(watch.start(S, &ask(key)), Some(77));
    // The compositor takes the pointer away; the drag stays in flight.
    watch.pointer(S, &InputEvent::PointerLeave, None);
    assert_eq!(watch.ended(OTHER, true), None);
    assert_eq!(
        watch.ended(S, true),
        Some(UiEvent::DragEnded { key, dropped: true })
    );
    assert_eq!(watch.ended(S, true), None, "once");
}

#[test]
fn a_press_on_no_node_holds_nothing() {
    let mut watch = DragWatch::default();
    watch.pointer(S, &press(0.0, 0.0), None);
    assert_eq!(watch.held(), None);
    let far = InputEvent::PointerMotion { x: 50.0, y: 0.0 };
    assert_eq!(watch.pointer(S, &far, None), None);
}
