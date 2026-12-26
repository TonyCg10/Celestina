//! The host's raw page areas driven without a compositor: local pointer
//! coordinates, capture, keys with codes and text, shortcuts, and a dialog.

use std::{cell::RefCell, rc::Rc, time::Instant};

use celestina_paint::Rect;
use celestina_settings::Appearance;
use celestina_ui::{view, Key, UiEvent, View, BTN_LEFT};
use celestina_wayland::{CursorShape, InputEvent, Modifiers};

use super::Host;
use crate::app::{App, AppCx, AreaInput, PointerPhase, Shortcut, ViewCx};
use crate::controls::testing::{measure, window_options, Recorder};
use crate::notice::{Notice, NoticeKind};

const SIZE: (f32, f32) = (400.0, 300.0);
const AREA_AT: (f32, f32) = (50.0, 50.0);
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_TAB: u32 = 0xff09;
const RETURN_SHORTCUT: u16 = 7;

fn page() -> Key {
    Key::named("page")
}

#[derive(Default)]
struct Log {
    area: Vec<(Key, AreaInput)>,
    events: Vec<UiEvent>,
    shortcuts: Vec<u16>,
    modal: bool,
}

struct Probe {
    log: Rc<RefCell<Log>>,
}

impl App for Probe {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::col(Key::named("root"))
            .size(cx.size.0, cx.size.1)
            .child(
                view::row(Key::named("button"))
                    .size(100.0, 40.0)
                    .interactive()
                    .focusable(),
            )
            .child(
                view::raw_area(page())
                    .size(200.0, 100.0)
                    .absolute(AREA_AT.0, AREA_AT.1),
            )
    }

    fn modal(&self, _cx: &ViewCx<'_>) -> Option<View> {
        self.log.borrow().modal.then(|| {
            view::col(Key::named("dialog"))
                .size(100.0, 60.0)
                .absolute(10.0, 200.0)
        })
    }

    fn notice_closes_on_click(&self) -> bool {
        true
    }

    fn notice_area(&self, _size: (f32, f32)) -> Option<Rect> {
        // The capsule's lower right corner on the page's.
        Some(Rect {
            x: 0.0,
            y: 0.0,
            w: 250.0,
            h: 150.0,
        })
    }

    fn event(&mut self, ev: UiEvent, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().events.push(ev);
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, id: u16, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().shortcuts.push(id);
    }

    fn area_input(&mut self, key: Key, ev: AreaInput, cx: &mut AppCx<'_>) {
        cx.set_area_cursor(CursorShape::Text);
        self.log.borrow_mut().area.push((key, ev));
    }
}

fn host() -> (Host<Probe>, Rc<RefCell<Log>>) {
    let log = Rc::new(RefCell::new(Log::default()));
    let options = window_options(
        (400, 300),
        vec![Shortcut {
            id: RETURN_SHORTCUT,
            keysym: XKB_KEY_RETURN,
            ctrl: false,
            shift: false,
            alt: false,
        }],
        false,
    );
    let probe = Probe {
        log: Rc::clone(&log),
    };
    let mut host = Host::new(probe, &options, Appearance::default(), None, Rc::default());
    lay_out(&mut host);
    (host, log)
}

fn lay_out(host: &mut Host<Probe>) {
    host.lay_out_measured(SIZE, Instant::now(), &mut Recorder::default(), measure);
}

fn send(host: &mut Host<Probe>, fx: &mut Recorder, ev: InputEvent) {
    host.handle_input(ev, fx, Instant::now());
}

fn motion(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerMotion { x, y }
}

fn press(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerPress {
        x,
        y,
        button: BTN_LEFT,
        serial: 1,
    }
}

fn release(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerRelease {
        x,
        y,
        button: BTN_LEFT,
        serial: 2,
    }
}

