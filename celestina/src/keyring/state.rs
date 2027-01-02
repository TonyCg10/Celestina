//! The loop's state of the keyring prompt (CEL-I-047): the one card, its
//! surfaces, the keyboard proof, the guard and loss rules, and the card's
//! input. The rules are polkit's (`crate::polkit::state`), whose surfaces,
//! key filters and deadlines this state shares; what differs is what the card
//! asks and where its answer goes:
//!
//! - **Waits, never refuses.** A `Show` that cannot be shown now (the session
//!   is locked, polkit's card holds the keyboard, no output is known) is kept
//!   and shown later. A card up when the session locks is taken down without
//!   an answer, wiped, and shown again after the unlock.
//! - **No key from before the enter**, none inside the guard window, none
//!   while the keyboard is away; **loss wipes** both fields at once, and the
//!   prompt is answered `Cancel` if the keyboard does not return inside the
//!   grace.
//! - **The password is moved.** Submit moves the first field's [`Secret`]
//!   into [`Reply::Password`]; the second field is wiped. The card keeps
//!   nothing it was told.
//! - **A retry is the same card.** A `Show` for the session whose card is up
//!   (the daemon asks again after a wrong password) wipes the fields and
//!   starts the guard window again on the same surfaces.
//! - **Escape answers.** `Cancel` while asking, `Dismiss` while the daemon
//!   checks; a click outside the card does nothing.
//!
//! Nothing here blocks. A call that ends the card but cannot destroy a
//! surface (an input, a tick or a frame) only marks the surfaces for
//! [`KeyringState::settle`].

use std::time::{Duration, Instant};

use celestina_app::SurfaceLook;
use celestina_paint::{Painter, Theme};
use celestina_shell::keyring::prompter::{Event, PromptKind, PromptText, SessionId};
use celestina_shell::polkit::{Moment, PromptClock, REGRAB_GAP};
use celestina_ui::{is_paste_chord, Secret, SecretField, SecretKey, UiEvent};
use celestina_wayland::{
    FrameCx, InputEvent, KeyboardInteractivity, OutputId, OutputInfo, SurfaceId,
};

use super::view::{self, CardModel, Focus, Phase};
use super::{KeyringPort, NoPort, NAMESPACE};
use crate::polkit::dumpable::DumpableWindow;
use crate::polkit::state::{
    discard, layer, newer, Ctx, InputOutcome, Known, Surf, MAP_TIMEOUT, XKB_KEY_ESCAPE,
    XKB_KEY_ISO_LEFT_TAB, XKB_KEY_KP_ENTER, XKB_KEY_RETURN, XKB_KEY_SPACE, XKB_KEY_TAB,
};
use crate::polkit::PromptHost;
use crate::providers::keyring::Reply;
use crate::providers::Reaper;

/// A prompt the daemon asked for that is not on screen.
struct Shown {
    session: SessionId,
    kind: PromptKind,
    text: PromptText,
}

/// The card that is up: its surfaces (the card is always `surfaces[0]`) and
/// everything typed into it.
struct Card {
    /// A paste was asked for and no key or click came since: one that
    /// arrives later than that is dropped, not typed somewhere else.
    awaiting_paste: bool,
    session: SessionId,
    kind: PromptKind,
    text: PromptText,
    surfaces: Vec<Surf>,
    clock: PromptClock,
    shown_at: Instant,
    /// The card's first commit after the compositor's configure.
    committed: bool,
    /// The serial of the card's `wl_keyboard.enter`.
    enter_serial: Option<u32>,
    /// Whether the pointer's last press came while the card took answers:
    /// a click acts on its release, and the press decides.
    press_open: bool,
    secret1: Secret,
    secret2: Secret,
    field1: SecretField,
    field2: SecretField,
    chosen: bool,
    focus: Focus,
    phase: Phase,
}

/// Where the keyboard starts: the password field, or the continue control of
/// a confirmation.
fn first_focus(kind: PromptKind) -> Focus {
    match kind {
        PromptKind::Password => Focus::Field1,
        PromptKind::Confirm => Focus::Continue,
    }
}

