//! One view's isolated world as a state machine over DevTools messages: the sessions of its cross-site frames, the documents that said hello, and what to send next (threat model 6.7).

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::{
    call::{Call, Wire, BINDING},
    capture::{measure, sizes, CaptureError, Captured, Measured, ANSWER_MAX},
    float::{Pressed, GO},
    message::{parse, Message, TEXT_MAX},
    script::{Feature, Frames, Receiver, Script},
};

/// The session of the view's own top frame, which DevTools leaves unnamed.
const OWN: &str = "";
/// Calls number from here, clear of `Engine::cdp`'s.
const FIRST_CALL: i64 = 1 << 30;
const LAST_CALL: i64 = i32::MAX as i64;
const SESSIONS_MAX: usize = 256;
const DOCUMENTS_MAX: usize = 256;
const PER_SECOND: u32 = 100;
/// Texts of one feature that wait for a document's hello.
const HELD_MAX: usize = 8;
/// A translation's are many, and a lost one leaves a hole in the page: they
/// are counted in bytes.
const HELD_TRANSLATION_MAX: usize = 4 * 1024 * 1024;
/// Longer DevTools messages are not read: six bytes of JSON escape for each
/// of a payload, and room. An attached frame is read whatever its length, or
/// it would stay paused.
const DEVTOOLS_MAX: usize = TEXT_MAX * 6 + 64 * 1024;
const ATTACHED: &str = "Target.attachedToTarget";

/// A document that ran Berilo's scripts, for as long as it stays: the next
/// document of the same frame is another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FrameId(u64);

#[cfg(feature = "fake")]
impl FrameId {
    /// A document for a test against a fake engine.
    pub fn fake(id: u64) -> Self {
        Self(id)
    }
}

/// Who said something. `top` and `url` are the renderer's word, except that a
/// frame of another site is never `top`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldFrame {
    pub id: FrameId,
    pub top: bool,
    /// At most 4096 characters.
    pub url: String,
}

/// A text a feature's script reported: a hint, to be read against that
/// feature's own closed set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub frame: WorldFrame,
    pub feature: Feature,
    pub text: String,
}

/// What a step asks of the engine: calls to send in this order, and what was
/// said.
#[derive(Debug, Default)]
pub struct Turn {
    pub calls: Vec<Wire>,
    pub said: Vec<Said>,
    /// The screenshot under way waits for a view this tall, then for
    /// [`World::shoot`].
    pub measured: Option<Measured>,
    /// How the screenshot under way ended.
    pub captured: Option<Result<Captured, CaptureError>>,
}

/// A DevTools message taken in. `ours`: no one else has a use for it.
#[derive(Debug, Default)]
pub struct Heard {
    pub ours: bool,
    pub turn: Turn,
}

#[derive(Debug)]
struct Document {
    context: i64,
    token: String,
    frame: WorldFrame,
    /// It said hello since the last navigation: its context number holds.
    live: bool,
    /// Texts that wait for the next hello.
    held: VecDeque<(Feature, String)>,
    /// Hellos Berilo asked for and not counted against the limit: other
    /// frames' navigations are not this document's doing.
    due: u32,
    window: Instant,
    count: u32,
}

impl Document {
    /// Whether one more text of `feature` may wait. No feature takes the
    /// room of another.
    fn has_room(&self, feature: Feature, text: &str) -> bool {
        let own = self.held.iter().filter(|(of, _)| *of == feature);
        match feature {
            Feature::Translate => {
                own.map(|(_, held)| held.len()).sum::<usize>() + text.len() <= HELD_TRANSLATION_MAX
            }
            _ => own.count() < HELD_MAX,
        }
    }

    /// Over the limit once, it stays over it until it is gone.
    fn admit(&mut self, now: Instant) -> bool {
        if self.count > PER_SECOND {
            return false;
        }
        if now.saturating_duration_since(self.window) >= Duration::from_secs(1) {
            self.window = now;
            self.count = 0;
        }
        self.count += 1;
        self.count <= PER_SECOND
    }
}

