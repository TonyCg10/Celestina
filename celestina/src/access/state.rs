//! The loop's state of the access card (CEL-I-071, spec §4.5–§4.7): the one
//! card, the requests waiting behind it, its surfaces, the keyboard proof, the
//! guard and loss rules, and the card's input. The surfaces, key filters and
//! deadlines are polkit's (`crate::polkit::state`); the counts behind the
//! queue are [`Gate`]'s.
//!
//! - **Only a person answers with a response.** Grant, deny and Escape reply
//!   a response code; every other ending (proof, grace, idle, map timeout,
//!   lock, shutdown, a refusal of the gate) replies [`Reply::Error`], and a
//!   close from the portal replies nothing.
//! - **Nobody presses grant for the person.** Focus starts on deny; a key
//!   whose press began before the enter, inside the guard or while the
//!   keyboard is away does nothing, and one inside the guard restarts it;
//!   grant is drawn off during the guard; a click on either answer counts
//!   only when the pointer came over the card after the guard ended; a click
//!   outside the card does nothing.
//! - **One card at a time.** A request waits while another card is up, while
//!   polkit's or the keyring's card holds the keyboard, or while no output is
//!   known; one that comes while the session is locked is refused at once.
//!
//! Nothing here blocks. A call that ends the card but cannot destroy a
//! surface (an input, a tick or a frame) only marks the surfaces for
//! [`AccessState::settle`].

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use celestina_app::SurfaceLook;
use celestina_paint::{Painter, Theme};
use celestina_shell::access::{
    reply, Admission, Choice, Ending, Gate, Next, Reply, Request, REGRAB_GAP,
};
use celestina_shell::polkit::{Ending as ClockEnding, Moment, PromptClock, FOCUS_GUARD};
use celestina_ui::{Key, UiEvent, BTN_LEFT};
use celestina_wayland::{
    Anchoring, FrameCx, InputEvent, KeyboardInteractivity, Layer, LayerSpec, OutputId, OutputInfo,
    SurfaceId,
};

use super::view::{self, CardModel, Focus, Phase};
use super::{
    AccessEvent, AccessHost, AccessNotice, AccessPort, NoPort, RequestId, Status, NAMESPACE,
};
use crate::polkit::dumpable::DumpableWindow;
use crate::polkit::state::{
    discard, layer, newer, Ctx, InputOutcome, Known, Surf, MAP_TIMEOUT, XKB_KEY_ESCAPE,
    XKB_KEY_ISO_LEFT_TAB, XKB_KEY_KP_ENTER, XKB_KEY_RETURN, XKB_KEY_SPACE, XKB_KEY_TAB,
};
use crate::polkit::view::CARD_W;
use crate::providers::Reaper;

const XKB_KEY_LEFT: u32 = 0xff51;
const XKB_KEY_RIGHT: u32 = 0xff53;

/// The height a non-modal card's surface asks for before its first layout;
/// the first frame sets the card's own.
const NON_MODAL_START_HEIGHT: u32 = 320;

/// How a key or a click changes a choice.
#[derive(Clone, Copy)]
enum Change {
    /// Enter or Space: a toggle flips, a pick takes its next option.
    Activate,
    /// The Left or Right arrow on a pick.
    Step { forward: bool },
    /// A click on a pick's option.
    Option(usize),
}

/// The longest the guard can grow while presses keep coming.
const GUARD_CAP: Duration = Duration::from_secs(2);

/// The card that is up: its request, its surfaces (the card is always
/// `surfaces[0]`) and what the person did on it.
struct Card {
    id: RequestId,
    request: Request,
    surfaces: Vec<Surf>,
    clock: PromptClock,
    shown_at: Instant,
    /// The card's first commit after the compositor's configure.
    committed: bool,
    /// The serial of the card's `wl_keyboard.enter`.
    enter_serial: Option<u32>,
    /// When the keyboard last came.
    keyboard_at: Option<Instant>,
    /// When the guard ends: [`FOCUS_GUARD`] after the keyboard came or after
    /// the last press it dropped, at most [`GUARD_CAP`] after the keyboard
    /// came, so a person still typing in another window answers nothing.
    guard_until: Option<Instant>,
    /// Where the pointer was last told to be.
    pointer_seen: Option<(f32, f32)>,
    /// When its place last changed over the card.
    pointer_step: Option<Instant>,
    /// When the pointer last moved over the card ([`Card::pointer_told`]).
    pointer_moved: Option<Instant>,
    /// Whether the pointer's last press came after it moved
    /// ([`Card::pointer_fresh`]).
    press_fresh: bool,
    /// Whether the pointer's last press came while the card took answers:
    /// a click acts on its release, and the press decides.
    press_open: bool,
    focus: Focus,
    /// The phase and guard the views were last built with.
    drawn: Option<(Phase, bool)>,
}

