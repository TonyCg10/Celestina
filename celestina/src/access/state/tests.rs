//! The access card's state against fakes of its two boundaries: the
//! backend's worker (a port that records the replies) and the app's host
//! (which records surfaces and notices).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use celestina_paint::{Role, TextStyle, Theme};
use celestina_shell::access::{AppId, Choice, Identity, Kind, Reply, Request};
use celestina_shell::polkit::{FOCUS_GUARD, IDLE_TIMEOUT, KEYBOARD_PROOF};
use celestina_ui::{Key, ViewKind};
use celestina_wayland::{
    Anchoring, InputEvent, KeyboardInteractivity, Layer, LayerSpec, Modifiers, OutputId,
    OutputInfo, RuntimeError, SurfaceId,
};

use super::*;
use crate::access::view::{self, Focus};
use crate::access::{AccessHost, AccessNotice, AccessPort, NAMESPACE};
use crate::polkit::{Notice, PromptHost};
use crate::providers::Reaper;

const RETURN: u32 = 0xff0d;
const ESCAPE: u32 = 0xff1b;
const TAB: u32 = 0xff09;
const SPACE: u32 = 0x20;

// ---- the port -------------------------------------------------------------------------------

#[derive(Default)]
struct PortLog {
    replies: Vec<(RequestId, Reply)>,
}

struct FakePort(Rc<RefCell<PortLog>>);

impl AccessPort for FakePort {
    fn answer(&self, id: RequestId, reply: Reply) {
        self.0.borrow_mut().replies.push((id, reply));
    }

    fn retire(self: Box<Self>) -> Reaper {
        Reaper::default()
    }
}

// ---- the host -------------------------------------------------------------------------------

#[derive(Default)]
struct FakeHost {
    next: u32,
    created: Vec<(SurfaceId, LayerSpec)>,
    destroyed: Vec<SurfaceId>,
    keyboard_closed: usize,
    notices: Vec<AccessNotice>,
    /// Polkit's or the keyring's card holds the keyboard.
    elsewhere: bool,
}

impl PromptHost for FakeHost {
    fn create_surface(&mut self, spec: LayerSpec) -> Result<SurfaceId, RuntimeError> {
        self.next += 1;
        let id = SurfaceId(300 + self.next);
        self.created.push((id, spec));
        Ok(id)
    }

    fn destroy_surface(&mut self, id: SurfaceId) {
        self.destroyed.push(id);
    }

    fn request_redraw(&mut self, _id: SurfaceId) {}

    fn close_keyboard_surfaces(&mut self) {
        self.keyboard_closed += 1;
    }

    fn notice(&mut self, _notice: Notice) {}

    fn prompt_elsewhere(&self) -> bool {
        self.elsewhere
    }
}

impl AccessHost for FakeHost {
    fn access_notice(&mut self, notice: AccessNotice) {
        self.notices.push(notice);
    }
}

// ---- the fixture ----------------------------------------------------------------------------

const SIZE: (f32, f32) = (1280.0, 800.0);

fn info(id: u32, name: &str) -> OutputInfo {
    OutputInfo {
        id: OutputId(id),
        name: name.to_owned(),
        logical_size: (2560, 1440),
        scale: 1.5,
        refresh_mhz: 60_000,
    }
}

fn fake_measure(s: &str, _: &TextStyle, max: Option<f32>) -> (f32, f32) {
    let width = 7.0 * s.chars().count() as f32;
    match max {
        Some(max) if width > max => (max, 16.0 * (width / max).ceil()),
        _ => (width, 16.0),
    }
}

fn camera() -> Request {
    let app_id = match AppId::parse("org.example.Camera") {
        Ok(Some(id)) => id,
        other => panic!("not an app id: {other:?}"),
    };
    Request {
        identity: Identity::Verified {
            name: "Camera Tool".to_owned(),
            app_id,
        },
        kind: Kind::Camera,
        modal: true,
        choices: Vec::new(),
    }
}

fn with_choices() -> Request {
    Request {
        choices: vec![
            Choice::Toggle {
                id: "remember".to_owned(),
                label: "Remember".to_owned(),
                on: false,
            },
            Choice::Pick {
                id: "scope".to_owned(),
                label: "Scope".to_owned(),
                options: vec![
                    ("once".to_owned(), "Once".to_owned()),
                    ("always".to_owned(), "Always".to_owned()),
                ],
                selected: 0,
            },
        ],
        ..camera()
    }
}

