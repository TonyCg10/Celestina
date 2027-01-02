//! The prompt state against fakes of its three boundaries: the agent (over the
//! real pure [`Queue`], so the queue's own limits are in play), the helper's
//! thread, and the app's host.

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use celestina_paint::{Rect, TextStyle, Theme};
use celestina_shell::polkit::{
    decode_line, Admission, CancelOutcome, Cookie, Ended, Ending, HelperLine, Identity, PamText,
    Promotion, Queue, Reply, Request, RequestId, FOCUS_GRACE, FOCUS_GUARD, IDLE_TIMEOUT,
    KEYBOARD_PROOF, REGRAB_GAP,
};
use celestina_ui::{Secret, SecretFieldState, ViewKind};
use celestina_wayland::{
    Anchoring, InputEvent, KeyboardInteractivity, Layer, LayerSpec, Modifiers, OutputId,
    OutputInfo, RuntimeError, SurfaceId,
};

use super::*;
use crate::polkit::view::{self, Focus};
use crate::providers::polkit::helper::{self, AnswerRefused, ConnectRefusal, HelperInput};
use crate::providers::Reaper;

const RETURN: u32 = 0xff0d;
const ESCAPE: u32 = 0xff1b;
const TAB: u32 = 0xff09;
const ACCOUNT_LINE: &str = "toni:x:1000:1000::/home/toni:/bin/zsh\n";

// ---- the agent ------------------------------------------------------------------------

struct FakeAgent {
    origin: Instant,
    queue: RefCell<Queue>,
    replies: RefCell<Vec<(RequestId, Reply)>>,
    ends: RefCell<Vec<(Ending, bool)>>,
    /// The request each `end_active` named.
    ended_ids: RefCell<Vec<RequestId>>,
    /// The agent never hears of the lock (the state must not depend on it).
    deaf: Cell<bool>,
    /// polkitd cancels the request right after the agent promoted it.
    race_cancel: Cell<bool>,
}

impl FakeAgent {
    fn new(origin: Instant) -> Rc<FakeAgent> {
        let mut queue = Queue::new();
        queue.set_duty(true);
        Rc::new(FakeAgent {
            origin,
            queue: RefCell::new(queue),
            replies: RefCell::new(Vec::new()),
            ends: RefCell::new(Vec::new()),
            ended_ids: RefCell::new(Vec::new()),
            deaf: Cell::new(false),
            race_cancel: Cell::new(false),
        })
    }

    fn moment(&self, at: Instant) -> Duration {
        at.saturating_duration_since(self.origin)
    }

    /// What `BeginAuthentication` does at the agent: admit or refuse.
    fn admit(&self, request: Request, now: Instant) -> Option<PolkitEvent> {
        let id = request.id();
        match self.queue.borrow_mut().admit(request, self.moment(now)) {
            Admission::Accepted => Some(PolkitEvent::Admitted(id)),
            Admission::Refused(refusal) => {
                self.replies.borrow_mut().push((id, refusal.reply()));
                None
            }
        }
    }

    /// What `CancelAuthentication` does at the agent.
    fn cancel(&self, cookie: &str, now: Instant) -> Option<PolkitEvent> {
        let cookie = Cookie::new(cookie).ok()?;
        let outcome = self.queue.borrow_mut().cancel(&cookie, self.moment(now));
        match outcome {
            CancelOutcome::Unknown => None,
            CancelOutcome::Waiting(id) => {
                self.replies.borrow_mut().push((id, Reply::Cancelled));
                None
            }
            CancelOutcome::Active(Ended { id, reply, .. }) => {
                if let Some(reply) = reply {
                    self.replies.borrow_mut().push((id, reply));
                }
                Some(PolkitEvent::Ended {
                    id,
                    ending: Ending::CancelledByPolkit,
                })
            }
        }
    }

    fn replies(&self) -> Vec<(RequestId, Reply)> {
        self.replies.borrow().clone()
    }

    fn ends(&self) -> Vec<(Ending, bool)> {
        self.ends.borrow().clone()
    }

    fn ended_ids(&self) -> Vec<RequestId> {
        self.ended_ids.borrow().clone()
    }
}

impl AgentPort for Rc<FakeAgent> {
    fn set_locked(&self, locked: bool) {
        if !self.deaf.get() {
            self.queue.borrow_mut().set_locked(locked);
        }
    }

    fn waiting(&self) -> bool {
        self.queue.borrow().waiting_len() > 0
    }

    fn promote(&self, now: Instant) -> Promotion {
        let promotion = self.queue.borrow_mut().promote(self.moment(now));
        if let Promotion::Refused { id, refusal } = promotion {
            self.replies.borrow_mut().push((id, refusal.reply()));
        }
        if let (Promotion::Show(_), true) = (&promotion, self.race_cancel.get()) {
            // polkitd's cancel won the race for the table.
            let moment = self.moment(now);
            let _ = self
                .queue
                .borrow_mut()
                .end_active(Ending::CancelledByPolkit, false, moment);
        }
        promotion
    }

    fn prompt(&self, id: RequestId) -> Option<Prompt> {
        let queue = self.queue.borrow();
        let request = queue.active().filter(|r| r.id() == id)?;
        let display = request.display();
        Some(Prompt {
            id,
            message: display.message.to_owned(),
            action_id: display.action_id.to_owned(),
            account: display.account.to_owned(),
        })
    }

    fn helper_input(&self, id: RequestId) -> Option<HelperInput> {
        let queue = self.queue.borrow();
        let request = queue.active().filter(|r| r.id() == id)?;
        HelperInput::from_request(request)
    }

    fn end_active(
        &self,
        id: RequestId,
        ending: Ending,
        attempted: bool,
        now: Instant,
    ) -> Option<Ended> {
        self.ends.borrow_mut().push((ending, attempted));
        self.ended_ids.borrow_mut().push(id);
        if self.queue.borrow().active().map(Request::id) != Some(id) {
            return None;
        }
        let ended = self
            .queue
            .borrow_mut()
            .end_active(ending, attempted, self.moment(now))?;
        if let Some(reply) = ended.reply {
            self.replies.borrow_mut().push((ended.id, reply));
        }
        Some(ended)
    }

    fn retire(self: Box<Self>) -> Reaper {
        Reaper::default()
    }
}

// ---- the helper ---------------------------------------------------------------------------

#[derive(Default)]
struct HelperLog {
    spawned: Vec<(RequestId, String)>,
    answers: Vec<Vec<u8>>,
    cancelled: usize,
    /// A cancelled thread that still holds its secret keeps the window's
    /// hold until the test lets it go.
    keep_holds: bool,
    holds: Vec<crate::polkit::dumpable::DumpHold>,
}

struct FakeHelpers {
    log: Rc<RefCell<HelperLog>>,
    fail: Rc<Cell<bool>>,
}

impl HelperSpawner for FakeHelpers {
    fn spawn(&self, id: RequestId, input: HelperInput) -> io::Result<Box<dyn HelperHandle>> {
        if self.fail.get() {
            return Err(io::Error::other("no thread"));
        }
        self.log
            .borrow_mut()
            .spawned
            .push((id, input.user().to_owned()));
        Ok(Box::new(FakeHandle(Rc::clone(&self.log))))
    }
}

struct FakeHandle(Rc<RefCell<HelperLog>>);

impl HelperHandle for FakeHandle {
    fn answer(&self, secret: Secret) -> Result<(), AnswerRefused> {
        let mut bytes = Vec::new();
        assert!(secret.write_line_to(&mut bytes).is_ok());
        self.0.borrow_mut().answers.push(bytes);
        Ok(())
    }

    fn cancel(self: Box<Self>, hold: crate::polkit::dumpable::DumpHold) {
        let mut log = self.0.borrow_mut();
        log.cancelled += 1;
        if log.keep_holds {
            log.holds.push(hold);
        }
    }
}

/// The real helper thread over a connector that only counts: what the loop
/// would open of PAM, and when. It never reaches a socket.
struct CountingHelpers {
    connects: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
}

impl HelperSpawner for CountingHelpers {
    fn spawn(&self, _id: RequestId, input: HelperInput) -> io::Result<Box<dyn HelperHandle>> {
        let connects = Arc::clone(&self.connects);
        let helper = helper::spawn_for_tests::<Secret>(
            input,
            |_| true,
            &self.shutdown,
            move |_| {
                connects.fetch_add(1, Ordering::AcqRel);
                Err(ConnectRefusal::ListenerNotTrusted)
            },
        )?;
        Ok(Box::new(helper))
    }
}

// ---- the host -------------------------------------------------------------------------------

#[derive(Default)]
struct FakeHost {
    next: u32,
    created: Vec<(SurfaceId, LayerSpec)>,
    destroyed: Vec<SurfaceId>,
    redraws: Vec<SurfaceId>,
    keyboard_closed: usize,
    notices: Vec<Notice>,
    refuse_output: Option<OutputId>,
    /// The keyring's card holds the keyboard.
    elsewhere: bool,
}

impl PromptHost for FakeHost {
    fn create_surface(&mut self, spec: LayerSpec) -> Result<SurfaceId, RuntimeError> {
        if let Some(output) = spec
            .output
            .filter(|output| self.refuse_output == Some(*output))
        {
            return Err(RuntimeError::UnknownOutput(output));
        }
        self.next += 1;
        let id = SurfaceId(100 + self.next);
        self.created.push((id, spec));
        Ok(id)
    }

    fn destroy_surface(&mut self, id: SurfaceId) {
        self.destroyed.push(id);
    }

    fn request_redraw(&mut self, id: SurfaceId) {
        self.redraws.push(id);
    }

    fn close_keyboard_surfaces(&mut self) {
        self.keyboard_closed += 1;
    }

    fn notice(&mut self, notice: Notice) {
        self.notices.push(notice);
    }

    fn prompt_elsewhere(&self) -> bool {
        self.elsewhere
    }
}

// ---- the fixture ----------------------------------------------------------------------------

