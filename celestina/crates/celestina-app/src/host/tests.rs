//! The host driven with synthetic input, without a compositor or GL: the
//! view is laid out with a fixed-advance measure and the window's effects
//! are recorded.

use std::{cell::RefCell, rc::Rc, time::Instant};

use celestina_paint::{Rect, Role, TextStyle, Weight};
use celestina_settings::{Appearance, TextScale};
use celestina_ui::{view, FieldId, Key, UiEvent, View, BTN_LEFT};
use celestina_wayland::{InputEvent, Modifiers};

use super::*;
use crate::app::{AppCx, Shortcut, TickCx, ViewCx, WindowOptions};
use crate::appearance::{reading, Reading};
use crate::scroll::{scroll_area, ScrollState};

const SIZE: (f32, f32) = (400.0, 300.0);
const FIELD: FieldId = FieldId(1);
const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_LEFT: u32 = 0xff51;
/// The shortcut the probe registers: Return, which the tree would turn into
/// an activation of the focused button.
const RETURN_SHORTCUT: u16 = 7;

fn button() -> Key {
    Key::named("button")
}

/// A focusable box standing in for a password field: an app draws a
/// `SecretField`'s dots itself, so the tree never holds its text.
fn secret() -> Key {
    Key::named("secret")
}

/// What the probe app saw.
#[derive(Default)]
struct Log {
    events: Vec<UiEvent>,
    shortcuts: Vec<u16>,
    /// The text scale, reduced motion and body size of the last view.
    viewed: Option<(f32, bool, f32)>,
    /// What each tick saw: the button's rect, a missing key's, and the
    /// focused descendant of the root and of the button.
    ticks: Vec<Ticked>,
    /// The next ticks ask for another frame.
    tick_redraws: bool,
    /// The shortcut asks to focus [`late`].
    late_focus: bool,
    /// The view shows [`late`].
    show_late: bool,
}

/// A focusable row the view shows only while `Log::show_late` is set.
fn late() -> Key {
    Key::named("late")
}

#[derive(Debug, PartialEq)]
struct Ticked {
    button: Option<Rect>,
    missing: Option<Rect>,
    in_root: Option<(Key, Rect)>,
    in_button: Option<(Key, Rect)>,
}

struct Probe {
    log: Rc<RefCell<Log>>,
}

impl App for Probe {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        self.log.borrow_mut().viewed =
            Some((cx.text_scale, cx.reduced_motion, cx.theme.type_scale.body));
        let style = TextStyle {
            size: cx.theme.type_scale.body,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        };
        let show_late = self.log.borrow().show_late;
        let late_row = show_late.then(|| view::row(late()).size(100.0, 40.0).focusable());
        view::col(Key::named("root"))
            .size(cx.size.0, cx.size.1)
            .child(
                view::row(button())
                    .size(100.0, 40.0)
                    .interactive()
                    .focusable(),
            )
            .child(view::field(Key::named("field"), FIELD, "", style).width(200.0))
            .child(view::row(secret()).size(100.0, 40.0).focusable())
            .children(late_row)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.log.borrow_mut().events.push(ev);
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        let mut log = self.log.borrow_mut();
        log.shortcuts.push(id);
        if log.late_focus {
            cx.focus(late());
        }
        cx.redraw();
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        let mut log = self.log.borrow_mut();
        log.ticks.push(Ticked {
            button: cx.rect_of(button()),
            missing: cx.rect_of(Key::named("missing")),
            in_root: cx.focused_within(Key::named("root")),
            in_button: cx.focused_within(button()),
        });
        if log.tick_redraws {
            cx.redraw();
        }
    }
}

/// The window's effects, counted.
#[derive(Default)]
struct Recorder {
    redraws: usize,
    quits: usize,
    copies: Vec<String>,
}

impl Effects for Recorder {
    fn redraw(&mut self) {
        self.redraws += 1;
    }
    fn quit(&mut self) {
        self.quits += 1;
    }
    fn set_title(&mut self, _title: &str) {}
    fn activate(&mut self) {}
    fn copy(&mut self, text: String) -> bool {
        self.copies.push(text);
        true
    }
}

/// 7 px per char, 16 px tall.
fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn options() -> WindowOptions {
    WindowOptions {
        app_id: "org.celestina.Test",
        title: "Test".to_owned(),
        size: (400, 300),
        min_size: None,
        shortcuts: vec![Shortcut {
            id: RETURN_SHORTCUT,
            keysym: XKB_KEY_RETURN,
            ctrl: false,
            shift: false,
            alt: false,
        }],
        exit_after: None,
    }
}