struct Fx {
    state: AccessState,
    log: Rc<RefCell<PortLog>>,
    host: FakeHost,
    t0: Instant,
    serial: u32,
}

impl Fx {
    fn new() -> Fx {
        let t0 = Instant::now();
        let log = Rc::new(RefCell::new(PortLog::default()));
        let mut state = AccessState::new(
            Box::new(FakePort(Rc::clone(&log))),
            t0,
            Theme::dark(),
            false,
        );
        let mut host = FakeHost::default();
        state.output_added(&info(1, "DP-1"), &mut host);
        state.output_added(&info(2, "HDMI-A-1"), &mut host);
        Fx {
            state,
            log,
            host,
            t0,
            serial: 10,
        }
    }

    fn at(&self, ms: u64) -> Instant {
        self.t0 + Duration::from_millis(ms)
    }

    fn ctx(&self, ms: u64) -> Ctx<'static> {
        Ctx {
            now: self.at(ms),
            focused_output: Some("HDMI-A-1"),
        }
    }

    fn event(&mut self, ev: AccessEvent, ms: u64) {
        let ctx = self.ctx(ms);
        self.state.on_event(ev, &ctx, &mut self.host);
    }

    fn open(&mut self, id: u64, request: Request, ms: u64) {
        self.event(
            AccessEvent::Open {
                id: RequestId::for_test(id),
                request,
            },
            ms,
        );
    }

    /// Request 1 shown at 0 ms, committed at 10 ms, the keyboard in at
    /// 100 ms (serial 10) and the guard window over at 500 ms.
    fn ready_with(&mut self, request: Request) {
        self.open(1, request, 0);
        self.commit(10);
        self.enter(100);
        self.tick(100 + FOCUS_GUARD.as_millis() as u64);
    }

    fn ready(&mut self) {
        self.ready_with(camera());
    }

    fn commit(&mut self, ms: u64) {
        let card = self.card();
        self.state.surface_committed(card, SIZE, self.at(ms));
    }

    fn card(&self) -> SurfaceId {
        match self.state.card_surface() {
            Some(card) => card,
            None => panic!("no card is up"),
        }
    }

    fn is_up(&self) -> bool {
        self.state.card_surface().is_some()
    }

    fn up_id(&self) -> Option<RequestId> {
        self.state.active.as_ref().map(|card| card.id)
    }

    fn enter(&mut self, ms: u64) -> InputOutcome {
        let card = self.card();
        let ev = InputEvent::FocusEnter {
            serial: 10,
            at: self.at(ms),
        };
        self.state.input(card, ev, self.at(ms))
    }

    fn key_serial(&mut self, serial: u32, keysym: u32, shift: bool, ms: u64) -> InputOutcome {
        let card = self.card();
        let ev = InputEvent::Key {
            keysym,
            code: 0,
            utf8: None,
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            pressed: true,
            serial,
        };
        self.state.input(card, ev, self.at(ms))
    }

    /// A key that began after every earlier one.
    fn key(&mut self, keysym: u32, ms: u64) -> InputOutcome {
        self.serial += 1;
        self.key_serial(self.serial, keysym, false, ms)
    }

    fn back_tab(&mut self, ms: u64) -> InputOutcome {
        self.serial += 1;
        self.key_serial(self.serial, TAB, true, ms)
    }

    fn tick(&mut self, ms: u64) {
        self.state.tick(self.at(ms));
    }

    fn settle(&mut self, ms: u64) {
        let ctx = self.ctx(ms);
        self.state.settle(&ctx, &mut self.host);
    }

    fn lock(&mut self, locked: bool, ms: u64) {
        let ctx = self.ctx(ms);
        self.state.set_locked(locked, &ctx, &mut self.host);
    }

    fn replies(&self) -> Vec<(RequestId, Reply)> {
        self.log.borrow().replies.clone()
    }

    fn focus(&self) -> Option<Focus> {
        self.state.active.as_ref().map(|card| card.focus)
    }

    fn lay_out_card(&mut self, ms: u64) {
        let card = self.card();
        let theme = Theme::dark();
        assert!(self
            .state
            .lay_out(card, SIZE, &theme, self.at(ms), fake_measure));
    }

    /// The centre of the node keyed `key` on the card's surface, laid out at
    /// `ms`.
    fn centre(&mut self, key: Key, ms: u64) -> (f32, f32) {
        self.lay_out_card(ms);
        let Some(card) = self.state.active.as_ref() else {
            panic!("no card");
        };
        let tree = &card.surfaces[0].tree;
        let Some(node) = tree.node_by_key(key) else {
            panic!("no node {key:?}");
        };
        let rect = tree.rect(node);
        (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
    }

    fn pointer(&mut self, ev: InputEvent, ms: u64) -> InputOutcome {
        let card = self.card();
        self.state.input(card, ev, self.at(ms))
    }

    fn move_to(&mut self, (x, y): (f32, f32), ms: u64) {
        self.pointer(InputEvent::PointerMotion { x, y }, ms);
    }

    /// A press at `press` ms and a release at `release` ms, both at `(x, y)`.
    fn press_release(&mut self, (x, y): (f32, f32), press: u64, release: u64) -> InputOutcome {
        self.pointer(
            InputEvent::PointerPress {
                x,
                y,
                button: 0x110,
                serial: 900,
            },
            press,
        );
        self.pointer(
            InputEvent::PointerRelease {
                x,
                y,
                button: 0x110,
                serial: 901,
            },
            release,
        )
    }

    /// The pointer comes to `key` at `ms` and clicks it.
    fn click(&mut self, key: Key, ms: u64) -> InputOutcome {
        let at = self.centre(key, ms);
        for x in [at.0 - 2.0, at.0 - 1.0, at.0] {
            self.move_to((x, at.1), ms);
        }
        self.press_release(at, ms, ms + 1)
    }

    fn exclusive(&self) -> Vec<LayerSpec> {
        self.host
            .created
            .iter()
            .filter(|(_, spec)| spec.keyboard == KeyboardInteractivity::Exclusive)
            .map(|(_, spec)| spec.clone())
            .collect()
    }

    fn card_view(&self, ms: u64) -> celestina_ui::View {
        let Some(card) = self.state.active.as_ref() else {
            panic!("no card");
        };
        view::card_surface(
            &Theme::dark(),
            SIZE,
            &card.model(self.at(ms)),
            card.request.modal,
        )
    }
}