#[derive(Debug)]
struct Registration {
    feature: Feature,
    /// `None` until DevTools answers.
    identifier: Option<String>,
    /// Turned off before the answer came.
    unwanted: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Binding {
    #[default]
    Settled,
    /// Sent with this number; `again`: a navigation came meanwhile.
    Sent { call: i64, again: bool },
}

#[derive(Debug, Default)]
struct Session {
    /// The DevTools id of its root frame, once known.
    root: Option<String>,
    url: String,
    scripts: Vec<Registration>,
    documents: Vec<Document>,
    binding: Binding,
}

impl Session {
    fn expect_hellos(&mut self) {
        for document in &mut self.documents {
            document.live = false;
        }
    }

    fn has(&self, feature: Feature) -> bool {
        self.scripts
            .iter()
            .any(|s| s.feature == feature && !s.unwanted)
    }
}

#[derive(Debug)]
enum Sent {
    Script(Feature),
    Greeting,
}

/// The screenshot under way: what it waits for.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// The first look at the page, by this call.
    Measuring { call: i64 },
    /// The engine, to have the view tall.
    Resizing,
    /// The second look, with the view tall: it may have laid out anew.
    Remeasuring { call: i64 },
    /// The picture.
    Taking { call: i64, height: u32, full: u32 },
}

#[derive(Clone, Copy, Debug)]
struct Shot {
    step: Step,
    /// The view's height, logical pixels: as it was, then as asked.
    view: u32,
    scale: f32,
}

#[derive(Debug)]
pub struct World {
    shot: Option<Shot>,
    receiver: Receiver,
    scripts: Vec<Script>,
    /// Empty until the first script is turned on.
    sessions: BTreeMap<String, Session>,
    /// Calls whose answer matters, and their session.
    sent: HashMap<i64, (String, Sent)>,
    next_call: i64,
    next_frame: u64,
}

impl World {
    pub fn new(receiver: Receiver) -> Self {
        Self {
            shot: None,
            receiver,
            scripts: Vec::new(),
            sessions: BTreeMap::new(),
            sent: HashMap::new(),
            next_call: FIRST_CALL,
            next_frame: 1,
        }
    }

    /// Turns a script on, for the documents already there too. Nothing when
    /// its feature is on already. In a document where the script already ran
    /// it does not run again.
    pub fn enable(&mut self, script: Script) -> Turn {
        let mut turn = Turn::default();
        if self.is_on(script.feature) {
            return turn;
        }
        if !self.sessions.contains_key(OWN) {
            self.sessions.insert(OWN.to_owned(), Session::default());
            self.call(OWN, Call::EnablePage, &mut turn);
        }
        let attach = !self.in_frames();
        self.scripts.push(script);
        if attach && self.in_frames() {
            self.call(OWN, Call::AttachFrames { on: true }, &mut turn);
        }
        for session in self.names() {
            self.fit(&session, &mut turn);
        }
        turn
    }

    /// Turns a feature's script off: no new document runs it and nothing of
    /// it is heard. Where it runs it is not stopped; tell it first.
    pub fn disable(&mut self, feature: Feature) -> Turn {
        let mut turn = Turn::default();
        if !self.is_on(feature) {
            return turn;
        }
        let attached = self.in_frames();
        self.scripts.retain(|s| s.feature != feature);
        for session in self.names() {
            self.fit(&session, &mut turn);
        }
        if attached && !self.in_frames() {
            self.call(OWN, Call::AttachFrames { on: false }, &mut turn);
        }
        turn
    }

    /// Sends `text` to a feature's script in one document; it waits there for
    /// a hello when the frame is navigating. `false`: that document is gone,
    /// the feature is off, or the text or the wait is over its cap. Never a
    /// secret: a page might read it.
    pub fn send(&mut self, to: FrameId, feature: Feature, text: &str) -> (bool, Turn) {
        let mut turn = Turn::default();
        if text.len() > TEXT_MAX || !self.is_on(feature) {
            return (false, turn);
        }
        let found = self.sessions.iter_mut().find_map(|(name, session)| {
            let document = session.documents.iter_mut().find(|d| d.frame.id == to)?;
            Some((name.clone(), document))
        });
        let Some((session, document)) = found else {
            return (false, turn);
        };
        if document.live {
            let context = document.context;
            self.evaluate(&session, context, feature, text, &mut turn);
        } else if document.has_room(feature, text) {
            document.held.push_back((feature, text.to_owned()));
        } else {
            return (false, turn);
        }
        (true, turn)
    }