fn host() -> (Host<Probe>, Rc<RefCell<Log>>) {
    let log = Rc::new(RefCell::new(Log::default()));
    let options = options();
    let probe = Probe {
        log: Rc::clone(&log),
    };
    let mut host = Host::new(probe, &options, Appearance::default(), None, Rc::default());
    lay_out(&mut host);
    (host, log)
}

/// One frame without painting; whether the tick asked for another.
fn lay_out(host: &mut Host<Probe>) -> bool {
    host.lay_out_measured(SIZE, Instant::now(), measure)
}

fn key(keysym: u32, utf8: Option<&str>, modifiers: Modifiers) -> InputEvent {
    InputEvent::Key {
        keysym,
        utf8: utf8.map(str::to_owned),
        modifiers,
        pressed: true,
        serial: 1,
    }
}

fn plain(keysym: u32) -> InputEvent {
    key(keysym, None, Modifiers::default())
}

fn ctrl(keysym: u32) -> InputEvent {
    let modifiers = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    key(keysym, None, modifiers)
}

fn shift(keysym: u32) -> InputEvent {
    let modifiers = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    key(keysym, None, modifiers)
}

fn send(host: &mut Host<Probe>, fx: &mut Recorder, ev: InputEvent) {
    host.handle_input(ev, fx, Instant::now());
}

/// Tabs `times` through the focus order: button, field, secret.
fn tab(host: &mut Host<Probe>, fx: &mut Recorder, times: usize) {
    for _ in 0..times {
        send(host, fx, plain(XKB_KEY_TAB));
    }
}

/// Types "hello world" into the field and selects "world".
fn select_world(host: &mut Host<Probe>, fx: &mut Recorder) {
    tab(host, fx, 2);
    for c in "hello world".chars() {
        let text = c.to_string();
        send(
            host,
            fx,
            key(u32::from(c), Some(&text), Modifiers::default()),
        );
    }
    for _ in 0..5 {
        send(host, fx, shift(XKB_KEY_LEFT));
    }
}

fn field_text(host: &Host<Probe>) -> String {
    host.tree
        .field(FIELD)
        .map(|field| field.text().to_owned())
        .unwrap_or_default()
}

#[test]
fn a_click_reaches_the_app_as_an_event() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    let at = |ev: fn(f32, f32) -> InputEvent| ev(50.0, 20.0);
    send(
        &mut host,
        &mut fx,
        at(|x, y| InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 1,
        }),
    );
    send(
        &mut host,
        &mut fx,
        at(|x, y| InputEvent::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        }),
    );
    assert!(log.borrow().events.contains(&UiEvent::Click(button())));
    assert!(fx.redraws > 0, "a click redraws");
}

#[test]
fn a_shortcut_fires_before_the_tree_sees_the_key() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 1);
    send(&mut host, &mut fx, plain(XKB_KEY_RETURN));
    let log = log.borrow();
    assert_eq!(log.shortcuts, vec![RETURN_SHORTCUT]);
    assert!(
        !log.events.contains(&UiEvent::Activate(button())),
        "the tree never saw Return"
    );
}

#[test]
fn ctrl_c_copies_the_selection_of_the_focused_field() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    select_world(&mut host, &mut fx);
    send(&mut host, &mut fx, ctrl(XKB_KEY_LOWER_C));
    assert_eq!(fx.copies, vec!["world".to_owned()]);
    assert_eq!(field_text(&host), "hello world", "a copy edits nothing");
}

#[test]
fn ctrl_x_copies_then_deletes_the_selection() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    select_world(&mut host, &mut fx);
    log.borrow_mut().events.clear();
    send(&mut host, &mut fx, ctrl(XKB_KEY_LOWER_X));
    assert_eq!(fx.copies, vec!["world".to_owned()]);
    assert_eq!(field_text(&host), "hello ");
    assert_eq!(log.borrow().events, vec![UiEvent::FieldChanged(FIELD)]);
}

#[test]
fn ctrl_c_on_a_secret_field_copies_nothing() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 3);
    send(&mut host, &mut fx, ctrl(XKB_KEY_LOWER_C));
    send(&mut host, &mut fx, ctrl(XKB_KEY_LOWER_X));
    assert!(fx.copies.is_empty());
}

#[test]
fn a_close_request_quits_by_default() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    send(&mut host, &mut fx, InputEvent::CloseRequested);
    assert_eq!(fx.quits, 1);
}