fn granted(choices: Option<Vec<(&str, &str)>>) -> Reply {
    Reply::Response {
        code: 0,
        choices: choices.map(|pairs| {
            pairs
                .into_iter()
                .map(|(id, value)| (id.to_owned(), value.to_owned()))
                .collect()
        }),
    }
}

fn denied() -> Reply {
    Reply::Response {
        code: 1,
        choices: None,
    }
}

// ---- showing ----------------------------------------------------------------------------------

#[test]
fn an_open_maps_a_card_with_exclusive_keyboard_and_dims_elsewhere() {
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    assert!(fx.is_up());
    assert_eq!(fx.host.keyboard_closed, 1, "the other holders went first");
    assert_eq!(
        fx.exclusive(),
        vec![LayerSpec {
            output: Some(OutputId(2)),
            namespace: "celestina-access-prompt",
            layer: Layer::Overlay,
            anchor: Anchoring::Fill,
            size: (0, 0),
            exclusive_zone: -1,
            keyboard: KeyboardInteractivity::Exclusive,
        }]
    );
    assert_eq!(NAMESPACE, "celestina-access-prompt");
    let dims: Vec<&LayerSpec> = fx
        .host
        .created
        .iter()
        .filter(|(_, spec)| spec.keyboard == KeyboardInteractivity::None)
        .map(|(_, spec)| spec)
        .collect();
    assert_eq!(dims.len(), 1);
    assert_eq!(dims[0].output, Some(OutputId(1)));
    assert_eq!(dims[0].anchor, Anchoring::Fill);
    assert!(fx.state.keyboard_claimed());
    assert!(fx.state.owns(fx.card()));
    assert!(fx.replies().is_empty());
}

