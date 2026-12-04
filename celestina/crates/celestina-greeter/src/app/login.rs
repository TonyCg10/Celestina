//! The login screen without a compositor: the machine, the password field,
//! the keyboard focus and the outputs, and what each key, press and loss of
//! focus does to them (greeter design §5.3, §5.6 "Keyboard", §6 item 9).
//!
//! Everything here runs on the loop's thread and touches no socket, bus or
//! surface: an input goes in, the machine's actions are carried out in order
//! (the field is wiped here, at once), and what is left for the outside comes
//! back as [`Effect`]s. The Wayland app is the thin layer that turns events
//! into these calls and effects into sends.
//!
//! Three rules hold the password:
//!
//! * A key reaches the field only while the machine is idle and lit. In any
//!   other phase the event is wiped unread.
//! * The field is wiped the moment the machine says so, when the keyboard
//!   leaves, and when the card's output goes away or changes.
//! * `Input::FieldEdited` is fed only for an edit the user made, never as an
//!   echo of a wipe.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_greetd::machine::{Action, Config, Input, Machine, Phase, Power, PowerCan, Scene};
use celestina_greetd::sessions::Session;
use celestina_greetd::users::Account;
use celestina_ui::{Secret, SecretField, SecretFieldState, SecretKey};
use celestina_wayland::{InputEvent, OutputId};

use super::outputs::{Change, Outputs, Screen};
use crate::greetd::{command_for, Command};
use crate::view::{tab_order, ClockText, Hit, ScreenModel};

const XKB_KEY_SPACE: u32 = 0x20;
const XKB_KEY_ISO_LEFT_TAB: u32 = 0xfe20;
const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_ESCAPE: u32 = 0xff1b;
const XKB_KEY_KP_ENTER: u32 = 0xff8d;

/// Pointer motion counts as activity at most this often.
pub const MOTION_EVERY: Duration = Duration::from_millis(250);

/// The most rounds one input may take: its own, and the one that tells the
/// machine a secret could not be encoded.
const ROUNDS: usize = 3;

/// What an input leaves for the outside to do, in order.
pub enum Effect {
    /// Send this to greetd's worker.
    Greetd(Command),
    /// Ask logind's worker for this.
    Power(Power),
    /// Write the remembered user.
    Remember(String),
    /// Feed `Input::Tick` at this instant; replaces the one asked for before.
    WakeAt(Instant),
    /// Leave the loop; the process ends with success.
    Exit,
}

impl std::fmt::Debug for Effect {
    /// The kind only: a command may carry the password's frame.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Effect::Greetd(_) => "Greetd",
            Effect::Power(_) => "Power",
            Effect::Remember(_) => "Remember",
            Effect::WakeAt(_) => "WakeAt",
            Effect::Exit => "Exit",
        })
    }
}

/// What a frame is drawn from, so two of them tell whether anything a person
/// sees changed. No secret is in it: the field is its dot count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub scene: Scene,
    pub field: SecretFieldState,
    pub focus: Option<Hit>,
    pub primary: Option<OutputId>,
}

impl Shown {
    /// Whether every output is black.
    #[must_use]
    pub fn dimmed(&self) -> bool {
        matches!(self.scene.phase, Phase::Dimmed)
    }
}

/// Wipes the text `ev` may carry (a key's, the input method's, the
/// clipboard's) without anyone reading it: the field's own handling, into a
/// scratch buffer that is wiped as it is dropped.
pub fn discard(ev: InputEvent) {
    let mut scratch = Secret::new();
    let _ = SecretField::new().handle(&mut scratch, ev);
}

/// The control Tab moves to from `focus` over `order`. No focus stands for
/// the field when the field is drawn (typing goes there), and for "before the
/// first control" when it is not.
fn step(order: &[Hit], focus: Option<Hit>, backwards: bool) -> Option<Hit> {
    let count = order.len();
    let current = focus
        .or_else(|| order.first().copied().filter(|hit| *hit == Hit::Field))
        .and_then(|focus| order.iter().position(|hit| *hit == focus));
    let next = match (current, backwards) {
        (Some(index), false) => (index + 1) % count.max(1),
        (Some(index), true) => (index + count.saturating_sub(1)) % count.max(1),
        (None, false) => 0,
        (None, true) => count.saturating_sub(1),
    };
    order.get(next).copied()
}