fn key_down(keysym: u32, code: u32, utf8: Option<&str>) -> InputEvent {
    InputEvent::Key {
        keysym,
        code,
        utf8: utf8.map(str::to_owned),
        modifiers: Modifiers::default(),
        pressed: true,
        serial: 3,
    }
}

fn seen(log: &Rc<RefCell<Log>>) -> Vec<AreaInput> {
    log.borrow().area.iter().map(|(_, ev)| ev.clone()).collect()
}

#[test]
fn area_gets_pointer_in_local_coords() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    send(&mut host, &mut fx, motion(60.0, 70.0));
    send(
        &mut host,
        &mut fx,
        InputEvent::Axis {
            x: 70.0,
            y: 80.0,
            horizontal: 0.0,
            vertical: 15.0,
            notches: 1.0,
        },
    );
    send(&mut host, &mut fx, motion(300.0, 250.0));
    assert_eq!(
        seen(&log),
        vec![
            AreaInput::Pointer {
                x: 10.0,
                y: 20.0,
                phase: PointerPhase::Motion
            },
            AreaInput::Wheel {
                dx: 0.0,
                dy: 15.0,
                notches: 1.0,
                x: 20.0,
                y: 30.0
            },
            AreaInput::Pointer {
                x: 0.0,
                y: 0.0,
                phase: PointerPhase::Leave
            },
        ]
    );
    assert!(log.borrow().area.iter().all(|(key, _)| *key == page()));
    assert!(
        log.borrow().events.is_empty(),
        "no hover event for the area"
    );
    assert_eq!(fx.cursors.first(), Some(&CursorShape::Text));
}

#[test]
fn press_captures_until_release() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    send(&mut host, &mut fx, press(60.0, 70.0));
    send(&mut host, &mut fx, motion(5.0, 5.0));
    send(&mut host, &mut fx, release(5.0, 5.0));
    send(&mut host, &mut fx, motion(6.0, 6.0));
    let area = seen(&log);
    assert_eq!(
        area[..4],
        [
            AreaInput::Focus(true),
            AreaInput::Button {
                button: BTN_LEFT,
                pressed: true,
                x: 10.0,
                y: 20.0
            },
            AreaInput::Pointer {
                x: -45.0,
                y: -45.0,
                phase: PointerPhase::Motion
            },
            AreaInput::Button {
                button: BTN_LEFT,
                pressed: false,
                x: -45.0,
                y: -45.0
            },
        ]
    );
    let after = area.len();
    send(&mut host, &mut fx, motion(7.0, 7.0));
    assert_eq!(
        seen(&log).len(),
        after,
        "the pointer is the controls' again"
    );
    assert!(
        !log.borrow()
            .events
            .iter()
            .any(|ev| matches!(ev, UiEvent::Click(_))),
        "a captured press clicks nothing"
    );
}

#[test]
fn focused_area_gets_keys_with_text_and_code() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    send(&mut host, &mut fx, press(60.0, 70.0));
    send(&mut host, &mut fx, release(60.0, 70.0));
    log.borrow_mut().area.clear();
    send(&mut host, &mut fx, key_down(0x61, 30, Some("a")));
    send(
        &mut host,
        &mut fx,
        InputEvent::KeyRepeat {
            keysym: 0x61,
            code: 30,
            utf8: Some("a".to_owned()),
            modifiers: Modifiers::default(),
            serial: 3,
        },
    );
    send(&mut host, &mut fx, key_down(XKB_KEY_TAB, 15, None));
    send(&mut host, &mut fx, InputEvent::CommitText("ok".to_owned()));
    let key = |keysym, code, text: Option<&str>, repeat| AreaInput::Key {
        keysym,
        code,
        text: text.map(str::to_owned),
        mods: Modifiers::default(),
        pressed: true,
        repeat,
    };
    assert_eq!(
        seen(&log),
        vec![
            key(0x61, 30, Some("a"), false),
            key(0x61, 30, Some("a"), true),
            key(XKB_KEY_TAB, 15, None, false),
            AreaInput::Text("ok".to_owned()),
        ]
    );
    send(&mut host, &mut fx, InputEvent::FocusLost);
    assert_eq!(seen(&log).last(), Some(&AreaInput::Focus(false)));
}