#[test]
fn non_modal_maps_one_centred_surface_and_no_scrim() {
    let mut fx = Fx::new();
    fx.open(
        1,
        Request {
            modal: false,
            ..camera()
        },
        0,
    );
    assert_eq!(fx.host.created.len(), 1, "no dim on the other output");
    let (_, spec) = &fx.host.created[0];
    assert_eq!(spec.anchor, Anchoring::Centred);
    assert_eq!(spec.keyboard, KeyboardInteractivity::Exclusive);
    assert_eq!(spec.output, Some(OutputId(2)));
    assert_eq!(spec.namespace, NAMESPACE);
    assert_eq!(spec.size.0, crate::polkit::view::CARD_W as u32);
    assert!(spec.size.1 > 0);
    let mut scrim = false;
    fn walk(view: &celestina_ui::View, scrim: &mut bool) {
        if matches!(
            view.kind,
            ViewKind::Box {
                fill: Some(Role::Scrim),
                ..
            }
        ) {
            *scrim = true;
        }
        for child in &view.children {
            walk(child, scrim);
        }
    }
    walk(&fx.card_view(0), &mut scrim);
    assert!(!scrim, "no scrim");
    assert_eq!(
        fx.card_view(0).key,
        view::card_key(),
        "the card is the surface"
    );
}

// ---- the keyboard -----------------------------------------------------------------------------

#[test]
fn focus_starts_on_deny() {
    let mut fx = Fx::new();
    fx.ready_with(with_choices());
    assert_eq!(fx.focus(), Some(Focus::Deny));
}

#[test]
fn enter_on_deny_focus_denies() {
    let mut fx = Fx::new();
    fx.ready();
    fx.key(RETURN, 600);
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), denied())]);
    assert!(!fx.is_up());
}

#[test]
fn escape_denies() {
    let mut fx = Fx::new();
    fx.ready();
    let outcome = fx.key(ESCAPE, 600);
    assert!(outcome.settle);
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), denied())]);
}

#[test]
fn tab_then_enter_grants() {
    let mut fx = Fx::new();
    fx.ready();
    fx.key(TAB, 600);
    assert_eq!(fx.focus(), Some(Focus::Grant));
    fx.key(RETURN, 610);
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), granted(None))]);
    // Space on grant grants too.
    let mut fx = Fx::new();
    fx.ready();
    fx.back_tab(600);
    assert_eq!(fx.focus(), Some(Focus::Grant), "Shift+Tab wraps");
    fx.key(SPACE, 610);
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), granted(None))]);
}

#[test]
fn keys_pressed_before_the_enter_are_dropped() {
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    fx.commit(10);
    // Before any enter: nothing knows the keyboard is here.
    fx.key_serial(5, TAB, false, 50);
    fx.enter(100);
    // Keys that began before the enter (serials 9 and 8 < 10), after the
    // guard.
    fx.key_serial(9, TAB, false, 600);
    assert_eq!(fx.focus(), Some(Focus::Deny));
    fx.key_serial(8, RETURN, false, 610);
    assert!(fx.replies().is_empty());
    assert!(fx.is_up());
    // A key that began after it acts.
    fx.key_serial(11, RETURN, false, 620);
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), denied())]);
}

#[test]
fn nothing_grants_inside_the_guard() {
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    fx.commit(10);
    fx.enter(100);
    // Inside the guard: no key moves the focus or answers.
    fx.key(TAB, 200);
    assert_eq!(fx.focus(), Some(Focus::Deny));
    fx.key(RETURN, 210);
    fx.key(ESCAPE, 220);
    // Grant is drawn off and a click on it does nothing.
    assert!(!fx
        .state
        .active
        .as_ref()
        .is_some_and(|card| card.model(fx.at(300)).grant_enabled()));
    fx.click(view::grant_key(), 300);
    // A press inside the guard released after it does nothing either.
    let at = fx.centre(view::grant_key(), 450);
    fx.press_release(at, 450, 550);
    assert!(fx.replies().is_empty());
    assert!(fx.is_up());
    assert!(fx
        .state
        .active
        .as_ref()
        .is_some_and(|card| card.model(fx.at(620)).grant_enabled()));
}

