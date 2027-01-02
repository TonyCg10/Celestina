//! The host driven with synthetic input, without a compositor or GL: the
//! view is laid out with a fixed-advance measure and the window's effects
//! are recorded.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use celestina_paint::{Rect, Role, TextStyle, Weight};
use celestina_settings::{Appearance, Material, TextScale};
use celestina_ui::{view, FieldId, Key, SecretFieldState, UiEvent, View, BTN_LEFT};
use celestina_wayland::{CursorShape, DragActions, DropAction, InputEvent, Modifiers};

use super::*;
use crate::app::{AppCx, Shortcut, TickCx, ViewCx};
use crate::appearance::{look_of, reading, Reading};
use crate::controls::testing::{measure, window_options};
use crate::scroll::{scroll_area, ScrollState};
use crate::secret::{secret_field, SecretInput};

const SIZE: (f32, f32) = (400.0, 300.0);
const FIELD: FieldId = FieldId(1);
const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_LEFT: u32 = 0xff51;
const XKB_KEY_KP_ENTER: u32 = 0xff8d;
const XKB_KEY_ESCAPE: u32 = 0xff1b;
const XKB_KEY_LOWER_V: u32 = 0x76;
/// The shortcut the probe registers: Return, which the tree would turn into
/// an activation of the focused button.
const RETURN_SHORTCUT: u16 = 7;

fn button() -> Key {
    Key::named("button")
}

/// The probe's password field: the app holds its secret, the tree only a
/// focusable box.
fn secret() -> Key {
    Key::named("secret")
}

/// What the probe app saw.
/// Where a drop landed and the action it asked for, if a drop is over the window.
type DropPoint = Option<((f32, f32), Option<DropAction>)>;

#[derive(Default)]
struct Log {
    events: Vec<UiEvent>,
    shortcuts: Vec<u16>,
    /// The focused key each shortcut saw.
    focused_at_shortcut: Vec<Option<Key>>,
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
    /// Each `App::secret_changed`, by key.
    secret_changes: Vec<Key>,
    moves: bool,
    follows: bool,
    typed: Vec<(String, Vec<u8>)>,
    tokens: Vec<(u64, Option<String>)>,
    keys_at_shortcut: Vec<(Option<(u32, Modifiers)>, bool)>,
    drop_points: Vec<DropPoint>,
    /// The modifiers each event was handled with.
    held: Vec<Modifiers>,
    /// The app declines every shortcut, noting what it was asked.
    declines: bool,
    claims: Vec<(Option<Key>, bool)>,
    /// The scale each view and tick saw.
    scales: Vec<f32>,
    /// The button is dismissed by a press outside it.
    dismiss_button: bool,
    /// Each `App::pressed_outside`, by key.
    outside: Vec<Key>,
    /// Each `App::navigate`: forward or back.
    navigations: Vec<bool>,
    /// A click on the button opens a menu at the pointer.
    menu_at_pointer: bool,
    /// Each `App::menu_picked`, by index.
    picks: Vec<usize>,
    /// Where a paced glide takes the width of a row, if the view has one.
    paced_to: Option<f32>,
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
    secret: SecretInput,
}

impl App for Probe {
    type Message = ();

    fn menu_picked(&mut self, _anchor: Key, index: usize, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().picks.push(index);
    }

    fn view(&self, cx: &ViewCx<'_>) -> View {
        self.log.borrow_mut().scales.push(cx.scale);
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
        let paced_row = self.log.borrow().paced_to.map(|to| {
            let run = celestina_app_kit::motion::Glide::linear(Duration::from_secs(1)).paced();
            let key = Key::named("paced");
            view::row(key).size(cx.glide(key, 0, to, run), 4.0)
        });
        view::col(Key::named("root"))
            .size(cx.size.0, cx.size.1)
            .child(
                view::row(button())
                    .size(100.0, 40.0)
                    .interactive()
                    .focusable(),
            )
            .child(view::field(Key::named("field"), FIELD, "", style).width(200.0))
            .child(secret_field(&self.secret).size(100.0, 40.0))
            .children(late_row)
            .children(paced_row)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if ev == UiEvent::Click(button()) && self.log.borrow().menu_at_pointer {
            let item = crate::menu::MenuItem {
                label: "Uno".to_owned(),
                ..crate::menu::MenuItem::default()
            };
            cx.open_menu_at_pointer(button(), vec![item]);
        }
        self.log.borrow_mut().events.push(ev);
        self.log.borrow_mut().drop_points.push(cx.drop_point());
        self.log.borrow_mut().held.push(cx.modifiers());
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn dismissable(&self) -> Vec<Key> {
        if self.log.borrow().dismiss_button {
            vec![button()]
        } else {
            Vec::new()
        }
    }

    fn pressed_outside(&mut self, key: Key, _under: &[Key], _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().outside.push(key);
    }

    fn navigate(&mut self, forward: bool, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().navigations.push(forward);
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        let mut log = self.log.borrow_mut();
        log.shortcuts.push(id);
        log.focused_at_shortcut.push(cx.focused());
        log.keys_at_shortcut
            .push((cx.key_pressed(), cx.field_focused()));
        if log.late_focus {
            cx.focus(late());
        }
        cx.redraw();
    }

    fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        (key == self.secret.key()).then_some(&mut self.secret)
    }