    /// [`World::send`], in the place of what of that feature still waits in
    /// the document: for a text that makes the ones before it moot.
    pub fn send_anew(&mut self, to: FrameId, feature: Feature, text: &str) -> (bool, Turn) {
        let mut documents = self.sessions.values_mut().flat_map(|s| &mut s.documents);
        if let Some(document) = documents.find(|d| d.frame.id == to) {
            document.held.retain(|(of, _)| *of != feature);
        }
        self.send(to, feature, text)
    }

    /// The person pressed Berilo's own control to float the video of one
    /// document: the one call that lends a page a gesture. It never waits for
    /// a hello, or the press would be lent later.
    pub fn float(&mut self, to: FrameId) -> (Pressed, Turn) {
        let mut turn = Turn::default();
        if !self.is_on(Feature::Float) {
            return (Pressed::Gone, turn);
        }
        let found = self.sessions.iter().find_map(|(name, session)| {
            let document = session.documents.iter().find(|d| d.frame.id == to)?;
            Some((name.clone(), document.context, document.live))
        });
        let Some((session, context, live)) = found else {
            return (Pressed::Gone, turn);
        };
        if !live {
            return (Pressed::NotNow, turn);
        }
        let expression = self.receiver.call(Feature::Float, GO);
        let call = Call::Float {
            context,
            expression: &expression,
        };
        self.call(&session, call, &mut turn);
        (Pressed::Sent, turn)
    }

    /// Starts a PNG of the whole page of a view `view` logical pixels tall,
    /// drawn at `scale`. The turn asks for the page's size; its answer asks
    /// for a taller view ([`Turn::measured`]), and how it all went comes as
    /// [`Turn::captured`]. `None`: one is under way.
    pub fn capture(&mut self, view: u32, scale: f32) -> Option<Turn> {
        if self.shot.is_some() {
            return None;
        }
        let mut turn = Turn::default();
        let call = self.call(OWN, Call::LayoutMetrics, &mut turn);
        self.shot = Some(Shot {
            step: Step::Measuring { call },
            view,
            scale,
        });
        Some(turn)
    }

    /// The view is as tall as [`Turn::measured`] said. Nothing when no
    /// screenshot waits for that.
    pub fn shoot(&mut self) -> Turn {
        let mut turn = Turn::default();
        if let Some(mut shot) = self.shot.filter(|s| matches!(s.step, Step::Resizing)) {
            let call = self.call(OWN, Call::LayoutMetrics, &mut turn);
            shot.step = Step::Remeasuring { call };
            self.shot = Some(shot);
        }
        turn
    }

    /// Nothing comes of the screenshot under way.
    pub fn cancel_capture(&mut self) {
        self.shot = None;
    }

    /// The top frame starts a navigation, which may put it in another
    /// process: from here its numbers may mean something else.
    pub fn leaving(&mut self) {
        if let Some(session) = self.sessions.get_mut(OWN) {
            session.expect_hellos();
        }
    }

    /// The top frame is not loading any more, with a new document or without
    /// one (a download).
    pub fn settled(&mut self) -> Turn {
        let mut turn = Turn::default();
        self.bind(OWN, false, &mut turn);
        turn
    }

    /// The renderer is gone, and every document with it.
    pub fn crashed(&mut self) -> Turn {
        for session in self.sessions.values_mut() {
            session.documents.clear();
        }
        Turn {
            captured: self.shot.take().map(|_| Err(CaptureError::Failed)),
            ..Turn::default()
        }
    }

