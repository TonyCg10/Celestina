use crate::app::reveal::{exit_levels, handover, EXIT_CARD};
use celestina_greetd::ipc::{AuthMessageType, ErrorType, Response};
use celestina_greetd::machine::{FatalKind, Line, DIM_AFTER};
use celestina_wayland::Modifiers;

use super::*;

const XKB_KEY_BACKSPACE: u32 = 0xff08;
const XKB_KEY_SHIFT_L: u32 = 0xffe1;
const XKB_KEY_CAPS_LOCK: u32 = 0xffe5;

fn account(name: &str, uid: u32) -> Account {
    Account {
        name: name.to_owned(),
        display: String::new(),
        uid,
    }
}

fn session(id: &str) -> Session {
    Session {
        id: id.to_owned(),
        name: id.to_owned(),
        argv: vec![id.to_owned()],
        env: Vec::new(),
    }
}

const ALL: PowerCan = PowerCan {
    suspend: true,
    reboot: true,
    power_off: true,
};

fn config(accounts: usize, sessions: usize, can: PowerCan) -> Config {
    let names = ["toni", "ines", "blas"];
    let ids = ["niri-session", "sway"];
    Config {
        accounts: names[..accounts]
            .iter()
            .zip(1000..)
            .map(|(name, uid)| account(name, uid))
            .collect(),
        sessions: ids[..sessions].iter().map(|id| session(id)).collect(),
        remembered: None,
        socket_available: true,
        can,
    }
}

/// One account, one session, every power button, the card on one output.
struct Rig {
    login: Login,
    now: Instant,
}

impl Rig {
    fn new(config: Config) -> Rig {
        let now = Instant::now();
        let mut login = Login::new(config, now, handover(false));
        let _ = login.start(now);
        let _ = login.output_changed(screen(2, "DP-1", (2560, 1440), 1.5), now);
        Rig { login, now }
    }

    fn plain() -> Rig {
        Rig::new(config(1, 1, ALL))
    }

    fn later(&mut self, by: Duration) {
        self.now += by;
    }

    fn key(&mut self, keysym: u32, utf8: Option<&str>) -> Vec<Effect> {
        self.key_with(keysym, utf8, Modifiers::default())
    }

    fn key_with(&mut self, keysym: u32, utf8: Option<&str>, modifiers: Modifiers) -> Vec<Effect> {
        let ev = InputEvent::Key {
            keysym,
            code: 0,
            utf8: utf8.map(str::to_owned),
            modifiers,
            pressed: true,
            serial: 7,
        };
        self.login.key(ev, self.now)
    }

    /// Types `text`, one key per character.
    fn type_text(&mut self, text: &str) -> Vec<Effect> {
        let mut effects = Vec::new();
        for c in text.chars() {
            effects.extend(self.key(u32::from(c), Some(&c.to_string())));
        }
        effects
    }

    fn enter(&mut self) -> Vec<Effect> {
        self.key(XKB_KEY_RETURN, Some("\r"))
    }

    fn tab(&mut self) -> Option<Hit> {
        let _ = self.key(XKB_KEY_TAB, Some("\t"));
        self.login.focus()
    }

    /// Tabs until `hit` has the ring; a screen has far fewer controls than
    /// the bound.
    fn tab_to(&mut self, hit: Hit) {
        for _ in 0..32 {
            if self.tab() == Some(hit) {
                return;
            }
        }
        panic!("Tab never reached {hit:?}");
    }

    fn back_tab(&mut self) -> Option<Hit> {
        let _ = self.key(XKB_KEY_ISO_LEFT_TAB, None);
        self.login.focus()
    }

    fn greetd(&mut self, reply: Result<Response, ()>) -> Vec<Effect> {
        self.login.feed(Input::Greetd(reply), self.now)
    }

    fn phase(&self) -> Phase {
        self.login.scene(self.now).phase
    }
}

fn screen(id: u32, name: &str, logical: (u32, u32), scale: f64) -> Screen {
    Screen {
        id: OutputId(id),
        name: name.to_owned(),
        logical,
        scale,
    }
}

