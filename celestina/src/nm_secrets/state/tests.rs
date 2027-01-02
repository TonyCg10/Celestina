//! The secret card's state against fakes of its two boundaries: the agent's
//! worker (a port that records how each request ended) and the app's host
//! (which records surfaces and notices).

use std::cell::RefCell;
use std::rc::Rc;

use celestina_paint::TextStyle;
use celestina_shell::nm_secrets::{Fact, FactLabel, FactValue, FieldLabel, BACKOFF_ENDINGS};
use celestina_shell::polkit::{FOCUS_GRACE, KEYBOARD_PROOF};
use celestina_ui::SecretFieldState;
use celestina_wayland::{LayerSpec, Modifiers, RuntimeError};

use super::*;
use crate::polkit::{Notice, PromptHost};

const RETURN: u32 = 0xff0d;
const ESCAPE: u32 = 0xff1b;
const TAB: u32 = 0xff09;
const BACKSPACE: u32 = 0xff08;

// ---- the port and the host --------------------------------------------------------------------

/// How a request ended, as the port saw it. A reply's secrets can only be read
/// by the worker's module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Sent,
    Failed(Ending),
    Refused,
}

type Log = Rc<RefCell<Vec<(RequestId, End)>>>;

struct FakePort(Log);

impl NmSecretPort for FakePort {
    fn answer(&self, id: RequestId, answer: Result<SecretReply, Ending>) {
        let end = answer.map_or_else(End::Failed, |_| End::Sent);
        self.0.borrow_mut().push((id, end));
    }

    fn refuse(&self, id: RequestId) {
        self.0.borrow_mut().push((id, End::Refused));
    }

    fn retire(self: Box<Self>) -> Reaper {
        Reaper::default()
    }
}

#[derive(Default)]
struct FakeHost {
    next: u32,
    created: Vec<(SurfaceId, LayerSpec)>,
    destroyed: Vec<SurfaceId>,
    keyboard_closed: usize,
    notices: Vec<NmSecretNotice>,
    /// Another prompt holds the keyboard.
    elsewhere: bool,
    /// The runtime refuses every surface.
    no_surfaces: bool,
}