#[test]
fn a_dropped_press_restarts_the_guard() {
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    fx.commit(10);
    fx.enter(100);
    // Still typing: each press comes less than the guard after the last one.
    for ms in [400, 700, 1_000] {
        fx.key(SPACE, ms);
    }
    assert!(fx.replies().is_empty(), "typing answers nothing");
    assert_eq!(fx.state.next_wake(fx.at(1_000)), Some(FOCUS_GUARD));
    // A pointer that came over the card inside the longer guard is stale.
    fx.click(view::grant_key(), 1_300);
    fx.click(view::deny_key(), 1_390);
    assert!(fx.replies().is_empty());
    // Quiet for the whole guard: the next press is the person's.
    fx.key(SPACE, 1_400);
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), denied())]);
}

#[test]
fn the_guard_starts_over_when_the_keyboard_comes_back() {
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    fx.commit(10);
    fx.enter(100);
    let lost = fx.card();
    let at = fx.at(3_000);
    fx.state.input(lost, InputEvent::FocusLost, at);
    fx.enter(3_500);
    fx.key(SPACE, 3_800);
    fx.key(SPACE, 4_100);
    assert!(fx.replies().is_empty(), "the old cap does not count");
    fx.key(SPACE, 4_500);
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), denied())]);
}

#[test]
fn the_guard_never_grows_past_its_cap() {
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    fx.commit(10);
    fx.enter(100);
    for ms in (400..2_100).step_by(300) {
        fx.key(TAB, ms);
    }
    assert_eq!(fx.focus(), Some(Focus::Deny));
    fx.key(TAB, 2_099);
    assert_eq!(fx.focus(), Some(Focus::Deny));
    fx.key(TAB, 2_100);
    assert_eq!(fx.focus(), Some(Focus::Grant));
}

// ---- the pointer ------------------------------------------------------------------------------

/// The card with the pointer at rest on `key` since it mapped, after the
/// guard.
fn resting_on(key: Key) -> (Fx, (f32, f32)) {
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    fx.commit(10);
    let at = fx.centre(key, 20);
    fx.move_to(at, 20);
    fx.enter(100);
    fx.tick(600);
    // The answers are drawn off during the guard.
    fx.lay_out_card(600);
    (fx, at)
}

#[test]
fn a_pointer_at_rest_on_an_answer_must_move_first() {
    for (key, reply) in [
        (view::deny_key(), denied()),
        (view::grant_key(), granted(None)),
    ] {
        let (mut fx, (x, y)) = resting_on(key);
        fx.press_release((x, y), 700, 701);
        assert!(fx.replies().is_empty(), "a resting pointer answers nothing");
        assert!(fx.is_up());
        // Moving on the button is enough; it need not leave.
        fx.move_to((x + 1.0, y), 800);
        fx.move_to((x + 2.0, y), 805);
        fx.press_release((x + 2.0, y), 810, 811);
        assert_eq!(fx.replies(), vec![(RequestId::for_test(1), reply)]);
    }
}

#[test]
fn a_motion_that_changes_no_place_is_no_movement() {
    let (mut fx, at) = resting_on(view::grant_key());
    // The same place told again, also after a leave: the compositor does it
    // when a surface is configured.
    fx.move_to(at, 700);
    fx.pointer(InputEvent::PointerLeave, 710);
    fx.move_to(at, 720);
    fx.press_release(at, 730, 731);
    assert!(fx.replies().is_empty());
}

#[test]
fn a_card_that_moves_under_a_pointer_at_rest_is_no_movement() {
    // One new place alone: the compositor's word, before anything explains it.
    let (mut fx, (x, y)) = resting_on(view::grant_key());
    fx.move_to((x + 1.0, y), 700);
    fx.press_release((x + 1.0, y), 710, 711);
    assert!(fx.replies().is_empty(), "one change");
    // The outputs' layout changes between two of them.
    fx.state.outputs_changed();
    fx.move_to((x + 2.0, y), 720);
    fx.move_to((x + 3.0, y), 730);
    fx.press_release((x + 3.0, y), 740, 741);
    assert!(fx.replies().is_empty(), "the outputs changed");
    // The surface is laid out at another size between two of them.
    let card = fx.card();
    let (theme, now) = (Theme::dark(), fx.at(750));
    let size = (SIZE.0 + 2.0, SIZE.1);
    assert!(fx.state.lay_out(card, size, &theme, now, fake_measure));
    fx.move_to((x + 4.0, y), 760);
    fx.move_to((x + 5.0, y), 770);
    fx.press_release((x + 5.0, y), 780, 781);
    assert!(fx.replies().is_empty(), "the size changed");
    // From there on the person's own movement counts.
    fx.move_to((x + 4.0, y), 790);
    fx.press_release((x + 4.0, y), 800, 801);
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), granted(None))]);
}

