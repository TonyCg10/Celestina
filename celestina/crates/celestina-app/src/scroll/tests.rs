//! The scroll area's tests: the follower and the state are pure; `follow`
//! runs through the host's test helpers (it needs a tick over a layout).

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use celestina_paint::Role;
use celestina_settings::Appearance;
use celestina_tokens::spacing;
use celestina_ui::{view, Key, UiEvent, View, ViewKind};
use celestina_wayland::{InputEvent, Modifiers};

use super::*;
use crate::{
    app::{AppCx, Effects, TickCx, ViewCx, WindowOptions},
    host::Host,
    App,
};

const XKB_KEY_TAB: u32 = 0xff09;
const VIEWPORT: f32 = 100.0;
const ROW: f32 = 40.0;
const ROWS: usize = 10;

fn area() -> Key {
    Key::named("area")
}

fn state(content: f32, viewport: f32) -> ScrollState {
    let mut state = ScrollState::new();
    state.set_extent(content, viewport);
    state
}

#[test]
fn the_wheel_moves_the_offset_within_the_extent() {
    let mut s = state(500.0, 200.0);
    let now = Instant::now();
    assert!(s.wheel(120.0));
    assert!(!s.tick(now, true), "reduced motion arrives at once");
    assert_eq!(s.offset(), 120.0);
    assert!(s.wheel(1000.0));
    s.tick(now, true);
    assert_eq!(s.offset(), 300.0, "stops at the end of the content");
    assert!(!s.wheel(10.0), "already at the end");
    assert!(s.wheel(-1000.0));
    s.tick(now, true);
    assert_eq!(s.offset(), 0.0);
    assert!(!s.wheel(-1.0), "already at the start");
}

#[test]
fn a_burst_of_wheel_events_adds_up_and_the_offset_glides_to_it() {
    let mut s = state(1000.0, 200.0);
    let t0 = Instant::now();
    assert!(s.wheel(100.0));
    assert!(s.wheel(100.0));
    // The first tick of a glide only starts its clock.
    assert!(s.tick(t0, false));
    assert_eq!(s.offset(), 0.0);
    assert!(s.tick(t0 + Duration::from_millis(90), false));
    assert!(s.offset() > 100.0 && s.offset() < 200.0, "{}", s.offset());
    // The glide lands on the target and rests.
    assert!(!s.tick(t0 + Duration::from_millis(200), false));
    assert_eq!(s.offset(), 200.0);
    assert!(
        !s.tick(t0 + Duration::from_millis(400), false),
        "no frames at rest"
    );
}

fn gesture(touches: u64, lifts: u64, lifts_at_touch: u64, lift_velocity: f32) -> ScrollGesture {
    ScrollGesture {
        touch: true,
        touches,
        lifts,
        lifts_at_touch,
        lift_velocity,
    }
}

#[test]
fn a_touchpad_moves_the_offset_at_once_and_coasts_after_the_lift() {
    let mut s = state(10_000.0, 200.0);
    let t0 = Instant::now();
    s.wheel(30.0);
    s.take_gesture(gesture(1, 0, 0, 0.0));
    assert!(!s.tick(t0, false));
    assert_eq!(s.offset(), 30.0, "the fingers move it directly");
    // The lift arrives: it coasts on, slows down and stops.
    s.take_gesture(gesture(1, 1, 0, 2.0));
    let mut t = t0;
    let mut frames = 0;
    while s.tick(t, false) {
        t += Duration::from_millis(8);
        frames += 1;
        assert!(frames < 1000);
    }
    assert!(s.offset() > 300.0, "{}", s.offset());
    // A lift already seen does not coast again.
    let at = s.offset();
    s.take_gesture(gesture(1, 1, 0, 2.0));
    assert!(!s.tick(t, false));
    assert_eq!(s.offset(), at);
}

#[test]
fn a_flick_that_lifts_before_the_tick_still_coasts() {
    let mut s = state(10_000.0, 200.0);
    s.wheel(30.0);
    s.take_gesture(gesture(1, 1, 0, 2.0));
    assert!(s.tick(Instant::now(), false), "coasting");
}

#[test]
fn scroll_to_cancels_glide() {
    let mut s = state(10_000.0, 200.0);
    let t0 = Instant::now();
    s.wheel(30.0);
    s.take_gesture(gesture(1, 1, 0, 3.0));
    s.tick(t0, false);
    s.tick(t0 + Duration::from_millis(16), false);
    // A reveal mid-coast: the offset eases to the row and stays there.
    s.scroll_to_show(40.0, 80.0);
    let mut t = t0 + Duration::from_millis(16);
    while s.tick(t, false) {
        t += Duration::from_millis(8);
    }
    assert_eq!(s.offset(), 40.0);
    assert!(!s.tick(t + Duration::from_millis(100), false));
    assert_eq!(s.offset(), 40.0, "no tug-of-war");
}