const SIZE: (f32, f32) = (1280.0, 800.0);

struct Fx {
    state: PolkitState,
    agent: Rc<FakeAgent>,
    log: Rc<RefCell<HelperLog>>,
    spawn_fails: Rc<Cell<bool>>,
    host: FakeHost,
    t0: Instant,
    number: u64,
}

fn pam(line: &str) -> PamText {
    match decode_line(line.as_bytes()) {
        Ok(HelperLine::PromptSecret(text) | HelperLine::Error(text) | HelperLine::Info(text)) => {
            text
        }
        other => panic!("not a text line: {other:?}"),
    }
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

impl Fx {
    fn new() -> Fx {
        let log = Rc::new(RefCell::new(HelperLog::default()));
        let spawn_fails = Rc::new(Cell::new(false));
        let helpers = FakeHelpers {
            log: Rc::clone(&log),
            fail: Rc::clone(&spawn_fails),
        };
        Fx::build(Box::new(helpers), log, spawn_fails)
    }

    /// A fixture over the real helper thread and a connector that counts.
    fn counting() -> (Fx, Arc<AtomicUsize>) {
        let connects = Arc::new(AtomicUsize::new(0));
        let helpers = CountingHelpers {
            connects: Arc::clone(&connects),
            shutdown: Arc::new(AtomicBool::new(false)),
        };
        let log = Rc::new(RefCell::new(HelperLog::default()));
        let fx = Fx::build(Box::new(helpers), log, Rc::new(Cell::new(false)));
        (fx, connects)
    }

    fn build(
        helpers: Box<dyn HelperSpawner>,
        log: Rc<RefCell<HelperLog>>,
        spawn_fails: Rc<Cell<bool>>,
    ) -> Fx {
        let t0 = Instant::now();
        let agent = FakeAgent::new(t0);
        let mut state = PolkitState::new(
            Box::new(Rc::clone(&agent)),
            helpers,
            t0,
            Theme::dark(),
            false,
        );
        let mut host = FakeHost::default();
        state.output_added(&info(1, "DP-1"), &mut host);
        state.output_added(&info(2, "HDMI-A-1"), &mut host);
        Fx {
            state,
            agent,
            log,
            spawn_fails,
            host,
            t0,
            number: 0,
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

    fn request(&mut self, cookie: &str, message: &str) -> Request {
        self.number += 1;
        match Request::new(
            RequestId::new(self.number),
            cookie,
            "org.example.Run_Thing",
            message,
            &[Identity::User(1000)],
            1000,
            ACCOUNT_LINE,
        ) {
            Ok(request) => request,
            Err(refusal) => panic!("a valid request was refused: {refusal:?}"),
        }
    }

    /// `BeginAuthentication` for `cookie` at `ms`.
    fn admit(&mut self, ms: u64, cookie: &str, message: &str) -> RequestId {
        let request = self.request(cookie, message);
        let id = request.id();
        if let Some(event) = self.agent.admit(request, self.at(ms)) {
            let ctx = self.ctx(ms);
            self.state.on_event(event, &ctx, &mut self.host);
        }
        id
    }

    /// A request shown at 0 ms whose card committed at 10 ms.
    fn show(&mut self) -> RequestId {
        let id = self.admit(0, "cookie-1", "Run a program as root");
        self.commit(10);
        id
    }

    fn commit(&mut self, ms: u64) {
        let card = self.card();
        self.state.surface_committed(card, SIZE, self.at(ms));
    }

    fn card(&self) -> SurfaceId {
        match self.state.card_surface() {
            Some(card) => card,
            None => panic!("no prompt is up"),
        }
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

    fn key(&mut self, serial: u32, keysym: u32, text: Option<&str>, ms: u64) -> InputOutcome {
        let card = self.card();
        let ev = InputEvent::Key {
            keysym,
            code: 0,
            utf8: text.map(str::to_owned),
            modifiers: Modifiers::default(),
            pressed: true,
            serial,
        };
        self.state.input(card, ev, self.at(ms))
    }

    fn typed(&mut self, serial: u32, text: &str, ms: u64) {
        let mut serial = serial;
        for c in text.chars() {
            let s = c.to_string();
            self.key(serial, u32::from(c), Some(&s), ms);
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

    fn helper(&mut self, id: RequestId, event: HelperEvent, ms: u64) {
        let ctx = self.ctx(ms);
        self.state.on_helper(id, event, &ctx, &mut self.host);
    }

    /// The card has the keyboard (enter at 100 ms, serial 10), the guard
    /// window has passed (500 ms) and the card is ready to type. PAM has not
    /// been asked anything, and has not asked anything: the conversation opens
    /// only when the person submits.
    fn ready(&mut self) -> RequestId {
        let id = self.show();
        self.enter(10, 100);
        self.tick(100 + FOCUS_GUARD.as_millis() as u64);
        id
    }

    fn answers(&self) -> Vec<Vec<u8>> {
        self.log.borrow().answers.clone()
    }

    fn spawned(&self) -> usize {
        self.log.borrow().spawned.len()
    }

    fn is_up(&self) -> bool {
        self.state.card_surface().is_some()
    }

    fn texts(&self) -> Vec<String> {
        let Some(active) = self.state.active.as_ref() else {
            return Vec::new();
        };
        let view = view::card_surface(&Theme::dark(), SIZE, &active.model());
        let mut out = Vec::new();
        collect(&view, &mut out);
        out
    }

    fn card_view(&self) -> celestina_ui::View {
        let Some(active) = self.state.active.as_ref() else {
            panic!("no prompt is up");
        };
        view::card_surface(&Theme::dark(), SIZE, &active.model())
    }

    fn lay_out_card(&mut self, ms: u64) {
        let card = self.card();
        let theme = Theme::dark();
        assert!(self
            .state
            .lay_out(card, SIZE, &theme, self.at(ms), fake_measure));
    }

    fn exclusive_surfaces(&self) -> usize {
        self.host
            .created
            .iter()
            .filter(|(_, spec)| spec.keyboard == KeyboardInteractivity::Exclusive)
            .count()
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

fn spec_of(host: &FakeHost, surface: SurfaceId) -> LayerSpec {
    match host.created.iter().find(|(id, _)| *id == surface) {
        Some((_, spec)) => spec.clone(),
        None => panic!("surface {surface:?} was never created"),
    }
}

// ---- activation and surfaces ----------------------------------------------------------------------

#[test]
fn the_card_goes_on_the_focused_output_with_the_exclusive_keyboard_and_the_one_namespace() {
    let mut fx = Fx::new();
    fx.show();
    let spec = spec_of(&fx.host, fx.card());
    assert_eq!(
        spec,
        LayerSpec {
            output: Some(OutputId(2)),
            namespace: "celestina-polkit-prompt",
            layer: Layer::Overlay,
            anchor: Anchoring::Fill,
            size: (0, 0),
            exclusive_zone: -1,
            keyboard: KeyboardInteractivity::Exclusive,
        }
    );
    assert_eq!(NAMESPACE, "celestina-polkit-prompt", "the niri rule's name");
    assert_eq!(fx.exclusive_surfaces(), 1);
}

#[test]
fn without_a_focused_output_the_first_one_takes_the_card() {
    let mut fx = Fx::new();
    let request = fx.request("cookie-1", "m");
    let id = request.id();
    let event = fx.agent.admit(request, fx.at(0));
    assert_eq!(event, Some(PolkitEvent::Admitted(id)));
    let ctx = Ctx {
        now: fx.at(0),
        focused_output: Some("DP-9"),
    };
    fx.state
        .on_event(PolkitEvent::Admitted(id), &ctx, &mut fx.host);
    assert_eq!(spec_of(&fx.host, fx.card()).output, Some(OutputId(1)));
}

#[test]
fn other_outputs_get_dimming_surfaces_without_the_keyboard() {
    let mut fx = Fx::new();
    fx.show();
    assert_eq!(fx.host.created.len(), 2);
    let (dim, spec) = &fx.host.created[1];
    assert_ne!(*dim, fx.card());
    assert_eq!(spec.output, Some(OutputId(1)));
    assert_eq!(spec.keyboard, KeyboardInteractivity::None);
    assert_eq!(spec.namespace, NAMESPACE);
    assert_eq!(spec.layer, Layer::Overlay);
    assert_eq!(spec.anchor, Anchoring::Fill);
    assert_eq!(spec.exclusive_zone, -1);
    // A press on a dim changes nothing.
    let outcome = fx.state.input(
        *dim,
        InputEvent::PointerPress {
            x: 5.0,
            y: 5.0,
            button: 0x110,
            serial: 3,
        },
        fx.at(50),
    );
    assert_eq!(outcome, InputOutcome::default());
    assert!(fx.is_up());
}

#[test]
fn a_new_output_gets_a_dimming_surface() {
    let mut fx = Fx::new();
    fx.show();
    let before = fx.host.created.len();
    fx.state.output_added(&info(3, "eDP-1"), &mut fx.host);
    assert_eq!(fx.host.created.len(), before + 1);
    let (_, spec) = &fx.host.created[before];
    assert_eq!(spec.output, Some(OutputId(3)));
    assert_eq!(spec.keyboard, KeyboardInteractivity::None);
    // Its removal ends nothing: it is only a dim.
    fx.state.output_removed(OutputId(3), fx.at(60));
    assert!(fx.is_up());
    assert!(!fx.state.needs_settle(fx.at(60)));
    // And an output that appears with no prompt up is only remembered.
    let mut idle = Fx::new();
    idle.state.output_added(&info(4, "DP-2"), &mut idle.host);
    assert!(idle.host.created.is_empty());
}

#[test]
fn other_keyboard_surfaces_are_closed_when_a_prompt_activates_and_refused_until_it_ends() {
    let mut fx = Fx::new();
    assert!(!fx.state.keyboard_claimed());
    fx.ready();
    assert_eq!(fx.host.keyboard_closed, 1, "closed once, before the card");
    assert!(fx.state.keyboard_claimed(), "the app opens none meanwhile");
    // It ends; the surfaces still stand until settled, so still refused.
    let outcome = fx.key(11, ESCAPE, None, 700);
    assert!(outcome.settle);
    assert!(fx.state.keyboard_claimed());
    fx.settle(701);
    assert!(!fx.state.keyboard_claimed(), "free again once it is gone");
}

#[test]
fn a_waiting_request_is_not_shown_while_another_prompt_holds_the_keyboard() {
    let mut fx = Fx::new();
    fx.host.elsewhere = true;
    let id = fx.admit(0, "cookie-1", "m");
    assert!(fx.host.created.is_empty(), "nothing was mapped");
    assert!(!fx.is_up());
    assert!(fx.agent.replies().is_empty(), "the request still waits");
    assert_eq!(fx.state.next_wake(fx.at(0)), Some(REGRAB_GAP));
    assert!(!fx.state.needs_settle(fx.at(1)));
    // Still held at the retry: still waiting.
    let retry = REGRAB_GAP.as_millis() as u64;
    assert!(fx.state.needs_settle(fx.at(retry)));
    fx.settle(retry);
    assert!(fx.host.created.is_empty());
    // The other prompt is gone: the next settle shows it.
    fx.host.elsewhere = false;
    fx.settle(2 * retry);
    assert!(fx.is_up());
    assert_eq!(fx.exclusive_surfaces(), 1);
    assert!(fx.agent.ended_ids().is_empty());
    assert_eq!(
        fx.agent.queue.borrow().active().map(Request::id),
        Some(id),
        "the waiting request is the one shown"
    );
}

#[test]
fn the_other_prompt_holding_the_keyboard_arms_no_tight_retry() {
    let mut fx = Fx::new();
    // A prompt ended long ago: the regrab gap from its end is past.
    fx.ready();
    fx.key(11, ESCAPE, None, 700);
    fx.settle(701);
    assert!(!fx.is_up());
    let later = 60_000;
    // The other card is up and nothing waits here: no retry at all.
    fx.host.elsewhere = true;
    fx.settle(later);
    assert_eq!(fx.state.next_wake(fx.at(later)), None, "an empty queue");
    assert!(!fx.state.needs_settle(fx.at(later + 1)));
    // A request waits: it looks again a whole gap later, not at once.
    fx.admit(later + 10, "cookie-2", "m");
    assert!(!fx.is_up());
    assert_eq!(fx.state.next_wake(fx.at(later + 10)), Some(REGRAB_GAP));
    assert!(!fx.state.needs_settle(fx.at(later + 11)));
}

#[test]
fn locked_session_refuses_without_mapping() {
    let mut fx = Fx::new();
    // Admitted while unlocked, locked before the loop maps it.
    let request = fx.request("cookie-1", "m");
    let id = request.id();
    let event = fx.agent.admit(request, fx.at(0));
    fx.state.set_locked(true, fx.at(1));
    if let Some(event) = event {
        let ctx = fx.ctx(2);
        fx.state.on_event(event, &ctx, &mut fx.host);
    }
    assert!(fx.host.created.is_empty(), "nothing was mapped");
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert!(!fx.state.keyboard_claimed());
    // And a request while locked is refused at the agent, never shown.
    let second = fx.admit(10, "cookie-2", "m");
    assert_eq!(fx.agent.replies().last(), Some(&(second, Reply::Cancelled)));
    assert!(fx.host.created.is_empty());
}

#[test]
fn the_state_fails_closed_on_its_own_when_the_agent_never_heard_of_the_lock() {
    let mut fx = Fx::new();
    fx.agent.deaf.set(true);
    let request = fx.request("cookie-1", "m");
    let id = request.id();
    let event = fx.agent.admit(request, fx.at(0));
    fx.state.set_locked(true, fx.at(1));
    if let Some(event) = event {
        let ctx = fx.ctx(2);
        fx.state.on_event(event, &ctx, &mut fx.host);
    }
    assert!(fx.host.created.is_empty(), "never mapped while locked");
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.agent.ends(), vec![(Ending::NotShown, false)]);
    assert!(fx.host.notices.is_empty());
}

#[test]
fn locking_the_session_ends_a_shown_prompt_at_once() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.state.set_locked(true, fx.at(800));
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.log.borrow().cancelled, 1, "the socket closed");
    fx.settle(801);
    assert_eq!(fx.host.destroyed.len(), 2);
    assert!(fx.host.notices.is_empty(), "no notice over a lock screen");
}

#[test]
fn a_surface_the_runtime_refuses_cancels_the_request_with_a_notice() {
    let mut fx = Fx::new();
    fx.host.refuse_output = Some(OutputId(2));
    let id = fx.admit(0, "cookie-1", "m");
    assert!(fx.host.created.is_empty());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    fx.settle(1);
    assert_eq!(fx.host.notices, vec![Notice::PromptCouldNotBeShown]);
}

// ---- the keyboard proof, F-6 -----------------------------------------------------------------------

#[test]
fn keyboard_proof_failure_cancels_and_raises_the_notice() {
    let mut fx = Fx::new();
    let id = fx.show();
    fx.tick(10 + KEYBOARD_PROOF.as_millis() as u64 - 1);
    assert!(fx.is_up(), "inside the proof");
    fx.tick(10 + KEYBOARD_PROOF.as_millis() as u64);
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.agent.ends(), vec![(Ending::PromptUnavailable, false)]);
    assert_eq!(fx.spawned(), 0, "no helper connection was ever opened");
    fx.settle(700);
    assert_eq!(fx.host.destroyed.len(), 2, "the card and the dim go");
    assert_eq!(fx.host.notices, vec![Notice::PromptCouldNotBeShown]);
}

#[test]
fn the_compositor_closing_the_cards_output_before_the_first_enter_cancels_without_a_helper() {
    let mut fx = Fx::new();
    let id = fx.show();
    let card = fx.card();
    // The runtime destroyed the card's surface with its output.
    fx.state.output_removed(OutputId(2), fx.at(50));
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.spawned(), 0);
    fx.settle(51);
    assert!(
        !fx.host.destroyed.contains(&card),
        "a surface the runtime already destroyed is not destroyed twice"
    );
    assert_eq!(fx.host.destroyed.len(), 1, "only the dim");
    assert_eq!(fx.host.notices, vec![Notice::PromptCouldNotBeShown]);
}

#[test]
fn a_card_the_compositor_never_configures_is_given_up() {
    let mut fx = Fx::new();
    let id = fx.admit(0, "cookie-1", "m");
    fx.tick(MAP_TIMEOUT.as_millis() as u64 - 1);
    assert!(fx.is_up());
    assert_eq!(fx.state.next_wake(fx.at(0)), Some(MAP_TIMEOUT));
    fx.tick(MAP_TIMEOUT.as_millis() as u64);
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
}

#[test]
fn the_helper_opens_only_after_the_enter_and_the_guard_window() {
    let mut fx = Fx::new();
    fx.show();
    fx.tick(300);
    assert_eq!(fx.spawned(), 0, "no enter yet");
    fx.enter(10, 100);
    fx.tick(100 + FOCUS_GUARD.as_millis() as u64 - 1);
    assert_eq!(fx.spawned(), 0, "inside the guard window");
    fx.tick(100 + FOCUS_GUARD.as_millis() as u64);
    assert_eq!(fx.spawned(), 1);
    assert_eq!(fx.log.borrow().spawned[0].1, "toni");
    fx.tick(2_000);
    assert_eq!(fx.spawned(), 1, "once");
}

#[test]
fn an_unreachable_helper_ends_the_request_failed() {
    let mut fx = Fx::new();
    fx.spawn_fails.set(true);
    let id = fx.show();
    fx.enter(10, 100);
    fx.tick(500);
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Failed)]);
    // F-11: the card closes with a problem notice (a banner takes no keyboard).
    fx.settle(500);
    assert_eq!(fx.host.notices, vec![Notice::HelperUnavailable]);
}