    fn accepts_drop(&self, key: Key) -> bool {
        key == button()
    }

    fn drop_moves(&self) -> bool {
        self.log.borrow().moves
    }

    fn drop_follows(&self, key: Key) -> bool {
        self.log.borrow().follows && key == button()
    }

    fn pasted_typed(&mut self, mime: &str, bytes: Vec<u8>, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().typed.push((mime.to_owned(), bytes));
    }

    fn launch_token(&mut self, id: u64, token: Option<String>, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().tokens.push((id, token));
    }

    fn secret_changed(&mut self, key: Key, cx: &mut AppCx<'_>) {
        self.log.borrow_mut().secret_changes.push(key);
        cx.redraw();
    }

    fn claims_shortcut(
        &self,
        _id: u16,
        _w: Option<WindowId>,
        focused: Option<Key>,
        text: bool,
    ) -> bool {
        let mut log = self.log.borrow_mut();
        log.claims.push((focused, text));
        !log.declines
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        let mut log = self.log.borrow_mut();
        log.scales.push(cx.scale());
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
    typed_copies: Vec<Vec<(String, Vec<u8>)>>,
    pastes: usize,
    text_inputs: Vec<bool>,
    carets: Vec<Rect>,
    cursors: Vec<CursorShape>,
    popups: Vec<celestina_wayland::Placement>,
    /// Popups open with an id, as on a compositor.
    popup_ids: bool,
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
    fn copy_typed(&mut self, offers: Vec<(String, Vec<u8>)>) -> bool {
        self.typed_copies.push(offers);
        true
    }
    fn paste(&mut self) {
        self.pastes += 1;
    }
    fn set_text_input(&mut self, enabled: bool) {
        self.text_inputs.push(enabled);
    }
    fn set_text_input_rect(&mut self, rect: Rect) {
        self.carets.push(rect);
    }
    fn set_cursor(&mut self, shape: CursorShape) {
        self.cursors.push(shape);
    }
    fn open_popup(
        &mut self,
        placement: celestina_wayland::Placement,
        _size: (f32, f32),
        _shell: Box<dyn celestina_wayland::PopupShell>,
    ) -> Option<celestina_wayland::PopupId> {
        self.popups.push(placement);
        let id = u32::try_from(self.popups.len()).unwrap_or(u32::MAX);
        self.popup_ids.then_some(celestina_wayland::PopupId(id))
    }
    fn close_popup(&mut self, _id: celestina_wayland::PopupId) {}
}

fn options() -> WindowOptions {
    window_options(
        (400, 300),
        vec![Shortcut {
            id: RETURN_SHORTCUT,
            keysym: XKB_KEY_RETURN,
            ctrl: false,
            shift: false,
            alt: false,
        }],
        false,
    )
}

fn host() -> (Host<Probe>, Rc<RefCell<Log>>) {
    let log = Rc::new(RefCell::new(Log::default()));
    let options = options();
    let probe = Probe {
        log: Rc::clone(&log),
        secret: SecretInput::new(secret()),
    };
    let mut host = Host::new(probe, &options, Appearance::default(), None, Rc::default());
    lay_out(&mut host);
    (host, log)
}

/// One frame without painting; whether the tick asked for another.
fn lay_out(host: &mut Host<Probe>) -> bool {
    host.lay_out_measured(SIZE, Instant::now(), &mut Recorder::default(), measure)
}

fn key(keysym: u32, utf8: Option<&str>, modifiers: Modifiers) -> InputEvent {
    InputEvent::Key {
        keysym,
        code: 0,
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

/// Types `text` key by key into whatever has the focus.
fn type_text(host: &mut Host<Probe>, fx: &mut Recorder, text: &str) {
    for c in text.chars() {
        let typed = c.to_string();
        send(
            host,
            fx,
            key(u32::from(c), Some(&typed), Modifiers::default()),
        );
    }
}

/// The dots the probe's secret field shows.
fn secret_dots(host: &Host<Probe>) -> usize {
    host.app.secret.state().dots()
}

fn focused_key(host: &Host<Probe>) -> Option<Key> {
    host.layer
        .tree
        .highlight()
        .focused
        .map(|id| host.layer.tree.key_of(id))
}

/// The centre of the node keyed `key` in the last layout.
fn centre_of(host: &Host<Probe>, key: Key) -> (f32, f32) {
    let rect = host
        .layer
        .tree
        .node_by_key(key)
        .map_or(Rect::whole((0.0, 0.0)), |id| host.layer.tree.rect(id));
    (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
}

fn field_text(host: &Host<Probe>) -> String {
    host.layer
        .tree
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
fn click_sees_the_held_modifiers() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let click = |host: &mut Host<Probe>, fx: &mut Recorder| {
        for ev in [
            InputEvent::PointerPress {
                x: 50.0,
                y: 20.0,
                button: BTN_LEFT,
                serial: 1,
            },
            InputEvent::PointerRelease {
                x: 50.0,
                y: 20.0,
                button: BTN_LEFT,
                serial: 2,
            },
        ] {
            send(host, fx, ev);
        }
    };
    send(&mut host, &mut fx, InputEvent::Modifiers(ctrl));
    click(&mut host, &mut fx);
    send(
        &mut host,
        &mut fx,
        InputEvent::Modifiers(Modifiers::default()),
    );
    click(&mut host, &mut fx);
    let log = log.borrow();
    let clicks: Vec<Modifiers> = log
        .events
        .iter()
        .zip(&log.held)
        .filter(|(ev, _)| **ev == UiEvent::Click(button()))
        .map(|(_, held)| *held)
        .collect();
    assert_eq!(clicks, vec![ctrl, Modifiers::default()]);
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
fn a_declined_shortcut_leaves_the_key_to_the_focused_control() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    log.borrow_mut().declines = true;
    tab(&mut host, &mut fx, 1);
    send(&mut host, &mut fx, plain(XKB_KEY_RETURN));
    tab(&mut host, &mut fx, 1);
    send(&mut host, &mut fx, plain(XKB_KEY_RETURN));
    let log = log.borrow();
    assert!(log.shortcuts.is_empty());
    assert!(log.events.contains(&UiEvent::Activate(button())));
    assert_eq!(
        log.claims,
        vec![(Some(button()), false), (Some(Key::named("field")), true)]
    );
}

#[test]
fn views_and_ticks_see_the_frames_scale() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    log.borrow_mut().scales.clear();
    host.prepare(SIZE, 2.0, Instant::now(), &mut fx, |tree| {
        tree.layout_measured(SIZE, &mut measure);
    });
    assert_eq!(log.borrow().scales, vec![2.0, 2.0]);
}

#[test]
fn a_shortcut_knows_which_node_has_the_focus() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    send(&mut host, &mut fx, plain(XKB_KEY_RETURN));
    tab(&mut host, &mut fx, 1);
    send(&mut host, &mut fx, plain(XKB_KEY_RETURN));
    assert_eq!(log.borrow().focused_at_shortcut, vec![None, Some(button())]);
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
    assert_eq!(focused_key(&host), Some(secret()));
    type_text(&mut host, &mut fx, "pw");
    // Ctrl+A first: a select-all would not reach the secret either.
    send(&mut host, &mut fx, ctrl(u32::from('a')));
    send(&mut host, &mut fx, ctrl(XKB_KEY_LOWER_C));
    send(&mut host, &mut fx, ctrl(XKB_KEY_LOWER_X));
    assert!(fx.copies.is_empty());
    assert_eq!(secret_dots(&host), 2, "a cut deletes nothing either");
}

#[test]
fn ctrl_v_on_the_focused_field_asks_for_the_clipboard() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 1);
    send(&mut host, &mut fx, ctrl(XKB_KEY_LOWER_V));
    assert_eq!(fx.pastes, 0, "the button takes no paste");
    tab(&mut host, &mut fx, 1);
    send(&mut host, &mut fx, ctrl(XKB_KEY_LOWER_V));
    assert_eq!(fx.pastes, 1);
    let with_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::default()
    };
    send(&mut host, &mut fx, key(u32::from('V'), None, with_shift));
    assert_eq!(fx.pastes, 1, "the modifiers must match exactly");
    assert_eq!(field_text(&host), "", "the key typed nothing");
}