impl Card {
    fn model(&self) -> CardModel<'_> {
        CardModel {
            kind: self.kind,
            text: &self.text,
            field1: self.field1.state(),
            field2: self.field2.state(),
            same: self.secret1.same_as(&self.secret2),
            chosen: self.chosen,
            focus: self.focus,
            phase: self.phase,
        }
    }

    fn card(&self) -> Option<&Surf> {
        self.surfaces.first()
    }

    fn mark_stale(&mut self) {
        for surface in &mut self.surfaces {
            surface.stale = true;
        }
    }

    /// Wipes both fields.
    fn wipe(&mut self) {
        self.secret1.clear();
        self.secret2.clear();
        self.field1 = SecretField::new();
        self.field2 = SecretField::new();
        self.mark_stale();
    }

    /// The answer that ends the card unanswered.
    fn refusal(&self) -> Reply {
        match self.phase {
            Phase::Asking => Reply::Cancel,
            Phase::Checking => Reply::Dismiss,
        }
    }

    fn toggle(&mut self) {
        if self.phase == Phase::Asking && self.text.choice_offered {
            self.chosen = !self.chosen;
            self.mark_stale();
        }
    }

    /// The answer, if the card is ready: the password is moved out of the
    /// first field, the second is wiped, and the card checks.
    fn submit(&mut self) -> Option<(SessionId, Reply)> {
        if !self.model().ready() {
            return None;
        }
        let choice = self.text.choice_offered.then_some(self.chosen);
        let reply = match self.kind {
            PromptKind::Password => {
                // The one move of the password: the card is left with a
                // fresh, empty buffer and the old one is the reply's.
                let secret = std::mem::replace(&mut self.secret1, Secret::new());
                self.secret2.clear();
                self.field1 = SecretField::new();
                self.field2 = SecretField::new();
                Reply::Password { secret, choice }
            }
            PromptKind::Confirm => Reply::Confirm { choice },
        };
        self.phase = Phase::Checking;
        self.mark_stale();
        Some((self.session, reply))
    }
}

/// What a key or a click asks the state to do after the borrow of the card
/// ends.
enum Act {
    None,
    Submit,
    End,
}

/// What the loop keeps of the keyring prompt.
pub struct KeyringState {
    port: Box<dyn KeyringPort>,
    origin: Instant,
    theme: Theme,
    reduced: bool,
    /// The session is locked: nothing is mapped while it is.
    locked: bool,
    outputs: Vec<Known>,
    active: Option<Card>,
    /// The prompt waiting to be shown.
    pending: Option<Shown>,
    /// Surfaces of a retired card, destroyed by [`KeyringState::settle`].
    garbage: Vec<SurfaceId>,
    /// When a waiting prompt looks again for a moment to be shown.
    retry_at: Option<Instant>,
    /// Open while a card is up.
    dumpable: DumpableWindow,
}

impl std::fmt::Debug for KeyringState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyringState")
            .field("active", &self.active.as_ref().map(|c| c.session))
            .field("pending", &self.pending.as_ref().map(|p| p.session))
            .field("garbage", &self.garbage.len())
            .finish_non_exhaustive()
    }
}

impl KeyringState {
    /// The state over `port`; every moment it is given is measured from
    /// `origin`.
    #[must_use]
    pub fn new(
        port: Box<dyn KeyringPort>,
        origin: Instant,
        theme: Theme,
        reduced: bool,
    ) -> KeyringState {
        KeyringState {
            port,
            origin,
            theme,
            reduced,
            locked: false,
            outputs: Vec::new(),
            active: None,
            pending: None,
            garbage: Vec::new(),
            retry_at: None,
            dumpable: DumpableWindow::inert(),
        }
    }

    /// Takes the window the process's dumpable flag is toggled through while
    /// a card is up. The state starts with an inert one.
    pub fn set_dumpable(&mut self, window: DumpableWindow) {
        self.dumpable = window;
    }