#[test]
fn a_helper_socket_that_is_not_trusted_ends_the_request_failed_with_the_notice() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.helper(id, HelperEvent::Ended(Ending::HelperUnreachable), 700);
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Failed)]);
    assert_eq!(fx.host.notices, vec![Notice::HelperUnavailable]);
}

/// The warning that a request was cancelled unshown is the one a client that
/// suppressed the prompt must not be able to hide, so it is raised when there
/// was something to say: not when polkitd had cancelled the request first.
#[test]
fn no_notice_is_raised_for_a_request_polkitd_had_already_cancelled() {
    // Cancelled between the card being mapped and the loop giving it up.
    let mut fx = Fx::new();
    fx.admit(0, "cookie-1", "m");
    assert!(fx.agent.cancel("cookie-1", fx.at(100)).is_some());
    fx.tick(MAP_TIMEOUT.as_millis() as u64);
    assert!(!fx.is_up());
    assert!(fx.host.notices.is_empty(), "{:?}", fx.host.notices);

    // Cancelled between the agent promoting it and the loop asking for its text.
    let mut fx = Fx::new();
    fx.agent.race_cancel.set(true);
    fx.admit(0, "cookie-1", "m");
    assert!(!fx.is_up());
    assert!(fx.host.notices.is_empty(), "{:?}", fx.host.notices);
}

// ---- the guard window and the serials -----------------------------------------------------------------

#[test]
fn keys_inside_the_guard_window_are_ignored() {
    let mut fx = Fx::new();
    fx.ready();
    // The keyboard goes and comes back: a new guard window opens with asking
    // still true, so only the window can drop what is typed in it.
    fx.leave(700);
    fx.enter(30, 800);
    fx.typed(31, "q", 900);
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
    fx.typed(32, "z", 800 + FOCUS_GUARD.as_millis() as u64);
    assert!(matches!(
        fx.state.field_state(),
        Some(SecretFieldState::HasContent { .. })
    ));
    fx.key(33, RETURN, None, 1_300);
    assert_eq!(fx.answers(), vec![b"z\n".to_vec()]);
}