#[test]
fn a_press_before_the_keyboard_came_back_answers_nothing() {
    let (mut fx, (x, y)) = resting_on(view::grant_key());
    fx.move_to((x + 1.0, y), 700);
    fx.move_to((x + 2.0, y), 710);
    let x = x + 2.0;
    let (button, serial) = (0x110, 900);
    fx.pointer(
        InputEvent::PointerPress {
            x,
            y,
            button,
            serial,
        },
        720,
    );
    fx.pointer(InputEvent::FocusLost, 730);
    fx.enter(740);
    fx.lay_out_card(1300);
    fx.pointer(
        InputEvent::PointerRelease {
            x,
            y,
            button,
            serial,
        },
        1310,
    );
    assert!(fx.replies().is_empty());
}

#[test]
fn another_button_opens_no_click_begun_inside_the_guard() {
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    fx.commit(10);
    fx.enter(100);
    let (x, y) = fx.centre(view::deny_key(), 200);
    let press = |button| InputEvent::PointerPress {
        x,
        y,
        button,
        serial: 900,
    };
    fx.move_to((x, y), 200);
    fx.pointer(press(0x110), 210);
    fx.lay_out_card(600);
    for step in [1.0, 2.0, 0.0] {
        fx.move_to((x + step, y), 700);
    }
    fx.pointer(press(0x111), 710);
    fx.pointer(
        InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 901,
        },
        720,
    );
    assert!(fx.replies().is_empty());
}

#[test]
fn the_first_place_told_after_the_guard_is_no_movement() {
    let mut fx = Fx::new();
    fx.ready();
    let at = fx.centre(view::grant_key(), 600);
    fx.move_to(at, 700);
    fx.press_release(at, 710, 711);
    assert!(fx.replies().is_empty());
}

#[test]
fn a_movement_counts_only_after_the_guard_and_before_the_press() {
    // Inside the guard (it ends at 500).
    let (mut fx, (x, y)) = {
        let mut fx = Fx::new();
        fx.open(1, camera(), 0);
        fx.commit(10);
        let at = fx.centre(view::grant_key(), 20);
        fx.move_to(at, 20);
        fx.enter(100);
        (fx, at)
    };
    fx.move_to((x - 1.0, y), 300);
    fx.move_to((x + 1.0, y), 310);
    fx.lay_out_card(600);
    fx.press_release((x + 1.0, y), 700, 701);
    assert!(fx.replies().is_empty(), "moved inside the guard");
    // Pressed at rest, moved with the button down.
    let press = InputEvent::PointerPress {
        x: x + 1.0,
        y,
        button: 0x110,
        serial: 900,
    };
    fx.pointer(press, 800);
    fx.move_to((x - 1.0, y), 810);
    fx.move_to((x, y), 811);
    let release = InputEvent::PointerRelease {
        x,
        y,
        button: 0x110,
        serial: 901,
    };
    fx.pointer(release, 820);
    assert!(fx.replies().is_empty(), "moved after the press");
    // Outside the card is not over it.
    let (mut fx, at) = resting_on(view::grant_key());
    fx.move_to((5.0, 5.0), 700);
    fx.move_to((6.0, 5.0), 710);
    fx.move_to((7.0, 5.0), 711);
    fx.press_release(at, 720, 721);
    assert!(fx.replies().is_empty(), "moved outside the card");
}

#[test]
fn a_click_outside_the_card_does_nothing() {
    let mut fx = Fx::new();
    fx.ready();
    fx.lay_out_card(600);
    fx.move_to((5.0, 5.0), 600);
    fx.press_release((5.0, 5.0), 600, 601);
    assert!(fx.replies().is_empty());
    assert!(fx.is_up());
    // A click on deny, after the guard, is the person's answer.
    fx.click(view::deny_key(), 700);
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), denied())]);
}

