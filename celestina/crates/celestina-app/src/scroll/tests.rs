//! The scroll area's tests: the follower and the state are pure; `follow`
//! runs through the host's test helpers (it needs a tick over a layout).

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use celestina_paint::Role;
use celestina_settings::Appearance;
use celestina_tokens::{motion::WHEEL_FOLLOW_MS, spacing};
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
    // One time constant closes 1 - 1/e of the remaining distance.
    let tau = Duration::from_millis(u64::from(WHEEL_FOLLOW_MS));
    assert!(s.tick(t0 + tau, false));
    let expected = 200.0 * (1.0 - (-1.0_f32).exp());
    assert!((s.offset() - expected).abs() < 0.01, "{}", s.offset());
    // A long gap lands on the target and settles.
    assert!(s.tick(t0 + tau * 100, false));
    assert!(!s.tick(t0 + tau * 101, false));
    assert_eq!(s.offset(), 200.0);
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