/// The login screen's state.
pub struct Login {
    machine: Machine,
    secret: Secret,
    field: SecretField,
    /// The control with the focus ring; `None` is the plain typing state.
    focus: Option<Hit>,
    accounts: Vec<Account>,
    sessions: Vec<Session>,
    can: PowerCan,
    outputs: Outputs,
    /// Caps Lock as the last key event reported it.
    caps: bool,
    /// When pointer motion last counted as activity.
    last_motion: Option<Instant>,
    /// When the phase first became `Entering`; `None` in any other phase.
    entering_since: Option<Instant>,
    /// When the last `Entering` began and when it ended without a session.
    entering_ended: Option<(Instant, Instant)>,
    /// How long the session's start waits after greetd accepted the login,
    /// so the screen is black before the session takes it.
    handover: Duration,
    /// The session's start, held until this instant.
    held: Option<(Command, Instant)>,
    /// The last wake the machine asked for, which a held start may have
    /// moved earlier: asked for again once the start leaves.
    machine_wake: Option<Instant>,
}

impl std::fmt::Debug for Login {
    /// Nothing of the field but whether it has text.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Login")
            .field("focus", &self.focus)
            .field("field_has_text", &self.field_has_text())
            .field("primary", &self.outputs.primary())
            .finish_non_exhaustive()
    }
}

impl Login {
    /// A screen at rest: an empty field, no focus ring, no output yet. The
    /// session's start waits `handover` after greetd accepted the login.
    #[must_use]
    pub fn new(config: Config, now: Instant, handover: Duration) -> Login {
        Login {
            accounts: config.accounts.clone(),
            sessions: config.sessions.clone(),
            can: config.can,
            machine: Machine::new(config, now),
            secret: Secret::new(),
            field: SecretField::new(),
            focus: None,
            outputs: Outputs::default(),
            caps: false,
            last_motion: None,
            entering_since: None,
            entering_ended: None,
            handover,
            held: None,
            machine_wake: None,
        }
    }

    /// The first wake the machine wants (the dimming). A tick is not
    /// activity, so the minute of idleness counts from `new`.
    pub fn start(&mut self, now: Instant) -> Vec<Effect> {
        self.feed(Input::Tick, now)
    }

    /// What the machine shows at `now`.
    #[must_use]
    pub fn scene(&self, now: Instant) -> Scene {
        self.machine.scene(now)
    }

    /// When the phase first became `Entering`, while it is.
    #[must_use]
    pub fn entering_since(&self) -> Option<Instant> {
        self.entering_since
    }

    /// When the last `Entering` began and when it ended: greetd could not
    /// start the session. `None` while it lasts, and before any.
    #[must_use]
    pub fn entering_ended(&self) -> Option<(Instant, Instant)> {
        self.entering_ended
    }

    /// Whether the field has text. Never the text, never its length.
    #[must_use]
    pub fn field_has_text(&self) -> bool {
        !self.secret.is_empty()
    }

    /// What the field shows: empty, or one dot per character up to the cap.
    #[must_use]
    pub fn field_state(&self) -> SecretFieldState {
        SecretFieldState::of(&self.secret)
    }

    /// The control with the focus ring.
    #[must_use]
    pub fn focus(&self) -> Option<Hit> {
        self.focus
    }

    /// The output with the card.
    #[must_use]
    pub fn primary(&self) -> Option<OutputId> {
        self.outputs.primary()
    }

    /// How many accounts the view may have drawn a capsule for.
    #[must_use]
    pub fn accounts(&self) -> usize {
        self.accounts.len()
    }

    /// Everything a frame is drawn from, to compare before and after.
    #[must_use]
    pub fn shown(&self, now: Instant) -> Shown {
        Shown {
            scene: self.scene(now),
            field: self.field_state(),
            focus: self.focus,
            primary: self.primary(),
        }
    }