#[test]
fn a_key_pressed_before_the_enter_is_ignored() {
    let mut fx = Fx::new();
    fx.ready();
    // Older serials: a key held from before the enter, and one from before the
    // serial counter wrapped.
    fx.typed(9, "a", 700);
    fx.typed(u32::MAX, "c", 700);
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
    fx.typed(11, "b", 700);
    fx.key(12, RETURN, None, 700);
    assert_eq!(fx.answers(), vec![b"b\n".to_vec()]);
}

#[test]
fn enter_on_an_empty_field_is_ignored() {
    let mut fx = Fx::new();
    fx.ready();
    let outcome = fx.key(11, RETURN, None, 700);
    assert_eq!(outcome, InputOutcome::default());
    assert!(fx.answers().is_empty());
    assert!(fx.is_up());
}

#[test]
fn typing_before_the_card_is_ready_is_dropped() {
    let mut fx = Fx::new();
    fx.show();
    fx.typed(9, "no-keyboard", 50);
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
    fx.enter(10, 100);
    fx.typed(11, "early", 300);
    assert_eq!(
        fx.state.field_state(),
        Some(SecretFieldState::Empty),
        "inside the guard window"
    );
    fx.tick(100 + FOCUS_GUARD.as_millis() as u64);
    fx.typed(20, "x", 700);
    assert!(matches!(
        fx.state.field_state(),
        Some(SecretFieldState::HasContent { .. })
    ));
}

/// The cause of the faillock bug lived here: the card used to wait for PAM's
/// first prompt, which meant the helper's socket was already open (and PAM
/// waiting for input) while the person read the card, so any dismissal closed
/// it on PAM. The card is ready as soon as the keyboard is proven, with its
/// own generic label, and PAM has not been contacted.
#[test]
fn the_card_is_ready_to_type_without_a_pam_prompt() {
    let (mut fx, connects) = Fx::counting();
    fx.show();
    fx.enter(10, 100);
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.phase),
        Some(Phase::Preparing),
        "the keyboard is not proven yet"
    );
    fx.tick(100 + FOCUS_GUARD.as_millis() as u64);
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.phase),
        Some(Phase::Asking),
        "ready as soon as the keyboard and the guard window allow"
    );
    assert!(
        fx.texts()
            .contains(&copy::POLKIT_PASSWORD_PROMPT.to_owned()),
        "the card's own label: {:?}",
        fx.texts()
    );
    assert!(!fx.texts().contains(&copy::POLKIT_PREPARING.to_owned()));
    fx.typed(11, "pw", 700);
    assert!(matches!(
        fx.state.field_state(),
        Some(SecretFieldState::HasContent { .. })
    ));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        connects.load(Ordering::Acquire),
        0,
        "ready to type, and PAM not contacted"
    );
}

/// Every way a prompt ends before the person submitted: the thread of the
/// helper exists, holds no socket, and the connector was never called.
#[test]
fn cancelling_before_any_submit_opens_no_helper_connection_by_any_route() {
    type Route = fn(&mut Fx, RequestId);
    let routes: [(&str, Route); 11] = [
        ("Escape", |fx, _| {
            fx.key(11, ESCAPE, None, 800);
        }),
        ("the cancel control", |fx, _| {
            fx.key(11, TAB, None, 800);
            fx.key(12, TAB, None, 810);
            fx.key(13, RETURN, None, 820);
        }),
        ("the idle timeout", |fx, _| {
            fx.tick(10 + IDLE_TIMEOUT.as_millis() as u64);
        }),
        ("the loss of the keyboard", |fx, _| {
            fx.leave(1_000);
            fx.tick(1_000 + FOCUS_GRACE.as_millis() as u64);
        }),
        ("polkitd's own cancel", |fx, _| {
            if let Some(event) = fx.agent.cancel("cookie-1", fx.at(800)) {
                let ctx = fx.ctx(800);
                fx.state.on_event(event, &ctx, &mut fx.host);
            }
        }),
        ("polkitd restarting", |fx, id| {
            let ctx = fx.ctx(800);
            let event = PolkitEvent::Ended {
                id,
                ending: Ending::OwnerChanged,
            };
            fx.state.on_event(event, &ctx, &mut fx.host);
        }),
        ("the duty switched off", |fx, _| {
            let mut host = std::mem::take(&mut fx.host);
            fx.state.shut_down(fx.at(800), &mut host);
            fx.host = host;
        }),
        ("the session locking", |fx, _| {
            fx.state.set_locked(true, fx.at(800));
        }),
        ("the card's output going away", |fx, _| {
            fx.state.output_removed(OutputId(2), fx.at(800));
        }),
        ("the state dropped with the card up", |fx, _| {
            fx.state = PolkitState::new(
                Box::new(NoAgent),
                Box::new(FakeHelpers {
                    log: Rc::new(RefCell::new(HelperLog::default())),
                    fail: Rc::new(Cell::new(false)),
                }),
                fx.t0,
                Theme::dark(),
                false,
            );
        }),
        ("Escape with another request waiting", |fx, _| {
            fx.admit(700, "cookie-2", "second");
            fx.key(11, ESCAPE, None, 800);
        }),
    ];
    for (name, route) in routes {
        let (mut fx, connects) = Fx::counting();
        let id = fx.ready();
        route(&mut fx, id);
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(
            connects.load(Ordering::Acquire),
            0,
            "{name}: PAM was contacted although nothing was submitted"
        );
        assert!(fx.answers().is_empty());
    }
}

#[test]
fn the_helper_connects_only_when_the_first_secret_is_submitted() {
    let (mut fx, connects) = Fx::counting();
    fx.ready();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(connects.load(Ordering::Acquire), 0);
    fx.typed(11, "pw", 700);
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(connects.load(Ordering::Acquire), 0, "typed, not submitted");
    fx.key(13, RETURN, None, 710);
    let until = Instant::now() + Duration::from_secs(5);
    while connects.load(Ordering::Acquire) == 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(connects.load(Ordering::Acquire), 1, "the submit connects");
}

// ---- loss, grace and the idle cap ----------------------------------------------------------------------

#[test]
fn focus_loss_wipes_the_partial_secret_and_cancels_after_the_grace() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.typed(11, "abc", 700);
    assert!(matches!(
        fx.state.field_state(),
        Some(SecretFieldState::HasContent { .. })
    ));
    fx.leave(1_000);
    assert_eq!(
        fx.state.field_state(),
        Some(SecretFieldState::Empty),
        "wiped at once"
    );
    let grace = FOCUS_GRACE.as_millis() as u64;
    fx.tick(1_000 + grace - 1);
    assert!(fx.is_up());
    fx.tick(1_000 + grace);
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.agent.ends(), vec![(Ending::KeyboardLost, false)]);
    assert_eq!(fx.log.borrow().cancelled, 1, "the socket is closed");
    assert!(fx.answers().is_empty(), "nothing typed was ever sent");
}

#[test]
fn focus_returning_inside_the_grace_accepts_typing_again_with_an_empty_field() {
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "abc", 700);
    fx.leave(1_000);
    fx.enter(40, 1_500);
    fx.tick(1_500 + FOCUS_GRACE.as_millis() as u64 + 500);
    assert!(fx.is_up(), "the grace was kept");
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
    fx.typed(41, "z", 1_500 + FOCUS_GUARD.as_millis() as u64);
    fx.key(42, RETURN, None, 2_000);
    assert_eq!(fx.answers(), vec![b"z\n".to_vec()], "abc was not kept");
}

#[test]
fn idle_timeout_is_absolute_and_not_extended_by_typing() {
    let mut fx = Fx::new();
    let id = fx.ready();
    let idle = 10 + IDLE_TIMEOUT.as_millis() as u64;
    // Typing all the way up to the end does not move it.
    for (serial, t) in (11..).zip([30_000, 90_000, idle - 2_000, idle - 2]) {
        fx.typed(serial, "k", t);
        fx.tick(t);
        assert!(fx.is_up(), "still up at {t} ms");
    }
    fx.tick(idle - 1);
    assert!(fx.is_up());
    fx.tick(idle);
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.agent.ends(), vec![(Ending::IdleTimeout, false)]);
}

// ---- Escape, clicks, focus -------------------------------------------------------------------------------

#[test]
fn escape_cancels_and_a_click_outside_does_nothing() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.lay_out_card(620);
    let card = fx.card();
    let press = |x, y, serial| InputEvent::PointerPress {
        x,
        y,
        button: 0x110,
        serial,
    };
    let release = |x, y, serial| InputEvent::PointerRelease {
        x,
        y,
        button: 0x110,
        serial,
    };
    // Far outside the card, on the dim.
    let a = fx.state.input(card, press(3.0, 3.0, 5), fx.at(700));
    let b = fx.state.input(card, release(3.0, 3.0, 6), fx.at(701));
    assert_eq!((a.settle, b.settle), (false, false));
    assert!(fx.is_up());
    assert!(fx.agent.replies().is_empty());
    // Escape gives the request up.
    let outcome = fx.key(11, ESCAPE, None, 800);
    assert!(outcome.settle);
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.agent.ends(), vec![(Ending::Escaped, false)]);
}

#[test]
fn escape_inside_the_guard_window_is_ignored_like_any_key() {
    let mut fx = Fx::new();
    fx.show();
    fx.enter(10, 100);
    fx.key(11, ESCAPE, None, 200);
    assert!(fx.is_up());
}