#[test]
fn granted_choices_reach_the_port() {
    let mut fx = Fx::new();
    fx.ready_with(with_choices());
    // Deny → (back) the pick: Space chooses its next option.
    fx.back_tab(600);
    assert_eq!(fx.focus(), Some(Focus::Choice(1)));
    fx.key(SPACE, 610);
    // The toggle: Space flips it.
    fx.back_tab(620);
    assert_eq!(fx.focus(), Some(Focus::Choice(0)));
    fx.key(SPACE, 630);
    // Tab past the pick and deny to grant.
    fx.key(TAB, 640);
    fx.key(TAB, 650);
    fx.key(TAB, 660);
    assert_eq!(fx.focus(), Some(Focus::Grant));
    fx.key(RETURN, 670);
    assert_eq!(
        fx.replies(),
        vec![(
            RequestId::for_test(1),
            granted(Some(vec![("remember", "true"), ("scope", "always")]))
        )]
    );
    // A click on a segment chooses it, and a click on the capsule flips it.
    let mut fx = Fx::new();
    fx.ready_with(with_choices());
    fx.click(
        celestina_app::controls::segment_key(&view::choice_key(1), 1),
        600,
    );
    fx.click(view::choice_key(0), 700);
    fx.click(view::grant_key(), 800);
    assert_eq!(
        fx.replies(),
        vec![(
            RequestId::for_test(1),
            granted(Some(vec![("remember", "true"), ("scope", "always")]))
        )]
    );
}

// ---- endings without a person -----------------------------------------------------------------

#[test]
fn an_unproven_keyboard_replies_an_error() {
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    fx.commit(10);
    let proof = 10 + KEYBOARD_PROOF.as_millis() as u64;
    fx.tick(proof - 1);
    assert!(fx.is_up());
    fx.tick(proof);
    assert!(!fx.is_up());
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), Reply::Error)]);
    assert!(fx.state.needs_settle(fx.at(proof)));
    fx.settle(proof);
    assert_eq!(fx.host.notices, vec![AccessNotice::Unshown], "one notice");
    fx.settle(proof + 10);
    assert_eq!(fx.host.notices.len(), 1);

    // A card the compositor never configures replies an error too.
    let mut fx = Fx::new();
    fx.open(1, camera(), 0);
    let map = crate::polkit::state::MAP_TIMEOUT.as_millis() as u64;
    fx.tick(map);
    assert!(!fx.is_up());
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), Reply::Error)]);
}

#[test]
fn idle_replies_an_error() {
    let mut fx = Fx::new();
    fx.ready();
    let idle = 10 + IDLE_TIMEOUT.as_millis() as u64;
    fx.tick(idle - 1);
    assert!(fx.is_up());
    fx.tick(idle);
    assert!(!fx.is_up());
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), Reply::Error)]);
    fx.settle(idle);
    assert!(fx.host.notices.is_empty());
}

#[test]
fn a_card_up_at_lock_is_retired_with_an_error() {
    let mut fx = Fx::new();
    fx.ready();
    fx.open(2, camera(), 600);
    let card = fx.card();
    fx.lock(true, 700);
    assert!(!fx.is_up());
    assert!(fx.host.destroyed.contains(&card));
    assert_eq!(
        fx.replies(),
        vec![
            (RequestId::for_test(1), Reply::Error),
            (RequestId::for_test(2), Reply::Error)
        ],
        "the card and the one waiting"
    );
    fx.lock(false, 5_000);
    assert!(!fx.is_up(), "nothing comes back");
}

#[test]
fn a_request_while_locked_is_refused_at_once() {
    let mut fx = Fx::new();
    fx.lock(true, 0);
    fx.open(1, camera(), 10);
    assert!(fx.host.created.is_empty());
    assert!(!fx.is_up());
    assert_eq!(fx.replies(), vec![(RequestId::for_test(1), Reply::Error)]);
    fx.lock(false, 20);
    assert!(!fx.is_up());
}