#[test]
fn an_appearance_change_updates_the_view_context_and_redraws() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    let larger = Appearance {
        reduced_motion: true,
        text_scale: TextScale::Larger,
        wallpaper_tint: true,
    };
    host.appearance(Reading::Read(larger), &mut fx);
    assert_eq!(fx.redraws, 1);
    lay_out(&mut host);
    // 13 × 1.3 = 16.9 rounds to 17, as the shell's theme scales.
    assert_eq!(log.borrow().viewed, Some((1.3, true, 17.0)));
    assert!(host.tree.reduced_motion());
}

#[test]
fn an_unreadable_appearance_file_keeps_the_last_values() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    let large = Appearance {
        text_scale: TextScale::Large,
        ..Appearance::default()
    };
    host.appearance(Reading::Read(large), &mut fx);
    host.appearance(Reading::Unreadable, &mut fx);
    assert_eq!(fx.redraws, 1, "nothing to redraw for an unreadable file");
    lay_out(&mut host);
    assert_eq!(log.borrow().viewed, Some((1.15, false, 15.0)));
    // The defaults a malformed read answers are not taken for the file's
    // values: bytes that are not text are an unreadable file.
    let defaults = Appearance::default();
    assert!(matches!(
        reading(defaults, Ok(Some(vec![0xff, 0xfe]))),
        Reading::Unreadable
    ));
    assert!(matches!(
        reading(defaults, Ok(None)),
        Reading::Read(value) if value == defaults
    ));
}

#[test]
fn the_backdrop_is_the_fallback_tint_without_blur() {
    let theme = Theme::dark();
    let plain = Backdrop::of(&theme, false, (800.0, 600.0));
    assert_eq!(plain.fill, theme.glass_fallback);
    assert_eq!(plain.edge, theme.hairline_window);
    assert_eq!(plain.width, 1.0);
    assert_eq!(plain.radius, 13.5);
    assert_eq!(
        plain.edge_rect,
        Rect {
            x: 0.5,
            y: 0.5,
            w: 799.0,
            h: 599.0
        }
    );
    let glass = Backdrop::of(&theme, true, (800.0, 600.0));
    assert_eq!(glass.fill, theme.compositor_glass_tint);
    assert_eq!((glass.edge, glass.radius), (plain.edge, plain.radius));
}

#[test]
fn tick_sees_the_last_layout_and_the_focused_descendant() {
    let (mut host, log) = host();
    // The first frame's tick ran before any layout.
    let none = Ticked {
        button: None,
        missing: None,
        in_root: None,
        in_button: None,
    };
    assert_eq!(log.borrow().ticks, vec![none]);
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 2);
    lay_out(&mut host);
    let button_rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 40.0,
    };
    let field_rect = host
        .tree
        .node_by_key(Key::named("field"))
        .map(|id| host.tree.rect(id));
    let log = log.borrow();
    let seen = log.ticks.last();
    assert_eq!(seen.and_then(|t| t.button), Some(button_rect));
    assert_eq!(seen.and_then(|t| t.missing), None);
    assert_eq!(
        seen.and_then(|t| t.in_root),
        field_rect.map(|rect| (Key::named("field"), rect)),
        "the focused field is inside the root"
    );
    assert_eq!(
        seen.and_then(|t| t.in_button),
        None,
        "not inside the button"
    );
    assert!(field_rect.is_some_and(|rect| rect.y >= 40.0));
}

#[test]
fn a_tick_that_asks_for_a_redraw_gets_another_frame() {
    let (mut host, log) = host();
    assert!(!lay_out(&mut host), "a quiet tick asks for nothing");
    log.borrow_mut().tick_redraws = true;
    assert!(lay_out(&mut host));
    log.borrow_mut().tick_redraws = false;
    assert!(!lay_out(&mut host));
}

#[test]
fn a_pending_focus_request_survives_until_a_view_shows_its_node() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    log.borrow_mut().late_focus = true;
    send(&mut host, &mut fx, plain(XKB_KEY_RETURN));
    lay_out(&mut host);
    lay_out(&mut host);
    let focused_key =
        |host: &Host<Probe>| host.tree.highlight().focused.map(|id| host.tree.key_of(id));
    assert_eq!(focused_key(&host), None, "no view shows it yet");
    log.borrow_mut().show_late = true;
    lay_out(&mut host);
    assert_eq!(focused_key(&host), Some(late()));
}

#[test]
fn the_first_frame_asks_for_one_more_so_a_tick_sees_its_layout() {
    let log = Rc::new(RefCell::new(Log::default()));
    let probe = Probe {
        log: Rc::clone(&log),
    };
    let mut host = Host::new(
        probe,
        &options(),
        Appearance::default(),
        None,
        Rc::default(),
    );
    assert!(lay_out(&mut host), "the first layout is new");
    assert!(!lay_out(&mut host), "exactly one more");
}