/// The kinds of what reached greetd's worker, in order.
fn sent(effects: &[Effect]) -> Vec<&'static str> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Greetd(Command::Create(_)) => Some("create"),
            Effect::Greetd(Command::Secret(_)) => Some("secret"),
            Effect::Greetd(Command::Empty) => Some("empty"),
            Effect::Greetd(Command::Cancel) => Some("cancel"),
            Effect::Greetd(Command::Start { .. }) => Some("start"),
            _ => None,
        })
        .collect()
}

fn secret_prompt() -> Result<Response, ()> {
    Ok(Response::AuthMessage {
        kind: AuthMessageType::Secret,
        text: "Password: ".to_owned(),
    })
}

fn refused() -> Result<Response, ()> {
    Ok(Response::Error {
        error_type: ErrorType::AuthError,
        description: String::new(),
    })
}

// ---- the brief's tests ----

#[test]
fn removing_the_primary_moves_the_card_and_wipes_the_field() {
    let mut rig = Rig::plain();
    let (added, effects) = rig
        .login
        .output_changed(screen(1, "HDMI-A-1", (1920, 1080), 1.0), rig.now);
    assert!(!added.moved() && effects.is_empty());
    assert_eq!(rig.login.primary(), Some(OutputId(2)));
    let _ = rig.type_text("abc");
    assert!(rig.login.field_has_text());

    // A secondary output going away changes nothing.
    let _ = rig
        .login
        .output_changed(screen(3, "DP-2", (1920, 1080), 1.0), rig.now);
    let (gone, effects) = rig.login.output_removed(OutputId(3), rig.now);
    assert!(!gone.moved() && effects.is_empty());
    assert!(rig.login.field_has_text());

    // The monitor with the card is unplugged.
    let (moved, effects) = rig.login.output_removed(OutputId(2), rig.now);
    assert_eq!(moved.was, Some(OutputId(2)));
    assert_eq!(moved.now, Some(OutputId(1)), "the card moves to the next");
    assert!(moved.left());
    assert_eq!(rig.login.primary(), Some(OutputId(1)));
    assert!(!rig.login.field_has_text(), "the field is wiped");
    assert!(sent(&effects).is_empty(), "nothing was in flight");

    // And the screen works on the new output: one submit, one create.
    let _ = rig.type_text("abc");
    assert_eq!(sent(&rig.enter()), ["create"]);
}

#[test]
fn removing_the_primary_mid_attempt_cancels_instead_of_sending_an_empty_field() {
    let mut rig = Rig::plain();
    let _ = rig
        .login
        .output_changed(screen(1, "HDMI-A-1", (1920, 1080), 1.0), rig.now);
    let _ = rig.type_text("abc");
    assert_eq!(sent(&rig.enter()), ["create"]);
    let (moved, effects) = rig.login.output_removed(OutputId(2), rig.now);
    assert!(moved.left());
    assert!(!rig.login.field_has_text());
    assert!(sent(&effects).is_empty());
    // greetd now asks for the secret: the field no longer holds it.
    assert_eq!(sent(&rig.greetd(secret_prompt())), ["cancel"]);
    assert!(!rig.login.field_has_text());
}

#[test]
fn a_larger_output_arriving_takes_the_card_and_wipes_the_field() {
    let mut rig = Rig::plain();
    let _ = rig.type_text("abc");
    let (moved, _) = rig
        .login
        .output_changed(screen(9, "DP-3", (3840, 2160), 2.0), rig.now);
    assert!(moved.left());
    assert_eq!(rig.login.primary(), Some(OutputId(9)));
    assert!(!rig.login.field_has_text());
}