#[test]
fn pasted_text_reaches_the_focused_field_and_the_app() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 2);
    log.borrow_mut().events.clear();
    send(&mut host, &mut fx, InputEvent::Paste("pasted".to_owned()));
    assert_eq!(field_text(&host), "pasted");
    assert_eq!(log.borrow().events, vec![UiEvent::FieldChanged(FIELD)]);
}

#[test]
fn typing_into_a_secret_field_fills_the_apps_secret() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 3);
    log.borrow_mut().events.clear();
    let redraws = fx.redraws;
    type_text(&mut host, &mut fx, "p w");
    assert_eq!(secret_dots(&host), 3, "a space is typed, not an activation");
    assert_eq!(log.borrow().secret_changes, vec![secret(); 3]);
    assert!(log.borrow().events.is_empty(), "no event names the secret");
    assert!(fx.redraws > redraws);
    send(&mut host, &mut fx, plain(0xff08));
    assert_eq!(secret_dots(&host), 2, "Backspace removes one");
    assert_eq!(field_text(&host), "", "the text field saw nothing");
}

#[test]
fn enter_on_a_secret_field_activates_it_and_the_app_takes_the_secret() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 3);
    send(&mut host, &mut fx, plain(XKB_KEY_KP_ENTER));
    assert!(
        !log.borrow().events.contains(&UiEvent::Activate(secret())),
        "an empty secret submits nothing"
    );
    type_text(&mut host, &mut fx, "pw");
    send(&mut host, &mut fx, plain(XKB_KEY_KP_ENTER));
    assert!(log.borrow().events.contains(&UiEvent::Activate(secret())));
    let taken = host.app.secret.take();
    let mut out = Vec::new();
    assert!(taken.write_to(&mut out).is_ok());
    assert_eq!(out, b"pw");
    assert_eq!(host.app.secret.state(), SecretFieldState::Empty);
}

