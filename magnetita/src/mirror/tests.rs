//! The mirror window's tests: input mapping, merged drags, the title, the
//! link states and quitting with the window.

use std::{
    io,
    sync::{mpsc, Arc, Mutex},
    thread::JoinHandle,
};

use celestina_app::{PointerPhase, RawInput, WindowId};
use magnetita_client::{
    lifecycle::Guard,
    mirror_input::{self, InputQueue, MirrorSink, Outbound},
};

use super::{
    input::{qt_key, Mapping},
    link::{is_picture, units, MirrorLink},
    LinkOutcome, Mirror, Stage,
};
use crate::copy::mirror as copy;

const BTN_LEFT: u32 = 0x110;

/// A link that does nothing: the tests drive the mirror by hand.
struct Quiet;

impl MirrorLink for Quiet {
    fn watch(&self, _guard: &Guard, _on_change: &mut dyn FnMut(String)) {}

    fn input(&self) -> io::Result<(InputQueue, JoinHandle<()>)> {
        Err(io::Error::other("no input in the tests"))
    }

    fn phone_name(&self) -> Option<String> {
        None
    }
}

fn mapping() -> Mapping {
    Mapping {
        window: (360.0, 780.0),
        picture: (720, 1560),
        touching: false,
        wheel: 0.0,
    }
}

fn button(button: u32, pressed: bool) -> RawInput {
    RawInput::Button {
        button,
        pressed,
        x: 10.0,
        y: 10.0,
    }
}

fn global(action: &str) -> Outbound {
    Outbound::Global(action.to_owned())
}

#[test]
fn buttons_map_to_back_home_recents() {
    let mut map = mapping();
    assert_eq!(map.ops(button(0x111, true)), [global("Back")]);
    assert_eq!(map.ops(button(0x113, true)), [global("Back")]);
    assert_eq!(map.ops(button(0x112, true)), [global("Home")]);
    assert_eq!(map.ops(button(0x114, true)), [global("Recents")]);
    assert!(
        map.ops(button(0x111, false)).is_empty(),
        "a release is not sent"
    );
}

#[test]
fn f1_f2_f3_map_to_back_home_recents() {
    let mut map = mapping();
    let key = |keysym, pressed| RawInput::Key { keysym, pressed };
    assert_eq!(map.ops(key(0xffbe, true)), [global("Back")]);
    assert_eq!(map.ops(key(0xffbf, true)), [global("Home")]);
    assert_eq!(map.ops(key(0xffc0, true)), [global("Recents")]);
    assert!(map.ops(key(0xffbe, false)).is_empty());
    assert_eq!(
        map.ops(key(u32::from(b'a'), true)),
        [Outbound::Key {
            keycode: 29,
            pressed: true
        }]
    );
    assert_eq!(qt_key(0xff0d), Some(0x0100_0004), "Return");
}

#[test]
fn a_touch_lands_in_the_picture_pixels() {
    let mut map = mapping();
    let down = map.ops(RawInput::Button {
        button: BTN_LEFT,
        pressed: true,
        x: 180.0,
        y: 900.0,
    });
    assert_eq!(
        down,
        [Outbound::Touch {
            action: 0,
            x: 360,
            y: 1559
        }],
        "half the width, clamped to the last row"
    );
    let mut waiting = Mapping::default();
    assert!(
        waiting.ops(button(BTN_LEFT, true)).is_empty(),
        "no picture yet"
    );
}

#[test]
fn a_touch_skips_the_letterbox() {
    // A window twice as wide as the picture's shape: the picture fills the
    // middle half, from x 180 to 540.
    let mut map = Mapping {
        window: (720.0, 780.0),
        ..mapping()
    };
    let down = map.ops(RawInput::Button {
        button: BTN_LEFT,
        pressed: true,
        x: 360.0,
        y: 390.0,
    });
    assert_eq!(
        down,
        [Outbound::Touch {
            action: 0,
            x: 360,
            y: 780
        }]
    );
}

#[test]
fn a_touchpad_swipes_once_per_notch_of_travel() {
    let mut map = mapping();
    let scroll = |dy: f32| RawInput::Wheel {
        dx: 0.0,
        dy,
        x: 180.0,
        y: 390.0,
    };
    for _ in 0..7 {
        assert!(map.ops(scroll(2.0)).is_empty(), "under a notch");
    }
    let swipe = map.ops(scroll(2.0));
    assert_eq!(swipe.len(), 8, "down, six moves, up");
    assert!(map.ops(scroll(2.0)).is_empty(), "the count starts again");
}