#[test]
fn tab_walks_the_controls_in_order_and_skips_absent_ones() {
    // Three accounts, two sessions, every power button.
    let mut rig = Rig::new(config(3, 2, ALL));
    assert_eq!(rig.login.focus(), None, "at rest nothing is ringed");
    let walked: Vec<Option<Hit>> = (0..9).map(|_| rig.tab()).collect();
    assert_eq!(
        walked,
        [
            Hit::Enter,
            Hit::User(1),
            Hit::User(2),
            Hit::Session,
            Hit::Power(Power::Suspend),
            Hit::Power(Power::Reboot),
            Hit::Power(Power::PowerOff),
            Hit::Field,
            Hit::Enter,
        ]
        .map(Some)
    );
    // Backwards, by Shift+Tab's own keysym and by Tab with Shift held.
    assert_eq!(rig.back_tab(), Some(Hit::Field));
    assert_eq!(rig.back_tab(), Some(Hit::Power(Power::PowerOff)));
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let _ = rig.key_with(XKB_KEY_TAB, None, shift);
    assert_eq!(rig.login.focus(), Some(Hit::Power(Power::Reboot)));

    // From rest, backwards goes to the last control.
    let mut rig = Rig::new(config(3, 2, ALL));
    assert_eq!(rig.back_tab(), Some(Hit::Power(Power::PowerOff)));

    // One account, one session, logind can only power off: no selector, no
    // session capsule, one power capsule.
    let only_off = PowerCan {
        power_off: true,
        ..PowerCan::default()
    };
    let mut rig = Rig::new(config(1, 1, only_off));
    let walked: Vec<Option<Hit>> = (0..4).map(|_| rig.tab()).collect();
    assert_eq!(
        walked,
        [
            Hit::Enter,
            Hit::Power(Power::PowerOff),
            Hit::Field,
            Hit::Enter
        ]
        .map(Some)
    );

    // logind can do nothing: the field and its button alone.
    let mut rig = Rig::new(config(1, 1, PowerCan::default()));
    assert_eq!(rig.tab(), Some(Hit::Enter));
    assert_eq!(rig.tab(), Some(Hit::Field));

    // The fatal screen has no field: Tab walks the power capsules alone.
    let mut fatal = config(1, 1, ALL);
    fatal.socket_available = false;
    let mut rig = Rig::new(fatal);
    assert_eq!(rig.phase(), Phase::Fatal(FatalKind::NotStartedByGreetd));
    let walked: Vec<Option<Hit>> = (0..4).map(|_| rig.tab()).collect();
    assert_eq!(
        walked,
        [
            Hit::Power(Power::Suspend),
            Hit::Power(Power::Reboot),
            Hit::Power(Power::PowerOff),
            Hit::Power(Power::Suspend),
        ]
        .map(Some)
    );
}

#[test]
fn enter_on_the_field_submits_and_escape_clears() {
    // Enter on a typed field: one `create_session`, with the listed name.
    let mut rig = Rig::plain();
    assert!(
        sent(&rig.type_text("abc")).is_empty(),
        "typing sends nothing"
    );
    let effects = rig.enter();
    assert_eq!(sent(&effects), ["create"]);
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::Greetd(Command::Create(name)) if name == "toni")));
    assert_eq!(rig.phase(), Phase::Checking);
    // Enter again while it answers: never a second one.
    assert!(sent(&rig.enter()).is_empty());
    assert!(sent(&rig.key(XKB_KEY_KP_ENTER, Some("\r"))).is_empty());

    // Enter on an empty field sends nothing.
    let mut rig = Rig::plain();
    assert!(sent(&rig.enter()).is_empty());
    assert_eq!(rig.phase(), Phase::Idle);

    // Escape clears the field; the Enter after it has nothing to submit.
    let mut rig = Rig::plain();
    let _ = rig.type_text("abc");
    assert!(rig.login.field_has_text());
    let effects = rig.key(XKB_KEY_ESCAPE, Some("\u{1b}"));
    assert!(sent(&effects).is_empty());
    assert!(!rig.login.field_has_text());
    assert!(sent(&rig.enter()).is_empty());
    assert_eq!(rig.phase(), Phase::Idle);

    // The keypad's Enter submits too, and the ring on the field changes
    // nothing: Tab all the way round, then Enter.
    let mut rig = Rig::new(config(1, 1, PowerCan::default()));
    let _ = rig.type_text("abc");
    assert_eq!(rig.tab(), Some(Hit::Enter));
    assert_eq!(rig.tab(), Some(Hit::Field));
    assert_eq!(sent(&rig.key(XKB_KEY_KP_ENTER, Some("\r"))), ["create"]);
}