    /// Takes one DevTools message of the view.
    pub fn received(&mut self, message: &[u8], now: Instant) -> Heard {
        // Before the size check: a screenshot is longer than any other.
        if let Some(heard) = self.shot_answered(message) {
            return heard;
        }
        let mut heard = Heard::default();
        if message.len() > DEVTOOLS_MAX && !starts_with_method(message, ATTACHED) {
            return heard;
        }
        let Ok(message) = serde_json::from_slice::<Value>(message) else {
            return heard;
        };
        let session = message["sessionId"].as_str().unwrap_or(OWN).to_owned();
        let call = message["id"].as_i64();
        heard.ours = session != OWN || call.is_some_and(|id| id >= FIRST_CALL);
        let turn = &mut heard.turn;
        if let Some(call) = call {
            self.answered(call, &message["result"], turn);
            return heard;
        }
        let params = &message["params"];
        match message["method"].as_str().unwrap_or_default() {
            ATTACHED => self.attached(params, turn),
            "Target.detachedFromTarget" => {
                if let Some(gone) = params["sessionId"].as_str().filter(|id| *id != OWN) {
                    self.sessions.remove(gone);
                    self.sent.retain(|_, (session, _)| session != gone);
                }
            }
            "Page.frameNavigated" => self.navigated(&session, &params["frame"], turn),
            "Page.frameStartedLoading" => {
                if let Some(state) = self.sessions.get_mut(&session) {
                    if state.root.as_deref() == params["frameId"].as_str() {
                        state.expect_hellos();
                    }
                }
            }
            "Page.domContentEventFired" | "Page.frameStoppedLoading" => {
                self.bind(&session, false, turn);
            }
            "Runtime.bindingCalled" if params["name"] == BINDING => {
                let context = params["executionContextId"].as_i64();
                let said = params["payload"].as_str().and_then(parse);
                if let (Some(context), Some(said)) = (context, said) {
                    self.said(&session, context, said, now, turn);
                }
            }
            _ => {}
        }
        heard
    }

    /// The answer to the screenshot's call, when `message` is it. DevTools
    /// writes the number first, so it is known before anything is read.
    fn shot_answered(&mut self, message: &[u8]) -> Option<Heard> {
        let shot = self.shot?;
        let call = match shot.step {
            Step::Measuring { call } | Step::Remeasuring { call } | Step::Taking { call, .. } => {
                call
            }
            Step::Resizing => return None,
        };
        let after = message.strip_prefix(format!("{{\"id\":{call},").as_bytes())?;
        self.shot = None;
        let mut turn = Turn::default();
        let answered = after.starts_with(b"\"result\":");
        let metrics = || {
            (answered && message.len() <= DEVTOOLS_MAX)
                .then(|| serde_json::from_slice::<Value>(message).ok())
                .flatten()
                .map(|mut value| value["result"].take())
        };
        let failed = Some(Err(CaptureError::Failed));
        match shot.step {
            Step::Measuring { .. } => {
                match metrics().and_then(|m| measure(&m, shot.view, shot.scale)) {
                    Some(measured) => {
                        self.shot = Some(Shot {
                            step: Step::Resizing,
                            view: measured.height,
                            ..shot
                        });
                        turn.measured = Some(measured);
                    }
                    None => turn.captured = failed,
                }
            }
            Step::Remeasuring { .. } => {
                match metrics().and_then(|m| sizes(&m, shot.view, shot.scale)) {
                    Some((height, full)) => {
                        let call = self.call(OWN, Call::Screenshot, &mut turn);
                        self.shot = Some(Shot {
                            step: Step::Taking { call, height, full },
                            ..shot
                        });
                    }
                    None => turn.captured = failed,
                }
            }
            Step::Taking { height, full, .. } => {
                turn.captured = Some(if message.len() > ANSWER_MAX {
                    Err(CaptureError::TooLarge)
                } else if answered {
                    Ok(Captured::new(message, height, full))
                } else {
                    Err(CaptureError::Failed)
                });
            }
            Step::Resizing => {}
        }
        Some(Heard { ours: true, turn })
    }

