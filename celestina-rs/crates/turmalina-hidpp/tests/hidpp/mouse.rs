//! Chunk 5 tests: controls, DPI, SmartShift, hi-res and thumb wheels, control names.
use crate::common::{Emu, KEYBOARD, MOUSE};
use turmalina_hidpp::{controls, dpi, names, thumb_wheel, wheel, Event, FeatureTable, Link};

fn mouse() -> (Link<Emu>, FeatureTable) {
    let mut l = Link::new(Emu::new(&[KEYBOARD, MOUSE]));
    let t = FeatureTable::read(&mut l, 2).unwrap();
    (l, t)
}

fn event(slot: u8, index: u8, function: u8, data: &[u8]) -> Event {
    let mut r = vec![0x11, slot, index, function << 4];
    r.extend_from_slice(data);
    r.resize(20, 0);
    Event::from_report(&r).unwrap()
}

#[test]
fn controls_of_the_mouse_from_the_dump() {
    let (mut l, t) = mouse();
    let c = controls::list(&mut l, 2, &t).unwrap();
    assert_eq!(c.len(), 8);
    // The plan counted 5; the dump has six with raw XY, the sixth is the virtual gesture button.
    assert_eq!(c.iter().filter(|c| c.raw_xy).count(), 6);
    assert_eq!(c.iter().filter(|c| c.raw_xy && !c.virtual_).count(), 5);
    let gesture = c.iter().find(|c| c.cid == 0xc3).unwrap();
    assert_eq!(gesture.task, 0x00a9);
    assert!(gesture.divertable && gesture.reprogrammable && !gesture.virtual_);
    let v = c.iter().find(|c| c.cid == 0xd7).unwrap();
    assert!(v.virtual_ && v.force_raw_xy && !v.reprogrammable);
    let left = c.iter().find(|c| c.cid == 0x50).unwrap();
    assert!(!left.divertable && !left.raw_xy);
}

#[test]
fn controls_of_the_keyboard_are_21() {
    let mut l = Link::new(Emu::new(&[KEYBOARD]));
    let t = FeatureTable::read(&mut l, 1).unwrap();
    let c = controls::list(&mut l, 1, &t).unwrap();
    assert_eq!(c.len(), 21);
    assert_eq!(c.iter().filter(|c| c.reprogrammable).count(), 17);
    assert!(c.iter().all(|c| !c.raw_xy));
}

#[test]
fn dpi_list_is_200_to_8000_step_50() {
    let (mut l, t) = mouse();
    let r = dpi::range(&mut l, 2, &t).unwrap();
    assert_eq!((r.min, r.max, r.step), (200, 8000, 50));
}

#[test]
fn dpi_list_parses_plain_values() {
    let r = dpi::parse_list(&[0x03, 0x20, 0x06, 0x40, 0x0c, 0x80, 0, 0]).unwrap();
    assert_eq!((r.min, r.max, r.step), (800, 3200, 800));
    assert!(dpi::parse_list(&[0xe0, 0x32]).is_none());
}

#[test]
fn dpi_current_is_800() {
    let (mut l, t) = mouse();
    let d = dpi::get(&mut l, 2, &t).unwrap();
    assert_eq!((d.current, d.default), (800, 1000));
}

#[test]
fn dpi_set_writes_sensor_and_value() {
    let (mut l, t) = mouse();
    dpi::set(&mut l, 2, &t, 1600).unwrap();
    let sent = l.transport().sent.last().unwrap().clone();
    let idx = t.index_of(0x2201).unwrap();
    assert_eq!(&sent[..8], &[0x11, 2, idx, 0x3a, 0x00, 0x06, 0x40, 0x00]);
}

#[test]
fn divert_request_bytes() {
    assert_eq!(
        controls::divert_params(0x00c3, true, Some(true)),
        [0x00, 0xc3, 0x33, 0, 0]
    );
    assert_eq!(
        controls::divert_params(0x0052, true, None),
        [0x00, 0x52, 0x03, 0, 0]
    );
    assert_eq!(
        controls::divert_params(0x0052, false, Some(false)),
        [0x00, 0x52, 0x22, 0, 0]
    );
    let (mut l, t) = mouse();
    let c = controls::list(&mut l, 2, &t).unwrap();
    let gesture = c.iter().find(|c| c.cid == 0xc3).unwrap();
    controls::divert(&mut l, 2, &t, gesture, true, true).unwrap();
    let sent = l.transport().sent.last().unwrap().clone();
    let idx = t.index_of(0x1b04).unwrap();
    assert_eq!(&sent[..9], &[0x11, 2, idx, 0x3a, 0x00, 0xc3, 0x33, 0, 0]);
    let left = c.iter().find(|c| c.cid == 0x50).unwrap();
    assert!(controls::divert(&mut l, 2, &t, left, true, false).is_err());
}