/// With NumLock on (the greeter's niri profile turns it on), the keypad's
/// digits (`KP_0`..`KP_9`, 0xffb0..0xffb9) carry the digit as their text and
/// reach greetd as the password; with it off they carry no text and type
/// nothing.
#[test]
fn keypad_digits_type_with_numlock_and_nothing_without() {
    let mut rig = Rig::plain();
    for digit in 0..10u8 {
        let text = char::from(b'0' + digit).to_string();
        let _ = rig.key(0xffb0 + u32::from(digit), Some(&text));
    }
    let _ = rig.key(0xff9c, None); // KP_End: the keypad's 1 without NumLock
    assert_eq!(sent(&rig.key(XKB_KEY_KP_ENTER, Some("\r"))), ["create"]);
    let effects = rig.greetd(secret_prompt());
    let frame = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Greetd(Command::Secret(frame)) => Some(frame.as_slice()),
            _ => None,
        })
        .expect("the secret reaches greetd");
    assert!(
        frame.ends_with(b"\"response\":\"0123456789\"}"),
        "{}",
        String::from_utf8_lossy(frame)
    );
}

// ---- the whole flow, as the effects the app carries out ----

#[test]
fn a_login_is_create_secret_start_remember_and_exit_in_that_order() {
    let mut rig = Rig::plain();
    let _ = rig.type_text("abc");
    assert_eq!(sent(&rig.enter()), ["create"]);
    assert_eq!(sent(&rig.greetd(secret_prompt())), ["secret"]);
    let effects = rig.greetd(Ok(Response::Success));
    assert!(sent(&effects).is_empty(), "the start waits for black");
    assert!(
        !rig.login.field_has_text(),
        "the field is wiped once greetd accepted it"
    );
    assert_eq!(rig.phase(), Phase::Entering);
    rig.later(handover(false));
    assert_eq!(sent(&rig.login.feed(Input::Tick, rig.now)), ["start"]);
    let effects = rig.greetd(Ok(Response::Success));
    assert!(
        matches!(&effects[..], [Effect::Remember(name), Effect::Exit] if name == "toni"),
        "{effects:?}"
    );
    // After the exit nothing is handled.
    assert!(rig.type_text("x").is_empty());
}

#[test]
fn a_refusal_cancels_wipes_and_makes_the_field_refuse_input_while_it_waits() {
    let mut rig = Rig::plain();
    let _ = rig.type_text("abc");
    let _ = rig.enter();
    let _ = rig.greetd(secret_prompt());
    assert_eq!(sent(&rig.greetd(refused())), ["cancel"]);
    assert!(!rig.login.field_has_text());
    assert!(matches!(rig.phase(), Phase::Waiting { .. }));
    assert!(rig.login.scene(rig.now).lines.contains(&Line::Refused));
    // Keys during the wait type nothing and submit nothing.
    assert!(sent(&rig.type_text("abc")).is_empty());
    assert!(!rig.login.field_has_text());
    assert!(sent(&rig.enter()).is_empty());
    assert!(rig.login.scene(rig.now).lines.contains(&Line::Refused));
    // Once the wait is over the field takes input again.
    rig.later(Duration::from_secs(3));
    let _ = rig.type_text("abc");
    assert!(rig.login.field_has_text());
    assert_eq!(sent(&rig.enter()), ["create"]);
}

#[test]
fn keys_while_greetd_checks_do_not_change_the_field() {
    let mut rig = Rig::plain();
    let _ = rig.type_text("abc");
    let _ = rig.enter();
    assert_eq!(rig.phase(), Phase::Checking);
    // A Backspace for each character would empty it if it reached the field.
    for _ in 0..3 {
        let _ = rig.key(XKB_KEY_BACKSPACE, Some("\u{8}"));
    }
    assert!(rig.login.field_has_text());
    assert_eq!(sent(&rig.greetd(secret_prompt())), ["secret"]);
}

// ---- keys ----