    fn said(&mut self, name: &str, context: i64, message: Message, now: Instant, turn: &mut Turn) {
        let Some(session) = self.sessions.get_mut(name) else {
            return;
        };
        let known = session.documents.iter().position(|d| d.context == context);
        let (token, top, url) = match message {
            Message::Say { from, text } => {
                let Some(document) = known.and_then(|at| session.documents.get_mut(at)) else {
                    return;
                };
                if document.admit(now) && self.scripts.iter().any(|s| s.feature == from) {
                    turn.said.push(Said {
                        frame: document.frame.clone(),
                        feature: from,
                        text,
                    });
                }
                return;
            }
            Message::Hello { document, top, url } => (document, top, url),
        };
        let at = match known {
            Some(at) if session.documents[at].token == token => at,
            _ => {
                // A token is the renderer's word: a new one on the same number
                // gets no new limit.
                let (due, window, count) = known.map_or((1, now, 0), |at| {
                    let before = session.documents.remove(at);
                    (before.due, before.window, before.count)
                });
                if session.documents.len() >= DOCUMENTS_MAX {
                    return;
                }
                let id = FrameId(self.next_frame);
                self.next_frame += 1;
                session.documents.push(Document {
                    context,
                    token,
                    frame: WorldFrame {
                        id,
                        top: top && name == OWN,
                        url: url.clone(),
                    },
                    live: false,
                    held: VecDeque::new(),
                    due,
                    window,
                    count,
                });
                session.documents.len() - 1
            }
        };
        let document = &mut session.documents[at];
        if document.count > PER_SECOND {
            return;
        }
        match document.due.checked_sub(1) {
            Some(due) => document.due = due,
            None if document.admit(now) => {}
            None => return,
        }
        // The address can change in place.
        document.frame.url = url;
        document.live = true;
        for (feature, text) in std::mem::take(&mut document.held) {
            self.evaluate(name, context, feature, &text, turn);
        }
    }

    fn navigated(&mut self, name: &str, frame: &Value, turn: &mut Turn) {
        let Some(session) = self.sessions.get_mut(name) else {
            return;
        };
        let id = frame["id"].as_str();
        let root = if name == OWN {
            frame["parentId"].is_null()
        } else {
            id == session.root.as_deref()
        };
        if root {
            session.root = id.map(str::to_owned);
            session.documents.clear();
            session.url = frame["url"].as_str().unwrap_or_default().to_owned();
            self.fit(name, turn);
        } else {
            // Which document went is not said: all must say hello again.
            session.expect_hellos();
        }
        self.bind(name, root, turn);
    }

    fn attached(&mut self, params: &Value, turn: &mut Turn) {
        let Some(name) = params["sessionId"].as_str().filter(|id| *id != OWN) else {
            return;
        };
        let target = &params["targetInfo"];
        if self.sessions.len() < SESSIONS_MAX
            && self.sessions.contains_key(OWN)
            && !self.sessions.contains_key(name)
        {
            self.sessions.insert(
                name.to_owned(),
                Session {
                    root: target["targetId"].as_str().map(str::to_owned),
                    url: target["url"].as_str().unwrap_or_default().to_owned(),
                    ..Session::default()
                },
            );
            self.call(name, Call::EnablePage, turn);
            self.call(name, Call::AttachFrames { on: true }, turn);
            self.fit(name, turn);
        }
        // Last and whatever came before: an unresumed frame never loads.
        self.call(name, Call::Resume, turn);
    }