impl Card {
    fn phase(&self) -> Phase {
        if self.clock.has_keyboard() {
            Phase::Asking
        } else {
            Phase::Preparing
        }
    }

    fn guard(&self, now: Instant) -> bool {
        self.guard_until.is_some_and(|until| now < until)
    }

    fn model(&self, now: Instant) -> CardModel<'_> {
        CardModel {
            request: &self.request,
            focus: self.focus,
            phase: self.phase(),
            guard: self.guard(now),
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

    /// The keyboard came: the guard starts over.
    fn keyboard_came(&mut self, at: Instant) {
        self.keyboard_at = Some(at);
        self.guard_until = Some(at + FOCUS_GUARD);
        self.drop_press();
    }

    /// A key was pressed inside the guard: it is dropped and the guard runs
    /// again from here, up to the cap.
    fn extend_guard(&mut self, now: Instant) {
        if let (Some(at), Some(until)) = (self.keyboard_at, self.guard_until) {
            self.guard_until = Some(until.max((now + FOCUS_GUARD).min(at + GUARD_CAP)));
        }
    }

    /// Whether a click on an answer is the person's: the pointer moved over
    /// the card after the guard ended, so one that rests on a button since the
    /// card appeared answers nothing.
    fn pointer_fresh(&self) -> bool {
        match (self.pointer_moved, self.guard_until) {
            (Some(moved), Some(until)) => moved >= until,
            _ => false,
        }
    }

    /// The compositor said the pointer is at `at`. It also says so when
    /// nothing moved: the surface maps, is configured again, or its output's
    /// layout changed under a pointer at rest. So the first place told is no
    /// movement, neither is the same place again, and one change alone may
    /// still be the compositor's, told before the frame or the output event
    /// that explains it: the second one in a row counts, from the first's time.
    fn pointer_told(&mut self, at: (f32, f32), now: Instant) {
        let moved = self.pointer_seen.is_some_and(|place| place != at);
        self.pointer_seen = Some(at);
        if moved && self.over_card(at.0, at.1) {
            self.pointer_moved = self.pointer_step.replace(now);
        }
    }

    /// The card's surface or the outputs changed: what the pointer did before
    /// tells nothing about the places told from here on.
    fn pointer_forget(&mut self) {
        self.pointer_seen = None;
        self.pointer_step = None;
        self.pointer_moved = None;
        self.press_fresh = false;
    }

    /// The keyboard came or left: a click that began before answers nothing.
    fn drop_press(&mut self) {
        self.press_open = false;
        self.press_fresh = false;
    }

    /// Whether `(x, y)` lies on the card, once it is laid out.
    fn over_card(&self, x: f32, y: f32) -> bool {
        let Some(surface) = self.card() else {
            return false;
        };
        let Some(node) = surface.tree.node_by_key(view::card_key()) else {
            return false;
        };
        let rect = surface.tree.rect(node);
        x >= rect.x && x < rect.x + rect.w && y >= rect.y && y < rect.y + rect.h
    }

    fn change(&mut self, index: usize, change: Change) {
        match (self.request.choices.get_mut(index), change) {
            (Some(Choice::Toggle { on, .. }), Change::Activate) => *on = !*on,
            (
                Some(Choice::Pick {
                    options, selected, ..
                }),
                change,
            ) => {
                let last = options.len().saturating_sub(1);
                *selected = match change {
                    Change::Activate if *selected >= last => 0,
                    Change::Activate | Change::Step { forward: true } => (*selected + 1).min(last),
                    Change::Step { forward: false } => selected.saturating_sub(1),
                    Change::Option(option) => option.min(last),
                };
            }
            _ => return,
        }
        self.mark_stale();
    }

    /// The choice a click on `key` acts on, and how.
    fn choice_of(&self, key: Key) -> Option<(usize, Change)> {
        self.request
            .choices
            .iter()
            .enumerate()
            .find_map(|(index, choice)| {
                let own = view::choice_key(index);
                match choice {
                    Choice::Toggle { .. } => (key == own).then_some((index, Change::Activate)),
                    Choice::Pick { options, .. } => (0..options.len())
                        .find(|&option| key == celestina_app::controls::segment_key(&own, option))
                        .map(|option| (index, Change::Option(option))),
                }
            })
    }
}

/// What a key or a click asks the state to do after the borrow of the card
/// ends.
enum Act {
    None,
    End(Ending),
}

/// What the loop keeps of the access dialog.
pub struct AccessState {
    port: Box<dyn AccessPort>,
    origin: Instant,
    theme: Theme,
    reduced: bool,
    /// The session is locked: nothing is shown and every request is refused.
    locked: bool,
    outputs: Vec<Known>,
    gate: Gate,
    active: Option<Card>,
    /// The requests behind the card, in the gate's order.
    waiting: VecDeque<(RequestId, Request)>,
    /// Surfaces of an ended card, destroyed by [`AccessState::settle`].
    garbage: Vec<SurfaceId>,
    /// Notices raised by [`AccessState::settle`].
    notices: Vec<AccessNotice>,
    /// When a waiting request looks again for a moment to be shown.
    retry_at: Option<Instant>,
    /// Open while a card is up.
    dumpable: DumpableWindow,
}

impl std::fmt::Debug for AccessState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccessState")
            .field("active", &self.active.as_ref().map(|c| c.id))
            .field("waiting", &self.waiting.len())
            .field("garbage", &self.garbage.len())
            .finish_non_exhaustive()
    }
}