    /// The view's model at `now`.
    #[must_use]
    pub fn model<'a>(
        &'a self,
        clock: Option<&'a ClockText>,
        reduced_motion: bool,
        now: Instant,
        card_lift: f32,
    ) -> ScreenModel<'a> {
        ScreenModel {
            accounts: &self.accounts,
            sessions: &self.sessions,
            can: self.can,
            clock,
            field: self.field_state(),
            focus: self.focus,
            reduced_motion,
            now,
            card_lift,
        }
    }

    /// The controls Tab walks at `now`, in order.
    fn order(&self, scene: &Scene, now: Instant) -> Vec<Hit> {
        tab_order(scene, &self.model(None, true, now, 0.0))
    }

    /// Gives `input` to the machine and carries its actions out in order:
    /// the field is wiped here, what reaches greetd is built here from the
    /// field as it is at that moment, and the rest comes back.
    pub fn feed(&mut self, input: Input, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        let mut next = Some(input);
        for _ in 0..ROUNDS {
            let Some(input) = next.take() else {
                break;
            };
            for action in self.machine.handle(input, now) {
                match action {
                    Action::ClearField => self.secret.clear(),
                    Action::RememberUser(name) => effects.push(Effect::Remember(name)),
                    Action::Power(power) => effects.push(Effect::Power(power)),
                    Action::WakeAt(at) => {
                        self.machine_wake = Some(at);
                        effects.push(Effect::WakeAt(at));
                    }
                    Action::Exit => {
                        // The machine wiped it on greetd's `success`; once
                        // more costs nothing.
                        self.secret.clear();
                        effects.push(Effect::Exit);
                    }
                    greetd => match command_for(&greetd, &self.secret) {
                        // The session starts once the screen is black.
                        Some(Ok(command @ Command::Start { .. })) if !self.handover.is_zero() => {
                            self.held = Some((command, now + self.handover));
                        }
                        Some(Ok(command)) => effects.push(Effect::Greetd(command)),
                        // The field cannot be sent (it is empty): the
                        // machine hears that the attempt failed, and cancels.
                        Some(Err(_)) => next = Some(Input::Greetd(Err(()))),
                        None => {}
                    },
                }
            }
        }
        if matches!(self.scene(now).phase, Phase::Entering) {
            self.entering_since.get_or_insert(now);
            self.entering_ended = None;
        } else {
            if let Some(began) = self.entering_since.take() {
                self.entering_ended = Some((began, now));
            }
            self.held = None;
        }
        self.hand_over(now, &mut effects);
        // A control that is no longer drawn cannot keep the ring.
        if let Some(focus) = self.focus {
            let scene = self.scene(now);
            if !self.order(&scene, now).contains(&focus) {
                self.focus = None;
            }
        }
        effects
    }

    /// Sends the held start once its instant came; until then, no wake the
    /// machine asks for passes that instant, and one is asked for when the
    /// machine asked for none.
    fn hand_over(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        let Some((_, at)) = &self.held else {
            return;
        };
        let at = *at;
        if now >= at {
            if let Some((command, _)) = self.held.take() {
                effects.push(Effect::Greetd(command));
            }
            // The machine's own wake (greetd's deadline) comes back.
            if let Some(wake) = self.machine_wake.filter(|wake| *wake > now) {
                effects.push(Effect::WakeAt(wake));
            }
            return;
        }
        let mut woken = false;
        for effect in effects.iter_mut() {
            if let Effect::WakeAt(wake) = effect {
                *wake = (*wake).min(at);
                woken = true;
            }
        }
        if !woken {
            effects.push(Effect::WakeAt(at));
        }
    }

    /// A key event on the card's surface. Every press counts as activity; a
    /// press on a black screen only lights it and types nothing.
    pub fn key(&mut self, ev: InputEvent, now: Instant) -> Vec<Effect> {
        let InputEvent::Key {
            keysym,
            modifiers,
            pressed,
            ..
        } = &ev
        else {
            // A held key's repeat: a password never repeats.
            discard(ev);
            return Vec::new();
        };
        let (keysym, modifiers, pressed) = (*keysym, *modifiers, *pressed);
        let mut effects = Vec::new();
        if modifiers.caps_lock != self.caps {
            self.caps = modifiers.caps_lock;
            effects.extend(self.feed(Input::CapsLock(self.caps), now));
        }
        if !pressed {
            discard(ev);
            return effects;
        }
        let scene = self.scene(now);
        if matches!(scene.phase, Phase::Dimmed) {
            discard(ev);
            effects.extend(self.feed(Input::Activity, now));
            return effects;
        }
        let activates = matches!(keysym, XKB_KEY_RETURN | XKB_KEY_KP_ENTER | XKB_KEY_SPACE);
        let button = self.focus.filter(|hit| *hit != Hit::Field);
        let input = match keysym {
            XKB_KEY_ESCAPE => {
                discard(ev);
                Input::Escape
            }
            XKB_KEY_TAB | XKB_KEY_ISO_LEFT_TAB => {
                discard(ev);
                let backwards = keysym == XKB_KEY_ISO_LEFT_TAB || modifiers.shift;
                self.focus = step(&self.order(&scene, now), self.focus, backwards);
                // Walking away from an armed power button leaves it.
                Input::Navigate
            }
            _ if activates && button.is_some() => {
                discard(ev);
                button.map_or(Input::Activity, |hit| self.activation(hit))
            }
            // The field refuses input while greetd checks, during a wait,
            // while the session starts and on the fatal screen.
            _ if !matches!(scene.phase, Phase::Idle) => {
                discard(ev);
                Input::Activity
            }
            XKB_KEY_RETURN | XKB_KEY_KP_ENTER if self.secret.is_empty() => {
                discard(ev);
                Input::Submit { empty: true }
            }
            _ => match self.field.handle(&mut self.secret, ev) {
                SecretKey::Submit => Input::Submit { empty: false },
                SecretKey::Edited => {
                    // Typing is the field's: the ring leaves the button.
                    self.focus = None;
                    Input::FieldEdited
                }
                SecretKey::Cancel => Input::Escape,
                SecretKey::Refused | SecretKey::Ignored => Input::Activity,
            },
        };
        effects.extend(self.feed(input, now));
        effects
    }

    /// What Space or Enter on the focused control, or a click on it, asks of
    /// the machine.
    fn activation(&self, hit: Hit) -> Input {
        match hit {
            Hit::Field => Input::Activity,
            Hit::Enter => Input::Submit {
                empty: self.secret.is_empty(),
            },
            Hit::User(index) => Input::SelectUser(index),
            Hit::Session => Input::CycleSession,
            Hit::Power(power) => Input::PressPower(power),
        }
    }

    /// A click on `hit`. The pointer shows no focus ring.
    pub fn press(&mut self, hit: Hit, now: Instant) -> Vec<Effect> {
        self.focus = None;
        let input = self.activation(hit);
        self.feed(input, now)
    }

    /// A pointer press that hit no control: activity, nothing else.
    pub fn pressed_nothing(&mut self, now: Instant) -> Vec<Effect> {
        self.last_motion = Some(now);
        self.feed(Input::Activity, now)
    }

    /// The pointer moved or scrolled: activity, at most once per
    /// [`MOTION_EVERY`].
    pub fn pointer_moved(&mut self, now: Instant) -> Vec<Effect> {
        let recent = self
            .last_motion
            .is_some_and(|last| now.saturating_duration_since(last) < MOTION_EVERY);
        if recent {
            return Vec::new();
        }
        self.last_motion = Some(now);
        self.feed(Input::Activity, now)
    }

    /// The keyboard entered the card's surface.
    pub fn keyboard_entered(&mut self, ev: InputEvent) {
        let _ = self.field.handle(&mut self.secret, ev);
    }

    /// The keyboard left the card's surface: the field is wiped now, and the
    /// machine hears it (an attempt whose secret was not sent yet is
    /// cancelled instead of answered with an empty field).
    pub fn keyboard_left(&mut self, now: Instant) -> Vec<Effect> {
        let _ = self.field.handle(&mut self.secret, InputEvent::FocusLost);
        self.secret.clear();
        self.feed(Input::FocusLost, now)
    }

    /// An output appeared or changed. If the card thereby leaves the output
    /// it was on, the field is wiped as for a lost keyboard.
    pub fn output_changed(&mut self, screen: Screen, now: Instant) -> (Change, Vec<Effect>) {
        let change = self.outputs.upsert(screen);
        (change, self.card_moved(change, now))
    }

    /// An output went away. If it held the card, the card moves to the next
    /// primary output and the field is wiped.
    pub fn output_removed(&mut self, id: OutputId, now: Instant) -> (Change, Vec<Effect>) {
        let change = self.outputs.remove(id);
        (change, self.card_moved(change, now))
    }

    fn card_moved(&mut self, change: Change, now: Instant) -> Vec<Effect> {
        if change.left() {
            self.keyboard_left(now)
        } else {
            Vec::new()
        }
    }

    /// A frame is about to be drawn: if the screen is due to be black and
    /// the timer's tick has not arrived yet, the machine is told now, so no
    /// frame is ever drawn black over a field that still has text.
    pub fn before_frame(&mut self, now: Instant) -> Vec<Effect> {
        if self.field_has_text() && matches!(self.scene(now).phase, Phase::Dimmed) {
            self.feed(Input::Tick, now)
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests;