fn center_of(fx: &mut Fx, key: celestina_ui::Key) -> (f32, f32) {
    let Some(active) = fx.state.active.as_ref() else {
        panic!("no prompt");
    };
    let tree = &active.surfaces[0].tree;
    let Some(node) = tree.node_by_key(key) else {
        panic!("no node");
    };
    let rect = tree.rect(node);
    (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
}

#[test]
fn clicking_the_cancel_control_cancels_and_clicking_authenticate_sends() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.typed(11, "pw", 700);
    fx.lay_out_card(720);
    let card = fx.card();
    let (x, y) = center_of(&mut fx, view::authenticate_key());
    let press = InputEvent::PointerPress {
        x,
        y,
        button: 0x110,
        serial: 70,
    };
    let release = InputEvent::PointerRelease {
        x,
        y,
        button: 0x110,
        serial: 71,
    };
    fx.state.input(card, press, fx.at(800));
    fx.state.input(card, release, fx.at(801));
    assert_eq!(fx.answers(), vec![b"pw\n".to_vec()]);
    assert!(fx.is_up());

    let (x, y) = center_of(&mut fx, view::cancel_key());
    fx.state.input(
        card,
        InputEvent::PointerPress {
            x,
            y,
            button: 0x110,
            serial: 72,
        },
        fx.at(900),
    );
    let outcome = fx.state.input(
        card,
        InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 73,
        },
        fx.at(901),
    );
    assert!(outcome.settle);
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.agent.ends(), vec![(Ending::Escaped, true)]);
}

#[test]
fn tab_walks_the_controls_and_enter_acts_on_the_focused_one() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.typed(11, "pw", 700);
    fx.key(13, TAB, None, 710);
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.focus),
        Some(Focus::Authenticate)
    );
    // Typing does not reach the field from a control.
    fx.typed(14, "x", 720);
    fx.key(15, RETURN, None, 730);
    assert_eq!(fx.answers(), vec![b"pw\n".to_vec()], "the control sent it");
    fx.key(16, TAB, None, 740);
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.focus),
        Some(Focus::Cancel)
    );
    let outcome = fx.key(17, RETURN, None, 750);
    assert!(outcome.settle);
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
}

#[test]
fn enter_on_the_authenticate_control_with_nothing_typed_sends_nothing() {
    let mut fx = Fx::new();
    fx.ready();
    fx.key(11, TAB, None, 700);
    fx.key(12, RETURN, None, 710);
    assert!(fx.answers().is_empty());
    assert!(fx.is_up());
}

// ---- the conversation ---------------------------------------------------------------------------------------

#[test]
fn a_submitted_answer_is_moved_to_the_helper_and_the_card_keeps_nothing() {
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "hunter2", 700);
    fx.key(18, RETURN, None, 710);
    assert_eq!(fx.answers(), vec![b"hunter2\n".to_vec()]);
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.phase),
        Some(Phase::Checking)
    );
    // While it is with the helper, nothing is taken.
    fx.typed(30, "again", 800);
    fx.key(40, RETURN, None, 810);
    assert_eq!(fx.answers().len(), 1);
}

#[test]
fn a_wrong_answer_shows_the_attempts_left_and_asks_again() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.typed(11, "bad", 700);
    fx.key(14, RETURN, None, 710);
    fx.helper(id, HelperEvent::Failure, 800);
    let shown = fx.texts();
    assert!(shown.contains(&copy::polkit_attempts_left(1)), "{shown:?}");
    assert!(
        shown.contains(&copy::POLKIT_PASSWORD_PROMPT.to_owned()),
        "back to asking, with the card's own label: {shown:?}"
    );
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.phase),
        Some(Phase::Asking),
        "ready for the next answer with no prompt from PAM"
    );
    // The next conversation opens when the person submits again.
    fx.typed(20, "good", 900);
    fx.key(24, RETURN, None, 910);
    assert_eq!(fx.answers(), vec![b"bad\n".to_vec(), b"good\n".to_vec()]);
    // The second wrong answer ends it: attempted, so not a dismissal.
    fx.helper(id, HelperEvent::Ended(Ending::AttemptsExhausted), 1_000);
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.agent.ends(), vec![(Ending::AttemptsExhausted, true)]);
}

#[test]
fn only_the_helpers_success_ends_with_the_normal_reply() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.typed(11, "pw", 700);
    fx.key(13, RETURN, None, 710);
    fx.helper(id, HelperEvent::Ended(Ending::Authenticated), 800);
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Normal)]);
    fx.settle(801);
    assert_eq!(fx.host.destroyed.len(), 2);
    assert!(fx.host.notices.is_empty());
}

#[test]
fn pam_text_is_shown_sanitised_and_a_stale_conversation_is_ignored() {
    let mut fx = Fx::new();
    let id = fx.show();
    fx.enter(10, 100);
    fx.tick(500);
    // ESC, NUL and a right-to-left override arrive as octal escapes.
    fx.helper(
        id,
        HelperEvent::Prompt(pam(
            r"PAM_PROMPT_ECHO_OFF \033[31mPass\000word\342\200\256:",
        )),
        600,
    );
    fx.helper(
        id,
        HelperEvent::Notice(pam(r"PAM_TEXT_INFO Touch\nthe key")),
        601,
    );
    let shown = fx.texts().join("|");
    assert!(
        !shown.chars().any(|c| c.is_control() || c == '\u{202e}'),
        "{shown:?}"
    );
    assert!(shown.contains("Password"), "{shown:?}");
    // Another request's line changes nothing.
    fx.helper(
        RequestId::new(99),
        HelperEvent::Ended(Ending::Authenticated),
        602,
    );
    assert!(fx.is_up());
    assert!(fx.agent.replies().is_empty());
}

// ---- the card's text --------------------------------------------------------------------------------------------

#[test]
fn the_card_text_comes_only_from_the_sanitised_request() {
    let mut fx = Fx::new();
    let request = fx.request("cookie-1", "Run\nthis\u{202e} now \u{1b}[31m as root");
    let message = request.display().message.to_owned();
    let action = request.display().action_id.to_owned();
    let id = request.id();
    if let Some(event) = fx.agent.admit(request, fx.at(0)) {
        let ctx = fx.ctx(0);
        fx.state.on_event(event, &ctx, &mut fx.host);
    }
    assert!(fx.is_up());
    assert!(!message.chars().any(|c| c.is_control() || c == '\u{202e}'));
    let mut allowed = vec![
        copy::POLKIT_TITLE.to_owned(),
        copy::POLKIT_ACTION_LABEL.to_owned(),
        copy::POLKIT_ACCOUNT_LABEL.to_owned(),
        copy::POLKIT_CANCEL.to_owned(),
        copy::POLKIT_AUTHENTICATE.to_owned(),
        copy::POLKIT_PREPARING.to_owned(),
        message,
        action,
        "toni".to_owned(),
        // The empty field's placeholder: nothing.
        String::new(),
    ];
    allowed.sort();
    let mut shown = fx.texts();
    shown.sort();
    assert_eq!(shown, allowed, "request {id:?}");
}

#[test]
fn the_card_shows_one_dot_per_character_and_no_glyph() {
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "\u{d1}", 700);
    assert_eq!(fx.state.field_state().map(SecretFieldState::dots), Some(1));
    let one = fx.card_view();
    fx.typed(12, &"\u{d1}".repeat(40), 710);
    assert_ne!(one, fx.card_view(), "more characters, more dots");
    assert!(!fx.texts().iter().any(|t| t.contains('\u{d1}')));
    // Forty-one characters stop at the cap.
    assert_eq!(
        fx.state.field_state().map(SecretFieldState::dots),
        Some(celestina_ui::MAX_SECRET_DOTS)
    );
}

// ---- the queue --------------------------------------------------------------------------------------------------------

#[test]
fn a_cancel_for_a_queued_request_removes_it_unshown_and_replies_once() {
    let mut fx = Fx::new();
    let a = fx.ready();
    let before = fx.host.created.len();
    let b = fx.admit(800, "cookie-2", "second");
    assert_eq!(fx.host.created.len(), before, "waiting, not shown");
    assert!(fx.agent.cancel("cookie-2", fx.at(900)).is_none());
    assert_eq!(fx.agent.replies(), vec![(b, Reply::Cancelled)]);
    // The first ends; the second was gone and is never shown.
    fx.key(11, ESCAPE, None, 1_000);
    fx.settle(1_001);
    fx.settle(1_001 + REGRAB_GAP.as_millis() as u64 + 1);
    assert_eq!(fx.host.created.len(), before);
    let replies = fx.agent.replies();
    assert_eq!(replies.iter().filter(|(id, _)| *id == b).count(), 1);
    assert_eq!(replies.iter().filter(|(id, _)| *id == a).count(), 1);
}

#[test]
fn the_next_request_waits_for_the_regrab_gap_and_gets_its_own_surfaces() {
    let mut fx = Fx::new();
    fx.ready();
    let b = fx.admit(800, "cookie-2", "second");
    fx.key(11, ESCAPE, None, 1_000);
    fx.settle(1_000);
    assert!(!fx.is_up(), "not before the gap");
    let gap = REGRAB_GAP.as_millis() as u64;
    assert!(!fx.state.needs_settle(fx.at(1_000 + gap - 1)));
    assert_eq!(
        fx.state.next_wake(fx.at(1_000)),
        Some(Duration::from_millis(gap))
    );
    assert!(fx.state.needs_settle(fx.at(1_000 + gap)));
    let before = fx.host.created.len();
    fx.settle(1_000 + gap);
    assert!(fx.is_up());
    assert_eq!(fx.host.created.len(), before + 2);
    assert_eq!(fx.host.keyboard_closed, 2);
    assert_eq!(fx.agent.ends().len(), 1);
    let _ = b;
}

#[test]
fn the_focused_output_changing_while_a_prompt_is_up_moves_nothing() {
    let mut fx = Fx::new();
    fx.ready();
    let card = fx.card();
    // niri now says DP-1 is focused, and a second request arrives.
    let ctx = Ctx {
        now: fx.at(800),
        focused_output: Some("DP-1"),
    };
    fx.state.settle(&ctx, &mut fx.host);
    let request = fx.request("cookie-2", "second");
    if let Some(event) = fx.agent.admit(request, fx.at(810)) {
        let ctx = Ctx {
            now: fx.at(810),
            focused_output: Some("DP-1"),
        };
        fx.state.on_event(event, &ctx, &mut fx.host);
    }
    assert_eq!(fx.card(), card, "the card stays where it is");
    assert_eq!(fx.exclusive_surfaces(), 1, "no second keyboard surface");
    assert_eq!(spec_of(&fx.host, card).output, Some(OutputId(2)));
}