impl PromptHost for FakeHost {
    fn create_surface(&mut self, spec: LayerSpec) -> Result<SurfaceId, RuntimeError> {
        if self.no_surfaces {
            return Err(RuntimeError::UnknownOutput(OutputId(0)));
        }
        self.next += 1;
        let id = SurfaceId(400 + self.next);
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

impl NmSecretHost for FakeHost {
    fn nm_secret_notice(&mut self, notice: NmSecretNotice) {
        self.notices.push(notice);
    }
}

// ---- the fixture ------------------------------------------------------------------------------

const SIZE: (f32, f32) = (1280.0, 800.0);
const NAME: &str = "Office";

fn id(n: u64) -> RequestId {
    RequestId::for_test(n)
}

fn millis(duration: Duration) -> u64 {
    duration.as_millis() as u64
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

fn spec(key: &str, digits_only: bool, max_chars: usize) -> FieldSpec {
    FieldSpec {
        key: key.to_owned(),
        label: FieldLabel::Password,
        digits_only,
        max_chars,
    }
}

fn wifi() -> Request {
    Request {
        path: "/connection/1".to_owned(),
        setting: "802-11-wireless-security".to_owned(),
        kind: Kind::WifiPersonal { sae: false },
        name: Some(NAME.to_owned()),
        facts: vec![Fact {
            label: FactLabel::Network,
            value: FactValue::Text(NAME.to_owned()),
            mono: false,
        }],
        fields: vec![spec("psk", false, 64)],
        quote: None,
        hints: Vec::new(),
        request_new: false,
        interactive: true,
        no_errors: false,
    }
}

/// A VPN that asks two secrets.
fn vpn() -> Request {
    Request {
        path: "/connection/2".to_owned(),
        setting: "vpn".to_owned(),
        kind: Kind::Vpn {
            service: "openvpn".to_owned(),
        },
        fields: vec![spec("password", false, 510), spec("cert-pass", false, 510)],
        ..wifi()
    }
}

fn sim() -> Request {
    Request {
        path: "/connection/3".to_owned(),
        setting: "gsm".to_owned(),
        kind: Kind::SimPin,
        fields: vec![spec("pin", true, 8)],
        ..wifi()
    }
}

fn request_new(request: Request) -> Request {
    Request {
        request_new: true,
        ..request
    }
}

fn locked_notice() -> NmSecretNotice {
    NmSecretNotice::Locked {
        name: Some(NAME.to_owned()),
    }
}

fn unshown_notice() -> NmSecretNotice {
    NmSecretNotice::Unshown {
        name: Some(NAME.to_owned()),
    }
}

struct Fx {
    state: NmSecretState,
    log: Log,
    host: FakeHost,
    t0: Instant,
    serial: u32,
}

impl Fx {
    fn new() -> Fx {
        let t0 = Instant::now();
        let log = Log::default();
        let port = Box::new(FakePort(Rc::clone(&log)));
        let mut state = NmSecretState::new(port, t0, Theme::dark(), false);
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

    fn event(&mut self, ev: NmAgentEvent, ms: u64) {
        let ctx = self.ctx(ms);
        self.state.on_event(ev, &ctx, &mut self.host);
    }

    fn ask(&mut self, n: u64, request: Request, ms: u64) {
        self.event(NmAgentEvent::Asked { id: id(n), request }, ms);
    }

    /// Shows `request` as `n` at `ms` and takes it past the proof and the
    /// guard, which ends 500 ms later.
    fn ready(&mut self, n: u64, request: Request, ms: u64) {
        self.ask(n, request, ms);
        self.commit(ms + 10);
        self.enter(ms + 100);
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

    fn up(&self) -> Option<RequestId> {
        self.state.active.as_ref().map(|card| card.id)
    }

    fn active(&self) -> &Card {
        match self.state.active.as_ref() {
            Some(card) => card,
            None => panic!("no card is up"),
        }
    }

    fn input(&mut self, ev: InputEvent, ms: u64) -> InputOutcome {
        let card = self.card();
        self.state.input(card, ev, self.at(ms))
    }

    fn enter(&mut self, ms: u64) {
        self.serial += 1;
        let ev = InputEvent::FocusEnter {
            serial: self.serial,
            at: self.at(ms),
        };
        self.input(ev, ms);
    }

    fn press(&mut self, keysym: u32, text: Option<&str>, shift: bool, ms: u64) -> InputOutcome {
        self.serial += 1;
        let ev = InputEvent::Key {
            keysym,
            code: 0,
            utf8: text.map(str::to_owned),
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            pressed: true,
            serial: self.serial,
        };
        self.input(ev, ms)
    }

    fn key(&mut self, keysym: u32, ms: u64) -> InputOutcome {
        self.press(keysym, None, false, ms)
    }

    fn type_text(&mut self, text: &str, ms: u64) {
        for c in text.chars() {
            self.press(u32::from(c), Some(c.to_string().as_str()), false, ms);
        }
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

    fn ends(&self) -> Vec<(RequestId, End)> {
        self.log.borrow().clone()
    }

    /// Whether every field's buffer and its dots are empty.
    fn fields_empty(&self) -> bool {
        self.active()
            .typed
            .iter()
            .all(|typed| typed.secret.is_empty() && typed.field.state() == SecretFieldState::Empty)
    }

    /// The bytes in field `index`.
    fn typed(&self, index: usize) -> usize {
        self.active().typed[index].secret.len()
    }

    /// Request 1 for `request`, answered at 600 ms: the card waits.
    fn submitted(&mut self, request: Request) {
        self.ready(1, request, 0);
        for _ in 0..self.active().typed.len() {
            self.type_text("12345678", 600);
            self.key(TAB, 600);
        }
        self.state.active.as_mut().expect("a card").focus = Focus::Field(0);
        self.key(RETURN, 600);
        assert_eq!(self.active().phase(), Phase::Waiting);
    }

    /// The pointer clicks the centre of the node keyed `key` at `ms`.
    fn click(&mut self, key: Key, ms: u64) {
        let card = self.card();
        let theme = Theme::dark();
        let now = self.at(ms);
        assert!(self.state.lay_out(card, SIZE, &theme, now, fake_measure));
        let tree = &self.active().surfaces[0].tree;
        let rect = tree.rect(tree.node_by_key(key).expect("the node"));
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let (button, serial) = (0x110, 900);
        self.input(InputEvent::PointerMotion { x, y }, ms);
        self.input(
            InputEvent::PointerPress {
                x,
                y,
                button,
                serial,
            },
            ms,
        );
        self.input(
            InputEvent::PointerRelease {
                x,
                y,
                button,
                serial,
            },
            ms,
        );
    }
}

// ---- the proof --------------------------------------------------------------------------------

#[test]
fn a_request_maps_one_exclusive_card_and_dims_the_other_output() {
    let mut fx = Fx::new();
    fx.ask(1, wifi(), 0);
    let kinds: Vec<_> = fx
        .host
        .created
        .iter()
        .map(|(_, spec)| (spec.output, spec.keyboard, spec.namespace))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (
                Some(OutputId(2)),
                KeyboardInteractivity::Exclusive,
                "celestina-nm-secret"
            ),
            (
                Some(OutputId(1)),
                KeyboardInteractivity::None,
                "celestina-nm-secret"
            ),
        ]
    );
    assert_eq!(fx.host.keyboard_closed, 1);
    assert!(fx.state.keyboard_claimed());
}

#[test]
fn the_card_waits_for_the_keyboard_proof() {
    let mut fx = Fx::new();
    fx.ask(1, wifi(), 0);
    fx.commit(10);
    assert_eq!(fx.active().phase(), Phase::Preparing);
    fx.enter(100);
    assert_eq!(fx.active().phase(), Phase::Asking);
    assert_eq!(fx.active().focus, Focus::Field(0));
    fx.tick(10 + millis(KEYBOARD_PROOF) + 1);
    assert_eq!(fx.up(), Some(id(1)));
}

#[test]
fn an_unproven_keyboard_answers_user_canceled() {
    let mut fx = Fx::new();
    fx.ask(1, wifi(), 0);
    fx.commit(10);
    fx.settle(10 + millis(KEYBOARD_PROOF));
    assert_eq!(fx.up(), None);
    assert_eq!(fx.ends(), vec![(id(1), End::Failed(Ending::Unshown))]);
    assert_eq!(fx.host.notices, vec![unshown_notice()]);
    assert_eq!(fx.host.destroyed.len(), 2);
    assert!(!fx.state.keyboard_claimed());
}

#[test]
fn a_card_that_gets_no_surface_or_never_maps_is_unshown() {
    let mut fx = Fx::new();
    fx.host.no_surfaces = true;
    fx.ask(1, wifi(), 0);
    assert_eq!(fx.up(), None);
    fx.host.no_surfaces = false;
    fx.ask(2, wifi(), 4_000);
    fx.settle(4_000 + millis(MAP_TIMEOUT));
    assert_eq!(
        fx.ends(),
        vec![
            (id(1), End::Failed(Ending::Unshown)),
            (id(2), End::Failed(Ending::Unshown)),
        ]
    );
    assert_eq!(fx.host.notices, vec![unshown_notice(), unshown_notice()]);
}

#[test]
fn no_errors_suppresses_the_notice_and_not_the_card() {
    let mut fx = Fx::new();
    let quiet = Request {
        no_errors: true,
        ..wifi()
    };
    fx.ask(1, quiet, 0);
    assert_eq!(fx.up(), Some(id(1)));
    fx.settle(millis(MAP_TIMEOUT));
    assert_eq!(fx.ends(), vec![(id(1), End::Failed(Ending::Unshown))]);
    assert!(fx.host.notices.is_empty());
}

#[test]
fn keys_before_the_proof_are_dropped() {
    let mut fx = Fx::new();
    fx.ask(1, wifi(), 0);
    fx.commit(10);
    fx.type_text("early", 50);
    fx.key(ESCAPE, 60);
    assert_eq!(fx.up(), Some(id(1)));
    fx.enter(100);
    // Inside the guard, and a press that began before the enter.
    fx.type_text("guard", 300);
    let old = InputEvent::Key {
        keysym: u32::from('x'),
        code: 0,
        utf8: Some("x".to_owned()),
        modifiers: Modifiers::default(),
        pressed: true,
        serial: 1,
    };
    fx.input(old, 600);
    assert!(fx.fields_empty());
    fx.type_text("x", 600);
    assert_eq!(fx.typed(0), 1);
}

#[test]
fn losing_the_keyboard_wipes_every_field_and_ends_after_the_grace() {
    let mut fx = Fx::new();
    fx.ready(1, vpn(), 0);
    fx.type_text("one", 600);
    fx.key(TAB, 600);
    fx.type_text("two", 600);
    fx.input(InputEvent::FocusLost, 1_000);
    assert!(fx.fields_empty());
    fx.enter(1_500);
    fx.tick(1_000 + millis(FOCUS_GRACE) + 10);
    assert_eq!(fx.up(), Some(id(1)), "it returned inside the grace");
    fx.input(InputEvent::FocusLost, 5_000);
    fx.settle(5_000 + millis(FOCUS_GRACE));
    assert_eq!(fx.ends(), vec![(id(1), End::Failed(Ending::Unshown))]);
    assert_eq!(fx.host.notices, vec![unshown_notice()]);
}

// ---- answering --------------------------------------------------------------------------------

#[test]
fn main_is_disabled_until_every_field_has_content() {
    let mut fx = Fx::new();
    fx.ready(1, vpn(), 0);
    assert!(!fx.active().model().ready());
    fx.type_text("one", 600);
    assert!(!fx.active().model().ready());
    fx.click(view::main_key(), 700);
    fx.key(RETURN, 700);
    assert!(fx.ends().is_empty(), "neither a click nor Enter submits");
    fx.key(TAB, 700);
    fx.type_text("two", 700);
    assert!(fx.active().model().ready());
    fx.click(view::main_key(), 800);
    assert_eq!(fx.ends(), vec![(id(1), End::Sent)]);
}

#[test]
fn a_pin_needs_four_digits() {
    let mut fx = Fx::new();
    fx.ready(1, sim(), 0);
    fx.type_text("123", 600);
    fx.key(RETURN, 600);
    assert!(fx.ends().is_empty());
    fx.type_text("4", 600);
    fx.key(RETURN, 600);
    assert_eq!(fx.ends(), vec![(id(1), End::Sent)]);
}

#[test]
fn enter_in_a_field_submits() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    fx.type_text("password", 600);
    fx.key(RETURN, 600);
    assert_eq!(fx.ends(), vec![(id(1), End::Sent)]);
    assert_eq!(fx.active().phase(), Phase::Waiting);
    fx.key(RETURN, 610);
    assert_eq!(fx.ends().len(), 1, "a second Enter sends nothing");
    assert_eq!(fx.up(), Some(id(1)), "and does not close the card");
}

#[test]
fn tab_goes_through_the_fields_cancel_and_main() {
    let mut fx = Fx::new();
    fx.ready(1, vpn(), 0);
    let mut seen = Vec::new();
    for _ in 0..4 {
        fx.key(TAB, 600);
        seen.push(fx.active().focus);
    }
    assert_eq!(
        seen,
        vec![Focus::Field(1), Focus::Cancel, Focus::Main, Focus::Field(0)]
    );
    fx.press(TAB, None, true, 600);
    assert_eq!(fx.active().focus, Focus::Main);
}

#[test]
fn escape_cancels_with_user_canceled() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    fx.type_text("half", 600);
    let outcome = fx.key(ESCAPE, 600);
    assert!(outcome.settle);
    assert_eq!(fx.ends(), vec![(id(1), End::Failed(Ending::Canceled))]);
    fx.settle(610);
    assert_eq!(fx.up(), None);
    assert!(fx.host.notices.is_empty());
}

#[test]
fn a_click_cancels_on_the_button_and_does_nothing_elsewhere() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    fx.click(view::card_key(), 600);
    fx.click(view::cancel_key(), 400);
    assert_eq!(fx.up(), Some(id(1)), "the guard holds clicks too");
    fx.click(view::cancel_key(), 700);
    assert_eq!(fx.ends(), vec![(id(1), End::Failed(Ending::Canceled))]);
}

#[test]
fn submit_leaves_the_fields_empty() {
    let mut fx = Fx::new();
    fx.submitted(vpn());
    assert!(fx.fields_empty());
    assert_eq!(fx.active().typed.len(), 2);
}

#[test]
fn every_secret_leaves_under_its_own_key() {
    let mut fx = Fx::new();
    fx.ready(1, vpn(), 0);
    fx.type_text("one", 600);
    fx.key(TAB, 600);
    fx.type_text("two", 600);
    let taken = fx.state.active.as_mut().expect("a card").take_typed();
    let read: Vec<(String, Vec<u8>)> = taken
        .into_iter()
        .map(|(key, secret)| {
            let mut bytes = Vec::new();
            assert!(secret.write_to(&mut bytes).is_ok());
            (key, bytes)
        })
        .collect();
    assert_eq!(
        read,
        vec![
            ("password".to_owned(), b"one".to_vec()),
            ("cert-pass".to_owned(), b"two".to_vec()),
        ]
    );
    assert!(fx.fields_empty());
}

#[test]
fn digits_only_drops_letters() {
    let mut fx = Fx::new();
    fx.ready(1, sim(), 0);
    fx.type_text("1a2 b\u{663}3", 600);
    assert_eq!(fx.typed(0), 3);
    fx.press(BACKSPACE, Some("\u{8}"), false, 600);
    assert_eq!(fx.typed(0), 2);
    fx.type_text("3456789012", 600);
    assert_eq!(fx.typed(0), 8, "a PIN has at most eight digits");
    fx.press(BACKSPACE, Some("\u{8}"), false, 600);
    assert_eq!(fx.typed(0), 7, "a full field still deletes");
}

#[test]
fn ctrl_v_asks_and_a_paste_obeys_the_fields_limits() {
    let mut fx = Fx::new();
    fx.ready(1, sim(), 0);
    let chord = || InputEvent::Key {
        keysym: u32::from('v'),
        code: 0,
        utf8: Some("\u{16}".to_owned()),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
        pressed: true,
        serial: 99,
    };
    let outcome = fx.input(chord(), 600);
    assert!(outcome.paste, "the field asked");
    assert_eq!(fx.typed(0), 0);
    fx.input(InputEvent::Paste("12ab".to_owned()), 610);
    assert_eq!(fx.typed(0), 0, "a PIN takes digits only");
    fx.input(chord(), 615);
    fx.input(InputEvent::Paste("1234\n".to_owned()), 620);
    assert_eq!(fx.typed(0), 4);
    // One that answers after another key is dropped.
    fx.input(chord(), 630);
    let mut tab = chord();
    if let InputEvent::Key {
        keysym,
        utf8,
        modifiers,
        ..
    } = &mut tab
    {
        *keysym = 0xff09;
        *utf8 = None;
        modifiers.ctrl = false;
    }
    fx.input(tab, 631);
    fx.input(InputEvent::Paste("5".to_owned()), 640);
    assert_eq!(fx.typed(0), 4, "a late paste");
}

// ---- asked again ------------------------------------------------------------------------------

#[test]
fn a_new_request_for_the_same_key_reuses_the_card_with_the_error() {
    for (request, error) in [
        (request_new(wifi()), Some(CardError::Wrong)),
        // NetworkManager leaves the flag out while it has retries left.
        (wifi(), Some(CardError::Wrong)),
        (request_new(vpn()), Some(CardError::Wrong)),
        // A VPN's second step is no failure.
        (vpn(), None),
    ] {
        let mut fx = Fx::new();
        fx.submitted(Request {
            request_new: false,
            ..request.clone()
        });
        let surface = fx.card();
        let quoted = Request {
            quote: Some("Enter the code".to_owned()),
            fields: vec![spec("answer", false, 64)],
            ..request
        };
        fx.ask(2, quoted, 1_000);
        assert_eq!(fx.card(), surface, "the same surface");
        let card = fx.active();
        assert_eq!((card.id, card.phase()), (id(2), Phase::Asking));
        assert_eq!((card.error, card.focus), (error, Focus::Field(0)));
        assert_eq!(card.typed.len(), 1);
        assert_eq!(card.request.quote.as_deref(), Some("Enter the code"));
        assert!(fx.host.destroyed.is_empty());

        fx.type_text("n", 1_100);
        assert!(fx.fields_empty(), "the guard runs again");
        fx.type_text("new", 1_500);
        assert_eq!(fx.active().error, None, "typing clears the error");
        fx.key(RETURN, 1_500);
        assert_eq!(fx.ends(), vec![(id(1), End::Sent), (id(2), End::Sent)]);
    }
}

#[test]
fn a_reused_card_without_the_keyboard_gets_the_grace() {
    let mut fx = Fx::new();
    fx.submitted(wifi());
    fx.input(InputEvent::FocusLost, 700);
    fx.tick(700 + millis(FOCUS_GRACE) + 1_000);
    assert_eq!(fx.up(), Some(id(1)), "a waiting card does not need it");
    assert_eq!(fx.ends().len(), 1);
    fx.ask(2, wifi(), 5_000);
    assert_eq!(fx.active().phase(), Phase::Preparing);
    fx.settle(5_000 + millis(FOCUS_GRACE) - 1);
    assert_eq!(fx.up(), Some(id(2)));
    fx.settle(5_000 + millis(FOCUS_GRACE));
    assert_eq!(fx.ends()[1], (id(2), End::Failed(Ending::Unshown)));
}

#[test]
fn waiting_closes_on_activation_failure_or_thirty_seconds() {
    let settled = |path: &str| NmAgentEvent::Settled {
        path: path.to_owned(),
    };
    let mut fx = Fx::new();
    fx.submitted(wifi());
    fx.event(settled("/connection/9"), 700);
    assert_eq!(fx.up(), Some(id(1)), "another connection's");
    fx.event(settled("/connection/1"), 800);
    assert_eq!(fx.up(), None);
    assert_eq!(fx.host.destroyed.len(), 2);

    let mut fx = Fx::new();
    fx.submitted(wifi());
    let end = 600 + millis(WAITING_FOR);
    assert_eq!(
        fx.state.next_wake(fx.at(600)),
        Some(WAITING_FOR),
        "the timer is armed for the end of the wait"
    );
    fx.settle(end - 1);
    assert_eq!(fx.up(), Some(id(1)));
    fx.settle(end);
    assert_eq!(fx.up(), None);
    assert_eq!(fx.ends(), vec![(id(1), End::Sent)], "nothing else is sent");
    assert!(fx.host.notices.is_empty());
    // The next one is a card of its own, through the gate.
    fx.ask(2, request_new(wifi()), end + millis(REGRAB_GAP));
    assert_eq!(fx.active().error, Some(CardError::SavedFailed));
}

#[test]
fn a_settled_word_does_not_close_a_card_that_asks() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    fx.event(
        NmAgentEvent::Settled {
            path: "/connection/1".to_owned(),
        },
        600,
    );
    assert_eq!(fx.up(), Some(id(1)));
}

