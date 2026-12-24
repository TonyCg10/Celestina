//! `ScrollState::follow` over a laid-out window, through the host's test
//! helpers (the pure scroll tests live in `celestina-app-kit`).

use std::{cell::RefCell, rc::Rc, time::Instant};

use celestina_settings::Appearance;
use celestina_ui::{view, Key, UiEvent, View};
use celestina_wayland::{InputEvent, Modifiers};

use crate::{
    app::{AppCx, Effects, TickCx, ViewCx, WindowOptions},
    host::Host,
    scroll::{scroll_area, ScrollState},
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
        code: 0,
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