#[test]
fn space_and_enter_activate_the_focused_control() {
    let mut rig = Rig::plain();
    rig.tab_to(Hit::Power(Power::PowerOff));
    // The first Enter arms; nothing is asked of logind.
    let effects = rig.enter();
    assert!(!effects.iter().any(|e| matches!(e, Effect::Power(_))));
    assert_eq!(rig.login.scene(rig.now).armed, Some(Power::PowerOff));
    // The second one acts.
    let effects = rig.enter();
    assert!(effects
        .iter()
        .any(|e| matches!(e, Effect::Power(Power::PowerOff))));

    // Space on Suspend acts at once and types no space.
    let mut rig = Rig::plain();
    rig.tab_to(Hit::Power(Power::Suspend));
    let effects = rig.key(XKB_KEY_SPACE, Some(" "));
    assert!(effects
        .iter()
        .any(|e| matches!(e, Effect::Power(Power::Suspend))));
    assert!(!rig.login.field_has_text());

    // Enter on the enter button submits what was typed.
    let mut rig = Rig::plain();
    let _ = rig.type_text("abc");
    assert_eq!(rig.tab(), Some(Hit::Enter));
    assert_eq!(sent(&rig.key(XKB_KEY_SPACE, Some(" "))), ["create"]);

    // Enter on a user's capsule selects that user and empties the field.
    let mut rig = Rig::new(config(2, 2, ALL));
    let _ = rig.type_text("abc");
    assert_eq!(rig.tab(), Some(Hit::Enter));
    assert_eq!(rig.tab(), Some(Hit::User(1)));
    assert!(sent(&rig.enter()).is_empty());
    assert_eq!(rig.login.scene(rig.now).user, 1);
    assert!(!rig.login.field_has_text());
    assert_eq!(
        rig.login.focus(),
        None,
        "the capsule of the user now on the card is gone, and the ring with it"
    );
    // Enter on the session capsule cycles the session.
    rig.tab_to(Hit::Session);
    let _ = rig.enter();
    assert_eq!(rig.login.scene(rig.now).session, 1);
}

#[test]
fn tab_away_from_an_armed_button_disarms_it() {
    let mut rig = Rig::plain();
    rig.tab_to(Hit::Power(Power::PowerOff));
    let _ = rig.enter();
    assert_eq!(rig.login.scene(rig.now).armed, Some(Power::PowerOff));
    // Tab walks on: the button is no longer armed.
    let effects = rig.key(XKB_KEY_TAB, Some("\t"));
    assert!(sent(&effects).is_empty());
    assert_eq!(rig.login.scene(rig.now).armed, None);
    // Back on it, Enter is a first press again, not the second.
    assert_eq!(rig.back_tab(), Some(Hit::Power(Power::PowerOff)));
    let effects = rig.enter();
    assert!(!effects.iter().any(|e| matches!(e, Effect::Power(_))));
    assert_eq!(rig.login.scene(rig.now).armed, Some(Power::PowerOff));
    // Shift+Tab leaves it as well.
    let _ = rig.back_tab();
    assert_eq!(rig.login.scene(rig.now).armed, None);
}

#[test]
fn typing_goes_to_the_field_whatever_has_the_ring() {
    let mut rig = Rig::plain();
    rig.tab_to(Hit::Power(Power::Reboot));
    let _ = rig.type_text("a");
    assert!(rig.login.field_has_text());
    assert_eq!(rig.login.focus(), None, "typing is the field's");
    // A space with no ring on a button is a character of the password.
    let mut rig = Rig::plain();
    let _ = rig.key(XKB_KEY_SPACE, Some(" "));
    assert!(rig.login.field_has_text());
}

#[test]
fn a_release_a_repeat_and_a_modifier_type_nothing() {
    let mut rig = Rig::plain();
    let release = InputEvent::Key {
        keysym: u32::from('a'),
        code: 0,
        utf8: Some("a".to_owned()),
        modifiers: Modifiers::default(),
        pressed: false,
        serial: 7,
    };
    assert!(rig.login.key(release, rig.now).is_empty());
    let repeat = InputEvent::KeyRepeat {
        keysym: u32::from('a'),
        code: 0,
        utf8: Some("a".to_owned()),
        modifiers: Modifiers::default(),
        serial: 7,
    };
    assert!(rig.login.key(repeat, rig.now).is_empty());
    let _ = rig.key(XKB_KEY_SHIFT_L, None);
    // Ctrl+U and a control character are not text.
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let _ = rig.key_with(u32::from('u'), Some("\u{15}"), ctrl);
    let _ = rig.key_with(u32::from('v'), Some("v"), ctrl);
    assert!(!rig.login.field_has_text());
}