#[test]
fn three_dismissals_in_a_row_raise_the_cooldown_notice() {
    let mut fx = Fx::new();
    let mut ms = 0;
    for round in 0..3u32 {
        let id = fx.admit(ms, &format!("cookie-{round}"), "m");
        fx.commit(ms + 10);
        fx.enter(10 + round, ms + 100);
        fx.tick(ms + 600);
        fx.key(20 + round, ESCAPE, None, ms + 700);
        fx.settle(ms + 700);
        assert!(fx.agent.replies().contains(&(id, Reply::Cancelled)));
        ms += 5_000;
    }
    assert_eq!(fx.host.notices, vec![Notice::CooldownStarted]);
    // During the cool-down a request is refused at the agent and never shown.
    let created = fx.host.created.len();
    let refused = fx.admit(ms, "cookie-late", "m");
    assert_eq!(
        fx.agent.replies().last(),
        Some(&(refused, Reply::Cancelled))
    );
    assert_eq!(fx.host.created.len(), created);
}

/// A prompt cancelled before the person typed anything still counts as a
/// dismissal for the cool-down, through the cancel control as through Escape;
/// one cancelled after a secret was sent is an attempt and does not.
#[test]
fn the_dismissal_backoff_still_counts_cancels_before_submit() {
    let mut fx = Fx::new();
    let mut ms = 0;
    for round in 0..3u32 {
        let id = fx.admit(ms, &format!("cookie-{round}"), "m");
        fx.commit(ms + 10);
        fx.enter(10 + round, ms + 100);
        fx.tick(ms + 600);
        assert_eq!(
            fx.state.active.as_ref().map(|a| a.phase),
            Some(Phase::Asking)
        );
        if round == 1 {
            // The cancel control, reached by Tab.
            fx.key(30, TAB, None, ms + 700);
            fx.key(31, TAB, None, ms + 710);
            fx.key(32, RETURN, None, ms + 720);
        } else {
            fx.key(20 + round, ESCAPE, None, ms + 700);
        }
        fx.settle(ms + 730);
        assert!(fx.agent.replies().contains(&(id, Reply::Cancelled)));
        assert_eq!(fx.agent.ends().last(), Some(&(Ending::Escaped, false)));
        ms += 5_000;
    }
    assert_eq!(fx.host.notices, vec![Notice::CooldownStarted]);

    // After a submit, a cancel is an attempt: three of those never start it.
    let mut fx = Fx::new();
    let mut ms = 0;
    for round in 0..3u32 {
        let id = fx.admit(ms, &format!("cookie-{round}"), "m");
        fx.commit(ms + 10);
        fx.enter(10 + round, ms + 100);
        fx.tick(ms + 600);
        fx.typed(100 + 10 * round, "pw", ms + 650);
        fx.key(150 + round, RETURN, None, ms + 660);
        fx.key(200 + round, ESCAPE, None, ms + 700);
        fx.settle(ms + 710);
        assert!(fx.agent.replies().contains(&(id, Reply::Cancelled)));
        assert_eq!(fx.agent.ends().last(), Some(&(Ending::Escaped, true)));
        ms += 5_000;
    }
    assert!(fx.host.notices.is_empty(), "{:?}", fx.host.notices);
}

/// A second `PAM_PROMPT_ECHO_OFF` (a second factor) is the only prompt the
/// card is told of: it takes PAM's own words and is answered live.
#[test]
fn a_second_prompt_from_pam_is_shown_and_takes_a_live_answer() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.typed(11, "first", 700);
    fx.key(14, RETURN, None, 710);
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.phase),
        Some(Phase::Checking)
    );
    fx.helper(
        id,
        HelperEvent::Notice(pam("PAM_TEXT_INFO Touch your security key")),
        750,
    );
    fx.helper(
        id,
        HelperEvent::Prompt(pam("PAM_PROMPT_ECHO_OFF Code: ")),
        800,
    );
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.phase),
        Some(Phase::Asking)
    );
    let shown = fx.texts();
    assert!(shown.contains(&"Code:".to_owned()), "{shown:?}");
    assert!(shown.contains(&"Touch your security key".to_owned()));
    fx.typed(20, "246810", 900);
    fx.key(30, RETURN, None, 910);
    assert_eq!(
        fx.answers(),
        vec![b"first\n".to_vec(), b"246810\n".to_vec()]
    );
}

#[test]
fn a_cancel_from_polkit_for_the_active_request_closes_the_prompt() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.typed(11, "abc", 700);
    let event = fx.agent.cancel("cookie-1", fx.at(800));
    let Some(event) = event else {
        panic!("the active request ends");
    };
    let ctx = fx.ctx(800);
    fx.state.on_event(event, &ctx, &mut fx.host);
    assert!(!fx.is_up());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.log.borrow().cancelled, 1);
    assert_eq!(fx.host.destroyed.len(), 2);
}

#[test]
fn ctrl_v_asks_for_the_clipboard_and_the_paste_is_typed_while_it_has_the_keyboard() {
    let mut fx = Fx::new();
    fx.ready();
    let card = fx.card();
    let outcome = fx.state.input(card, ctrl_key(11, 'v'), fx.at(700));
    assert!(outcome.paste, "the field asked");
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
    let outcome = fx
        .state
        .input(card, InputEvent::Paste("p4ss\n".to_owned()), fx.at(710));
    assert!(outcome.redraw);
    fx.key(40, RETURN, None, 800);
    assert_eq!(fx.answers(), vec![b"p4ss\n".to_vec()]);
}

#[test]
fn a_paste_without_the_keyboard_is_dropped() {
    let mut fx = Fx::new();
    fx.ready();
    let card = fx.card();
    fx.state.input(card, InputEvent::FocusLost, fx.at(700));
    fx.state
        .input(card, InputEvent::Paste("late".to_owned()), fx.at(710));
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
}

#[test]
fn the_input_methods_text_never_reaches_the_field() {
    let mut fx = Fx::new();
    fx.ready();
    let card = fx.card();
    for ev in [
        InputEvent::Preedit {
            text: "ni".to_owned(),
            cursor: 1,
        },
        InputEvent::CommitText("nihao".to_owned()),
    ] {
        fx.state.input(card, ev, fx.at(700));
    }
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
}

#[test]
fn a_repeated_key_reaches_nothing() {
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "x", 700);
    assert!(matches!(
        fx.state.field_state(),
        Some(SecretFieldState::HasContent { .. })
    ));
    let card = fx.card();
    // Past the guard window, in any shape: letters, Backspace, Enter, Escape.
    for (keysym, text) in [
        (0x78, Some("x")),
        (0xff08, None),
        (RETURN, None),
        (0xff1b, None),
    ] {
        let ev = InputEvent::KeyRepeat {
            keysym,
            code: 0,
            utf8: text.map(str::to_owned),
            modifiers: Modifiers::default(),
            serial: 12,
        };
        assert_eq!(
            fx.state.input(card, ev, fx.at(800)),
            InputOutcome::default(),
            "{keysym:#x}"
        );
    }
    assert!(matches!(
        fx.state.field_state(),
        Some(SecretFieldState::HasContent { .. })
    ));
    assert!(fx.answers().is_empty());
}

#[test]
fn the_wake_up_follows_the_prompts_deadlines() {
    let mut fx = Fx::new();
    assert_eq!(fx.state.next_wake(fx.at(0)), None);
    fx.show();
    let proof = KEYBOARD_PROOF;
    assert_eq!(fx.state.next_wake(fx.at(10)), Some(proof));
    fx.enter(10, 100);
    assert_eq!(fx.state.next_wake(fx.at(100)), Some(FOCUS_GUARD));
}

// ---- the duty's end: teardown, and the non-dumpable window --------------------------------------

/// A dumpable flag in a shared cell, for the window the state owns.
#[derive(Clone)]
struct CellFlag(Arc<std::sync::Mutex<rustix::process::DumpableBehavior>>);

impl CellFlag {
    fn get(&self) -> rustix::process::DumpableBehavior {
        match self.0.lock() {
            Ok(guard) => *guard,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }
}

impl crate::polkit::dumpable::Dumpable for CellFlag {
    fn current(&mut self) -> io::Result<rustix::process::DumpableBehavior> {
        Ok(self.get())
    }

    fn set(&mut self, behavior: rustix::process::DumpableBehavior) -> io::Result<()> {
        match self.0.lock() {
            Ok(mut guard) => *guard = behavior,
            Err(poisoned) => *poisoned.into_inner() = behavior,
        }
        Ok(())
    }
}

fn windowed(fx: &mut Fx) -> CellFlag {
    let flag = CellFlag(Arc::new(std::sync::Mutex::new(
        rustix::process::DumpableBehavior::Dumpable,
    )));
    fx.state
        .set_dumpable(crate::polkit::dumpable::DumpableWindow::over(Box::new(
            flag.clone(),
        )));
    flag
}

#[test]
fn switching_off_with_an_answer_in_flight_leaves_a_dropped_answer_and_a_cancelled_reply() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.typed(11, "hunter2", 700);
    fx.key(18, RETURN, None, 710);
    assert_eq!(fx.answers().len(), 1, "the answer is with the helper");
    assert_eq!(fx.log.borrow().cancelled, 0);

    let card = fx.card();
    let mut host = std::mem::take(&mut fx.host);
    fx.state.shut_down(fx.at(800), &mut host);
    fx.host = host;

    // The conversation is closed (its socket with it), the card holds nothing,
    // the reply is Cancelled, and every surface is gone.
    assert_eq!(fx.log.borrow().cancelled, 1, "the helper was cancelled");
    assert_eq!(fx.state.field_state(), None);
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.agent.ends(), vec![(Ending::ShellExit, true)]);
    assert!(fx.host.destroyed.contains(&card));
    assert!(!fx.state.keyboard_claimed());

    // The helper's stale line that may still arrive is ignored.
    fx.helper(id, HelperEvent::Ended(Ending::Authenticated), 810);
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    assert_eq!(fx.agent.ends().len(), 1);
}

