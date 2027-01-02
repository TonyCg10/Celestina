//! The keyring card's state against fakes of its two boundaries: the
//! prompter's worker (a port that records the answers) and the app's host.
//! The sessions are minted by the real pure prompter, the only owner of
//! session ids.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use celestina_paint::{Role, TextStyle, Theme};
use celestina_shell::keyring::exchange::from_private_key;
use celestina_shell::keyring::prompter::{
    Event, IvSource, KeySource, PromptKind, PromptText, Prompter, SessionId,
};
use celestina_shell::keyring::CALLBACK_PREFIX;
use celestina_shell::polkit::{FOCUS_GRACE, FOCUS_GUARD, KEYBOARD_PROOF};
use celestina_ui::{SecretFieldState, ViewKind};
use celestina_wayland::{
    Anchoring, InputEvent, KeyboardInteractivity, Layer, LayerSpec, Modifiers, OutputId,
    OutputInfo, RuntimeError, SurfaceId,
};

use super::*;
use crate::copy;
use crate::keyring::view::{self, Focus, Phase};
use crate::keyring::{KeyringPort, NAMESPACE};
use crate::polkit::{Notice, PromptHost};
use crate::providers::keyring::Reply;
use crate::providers::Reaper;

const RETURN: u32 = 0xff0d;
const ESCAPE: u32 = 0xff1b;
const TAB: u32 = 0xff09;
const LEFT_TAB: u32 = 0xfe20;
const SPACE: u32 = 0x20;

// ---- sessions ------------------------------------------------------------------------------

/// Session ids from the real prompter: one session begun, performed and
/// stopped after another.
fn sessions() -> [SessionId; 3] {
    static IDS: OnceLock<[SessionId; 3]> = OnceLock::new();
    *IDS.get_or_init(|| {
        let keys: KeySource = Box::new(|| from_private_key(&[0x11; 192]));
        let ivs: IvSource = Box::new(|| Ok([7; 16]));
        let mut prompter = Prompter::new(keys, ivs);
        let owner = ":1.7";
        prompter.set_owner(Some(owner));
        let peer = match from_private_key(&[0x22; 192]) {
            Ok(peer) => peer.begin(),
            Err(err) => panic!("the peer's key: {err:?}"),
        };
        let mut ids = Vec::new();
        for n in 0..3 {
            let path = format!("{CALLBACK_PREFIX}p{n}");
            let _ = prompter.call(
                owner,
                celestina_shell::keyring::prompter::Incoming::Begin { path: &path },
            );
            let step = prompter.call(
                owner,
                celestina_shell::keyring::prompter::Incoming::Perform {
                    path: &path,
                    kind: "password",
                    properties: Vec::new(),
                    exchange: &peer,
                },
            );
            match step.events.as_slice() {
                [Event::Show { session, .. }] => ids.push(*session),
                other => panic!("expected one Show, got {other:?}"),
            }
            let _ = prompter.call(
                owner,
                celestina_shell::keyring::prompter::Incoming::Stop { path: &path },
            );
        }
        match ids.as_slice() {
            [a, b, c] => [*a, *b, *c],
            _ => panic!("three sessions"),
        }
    })
}

// ---- the port -------------------------------------------------------------------------------

/// A [`Reply`] as the tests compare it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Got {
    Password {
        bytes: Vec<u8>,
        choice: Option<bool>,
    },
    Confirm {
        choice: Option<bool>,
    },
    Cancel,
    Dismiss,
}

#[derive(Default)]
struct PortLog {
    answers: Vec<(SessionId, Got)>,
}

struct FakePort(Rc<RefCell<PortLog>>);

