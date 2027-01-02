//! The loop's state of the NetworkManager secret card (CEL-I-072, spec §4.3,
//! §4.4, §4.7): one card, the requests behind it, its secrets and its input.
//!
//! The surfaces, key filters and deadlines are polkit's
//! (`crate::polkit::state`); the queue's counts are [`Gate`]'s.
//!
//! - **The secrets are moved.** Submit moves every [`Secret`] into one
//!   [`SecretReply`]; losing the keyboard and any ending wipe the fields.
//! - **An answered card waits.** It stays up to [`WAITING_FOR`] to hear
//!   whether the secret worked; a new request for the same connection and
//!   setting takes the same card, outside the gate.
//! - **Every request that was not answered ends once**: with the secrets, with
//!   its [`Ending`], or refused when the shell could not ask.
//!
//! A call that ends the card but cannot destroy a surface only marks the
//! surfaces for [`NmSecretState::settle`]. `tests/nm_secret_guard.rs` reads
//! this file as text.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use celestina_app::SurfaceLook;
use celestina_paint::{Painter, Theme};
use celestina_shell::nm_secrets::{
    Admission, Ending, FieldSpec, Gate, Kind, Next, Outcome, Request, EXPIRE_AFTER, REGRAB_GAP,
    WAITING_FOR,
};
use celestina_shell::polkit::{Ending as ClockEnding, Moment, PromptClock};
use celestina_ui::{is_paste_chord, Key, Secret, SecretField, SecretKey, UiEvent, BTN_LEFT};
use celestina_wayland::{
    FrameCx, InputEvent, KeyboardInteractivity, OutputId, OutputInfo, SurfaceId,
};

use super::view::{self, CardError, CardModel, Focus, Phase};
use super::{NmSecretHost, NmSecretNotice, NmSecretPort, NoPort, NAMESPACE};
use crate::notifications::banners::{spinner_at, spinner_wait};
use crate::polkit::dumpable::DumpableWindow;
use crate::polkit::state::{
    discard, layer, newer, Ctx, InputOutcome, Known, Surf, MAP_TIMEOUT, XKB_KEY_ESCAPE,
    XKB_KEY_ISO_LEFT_TAB, XKB_KEY_KP_ENTER, XKB_KEY_RETURN, XKB_KEY_SPACE, XKB_KEY_TAB,
};
use crate::providers::nm_agent::{NmAgentEvent, RequestId, SecretReply, Status};
use crate::providers::Reaper;

/// The most notices kept for the unlock, so a long lock does not end in a
/// flood of banners.
const MAX_NOTICES: usize = 8;

/// One field's secret and what it shows.
struct Typed {
    secret: Secret,
    field: SecretField,
}

impl Typed {
    fn new() -> Self {
        Typed {
            secret: Secret::new(),
            field: SecretField::new(),
        }
    }
}

/// Whether `ev` may reach the field: a digits-only field takes only ASCII
/// digits, and no field takes more than its limit. The limit is counted in
/// bytes, which a [`Secret`] tells; for the ASCII secrets that have a limit
/// of their own (a passphrase, a PIN) bytes are characters.
fn admits(spec: &FieldSpec, secret: &Secret, ev: &InputEvent) -> bool {
    let text = match ev {
        InputEvent::Key {
            utf8: Some(text), ..
        } => text.as_str(),
        InputEvent::Paste(text) => text.trim_end_matches(['\r', '\n']),
        _ => return true,
    };
    // Backspace carries a control character: it edits, it types nothing.
    if text.chars().any(char::is_control) {
        return true;
    }
    (!spec.digits_only || text.bytes().all(|byte| byte.is_ascii_digit()))
        && secret.len() + text.len() <= spec.max_chars
}

/// A request behind the card. Its expiry counts from `arrived`, when
/// NetworkManager's own wait began.
struct Queued {
    id: RequestId,
    request: Request,
    arrived: Instant,
}

/// The card that is up; its surface is always `surfaces[0]`.
struct Card {
    /// A paste was asked for and no key or click came since: one that
    /// arrives later than that is dropped, not typed somewhere else.
    awaiting_paste: bool,
    /// The last request shown on it.
    id: RequestId,
    request: Request,
    arrived: Instant,
    /// One per field of the request, in its order.
    typed: Vec<Typed>,
    error: Option<CardError>,
    focus: Focus,
    /// Since when the secrets are with NetworkManager; request `id` is
    /// answered from then on.
    sent_at: Option<Instant>,
    /// Whether the person answered any request on this card.
    answered: bool,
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
    /// The spinner's angle the view was last built with, degrees.
    spin: f32,
}

