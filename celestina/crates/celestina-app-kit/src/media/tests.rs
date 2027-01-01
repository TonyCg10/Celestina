//! Tests of the zoom, the idle clock, the reveal and the slide: the anchor
//! maths, the clamps, the pins and the timelines.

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

fn ladder() -> celestina_ui::MotionMs {
    celestina_paint::Theme::dark().motion
}

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn the_backdrop_fades_in_while_the_picture_grows() {
    let start = t0();
    let reveal = Reveal::open(start, true, false, &ladder());
    let at = |t| reveal.at(start + ms(t));
    assert_eq!((at(0).grow, at(0).backdrop), (0.0, 0.0));
    assert!(at(60).grow > 0.0 && at(60).grow < 1.0);
    assert_eq!(at(60).backdrop, at(60).grow, "the two move together");
    assert_eq!((at(120).grow, at(120).backdrop), (1.0, 1.0));
    assert!(!reveal.settled(start + ms(119)));
    assert!(reveal.settled(start + ms(120)));
}

#[test]
fn without_a_cell_the_picture_and_the_backdrop_fade_in_together() {
    let start = t0();
    let reveal = Reveal::open(start, false, false, &ladder());
    let mid = reveal.at(start + ms(60));
    assert_eq!(mid.grow, 1.0);
    assert!(mid.backdrop > 0.0 && mid.picture == mid.backdrop);
    assert!(reveal.settled(start + ms(120)));
}

#[test]
fn reduced_motion_drops_the_grow_and_keeps_a_short_fade() {
    let start = t0();
    let reveal = Reveal::open(start, true, true, &ladder());
    assert_eq!(reveal.at(start).grow, 1.0);
    assert_eq!(reveal.at(start).backdrop, 0.0);
    assert_eq!(reveal.at(start + ms(70)).backdrop, 1.0);
    assert!(reveal.settled(start + ms(70)));
    let half = reveal.at(start + ms(35)).picture;
    assert!(
        half > 0.0 && half < 1.0,
        "the picture fades, it does not pop"
    );
    let mut closing = reveal;
    closing.close(start + ms(500), true);
    assert_eq!(closing.at(start + ms(500)).grow, 1.0, "no shrink");
    assert!(closing.at(start + ms(535)).picture < 1.0);
    assert!(closing.closed(start + ms(570)));
}

#[test]
fn closing_takes_the_backdrop_away_while_it_shrinks_to_the_cell() {
    let start = t0();
    let mut reveal = Reveal::open(start, true, false, &ladder());
    let shut = start + ms(1000);
    reveal.close(shut, true);
    let at = |t| reveal.at(shut + ms(t));
    assert_eq!((at(0).grow, at(0).backdrop), (1.0, 1.0));
    assert!(at(60).grow > 0.0 && at(60).grow < 1.0);
    assert_eq!(at(60).backdrop, at(60).grow, "the two move together");
    assert_eq!((at(120).grow, at(120).backdrop), (0.0, 0.0));
    assert!(!reveal.closed(shut + ms(119)));
    assert!(reveal.closed(shut + ms(120)));
}

#[test]
fn closing_without_a_visible_cell_fades_the_picture_where_it_stands() {
    let start = t0();
    let mut reveal = Reveal::open(start, true, false, &ladder());
    let shut = start + ms(1000);
    reveal.close(shut, false);
    let mid = reveal.at(shut + ms(45));
    assert!(mid.picture > 0.0 && mid.picture < 1.0 && mid.grow == 1.0);
    assert_eq!(mid.backdrop, mid.picture);
    assert!(reveal.closed(shut + ms(90)));
    assert!(!reveal.closed(shut + ms(89)));
}

#[test]
fn closing_in_the_middle_of_the_grow_turns_back_from_there() {
    let start = t0();
    let mut reveal = Reveal::open(start, true, false, &ladder());
    let here = reveal.at(start + ms(50));
    reveal.close(start + ms(50), true);
    assert_eq!(reveal.at(start + ms(50)).grow, here.grow);
    assert_eq!(reveal.at(start + ms(50)).backdrop, here.backdrop);
    assert!(reveal.at(start + ms(75)).grow < here.grow);
    assert_eq!(reveal.at(start + ms(170)).grow, 0.0);
    assert!(reveal.closed(start + ms(170)));
}

#[test]
fn the_slide_glides_one_item_and_never_flies_past_more() {
    let start = t0();
    let mut slide = Slide::at_rest(3);
    assert_eq!(slide.at(start), 3.0);
    slide.go(4, start, false, &ladder());
    let mid = slide.at(start + ms(50));
    assert!(mid > 3.0 && mid < 4.0 && slide.moving(start + ms(50)));
    assert_eq!(slide.at(start + ms(120)), 4.0);
    assert!(!slide.moving(start + ms(120)));
    // Asked again half way: it turns from where it is.
    slide.go(5, start + ms(300), false, &ladder());
    assert_eq!(slide.at(start + ms(300)), 4.0);
    slide.go(6, start + ms(300), false, &ladder());
    assert_eq!(slide.at(start + ms(300)), 5.0, "at most one item behind");
    slide.go(2, start + ms(900), false, &ladder());
    assert_eq!(slide.at(start + ms(900)), 3.0);
}

#[test]
fn reduced_motion_slides_at_once() {
    let start = t0();
    let mut slide = Slide::at_rest(0);
    slide.go(1, start, true, &ladder());
    assert_eq!(slide.at(start), 1.0);
    assert!(!slide.moving(start));
}