#[test]
fn a_wheel_after_a_touchpad_glides_again() {
    let mut s = state(10_000.0, 200.0);
    s.wheel(30.0);
    s.take_gesture(gesture(1, 0, 0, 0.0));
    s.tick(Instant::now(), false);
    s.wheel(80.0);
    s.take_gesture(gesture(1, 0, 0, 0.0));
    assert!(s.tick(Instant::now(), false), "a wheel notch eases");
    assert_eq!(s.offset(), 30.0);
}

#[test]
fn a_wheel_turning_every_frame_keeps_moving() {
    let mut s = state(10_000.0, 200.0);
    let t0 = Instant::now();
    s.wheel(100.0);
    s.tick(t0, false);
    let mut last = s.offset();
    for frame in 1..=5u64 {
        s.wheel(100.0);
        s.tick(t0 + Duration::from_millis(16 * frame), false);
        assert!(s.offset() > last, "frame {frame}: {}", s.offset());
        last = s.offset();
    }
}

#[test]
fn a_wheel_from_the_app_after_a_flick_does_not_coast() {
    let mut s = state(10_000.0, 200.0);
    let t0 = Instant::now();
    s.wheel(30.0);
    s.take_gesture(gesture(1, 1, 0, 3.0));
    let mut t = t0;
    while s.tick(t, false) {
        t += Duration::from_millis(8);
    }
    let rest = s.offset();
    // A later lift with no new touchpad delta, and a wheel the app fed: it
    // eases there and stops, with no coast.
    s.wheel(80.0);
    s.take_gesture(gesture(1, 2, 0, 3.0));
    assert!(s.tick(t, false));
    assert!(!s.tick(t + Duration::from_millis(200), false), "no coast");
    assert_eq!(s.offset(), rest + 80.0);
}

#[test]
fn a_wheel_after_the_touchpad_scrolled_another_area_eases() {
    let mut s = state(10_000.0, 200.0);
    s.wheel(80.0);
    // The window: five touchpad deltas and a lift elsewhere, then a notch.
    let after_notch = ScrollGesture {
        touch: false,
        ..gesture(5, 1, 0, 3.0)
    };
    s.take_gesture(after_notch);
    let t = Instant::now();
    assert!(s.tick(t, false), "a notch eases");
    assert_eq!(s.offset(), 0.0);
    assert!(!s.tick(t + Duration::from_millis(200), false), "no coast");
    assert_eq!(s.offset(), 80.0);
}

#[test]
fn the_window_records_touch_deltas_and_lifts() {
    let t0 = Instant::now();
    let mut input = ScrollInput::default();
    let touch = |vertical| InputEvent::Axis {
        x: 0.0,
        y: 0.0,
        horizontal: 0.0,
        vertical,
        notches: 0.0,
    };
    let stop = InputEvent::AxisStop { x: 0.0, y: 0.0 };
    assert!(
        !input.record(&stop, t0),
        "a stop with no touchpad scroll is nothing"
    );
    for i in 0..5u64 {
        assert!(!input.record(&touch(16.0), t0 + Duration::from_millis(8 * i)));
    }
    assert!(input.record(&stop, t0 + Duration::from_millis(40)));
    let g = input.gesture();
    assert!(g.touch && g.touches == 5 && g.lifts == 1 && g.lifts_at_touch == 0);
    assert!((g.lift_velocity - 2.0).abs() < 0.01, "{}", g.lift_velocity);
    let notch = InputEvent::Axis {
        x: 0.0,
        y: 0.0,
        horizontal: 0.0,
        vertical: 15.0,
        notches: 1.0,
    };
    input.record(&notch, t0);
    assert!(!input.gesture().touch && input.gesture().touches == 5);
    assert!(!input.record(&stop, t0), "a wheel's stop does not coast");
}

#[test]
fn content_shorter_than_the_viewport_shows_no_bar_and_does_not_scroll() {
    let mut s = state(100.0, 200.0);
    assert!(!s.wheel(50.0));
    assert!(!s.tick(Instant::now(), false));
    assert_eq!(s.offset(), 0.0);
    let v = scroll_area(area(), &s, 200.0, view::col(Key::named("content")));
    assert_eq!(
        v.children.len(),
        2,
        "the wheel catcher, the content, no bar"
    );
    // Content as tall as the viewport counts as fitting too.
    let s = state(200.0, 200.0);
    let v = scroll_area(area(), &s, 200.0, view::col(Key::named("content")));
    assert_eq!(v.children.len(), 2);
}