/// A non-modal card's one surface, centred on `output`.
fn centred(output: OutputId) -> LayerSpec {
    LayerSpec {
        output: Some(output),
        namespace: NAMESPACE,
        layer: Layer::Overlay,
        anchor: Anchoring::Centred,
        size: (CARD_W as u32, NON_MODAL_START_HEIGHT),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
    }
}

impl AccessState {
    /// The state over `port`; every moment it is given is measured from
    /// `origin`.
    #[must_use]
    pub fn new(port: Box<dyn AccessPort>, origin: Instant, theme: Theme, reduced: bool) -> Self {
        AccessState {
            port,
            origin,
            theme,
            reduced,
            locked: false,
            outputs: Vec::new(),
            gate: Gate::new(),
            active: None,
            waiting: VecDeque::new(),
            garbage: Vec::new(),
            notices: Vec::new(),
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
    /// [`AccessState::shut_down`].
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

    /// Whether the card holds, or until [`AccessState::settle`] still has, a
    /// surface that asks for the keyboard.
    #[must_use]
    pub fn keyboard_claimed(&self) -> bool {
        self.active.is_some() || !self.garbage.is_empty()
    }

    /// Whether `surface` is one of the card's, live or about to be destroyed.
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

    /// The locked state. A card up and every request waiting when the session
    /// locks are answered with an error.
    pub fn set_locked(&mut self, locked: bool, ctx: &Ctx<'_>, host: &mut dyn AccessHost) {
        if self.locked == locked {
            return;
        }
        self.locked = locked;
        if locked {
            self.finish(Ending::Locked, ctx.now, false);
            self.drop_waiting(Ending::Locked);
            self.retry_at = None;
            for surface in self.garbage.drain(..) {
                host.destroy_surface(surface);
            }
        } else {
            self.settle(ctx, host);
        }
    }

    /// An output appeared: a place a card can go, and a modal card that is up
    /// dims it too.
    pub fn output_added(&mut self, info: &OutputInfo, host: &mut dyn AccessHost) {
        self.outputs_changed();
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
        if !card.request.modal || card.surfaces.iter().any(|s| s.output == info.id) {
            return;
        }
        match host.create_surface(layer(NAMESPACE, info.id, KeyboardInteractivity::None)) {
            Ok(id) => card.surfaces.push(Surf::new(id, info.id, &theme, reduced)),
            Err(err) => {
                tracing::warn!(output = info.id.0, %err, "access: no dim on the new output");
            }
        }
    }

    /// The outputs' layout changed: the card may have moved under a pointer at
    /// rest.
    pub fn outputs_changed(&mut self) {
        if let Some(card) = self.active.as_mut() {
            card.pointer_forget();
        }
    }

    /// An output went away, its surfaces with it. The card on it ends with an
    /// error; a dim on it is forgotten.
    pub fn output_removed(&mut self, id: OutputId, now: Instant) {
        self.outputs_changed();
        self.outputs.retain(|known| known.id != id);
        let Some(card) = self.active.as_mut() else {
            return;
        };
        let card_gone = card.card().is_some_and(|s| s.output == id);
        // The runtime destroyed them: they are not the garbage's to destroy.
        card.surfaces.retain(|s| s.output != id);
        if card_gone {
            tracing::warn!("access: the card's output went away");
            self.finish(Ending::Unshown, now, false);
        }
    }

    /// What the backend's worker told the loop.
    pub fn on_event(&mut self, ev: AccessEvent, ctx: &Ctx<'_>, host: &mut dyn AccessHost) {
        match ev {
            AccessEvent::Open { id, request } => self.open(id, request, ctx, host),
            AccessEvent::Closed { id } => self.close(id, ctx.now),
            AccessEvent::Status(status) => {
                // The worker ends its own requests when its name goes; the
                // card only follows the `Closed` it sends.
                match status {
                    Status::Owned | Status::Queued => {
                        tracing::debug!(?status, "access: the backend's name");
                    }
                    Status::Unavailable(_) | Status::Lost => {
                        tracing::warn!(?status, "access: the backend's name is not ours");
                    }
                }
            }
        }
        self.settle(ctx, host);
    }

    fn open(&mut self, id: RequestId, request: Request, ctx: &Ctx<'_>, host: &mut dyn AccessHost) {
        if self.locked {
            self.port
                .answer(id, reply(Ending::Locked, &request.choices));
            return;
        }
        match self.gate.admit(ctx.now) {
            Admission::Show if self.can_show(host) => self.activate(id, request, ctx, host),
            Admission::Show => {
                // Admitted, but polkit's or the keyring's card has the
                // keyboard, or no output is known: it waits at the front.
                self.gate.hold();
                self.waiting.push_front((id, request));
            }
            Admission::Queue => self.waiting.push_back((id, request)),
            Admission::Refuse { notice } => {
                tracing::warn!(
                    notice,
                    "access: a request was refused by the queue's limits"
                );
                self.port.answer(id, Reply::Error);
                if notice {
                    self.notices.push(AccessNotice::Cooldown);
                }
            }
        }
    }

    fn close(&mut self, id: RequestId, now: Instant) {
        if self.active.as_ref().is_some_and(|card| card.id == id) {
            self.finish(Ending::Closed, now, false);
        } else if let Some(at) = self.waiting.iter().position(|(waiting, _)| *waiting == id) {
            self.waiting.remove(at);
            self.gate.dropped();
        }
    }

    fn can_show(&self, host: &dyn AccessHost) -> bool {
        !self.locked && !host.prompt_elsewhere() && !self.outputs.is_empty()
    }

    /// Answers every waiting request as `ending` ends it.
    fn drop_waiting(&mut self, ending: Ending) {
        for (id, request) in self.waiting.drain(..) {
            self.port.answer(id, reply(ending, &request.choices));
            self.gate.dropped();
        }
    }

    /// Looks at the deadlines at `now`: a card whose keyboard proof, loss
    /// grace, idle cap or first commit is due ends with an error.
    pub fn tick(&mut self, now: Instant) {
        let moment = self.moment(now);
        let Some(card) = self.active.as_ref() else {
            return;
        };
        let unmapped = !card.committed && now >= card.shown_at + MAP_TIMEOUT;
        let (ending, notice) = match card.clock.due(moment) {
            Some(ClockEnding::IdleTimeout) => (Ending::Idle, false),
            // The proof or the grace: the card never reached the person.
            Some(_) => (Ending::Unshown, true),
            None if unmapped => (Ending::Unshown, false),
            None => return,
        };
        tracing::warn!(?ending, unmapped, "access: the card ended unanswered");
        self.finish(ending, now, notice);
    }

    /// Takes the card down as `ending` ends it: the reply goes to the port
    /// (none for a close), the gate counts it, the dumpable window closes and
    /// the surfaces wait for [`AccessState::settle`].
    fn finish(&mut self, ending: Ending, now: Instant, notice: bool) {
        let Some(card) = self.active.take() else {
            return;
        };
        self.dumpable.close();
        self.garbage.extend(card.surfaces.iter().map(|s| s.id));
        if ending != Ending::Closed {
            self.port
                .answer(card.id, reply(ending, &card.request.choices));
        }
        self.gate.ended(ending.outcome(), now);
        if notice {
            self.notices.push(AccessNotice::Unshown);
        }
    }

    /// Whether [`AccessState::settle`] has work: surfaces to destroy, notices
    /// to raise, or a waiting request whose moment to look again has come.
    #[must_use]
    pub fn needs_settle(&self, now: Instant) -> bool {
        !self.garbage.is_empty()
            || !self.notices.is_empty()
            || (self.active.is_none()
                && !self.waiting.is_empty()
                && self.retry_at.is_some_and(|at| now >= at))
    }

    /// Destroys an ended card's surfaces, shows the next waiting request if
    /// it may be shown now, and raises the notices.
    pub fn settle(&mut self, ctx: &Ctx<'_>, host: &mut dyn AccessHost) {
        self.tick(ctx.now);
        for surface in self.garbage.drain(..) {
            host.destroy_surface(surface);
        }
        self.pump(ctx, host);
        for notice in self.notices.drain(..) {
            host.access_notice(notice);
        }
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
                let guard = card
                    .guard_until
                    .filter(|until| *until > now)
                    .map(|until| until.saturating_duration_since(now));
                [clock, map, guard].into_iter().flatten().min()
            }
            None => self
                .retry_at
                .filter(|_| !self.waiting.is_empty())
                .map(|at| at.saturating_duration_since(now)),
        }
        .map(|wait| wait.max(floor))
    }