impl Card {
    fn phase(&self) -> Phase {
        if self.sent_at.is_some() {
            Phase::Waiting
        } else if self.clock.has_keyboard() {
            Phase::Asking
        } else {
            Phase::Preparing
        }
    }

    fn model(&self) -> CardModel<'_> {
        CardModel {
            request: &self.request,
            fields: self.typed.iter().map(|typed| typed.field.state()).collect(),
            error: self.error,
            focus: self.focus,
            phase: self.phase(),
            spin: self.spin,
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

    /// Wipes every field; a dropped [`Secret`] wipes itself.
    fn wipe(&mut self) {
        self.typed = self.request.fields.iter().map(|_| Typed::new()).collect();
        self.mark_stale();
    }

    /// Moves every secret out, by its key in the reply, and leaves the fields
    /// empty.
    fn take_typed(&mut self) -> Vec<(String, Secret)> {
        self.request
            .fields
            .iter()
            .zip(&mut self.typed)
            .map(|(spec, typed)| {
                typed.field = SecretField::new();
                let secret = std::mem::replace(&mut typed.secret, Secret::new());
                (spec.key.clone(), secret)
            })
            .collect()
    }

    /// The secrets, if the card is ready; it waits from here on.
    fn submit(&mut self, now: Instant) -> Option<(RequestId, SecretReply)> {
        if !self.model().ready() {
            return None;
        }
        let reply = SecretReply::new(self.take_typed());
        self.sent_at = Some(now);
        self.answered = true;
        self.error = None;
        self.spin = 0.0;
        self.mark_stale();
        Some((self.id, reply))
    }

    /// Whether the card waits for the outcome of this connection and setting.
    fn waits_for(&self, request: &Request) -> bool {
        self.sent_at.is_some()
            && self.request.path == request.path
            && self.request.setting == request.setting
    }

    /// Asks `queued` on this same card, which was waiting: new fields, a full
    /// expiry and the guard window again.
    fn ask_again(&mut self, queued: Queued, now: Moment) {
        // NetworkManager leaves REQUEST_NEW out while it has retries left, so
        // asking again already means the secret failed; a VPN also asks again
        // for the server's second step, which is no failure.
        let failed = queued.request.request_new || !matches!(queued.request.kind, Kind::Vpn { .. });
        self.id = queued.id;
        self.request = queued.request;
        self.arrived = queued.arrived;
        self.error = failed.then_some(CardError::Wrong);
        self.focus = Focus::Field(0);
        self.sent_at = None;
        self.press_open = false;
        // The keyboard was proven before; if it is away now, it gets the
        // grace from here.
        let away = !self.clock.has_keyboard();
        self.clock = PromptClock::new(now);
        self.clock.committed(now);
        self.clock.keyboard_entered(now);
        if away {
            self.clock.keyboard_left(now);
        }
        self.wipe();
    }
}

/// What a key or a click asks the state to do after the borrow of the card
/// ends.
enum Act {
    None,
    Submit,
    Cancel,
}

/// What the loop keeps of the secret card.
pub struct NmSecretState {
    port: Box<dyn NmSecretPort>,
    origin: Instant,
    theme: Theme,
    reduced: bool,
    /// The session is locked: nothing is shown and every request is refused.
    locked: bool,
    outputs: Vec<Known>,
    gate: Gate,
    active: Option<Card>,
    /// The requests behind the card, in the gate's order.
    waiting: VecDeque<Queued>,
    /// Surfaces of an ended card, destroyed by [`NmSecretState::settle`].
    garbage: Vec<SurfaceId>,
    /// Notices raised by [`NmSecretState::settle`] once the session is
    /// unlocked, each once.
    notices: Vec<NmSecretNotice>,
    /// When a waiting request looks again for a moment to be shown.
    retry_at: Option<Instant>,
    /// Open while a card is up.
    dumpable: DumpableWindow,
}

impl std::fmt::Debug for NmSecretState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NmSecretState")
            .field("active", &self.active.as_ref().map(|c| c.id))
            .field("waiting", &self.waiting.len())
            .field("garbage", &self.garbage.len())
            .finish_non_exhaustive()
    }
}