#[test]
fn escape_on_a_secret_field_reaches_the_app() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 3);
    send(&mut host, &mut fx, plain(XKB_KEY_ESCAPE));
    assert_eq!(log.borrow().events.last(), Some(&UiEvent::Escape));
}

#[test]
fn a_secret_field_takes_a_paste_and_no_input_method_text() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 3);
    send(&mut host, &mut fx, ctrl(XKB_KEY_LOWER_V));
    assert_eq!(fx.pastes, 1, "the clipboard is asked for");
    send(&mut host, &mut fx, InputEvent::Paste("pw".to_owned()));
    assert_eq!(secret_dots(&host), 2);
    assert_eq!(log.borrow().secret_changes, vec![secret()]);
    for ev in [
        InputEvent::CommitText("committed".to_owned()),
        InputEvent::Preedit {
            text: "composing".to_owned(),
            cursor: 0,
        },
    ] {
        send(&mut host, &mut fx, ev);
    }
    assert_eq!(secret_dots(&host), 2);
    assert_eq!(field_text(&host), "", "the text field saw nothing");
}

#[test]
fn tab_leaves_a_secret_field_and_keeps_its_secret() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 3);
    type_text(&mut host, &mut fx, "pw");
    tab(&mut host, &mut fx, 1);
    assert_eq!(focused_key(&host), Some(button()), "the order wraps");
    assert_eq!(secret_dots(&host), 2);
}

#[test]
fn losing_the_keyboard_wipes_a_focused_secret() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 3);
    type_text(&mut host, &mut fx, "pw");
    log.borrow_mut().secret_changes.clear();
    send(&mut host, &mut fx, InputEvent::FocusLost);
    assert_eq!(secret_dots(&host), 0);
    assert_eq!(log.borrow().secret_changes, vec![secret()]);
    assert_eq!(focused_key(&host), None);
}

#[test]
fn a_click_focuses_a_secret_field() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    let (x, y) = centre_of(&host, secret());
    send(
        &mut host,
        &mut fx,
        InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 1,
        },
    );
    send(
        &mut host,
        &mut fx,
        InputEvent::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        },
    );
    assert!(log.borrow().events.contains(&UiEvent::Click(secret())));
    assert_eq!(focused_key(&host), Some(secret()));
    type_text(&mut host, &mut fx, "p");
    assert_eq!(secret_dots(&host), 1);
}

#[test]
fn the_input_method_is_on_only_while_a_text_field_has_the_focus() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    tab(&mut host, &mut fx, 1);
    assert!(
        fx.text_inputs.is_empty(),
        "off from the start: nothing sent"
    );
    tab(&mut host, &mut fx, 1);
    assert_eq!(fx.text_inputs, vec![true]);
    tab(&mut host, &mut fx, 1);
    assert_eq!(fx.text_inputs, vec![true, false], "a secret field: off");
    tab(&mut host, &mut fx, 2);
    send(&mut host, &mut fx, InputEvent::FocusLost);
    assert_eq!(fx.text_inputs, vec![true, false, true, false]);
}

#[test]
fn the_caret_goes_to_the_input_method_while_a_text_field_has_the_focus() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    host.place_caret(&mut fx);
    assert!(fx.carets.is_empty(), "no field has the focus");
    tab(&mut host, &mut fx, 2);
    lay_out(&mut host);
    host.place_caret(&mut fx);
    let field = host
        .layer
        .tree
        .node_by_key(Key::named("field"))
        .map(|id| host.layer.tree.rect(id));
    assert_eq!(fx.carets.len(), 1);
    let caret = fx.carets.first().copied();
    assert_eq!(
        caret.map(|c| (c.x, c.y, c.h)),
        field.map(|f| (f.x, f.y, f.h))
    );
    assert_eq!(caret.map(|c| c.w), Some(0.0), "a line, no width");
}

#[test]
fn the_pointer_is_a_text_cursor_over_a_field() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    let mut over = |host: &mut Host<Probe>, key: Key| {
        let (x, y) = centre_of(host, key);
        host.handle_input(InputEvent::PointerMotion { x, y }, &mut fx, Instant::now());
        fx.cursors.last().copied()
    };
    assert_eq!(
        over(&mut host, Key::named("field")),
        Some(CursorShape::Text)
    );
    assert_eq!(over(&mut host, button()), Some(CursorShape::Default));
    assert_eq!(over(&mut host, secret()), Some(CursorShape::Text));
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
        ..Appearance::default()
    };
    host.appearance(Reading::Read(look_of(larger, Material::default())), &mut fx);
    assert_eq!(fx.redraws, 1);
    lay_out(&mut host);
    // The window ladder's body, 14 × 1.3 = 18.2, rounds to 18.
    assert_eq!(log.borrow().viewed, Some((1.3, true, 18.0)));
    assert!(host.layer.tree.reduced_motion());
}