    /// Shows the front waiting request when nothing stands in its way.
    fn pump(&mut self, ctx: &Ctx<'_>, host: &mut dyn AccessHost) {
        self.retry_at = None;
        while self.active.is_none() && !self.locked && !self.waiting.is_empty() {
            if !self.can_show(host) {
                self.retry_at = Some(ctx.now + REGRAB_GAP);
                return;
            }
            match self.gate.next(ctx.now) {
                Next::Idle => return,
                Next::Later(at) => {
                    self.retry_at = Some(at);
                    return;
                }
                Next::Show => {
                    if let Some((id, request)) = self.waiting.pop_front() {
                        self.activate(id, request, ctx, host);
                    }
                }
                Next::Refuse { notice } => {
                    if let Some((id, _)) = self.waiting.pop_front() {
                        tracing::warn!(notice, "access: a waiting request was refused");
                        self.port.answer(id, Reply::Error);
                    }
                    if notice {
                        self.notices.push(AccessNotice::Cooldown);
                    }
                }
            }
        }
    }

    /// Maps the card of request `id`, which the gate just counted as shown.
    fn activate(
        &mut self,
        id: RequestId,
        request: Request,
        ctx: &Ctx<'_>,
        host: &mut dyn AccessHost,
    ) {
        let target = ctx
            .focused_output
            .and_then(|name| self.outputs.iter().find(|known| known.name == name))
            .or_else(|| self.outputs.first())
            .map(|known| known.id);
        let Some(target) = target else {
            self.gate.hold();
            self.waiting.push_front((id, request));
            return;
        };
        // Two exclusive overlays leave the choice to the compositor and
        // starve the keyboard proof.
        host.close_keyboard_surfaces();
        let spec = if request.modal {
            layer(NAMESPACE, target, KeyboardInteractivity::Exclusive)
        } else {
            centred(target)
        };
        let card = match host.create_surface(spec) {
            Ok(card) => card,
            Err(err) => {
                tracing::warn!(%err, "access: the card has no surface");
                self.port
                    .answer(id, reply(Ending::Unshown, &request.choices));
                self.gate.ended(Ending::Unshown.outcome(), ctx.now);
                return;
            }
        };
        let mut surfaces = vec![Surf::new(card, target, &self.theme, self.reduced)];
        if request.modal {
            for known in self.outputs.iter().filter(|known| known.id != target) {
                match host.create_surface(layer(NAMESPACE, known.id, KeyboardInteractivity::None)) {
                    Ok(dim) => surfaces.push(Surf::new(dim, known.id, &self.theme, self.reduced)),
                    Err(err) => {
                        tracing::warn!(output = known.id.0, %err, "access: no dim on this output");
                    }
                }
            }
        }
        self.dumpable.open();
        self.active = Some(Card {
            id,
            request,
            surfaces,
            clock: PromptClock::new(self.moment(ctx.now)),
            shown_at: ctx.now,
            committed: false,
            enter_serial: None,
            keyboard_at: None,
            guard_until: None,
            pointer_seen: None,
            pointer_step: None,
            pointer_moved: None,
            press_fresh: false,
            press_open: false,
            focus: Focus::Deny,
            drawn: None,
        });
    }