    /// Gives the port up to a reaper without waiting for it, leaving this
    /// state with one that answers nothing. Call it after
    /// [`KeyringState::shut_down`].
    #[must_use]
    pub fn hand_off_port(&mut self) -> Reaper {
        std::mem::replace(&mut self.port, Box::new(NoPort)).retire()
    }

    fn moment(&self, at: Instant) -> Moment {
        at.saturating_duration_since(self.origin)
    }

    /// The theme and motion preference in force.
    pub fn set_appearance(&mut self, theme: Theme, reduced: bool) {
        self.theme = theme;
        self.reduced = reduced;
        if let Some(card) = self.active.as_mut() {
            card.mark_stale();
        }
    }

    /// Whether the card holds, or until [`KeyringState::settle`] still has,
    /// a surface that asks for the keyboard.
    #[must_use]
    pub fn keyboard_claimed(&self) -> bool {
        self.active.is_some() || !self.garbage.is_empty()
    }

    /// Whether `surface` is one of the prompt's, live or about to be
    /// destroyed.
    #[must_use]
    pub fn owns(&self, surface: SurfaceId) -> bool {
        self.garbage.contains(&surface)
            || self
                .active
                .as_ref()
                .is_some_and(|c| c.surfaces.iter().any(|s| s.id == surface))
    }

    /// The card's surface while a card is up.
    #[must_use]
    pub fn card_surface(&self) -> Option<SurfaceId> {
        self.active.as_ref()?.card().map(|s| s.id)
    }

    /// The locked state. A card up when the session locks is taken down
    /// without an answer, wiped, and its prompt waits for the unlock.
    pub fn set_locked(&mut self, locked: bool, ctx: &Ctx<'_>, host: &mut dyn PromptHost) {
        if self.locked == locked {
            return;
        }
        self.locked = locked;
        if locked {
            if let Some(shown) = self.retire() {
                self.pending = Some(shown);
            }
            self.retry_at = None;
            for surface in self.garbage.drain(..) {
                host.destroy_surface(surface);
            }
        } else {
            self.settle(ctx, host);
        }
    }

    /// An output appeared: a place a card can go, and a card that is up dims
    /// it too.
    pub fn output_added(&mut self, info: &OutputInfo, host: &mut dyn PromptHost) {
        match self.outputs.iter_mut().find(|known| known.id == info.id) {
            Some(known) => known.name.clone_from(&info.name),
            None => self.outputs.push(Known {
                id: info.id,
                name: info.name.clone(),
            }),
        }
        let (theme, reduced) = (self.theme.clone(), self.reduced);
        let Some(card) = self.active.as_mut() else {
            return;
        };
        if card.surfaces.iter().any(|s| s.output == info.id) {
            return;
        }
        match host.create_surface(layer(NAMESPACE, info.id, KeyboardInteractivity::None)) {
            Ok(id) => card.surfaces.push(Surf::new(id, info.id, &theme, reduced)),
            Err(err) => {
                tracing::warn!(output = info.id.0, %err, "keyring: no dim on the new output");
            }
        }
    }

    /// An output went away, its surfaces with it. The card on it ends
    /// unanswered; a dim on it is forgotten.
    pub fn output_removed(&mut self, id: OutputId, _now: Instant) {
        self.outputs.retain(|known| known.id != id);
        let Some(card) = self.active.as_mut() else {
            return;
        };
        let card_gone = card.card().is_some_and(|s| s.output == id);
        // The runtime destroyed them: they are not the garbage's to destroy.
        card.surfaces.retain(|s| s.output != id);
        if card_gone {
            tracing::warn!("keyring: the card's output went away");
            self.refuse();
        }
    }