#[test]
fn a_density_change_repaints_without_restart() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    let roomy = Appearance {
        density: celestina_settings::Density::Roomy,
        ..Appearance::default()
    };
    host.appearance(Reading::Read(look_of(roomy, Material::default())), &mut fx);
    assert_eq!((fx.redraws, host.theme.row_height), (1, 48.0));
}

#[test]
fn an_unreadable_appearance_file_keeps_the_last_values() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    let large = Appearance {
        text_scale: TextScale::Large,
        ..Appearance::default()
    };
    host.appearance(Reading::Read(look_of(large, Material::default())), &mut fx);
    host.appearance(Reading::Unreadable, &mut fx);
    assert_eq!(fx.redraws, 1, "nothing to redraw for an unreadable file");
    lay_out(&mut host);
    assert_eq!(log.borrow().viewed, Some((1.15, false, 16.0)));
    // The defaults a malformed read answers are not taken for the file's
    // values: bytes that are not text are an unreadable file.
    let defaults = look_of(Appearance::default(), Material::default());
    assert!(matches!(
        reading(defaults.clone(), Ok(Some(vec![0xff, 0xfe]))),
        Reading::Unreadable
    ));
    assert!(matches!(
        reading(defaults.clone(), Ok(None)),
        Reading::Read(value) if value == defaults
    ));
}

#[test]
fn the_backdrop_is_the_fallback_without_blur() {
    let theme = Theme::dark();
    let plain = Backdrop::of(&theme, false, (800.0, 600.0));
    assert_eq!(plain.fill, Some(theme.compositor_glass_fallback));
    assert_eq!(plain.edge, Some(theme.hairline_window));
    assert_eq!(plain.rim, None);
    assert_eq!(plain.width, 1.0);
    assert_eq!(plain.radius, theme.metrics.radius.window - 0.5);
    assert_eq!(
        plain.edge_rect,
        Rect {
            x: 0.5,
            y: 0.5,
            w: 799.0,
            h: 599.0
        }
    );
}

#[test]
fn the_backdrop_is_the_rim_alone_over_the_blur() {
    let theme = Theme::dark();
    let glass = Backdrop::of(&theme, true, (800.0, 600.0));
    assert_eq!((glass.fill, glass.edge), (None, None));
    assert_eq!(
        glass.rim,
        Some((Rect::whole((800.0, 600.0)), theme.metrics.radius.window))
    );
    let layer = Backdrop::glass(&theme, true, (300.0, 200.0));
    assert_eq!(layer.fill, None);
    assert_eq!(
        layer.rim,
        Some((Rect::whole((300.0, 200.0)), theme.radius_lg))
    );
    let bare = Backdrop::glass(&theme, false, (300.0, 200.0));
    assert_eq!(bare.fill, Some(theme.compositor_glass_fallback));
    assert_eq!(bare.fill_radius, theme.radius_lg);
}

#[test]
fn a_new_material_rebuilds_the_theme_and_redraws() {
    let (mut host, _log) = host();
    let mut fx = Recorder::default();
    let mut material = Material::default();
    material.text.weight = 600;
    host.appearance(
        Reading::Read(look_of(Appearance::default(), material.clone())),
        &mut fx,
    );
    assert_eq!(fx.redraws, 1);
    assert_eq!(host.theme.material.text_weight, 600);
    // The same look again changes nothing.
    host.appearance(
        Reading::Read(look_of(Appearance::default(), material)),
        &mut fx,
    );
    assert_eq!(fx.redraws, 1);
}