/// The worker's first send waits until the whole drag is queued, so the
/// queue holds every move at once and merges them.
struct Gated {
    gate: Arc<Mutex<Option<mpsc::Receiver<()>>>>,
    sent: mpsc::Sender<Outbound>,
}

impl MirrorSink for Gated {
    fn send(&mut self, op: &Outbound) -> Result<(), String> {
        if let Some(gate) = self.gate.lock().map_err(|e| e.to_string())?.take() {
            gate.recv().map_err(|e| e.to_string())?;
        }
        self.sent.send(op.clone()).map_err(|e| e.to_string())
    }
}

#[test]
fn drags_are_merged() -> Result<(), String> {
    let (open, gate) = mpsc::channel();
    let (sent, got) = mpsc::channel();
    let gate = Arc::new(Mutex::new(Some(gate)));
    let (queue, worker) = mirror_input::spawn(move || {
        Ok(Gated {
            gate: Arc::clone(&gate),
            sent: sent.clone(),
        })
    })
    .map_err(|e| e.to_string())?;
    let mut mirror = Mirror::new(Arc::new(Quiet));
    mirror.connect_input(queue, None);
    mirror.window_size.set((360.0, 780.0));
    mirror.apply_link("streaming|/run/x.h264|720 1560");
    mirror.input(RawInput::Button {
        button: BTN_LEFT,
        pressed: true,
        x: 0.0,
        y: 0.0,
    });
    for step in 1..=20 {
        mirror.input(RawInput::Pointer {
            x: step as f32,
            y: 0.0,
            phase: PointerPhase::Motion,
        });
    }
    mirror.input(RawInput::Button {
        button: BTN_LEFT,
        pressed: false,
        x: 20.0,
        y: 0.0,
    });
    open.send(()).map_err(|e| e.to_string())?;
    drop(mirror);
    worker.join().map_err(|_| "the input worker panicked")?;
    let touches: Vec<Outbound> = got.try_iter().collect();
    assert_eq!(
        touches,
        [
            Outbound::Touch {
                action: 0,
                x: 0,
                y: 0
            },
            Outbound::Touch {
                action: 1,
                x: 40,
                y: 0
            },
            Outbound::Touch {
                action: 2,
                x: 40,
                y: 0
            },
        ]
    );
    Ok(())
}

#[test]
fn mirror_only_quits_with_the_mirror() {
    let mut mirror = Mirror::new(Arc::new(Quiet));
    mirror.opened(WindowId(1));
    let other = mirror.closed(WindowId(7));
    assert!(!other.quit, "another window's close is not the mirror's");
    let closed = mirror.closed(WindowId(1));
    assert!(closed.quit);
    assert_eq!(mirror.window(), None);
    let mut kept = Mirror::hosted(Arc::new(Quiet));
    kept.opened(WindowId(1));
    assert!(!kept.closed(WindowId(1)).quit, "a main window stays");
}

#[test]
fn the_title_starts_with_espejo() {
    let mirror = Mirror::new(Arc::new(Quiet));
    assert!(mirror.title().starts_with("Espejo"));
    assert_eq!(copy::title(Some("Pixel")), "Espejo · Pixel");
    assert!(copy::title(Some("Pixel")).starts_with(copy::TITLE));
}

#[test]
fn the_stream_ending_ends_the_mirror() {
    let mut mirror = Mirror::new(Arc::new(Quiet));
    assert_eq!(mirror.apply_link("connecting||"), LinkOutcome::Same);
    assert_eq!(*mirror.stage(), Stage::Connecting);
    assert_eq!(
        mirror.apply_link("streaming|/run/x.h264|720 1560"),
        LinkOutcome::Changed
    );
    mirror.opened(WindowId(3));
    assert_eq!(
        mirror.apply_link("streaming|/run/y.h264|1560 720"),
        LinkOutcome::Reopen(WindowId(3)),
        "a rotation opens the window again at its new fit"
    );
    assert_eq!(mirror.apply_link("idle||"), LinkOutcome::Ended);
}

