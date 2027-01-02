//! What the Island holds while a connectivity page shows a step instead of
//! its list (CEL-I-025): which step, which part has the keyboard, the secret
//! being typed and the plain value beside it. One [`StepState`] serves every
//! page that has steps; the Bluetooth assembly puts its own steps in it.
//!
//! # Keys
//!
//! While a step is open every key of the surface comes here first
//! ([`StepState::key`]) and goes nowhere else: no tree, no field of the
//! toolkit and no other node sees it.
//!
//! - Escape asks to go back one level.
//! - Tab and Shift-Tab walk the parts the step draws.
//! - Enter in a field presses the primary button; Enter or Space on a button
//!   presses that button. A button that is not ready asks nothing.
//! - With the keyboard in the secret field, everything else is the field's:
//!   the event is handed to the toolkit's secret field whole, which edits the
//!   buffer and wipes the text the event carried.
//! - With the keyboard in a plain field, a typed character, the input
//!   method's text, a paste and Backspace edit the plain value.
//! - Every other event that can carry typed text (a key on a button, a
//!   release, a repeat, and the input method's text or a paste in the secret
//!   field) is dropped through the same secret field, so its text is wiped
//!   and not left to a plain drop.
//!
//! # The secret
//!
//! The buffer is moved out once, by [`StepState::take_join`], and a fresh
//! empty one takes its place in the same statement. Leaving the step drops
//! the whole value; the buffer wipes itself as it goes. Nothing here writes
//! to the journal, and the two types print nothing of what was typed: the
//! source guard `celestina/tests/connectivity_secret_guard.rs` reads this
//! file.
#![forbid(unsafe_code)]

use celestina_shell::connectivity::{BtAddress, BtRow, RowId};
#[cfg(test)]
use celestina_ui::SecretFieldState;
use celestina_ui::{is_paste_chord, Secret, SecretField, SecretKey};
use celestina_wayland::InputEvent;

use super::pages::steps::{
    self, DetailParts, DeviceParts, SheetStep, StepAsk, StepFocus, StepModel,
};
use crate::{
    connectivity::{
        pairing::pin_is_sound, secret_join::MAX_HIDDEN_NAME_BYTES, state::ConnectivityState,
        HiddenName, JoinTarget, SecretJoin,
    },
    pieces::PageId,
};

const XKB_KEY_ESCAPE: u32 = 0xff1b;
const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_ISO_LEFT_TAB: u32 = 0xfe20;
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_KP_ENTER: u32 = 0xff8d;
const XKB_KEY_SPACE: u32 = 0x20;
const XKB_KEY_BACKSPACE: u32 = 0xff08;

/// The most bytes the plain value holds: a network's name is the longest
/// thing typed into it.
const MAX_TYPED_BYTES: usize = MAX_HIDDEN_NAME_BYTES;

/// What a field of a step edits.
enum FieldKind {
    /// The plain value, shown as typed.
    Plain,
    /// The secret, shown as one dot per typed character.
    Secret,
}

/// What the `n`-th field of `step` edits; `None` for a field the step does
/// not have.
fn field_kind(step: &SheetStep, n: u8) -> Option<FieldKind> {
    match (step, n) {
        (SheetStep::Password { .. }, 0) | (SheetStep::Hidden, 1) => Some(FieldKind::Secret),
        // A PIN is a code the person reads off the device: shown as typed.
        (SheetStep::Hidden | SheetStep::Pin(_), 0) => Some(FieldKind::Plain),
        _ => None,
    }
}

/// Drops an event that may carry typed text, wiping the text: the discarded
/// event goes through the toolkit's field, which zeroes what it consumes.
fn discard(ev: InputEvent) {
    let mut scratch = Secret::new();
    let _ = SecretField::new().handle(&mut scratch, ev);
}

/// What a key did to the open step.
pub(super) enum StepKey {
    /// Nothing to draw and nothing asked.
    Nothing,
    /// The step changed: it is drawn again.
    Redraw,
    /// The step asks this of the Island.
    Ask(StepAsk),
    /// A field asked for the clipboard.
    Paste,
}