#[test]
fn plates_mark_the_content_tree_only_and_leave_the_theme_alone() {
    let (mut host, _log) = host();
    let card = host.theme.card;
    host.sync_plate_edge();
    assert_eq!(host.layer.tree.plate_edge(), None);
    host.follow_plates(true);
    host.sync_plate_edge();
    assert_eq!(
        host.layer.tree.plate_edge(),
        Some(host.theme.material.plate_edge)
    );
    assert_eq!(host.theme.card, card, "other cards keep their fill");
    host.follow_plates(false);
    host.sync_plate_edge();
    assert_eq!(host.layer.tree.plate_edge(), None);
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
        .layer
        .tree
        .node_by_key(Key::named("field"))
        .map(|id| host.layer.tree.rect(id));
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
    let focused_key = |host: &Host<Probe>| {
        host.layer
            .tree
            .highlight()
            .focused
            .map(|id| host.layer.tree.key_of(id))
    };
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
        secret: SecretInput::new(secret()),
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

/// Hematita's curve moved at every refresh of the monitor: a changed view
/// asked for the next frame even when the glide did not.
#[test]
fn a_paced_glide_draws_at_its_own_rate_and_settles_once_it_lands() {
    use celestina_app_kit::motion::PACED_FRAME;
    let (mut host, log) = host();
    let t0 = Instant::now();
    let mut frame = |ms: u64| {
        let now = t0 + Duration::from_millis(ms);
        let again = host.lay_out_measured(SIZE, now, &mut Recorder::default(), measure);
        (again || host.is_animating(now), host.layer.wait(now))
    };
    log.borrow_mut().paced_to = Some(0.0);
    assert_eq!(frame(0), (true, None), "the row is new");
    log.borrow_mut().paced_to = Some(100.0);
    assert_eq!(frame(10), (false, Some(PACED_FRAME)));
    assert_eq!(frame(500), (false, Some(PACED_FRAME)));
    assert_eq!(frame(1010), (true, None), "landed: the tick reads it once");
    assert_eq!(frame(1026), (false, None));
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
    assert!(host.lay_out_measured(
        (500.0, 300.0),
        Instant::now(),
        &mut Recorder::default(),
        measure
    ));
    assert!(!host.lay_out_measured(
        (500.0, 300.0),
        Instant::now(),
        &mut Recorder::default(),
        measure
    ));
    let large = Appearance {
        text_scale: TextScale::Large,
        ..Appearance::default()
    };
    host.appearance(Reading::Read(look_of(large, Material::default())), &mut fx);
    assert!(host.lay_out_measured(
        (500.0, 300.0),
        Instant::now(),
        &mut Recorder::default(),
        measure
    ));
    assert!(!host.lay_out_measured(
        (500.0, 300.0),
        Instant::now(),
        &mut Recorder::default(),
        measure
    ));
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
    let more = host.lay_out_measured(SIZE, Instant::now(), &mut Recorder::default(), measure);
    assert!(more, "the first frame asks for the one its tick reads");
    assert!(!state.borrow().clone().wheel(50.0), "no extent yet");
    host.lay_out_measured(SIZE, Instant::now(), &mut Recorder::default(), measure);
    assert!(state.borrow().clone().wheel(50.0), "the extent is known");
}

#[test]
fn the_scroll_area_lights_nothing_under_the_pointer_and_takes_the_wheel() {
    let (mut host, _state, events) = scrolling(50.0);
    let mut fx = Recorder::default();
    host.lay_out_measured(SIZE, Instant::now(), &mut Recorder::default(), measure);
    // Below the 50 px of content, inside the 200 px viewport.
    let (x, y) = (100.0, 150.0);
    host.handle_input(InputEvent::PointerMotion { x, y }, &mut fx, Instant::now());
    let hovered = host.layer.tree.highlight().hovered;
    assert_eq!(
        hovered.map(|id| host.layer.tree.key_of(id)),
        Some(crate::scroll::wheel_key(area())),
        "the wheel catcher is under the pointer"
    );
    let area_node = host.layer.tree.node_by_key(area());
    assert!(area_node.is_some());
    for node in [area_node, hovered].into_iter().flatten() {
        assert_eq!(host.layer.tree.box_roles(node), (None, None));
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
        assert_eq!(host.layer.tree.box_roles(node), (None, None), "pressed");
    }
    events.borrow_mut().clear();
    host.handle_input(
        InputEvent::Axis {
            x,
            y,
            horizontal: 0.0,
            vertical: 30.0,
            notches: 0.0,
        },
        &mut fx,
        Instant::now(),
    );
    assert!(events
        .borrow()
        .iter()
        .any(|ev| matches!(ev, UiEvent::Scroll(_, _, dy) if *dy == 30.0)));
}

/// A wheel notch moves an application's scroll a whole step, two rows, as
/// `CelestinaWheelScroll.qml` did: the compositor's 15 px per notch made
/// the wheel feel braked in every app (found on 2026-12-15). A touchpad's
/// pixels go through as they are.
#[test]
fn a_wheel_notch_scrolls_a_whole_step_and_a_touchpad_its_pixels() {
    let (mut host, _state, events) = scrolling(600.0);
    let mut fx = Recorder::default();
    host.lay_out_measured(SIZE, Instant::now(), &mut Recorder::default(), measure);
    let (x, y) = (100.0, 150.0);
    host.handle_input(InputEvent::PointerMotion { x, y }, &mut fx, Instant::now());
    let mut at = Instant::now();
    let mut scrolled = |vertical: f32, notches: f32| {
        at += std::time::Duration::from_secs(1);
        events.borrow_mut().clear();
        host.handle_input(
            InputEvent::Axis {
                x,
                y,
                horizontal: 0.0,
                vertical,
                notches,
            },
            &mut fx,
            at,
        );
        events.borrow().iter().find_map(|ev| match ev {
            UiEvent::Scroll(_, _, dy) => Some(*dy),
            _ => None,
        })
    };
    let step = crate::scroll::WHEEL_STEP;
    assert_eq!(step, 3.0 * celestina_tokens::spacing::ROW_HEIGHT);
    assert_eq!(scrolled(15.0, 1.0), Some(step));
    assert_eq!(scrolled(-15.0, -1.0), Some(-step));
    assert_eq!(scrolled(7.5, 0.5), Some(step / 2.0));
    assert_eq!(scrolled(0.0, 1.0), Some(step), "a notch with no pixels");
    assert_eq!(scrolled(4.25, 0.0), Some(4.25), "a touchpad");
}

/// The drop events the probe saw, in order.
fn drop_events(log: &Rc<RefCell<Log>>) -> Vec<UiEvent> {
    log.borrow()
        .events
        .iter()
        .filter(|ev| matches!(ev, UiEvent::DropHover { .. } | UiEvent::Dropped { .. }))
        .cloned()
        .collect()
}

#[test]
fn hover_follows_the_node_and_clears_on_leave() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    lay_out(&mut host);
    let (x, y) = centre_of(&host, button());
    let over = |x, y| InputEvent::DropMotion { x, y, action: None };
    send(&mut host, &mut fx, over(x, y));
    send(&mut host, &mut fx, over(x + 1.0, y));
    send(&mut host, &mut fx, over(390.0, 290.0));
    send(&mut host, &mut fx, over(x, y));
    send(&mut host, &mut fx, InputEvent::DropLeave);
    let hover = |key| UiEvent::DropHover { key };
    assert_eq!(
        drop_events(&log),
        vec![
            hover(Some(button())),
            hover(None),
            hover(Some(button())),
            hover(None)
        ]
    );
}