    /// What the prompter told the loop.
    pub fn on_event(&mut self, ev: Event, ctx: &Ctx<'_>, host: &mut dyn PromptHost) {
        match ev {
            Event::Show {
                session,
                kind,
                text,
            } => {
                let now = self.moment(ctx.now);
                match self.active.as_mut() {
                    Some(card) if card.session == session => {
                        // A retry: the same card, wiped, with the guard
                        // window again.
                        card.kind = kind;
                        card.chosen = text.choice_chosen;
                        card.text = text;
                        card.wipe();
                        card.phase = Phase::Asking;
                        card.focus = first_focus(kind);
                        if card.clock.has_keyboard() {
                            let mut clock = PromptClock::new(now);
                            clock.committed(now);
                            clock.keyboard_entered(now);
                            card.clock = clock;
                        }
                        if let Some(surface) = card.card() {
                            host.request_redraw(surface.id);
                        }
                    }
                    _ => {
                        // Another session's card is stale: the prompter shows
                        // one session at a time.
                        let _ = self.retire();
                        self.pending = Some(Shown {
                            session,
                            kind,
                            text,
                        });
                    }
                }
            }
            Event::Hide { session } => {
                if self.active.as_ref().is_some_and(|c| c.session == session) {
                    let _ = self.retire();
                }
                if self.pending.as_ref().is_some_and(|p| p.session == session) {
                    self.pending = None;
                }
            }
        }
        self.settle(ctx, host);
    }

    /// Looks at the deadlines at `now`: a card whose keyboard proof, loss
    /// grace, idle cap or first commit is due is answered and taken down.
    pub fn tick(&mut self, now: Instant) {
        let moment = self.moment(now);
        let Some(card) = self.active.as_ref() else {
            return;
        };
        let unmapped = !card.committed && now >= card.shown_at + MAP_TIMEOUT;
        let due = card.clock.due(moment);
        if due.is_some() || unmapped {
            tracing::warn!(ending = ?due, unmapped, "keyring: the prompt ended unanswered");
            self.refuse();
        }
    }

    /// Whether [`KeyringState::settle`] has work: surfaces to destroy, or a
    /// waiting prompt whose moment to look again has come.
    #[must_use]
    pub fn needs_settle(&self, now: Instant) -> bool {
        !self.garbage.is_empty()
            || (self.active.is_none()
                && self.pending.is_some()
                && self.retry_at.is_some_and(|at| now >= at))
    }

    /// Destroys a retired card's surfaces and shows the waiting prompt, if
    /// it may be shown now.
    pub fn settle(&mut self, ctx: &Ctx<'_>, host: &mut dyn PromptHost) {
        self.tick(ctx.now);
        for surface in self.garbage.drain(..) {
            host.destroy_surface(surface);
        }
        self.pump(ctx, host);
    }

    /// How long until something here can change on its own, for the app's
    /// timer; `None` when nothing is pending.
    #[must_use]
    pub fn next_wake(&self, now: Instant) -> Option<Duration> {
        let floor = Duration::from_millis(1);
        match self.active.as_ref() {
            Some(card) => {
                let moment = self.moment(now);
                let clock = card
                    .clock
                    .next_deadline(moment)
                    .map(|at| at.saturating_sub(moment));
                let map = (!card.committed)
                    .then(|| (card.shown_at + MAP_TIMEOUT).saturating_duration_since(now));
                [clock, map].into_iter().flatten().min()
            }
            None => self
                .retry_at
                .filter(|_| self.pending.is_some())
                .map(|at| at.saturating_duration_since(now)),
        }
        .map(|wait| wait.max(floor))
    }

    /// Shows the waiting prompt when nothing stands in its way.
    fn pump(&mut self, ctx: &Ctx<'_>, host: &mut dyn PromptHost) {
        self.retry_at = None;
        if self.active.is_some() || self.pending.is_none() || self.locked {
            return;
        }
        if host.prompt_elsewhere() || self.outputs.is_empty() {
            // Polkit's card has the keyboard, or there is nowhere to go yet:
            // look again after the regrab gap.
            self.retry_at = Some(ctx.now + REGRAB_GAP);
            return;
        }
        if let Some(shown) = self.pending.take() {
            self.activate(shown, ctx, host);
        }
    }