#[test]
fn shortcut_wins_over_area() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    send(&mut host, &mut fx, press(60.0, 70.0));
    send(&mut host, &mut fx, release(60.0, 70.0));
    log.borrow_mut().area.clear();
    send(&mut host, &mut fx, key_down(XKB_KEY_RETURN, 28, None));
    send(
        &mut host,
        &mut fx,
        InputEvent::Key {
            keysym: XKB_KEY_RETURN,
            code: 28,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: false,
            serial: 4,
        },
    );
    assert_eq!(log.borrow().shortcuts, vec![RETURN_SHORTCUT]);
    assert!(seen(&log).is_empty(), "{:?}", seen(&log));
    send(&mut host, &mut fx, key_down(0x62, 48, Some("b")));
    assert_eq!(seen(&log).len(), 1);
}

#[test]
fn modal_blocks_area() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    send(&mut host, &mut fx, press(60.0, 70.0));
    send(&mut host, &mut fx, release(60.0, 70.0));
    log.borrow_mut().area.clear();
    log.borrow_mut().modal = true;
    lay_out(&mut host);
    assert_eq!(seen(&log), vec![AreaInput::Focus(false)]);
    // The pointer left the area under the dialog: one last Leave, then silence.
    send(&mut host, &mut fx, motion(60.0, 70.0));
    let told = seen(&log).len();
    send(&mut host, &mut fx, motion(61.0, 71.0));
    send(&mut host, &mut fx, press(60.0, 70.0));
    send(&mut host, &mut fx, key_down(0x61, 30, Some("a")));
    assert_eq!(seen(&log).len(), told);
}

/// The area took every press on a notice drawn over it.
#[test]
fn a_notice_over_the_area_takes_the_pointer() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    host.asks.notice = Some(Notice {
        icon: "check",
        text: "a notice".to_owned(),
        kind: NoticeKind::Info,
    });
    lay_out(&mut host);
    lay_out(&mut host);
    send(&mut host, &mut fx, press(230.0, 140.0));
    send(&mut host, &mut fx, release(230.0, 140.0));
    assert!(seen(&log).is_empty(), "{:?}", seen(&log));
    assert!(host.notice().is_none(), "the click closed it");
}

/// The page asks for its menu on the press: the menu hangs at the pointer,
/// and the area is not left holding the button.
#[test]
fn a_menu_opened_on_a_held_press_releases_the_area() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    send(&mut host, &mut fx, press(60.0, 70.0));
    host.asks.menu = Some((page(), vec![crate::menu::MenuItem::section("a")]));
    host.asks.menu_at_pointer = true;
    host.settle(&mut fx);
    let hung = |fx: &Recorder| fx.popups.last().map(|(p, _)| (p.anchor.x, p.anchor.y));
    assert_eq!(hung(&fx), Some((60.0, 70.0)));
    let told = seen(&log);
    let last = told.len();
    assert!(
        matches!(
            told[last - 2..],
            [
                AreaInput::Button { pressed: false, .. },
                AreaInput::Pointer {
                    phase: PointerPhase::Leave,
                    ..
                }
            ]
        ),
        "{told:?}"
    );
    // The pointer moved over the window while the menu was open: the next
    // menu hangs where its own press was.
    send(&mut host, &mut fx, motion(80.0, 80.0));
    host.menu = None;
    send(&mut host, &mut fx, motion(100.0, 90.0));
    send(&mut host, &mut fx, press(100.0, 90.0));
    host.asks.menu = Some((page(), vec![crate::menu::MenuItem::section("a")]));
    host.asks.menu_at_pointer = true;
    host.settle(&mut fx);
    assert_eq!(hung(&fx), Some((100.0, 90.0)));
}