    /// The duty ends or the shell exits: the card and every waiting request
    /// are answered with an error and every surface is destroyed.
    pub fn shut_down(&mut self, now: Instant, host: &mut dyn AccessHost) {
        self.finish(Ending::Retired, now, false);
        self.drop_waiting(Ending::Retired);
        self.notices.clear();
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
        let act = match ev {
            InputEvent::FocusEnter { serial, at } => {
                let moment = self.moment(at);
                if let Some(card) = self.active.as_mut() {
                    card.enter_serial = Some(serial);
                    card.keyboard_came(at);
                    card.clock.keyboard_entered(moment);
                    card.mark_stale();
                }
                outcome.redraw = true;
                Act::None
            }
            InputEvent::FocusLost => {
                let moment = self.moment(now);
                if let Some(card) = self.active.as_mut() {
                    card.clock.keyboard_left(moment);
                    card.enter_serial = None;
                    card.drop_press();
                    card.mark_stale();
                }
                outcome.redraw = true;
                Act::None
            }
            ev @ InputEvent::Key { .. } => self.key(ev, now, &mut outcome),
            ev @ (InputEvent::PointerMotion { .. }
            | InputEvent::PointerPress { .. }
            | InputEvent::PointerRelease { .. }
            | InputEvent::PointerLeave
            | InputEvent::Axis { .. }) => self.pointer(&ev, now, &mut outcome),
            // A repeat, the input method's text and the clipboard's are never
            // accepted.
            ev => {
                discard(ev);
                Act::None
            }
        };
        if let Act::End(ending) = act {
            self.finish(ending, now, false);
            outcome.settle = true;
        }
        outcome.settle |= self.needs_settle(now);
        outcome
    }