    /// Maps the card of `shown`, as polkit's is mapped.
    fn activate(&mut self, shown: Shown, ctx: &Ctx<'_>, host: &mut dyn PromptHost) {
        let target = ctx
            .focused_output
            .and_then(|name| self.outputs.iter().find(|known| known.name == name))
            .or_else(|| self.outputs.first())
            .map(|known| known.id);
        let Some(target) = target else {
            self.pending = Some(shown);
            return;
        };
        // Two exclusive overlays leave the choice to the compositor and
        // starve the keyboard proof.
        host.close_keyboard_surfaces();
        let card =
            match host.create_surface(layer(NAMESPACE, target, KeyboardInteractivity::Exclusive)) {
                Ok(card) => card,
                Err(err) => {
                    tracing::warn!(%err, "keyring: the card has no surface");
                    self.port.answer(shown.session, Reply::Cancel);
                    return;
                }
            };
        let mut surfaces = vec![Surf::new(card, target, &self.theme, self.reduced)];
        for known in self.outputs.iter().filter(|known| known.id != target) {
            match host.create_surface(layer(NAMESPACE, known.id, KeyboardInteractivity::None)) {
                Ok(dim) => surfaces.push(Surf::new(dim, known.id, &self.theme, self.reduced)),
                Err(err) => {
                    tracing::warn!(output = known.id.0, %err, "keyring: no dim on this output");
                }
            }
        }
        self.dumpable.open();
        self.active = Some(Card {
            session: shown.session,
            kind: shown.kind,
            awaiting_paste: false,
            focus: first_focus(shown.kind),
            // The box starts as the daemon last left it.
            chosen: shown.text.choice_chosen,
            text: shown.text,
            surfaces,
            clock: PromptClock::new(self.moment(ctx.now)),
            shown_at: ctx.now,
            committed: false,
            enter_serial: None,
            press_open: false,
            secret1: Secret::new(),
            secret2: Secret::new(),
            field1: SecretField::new(),
            field2: SecretField::new(),
            phase: Phase::Asking,
        });
    }

    /// Takes the card down without an answer: both fields are wiped, the
    /// dumpable window closes and the surfaces wait for
    /// [`KeyringState::settle`]. Returns the prompt it showed.
    fn retire(&mut self) -> Option<Shown> {
        let mut card = self.active.take()?;
        card.wipe();
        self.dumpable.close();
        self.garbage.extend(card.surfaces.iter().map(|s| s.id));
        let Card {
            session,
            kind,
            text,
            ..
        } = card;
        Some(Shown {
            session,
            kind,
            text,
        })
    }

    /// Answers the card unanswered (`Cancel` while asking, `Dismiss` while
    /// checking) and takes it down.
    fn refuse(&mut self) {
        let Some(reply) = self.active.as_ref().map(Card::refusal) else {
            return;
        };
        if let Some(shown) = self.retire() {
            self.port.answer(shown.session, reply);
        }
    }

    /// The duty ends: the card is dismissed, its fields wiped and every
    /// surface destroyed; a waiting prompt is forgotten.
    pub fn shut_down(&mut self, _now: Instant, host: &mut dyn PromptHost) {
        if let Some(shown) = self.retire() {
            self.port.answer(shown.session, Reply::Dismiss);
        }
        self.pending = None;
        self.retry_at = None;
        for surface in self.garbage.drain(..) {
            host.destroy_surface(surface);
        }
    }

    // ---- input -------------------------------------------------------------------