#[test]
fn cancel_while_waiting_only_closes() {
    for by_click in [false, true] {
        let mut fx = Fx::new();
        fx.submitted(wifi());
        if by_click {
            fx.click(view::cancel_key(), 700);
        } else {
            fx.key(ESCAPE, 700);
        }
        fx.settle(710);
        assert_eq!(fx.up(), None);
        assert_eq!(fx.ends(), vec![(id(1), End::Sent)]);
    }
}

#[test]
fn another_connection_waits_for_the_waiting_card() {
    let mut fx = Fx::new();
    fx.submitted(wifi());
    fx.ask(2, vpn(), 700);
    assert_eq!(fx.up(), Some(id(1)));
    fx.key(ESCAPE, 800);
    fx.settle(810);
    assert_eq!(fx.up(), None, "the regrab gap");
    fx.settle(800 + millis(REGRAB_GAP));
    assert_eq!(fx.up(), Some(id(2)));
}

#[test]
fn request_new_on_a_fresh_card_says_the_saved_one_failed() {
    let mut fx = Fx::new();
    fx.ask(1, request_new(wifi()), 0);
    assert_eq!(
        fx.active().model().error_line(),
        Some(crate::copy::NMS_SAVED_FAILED)
    );
    let mut fx = Fx::new();
    fx.ask(1, request_new(sim()), 0);
    assert_eq!(
        fx.active().model().error_line(),
        Some(crate::copy::NMS_PIN_SAVED_FAILED)
    );
    let mut fx = Fx::new();
    fx.ask(1, wifi(), 0);
    assert_eq!(fx.active().error, None);
}