#[test]
fn shutting_down_cancels_the_helper_the_dims_and_the_card_and_raises_no_notice() {
    let mut fx = Fx::new();
    let id = fx.ready();
    let created: Vec<SurfaceId> = fx.host.created.iter().map(|(s, _)| *s).collect();
    assert!(created.len() >= 2, "a card and a dim");
    let mut host = std::mem::take(&mut fx.host);
    fx.state.shut_down(fx.at(800), &mut host);
    fx.host = host;
    assert_eq!(fx.log.borrow().cancelled, 1);
    for surface in &created {
        assert!(fx.host.destroyed.contains(surface), "{surface:?}");
    }
    assert!(fx.host.notices.is_empty());
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    // Idempotent: a second shut down finds nothing.
    let mut host = std::mem::take(&mut fx.host);
    fx.state.shut_down(fx.at(900), &mut host);
    fx.host = host;
    assert_eq!(fx.agent.ends().len(), 1);
}

#[test]
fn dropping_the_state_with_a_prompt_up_cancels_the_helper() {
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "secret-in-the-field", 700);
    let log = Rc::clone(&fx.log);
    drop(fx);
    assert_eq!(log.borrow().cancelled, 1);
}

#[test]
fn the_state_opens_the_dumpable_window_while_a_prompt_is_up_and_restores_it() {
    use rustix::process::DumpableBehavior::{Dumpable, NotDumpable};
    let mut fx = Fx::new();
    let flag = windowed(&mut fx);
    assert_eq!(flag.get(), Dumpable);
    let id = fx.ready();
    assert_eq!(flag.get(), NotDumpable, "a request is active");
    fx.helper(id, HelperEvent::Ended(Ending::HelperProtocol), 800);
    assert_eq!(flag.get(), Dumpable, "the last request ended");

    // A shut down and a drop close it too.
    let mut fx = Fx::new();
    let flag = windowed(&mut fx);
    fx.show();
    assert_eq!(flag.get(), NotDumpable);
    let mut host = std::mem::take(&mut fx.host);
    fx.state.shut_down(fx.at(100), &mut host);
    assert_eq!(flag.get(), Dumpable);

    let mut fx = Fx::new();
    let flag = windowed(&mut fx);
    fx.show();
    drop(fx);
    assert_eq!(flag.get(), Dumpable);
}

/// N-6 and S-9: a cancel raised before PAM's first prompt is held back, so
/// the helper's thread keeps the typed answer for a moment after the request
/// ended. The process stays non-dumpable until that thread is gone: the window
/// is held by the thread's reaper, and the loop does not wait for it.
#[test]
fn the_window_stays_shut_while_a_cancelled_helper_may_still_hold_the_secret() {
    use rustix::process::DumpableBehavior::{Dumpable, NotDumpable};
    let mut fx = Fx::new();
    let flag = windowed(&mut fx);
    fx.log.borrow_mut().keep_holds = true;
    fx.ready();
    fx.typed(11, "held-back", 700);
    fx.key(12, RETURN, None, 710);
    fx.key(13, ESCAPE, None, 800);
    assert!(!fx.is_up(), "the request is over");
    assert_eq!(
        fx.log.borrow().holds.len(),
        1,
        "the thread's reaper holds it"
    );
    assert_eq!(
        flag.get(),
        NotDumpable,
        "the secret may still be in the thread"
    );

    // The next request opens and closes its own window meanwhile: nested
    // windows keep the original value to restore.
    fx.admit(5_000, "cookie-2", "Another program");
    fx.settle(5_000);
    fx.commit(5_010);
    fx.enter(30, 5_100);
    fx.tick(5_600);
    assert_eq!(flag.get(), NotDumpable);
    fx.key(40, ESCAPE, None, 5_700);
    assert_eq!(flag.get(), NotDumpable, "the first thread is not gone yet");

    // The thread has dropped its secret and ended: the reaper lets go.
    let holds = std::mem::take(&mut fx.log.borrow_mut().holds);
    drop(holds);
    assert_eq!(flag.get(), Dumpable, "restored to what it was before");
}

/// The production glue: `HelperHandle::cancel` of a real thread must hand the
/// window's hold to that thread's reaper, not drop it on the spot.
#[test]
fn a_real_helper_handle_keeps_the_hold_until_its_thread_has_ended() {
    use rustix::process::DumpableBehavior::{Dumpable, NotDumpable};
    let flag = CellFlag(Arc::new(std::sync::Mutex::new(Dumpable)));
    let mut window = crate::polkit::dumpable::DumpableWindow::over(Box::new(flag.clone()));
    window.open();

    // A thread whose connection is slow: it holds the submitted secret.
    let (release, gate) = std::sync::mpsc::channel::<()>();
    let cookie = match Cookie::new("3-0123456789abcdef-1-fedcba98") {
        Ok(cookie) => cookie,
        Err(err) => panic!("a valid cookie: {err:?}"),
    };
    let input = HelperInput::new("toni".to_owned(), cookie);
    let shutdown = Arc::new(AtomicBool::new(false));
    let thread = helper::spawn_for_tests::<Secret>(
        input,
        |_| true,
        &shutdown,
        move |_| {
            let _ = gate.recv_timeout(Duration::from_secs(10));
            Err(ConnectRefusal::ListenerNotTrusted)
        },
    );
    let Ok(thread) = thread else {
        panic!("the thread starts");
    };
    let handle: Box<dyn HelperHandle> = Box::new(thread);
    let mut secret = Secret::new();
    assert!(secret.push('x').is_ok());
    assert!(handle.answer(secret).is_ok());
    std::thread::sleep(Duration::from_millis(100));

    // What `retire` does: the hold, the cancel, then the window's own close.
    let hold = window.hold();
    handle.cancel(hold);
    window.close();
    assert_eq!(flag.get(), NotDumpable, "the thread still holds the secret");

    // The thread ends and the reaper lets go.
    let _ = release.send(());
    let until = Instant::now() + Duration::from_secs(5);
    while flag.get() != Dumpable && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(flag.get(), Dumpable, "released after the thread ended");
}

#[test]
fn every_end_names_the_request_it_ends() {
    let mut fx = Fx::new();
    let first = fx.ready();
    fx.key(11, ESCAPE, None, 800);
    assert_eq!(fx.agent.ended_ids(), vec![first]);
    // The next request is its own: an ending of the first one never reaches it.
    let second = fx.admit(5_000, "cookie-2", "Another program");
    assert_ne!(first, second);
    fx.settle(5_000);
    assert!(fx.is_up(), "the second request is shown");
    fx.helper(first, HelperEvent::Ended(Ending::Authenticated), 5_100);
    assert!(
        fx.is_up(),
        "a stale conversation ends nothing of the second"
    );
    assert_eq!(fx.agent.ended_ids(), vec![first]);
}

#[test]
fn a_handed_off_agent_is_never_asked_again() {
    let mut fx = Fx::new();
    let id = fx.ready();
    let mut host = std::mem::take(&mut fx.host);
    fx.state.shut_down(fx.at(800), &mut host);
    fx.host = host;
    assert_eq!(fx.agent.replies(), vec![(id, Reply::Cancelled)]);
    // Returns at once with the (here empty) reaper of the agent.
    let reaper = fx.state.hand_off_agent();
    reaper.wait();
    // A request the old agent still holds is not promoted by this state.
    let waiting = fx.request("cookie-late", "late");
    assert!(fx.agent.admit(waiting, fx.at(10_000)).is_some());
    fx.settle(10_000);
    assert!(!fx.is_up(), "nothing asks the old agent for a prompt");
    fx.state.set_locked(true, fx.at(10_100));
    assert_eq!(fx.agent.ends().len(), 1);
}

#[test]
fn the_ring_shrinks_with_its_pressed_control_about_its_centre() {
    let field = Rect {
        x: 10.0,
        y: 20.0,
        w: 100.0,
        h: 40.0,
    };
    let pressed = super::scaled_about_centre(field, 0.96);
    assert!((pressed.w - 96.0).abs() < 1e-4 && (pressed.h - 38.4).abs() < 1e-4);
    assert!((pressed.x + pressed.w / 2.0 - 60.0).abs() < 1e-4);
    assert!((pressed.y + pressed.h / 2.0 - 40.0).abs() < 1e-4);
    assert_eq!(super::scaled_about_centre(field, 1.0), field);
}

// ---- the field (SC5) ---------------------------------------------------------------------------

/// The canary typed by the test that looks for a leak of the answer.
const CANARY: &str = "hunter2-leak-canary";

fn field_part(name: &str) -> celestina_ui::Key {
    view::field_probe::part(view::field_key(), name)
}

/// The card's node `key` as laid out last.
fn rect_of(fx: &Fx, key: celestina_ui::Key) -> Option<Rect> {
    let active = fx.state.active.as_ref()?;
    let tree = &active.surfaces[0].tree;
    tree.node_by_key(key).map(|id| tree.rect(id))
}