impl NmSecretState {
    /// The state over `port`; every moment it is given is measured from
    /// `origin`.
    #[must_use]
    pub fn new(port: Box<dyn NmSecretPort>, origin: Instant, theme: Theme, reduced: bool) -> Self {
        NmSecretState {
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
    /// [`NmSecretState::shut_down`].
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

    /// Whether the card holds, or until [`NmSecretState::settle`] still has, a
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

    /// The locked state. The card and every waiting request end when the
    /// session locks; their notices wait for the unlock.
    pub fn set_locked(&mut self, locked: bool, ctx: &Ctx<'_>, host: &mut dyn NmSecretHost) {
        if self.locked == locked {
            return;
        }
        self.locked = locked;
        if locked {
            self.finish(Ending::Locked, ctx.now);
            while let Some(queued) = self.waiting.pop_front() {
                self.gate.dropped();
                self.refuse_locked(queued.id, queued.request);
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
    pub fn output_added(&mut self, info: &OutputInfo, host: &mut dyn NmSecretHost) {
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
                tracing::warn!(output = info.id.0, %err, "nm-secrets: no dim on the new output");
            }
        }
    }

    /// An output went away, its surfaces with it. The card on it ends; a dim
    /// on it is forgotten.
    pub fn output_removed(&mut self, id: OutputId, now: Instant) {
        self.outputs.retain(|known| known.id != id);
        let Some(card) = self.active.as_mut() else {
            return;
        };
        let card_gone = card.card().is_some_and(|s| s.output == id);
        // The runtime destroyed them: they are not the garbage's to destroy.
        card.surfaces.retain(|s| s.output != id);
        if card_gone {
            tracing::warn!("nm-secrets: the card's output went away");
            self.finish(Ending::Unshown, now);
        }
    }

    /// What the agent's worker told the loop.
    pub fn on_event(&mut self, ev: NmAgentEvent, ctx: &Ctx<'_>, host: &mut dyn NmSecretHost) {
        // A deadline that passed first decides first: a card whose wait is
        // over does not take a new request.
        self.tick(ctx.now);
        match ev {
            NmAgentEvent::Asked { id, request } => {
                let queued = Queued {
                    id,
                    request,
                    arrived: ctx.now,
                };
                self.asked(queued, ctx, host);
            }
            NmAgentEvent::Canceled { id } => self.canceled(id, ctx.now),
            NmAgentEvent::Settled { path } => {
                let settled = self
                    .active
                    .as_ref()
                    .is_some_and(|card| card.sent_at.is_some() && card.request.path == path);
                if settled {
                    self.finish(Ending::Answered, ctx.now);
                }
            }
            NmAgentEvent::Unsupported { name } => {
                self.note(NmSecretNotice::Unsupported { name });
            }
            // The worker ends its own requests when NetworkManager goes; the
            // card only follows the `Canceled` it sends.
            NmAgentEvent::Status(Status::Registered) => {
                tracing::debug!("nm-secrets: the agent is registered");
            }
            NmAgentEvent::Status(Status::Unregistered) => {
                tracing::warn!("nm-secrets: the agent is not registered");
            }
            // The worker is gone, maybe by a fault that withdrew nothing: no
            // answer can reach NetworkManager.
            NmAgentEvent::Status(Status::Unavailable(_)) => {
                self.finish(Ending::NmCanceled, ctx.now);
                for _ in self.waiting.drain(..) {
                    self.gate.dropped();
                }
            }
        }
        self.settle(ctx, host);
    }

    fn asked(&mut self, queued: Queued, ctx: &Ctx<'_>, host: &mut dyn NmSecretHost) {
        if self.locked {
            self.refuse_locked(queued.id, queued.request);
            return;
        }
        let now = self.moment(ctx.now);
        // Asked for another setting of the same connection, NetworkManager took
        // the secret the card waits on.
        if self.active.as_ref().is_some_and(|card| {
            card.sent_at.is_some()
                && card.request.path == queued.request.path
                && card.request.setting != queued.request.setting
        }) {
            self.finish(Ending::Answered, ctx.now);
        }
        if let Some(card) = self
            .active
            .as_mut()
            .filter(|card| card.waits_for(&queued.request))
        {
            card.ask_again(queued, now);
            if let Some(surface) = card.card() {
                host.request_redraw(surface.id);
            }
            return;
        }
        match self.gate.admit(ctx.now) {
            Admission::Show if self.can_show(host) => self.activate(queued, ctx, host),
            Admission::Show => {
                // Admitted, but another prompt has the keyboard or no output
                // is known: it waits at the front.
                self.gate.hold();
                self.waiting.push_front(queued);
            }
            Admission::Queue => self.waiting.push_back(queued),
            Admission::Refuse { notice } => self.refuse_limited(&queued, notice),
        }
    }

    /// NetworkManager withdrew request `id`: nothing is answered.
    fn canceled(&mut self, id: RequestId, now: Instant) {
        if self.active.as_ref().is_some_and(|card| card.id == id) {
            self.finish(Ending::NmCanceled, now);
        } else if let Some(at) = self.waiting.iter().position(|queued| queued.id == id) {
            self.waiting.remove(at);
            self.gate.dropped();
        }
    }

    /// Refuses a request the lock kept from being shown.
    fn refuse_locked(&mut self, id: RequestId, request: Request) {
        self.port.refuse(id);
        if !request.no_errors {
            self.note(NmSecretNotice::Locked { name: request.name });
        }
    }

    /// Refuses a request over the queue's limits.
    fn refuse_limited(&mut self, queued: &Queued, notice: bool) {
        tracing::warn!(
            notice,
            "nm-secrets: a request was refused by the queue's limits"
        );
        self.port.refuse(queued.id);
        if notice && !queued.request.no_errors {
            self.note(NmSecretNotice::Cooldown);
        }
    }

    fn note(&mut self, notice: NmSecretNotice) {
        if self.notices.len() < MAX_NOTICES && !self.notices.contains(&notice) {
            self.notices.push(notice);
        }
    }

    fn can_show(&self, host: &dyn NmSecretHost) -> bool {
        !self.locked && !host.prompt_elsewhere() && !self.outputs.is_empty()
    }

    /// Looks at the deadlines at `now`: the end of the wait for
    /// NetworkManager's word, or, while the card asks, its expiry, the
    /// keyboard proof, the loss grace and the first commit. A waiting request
    /// that grew too old ends without a card.
    pub fn tick(&mut self, now: Instant) {
        let moment = self.moment(now);
        if let Some(ending) = self.active.as_ref().and_then(|card| due(card, moment, now)) {
            if ending != Ending::Answered {
                tracing::warn!(?ending, "nm-secrets: the card ended unanswered");
            }
            self.finish(ending, now);
        }
        let port = &self.port;
        let gate = &mut self.gate;
        self.waiting.retain(|queued| {
            let live = now < queued.arrived + EXPIRE_AFTER;
            if !live {
                tracing::warn!("nm-secrets: a waiting request expired unshown");
                port.answer(queued.id, Err(Ending::Expired));
                gate.dropped();
            }
            live
        });
    }

    /// Takes the card down, its fields wiped, and returns the request it was
    /// asking; `None` when there is no card or its request was answered. The
    /// gate counts the card here, once, however many requests it showed.
    fn take_down(&mut self, ending: Ending, now: Instant) -> Option<(RequestId, Request)> {
        let mut card = self.active.take()?;
        card.wipe();
        self.dumpable.close();
        self.garbage.extend(card.surfaces.iter().map(|s| s.id));
        // The person gave a secret on this card: only their own cancel while
        // it asked again undoes that.
        let outcome = if card.answered && ending != Ending::Canceled {
            Outcome::Answered
        } else {
            ending.outcome()
        };
        self.gate.ended(outcome, now);
        card.sent_at.is_none().then_some((card.id, card.request))
    }

    /// Ends the card as `ending`: a request still asked is answered with it
    /// (not when NetworkManager withdrew it), and its notice is kept.
    fn finish(&mut self, ending: Ending, now: Instant) {
        let Some((id, request)) = self.take_down(ending, now) else {
            return;
        };
        if ending != Ending::NmCanceled {
            self.port.answer(id, Err(ending));
        }
        if request.no_errors {
            return;
        }
        match ending {
            Ending::Locked => self.note(NmSecretNotice::Locked { name: request.name }),
            Ending::Unshown => self.note(NmSecretNotice::Unshown { name: request.name }),
            Ending::Answered | Ending::Canceled | Ending::Expired | Ending::NmCanceled => {}
        }
    }

    /// Whether [`NmSecretState::settle`] has work: surfaces to destroy,
    /// notices to raise, or a waiting request whose moment to look again has
    /// come.
    #[must_use]
    pub fn needs_settle(&self, now: Instant) -> bool {
        !self.garbage.is_empty()
            || (!self.locked && !self.notices.is_empty())
            || (self.active.is_none()
                && !self.waiting.is_empty()
                && self.retry_at.is_some_and(|at| now >= at))
    }

    /// Destroys an ended card's surfaces, shows the next waiting request if
    /// it may be shown now, and raises the notices.
    pub fn settle(&mut self, ctx: &Ctx<'_>, host: &mut dyn NmSecretHost) {
        self.tick(ctx.now);
        for surface in self.garbage.drain(..) {
            host.destroy_surface(surface);
        }
        self.pump(ctx, host);
        if !self.locked {
            for notice in self.notices.drain(..) {
                host.nm_secret_notice(notice);
            }
        }
    }

    /// How long until something here can change on its own, for the app's
    /// timer; `None` when nothing is pending. The spinner is not counted: the
    /// card's own frames turn it.
    #[must_use]
    pub fn next_wake(&self, now: Instant) -> Option<Duration> {
        let until = |at: Instant| at.saturating_duration_since(now);
        let card = match self.active.as_ref() {
            Some(card) => match card.sent_at {
                Some(sent) => Some(until(sent + WAITING_FOR)),
                None => {
                    let moment = self.moment(now);
                    let clock = card
                        .clock
                        .next_deadline(moment)
                        .map(|at| at.saturating_sub(moment));
                    let map = (!card.committed).then(|| until(card.shown_at + MAP_TIMEOUT));
                    let expiry = Some(until(card.arrived + EXPIRE_AFTER));
                    [clock, map, expiry].into_iter().flatten().min()
                }
            },
            None => self
                .retry_at
                .filter(|_| !self.waiting.is_empty())
                .map(until),
        };
        let queue = self
            .waiting
            .iter()
            .map(|queued| until(queued.arrived + EXPIRE_AFTER))
            .min();
        [card, queue]
            .into_iter()
            .flatten()
            .min()
            .map(|wait| wait.max(Duration::from_millis(1)))
    }

    /// Shows the front waiting request when nothing stands in its way.
    fn pump(&mut self, ctx: &Ctx<'_>, host: &mut dyn NmSecretHost) {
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
                    if let Some(queued) = self.waiting.pop_front() {
                        self.activate(queued, ctx, host);
                    }
                }
                Next::Refuse { notice } => {
                    if let Some(queued) = self.waiting.pop_front() {
                        self.refuse_limited(&queued, notice);
                    }
                }
            }
        }
    }