    fn key(&mut self, ev: InputEvent, now: Instant, outcome: &mut InputOutcome) -> Act {
        let moment = self.moment(now);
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
        // The card takes no text: the key's own text is wiped at once.
        discard(ev);
        let Some(card) = self.active.as_mut() else {
            return Act::None;
        };
        if pressed && card.guard(now) {
            card.extend_guard(now);
            return Act::None;
        }
        // A release is nothing; a press counts only when it began after the
        // enter and outside the guard.
        let accepted = pressed
            && card.enter_serial.is_some_and(|enter| newer(serial, enter))
            && card.clock.accepts_key(moment);
        if !accepted {
            return Act::None;
        }
        if keysym == XKB_KEY_ESCAPE {
            return Act::End(Ending::Denied);
        }
        if keysym == XKB_KEY_TAB || keysym == XKB_KEY_ISO_LEFT_TAB {
            card.focus = card
                .model(now)
                .cycle(keysym == XKB_KEY_ISO_LEFT_TAB || shift);
            card.mark_stale();
            outcome.redraw = true;
            return Act::None;
        }
        let activates = matches!(keysym, XKB_KEY_RETURN | XKB_KEY_KP_ENTER | XKB_KEY_SPACE);
        match card.focus {
            Focus::Deny if activates => Act::End(Ending::Denied),
            Focus::Grant if activates => Act::End(Ending::Granted),
            Focus::Choice(index) => {
                let change = match keysym {
                    _ if activates => Change::Activate,
                    XKB_KEY_LEFT => Change::Step { forward: false },
                    XKB_KEY_RIGHT => Change::Step { forward: true },
                    _ => return Act::None,
                };
                card.change(index, change);
                outcome.redraw = true;
                Act::None
            }
            Focus::Deny | Focus::Grant => Act::None,
        }
    }