// ---- the lock ---------------------------------------------------------------------------------

#[test]
fn a_card_up_at_lock_answers_user_canceled() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    fx.type_text("half", 600);
    fx.ask(2, vpn(), 700);
    fx.lock(true, 800);
    assert_eq!(fx.up(), None);
    assert_eq!(fx.host.destroyed.len(), 2, "gone at once");
    assert_eq!(
        fx.ends(),
        vec![
            (id(1), End::Failed(Ending::Locked)),
            // It was never shown.
            (id(2), End::Refused),
        ]
    );
    assert!(fx.host.notices.is_empty(), "not over the lock");
    assert!(!fx.state.needs_settle(fx.at(900)));
    fx.lock(false, 9_000);
    assert_eq!(fx.host.notices, vec![locked_notice()], "one per name");
}

#[test]
fn a_waiting_card_at_lock_closes_without_a_notice() {
    let mut fx = Fx::new();
    fx.submitted(wifi());
    fx.lock(true, 700);
    assert_eq!(fx.up(), None);
    fx.lock(false, 900);
    assert_eq!(fx.ends(), vec![(id(1), End::Sent)]);
    assert!(fx.host.notices.is_empty());
}

#[test]
fn a_request_while_locked_answers_no_secrets_without_a_card() {
    let mut fx = Fx::new();
    fx.lock(true, 0);
    for n in 1..=3 {
        fx.ask(n, wifi(), n * 1_000);
    }
    assert!(fx.host.created.is_empty());
    assert_eq!(
        fx.ends(),
        vec![
            (id(1), End::Refused),
            (id(2), End::Refused),
            (id(3), End::Refused),
        ]
    );
    assert!(fx.host.notices.is_empty());
    fx.lock(false, 9_000);
    assert_eq!(fx.host.notices, vec![locked_notice()]);
}