#[test]
fn caps_lock_follows_the_modifiers_of_the_key_events() {
    let mut rig = Rig::plain();
    let caps = Modifiers {
        caps_lock: true,
        ..Modifiers::default()
    };
    let _ = rig.key_with(XKB_KEY_SHIFT_L, None, caps);
    assert!(rig.login.scene(rig.now).caps);
    assert!(rig.login.scene(rig.now).lines.contains(&Line::Caps));
    // A release reports the state too.
    let release = InputEvent::Key {
        keysym: XKB_KEY_CAPS_LOCK,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        pressed: false,
        serial: 8,
    };
    let _ = rig.login.key(release, rig.now);
    assert!(!rig.login.scene(rig.now).caps);
}

// ---- the black screen ----

#[test]
fn a_key_on_a_black_screen_lights_it_and_types_nothing() {
    let mut rig = Rig::plain();
    rig.later(DIM_AFTER + Duration::from_secs(1));
    assert_eq!(rig.phase(), Phase::Dimmed);
    let effects = rig.type_text("a");
    assert!(sent(&effects).is_empty());
    assert_eq!(rig.phase(), Phase::Idle);
    assert!(
        !rig.login.field_has_text(),
        "the key that wakes types nothing"
    );
    // The next one is typed.
    let _ = rig.type_text("a");
    assert!(rig.login.field_has_text());
}

#[test]
fn the_field_is_wiped_before_a_black_frame_is_drawn() {
    let mut rig = Rig::plain();
    let _ = rig.type_text("abc");
    // Nothing to do while the screen is lit.
    assert!(rig.login.before_frame(rig.now).is_empty());
    assert!(rig.login.field_has_text());
    // The minute passes and the frame comes before the timer's tick.
    rig.later(DIM_AFTER);
    assert_eq!(rig.phase(), Phase::Dimmed);
    let _ = rig.login.before_frame(rig.now);
    assert!(!rig.login.field_has_text());
    assert_eq!(rig.phase(), Phase::Dimmed);
}

#[test]
fn the_tick_of_the_dimming_wipes_the_field() {
    let mut rig = Rig::plain();
    rig.later(Duration::from_secs(1));
    let effects = rig.type_text("abc");
    let wake = effects
        .iter()
        .rev()
        .find_map(|effect| match effect {
            Effect::WakeAt(at) => Some(*at),
            _ => None,
        })
        .expect("typing moves the dimming's wake");
    assert_eq!(wake, rig.now + DIM_AFTER);
    rig.now = wake;
    let _ = rig.login.feed(Input::Tick, rig.now);
    assert!(!rig.login.field_has_text());
    assert_eq!(rig.phase(), Phase::Dimmed);
}

#[test]
fn the_start_asks_for_the_wake_of_the_dimming() {
    let now = Instant::now();
    let mut login = Login::new(config(1, 1, ALL), now, handover(false));
    let effects = login.start(now);
    assert!(
        matches!(&effects[..], [Effect::WakeAt(at)] if *at == now + DIM_AFTER),
        "{effects:?}"
    );
}

// ---- the pointer ----