#[test]
fn a_followed_node_hears_every_motion_and_its_point() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    log.borrow_mut().follows = true;
    lay_out(&mut host);
    let (x, y) = centre_of(&host, button());
    let over = |x| InputEvent::DropMotion { x, y, action: None };
    send(&mut host, &mut fx, over(x));
    send(&mut host, &mut fx, over(x + 1.0));
    send(&mut host, &mut fx, InputEvent::DropLeave);
    let hover = |key| UiEvent::DropHover { key };
    assert_eq!(
        drop_events(&log),
        vec![hover(Some(button())), hover(Some(button())), hover(None)]
    );
    let at = |x| Some(((x, y), None));
    assert_eq!(log.borrow().drop_points, vec![at(x), at(x + 1.0), None]);
}

#[test]
fn dropped_bytes_reach_the_node_exactly() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    lay_out(&mut host);
    let (x, y) = centre_of(&host, button());
    let bytes = b"file:///tmp/caf%E9%20%FF.txt\r\n\xE9".to_vec();
    let action = DropAction::Copy;
    send(
        &mut host,
        &mut fx,
        InputEvent::DropMotion { x, y, action: None },
    );
    let dropped = |x, y, bytes| InputEvent::Dropped {
        x,
        y,
        bytes,
        action,
    };
    send(&mut host, &mut fx, dropped(x, y, bytes.clone()));
    send(&mut host, &mut fx, dropped(390.0, 290.0, b"x".to_vec()));
    assert_eq!(
        drop_events(&log),
        vec![
            UiEvent::DropHover {
                key: Some(button())
            },
            UiEvent::DropHover { key: None },
            UiEvent::Dropped {
                key: button(),
                bytes
            },
        ]
    );
}

fn cx<'a>(host: &'a mut Host<Probe>, fx: &'a mut Recorder) -> AppCx<'a> {
    AppCx::new(fx, &mut host.asks, &mut host.layer.tree, None)
}

#[test]
fn typed_copy_reaches_the_clipboard() {
    let (mut host, _) = host();
    let mut fx = Recorder::default();
    let offers = vec![(
        "x-special/gnome-copied-files".to_owned(),
        b"cut\nfile:///a".to_vec(),
    )];
    assert!(cx(&mut host, &mut fx).copy_typed(offers.clone()));
    assert_eq!(fx.typed_copies, vec![offers]);
}

#[test]
fn pasted_typed_reports_the_mime() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    let (mime, bytes) = ("text/uri-list".to_owned(), b"file:///a\r\n".to_vec());
    send(
        &mut host,
        &mut fx,
        InputEvent::PasteTyped {
            mime: mime.clone(),
            bytes: bytes.clone(),
        },
    );
    assert_eq!(log.borrow().typed, vec![(mime, bytes)]);
}

#[test]
fn a_launch_token_reaches_the_app() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    let token = Some("t-9".to_owned());
    send(
        &mut host,
        &mut fx,
        InputEvent::LaunchToken {
            id: 4,
            token: token.clone(),
        },
    );
    send(
        &mut host,
        &mut fx,
        InputEvent::LaunchToken { id: 5, token: None },
    );
    assert_eq!(log.borrow().tokens, vec![(4, token), (5, None)]);
}

#[test]
fn old_drags_still_copy() {
    let (mut host, _) = host();
    let mut fx = Recorder::default();
    host.asks.held = Some(button());
    assert!(cx(&mut host, &mut fx).start_drag(button(), "text/uri-list", b"a".to_vec()));
    assert_eq!(
        host.asks.drag.take().map(|(_, a)| a),
        Some(DragActions::COPY)
    );
    let both = DragActions {
        copy: true,
        moves: true,
    };
    assert!(cx(&mut host, &mut fx).start_drag_as(button(), "text/uri-list", b"a".to_vec(), both));
    assert_eq!(host.asks.drag.take().map(|(_, a)| a), Some(both));
}