    fn answered(&mut self, call: i64, result: &Value, turn: &mut Turn) {
        let Some((name, sent)) = self.sent.remove(&call) else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&name) else {
            return;
        };
        match sent {
            Sent::Script(feature) => {
                let Some(at) = session
                    .scripts
                    .iter()
                    .position(|s| s.feature == feature && s.identifier.is_none())
                else {
                    return;
                };
                let identifier = result["identifier"].as_str();
                if session.scripts[at].unwanted || identifier.is_none() {
                    session.scripts.remove(at);
                    if let Some(identifier) = identifier {
                        self.call(&name, Call::RemoveScript { identifier }, turn);
                    }
                } else {
                    session.scripts[at].identifier = identifier.map(str::to_owned);
                }
            }
            Sent::Greeting => {
                let mut again = false;
                if let Binding::Sent {
                    call: last,
                    again: more,
                } = session.binding
                {
                    if last == call {
                        session.binding = Binding::Settled;
                        again = more;
                    }
                }
                if let Some(identifier) = result["identifier"].as_str() {
                    self.call(&name, Call::RemoveScript { identifier }, turn);
                }
                if again {
                    self.bind(&name, false, turn);
                }
            }
        }
    }

    /// Registers in a session the scripts that are on and belong there, and
    /// removes the others.
    fn fit(&mut self, name: &str, turn: &mut Turn) {
        let Some(session) = self.sessions.get_mut(name) else {
            return;
        };
        let wanted: Vec<Script> = self
            .scripts
            .iter()
            .filter(|s| name == OWN || s.inner(&session.url))
            .cloned()
            .collect();
        let mut gone = Vec::new();
        session.scripts.retain_mut(|s| {
            if wanted.iter().any(|w| w.feature == s.feature) {
                return true;
            }
            match s.identifier.take() {
                Some(identifier) => {
                    gone.push(identifier);
                    false
                }
                None => {
                    s.unwanted = true;
                    true
                }
            }
        });
        let missing: Vec<Script> = wanted
            .into_iter()
            .filter(|w| !session.has(w.feature))
            .collect();
        session.scripts.extend(missing.iter().map(|s| Registration {
            feature: s.feature,
            identifier: None,
            unwanted: false,
        }));
        for identifier in &gone {
            self.call(name, Call::RemoveScript { identifier }, turn);
        }
        for script in &missing {
            let source = script.text(&self.receiver);
            let call = self.call(name, Call::AddScript { source: &source }, turn);
            self.sent
                .insert(call, (name.to_owned(), Sent::Script(script.feature)));
        }
        if !missing.is_empty() {
            self.bind(name, true, turn);
        }
    }

    /// Puts the binding in the session's documents and has each say hello. One
    /// at a time unless `now`: a burst of navigations costs two.
    fn bind(&mut self, name: &str, now: bool, turn: &mut Turn) {
        let Some(session) = self.sessions.get_mut(name) else {
            return;
        };
        if session.scripts.iter().all(|s| s.unwanted) {
            return;
        }
        if let (Binding::Sent { again, .. }, false) = (&mut session.binding, now) {
            *again = true;
            return;
        }
        self.call(name, Call::AddBinding, turn);
        let call = self.call(name, Call::AddGreeting, turn);
        self.sent.insert(call, (name.to_owned(), Sent::Greeting));
        if let Some(session) = self.sessions.get_mut(name) {
            session.binding = Binding::Sent { call, again: false };
            for document in &mut session.documents {
                document.due = document.due.saturating_add(1);
            }
        }
    }

    fn evaluate(
        &mut self,
        name: &str,
        context: i64,
        feature: Feature,
        text: &str,
        turn: &mut Turn,
    ) {
        let expression = self.receiver.call(feature, text);
        let call = Call::Evaluate {
            context,
            expression: &expression,
        };
        self.call(name, call, turn);
    }

    fn call(&mut self, session: &str, call: Call<'_>, turn: &mut Turn) -> i64 {
        let id = self.next_call;
        self.next_call = if id >= LAST_CALL { FIRST_CALL } else { id + 1 };
        turn.calls.push(call.wire(id, session));
        id
    }

    fn is_on(&self, feature: Feature) -> bool {
        self.scripts.iter().any(|s| s.feature == feature)
    }

    fn in_frames(&self) -> bool {
        self.scripts
            .iter()
            .any(|s| matches!(s.frames, Frames::Inner(_)))
    }

    fn names(&self) -> Vec<String> {
        self.sessions.keys().cloned().collect()
    }
}

/// Whether a message too long to read is this event; DevTools writes the
/// method first, with no space. Words further on are a page's.
fn starts_with_method(message: &[u8], method: &str) -> bool {
    message.starts_with(format!("{{\"method\":\"{method}\"").as_bytes())
}

#[cfg(test)]
#[path = "world_tests.rs"]
mod tests;