    /// One input event on `surface`.
    pub fn input(&mut self, surface: SurfaceId, ev: InputEvent, now: Instant) -> InputOutcome {
        self.tick(now);
        let mut outcome = InputOutcome::default();
        if self.card_surface() != Some(surface) {
            // A dim takes no keyboard and acts on nothing.
            discard(ev);
            outcome.settle = self.needs_settle(now);
            return outcome;
        }
        if matches!(
            ev,
            InputEvent::Key { pressed: true, .. } | InputEvent::PointerPress { .. }
        ) {
            if let Some(card) = self.active.as_mut() {
                card.awaiting_paste = false;
            }
        }
        let act = match ev {
            InputEvent::FocusEnter { serial, at } => {
                let moment = self.moment(at);
                if let Some(card) = self.active.as_mut() {
                    card.enter_serial = Some(serial);
                    card.clock.keyboard_entered(moment);
                    card.mark_stale();
                }
                outcome.redraw = true;
                Act::None
            }
            InputEvent::FocusLost => {
                // The partial answer is wiped now; typing waits for the
                // keyboard to return.
                let moment = self.moment(now);
                if let Some(card) = self.active.as_mut() {
                    card.clock.keyboard_left(moment);
                    card.enter_serial = None;
                    card.wipe();
                }
                outcome.redraw = true;
                Act::None
            }
            ev @ InputEvent::Key { .. } => self.key(ev, now, &mut outcome),
            ev @ InputEvent::Paste(_) => {
                self.paste(ev, &mut outcome);
                Act::None
            }
            ev @ (InputEvent::PointerMotion { .. }
            | InputEvent::PointerPress { .. }
            | InputEvent::PointerRelease { .. }
            | InputEvent::PointerLeave
            | InputEvent::Axis { .. }) => self.pointer(&ev, now, &mut outcome),
            // The input method's text is never accepted.
            ev => {
                discard(ev);
                Act::None
            }
        };
        match act {
            Act::None => {}
            Act::Submit => {
                if let Some((session, reply)) = self.active.as_mut().and_then(Card::submit) {
                    self.port.answer(session, reply);
                    outcome.redraw = true;
                }
            }
            Act::End => {
                self.refuse();
                outcome.settle = true;
            }
        }
        outcome.settle |= self.needs_settle(now);
        outcome
    }

    /// The clipboard's text, asked for on Ctrl+V: typed into the focused
    /// field when the card still has the keyboard and still asks.
    fn paste(&mut self, ev: InputEvent, outcome: &mut InputOutcome) {
        let Some(card) = self.active.as_mut().filter(|card| {
            card.awaiting_paste && card.enter_serial.is_some() && card.phase == Phase::Asking
        }) else {
            discard(ev);
            return;
        };
        card.awaiting_paste = false;
        let (secret, field) = match card.focus {
            Focus::Field1 => (&mut card.secret1, &mut card.field1),
            Focus::Field2 => (&mut card.secret2, &mut card.field2),
            _ => {
                discard(ev);
                return;
            }
        };
        if field.handle(secret, ev) == SecretKey::Edited {
            card.mark_stale();
            outcome.redraw = true;
        }
    }