#[test]
fn drops_carry_action_and_position() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    log.borrow_mut().moves = true;
    let (x, y) = centre_of(&host, button());
    let (copy, moves) = (DropAction::Copy, DropAction::Move);
    for action in [copy, moves] {
        let motion = InputEvent::DropMotion {
            x,
            y,
            action: Some(action),
        };
        send(&mut host, &mut fx, motion);
    }
    let bytes = b"file:///a".to_vec();
    let action = moves;
    send(
        &mut host,
        &mut fx,
        InputEvent::Dropped {
            x,
            y,
            bytes: bytes.clone(),
            action,
        },
    );
    let hover = UiEvent::DropHover {
        key: Some(button()),
    };
    let dropped = UiEvent::Dropped {
        key: button(),
        bytes,
    };
    let at = |a| Some(((x, y), Some(a)));
    let log = log.borrow();
    assert_eq!(
        log.events,
        vec![
            hover.clone(),
            hover,
            UiEvent::DropHover { key: None },
            dropped
        ]
    );
    assert_eq!(log.drop_points, vec![at(copy), at(moves), None, at(moves)]);
}

#[test]
fn a_field_set_before_its_first_view_takes_the_text() {
    let log = Rc::new(RefCell::new(Log::default()));
    let probe = Probe {
        log: Rc::clone(&log),
        secret: SecretInput::new(secret()),
    };
    let mut host = Host::new(
        probe,
        &options(),
        Appearance::default(),
        None,
        Rc::default(),
    );
    let mut fx = Recorder::default();
    assert!(!cx(&mut host, &mut fx).set_field_text(FIELD, "informe.txt"));
    lay_out(&mut host);
    assert_eq!(
        host.layer.tree.field(FIELD).map(|f| f.text()),
        Some("informe.txt")
    );
}

#[test]
fn a_shortcut_knows_its_key_and_a_focused_field() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    send(&mut host, &mut fx, plain(XKB_KEY_RETURN));
    tab(&mut host, &mut fx, 2);
    send(&mut host, &mut fx, plain(XKB_KEY_RETURN));
    let pressed = Some((XKB_KEY_RETURN, Modifiers::default()));
    assert_eq!(
        log.borrow().keys_at_shortcut,
        vec![(pressed, false), (pressed, true)]
    );
    assert_eq!(host.asks.key, None);
}

fn press(host: &mut Host<Probe>, fx: &mut Recorder, (x, y): (f32, f32), button: u32) {
    send(host, fx, InputEvent::PointerMotion { x, y });
    send(
        host,
        fx,
        InputEvent::PointerPress {
            x,
            y,
            button,
            serial: 1,
        },
    );
    send(
        host,
        fx,
        InputEvent::PointerRelease {
            x,
            y,
            button,
            serial: 2,
        },
    );
}

#[test]
fn a_press_outside_a_dismissable_node_reaches_the_app() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    log.borrow_mut().dismiss_button = true;
    press(&mut host, &mut fx, (50.0, 20.0), BTN_LEFT);
    assert!(
        log.borrow().outside.is_empty(),
        "a press inside is no dismissal"
    );
    press(&mut host, &mut fx, (300.0, 300.0), BTN_LEFT);
    assert_eq!(log.borrow().outside, [button()]);
}

#[test]
fn the_side_buttons_navigate_back_and_forward() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    press(&mut host, &mut fx, (300.0, 300.0), 0x113);
    press(&mut host, &mut fx, (300.0, 300.0), 0x114);
    assert_eq!(log.borrow().navigations, [false, true]);
    assert!(
        !log.borrow()
            .events
            .iter()
            .any(|e| matches!(e, UiEvent::Click(_))),
        "a side button clicks nothing"
    );
}

#[test]
fn a_menu_opened_at_the_pointer_hangs_from_the_click() {
    let (mut host, log) = host();
    let mut fx = Recorder::default();
    log.borrow_mut().menu_at_pointer = true;
    press(&mut host, &mut fx, (30.0, 15.0), BTN_LEFT);
    let placement = fx.popups.last().copied().expect("a menu opened");
    assert_eq!((placement.anchor.x, placement.anchor.y), (30.0, 15.0));
    assert_eq!(placement.gravity, celestina_wayland::Gravity::BottomRight);
}

#[test]
fn a_menu_leaving_with_a_choice_keeps_it_when_the_window_dismisses_it() {
    let (mut host, log) = host();
    let mut fx = Recorder {
        popup_ids: true,
        ..Recorder::default()
    };
    log.borrow_mut().menu_at_pointer = true;
    press(&mut host, &mut fx, (30.0, 15.0), BTN_LEFT);
    let Some(id) = host.menu.as_ref().map(|menu| menu.id) else {
        unreachable!("a menu opened");
    };
    if let Some(menu) = &host.menu {
        let mut core = menu.core.borrow_mut();
        core.pick(0);
        assert!(core.leave(Instant::now()));
    }
    // A press in the window within its 72 ms exit.
    host.dismiss_menu(false, &mut fx);
    host.menu_closed(id, &mut fx);
    assert_eq!(log.borrow().picks, [0]);
}