// ---- the queue --------------------------------------------------------------------------------

#[test]
fn nm_cancel_closes_without_a_notice() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    fx.ask(2, vpn(), 100);
    fx.event(NmAgentEvent::Canceled { id: id(2) }, 600);
    fx.event(NmAgentEvent::Canceled { id: id(1) }, 700);
    assert_eq!(fx.up(), None);
    fx.settle(700 + millis(REGRAB_GAP));
    assert_eq!(fx.up(), None, "the queued one left too");
    assert!(fx.ends().is_empty());
    assert!(fx.host.notices.is_empty());
}

#[test]
fn a_request_waits_while_another_prompt_has_the_keyboard() {
    let mut fx = Fx::new();
    fx.host.elsewhere = true;
    fx.ask(1, wifi(), 0);
    assert_eq!(fx.up(), None);
    assert!(!fx.state.keyboard_claimed());
    fx.host.elsewhere = false;
    assert!(fx.state.needs_settle(fx.at(millis(REGRAB_GAP))));
    fx.settle(millis(REGRAB_GAP));
    assert_eq!(fx.up(), Some(id(1)));
}

#[test]
fn the_card_expires_before_nm_gives_up() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    let end = millis(EXPIRE_AFTER);
    fx.settle(end - 1);
    assert_eq!(fx.up(), Some(id(1)));
    fx.settle(end);
    assert_eq!(fx.up(), None);
    assert_eq!(fx.ends(), vec![(id(1), End::Failed(Ending::Expired))]);
    assert!(fx.host.notices.is_empty());
}