#[test]
fn a_frame_with_the_same_view_and_size_asks_for_no_more() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    assert!(!lay_out(&mut host));
    // A hover redraws, and its frame asks for no other.
    send(
        &mut host,
        &mut fx,
        InputEvent::PointerMotion { x: 50.0, y: 20.0 },
    );
    assert!(fx.redraws > 0);
    assert!(!lay_out(&mut host));
    // A new size, or a new text scale, asks for one more.
    assert!(host.lay_out_measured((500.0, 300.0), Instant::now(), measure));
    assert!(!host.lay_out_measured((500.0, 300.0), Instant::now(), measure));
    let large = Appearance {
        text_scale: TextScale::Large,
        ..Appearance::default()
    };
    host.appearance(Reading::Read(large), &mut fx);
    assert!(host.lay_out_measured((500.0, 300.0), Instant::now(), measure));
    assert!(!host.lay_out_measured((500.0, 300.0), Instant::now(), measure));
    drop(log);
}

/// An app whose window is one scroll area over a column `content` px tall.
struct Scrolling {
    state: Rc<RefCell<ScrollState>>,
    events: Rc<RefCell<Vec<UiEvent>>>,
    content: f32,
}

const AREA_HEIGHT: f32 = 200.0;

fn area() -> Key {
    Key::named("area")
}

impl App for Scrolling {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let content = view::col(Key::named("content")).size(cx.size.0, self.content);
        view::col(Key::named("root"))
            .size(cx.size.0, cx.size.1)
            .child(scroll_area(
                area(),
                &self.state.borrow(),
                AREA_HEIGHT,
                content,
            ))
    }

    fn event(&mut self, ev: UiEvent, _cx: &mut AppCx<'_>) {
        self.events.borrow_mut().push(ev);
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.state.borrow_mut().follow(area(), cx);
    }
}

type ScrollProbe = (
    Host<Scrolling>,
    Rc<RefCell<ScrollState>>,
    Rc<RefCell<Vec<UiEvent>>>,
);

fn scrolling(content: f32) -> ScrollProbe {
    let state = Rc::new(RefCell::new(ScrollState::new()));
    let events = Rc::new(RefCell::new(Vec::new()));
    let app = Scrolling {
        state: Rc::clone(&state),
        events: Rc::clone(&events),
        content,
    };
    let host = Host::new(app, &options(), Appearance::default(), None, Rc::default());
    (host, state, events)
}

#[test]
fn a_followed_scroll_state_has_its_extent_after_the_second_frame() {
    let (mut host, state, _events) = scrolling(600.0);
    let more = host.lay_out_measured(SIZE, Instant::now(), measure);
    assert!(more, "the first frame asks for the one its tick reads");
    assert!(!state.borrow().clone().wheel(50.0), "no extent yet");
    host.lay_out_measured(SIZE, Instant::now(), measure);
    assert!(state.borrow().clone().wheel(50.0), "the extent is known");
}

#[test]
fn the_scroll_area_lights_nothing_under_the_pointer_and_takes_the_wheel() {
    let (mut host, _state, events) = scrolling(50.0);
    let mut fx = Recorder::default();
    host.lay_out_measured(SIZE, Instant::now(), measure);
    // Below the 50 px of content, inside the 200 px viewport.
    let (x, y) = (100.0, 150.0);
    host.handle_input(InputEvent::PointerMotion { x, y }, &mut fx, Instant::now());
    let hovered = host.tree.highlight().hovered;
    assert_eq!(
        hovered.map(|id| host.tree.key_of(id)),
        Some(crate::scroll::wheel_key(area())),
        "the wheel catcher is under the pointer"
    );
    let area_node = host.tree.node_by_key(area());
    assert!(area_node.is_some());
    for node in [area_node, hovered].into_iter().flatten() {
        assert_eq!(host.tree.box_roles(node), (None, None));
    }
    host.handle_input(
        InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 1,
        },
        &mut fx,
        Instant::now(),
    );
    for node in [area_node, hovered].into_iter().flatten() {
        assert_eq!(host.tree.box_roles(node), (None, None), "pressed");
    }
    events.borrow_mut().clear();
    host.handle_input(
        InputEvent::Axis {
            x,
            y,
            horizontal: 0.0,
            vertical: 30.0,
        },
        &mut fx,
        Instant::now(),
    );
    assert!(events
        .borrow()
        .iter()
        .any(|ev| matches!(ev, UiEvent::Scroll(_, _, dy) if *dy == 30.0)));
}