    fn key(&mut self, ev: InputEvent, now: Instant, outcome: &mut InputOutcome) -> Act {
        let moment = self.moment(now);
        let Some(card) = self.active.as_mut() else {
            discard(ev);
            return Act::None;
        };
        let InputEvent::Key {
            keysym,
            pressed,
            serial,
            modifiers,
            ..
        } = &ev
        else {
            discard(ev);
            return Act::None;
        };
        let (keysym, pressed, serial, shift) = (*keysym, *pressed, *serial, modifiers.shift);
        // A release is nothing; a press counts only when it began after the
        // enter and outside the guard window.
        let accepted = pressed
            && card.enter_serial.is_some_and(|enter| newer(serial, enter))
            && card.clock.accepts_key(moment);
        if !accepted {
            discard(ev);
            return Act::None;
        }
        if keysym == XKB_KEY_ESCAPE {
            discard(ev);
            return Act::End;
        }
        if keysym == XKB_KEY_TAB || keysym == XKB_KEY_ISO_LEFT_TAB {
            discard(ev);
            card.focus = card.model().cycle(keysym == XKB_KEY_ISO_LEFT_TAB || shift);
            card.mark_stale();
            outcome.redraw = true;
            return Act::None;
        }
        if card.phase != Phase::Asking {
            discard(ev);
            return Act::None;
        }
        let enter = matches!(keysym, XKB_KEY_RETURN | XKB_KEY_KP_ENTER);
        let activates = enter || keysym == XKB_KEY_SPACE;
        match card.focus {
            Focus::Cancel => {
                discard(ev);
                if activates {
                    Act::End
                } else {
                    Act::None
                }
            }
            Focus::Continue => {
                discard(ev);
                if activates {
                    Act::Submit
                } else {
                    Act::None
                }
            }
            Focus::Choice => {
                discard(ev);
                if keysym == XKB_KEY_SPACE {
                    card.toggle();
                    outcome.redraw = true;
                }
                Act::None
            }
            Focus::Field1 | Focus::Field2 if enter => {
                discard(ev);
                if card.focus == Focus::Field1 && card.model().is_new() {
                    card.focus = Focus::Field2;
                    card.mark_stale();
                    outcome.redraw = true;
                    Act::None
                } else {
                    Act::Submit
                }
            }
            Focus::Field1 | Focus::Field2 if is_paste_chord(&ev) => {
                card.awaiting_paste = true;
                discard(ev);
                outcome.paste = true;
                Act::None
            }
            focus @ (Focus::Field1 | Focus::Field2) => {
                let (secret, field) = if focus == Focus::Field1 {
                    (&mut card.secret1, &mut card.field1)
                } else {
                    (&mut card.secret2, &mut card.field2)
                };
                match field.handle(secret, ev) {
                    SecretKey::Edited => {
                        card.mark_stale();
                        outcome.redraw = true;
                        Act::None
                    }
                    SecretKey::Cancel => Act::End,
                    SecretKey::Submit | SecretKey::Refused | SecretKey::Ignored => Act::None,
                }
            }
        }
    }

    fn pointer(&mut self, ev: &InputEvent, now: Instant, outcome: &mut InputOutcome) -> Act {
        let moment = self.moment(now);
        let Some(card) = self.active.as_mut() else {
            return Act::None;
        };
        let Some(surface) = card.surfaces.first_mut() else {
            return Act::None;
        };
        let (events, redraw) = surface.pointer(ev, now);
        outcome.redraw |= redraw;
        let asking = card.phase == Phase::Asking;
        // Answering and toggling wait for the keyboard and the guard window,
        // as keys do: a click that lands as the card maps must not answer.
        // The click comes on the release, so the press must have been inside
        // the open window too.
        let accepts = asking && card.clock.accepts_key(moment);
        if matches!(ev, InputEvent::PointerPress { button, .. } if *button == celestina_ui::BTN_LEFT)
        {
            card.press_open = accepts;
        }
        let open = accepts && card.press_open;
        let parts = card.model().parts();
        let mut act = Act::None;
        for event in events {
            let UiEvent::Click(key) = event else {
                continue;
            };
            // The buttons are off while the daemon checks: only Escape acts.
            if key == view::cancel_key() && asking {
                act = Act::End;
            } else if key == view::continue_key() && open {
                card.focus = Focus::Continue;
                act = Act::Submit;
            } else if key == view::choice_row_key() && open {
                card.focus = Focus::Choice;
                card.toggle();
            } else if key == view::field1_key() && parts.contains(&Focus::Field1) {
                card.focus = Focus::Field1;
            } else if key == view::field2_key() && parts.contains(&Focus::Field2) {
                card.focus = Focus::Field2;
            } else {
                // A click anywhere else, outside the card included, does
                // nothing: a stray click must not answer.
                continue;
            }
            card.mark_stale();
            outcome.redraw = true;
        }
        act
    }

    // ---- frames -------------------------------------------------------------------

    /// The first frame of the card after the compositor's configure: the
    /// keyboard proof and the idle cap start (`size` is that frame's).
    pub fn surface_committed(&mut self, surface: SurfaceId, size: (f32, f32), now: Instant) {
        let moment = self.moment(now);
        let Some(card) = self.active.as_mut() else {
            return;
        };
        if size.0 > 0.0
            && size.1 > 0.0
            && !card.committed
            && card.card().is_some_and(|s| s.id == surface)
        {
            card.committed = true;
            card.clock.committed(moment);
        }
    }