#[test]
fn a_reused_card_expires_from_the_new_request() {
    let mut fx = Fx::new();
    fx.submitted(wifi());
    fx.ask(2, wifi(), 20_000);
    fx.settle(20_000 + millis(EXPIRE_AFTER) - 1);
    assert_eq!(fx.up(), Some(id(2)));
    fx.settle(20_000 + millis(EXPIRE_AFTER));
    assert_eq!(fx.ends()[1], (id(2), End::Failed(Ending::Expired)));
}

#[test]
fn a_queued_request_expires_from_its_arrival() {
    let mut fx = Fx::new();
    fx.host.elsewhere = true;
    fx.ask(1, wifi(), 0);
    let end = millis(EXPIRE_AFTER);
    assert!(
        fx.state.next_wake(fx.at(end - 100)) <= Some(Duration::from_millis(100)),
        "the timer looks at the queue"
    );
    fx.tick(end);
    assert_eq!(fx.ends(), vec![(id(1), End::Failed(Ending::Expired))]);
    fx.host.elsewhere = false;
    fx.settle(end + 10);
    assert_eq!(fx.up(), None);
    assert!(fx.host.created.is_empty());

    // One shown late has only what is left.
    fx.host.elsewhere = true;
    let start = end + 1_000;
    fx.ask(2, wifi(), start);
    fx.host.elsewhere = false;
    fx.settle(start + 60_000);
    fx.commit(start + 60_010);
    fx.enter(start + 60_020);
    fx.settle(start + end);
    assert_eq!(fx.ends()[1], (id(2), End::Failed(Ending::Expired)));
}