#[test]
fn a_failure_is_said_over_the_picture() {
    let mut mirror = Mirror::new(Arc::new(Quiet));
    assert_eq!(mirror.apply_link("failed||"), LinkOutcome::Changed);
    assert!(matches!(mirror.stage(), Stage::Failed(line) if !line.is_empty()));
}

#[test]
fn a_failure_with_a_reason_says_it_in_spanish() {
    let mut mirror = Mirror::new(Arc::new(Quiet));
    mirror.apply_link("failed|||timeout|");
    assert!(matches!(mirror.stage(), Stage::Failed(line) if *line == copy::failed("timeout")));
    assert!(copy::failed("timeout").ends_with(&copy::reason("timeout")));
}

#[test]
fn a_phone_without_touches_gets_a_line() {
    let mut mirror = Mirror::new(Arc::new(Quiet));
    assert_eq!(mirror.input_line(), None);
    mirror.apply_link("streaming|/run/x.h264|720 1560||off");
    assert_eq!(mirror.input_line(), Some(copy::INPUT_OFF));
    mirror.apply_link("streaming|/run/x.h264|720 1560||");
    assert_eq!(mirror.input_line(), None);
}

#[test]
fn the_fake_paces_by_coded_picture() {
    let stream = [
        0, 0, 0, 1, 0x67, 9, // SPS
        0, 0, 1, 0x68, 9, // PPS
        0, 0, 1, 0x65, 9, 9, // IDR slice
        0, 0, 1, 0x41, 9, // slice
    ];
    let pieces = units(&stream);
    assert_eq!(pieces.len(), 4);
    assert_eq!(pieces.concat(), stream, "nothing lost or added");
    let pictures: Vec<bool> = pieces.iter().map(|unit| is_picture(unit)).collect();
    assert_eq!(pictures, [false, false, true, true]);
}

#[test]
fn a_hosted_mirror_opens_again_for_the_next_stream() {
    let mut mirror = Mirror::hosted(Arc::new(Quiet));
    mirror.apply_link("streaming|/run/x.h264|720 1560");
    mirror.opened(WindowId(3));
    assert_eq!(mirror.apply_link("idle||"), LinkOutcome::Ended);
    assert!(!mirror.quits_when_over(), "the main window stays");
    assert_eq!(*mirror.stage(), Stage::Connecting);
    // The handler takes the window it closes.
    mirror.window = None;
    assert_eq!(mirror.apply_link("connecting||"), LinkOutcome::Same);
    assert_eq!(
        mirror.apply_link("streaming|/run/x.h264|720 1560"),
        LinkOutcome::Changed
    );
    assert_eq!(
        mirror.sized_for,
        Some((720, 1560)),
        "a new window is fitted"
    );
}

#[test]
fn closing_the_main_window_keeps_an_open_mirror() {
    let mut mirror = Mirror::hosted(Arc::new(Quiet));
    assert!(!mirror.outlive_main(), "no mirror: the close quits");
    mirror.opened(WindowId(1));
    assert!(mirror.outlive_main());
    assert!(mirror.quits_when_over());
    assert!(mirror.closed(WindowId(1)).quit);
}

#[test]
fn only_one_process_shows_the_mirror() {
    let dir = std::env::temp_dir().join(format!("magnetita-claim-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&dir).is_ok());
    let link = || Arc::new(crate::mirror::link::FakeLink::new(dir.clone(), None));
    let mut first = Mirror::hosted(link());
    let mut second = Mirror::hosted(link());
    assert!(first.claim());
    assert!(!second.claim());
    first.opened(WindowId(1));
    first.closed(WindowId(1));
    assert!(second.claim(), "a closed mirror frees the lock");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_closed_window_stays_closed_until_the_stream_ends() {
    let mut mirror = Mirror::hosted(Arc::new(Quiet));
    mirror.apply_link("streaming|/run/x.h264|720 1560");
    mirror.opened(WindowId(3));
    mirror.closed(WindowId(3));
    assert_eq!(
        mirror.apply_link("streaming|/run/y.h264|1560 720"),
        LinkOutcome::Changed,
        "a turn does not bring it back"
    );
    assert_eq!(mirror.apply_link("idle||"), LinkOutcome::Ended);
    mirror.apply_link("streaming|/run/y.h264|1560 720");
    assert_eq!(mirror.sized_for, Some((1560, 720)));
}
