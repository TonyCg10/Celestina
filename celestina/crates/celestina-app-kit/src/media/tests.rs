//! Tests of the zoom, the idle clock and the grow: the anchor maths, the
//! clamps, the pins and the 200 ms travel.

use super::*;

const VIEW: Size = (800.0, 600.0);
const PICTURE: Size = (400.0, 300.0);

fn at(r: Rect, f: (f32, f32)) -> (f32, f32) {
    (r.x + f.0 * r.w, r.y + f.1 * r.h)
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn wheel_zoom_keeps_the_anchor_fixed() {
    let mut z = ZoomState::default();
    let anchor = (200.0, 150.0);
    let before = z.transform(VIEW, PICTURE);
    let under = (
        (anchor.0 - before.x) / before.w,
        (anchor.1 - before.y) / before.h,
    );
    z.wheel(3.0, anchor, VIEW, PICTURE);
    assert!(near(z.level, 1.15_f32.powi(3)), "{}", z.level);
    let now = at(z.transform(VIEW, PICTURE), under);
    assert!(near(now.0, anchor.0) && near(now.1, anchor.1), "{now:?}");
    z.wheel(-1.0, anchor, VIEW, PICTURE);
    let now = at(z.transform(VIEW, PICTURE), under);
    assert!(near(now.0, anchor.0) && near(now.1, anchor.1), "{now:?}");
}

#[test]
fn zoom_clamps_between_1_and_8() {
    let mut z = ZoomState::default();
    z.wheel(100.0, (400.0, 300.0), VIEW, PICTURE);
    assert_eq!(z.level, ZoomState::MAX);
    z.wheel(-100.0, (400.0, 300.0), VIEW, PICTURE);
    assert_eq!(z.level, ZoomState::MIN);
    assert!(z.is_fit());
    z.wheel(f32::NAN, (400.0, 300.0), VIEW, PICTURE);
    assert!(z.is_fit(), "a broken wheel changes nothing");
}

#[test]
fn double_click_toggles_fit_and_2x_at_point() {
    let mut z = ZoomState::default();
    let point = (600.0, 450.0);
    let before = z.transform(VIEW, PICTURE);
    let under = (
        (point.0 - before.x) / before.w,
        (point.1 - before.y) / before.h,
    );
    z.toggle(point, VIEW, PICTURE);
    assert_eq!(z.level, 2.0);
    let now = at(z.transform(VIEW, PICTURE), under);
    assert!(near(now.0, point.0) && near(now.1, point.1), "{now:?}");
    z.toggle(point, VIEW, PICTURE);
    assert!(z.is_fit());
    assert_eq!(z.transform(VIEW, PICTURE), Rect::whole(VIEW));
}

#[test]
fn pan_cannot_leave_the_picture() {
    let mut z = ZoomState::default();
    z.pan((50.0, 50.0), VIEW, PICTURE);
    assert!(z.is_fit(), "no pan at fit");
    z.wheel(100.0, (400.0, 300.0), VIEW, PICTURE);
    z.pan((1e6, 1e6), VIEW, PICTURE);
    let r = z.transform(VIEW, PICTURE);
    assert!(near(r.x, 0.0) && near(r.y, 0.0), "{r:?}");
    z.pan((-1e6, -1e6), VIEW, PICTURE);
    let r = z.transform(VIEW, PICTURE);
    assert!(near(r.x + r.w, VIEW.0) && near(r.y + r.h, VIEW.1), "{r:?}");
}

#[test]
fn a_zoomed_out_picture_stays_centred() {
    let mut z = ZoomState::default();
    let r = z.transform((800.0, 600.0), (100.0, 100.0));
    assert!(near(r.w, 600.0) && near(r.x, 100.0), "{r:?}");
    z.pan((30.0, 0.0), (800.0, 600.0), (100.0, 100.0));
    assert_eq!(z.transform((800.0, 600.0), (100.0, 100.0)), r);
}

#[test]
fn settling_is_stamped_by_the_last_change() {
    let mut z = ZoomState::default();
    assert!(z.settled_since().is_none());
    z.wheel(1.0, (10.0, 10.0), VIEW, PICTURE);
    assert!(z.settled_since().is_some());
}

fn t0() -> Instant {
    Instant::now()
}

#[test]
fn idle_hides_after_2500ms_unless_pinned() {
    let start = t0();
    let ms = Duration::from_millis;
    let mut clock = IdleClock::new(ms(2500));
    clock.poke(start);
    assert!(clock.visible(start + ms(2499)));
    assert!(!clock.visible(start + ms(2500)));
    assert_eq!(clock.next_deadline(start), Some(start + ms(2500)));
    assert_eq!(clock.next_deadline(start + ms(2600)), None);
    for pin in [Pin::Paused, Pin::Menu, Pin::Focus] {
        clock.pin(pin);
        assert!(clock.visible(start + ms(9000)), "{pin:?}");
        assert_eq!(clock.next_deadline(start), None, "{pin:?}");
        clock.unpin(pin);
        assert!(!clock.visible(start + ms(9000)), "{pin:?}");
    }
    clock.pin(Pin::Menu);
    clock.pin(Pin::Focus);
    clock.unpin(Pin::Menu);
    assert!(clock.visible(start + ms(9000)), "one pin left");
}

#[test]
fn motion_brings_chrome_back() {
    let start = t0();
    let ms = Duration::from_millis;
    let mut clock = IdleClock::new(ms(2500));
    clock.poke(start);
    assert!(!clock.visible(start + ms(3000)));
    clock.poke(start + ms(3000));
    assert!(clock.visible(start + ms(5000)));
    assert!(!clock.visible(start + ms(5500)));
}

fn cell() -> Rect {
    Rect {
        x: 100.0,
        y: 80.0,
        w: 170.0,
        h: 170.0,
    }
}

fn window() -> Rect {
    Rect::whole((1000.0, 700.0))
}

#[test]
fn grow_goes_from_cell_to_window_in_200ms() {
    let start = t0();
    let mut grow = GrowFrom::new(cell(), window(), Duration::from_millis(200));
    grow.begin(start, false);
    assert_eq!(grow.at(start), (cell(), 12.0));
    let (mid, radius) = grow.at(start + Duration::from_millis(100));
    assert!(mid.w > cell().w && mid.w < window().w, "{mid:?}");
    assert!(radius > 0.0 && radius < 12.0, "{radius}");
    assert_eq!(grow.at(start + Duration::from_millis(200)), (window(), 0.0));
    assert!(grow.is_done(start + Duration::from_millis(200)));
    assert!(!grow.is_done(start + Duration::from_millis(199)));
}

#[test]
fn reduced_motion_grows_at_once() {
    let start = t0();
    let mut grow = GrowFrom::new(cell(), window(), Duration::from_millis(200));
    grow.begin(start, true);
    assert_eq!(grow.at(start), (window(), 0.0));
    assert!(grow.is_done(start));
}

#[test]
fn reverse_shrinks_from_where_it_is_back_to_the_cell() {
    let start = t0();
    let ms = Duration::from_millis;
    let mut grow = GrowFrom::new(cell(), window(), ms(200));
    grow.begin(start, false);
    let (here, _) = grow.at(start + ms(100));
    grow.reverse(start + ms(100));
    assert_eq!(grow.at(start + ms(100)).0, here);
    assert_eq!(grow.at(start + ms(300)), (cell(), 12.0));
}