#[test]
fn cards_closed_unanswered_pause_the_requests_with_one_notice() {
    let mut fx = Fx::new();
    let mut ms = 0;
    for n in 1..=u64::from(BACKOFF_ENDINGS) {
        fx.ready(n, wifi(), ms);
        fx.key(ESCAPE, ms + 600);
        fx.settle(ms + 600);
        ms += 5_000;
    }
    fx.ask(8, wifi(), ms);
    fx.ask(9, wifi(), ms + 1_000);
    assert_eq!(
        fx.ends()[3..],
        [(id(8), End::Refused), (id(9), End::Refused)]
    );
    assert_eq!(fx.host.notices, vec![NmSecretNotice::Cooldown]);
}

/// Escapes two cards, runs `third` on a third one, and says whether the pause
/// began.
fn pauses_after(third: impl FnOnce(&mut Fx, u64)) -> bool {
    let mut fx = Fx::new();
    for n in 1..=2 {
        fx.ready(n, wifi(), n * 5_000);
        fx.key(ESCAPE, n * 5_000 + 600);
        fx.settle(n * 5_000 + 600);
    }
    fx.ready(3, wifi(), 15_000);
    third(&mut fx, 15_000);
    fx.settle(17_000);
    assert_eq!(fx.up(), None);
    fx.ask(9, wifi(), 22_000);
    fx.up().is_none()
}