#[test]
fn closed_retires_without_a_reply() {
    let mut fx = Fx::new();
    fx.ready();
    fx.open(2, camera(), 600);
    let created: Vec<SurfaceId> = fx.host.created.iter().map(|(s, _)| *s).collect();
    fx.event(
        AccessEvent::Closed {
            id: RequestId::for_test(1),
        },
        700,
    );
    assert!(!fx.is_up());
    for surface in &created {
        assert!(fx.host.destroyed.contains(surface));
    }
    // The one waiting is closed before its turn.
    fx.event(
        AccessEvent::Closed {
            id: RequestId::for_test(2),
        },
        800,
    );
    fx.settle(5_000);
    assert!(!fx.is_up());
    assert!(fx.replies().is_empty(), "a close is not answered");
    assert!(!fx.state.keyboard_claimed());
}

// ---- the queue --------------------------------------------------------------------------------

#[test]
fn waits_while_another_prompt_holds_the_keyboard() {
    let mut fx = Fx::new();
    fx.host.elsewhere = true;
    fx.open(1, camera(), 0);
    assert!(fx.host.created.is_empty());
    assert!(!fx.is_up());
    assert!(fx.replies().is_empty(), "it waits, it is not refused");
    assert!(
        fx.state.next_wake(fx.at(0)).is_some(),
        "it looks again later"
    );
    fx.settle(100);
    assert!(!fx.is_up());
    fx.host.elsewhere = false;
    fx.settle(200);
    assert!(fx.is_up());
}

#[test]
fn one_card_at_a_time_and_the_next_follows() {
    let mut fx = Fx::new();
    fx.ready();
    fx.open(2, camera(), 600);
    assert_eq!(fx.exclusive().len(), 1, "one card");
    assert_eq!(fx.up_id(), Some(RequestId::for_test(1)));
    fx.key(ESCAPE, 700);
    fx.settle(700);
    assert!(!fx.is_up(), "the next waits the regrab gap");
    let wake = fx.state.next_wake(fx.at(700));
    assert!(wake.is_some_and(|w| w <= Duration::from_secs(3)));
    assert!(!fx.state.needs_settle(fx.at(3_699)));
    assert!(fx.state.needs_settle(fx.at(3_700)));
    fx.settle(3_700);
    assert_eq!(fx.up_id(), Some(RequestId::for_test(2)));
    assert_eq!(fx.exclusive().len(), 2);
    assert_eq!(fx.focus(), Some(Focus::Deny));
}

#[test]
fn the_dumpable_window_is_open_only_while_a_card_is_up() {
    let mut fx = Fx::new();
    fx.state
        .set_dumpable(crate::polkit::dumpable::DumpableWindow::inert());
    assert!(!fx.state.dumpable.is_open());
    fx.ready();
    assert!(fx.state.dumpable.is_open());
    fx.key(ESCAPE, 600);
    assert!(!fx.state.dumpable.is_open());
    fx.open(2, camera(), 4_000);
    assert!(fx.state.dumpable.is_open());
    fx.lock(true, 4_100);
    assert!(!fx.state.dumpable.is_open(), "closed at the lock");
    fx.lock(false, 4_200);
    fx.open(3, camera(), 8_000);
    assert!(fx.state.dumpable.is_open());
    let mut host = std::mem::take(&mut fx.host);
    fx.state.shut_down(fx.at(9_000), &mut host);
    assert!(!fx.state.dumpable.is_open());
    assert_eq!(
        fx.replies().last(),
        Some(&(RequestId::for_test(3), Reply::Error))
    );
}

#[test]
fn a_button_under_the_pointer_is_built_again() {
    // The views read the highlight: without a new view a button never showed
    // its hover nor its press, and the card looked dead.
    let mut fx = Fx::new();
    fx.ready();
    let at = fx.centre(view::deny_key(), 600);
    fx.lay_out_card(5000);
    let gliding = |fx: &Fx, ms| {
        let card = fx.state.active.as_ref().expect("a card");
        card.surfaces[0].controls.is_animating(fx.at(ms))
    };
    assert!(!gliding(&fx, 5001), "at rest");
    fx.move_to(at, 5010);
    fx.lay_out_card(5010);
    assert!(gliding(&fx, 5011), "hover");
    fx.lay_out_card(9000);
    fx.lay_out_card(9001);
    let (x, y) = at;
    fx.pointer(
        InputEvent::PointerPress {
            x,
            y,
            button: 0x110,
            serial: 900,
        },
        9010,
    );
    fx.lay_out_card(9010);
    assert!(gliding(&fx, 9011), "press");
}