/// The open step of one Island and what was typed into it.
///
/// - `page` is the page the step belongs to: the step is drawn and takes
///   keys only while that page is shown, and the Island drops it when the
///   page goes.
/// - `step` and `focus` are what the pure model reads ([`StepModel`]).
/// - `secret` and `field` are the secret field: a password, or any value
///   that must not be shown.
/// - `typed` is the plain value: the hidden network's name, or a device's
///   PIN.
/// - `settled` is set once the step needs nothing more from the Island: a
///   pairing step that was answered or that BlueZ withdrew. A pairing step
///   left unsettled is cancelled by whoever drops it.
pub(super) struct StepState {
    page: PageId,
    step: SheetStep,
    focus: StepFocus,
    secret: Secret,
    field: SecretField,
    typed: String,
    settled: bool,
    /// A paste was asked for and no key or click came since (see the cards).
    awaiting_paste: bool,
    /// Whether the device of a passkey step was listed as paired at the last
    /// look: the step ends on the change to paired, not on the state.
    paired: bool,
}

impl std::fmt::Debug for StepState {
    /// Whether something was typed, and nothing of it: neither the secret,
    /// nor the plain value, nor the row the step is about.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StepState")
            .field("page", &self.page)
            .field("focus", &self.focus)
            .field("field", &self.field.state())
            .finish_non_exhaustive()
    }
}

impl StepState {
    /// `step` of `page` with nothing typed and the keyboard on `focus`.
    pub(super) fn new(page: PageId, step: SheetStep, focus: StepFocus) -> Self {
        Self {
            page,
            step,
            focus,
            secret: Secret::new(),
            field: SecretField::new(),
            // Its final size from the start: the value never moves.
            typed: String::with_capacity(MAX_TYPED_BYTES),
            settled: false,
            awaiting_paste: false,
            paired: false,
        }
    }

    /// [`StepState::new`] with the keyboard on the first part the step
    /// draws in `state`: its first field, or a card's first button.
    pub(super) fn opened(page: PageId, step: SheetStep, state: &ConnectivityState) -> Self {
        // The back control is in no step's Tab order, so the next part
        // after it is the first.
        let mut open = Self::new(page, step, StepFocus::Back);
        open.focus = open.model(state).tab(false);
        open.paired = open.listed_paired(state);
        open
    }

    /// Whether the device of a passkey step is listed as paired in `state`.
    fn listed_paired(&self, state: &ConnectivityState) -> bool {
        match &self.step {
            SheetStep::Passkey { device, .. } => state
                .bluetooth()
                .ready()
                .and_then(|section| section.row(device))
                .is_some_and(BtRow::paired),
            _ => false,
        }
    }

    /// Looks at `state` for the end of a passkey step: whether its device
    /// went from unpaired to paired since the last look (or since the step
    /// opened). A device already paired when the step opened, as in a new
    /// pairing of it, ends the step only after it was seen unpaired.
    pub(super) fn paired_now(&mut self, state: &ConnectivityState) -> bool {
        let paired = self.listed_paired(state);
        let done = paired && !self.paired;
        self.paired = paired;
        done
    }

    pub(super) fn page(&self) -> PageId {
        self.page
    }

    pub(super) fn step(&self) -> &SheetStep {
        &self.step
    }

    pub(super) fn focus(&self) -> StepFocus {
        self.focus
    }

    /// What the secret field shows.
    #[cfg(test)]
    pub(super) fn field_state(&self) -> SecretFieldState {
        self.field.state()
    }

    /// The plain value.
    #[cfg(test)]
    pub(super) fn typed(&self) -> &str {
        &self.typed
    }