#[test]
fn pointer_motion_is_activity_at_most_once_per_quarter_second() {
    // Motion that counts restarts the minute before the dimming.
    let mut rig = Rig::plain();
    let start = rig.now;
    rig.later(Duration::from_secs(10));
    let _ = rig.login.pointer_moved(rig.now);
    assert_ne!(rig.login.scene(start + DIM_AFTER).phase, Phase::Dimmed);
    // Motion inside the quarter second after one that counted does not.
    let counted = rig.now;
    rig.later(MOTION_EVERY - Duration::from_millis(1));
    assert!(rig.login.pointer_moved(rig.now).is_empty());
    assert_eq!(rig.login.scene(counted + DIM_AFTER).phase, Phase::Dimmed);
    // A quarter second after it, it counts again.
    rig.now = counted + MOTION_EVERY;
    let _ = rig.login.pointer_moved(rig.now);
    assert_ne!(rig.login.scene(counted + DIM_AFTER).phase, Phase::Dimmed);

    // On a black screen the first motion lights it.
    let mut rig = Rig::plain();
    rig.later(DIM_AFTER * 2);
    assert_eq!(rig.phase(), Phase::Dimmed);
    let _ = rig.login.pointer_moved(rig.now);
    assert_eq!(rig.phase(), Phase::Idle);
}

#[test]
fn pointer_motion_between_the_two_presses_keeps_the_button_armed() {
    let mut rig = Rig::plain();
    let _ = rig.login.press(Hit::Power(Power::Reboot), rig.now);
    assert_eq!(rig.login.scene(rig.now).armed, Some(Power::Reboot));
    rig.later(Duration::from_secs(1));
    let _ = rig.login.pointer_moved(rig.now);
    let effects = rig.login.press(Hit::Power(Power::Reboot), rig.now);
    assert!(effects
        .iter()
        .any(|e| matches!(e, Effect::Power(Power::Reboot))));
}

#[test]
fn a_click_acts_and_leaves_no_ring() {
    let mut rig = Rig::new(config(2, 1, ALL));
    let _ = rig.tab();
    let _ = rig.type_text("abc");
    assert_eq!(sent(&rig.login.press(Hit::Enter, rig.now)), ["create"]);
    assert_eq!(rig.login.focus(), None);

    // A click on the empty field's button sends nothing.
    let mut rig = Rig::new(config(2, 1, ALL));
    assert!(sent(&rig.login.press(Hit::Enter, rig.now)).is_empty());
    // A click on another user's capsule swaps the user and wipes the field.
    let _ = rig.type_text("abc");
    let _ = rig.login.press(Hit::User(1), rig.now);
    assert_eq!(rig.login.scene(rig.now).user, 1);
    assert!(!rig.login.field_has_text());
    // A user the list does not have is nobody.
    let _ = rig.login.press(Hit::User(7), rig.now);
    assert_eq!(rig.login.scene(rig.now).user, 1);
    // A click on the field or on nothing is only activity.
    let _ = rig.type_text("abc");
    assert!(rig.login.press(Hit::Field, rig.now).len() <= 1);
    assert!(rig.login.pressed_nothing(rig.now).len() <= 1);
    assert!(rig.login.field_has_text());
}

// ---- focus ----

#[test]
fn the_keyboard_leaving_wipes_the_field() {
    let mut rig = Rig::plain();
    let _ = rig.type_text("abc");
    let effects = rig.login.keyboard_left(rig.now);
    assert!(sent(&effects).is_empty());
    assert!(!rig.login.field_has_text());
    // It comes back and the field works.
    rig.login.keyboard_entered(InputEvent::FocusEnter {
        serial: 9,
        at: rig.now,
    });
    let _ = rig.type_text("abc");
    assert!(rig.login.field_has_text());
}

// ---- what must never be printed ----

#[test]
fn an_effect_and_the_login_do_not_print_what_they_carry() {
    let effect = Effect::Greetd(Command::Create("toni".to_owned()));
    assert_eq!(format!("{effect:?}"), "Greetd");
    assert_eq!(
        format!("{:?}", Effect::Remember("toni".to_owned())),
        "Remember"
    );
    let mut rig = Rig::plain();
    let _ = rig.type_text("hunter2");
    let printed = format!("{:?}", rig.login);
    assert!(printed.contains("field_has_text: true"));
    assert!(!printed.contains("hunter2"));
    let shown = format!("{:?}", rig.login.shown(rig.now));
    assert!(!shown.contains("hunter2"));
}