#[test]
fn reduced_motion_jumps_to_the_target() {
    let mut s = state(1000.0, 200.0);
    s.wheel(300.0);
    assert!(!s.tick(Instant::now(), true));
    assert_eq!(s.offset(), 300.0);
}

#[test]
fn scroll_to_show_brings_a_span_into_the_viewport() {
    let mut s = state(1000.0, 200.0);
    let now = Instant::now();
    s.scroll_to_show(300.0, 340.0);
    s.tick(now, true);
    assert_eq!(s.offset(), 140.0, "the span's bottom meets the viewport's");
    s.scroll_to_show(100.0, 140.0);
    s.tick(now, true);
    assert_eq!(s.offset(), 100.0, "the span's top meets the viewport's");
    s.scroll_to_show(150.0, 190.0);
    s.tick(now, true);
    assert_eq!(s.offset(), 100.0, "a span already shown moves nothing");
    s.scroll_to_show(0.0, 500.0);
    s.tick(now, true);
    assert_eq!(
        s.offset(),
        0.0,
        "a span taller than the viewport shows its top"
    );
    s.scroll_to_show(f32::NAN, 10.0);
    s.tick(now, true);
    assert_eq!(s.offset(), 0.0, "a span that is not a number moves nothing");
}

#[test]
fn a_shrinking_content_pulls_the_shown_offset_back() {
    let mut s = state(500.0, 200.0);
    s.wheel(300.0);
    s.tick(Instant::now(), true);
    s.set_extent(350.0, 200.0);
    assert_eq!(s.offset(), 150.0);
}

#[test]
fn the_area_clips_the_content_translated_by_the_offset_with_a_bar_beside_it() {
    let mut s = state(500.0, 200.0);
    s.wheel(100.0);
    s.tick(Instant::now(), true);
    let v = scroll_area(area(), &s, 200.0, view::col(Key::named("content")));
    assert_eq!(v.key, area());
    assert!(v.clip && !v.interactive, "clips, and lights nothing up");
    assert_eq!(
        v.children.len(),
        3,
        "the wheel catcher, the translated content, then the bar"
    );
    let catcher = &v.children[0];
    assert_eq!(catcher.key, wheel_key(area()));
    assert!(catcher.interactive && !catcher.focusable);
    assert!(
        matches!(&catcher.kind, ViewKind::Text { text, .. } if text.is_empty()),
        "a kind that paints nothing under the pointer"
    );
    let wrapper = &v.children[1];
    assert_eq!(wrapper.children.len(), 1);
    assert_eq!(wrapper.children[0].key, Key::named("content"));
    assert!(wrapper.still, "moving the offset starts no slide");
    let bar = &v.children[2];
    assert_eq!(bar.children.len(), 1);
    let handle = &bar.children[0];
    assert!(handle.still && !handle.interactive);
    // The handle is the viewport's share of the track, and sits at the
    // content's share of its travel.
    let ViewKind::Box { fill, radius, .. } = &handle.kind else {
        panic!("the handle is a box");
    };
    assert_eq!(*fill, Some(Role::HairlineControl));
    assert_eq!(*radius, spacing::XS / 2.0);
    let height = handle.style.size.height;
    let travel = 200.0 - 80.0;
    assert_eq!(height, taffy::Dimension::length(80.0));
    let top = handle.style.inset.top;
    assert_eq!(
        top,
        taffy::LengthPercentageAuto::length(travel * (100.0 / 300.0))
    );
}

#[test]
fn a_long_content_never_shrinks_the_handle_below_its_minimum() {
    let s = state(100_000.0, 200.0);
    let v = scroll_area(area(), &s, 200.0, view::col(Key::named("content")));
    let handle = &v.children[2].children[0];
    assert_eq!(
        handle.style.size.height,
        taffy::Dimension::length(spacing::XXL)
    );
}

/// An app that shows ten focusable rows in an area of 100 px.
struct Probe {
    state: Rc<RefCell<ScrollState>>,
}

impl App for Probe {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let rows = (0..ROWS as u64).map(|i| {
            view::row(Key::indexed("row", i))
                .size(200.0, ROW)
                .interactive()
                .focusable()
        });
        let content = view::col(Key::named("content")).children(rows);
        view::col(Key::named("root"))
            .size(cx.size.0, cx.size.1)
            .child(scroll_area(area(), &self.state.borrow(), VIEWPORT, content))
    }

    fn event(&mut self, ev: UiEvent, _cx: &mut AppCx<'_>) {
        if let UiEvent::Scroll(_, _, dy) = ev {
            self.state.borrow_mut().wheel(dy);
        }
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.state.borrow_mut().follow(area(), cx);
    }
}