#[test]
fn pressed_event_lists_cids() {
    let (_, t) = mouse();
    let idx = t.index_of(0x1b04).unwrap();
    let e = event(2, idx, 0, &[0x00, 0xc3, 0x00, 0x52, 0, 0, 0, 0]);
    assert_eq!(
        controls::event(&t, &e),
        Some(controls::ControlEvent::Pressed(vec![0x00c3, 0x0052]))
    );
    let released = event(2, idx, 0, &[0; 8]);
    assert_eq!(
        controls::event(&t, &released),
        Some(controls::ControlEvent::Pressed(vec![]))
    );
    assert_eq!(controls::event(&t, &event(2, idx + 1, 0, &[0; 8])), None);
}

#[test]
fn raw_xy_is_signed() {
    let (_, t) = mouse();
    let idx = t.index_of(0x1b04).unwrap();
    let e = event(2, idx, 1, &[0xff, 0xfe, 0x00, 0x05]);
    assert_eq!(
        controls::event(&t, &e),
        Some(controls::ControlEvent::RawXy(-2, 5))
    );
    let answer = Event::from_report(&{
        let mut r = vec![0x11, 2, idx, 0x1a];
        r.resize(20, 0);
        r
    })
    .unwrap();
    assert_eq!(controls::event(&t, &answer), None);
}

#[test]
fn smartshift_ff_means_never() {
    let (mut l, t) = mouse();
    let s = wheel::get_smartshift(&mut l, 2, &t).unwrap();
    assert!(s.ratchet);
    assert_eq!(s.auto_disengage, None);
    assert_eq!(s.default_disengage, 10);
    let new = wheel::SmartShift {
        ratchet: false,
        auto_disengage: Some(30),
        default_disengage: 10,
    };
    wheel::set_smartshift(&mut l, 2, &t, &new).unwrap();
    let sent = l.transport().sent.last().unwrap().clone();
    assert_eq!(&sent[4..6], &[1, 30]);
    let never = wheel::SmartShift {
        ratchet: true,
        auto_disengage: None,
        default_disengage: 10,
    };
    wheel::set_smartshift(&mut l, 2, &t, &never).unwrap();
    assert_eq!(&l.transport().sent.last().unwrap()[4..6], &[2, 0xff]);
}

#[test]
fn hires_wheel_mode_round_trips() {
    let (mut l, t) = mouse();
    let m = wheel::get_hires(&mut l, 2, &t).unwrap();
    assert_eq!((m.divert, m.high_res, m.invert), (false, false, false));
    let new = wheel::HiresMode {
        high_res: true,
        invert: true,
        ..m
    };
    wheel::set_hires(&mut l, 2, &t, &new).unwrap();
    let idx = t.index_of(0x2121).unwrap();
    let sent = l.transport().sent.last().unwrap().clone();
    assert_eq!(&sent[..5], &[0x11, 2, idx, 0x2a, 0x06]);
}

#[test]
fn thumb_wheel_reads_sets_and_decodes_rotation() {
    let (mut l, t) = mouse();
    let w = thumb_wheel::get(&mut l, 2, &t).unwrap();
    assert_eq!((w.divert, w.invert), (false, false));
    thumb_wheel::set(
        &mut l,
        2,
        &t,
        &thumb_wheel::ThumbWheel {
            divert: true,
            invert: true,
        },
    )
    .unwrap();
    let idx = t.index_of(0x2150).unwrap();
    assert_eq!(
        &l.transport().sent.last().unwrap()[..6],
        &[0x11, 2, idx, 0x2a, 1, 1]
    );
    let e = event(2, idx, 0, &[0xff, 0xf6, 0, 0]);
    assert_eq!(thumb_wheel::event(&t, &e), Some(-10));
}

#[test]
fn control_names_are_stable_ids() {
    assert_eq!(names::control_name(0x52), Some("middle"));
    assert_eq!(names::control_name(0x53), Some("back"));
    assert_eq!(names::control_name(0x56), Some("forward"));
    assert_eq!(names::control_name(0xc3), Some("gesture"));
    assert_eq!(names::control_name(0xc4), Some("wheel_mode"));
    assert_eq!(names::control_name(0xd7), Some("virtual_gesture"));
    assert_eq!(names::control_name(0xc7), Some("brightness_down"));
    assert_eq!(names::control_name(0xe9), Some("volume_up"));
    assert_eq!(names::control_name(0x7777), None);
    let keyboard_named = [
        0xc7, 0xc8, 0xe2, 0xe3, 0x103, 0x108, 0x11c, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0x0a,
        0x10a, 0xea, 0x6f,
    ];
    assert!(keyboard_named
        .iter()
        .all(|c| names::control_name(*c).is_some()));
}