    fn pointer(&mut self, ev: &InputEvent, now: Instant, outcome: &mut InputOutcome) -> Act {
        let moment = self.moment(now);
        let Some(card) = self.active.as_mut() else {
            return Act::None;
        };
        if let InputEvent::PointerMotion { x, y } = ev {
            card.pointer_told((*x, *y), now);
        }
        let Some(surface) = card.surfaces.first_mut() else {
            return Act::None;
        };
        let (events, redraw) = surface.pointer(ev, now);
        outcome.redraw |= redraw;
        // Answering and choosing wait for the keyboard and the guard window,
        // as keys do; the click comes on the release, so the press must have
        // been inside the open window too.
        let accepts = card.clock.accepts_key(moment) && !card.guard(now);
        // Only the button that clicks: another one must not open a click that
        // began inside the guard.
        if matches!(ev, InputEvent::PointerPress { button, .. } if *button == BTN_LEFT) {
            card.press_open = accepts;
            card.press_fresh = card.pointer_fresh();
        }
        if !(accepts && card.press_open) {
            return Act::None;
        }
        let mut act = Act::None;
        for event in events {
            let UiEvent::Click(key) = event else {
                continue;
            };
            // Both answers are stored by xdp, so a click on either counts only
            // when the pointer moved before the press.
            if key == view::deny_key() && card.press_fresh {
                card.focus = Focus::Deny;
                act = Act::End(Ending::Denied);
            } else if key == view::grant_key() && card.press_fresh {
                card.focus = Focus::Grant;
                act = Act::End(Ending::Granted);
            } else if let Some((index, change)) = card.choice_of(key) {
                card.focus = Focus::Choice(index);
                card.change(index, change);
            } else {
                // Anywhere else, outside the card included: nothing.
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

    /// Builds the surface's view when it is stale (or the guard or the phase
    /// changed) and lays its tree out with `measure`. The frame and the tests
    /// share it.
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
        let drawn = (card.phase(), card.guard(now));
        if card.drawn != Some(drawn) {
            card.drawn = Some(drawn);
            card.mark_stale();
        }
        if index == 0 && card.surfaces[index].size != size {
            card.pointer_forget();
        }
        let surf = &card.surfaces[index];
        let stale = surf.needs_view(size, theme);
        let view = stale.then(|| {
            if index == 0 {
                let look = SurfaceLook {
                    theme,
                    size,
                    text_scale: crate::island::text_scale_of(theme),
                    reduced_motion: reduced,
                };
                surf.controls.build(&look, &surf.tree, now, |cx| {
                    view::card_surface_in(theme, size, &card.model(now), card.request.modal, cx)
                })
            } else {
                crate::polkit::view::dim(size)
            }
        });
        card.surfaces[index].refresh(view, size, theme, reduced, now, measure, "access");
        true
    }

    /// Draws one frame of a card surface. Returns whether `cx.surface` is one
    /// of the card's, so the app skips it otherwise.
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
        let ring = card
            .clock
            .has_keyboard()
            .then(|| ring_of(&card.model(now), &theme));
        let card_id = card.card().map(|c| c.id);
        let modal = card.request.modal;
        let Some(surf) = card.surfaces.iter_mut().find(|s| s.id == cx.surface) else {
            return true;
        };
        let is_card = card_id == Some(surf.id);
        if is_card && !modal {
            // The non-modal surface is the card's own size.
            if let Some(node) = surf.tree.node_by_key(view::card_key()) {
                let height = surf.tree.rect(node).h.ceil();
                if height >= 1.0 && (height - cx.size.1).abs() >= 1.0 {
                    cx.ctl.set_layer_size((CARD_W as u32, height as u32));
                }
            }
        }
        surf.paint(
            cx,
            painter,
            &theme,
            ring.filter(|_| is_card),
            is_card.then(view::card_key),
            wake,
        );
        true
    }
}

/// The focus ring the card paints for its focus in `theme`: the ringed
/// node's key and the ring's radius.
fn ring_of(model: &CardModel<'_>, theme: &Theme) -> (Key, f32) {
    let radius = match model.focus {
        Focus::Deny | Focus::Grant => theme.control.capsule_height / 2.0,
        Focus::Choice(index) => match model.request.choices.get(index) {
            Some(Choice::Pick { .. }) => theme.radius_button - theme.spacing.xs,
            _ => celestina_tokens::generated::control::CHECK_CAPSULE_HEIGHT / 2.0,
        },
    };
    (model.focus_key(), radius)
}

#[cfg(test)]
mod tests;