    /// Maps the card of `queued`, which the gate just counted as shown.
    fn activate(&mut self, queued: Queued, ctx: &Ctx<'_>, host: &mut dyn NmSecretHost) {
        let target = ctx
            .focused_output
            .and_then(|name| self.outputs.iter().find(|known| known.name == name))
            .or_else(|| self.outputs.first())
            .map(|known| known.id);
        let Some(target) = target else {
            self.gate.hold();
            self.waiting.push_front(queued);
            return;
        };
        // Two exclusive overlays leave the choice to the compositor and
        // starve the keyboard proof.
        host.close_keyboard_surfaces();
        let mut surfaces = Vec::with_capacity(self.outputs.len());
        match host.create_surface(layer(NAMESPACE, target, KeyboardInteractivity::Exclusive)) {
            Ok(card) => surfaces.push(Surf::new(card, target, &self.theme, self.reduced)),
            Err(err) => tracing::warn!(%err, "nm-secrets: the card has no surface"),
        }
        let shown = !surfaces.is_empty();
        for known in self
            .outputs
            .iter()
            .filter(|known| shown && known.id != target)
        {
            match host.create_surface(layer(NAMESPACE, known.id, KeyboardInteractivity::None)) {
                Ok(dim) => surfaces.push(Surf::new(dim, known.id, &self.theme, self.reduced)),
                Err(err) => {
                    tracing::warn!(output = known.id.0, %err, "nm-secrets: no dim on this output");
                }
            }
        }
        self.dumpable.open();
        let mut card = Card {
            id: queued.id,
            error: queued.request.request_new.then_some(CardError::SavedFailed),
            request: queued.request,
            arrived: queued.arrived,
            typed: Vec::new(),
            awaiting_paste: false,
            focus: Focus::Field(0),
            sent_at: None,
            answered: false,
            surfaces,
            clock: PromptClock::new(self.moment(ctx.now)),
            shown_at: ctx.now,
            committed: false,
            enter_serial: None,
            press_open: false,
            spin: 0.0,
        };
        card.wipe();
        self.active = Some(card);
        if !shown {
            self.finish(Ending::Unshown, ctx.now);
        }
    }