    /// The step as its views and its rules read it, with the buttons `state`
    /// gives a card.
    pub(super) fn model<'a>(&'a self, state: &ConnectivityState) -> StepModel<'a> {
        StepModel {
            step: &self.step,
            focus: self.focus,
            secret: self.field.state(),
            name: &self.typed,
            detail: DetailParts::of(state, &self.step),
            device: DeviceParts::of(state, &self.step),
        }
    }

    /// A click on the `n`-th field: the keyboard goes there. Whether the
    /// step has that field.
    pub(super) fn focus_field(&mut self, n: u8) -> bool {
        let has = field_kind(&self.step, n).is_some();
        if has {
            self.awaiting_paste = false;
            self.focus = StepFocus::Field(n);
        }
        has
    }

    /// One keyboard event while the step is open: see the module's "Keys".
    /// The event is taken by value and is spent here, whatever it was.
    pub(super) fn key(&mut self, ev: InputEvent, state: &ConnectivityState) -> StepKey {
        let field = match self.focus {
            StepFocus::Field(n) => field_kind(&self.step, n),
            _ => None,
        };
        if matches!(ev, InputEvent::Key { pressed: true, .. }) {
            self.awaiting_paste = false;
        }
        if matches!(ev, InputEvent::Paste(_)) && !std::mem::take(&mut self.awaiting_paste) {
            discard(ev);
            return StepKey::Nothing;
        }
        if field.is_some() && is_paste_chord(&ev) {
            self.awaiting_paste = true;
            discard(ev);
            return StepKey::Paste;
        }
        let keysym = match &ev {
            InputEvent::Key {
                keysym,
                pressed: true,
                ..
            } => *keysym,
            // A held key repeats only where it edits what is shown.
            InputEvent::KeyRepeat { .. } if matches!(field, Some(FieldKind::Plain)) => {
                return self.edit_plain(ev);
            }
            // A paste enters either field; the input method's text the
            // plain one only.
            InputEvent::Paste(_) if matches!(field, Some(FieldKind::Secret)) => {
                return match self.field.handle(&mut self.secret, ev) {
                    SecretKey::Edited => StepKey::Redraw,
                    _ => StepKey::Nothing,
                };
            }
            InputEvent::CommitText(_) | InputEvent::Paste(_)
                if matches!(field, Some(FieldKind::Plain)) =>
            {
                return self.edit_plain(ev);
            }
            _ => {
                discard(ev);
                return StepKey::Nothing;
            }
        };
        let backwards = keysym == XKB_KEY_ISO_LEFT_TAB
            || matches!(&ev, InputEvent::Key { modifiers, .. } if modifiers.shift);
        let enter = matches!(keysym, XKB_KEY_RETURN | XKB_KEY_KP_ENTER);
        match (keysym, field) {
            (XKB_KEY_ESCAPE, _) => {
                discard(ev);
                StepKey::Ask(StepAsk::Back)
            }
            (XKB_KEY_TAB | XKB_KEY_ISO_LEFT_TAB, _) => {
                discard(ev);
                self.focus = self.model(state).tab(backwards);
                StepKey::Redraw
            }
            // Enter in a field presses the button that acts.
            (_, Some(_)) if enter => {
                discard(ev);
                self.ask(state, steps::primary_key())
            }
            (_, Some(FieldKind::Secret)) => match self.field.handle(&mut self.secret, ev) {
                SecretKey::Edited => StepKey::Redraw,
                SecretKey::Submit | SecretKey::Cancel | SecretKey::Refused | SecretKey::Ignored => {
                    StepKey::Nothing
                }
            },
            (_, Some(FieldKind::Plain)) => self.edit_plain(ev),
            (_, None) => {
                discard(ev);
                if enter || keysym == XKB_KEY_SPACE {
                    self.ask(state, steps::focus_key(self.focus))
                } else {
                    StepKey::Nothing
                }
            }
        }
    }

    /// What the step asks when its node `key` is used.
    fn ask(&self, state: &ConnectivityState, key: celestina_ui::Key) -> StepKey {
        steps::ask_for(&self.model(state), key).map_or(StepKey::Nothing, StepKey::Ask)
    }

    /// A key or a text in the plain field: Backspace removes the last
    /// character, a typed, committed or pasted text is added whole or not at
    /// all. The plain value is no secret, so the event's text is used as it
    /// is.
    fn edit_plain(&mut self, ev: InputEvent) -> StepKey {
        let (keysym, utf8, modifiers) = match ev {
            InputEvent::CommitText(text) | InputEvent::Paste(text) => {
                return self.push_plain(&text);
            }
            InputEvent::Key {
                keysym,
                utf8,
                modifiers,
                ..
            }
            | InputEvent::KeyRepeat {
                keysym,
                utf8,
                modifiers,
                ..
            } => (keysym, utf8, modifiers),
            other => {
                discard(other);
                return StepKey::Nothing;
            }
        };
        if modifiers.ctrl || modifiers.alt || modifiers.logo {
            return StepKey::Nothing;
        }
        if keysym == XKB_KEY_BACKSPACE {
            return match self.typed.pop() {
                Some(_) => StepKey::Redraw,
                None => StepKey::Nothing,
            };
        }
        match utf8 {
            Some(text) => self.push_plain(&text),
            None => StepKey::Nothing,
        }
    }

    /// Adds `text` to the plain value: whole, or not at all when it is
    /// empty, has a control character or would pass [`MAX_TYPED_BYTES`].
    fn push_plain(&mut self, text: &str) -> StepKey {
        let fits = self.typed.len() + text.len() <= MAX_TYPED_BYTES;
        if text.is_empty() || text.chars().any(char::is_control) || !fits {
            return StepKey::Nothing;
        }
        self.typed.push_str(text);
        StepKey::Redraw
    }

    /// The join the step sends, with the secret moved out of this value: the
    /// password step's row and its secret; the hidden step's name with its
    /// secret, or with none when nothing was typed there (an open network).
    /// `None` when the step has nothing to send, and then nothing moved.
    ///
    /// The field is empty from here on: the one move of the secret leaves a
    /// fresh buffer behind.
    pub(super) fn take_join(&mut self) -> Option<(JoinTarget, Option<Secret>)> {
        let target = match &self.step {
            SheetStep::Password { row, .. } if !self.secret.is_empty() => {
                JoinTarget::Row(row.clone())
            }
            SheetStep::Hidden => JoinTarget::Hidden(HiddenName::new(&self.typed)?),
            _ => return None,
        };
        let secret = std::mem::replace(&mut self.secret, Secret::new());
        self.field = SecretField::new();
        Some((target, (!secret.is_empty()).then_some(secret)))
    }

    /// The PIN typed, moved out, when the step is a PIN step and the agent
    /// would take it (`pin_is_sound`). `None` otherwise, and then nothing
    /// moved.
    pub(super) fn take_pin(&mut self) -> Option<String> {
        (matches!(self.step, SheetStep::Pin(_)) && pin_is_sound(&self.typed))
            .then(|| std::mem::take(&mut self.typed))
    }

    /// The device of a Bluetooth step.
    pub(super) fn device(&self) -> Option<&BtAddress> {
        self.step.device()
    }

    /// The device a pairing question is about; `None` for any other step.
    pub(super) fn pairing_device(&self) -> Option<&BtAddress> {
        self.step.pairing_device()
    }

    /// The pairing step needs no more from the Island: it was answered, or
    /// BlueZ withdrew it.
    pub(super) fn settle(&mut self) {
        self.settled = true;
    }

    /// Whether [`StepState::settle`] was called.
    pub(super) fn is_settled(&self) -> bool {
        self.settled
    }

    /// The network row the step is about, if it is about one.
    pub(super) fn row(&self) -> Option<&RowId> {
        match &self.step {
            SheetStep::Password { row, .. } | SheetStep::NetDetail(row) => Some(row),
            _ => None,
        }
    }

    /// Leaving the step: the secret is wiped and the plain value emptied
    /// now, before the value itself is dropped.
    pub(super) fn wipe(&mut self) {
        self.secret.clear();
        self.field = SecretField::new();
        self.typed.clear();
    }
}

/// A join with its secret on its way from the Island to the app, as
/// `IslandAction::SecretJoin` carries it. It can be neither copied nor read:
/// the app takes the join out once and hands it to the network lane.
pub struct CarriedJoin(SecretJoin);

impl CarriedJoin {
    pub(super) fn new(target: JoinTarget, secret: Option<Secret>) -> Self {
        Self(SecretJoin::new(target, secret))
    }

    /// The join, for `connectivity::forward_secret`.
    #[must_use]
    pub fn into_join(self) -> SecretJoin {
        self.0
    }
}

impl std::fmt::Debug for CarriedJoin {
    /// Two dots: nothing of the join is printed, so the action that
    /// carries it prints as `SecretJoin(..)`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("..")
    }
}

impl PartialEq for CarriedJoin {
    /// Never equal, not even to itself: nothing of a join is compared.
    fn eq(&self, _: &Self) -> bool {
        false
    }
}