#[test]
fn what_is_shown_changes_with_the_field_the_ring_and_the_scene() {
    let mut rig = Rig::plain();
    let rest = rig.login.shown(rig.now);
    assert!(!rest.dimmed());
    let _ = rig.type_text("a");
    let typed = rig.login.shown(rig.now);
    assert_ne!(rest, typed);
    // A second character adds a dot, so the frame changes too.
    let _ = rig.type_text("b");
    assert_ne!(typed, rig.login.shown(rig.now));
    assert_eq!(rig.login.shown(rig.now).field.dots(), 2);
    let typed = rig.login.shown(rig.now);
    let _ = rig.tab();
    assert_ne!(typed, rig.login.shown(rig.now));
    assert!(rig.login.shown(rig.now + DIM_AFTER).dimmed());
}

/// The instants of the wakes `effects` ask for.
fn wakes(effects: &[Effect]) -> Vec<Instant> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::WakeAt(at) => Some(*at),
            _ => None,
        })
        .collect()
}

/// A rig whose login greetd has just accepted.
fn accepted(handover: Duration) -> (Rig, Vec<Effect>) {
    let mut rig = Rig::plain();
    rig.login = Login::new(config(1, 1, ALL), rig.now, handover);
    let _ = rig.login.start(rig.now);
    let _ = rig
        .login
        .output_changed(screen(2, "DP-1", (2560, 1440), 1.5), rig.now);
    let _ = rig.type_text("abc");
    assert_eq!(sent(&rig.enter()), ["create"]);
    assert_eq!(sent(&rig.greetd(secret_prompt())), ["secret"]);
    let effects = rig.greetd(Ok(Response::Success));
    (rig, effects)
}

#[test]
fn entering_fades_card_then_screen_before_handover() {
    let (mut rig, effects) = accepted(handover(false));
    assert_eq!(rig.phase(), Phase::Entering);
    let began = rig.login.entering_since().expect("entering");
    // Nothing reaches greetd yet, and the loop is woken for the handover.
    assert!(sent(&effects).is_empty(), "{effects:?}");
    let release = began + Duration::from_millis(700);
    assert!(wakes(&effects).contains(&release), "{effects:?}");
    // The card goes first, then the screen; black when the start leaves.
    assert_eq!(exit_levels(began, began + EXIT_CARD, false), (0.0, 0.0));
    assert_eq!(exit_levels(began, release, false), (0.0, 1.0));
    rig.later(Duration::from_millis(699));
    let early = rig.login.feed(Input::Tick, rig.now);
    assert!(sent(&early).is_empty(), "{early:?}");
    // A wake the machine asks for meanwhile never passes the handover.
    assert!(wakes(&early).iter().all(|at| *at <= release), "{early:?}");
    rig.later(Duration::from_millis(1));
    let released = rig.login.feed(Input::Tick, rig.now);
    assert_eq!(sent(&released), ["start"]);
    // greetd's deadline for the answer is asked for again.
    assert!(
        wakes(&released).iter().any(|at| *at > release),
        "{released:?}"
    );
    // Once only.
    rig.later(Duration::from_millis(50));
    assert!(sent(&rig.login.feed(Input::Tick, rig.now)).is_empty());
    let effects = rig.greetd(Ok(Response::Success));
    assert!(
        matches!(&effects[..], [Effect::Remember(_), Effect::Exit]),
        "{effects:?}"
    );
}

#[test]
fn a_failed_start_shows_the_screen_again() {
    let (mut rig, _) = accepted(handover(false));
    let began = rig.login.entering_since().expect("entering");
    rig.later(handover(false));
    assert_eq!(sent(&rig.login.feed(Input::Tick, rig.now)), ["start"]);
    assert_eq!(rig.login.entering_ended(), None);
    // greetd cannot start the session: today's failure, the screen is back,
    // fading in from the black it had reached.
    let effects = rig.greetd(Err(()));
    assert_eq!(sent(&effects), ["cancel"]);
    assert!(matches!(rig.phase(), Phase::Waiting { .. }));
    assert_eq!(rig.login.entering_since(), None);
    assert_eq!(rig.login.entering_ended(), Some((began, rig.now)));
}

#[test]
fn reduced_motion_hands_over_at_once() {
    let (_, effects) = accepted(handover(true));
    assert_eq!(sent(&effects), ["start"]);
}