    /// The duty ends or the shell exits: the card and every waiting request
    /// are refused, so NetworkManager may ask another agent, and every surface
    /// is destroyed.
    pub fn shut_down(&mut self, now: Instant, host: &mut dyn NmSecretHost) {
        if let Some((id, _)) = self.take_down(Ending::NmCanceled, now) {
            self.port.refuse(id);
        }
        for queued in self.waiting.drain(..) {
            self.port.refuse(queued.id);
            self.gate.dropped();
        }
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
                // What was typed is wiped now; typing waits for the keyboard
                // to return.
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
            // A repeat and the input method's text are never accepted.
            ev => {
                discard(ev);
                Act::None
            }
        };
        match act {
            Act::None => {}
            Act::Submit => {
                if let Some((id, reply)) = self.active.as_mut().and_then(|card| card.submit(now)) {
                    self.port.answer(id, Ok(reply));
                    outcome.redraw = true;
                }
            }
            Act::Cancel => {
                let sent = self.active.as_ref().is_some_and(|c| c.sent_at.is_some());
                // While it waits the request is answered: cancel only closes.
                self.finish(
                    if sent {
                        Ending::Answered
                    } else {
                        Ending::Canceled
                    },
                    now,
                );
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
            card.awaiting_paste && card.enter_serial.is_some() && card.phase() == Phase::Asking
        }) else {
            discard(ev);
            return;
        };
        card.awaiting_paste = false;
        let Focus::Field(index) = card.focus else {
            discard(ev);
            return;
        };
        let (Some(spec), Some(typed)) = (card.request.fields.get(index), card.typed.get_mut(index))
        else {
            discard(ev);
            return;
        };
        if !admits(spec, &typed.secret, &ev) {
            discard(ev);
            return;
        }
        if typed.field.handle(&mut typed.secret, ev) == SecretKey::Edited {
            card.error = None;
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
            return Act::Cancel;
        }
        if keysym == XKB_KEY_TAB || keysym == XKB_KEY_ISO_LEFT_TAB {
            discard(ev);
            card.focus = card.model().cycle(keysym == XKB_KEY_ISO_LEFT_TAB || shift);
            card.mark_stale();
            outcome.redraw = true;
            return Act::None;
        }
        let enter = matches!(keysym, XKB_KEY_RETURN | XKB_KEY_KP_ENTER);
        let activates = enter || keysym == XKB_KEY_SPACE;
        match card.focus {
            Focus::Cancel | Focus::Main => {
                discard(ev);
                match card.focus {
                    _ if !activates => Act::None,
                    Focus::Cancel => Act::Cancel,
                    // Submit asks whether the card is ready.
                    _ => Act::Submit,
                }
            }
            Focus::Field(_) if is_paste_chord(&ev) => {
                card.awaiting_paste = true;
                discard(ev);
                outcome.paste = true;
                Act::None
            }
            Focus::Field(_) if enter => {
                discard(ev);
                Act::Submit
            }
            Focus::Field(index) => {
                let asking = card.phase() == Phase::Asking;
                let (Some(spec), Some(typed)) =
                    (card.request.fields.get(index), card.typed.get_mut(index))
                else {
                    discard(ev);
                    return Act::None;
                };
                if !asking || !admits(spec, &typed.secret, &ev) {
                    discard(ev);
                    return Act::None;
                }
                if typed.field.handle(&mut typed.secret, ev) == SecretKey::Edited {
                    // The error spoke of the last secret, not of this one.
                    card.error = None;
                    card.mark_stale();
                    outcome.redraw = true;
                }
                Act::None
            }
        }
    }

    fn pointer(&mut self, ev: &InputEvent, now: Instant, outcome: &mut InputOutcome) -> Act {
        let moment = self.moment(now);
        let Some(card) = self.active.as_mut() else {
            return Act::None;
        };
        // While the card asks, a click waits for the keyboard and the guard
        // window as keys do; while it waits, cancel answers nothing and is
        // always open.
        let accepts = card.sent_at.is_some() || card.clock.accepts_key(moment);
        // Only the button that clicks: another one must not open a click that
        // began inside the guard.
        if matches!(ev, InputEvent::PointerPress { button, .. } if *button == BTN_LEFT) {
            card.press_open = accepts;
        }
        let open = accepts && card.press_open;
        let Some(surface) = card.surfaces.first_mut() else {
            return Act::None;
        };
        let (events, redraw) = surface.pointer(ev, now);
        outcome.redraw |= redraw;
        let parts = card.model().parts();
        let mut act = Act::None;
        for event in events {
            let UiEvent::Click(key) = event else {
                continue;
            };
            // Anywhere else, outside the card included: nothing.
            let Some(&part) = parts
                .iter()
                .find(|&&part| open && view::focus_key(part) == key)
            else {
                continue;
            };
            card.focus = part;
            act = match part {
                Focus::Field(_) => Act::None,
                Focus::Cancel => Act::Cancel,
                Focus::Main => Act::Submit,
            };
            card.mark_stale();
            outcome.redraw = true;
        }
        act
    }

    // ---- frames -------------------------------------------------------------------

    /// The first frame of the card after the compositor's configure: the
    /// keyboard proof starts (`size` is that frame's).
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

    /// Builds the surface's view when it is stale (or the spinner turned) and
    /// lays its tree out with `measure`. The frame and the tests share it.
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
        if let Some(sent) = card.sent_at {
            let spin = spinner_at(sent, now, reduced);
            if card.spin != spin {
                card.spin = spin;
                card.mark_stale();
            }
        }
        let surf = &card.surfaces[index];
        let stale = surf.needs_view(size, theme);
        // The keyboard is the card's, not its tree's: the field's line is lit
        // from the card's focus while the card has the keyboard.
        let focused = (matches!(card.focus, Focus::Field(_)) && card.clock.has_keyboard())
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
                crate::polkit::view::dim(size)
            }
        });
        card.surfaces[index].refresh(view, size, theme, reduced, now, measure, "nm-secrets");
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
        let deadline = self.next_wake(now);
        let reduced = self.reduced;
        let Some(card) = self.active.as_mut() else {
            return true;
        };
        let is_card = card.card().is_some_and(|c| c.id == cx.surface);
        let ring = (is_card && card.clock.has_keyboard())
            .then(|| ring_of(&card.model(), &theme))
            .flatten();
        let spinner = card
            .sent_at
            .filter(|_| is_card && !reduced)
            .map(|sent| spinner_wait(sent, now));
        let wake = [deadline, spinner].into_iter().flatten().min();
        let Some(surf) = card.surfaces.iter_mut().find(|s| s.id == cx.surface) else {
            return true;
        };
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