/// The card built again at `ms` and once more when its controls have landed;
/// how much of the field's box its line covers then, 0 to 1.
fn settled_line_share(fx: &mut Fx, ms: u64) -> f32 {
    for at in [ms, ms + 1_000] {
        if let Some(active) = fx.state.active.as_mut() {
            active.mark_stale();
        }
        fx.lay_out_card(at);
    }
    let active = fx.state.active.as_ref().expect("a card");
    let tree = &active.surfaces[0].tree;
    let edge = tree.node_by_key(field_part("edge")).expect("the edge");
    tree.effective_opacity(edge, Instant::now() + Duration::from_secs(60))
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
    use celestina_tokens::generated::control;
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "abc", 700);
    assert!(
        (settled_line_share(&mut fx, 800) - 1.0).abs() < 1e-3,
        "lit with the keyboard"
    );
    let plate = rect_of(&fx, field_part("plate")).expect("the box");
    assert_eq!(plate.h, control::FIELD_HEIGHT);
    let line = rect_of(&fx, field_part("edge")).expect("the line");
    assert_eq!(line.h, plate.h);
    assert_eq!(
        view::field_probe::dots(&fx.card_view(), view::field_key()),
        3
    );
    assert_eq!(
        view::field_probe::line_role(&fx.card_view(), view::field_key()),
        Some(celestina_paint::Role::Accent)
    );
    // The field's line is its focus mark: the card paints no ring on it,
    // and the buttons keep theirs.
    assert_eq!(super::ring_of(Focus::Field, false), None);
    for focus in [Focus::Authenticate, Focus::Cancel] {
        assert_eq!(
            super::ring_of(focus, false),
            Some((
                view::focus_key(focus),
                celestina_tokens::generated::control::CAPSULE_BUTTON_HEIGHT / 2.0
            ))
        );
    }
    // Tab to a button: the line goes.
    fx.key(14, TAB, None, 900);
    assert!(settled_line_share(&mut fx, 1_000) < 1e-3);
    // Back to the field: it comes back; the keyboard away: it goes.
    fx.key(15, TAB, None, 1_100);
    fx.key(16, TAB, None, 1_100);
    assert!((settled_line_share(&mut fx, 1_200) - 1.0).abs() < 1e-3);
    fx.leave(1_300);
    assert!(
        settled_line_share(&mut fx, 1_400) < 1e-3,
        "no keyboard, no line"
    );
}

#[test]
fn an_error_keeps_the_line_in_danger_and_shows_its_message_below() {
    let mut fx = Fx::new();
    let id = fx.ready();
    fx.typed(11, "bad", 700);
    fx.key(14, RETURN, None, 710);
    fx.helper(id, HelperEvent::Failure, 800);
    let failure = copy::polkit_attempts_left(1);
    let card = fx.card_view();
    assert_eq!(
        view::field_probe::error(&card, view::field_key()),
        Some(failure.clone())
    );
    assert_eq!(
        view::field_probe::line_role(&card, view::field_key()),
        Some(celestina_paint::Role::Danger)
    );
    assert_eq!(fx.texts().iter().filter(|t| **t == failure).count(), 1);
    // Focused and in error at once: one line, in full, in danger, and the
    // message under the box.
    assert!((settled_line_share(&mut fx, 900) - 1.0).abs() < 1e-3);
    let plate = rect_of(&fx, field_part("plate")).expect("the box");
    let error = rect_of(&fx, field_part("error")).expect("the error");
    assert!(error.y >= plate.y + plate.h);
    fx.key(20, TAB, None, 1_000);
    assert!(
        (settled_line_share(&mut fx, 1_100) - 1.0).abs() < 1e-3,
        "kept without focus"
    );
}

#[test]
fn focus_loss_wipes_the_secret_and_the_dots_vanish() {
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "abc", 700);
    assert_eq!(
        view::field_probe::dots(&fx.card_view(), view::field_key()),
        3
    );
    fx.leave(1_000);
    assert_eq!(fx.state.field_state(), Some(SecretFieldState::Empty));
    let card = fx.card_view();
    assert_eq!(view::field_probe::dots(&card, view::field_key()), 0);
    assert_eq!(
        view::field_probe::shown(&card, view::field_key()).as_deref(),
        Some("")
    );
}

#[test]
fn ctrl_c_ctrl_x_ctrl_a_and_input_method_text_do_nothing_and_wipe_the_text() {
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "abc", 700);
    let card = fx.card();
    let mut serial = 20;
    for ev in [
        InputEvent::CommitText("committed".to_owned()),
        InputEvent::Preedit {
            text: "pre".to_owned(),
            cursor: 0,
        },
        ctrl_key(21, 'c'),
        ctrl_key(22, 'x'),
        ctrl_key(23, 'a'),
    ] {
        serial += 1;
        let outcome = fx.state.input(card, ev, fx.at(700 + serial));
        assert!(!outcome.settle, "nothing ends");
    }
    // Nothing was added or taken: the answer is what was typed.
    assert_eq!(fx.state.field_state().map(SecretFieldState::dots), Some(3));
    assert!(fx.answers().is_empty(), "nothing was sent");
    fx.key(40, RETURN, None, 800);
    assert_eq!(fx.answers(), vec![b"abc\n".to_vec()]);
}

#[test]
fn enter_on_an_empty_secret_submits_nothing() {
    let mut fx = Fx::new();
    fx.ready();
    // `ready` opened the one conversation the card needs.
    let opened = fx.spawned();
    fx.key(11, RETURN, None, 700);
    fx.key(12, 0xff8d, None, 710);
    assert!(fx.answers().is_empty());
    assert_eq!(fx.spawned(), opened, "no conversation opens");
    assert!(fx.is_up());
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.phase),
        Some(Phase::Asking)
    );
}

#[test]
fn the_polkit_and_keyring_prompts_keep_their_field_keys() {
    assert_eq!(view::field_key(), celestina_ui::Key::named("polkit-field"));
    assert_eq!(view::focus_key(Focus::Field), view::field_key());
    use crate::keyring::view as keyring;
    assert_eq!(
        keyring::field1_key(),
        celestina_ui::Key::named("keyring-field-1")
    );
    assert_eq!(
        keyring::field2_key(),
        celestina_ui::Key::named("keyring-field-2")
    );
    assert_eq!(
        keyring::focus_key(keyring::Focus::Field1),
        keyring::field1_key()
    );
    assert_eq!(
        keyring::focus_key(keyring::Focus::Field2),
        keyring::field2_key()
    );
    // The field is still the node a click finds: it takes the keyboard back
    // from a button.
    let mut fx = Fx::new();
    fx.ready();
    fx.key(11, TAB, None, 700);
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.focus),
        Some(Focus::Authenticate)
    );
    fx.lay_out_card(710);
    let card = fx.card();
    let (x, y) = center_of(&mut fx, view::field_key());
    for ev in [
        InputEvent::PointerPress {
            x,
            y,
            button: 0x110,
            serial: 70,
        },
        InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 71,
        },
    ] {
        fx.state.input(card, ev, fx.at(800));
    }
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.focus),
        Some(Focus::Field)
    );
}

#[test]
fn the_field_is_disabled_while_the_answer_is_checked() {
    use celestina_tokens::generated::opacity;
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, "pw", 700);
    fx.key(13, RETURN, None, 710);
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.phase),
        Some(Phase::Checking)
    );
    let card = fx.card_view();
    let node = view::field_probe::find(&card, view::field_key()).expect("field");
    assert!(!node.interactive && !node.focusable);
    let plate = view::field_probe::find(&card, field_part("plate")).expect("box");
    assert_eq!(plate.opacity, opacity::DISABLED_CONTENT);
    assert!(settled_line_share(&mut fx, 800) < 1e-3, "no focus line");
    // A click on it does nothing while it is disabled.
    let surface = fx.card();
    let (x, y) = center_of(&mut fx, view::field_key());
    if let Some(active) = fx.state.active.as_mut() {
        active.focus = Focus::Cancel;
    }
    for ev in [
        InputEvent::PointerPress {
            x,
            y,
            button: 0x110,
            serial: 70,
        },
        InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 71,
        },
    ] {
        fx.state.input(surface, ev, fx.at(900));
    }
    assert_eq!(
        fx.state.active.as_ref().map(|a| a.focus),
        Some(Focus::Cancel)
    );
}

#[test]
fn no_secret_is_printed_by_the_views_debug_output() {
    let logging = crate::providers::polkit::testing::capture_logs();
    let mut fx = Fx::new();
    fx.ready();
    fx.typed(11, CANARY, 700);
    assert_eq!(
        fx.state.field_state().map(SecretFieldState::dots),
        Some(CANARY.chars().count())
    );
    fx.lay_out_card(800);
    let active = fx.state.active.as_ref().expect("a prompt");
    let model = active.model();
    let (name, state) = view::field_accessible(model.field);
    let printed = [
        format!("{:?}", fx.state),
        format!("{model:?}"),
        format!("{:?}", fx.card_view()),
        fx.texts().join("\n"),
        format!("{name} {state}"),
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
fn the_field_box_keeps_its_height_inside_the_card_at_text_scale_1_and_1_3() {
    use celestina_tokens::generated::control;
    for scale in [1.0, 1.3] {
        let mut fx = Fx::new();
        fx.ready();
        fx.typed(11, "abc", 700);
        let theme = Theme::dark().scaled(scale);
        let card = fx.card();
        assert!(fx
            .state
            .lay_out(card, SIZE, &theme, fx.at(800), |s, style, max| {
                let line = style.size * 1.3;
                let width = 0.6 * style.size * s.chars().count() as f32;
                match max {
                    Some(max) if width > max => (max, line * (width / max).ceil()),
                    _ => (width, line),
                }
            }));
        let plate = rect_of(&fx, field_part("plate")).expect("the box");
        let text = rect_of(&fx, field_part("text")).expect("the dots");
        let card = rect_of(&fx, view::card_key()).expect("the card");
        assert_eq!(plate.h, control::FIELD_HEIGHT, "at {scale}");
        assert!(plate.y >= card.y && plate.y + plate.h <= card.y + card.h);
        assert!(text.y >= plate.y && text.y + text.h <= plate.y + plate.h);
    }
}

#[test]
fn the_field_has_a_ring_only_when_its_line_cannot_mark_the_focus() {
    use super::ring_of;
    assert_eq!(ring_of(Focus::Field, false), None, "its line marks it");
    let (key, radius) = ring_of(Focus::Field, true).expect("a ring");
    assert_eq!(key, view::field_key());
    assert_eq!(radius, celestina_tokens::generated::control::FIELD_RADIUS);
    assert!(ring_of(Focus::Authenticate, false).is_some());
}