impl KeyringPort for FakePort {
    fn answer(&self, session: SessionId, reply: Reply) {
        let got = match reply {
            Reply::Password { secret, choice } => {
                let mut bytes = Vec::new();
                assert!(secret.write_to(&mut bytes).is_ok());
                Got::Password { bytes, choice }
            }
            Reply::Confirm { choice } => Got::Confirm { choice },
            Reply::Cancel => Got::Cancel,
            Reply::Dismiss => Got::Dismiss,
        };
        self.0.borrow_mut().answers.push((session, got));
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
    /// Polkit's card holds the keyboard.
    elsewhere: bool,
}

impl PromptHost for FakeHost {
    fn create_surface(&mut self, spec: LayerSpec) -> Result<SurfaceId, RuntimeError> {
        self.next += 1;
        let id = SurfaceId(200 + self.next);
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

// ---- the fixture ----------------------------------------------------------------------------

const SIZE: (f32, f32) = (1280.0, 800.0);

struct Fx {
    state: KeyringState,
    log: Rc<RefCell<PortLog>>,
    host: FakeHost,
    t0: Instant,
}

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

fn login_prompt() -> PromptText {
    PromptText {
        title: "Open the Login keyring".to_owned(),
        message: "Authentication required".to_owned(),
        ..PromptText::default()
    }
}

fn new_password() -> PromptText {
    PromptText {
        password_new: true,
        ..login_prompt()
    }
}

fn collect(view: &celestina_ui::View, out: &mut Vec<String>) {
    if let ViewKind::Text { text, .. } = &view.kind {
        out.push(text.clone());
    }
    for child in &view.children {
        collect(child, out);
    }
}

impl Fx {
    fn new() -> Fx {
        let t0 = Instant::now();
        let log = Rc::new(RefCell::new(PortLog::default()));
        let mut state = KeyringState::new(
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

    fn event(&mut self, ev: Event, ms: u64) {
        let ctx = self.ctx(ms);
        self.state.on_event(ev, &ctx, &mut self.host);
    }

    fn show_at(&mut self, session: SessionId, kind: PromptKind, text: PromptText, ms: u64) {
        self.event(
            Event::Show {
                session,
                kind,
                text,
            },
            ms,
        );
    }

    /// Session 0's prompt of `kind`, shown at 0 ms, its card committed at
    /// 10 ms, the keyboard in at 100 ms (serial 10) and the guard window
    /// over at 500 ms.
    fn ready_with(&mut self, kind: PromptKind, text: PromptText) -> SessionId {
        let session = sessions()[0];
        self.show_at(session, kind, text, 0);
        self.commit(10);
        self.enter(10, 100);
        self.tick(100 + FOCUS_GUARD.as_millis() as u64);
        session
    }

    fn ready(&mut self) -> SessionId {
        self.ready_with(PromptKind::Password, login_prompt())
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

    fn enter(&mut self, serial: u32, ms: u64) -> InputOutcome {
        let card = self.card();
        let ev = InputEvent::FocusEnter {
            serial,
            at: self.at(ms),
        };
        self.state.input(card, ev, self.at(ms))
    }

    fn leave(&mut self, ms: u64) -> InputOutcome {
        let card = self.card();
        self.state.input(card, InputEvent::FocusLost, self.at(ms))
    }

    fn key_with(&mut self, serial: u32, keysym: u32, shift: bool, ms: u64) -> InputOutcome {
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

    fn key(&mut self, serial: u32, keysym: u32, ms: u64) -> InputOutcome {
        self.key_with(serial, keysym, false, ms)
    }

    fn typed(&mut self, serial: u32, text: &str, ms: u64) {
        let card = self.card();
        let mut serial = serial;
        for c in text.chars() {
            let ev = InputEvent::Key {
                keysym: u32::from(c),
                code: 0,
                utf8: Some(c.to_string()),
                modifiers: Modifiers::default(),
                pressed: true,
                serial,
            };
            self.state.input(card, ev, self.at(ms));
            serial = serial.wrapping_add(1);
        }
    }

    fn tick(&mut self, ms: u64) {
        self.state.tick(self.at(ms));
    }

    fn settle(&mut self, ms: u64) {
        let ctx = self.ctx(ms);
        self.state.settle(&ctx, &mut self.host);
    }

    fn answers(&self) -> Vec<(SessionId, Got)> {
        self.log.borrow().answers.clone()
    }

    fn focus(&self) -> Option<Focus> {
        self.state.active.as_ref().map(|card| card.focus)
    }

    fn fields(&self) -> Option<(SecretFieldState, SecretFieldState)> {
        self.state
            .active
            .as_ref()
            .map(|card| (card.model().field1, card.model().field2))
    }

    fn secrets_empty(&self) -> Option<(bool, bool)> {
        self.state
            .active
            .as_ref()
            .map(|card| (card.secret1.is_empty(), card.secret2.is_empty()))
    }

    fn texts(&self) -> Vec<String> {
        let Some(card) = self.state.active.as_ref() else {
            return Vec::new();
        };
        let view = view::card_surface(&Theme::dark(), SIZE, &card.model());
        let mut out = Vec::new();
        collect(&view, &mut out);
        out
    }

    fn ready_to_continue(&self) -> bool {
        self.state
            .active
            .as_ref()
            .is_some_and(|card| card.model().ready())
    }

    fn lay_out_card(&mut self, ms: u64) {
        let card = self.card();
        let theme = Theme::dark();
        assert!(self
            .state
            .lay_out(card, SIZE, &theme, self.at(ms), fake_measure));
    }

    fn click(&mut self, key: celestina_ui::Key, ms: u64) -> InputOutcome {
        self.click_held(key, ms, ms + 1)
    }

    /// A click pressed at `press` and released at `release`.
    fn click_held(&mut self, key: celestina_ui::Key, press: u64, release: u64) -> InputOutcome {
        self.lay_out_card(press);
        let Some(card) = self.state.active.as_ref() else {
            panic!("no card");
        };
        let tree = &card.surfaces[0].tree;
        let Some(node) = tree.node_by_key(key) else {
            panic!("no node");
        };
        let rect = tree.rect(node);
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let surface = self.card();
        self.state.input(
            surface,
            InputEvent::PointerPress {
                x,
                y,
                button: 0x110,
                serial: 900,
            },
            self.at(press),
        );
        self.state.input(
            surface,
            InputEvent::PointerRelease {
                x,
                y,
                button: 0x110,
                serial: 901,
            },
            self.at(release),
        )
    }

    fn exclusive(&self) -> Vec<LayerSpec> {
        self.host
            .created
            .iter()
            .filter(|(_, spec)| spec.keyboard == KeyboardInteractivity::Exclusive)
            .map(|(_, spec)| spec.clone())
            .collect()
    }
}

// ---- showing ----------------------------------------------------------------------------------

#[test]
fn a_show_maps_a_card_with_exclusive_keyboard_and_dims_elsewhere() {
    let mut fx = Fx::new();
    fx.show_at(sessions()[0], PromptKind::Password, login_prompt(), 0);
    assert!(fx.is_up());
    assert_eq!(fx.host.keyboard_closed, 1, "the other holders went first");
    assert_eq!(
        fx.exclusive(),
        vec![LayerSpec {
            output: Some(OutputId(2)),
            namespace: "celestina-keyring-prompt",
            layer: Layer::Overlay,
            anchor: Anchoring::Fill,
            size: (0, 0),
            exclusive_zone: -1,
            keyboard: KeyboardInteractivity::Exclusive,
        }]
    );
    assert_eq!(NAMESPACE, "celestina-keyring-prompt");
    let dims: Vec<&LayerSpec> = fx
        .host
        .created
        .iter()
        .filter(|(_, spec)| spec.keyboard == KeyboardInteractivity::None)
        .map(|(_, spec)| spec)
        .collect();
    assert_eq!(dims.len(), 1);
    assert_eq!(dims[0].output, Some(OutputId(1)));
    assert_eq!(dims[0].namespace, NAMESPACE);
    assert!(fx.state.keyboard_claimed());
    assert!(fx.state.owns(fx.card()));
}

#[test]
fn keys_before_the_enter_or_inside_the_guard_are_dropped() {
    let mut fx = Fx::new();
    fx.show_at(sessions()[0], PromptKind::Password, login_prompt(), 0);
    fx.commit(10);
    // Before the enter.
    fx.typed(5, "a", 50);
    assert_eq!(
        fx.fields(),
        Some((SecretFieldState::Empty, SecretFieldState::Empty))
    );
    fx.enter(10, 100);
    // Inside the guard window.
    fx.typed(11, "b", 200);
    assert_eq!(
        fx.fields(),
        Some((SecretFieldState::Empty, SecretFieldState::Empty))
    );
    // A key that began before the enter, after the guard.
    fx.typed(9, "c", 600);
    assert_eq!(
        fx.fields(),
        Some((SecretFieldState::Empty, SecretFieldState::Empty))
    );
    fx.typed(12, "d", 600);
    assert_eq!(
        fx.fields(),
        Some((
            SecretFieldState::HasContent { dots: 1 },
            SecretFieldState::Empty
        ))
    );
}

#[test]
fn the_password_is_moved_not_copied() {
    let mut fx = Fx::new();
    let session = fx.ready();
    fx.typed(11, "hunter2", 600);
    fx.key(20, RETURN, 610);
    assert_eq!(
        fx.answers(),
        vec![(
            session,
            Got::Password {
                bytes: b"hunter2".to_vec(),
                choice: None
            }
        )]
    );
    assert_eq!(
        fx.secrets_empty(),
        Some((true, true)),
        "the card keeps nothing"
    );
    assert_eq!(
        fx.fields(),
        Some((SecretFieldState::Empty, SecretFieldState::Empty))
    );
    assert_eq!(
        fx.state.active.as_ref().map(|card| card.phase),
        Some(Phase::Checking)
    );
    assert!(fx.texts().contains(&copy::KEYRING_CHECKING.to_owned()));
    // Checking: a second Enter sends nothing more.
    fx.typed(21, "x", 620);
    fx.key(22, RETURN, 630);
    assert_eq!(fx.answers().len(), 1);
}

#[test]
fn continue_is_off_until_something_is_typed() {
    let mut fx = Fx::new();
    fx.ready();
    assert!(!fx.ready_to_continue());
    // Enter on an empty field and on the continue control send nothing.
    fx.key(11, RETURN, 600);
    fx.key(12, TAB, 610);
    assert_eq!(fx.focus(), Some(Focus::Continue));
    fx.key(13, RETURN, 620);
    fx.click(view::continue_key(), 630);
    assert!(fx.answers().is_empty());
    fx.key_with(14, TAB, true, 640);
    fx.typed(15, "p", 650);
    assert!(fx.ready_to_continue());
}

#[test]
fn new_password_needs_both_fields_equal() {
    let mut fx = Fx::new();
    let session = fx.ready_with(PromptKind::Password, new_password());
    assert!(fx.ready_to_continue(), "both empty is equal");
    fx.typed(11, "abc", 600);
    assert!(!fx.ready_to_continue());
    // Enter in the first field moves to the second.
    fx.key(14, RETURN, 610);
    assert_eq!(fx.focus(), Some(Focus::Field2));
    assert!(fx.answers().is_empty());
    fx.typed(15, "abd", 620);
    assert!(!fx.ready_to_continue());
    fx.key(18, RETURN, 630);
    assert!(fx.answers().is_empty(), "different: nothing is sent");
    fx.key(19, 0xff08, 640); // Backspace
    fx.typed(20, "c", 650);
    assert!(fx.ready_to_continue());
    fx.key(21, RETURN, 660);
    assert_eq!(
        fx.answers(),
        vec![(
            session,
            Got::Password {
                bytes: b"abc".to_vec(),
                choice: None
            }
        )]
    );
    assert_eq!(fx.secrets_empty(), Some((true, true)), "both wiped");
}

#[test]
fn mismatch_shows_the_red_line_and_both_empty_shows_the_warning_line() {
    let mut fx = Fx::new();
    fx.ready_with(PromptKind::Password, new_password());
    let line = |fx: &Fx| {
        fx.state
            .active
            .as_ref()
            .and_then(|card| card.model().line().map(|(t, r)| (t.to_owned(), r)))
    };
    assert_eq!(
        line(&fx),
        Some((copy::KEYRING_UNENCRYPTED.to_owned(), Role::Warning))
    );
    fx.typed(11, "a", 600);
    assert_eq!(line(&fx), None, "nothing in the second field yet");
    fx.key(12, TAB, 610);
    fx.typed(13, "b", 620);
    assert_eq!(
        line(&fx),
        Some((copy::KEYRING_MISMATCH.to_owned(), Role::Danger))
    );
}

#[test]
fn a_daemon_warning_on_a_password_prompt_shows_the_shells_phrase() {
    let mut fx = Fx::new();
    let text = PromptText {
        warning: "The password was incorrect".to_owned(),
        ..login_prompt()
    };
    fx.ready_with(PromptKind::Password, text);
    let texts = fx.texts();
    assert!(texts.contains(&copy::KEYRING_WRONG.to_owned()));
    assert!(!texts.contains(&"The password was incorrect".to_owned()));
}

#[test]
fn the_choice_is_offered_only_with_a_label_and_toggles_with_space() {
    let mut fx = Fx::new();
    fx.ready();
    assert!(!fx.texts().contains(&copy::KEYRING_CHOICE.to_owned()));
    fx.key(11, TAB, 600);
    assert_eq!(fx.focus(), Some(Focus::Continue), "no choice to stop on");

    let mut fx = Fx::new();
    let text = PromptText {
        choice_offered: true,
        ..login_prompt()
    };
    fx.ready_with(PromptKind::Password, text);
    assert!(fx.texts().contains(&copy::KEYRING_CHOICE.to_owned()));
    let chosen = |fx: &Fx| fx.state.active.as_ref().map(|card| card.chosen);
    assert_eq!(chosen(&fx), Some(false));
    fx.key(11, TAB, 600);
    assert_eq!(fx.focus(), Some(Focus::Choice));
    fx.key(12, SPACE, 610);
    assert_eq!(chosen(&fx), Some(true));
    fx.key(13, SPACE, 620);
    assert_eq!(chosen(&fx), Some(false));
    fx.click(view::choice_row_key(), 630);
    assert_eq!(chosen(&fx), Some(true), "a click toggles it too");
    // Shift+Tab goes back to the field.
    fx.key_with(14, LEFT_TAB, true, 640);
    assert_eq!(fx.focus(), Some(Focus::Field1));
}

#[test]
fn the_reply_carries_the_choice() {
    let mut fx = Fx::new();
    let text = PromptText {
        choice_offered: true,
        choice_chosen: true,
        ..login_prompt()
    };
    let session = fx.ready_with(PromptKind::Password, text);
    fx.typed(11, "pw", 600);
    fx.key(13, TAB, 610);
    fx.key(14, SPACE, 620);
    fx.key(15, TAB, 630);
    fx.key(16, RETURN, 640);
    assert_eq!(
        fx.answers(),
        vec![(
            session,
            Got::Password {
                bytes: b"pw".to_vec(),
                choice: Some(false)
            }
        )]
    );

    let mut fx = Fx::new();
    let text = PromptText {
        choice_offered: true,
        ..PromptText::default()
    };
    let session = fx.ready_with(PromptKind::Confirm, text);
    fx.key(11, TAB, 600);
    fx.key(12, TAB, 610);
    assert_eq!(fx.focus(), Some(Focus::Choice));
    fx.key(13, SPACE, 620);
    fx.click(view::continue_key(), 630);
    assert_eq!(
        fx.answers(),
        vec![(session, Got::Confirm { choice: Some(true) })]
    );
}

#[test]
fn clicks_before_the_enter_or_inside_the_guard_neither_answer_nor_toggle() {
    let mut fx = Fx::new();
    let text = PromptText {
        choice_offered: true,
        ..PromptText::default()
    };
    let session = sessions()[0];
    fx.show_at(session, PromptKind::Confirm, text, 0);
    fx.commit(10);
    let chosen = |fx: &Fx| fx.state.active.as_ref().map(|card| card.chosen);
    // Before the enter: a click that maps under the pointer.
    fx.click(view::continue_key(), 50);
    fx.click(view::choice_row_key(), 60);
    assert!(fx.answers().is_empty());
    assert_eq!(chosen(&fx), Some(false));
    fx.enter(10, 100);
    // Inside the guard window.
    fx.click(view::choice_row_key(), 200);
    fx.click(view::continue_key(), 300);
    assert!(fx.answers().is_empty(), "a stray click must not answer");
    assert_eq!(chosen(&fx), Some(false), "nor toggle");
    // With the keyboard gone, inside the grace.
    let open = 100 + FOCUS_GUARD.as_millis() as u64;
    fx.leave(open + 10);
    fx.click(view::continue_key(), open + 20);
    assert!(fx.answers().is_empty());
    fx.enter(20, open + 30);
    let open = open + 30 + FOCUS_GUARD.as_millis() as u64;
    // After the guard: a click acts.
    fx.click(view::choice_row_key(), open);
    fx.click(view::continue_key(), open + 10);
    assert_eq!(
        fx.answers(),
        vec![(session, Got::Confirm { choice: Some(true) })]
    );
}

#[test]
fn a_click_pressed_inside_the_guard_does_not_answer_when_released_after_it() {
    let mut fx = Fx::new();
    let session = sessions()[0];
    fx.show_at(session, PromptKind::Confirm, PromptText::default(), 0);
    fx.commit(10);
    fx.enter(10, 100);
    let open = 100 + FOCUS_GUARD.as_millis() as u64;
    // Pressed before the guard ends, released after it.
    fx.click_held(view::continue_key(), open - 20, open + 20);
    assert!(
        fx.answers().is_empty(),
        "the press decides, not the release"
    );
    // A whole click after the guard acts.
    fx.click(view::continue_key(), open + 40);
    assert_eq!(fx.answers(), vec![(session, Got::Confirm { choice: None })]);
}

#[test]
fn escape_while_asking_cancels() {
    let mut fx = Fx::new();
    let session = fx.ready();
    fx.typed(11, "half", 600);
    let card = fx.card();
    let outcome = fx.key(20, ESCAPE, 610);
    assert!(outcome.settle);
    assert_eq!(fx.answers(), vec![(session, Got::Cancel)]);
    assert!(!fx.is_up());
    fx.settle(620);
    assert!(fx.host.destroyed.contains(&card));
    assert!(!fx.state.keyboard_claimed());
}

#[test]
fn escape_while_checking_dismisses() {
    let mut fx = Fx::new();
    let session = fx.ready();
    fx.typed(11, "pw", 600);
    fx.key(13, RETURN, 610);
    // The buttons are off while checking: the cancel control does nothing.
    fx.click(view::cancel_key(), 620);
    assert_eq!(fx.answers().len(), 1);
    assert!(fx.is_up());
    let outcome = fx.key(14, ESCAPE, 700);
    assert!(outcome.settle);
    assert_eq!(fx.answers().last(), Some(&(session, Got::Dismiss)));
    assert!(!fx.is_up());
}

#[test]
fn a_retry_updates_the_card_in_place_and_wipes_the_fields() {
    let mut fx = Fx::new();
    let session = fx.ready();
    let card = fx.card();
    let created = fx.host.created.len();
    fx.typed(11, "wrong", 600);
    fx.key(16, RETURN, 610);
    let retry = PromptText {
        warning: "The password was incorrect".to_owned(),
        ..login_prompt()
    };
    fx.show_at(session, PromptKind::Password, retry, 2_000);
    assert_eq!(fx.card(), card, "the same card");
    assert_eq!(fx.host.created.len(), created, "no new surface");
    assert_eq!(fx.secrets_empty(), Some((true, true)));
    assert_eq!(
        fx.state.active.as_ref().map(|c| c.phase),
        Some(Phase::Asking)
    );
    assert!(fx.texts().contains(&copy::KEYRING_WRONG.to_owned()));
    // The guard window applies again.
    fx.typed(20, "x", 2_100);
    assert_eq!(
        fx.fields(),
        Some((SecretFieldState::Empty, SecretFieldState::Empty))
    );
    fx.typed(21, "right", 2_000 + FOCUS_GUARD.as_millis() as u64);
    fx.key(30, RETURN, 2_500);
    assert_eq!(
        fx.answers().last(),
        Some(&(
            session,
            Got::Password {
                bytes: b"right".to_vec(),
                choice: None
            }
        ))
    );
}

#[test]
fn confirm_has_no_field() {
    let mut fx = Fx::new();
    let session = fx.ready_with(PromptKind::Confirm, PromptText::default());
    let card = fx.state.active.as_ref().map(|c| c.model().parts());
    assert_eq!(card, Some(vec![Focus::Continue, Focus::Cancel]));
    assert_eq!(fx.focus(), Some(Focus::Continue));
    // Typed text goes nowhere.
    fx.typed(11, "abc", 600);
    assert_eq!(fx.secrets_empty(), Some((true, true)));
    assert!(fx.ready_to_continue());
    fx.key(14, RETURN, 610);
    assert_eq!(fx.answers(), vec![(session, Got::Confirm { choice: None })]);
}

#[test]
fn nothing_is_shown_while_locked() {
    let mut fx = Fx::new();
    let ctx = fx.ctx(0);
    fx.state.set_locked(true, &ctx, &mut fx.host);
    fx.show_at(sessions()[0], PromptKind::Password, login_prompt(), 10);
    assert!(fx.host.created.is_empty());
    assert!(!fx.is_up());
    assert!(fx.answers().is_empty(), "kept pending, not refused");
    let ctx = fx.ctx(20);
    fx.state.set_locked(false, &ctx, &mut fx.host);
    assert!(fx.is_up(), "shown once unlocked");
}

#[test]
fn a_card_up_at_lock_is_taken_down_wiped_and_shown_again_after() {
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "half", 600);
    let first = fx.card();
    let ctx = fx.ctx(700);
    fx.state.set_locked(true, &ctx, &mut fx.host);
    assert!(!fx.is_up());
    assert!(fx.host.destroyed.contains(&first));
    assert!(fx.answers().is_empty(), "no reply: the prompt waits");
    let ctx = fx.ctx(5_000);
    fx.state.set_locked(false, &ctx, &mut fx.host);
    assert!(fx.is_up());
    assert_ne!(fx.card(), first, "a new card");
    assert_eq!(fx.secrets_empty(), Some((true, true)));
    assert!(fx.texts().contains(&"Open the Login keyring".to_owned()));
}

#[test]
fn waits_while_polkit_holds_the_keyboard() {
    let mut fx = Fx::new();
    fx.host.elsewhere = true;
    fx.show_at(sessions()[0], PromptKind::Password, login_prompt(), 0);
    assert!(fx.host.created.is_empty());
    assert!(!fx.is_up());
    let wake = fx.state.next_wake(fx.at(0));
    assert!(wake.is_some(), "it looks again later");
    fx.host.elsewhere = false;
    fx.settle(100);
    assert!(fx.is_up());
}

#[test]
fn an_unproven_keyboard_answers_cancel() {
    let mut fx = Fx::new();
    let session = sessions()[0];
    fx.show_at(session, PromptKind::Password, login_prompt(), 0);
    fx.commit(10);
    let proof = 10 + KEYBOARD_PROOF.as_millis() as u64;
    fx.tick(proof - 1);
    assert!(fx.is_up());
    fx.tick(proof);
    assert!(!fx.is_up());
    assert_eq!(fx.answers(), vec![(session, Got::Cancel)]);
    assert!(fx.state.needs_settle(fx.at(proof)));

    // A card the compositor never configures is given up too.
    let mut fx = Fx::new();
    fx.show_at(session, PromptKind::Password, login_prompt(), 0);
    let map = crate::polkit::state::MAP_TIMEOUT.as_millis() as u64;
    fx.tick(map);
    assert!(!fx.is_up());
    assert_eq!(fx.answers(), vec![(session, Got::Cancel)]);
}

#[test]
fn losing_the_keyboard_wipes_and_returns_inside_the_grace() {
    let mut fx = Fx::new();
    let session = fx.ready_with(PromptKind::Password, new_password());
    fx.typed(11, "abc", 600);
    fx.key(14, TAB, 610);
    fx.typed(15, "ab", 620);
    fx.leave(1_000);
    assert_eq!(fx.secrets_empty(), Some((true, true)), "wiped at once");
    fx.enter(40, 1_500);
    fx.tick(1_000 + FOCUS_GRACE.as_millis() as u64 + 10);
    assert!(fx.is_up(), "back inside the grace");
    fx.leave(4_000);
    fx.tick(4_000 + FOCUS_GRACE.as_millis() as u64);
    assert!(!fx.is_up());
    assert_eq!(fx.answers(), vec![(session, Got::Cancel)]);
}

#[test]
fn hide_wipes_and_destroys() {
    let mut fx = Fx::new();
    let session = fx.ready();
    fx.typed(11, "pw", 600);
    fx.key(13, RETURN, 610);
    let created: Vec<SurfaceId> = fx.host.created.iter().map(|(s, _)| *s).collect();
    fx.event(Event::Hide { session }, 700);
    assert!(!fx.is_up());
    for surface in &created {
        assert!(fx.host.destroyed.contains(surface));
    }
    assert_eq!(fx.answers().len(), 1, "a Hide is not answered");
    assert!(!fx.state.keyboard_claimed());
    // A Hide for a prompt that only waited drops it.
    fx.host.elsewhere = true;
    let other = sessions()[1];
    fx.show_at(other, PromptKind::Password, login_prompt(), 800);
    fx.event(Event::Hide { session: other }, 900);
    fx.host.elsewhere = false;
    fx.settle(1_000);
    assert!(!fx.is_up());
}

#[test]
fn the_dumpable_window_is_open_only_while_a_card_is_up() {
    let mut fx = Fx::new();
    fx.state
        .set_dumpable(crate::polkit::dumpable::DumpableWindow::inert());
    assert!(!fx.state.dumpable.is_open());
    let session = fx.ready();
    assert!(fx.state.dumpable.is_open());
    fx.event(Event::Hide { session }, 700);
    assert!(!fx.state.dumpable.is_open());
    fx.ready();
    let ctx = fx.ctx(800);
    fx.state.set_locked(true, &ctx, &mut fx.host);
    assert!(!fx.state.dumpable.is_open(), "closed at the lock");
    let ctx = fx.ctx(900);
    fx.state.set_locked(false, &ctx, &mut fx.host);
    assert!(fx.state.dumpable.is_open());
    let mut host = std::mem::take(&mut fx.host);
    fx.state.shut_down(fx.at(1_000), &mut host);
    assert!(!fx.state.dumpable.is_open());
}

#[test]
fn daemon_labels_win_and_defaults_fill_in() {
    let mut fx = Fx::new();
    let text = PromptText {
        continue_label: "Open".to_owned(),
        cancel_label: "Deny".to_owned(),
        ..login_prompt()
    };
    fx.ready_with(PromptKind::Password, text);
    let texts = fx.texts();
    assert!(texts.contains(&"Open".to_owned()));
    assert!(texts.contains(&"Deny".to_owned()));
    assert!(!texts.contains(&copy::KEYRING_UNLOCK.to_owned()));
    assert!(!texts.contains(&copy::KEYRING_CANCEL.to_owned()));

    let cases = [
        (PromptKind::Password, login_prompt(), copy::KEYRING_UNLOCK),
        (PromptKind::Password, new_password(), copy::KEYRING_CREATE),
        (
            PromptKind::Confirm,
            PromptText::default(),
            copy::KEYRING_CONTINUE,
        ),
    ];
    for (kind, text, label) in cases {
        let mut fx = Fx::new();
        fx.ready_with(kind, text);
        let texts = fx.texts();
        assert!(texts.contains(&label.to_owned()), "{label}");
        assert!(texts.contains(&copy::KEYRING_CANCEL.to_owned()));
    }
    // A password prompt without a title gets the shell's.
    let mut fx = Fx::new();
    fx.ready_with(
        PromptKind::Password,
        PromptText {
            title: String::new(),
            ..login_prompt()
        },
    );
    assert!(fx.texts().contains(&copy::KEYRING_TITLE_UNLOCK.to_owned()));
    let mut fx = Fx::new();
    fx.ready_with(
        PromptKind::Password,
        PromptText {
            title: String::new(),
            ..new_password()
        },
    );
    assert!(fx.texts().contains(&copy::KEYRING_TITLE_NEW.to_owned()));
}

#[test]
fn shutting_down_dismisses_the_card_and_destroys_every_surface() {
    let mut fx = Fx::new();
    let session = fx.ready();
    fx.typed(11, "pw", 600);
    let created: Vec<SurfaceId> = fx.host.created.iter().map(|(s, _)| *s).collect();
    let mut host = std::mem::take(&mut fx.host);
    fx.state.shut_down(fx.at(700), &mut host);
    fx.host = host;
    assert_eq!(fx.answers(), vec![(session, Got::Dismiss)]);
    for surface in &created {
        assert!(fx.host.destroyed.contains(surface));
    }
    assert!(!fx.state.keyboard_claimed());
}

// ---- the fields (SC5) ---------------------------------------------------------------------

/// The canary typed by the test that looks for a leak of the password.
const CANARY: &str = "hunter2-leak-canary";

fn part(key: celestina_ui::Key, name: &str) -> celestina_ui::Key {
    crate::polkit::view::field_probe::part(key, name)
}

/// The card's node `key` as laid out last.
fn rect_of(fx: &Fx, key: celestina_ui::Key) -> Option<celestina_paint::Rect> {
    let card = fx.state.active.as_ref()?;
    let tree = &card.surfaces[0].tree;
    tree.node_by_key(key).map(|id| tree.rect(id))
}

/// The card built again at `ms` and once more when its controls have landed;
/// how much of the box of the field keyed `key` its line covers then.
fn settled_line_share(fx: &mut Fx, key: celestina_ui::Key, ms: u64) -> f32 {
    for at in [ms, ms + 1_000] {
        if let Some(card) = fx.state.active.as_mut() {
            card.mark_stale();
        }
        fx.lay_out_card(at);
    }
    let active = fx.state.active.as_ref().expect("a card");
    let tree = &active.surfaces[0].tree;
    let edge = tree.node_by_key(part(key, "edge")).expect("the edge");
    tree.effective_opacity(edge, Instant::now() + Duration::from_secs(60))
}

fn card_view(fx: &Fx) -> celestina_ui::View {
    let Some(card) = fx.state.active.as_ref() else {
        panic!("no card is up");
    };
    view::card_surface(&Theme::dark(), SIZE, &card.model())
}

/// A key pressed with Ctrl, its text as the keyboard sends it.
fn ctrl_key(serial: u32, c: char) -> InputEvent {
    InputEvent::Key {
        keysym: u32::from(c),
        code: 0,
        utf8: Some(char::from(c as u8 & 0x1f).to_string()),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
        pressed: true,
        serial,
    }
}

#[test]
fn the_password_field_is_a_34_px_box_with_dots_and_a_focus_line() {
    use crate::polkit::view::field_probe;
    use celestina_tokens::generated::control;
    let mut fx = Fx::new();
    fx.ready_with(PromptKind::Password, new_password());
    fx.typed(11, "abc", 600);
    let (one, two) = (view::field1_key(), view::field2_key());
    assert!((settled_line_share(&mut fx, one, 700) - 1.0).abs() < 1e-3);
    assert!(settled_line_share(&mut fx, two, 700) < 1e-3);
    for key in [one, two] {
        let plate = rect_of(&fx, part(key, "plate")).expect("the box");
        assert_eq!(plate.h, control::FIELD_HEIGHT);
        let line = rect_of(&fx, part(key, "edge")).expect("the line");
        assert_eq!(line.h, plate.h);
    }
    assert_eq!(field_probe::dots(&card_view(&fx), one), 3);
    assert_eq!(field_probe::dots(&card_view(&fx), two), 0);
    // A field's line is its focus mark: the card paints no ring on it.
    let theme = Theme::dark();
    assert_eq!(super::ring_of(Focus::Field1, &theme, false), None);
    assert_eq!(super::ring_of(Focus::Field2, &theme, false), None);
    assert_eq!(
        super::ring_of(Focus::Continue, &theme, false),
        Some((view::continue_key(), theme.radius_button))
    );
    assert_eq!(
        super::ring_of(Focus::Choice, &theme, false),
        Some((view::choice_key(), theme.radius_xs))
    );
    // Tab: the line moves to the second field.
    fx.key(14, TAB, 800);
    assert!(settled_line_share(&mut fx, one, 900) < 1e-3);
    assert!((settled_line_share(&mut fx, two, 900) - 1.0).abs() < 1e-3);
    // The keyboard away: no line.
    fx.leave(1_000);
    assert!(settled_line_share(&mut fx, two, 1_100) < 1e-3);
}

#[test]
fn an_error_keeps_the_line_in_danger_and_shows_its_message_below() {
    use crate::polkit::view::field_probe;
    let mut fx = Fx::new();
    fx.ready_with(PromptKind::Password, new_password());
    fx.typed(11, "abc", 600);
    fx.key(14, TAB, 610);
    fx.typed(15, "abd", 620);
    let view = card_view(&fx);
    let two = view::field2_key();
    assert_eq!(
        field_probe::error(&view, two).as_deref(),
        Some(copy::KEYRING_MISMATCH)
    );
    assert_eq!(field_probe::line_role(&view, two), Some(Role::Danger));
    assert_eq!(
        fx.texts()
            .iter()
            .filter(|t| *t == copy::KEYRING_MISMATCH)
            .count(),
        1
    );
    // Focused and in error at once: one line, in full.
    assert!((settled_line_share(&mut fx, two, 700) - 1.0).abs() < 1e-3);
    let plate = rect_of(&fx, part(two, "plate")).expect("the box");
    let error = rect_of(&fx, part(two, "error")).expect("the error");
    assert!(error.y >= plate.y + plate.h);
    // A wrong password: the daemon asks again with a warning, which is the
    // first field's error.
    let mut fx = Fx::new();
    let session = fx.ready();
    let warned = PromptText {
        warning: "wrong".to_owned(),
        ..login_prompt()
    };
    fx.show_at(session, PromptKind::Password, warned, 700);
    let view = card_view(&fx);
    let one = view::field1_key();
    assert_eq!(
        field_probe::error(&view, one).as_deref(),
        Some(copy::KEYRING_WRONG)
    );
    assert_eq!(field_probe::line_role(&view, one), Some(Role::Danger));
    assert!(!fx.texts().contains(&"wrong".to_owned()));
}

#[test]
fn focus_loss_wipes_the_secret_and_the_dots_vanish() {
    use crate::polkit::view::field_probe;
    let mut fx = Fx::new();
    fx.ready_with(PromptKind::Password, new_password());
    fx.typed(11, "abc", 600);
    fx.key(14, TAB, 610);
    fx.typed(15, "ab", 620);
    let view = card_view(&fx);
    assert_eq!(field_probe::dots(&view, view::field1_key()), 3);
    assert_eq!(field_probe::dots(&view, view::field2_key()), 2);
    fx.leave(1_000);
    assert_eq!(
        fx.fields(),
        Some((SecretFieldState::Empty, SecretFieldState::Empty))
    );
    let view = card_view(&fx);
    assert_eq!(field_probe::dots(&view, view::field1_key()), 0);
    assert_eq!(field_probe::dots(&view, view::field2_key()), 0);
}

#[test]
fn ctrl_v_asks_for_the_clipboard_and_the_paste_reaches_the_focused_field() {
    let mut fx = Fx::new();
    fx.ready();
    let card = fx.card();
    let outcome = fx.state.input(card, ctrl_key(11, 'v'), fx.at(700));
    assert!(outcome.paste, "the field asked");
    let outcome = fx
        .state
        .input(card, InputEvent::Paste("p4ss".to_owned()), fx.at(710));
    assert!(outcome.redraw);
    assert_eq!(
        fx.fields(),
        Some((
            SecretFieldState::HasContent { dots: 4 },
            SecretFieldState::Empty
        ))
    );
}

#[test]
fn ctrl_c_ctrl_x_ctrl_a_and_input_method_text_do_nothing_and_wipe_the_text() {
    let mut fx = Fx::new();
    let session = fx.ready();
    fx.typed(11, "abc", 600);
    let card = fx.card();
    for (i, ev) in [
        InputEvent::CommitText("committed".to_owned()),
        InputEvent::Preedit {
            text: "pre".to_owned(),
            cursor: 0,
        },
        ctrl_key(21, 'c'),
        ctrl_key(22, 'x'),
        ctrl_key(23, 'a'),
    ]
    .into_iter()
    .enumerate()
    {
        let outcome = fx.state.input(card, ev, fx.at(700 + i as u64));
        assert!(!outcome.settle, "nothing ends");
    }
    assert_eq!(
        fx.fields(),
        Some((
            SecretFieldState::HasContent { dots: 3 },
            SecretFieldState::Empty
        ))
    );
    assert!(fx.answers().is_empty());
    fx.key(40, RETURN, 800);
    assert_eq!(
        fx.answers(),
        vec![(
            session,
            Got::Password {
                bytes: b"abc".to_vec(),
                choice: None
            }
        )]
    );
}

#[test]
fn enter_on_an_empty_secret_submits_nothing() {
    let mut fx = Fx::new();
    fx.ready();
    fx.key(11, RETURN, 600);
    fx.key(12, 0xff8d, 610);
    assert!(fx.answers().is_empty());
    assert!(fx.is_up());
    assert_eq!(
        fx.state.active.as_ref().map(|c| c.phase),
        Some(Phase::Asking)
    );
}

#[test]
fn the_fields_are_disabled_while_the_daemon_checks() {
    use crate::polkit::view::field_probe;
    use celestina_tokens::generated::opacity;
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "pw", 600);
    fx.key(13, RETURN, 610);
    assert_eq!(
        fx.state.active.as_ref().map(|c| c.phase),
        Some(Phase::Checking)
    );
    let view = card_view(&fx);
    let node = field_probe::find(&view, view::field1_key()).expect("field");
    assert!(!node.interactive && !node.focusable);
    let plate = field_probe::find(&view, part(view::field1_key(), "plate")).expect("box");
    assert_eq!(plate.opacity, opacity::DISABLED_CONTENT);
    assert!(settled_line_share(&mut fx, view::field1_key(), 700) < 1e-3);
    // Asking, the field is the node a click finds.
    let mut fx = Fx::new();
    fx.ready();
    fx.key(11, TAB, 600);
    assert_eq!(fx.focus(), Some(Focus::Continue));
    fx.click(view::field1_key(), 700);
    assert_eq!(fx.focus(), Some(Focus::Field1));
}

#[test]
fn no_secret_is_printed_by_the_views_debug_output() {
    let logging = crate::providers::polkit::testing::capture_logs();
    let mut fx = Fx::new();
    fx.ready_with(PromptKind::Password, new_password());
    fx.typed(11, CANARY, 600);
    fx.key(100, TAB, 610);
    fx.typed(101, CANARY, 620);
    fx.lay_out_card(700);
    let card = fx.state.active.as_ref().expect("a card");
    let model = card.model();
    let printed = [
        format!("{:?}", fx.state),
        format!("{model:?}"),
        format!("{:?}", card_view(&fx)),
        fx.texts().join("\n"),
    ];
    for text in printed {
        assert!(!text.contains(CANARY), "{text}");
        assert!(!text.contains("hunter2"), "no part of it either");
    }
    if logging {
        assert!(!crate::providers::polkit::testing::logged_line(&[CANARY]));
    }
}

#[test]
fn the_field_boxes_keep_their_height_inside_the_card_at_text_scale_1_and_1_3() {
    use celestina_tokens::generated::control;
    for scale in [1.0, 1.3] {
        let mut fx = Fx::new();
        fx.ready_with(PromptKind::Password, new_password());
        fx.typed(11, "abc", 600);
        fx.key(14, TAB, 610);
        fx.typed(15, "abd", 620);
        let theme = Theme::dark().scaled(scale);
        let card = fx.card();
        assert!(fx
            .state
            .lay_out(card, SIZE, &theme, fx.at(700), |s, style, max| {
                let line = style.size * 1.3;
                let width = 0.6 * style.size * s.chars().count() as f32;
                match max {
                    Some(max) if width > max => (max, line * (width / max).ceil()),
                    _ => (width, line),
                }
            }));
        let card = rect_of(&fx, view::card_key()).expect("the card");
        for key in [view::field1_key(), view::field2_key()] {
            let plate = rect_of(&fx, part(key, "plate")).expect("the box");
            let text = rect_of(&fx, part(key, "text")).expect("the dots");
            assert_eq!(plate.h, control::FIELD_HEIGHT, "at {scale}");
            assert!(plate.y >= card.y && plate.y + plate.h <= card.y + card.h);
            assert!(text.y >= plate.y && text.y + text.h <= plate.y + plate.h);
        }
        let error = rect_of(&fx, part(view::field2_key(), "error")).expect("the error");
        assert!(error.y + error.h <= card.y + card.h, "inside at {scale}");
    }
}

#[test]
fn a_field_has_a_ring_only_when_its_line_cannot_mark_the_focus() {
    use super::ring_of;
    let theme = Theme::dark();
    assert_eq!(ring_of(Focus::Field1, &theme, false), None);
    let (key, radius) = ring_of(Focus::Field2, &theme, true).expect("a ring");
    assert_eq!(key, view::focus_key(Focus::Field2));
    assert_eq!(radius, celestina_tokens::generated::control::FIELD_RADIUS);
    assert!(ring_of(Focus::Continue, &theme, false).is_some());
}