/// The ending that is due on `card` at `now` (`moment` on its clock).
fn due(card: &Card, moment: Moment, now: Instant) -> Option<Ending> {
    if let Some(sent) = card.sent_at {
        return (now >= sent + WAITING_FOR).then_some(Ending::Answered);
    }
    if now >= card.arrived + EXPIRE_AFTER {
        return Some(Ending::Expired);
    }
    match card.clock.due(moment) {
        Some(ClockEnding::IdleTimeout) => Some(Ending::Expired),
        // The proof or the grace: the card is not in front of the person.
        Some(_) => Some(Ending::Unshown),
        None => (!card.committed && now >= card.shown_at + MAP_TIMEOUT).then_some(Ending::Unshown),
    }
}

/// The focus ring for the card's focus: the focused node's key and the ring's
/// radius. A field has one only when its own line cannot mark its focus: with
/// an error under it.
fn ring_of(model: &CardModel<'_>, theme: &Theme) -> Option<(Key, f32)> {
    let radius = match model.focus {
        Focus::Field(index) if model.field_has_error(index) => theme.metrics.radius.field,
        Focus::Field(_) => return None,
        Focus::Cancel | Focus::Main => theme.control.capsule_height / 2.0,
    };
    Some((view::focus_key(model.focus), radius))
}

#[cfg(test)]
mod tests;