#[derive(Default)]
struct Recorder;

impl Effects for Recorder {
    fn redraw(&mut self) {}
    fn quit(&mut self) {}
    fn set_title(&mut self, _title: &str) {}
    fn activate(&mut self) {}
    fn copy(&mut self, _text: String) -> bool {
        true
    }
    fn paste(&mut self) {}
    fn set_text_input(&mut self, _enabled: bool) {}
    fn set_text_input_rect(&mut self, _rect: celestina_paint::Rect) {}
    fn set_cursor(&mut self, _shape: celestina_wayland::CursorShape) {}
    fn open_popup(
        &mut self,
        _placement: celestina_wayland::Placement,
        _size: (f32, f32),
        _shell: Box<dyn celestina_wayland::PopupShell>,
    ) -> Option<celestina_wayland::PopupId> {
        None
    }
    fn close_popup(&mut self, _id: celestina_wayland::PopupId) {}
}

/// 7 px per char, 16 px tall.
fn measure(s: &str, _: &celestina_paint::TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn frame(host: &mut Host<Probe>) -> bool {
    host.lay_out_measured((400.0, 300.0), Instant::now(), &mut Recorder, measure)
}

fn tab(host: &mut Host<Probe>) {
    let ev = InputEvent::Key {
        keysym: XKB_KEY_TAB,
        utf8: None,
        modifiers: Modifiers::default(),
        pressed: true,
        serial: 1,
    };
    host.handle_input(ev, &mut Recorder, Instant::now());
}

#[test]
fn focusing_a_child_below_the_viewport_scrolls_it_into_view() {
    let state = Rc::new(RefCell::new(ScrollState::new()));
    let appearance = Appearance {
        reduced_motion: true,
        ..Appearance::default()
    };
    let probe = Probe {
        state: Rc::clone(&state),
    };
    let options = WindowOptions {
        app_id: "org.celestina.Test",
        title: "Test".to_owned(),
        size: (400, 300),
        min_size: None,
        max_size: None,
        shortcuts: Vec::new(),
        exit_after: None,
        metrics: false,
        icon_themes: celestina_paint::IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: None,
    };
    let mut host = Host::new(probe, &options, appearance, None, Rc::default());
    // The first frame has no layout to read; the second learns the extent.
    frame(&mut host);
    frame(&mut host);
    assert_eq!(state.borrow().offset(), 0.0);
    // Row 0 and row 1 are inside the viewport: nothing scrolls.
    tab(&mut host);
    tab(&mut host);
    frame(&mut host);
    assert_eq!(state.borrow().offset(), 0.0);
    // Row 2 spans 80..120 in a viewport of 100.
    tab(&mut host);
    frame(&mut host);
    assert_eq!(state.borrow().offset(), 20.0);
    // The wheel then wins: with the focus unmoved, follow leaves it alone.
    assert!(state.borrow_mut().wheel(-20.0));
    frame(&mut host);
    assert_eq!(state.borrow().offset(), 0.0);
    frame(&mut host);
    assert_eq!(state.borrow().offset(), 0.0, "no fight with the wheel");
}

#[test]
fn the_content_is_as_wide_as_the_area_not_the_window() {
    // A row with no width of its own stretches to the area: past it, its
    // plate and focus ring are cut by the clip.
    let content = view::col(Key::named("content")).child(view::row(Key::named("row")).height(10.0));
    let scrolled = scroll_area(area(), &state(10.0, VIEWPORT), VIEWPORT, content);
    let mut tree = celestina_ui::Tree::new(false, &celestina_paint::Theme::dark());
    tree.apply(
        view::col(Key::named("parent")).width(300.0).child(scrolled),
        Instant::now(),
    );
    tree.layout_measured((1000.0, 680.0), measure);
    let width = |key| tree.node_by_key(key).map(|id| tree.rect(id).w);
    assert_eq!(width(area()), Some(300.0));
    assert_eq!(width(Key::named("row")), Some(300.0));
}

#[test]
fn a_shorter_area_shrinks_with_the_rows_that_slide_up() {
    // A list that loses a row: the area's clip is drawn from its old
    // height on the rows' clock, not cut at once.
    let s = state(100.0, 200.0);
    let v = scroll_area(area(), &s, 200.0, view::col(Key::named("content")));
    assert!(v.eases_height);
}