    /// Builds the surface's view when it is stale and lays its tree out with
    /// `measure`. The frame and the tests share it.
    fn lay_out(
        &mut self,
        surface: SurfaceId,
        size: (f32, f32),
        theme: &Theme,
        now: Instant,
        measure: impl FnMut(&str, &celestina_paint::TextStyle, Option<f32>) -> (f32, f32),
    ) -> bool {
        let reduced = self.reduced;
        let Some(card) = self.active.as_mut() else {
            return false;
        };
        let Some(index) = card.surfaces.iter().position(|s| s.id == surface) else {
            return false;
        };
        let surf = &card.surfaces[index];
        let stale = surf.needs_view(size, theme);
        // The keyboard is the card's, not its tree's: the field's line is
        // lit from the card's focus while the card has the keyboard.
        let focused = (matches!(card.focus, Focus::Field1 | Focus::Field2)
            && card.clock.has_keyboard())
        .then(|| view::focus_key(card.focus));
        let view = stale.then(|| {
            if index == 0 {
                let look = SurfaceLook {
                    theme,
                    size,
                    text_scale: crate::island::text_scale_of(theme),
                    reduced_motion: reduced,
                };
                surf.controls
                    .build_focused(&look, &surf.tree, now, focused, |cx| {
                        view::card_surface_in(theme, size, &card.model(), cx)
                    })
            } else {
                view::dim(size)
            }
        });
        card.surfaces[index].refresh(view, size, theme, reduced, now, measure, "keyring");
        true
    }

    /// Draws one frame of a prompt surface. Returns whether `cx.surface` is
    /// one of the prompt's, so the app skips it otherwise.
    pub fn frame(&mut self, cx: &mut FrameCx<'_>, painter: &mut Painter) -> bool {
        if !self.owns(cx.surface) {
            return false;
        }
        let now = cx.now;
        self.surface_committed(cx.surface, cx.size, now);
        let theme = painter.theme().clone();
        let dpr = cx.scale as f32;
        let laid_out = self.lay_out(cx.surface, cx.size, &theme, now, |text, style, max| {
            painter.text().measure(text, style, max, dpr)
        });
        if !laid_out {
            // About to be destroyed: nothing to draw.
            return true;
        }
        let wake = self.next_wake(now);
        let Some(card) = self.active.as_mut() else {
            return true;
        };
        let has_keyboard = card.clock.has_keyboard();
        let focus = card.focus;
        let card_id = card.card().map(|c| c.id);
        let model = card.model();
        let field_ring = model.phase != Phase::Asking || view::field_has_error(&model, focus);
        let Some(surf) = card.surfaces.iter_mut().find(|s| s.id == cx.surface) else {
            return true;
        };
        let is_card = card_id == Some(surf.id);
        // The field's own line marks its focus while it asks without an
        // error; with an error or while the card checks the ring marks it.
        let ring = (is_card && has_keyboard)
            .then(|| ring_of(focus, &theme, field_ring))
            .flatten();
        surf.paint(
            cx,
            painter,
            &theme,
            ring,
            is_card.then(view::card_key),
            wake,
        );
        true
    }
}

/// The focus ring the card paints for `focus` in `theme`: the focused
/// node's key and the ring's radius. A field has one only when its own line
/// cannot mark its focus (`field_ring`).
fn ring_of(focus: Focus, theme: &Theme, field_ring: bool) -> Option<(celestina_ui::Key, f32)> {
    let radius = match focus {
        Focus::Field1 | Focus::Field2 if field_ring => theme.metrics.radius.field,
        Focus::Field1 | Focus::Field2 => return None,
        Focus::Choice => theme.radius_xs,
        Focus::Continue | Focus::Cancel => theme.radius_button,
    };
    Some((view::focus_key(focus), radius))
}

#[cfg(test)]
mod tests;