#[test]
fn the_gate_counts_a_card_once_by_how_it_went() {
    fn send(fx: &mut Fx, ms: u64) {
        fx.type_text("password", ms);
        fx.key(RETURN, ms);
    }
    assert!(pauses_after(|fx, t| {
        fx.key(ESCAPE, t + 600);
    }));
    assert!(!pauses_after(|fx, t| {
        send(fx, t + 600);
        fx.key(ESCAPE, t + 700);
    }));
    assert!(!pauses_after(|fx, t| {
        send(fx, t + 600);
        fx.ask(4, wifi(), t + 700);
        fx.event(NmAgentEvent::Canceled { id: id(4) }, t + 800);
    }));
    // Answered, asked again and then cancelled by the person.
    assert!(pauses_after(|fx, t| {
        send(fx, t + 600);
        fx.ask(4, wifi(), t + 700);
        fx.key(ESCAPE, t + 1_200);
    }));
}

// ---- outputs, notices and the end -------------------------------------------------------------

#[test]
fn the_cards_output_going_away_ends_it() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    let now = fx.at(600);
    fx.state.output_removed(OutputId(1), now);
    assert_eq!(fx.up(), Some(id(1)), "a dim's output");
    fx.state.output_removed(OutputId(2), now);
    assert_eq!(fx.ends(), vec![(id(1), End::Failed(Ending::Unshown))]);
    fx.settle(610);
    assert!(fx.host.destroyed.is_empty(), "the runtime destroyed them");
}

#[test]
fn an_unsupported_vpn_only_raises_its_notice() {
    let mut fx = Fx::new();
    let name = Some(NAME.to_owned());
    fx.event(NmAgentEvent::Unsupported { name: name.clone() }, 0);
    assert_eq!(fx.host.notices, vec![NmSecretNotice::Unsupported { name }]);
    assert!(fx.host.created.is_empty());
}

#[test]
fn shut_down_refuses_what_is_left() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    fx.ask(2, vpn(), 100);
    let now = fx.at(600);
    fx.state.shut_down(now, &mut fx.host);
    assert_eq!(
        fx.ends(),
        vec![(id(1), End::Refused), (id(2), End::Refused)]
    );
    assert_eq!(fx.host.destroyed.len(), 2);
    assert!(!fx.state.keyboard_claimed());

    let mut fx = Fx::new();
    fx.submitted(wifi());
    let now = fx.at(700);
    fx.state.shut_down(now, &mut fx.host);
    assert_eq!(fx.ends(), vec![(id(1), End::Sent)]);
}

#[test]
fn the_spinner_turns_only_while_the_card_waits() {
    let mut fx = Fx::new();
    fx.submitted(wifi());
    let theme = Theme::dark();
    let (card, now) = (fx.card(), fx.at(600 + 225));
    assert!(fx.state.lay_out(card, SIZE, &theme, now, fake_measure));
    assert!((fx.active().spin - 90.0).abs() < 0.1);
    fx.state.set_appearance(theme.clone(), true);
    assert!(fx.state.lay_out(card, SIZE, &theme, now, fake_measure));
    assert_eq!(fx.active().spin, 0.0);
}

#[test]
fn a_button_under_the_pointer_is_built_again() {
    // The views read the highlight: without a new view a button never showed
    // its hover.
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    let theme = Theme::dark();
    let card = fx.card();
    let lay_out = |fx: &mut Fx, ms| {
        let now = fx.at(ms);
        assert!(fx.state.lay_out(card, SIZE, &theme, now, fake_measure));
        fx.active().surfaces[0].controls.is_animating(now)
    };
    lay_out(&mut fx, 600);
    assert!(!lay_out(&mut fx, 5000), "at rest");
    let tree = &fx.active().surfaces[0].tree;
    let rect = tree.rect(tree.node_by_key(view::cancel_key()).expect("the node"));
    let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    fx.input(InputEvent::PointerMotion { x, y }, 5010);
    assert!(lay_out(&mut fx, 5010), "hover");
}

#[test]
fn a_dead_worker_closes_the_card_and_empties_the_queue() {
    let mut fx = Fx::new();
    fx.ready(1, wifi(), 0);
    fx.ask(2, vpn(), 600);
    let gone = NmAgentEvent::Status(Status::Unavailable("gone".to_owned()));
    fx.event(gone, 700);
    assert!(fx.state.active.is_none() && fx.state.waiting.is_empty());
    assert!(fx.state.next_wake(fx.at(710)).is_none());
}

#[test]
fn another_setting_of_the_connection_ends_the_waiting_card() {
    let mut fx = Fx::new();
    fx.submitted(wifi());
    let next = Request {
        setting: "802-1x".to_owned(),
        ..wifi()
    };
    fx.ask(2, next, 700);
    assert!(fx
        .state
        .active
        .as_ref()
        .is_none_or(|card| card.id != RequestId::for_test(1)));
}
