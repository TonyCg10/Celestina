//! Tests of the state machine, fed the DevTools messages CEF 158 was seen to send.

use serde_json::json;

use super::*;
use crate::capture::{CaptureError, Measured, ANSWER_MAX};

const TOKEN: &str = "00112233445566778899aabbccddeeff";
const TABLE: [&str; 9] = [
    "Page.enable",
    "Runtime.addBinding",
    "Page.addScriptToEvaluateOnNewDocument",
    "Page.removeScriptToEvaluateOnNewDocument",
    "Target.setAutoAttach",
    "Runtime.runIfWaitingForDebugger",
    "Runtime.evaluate",
    "Page.getLayoutMetrics",
    "Page.captureScreenshot",
];

/// A view's world with what it sent so far.
struct Bench {
    world: World,
    sent: Vec<Value>,
    said: Vec<Said>,
    now: Instant,
}

impl Bench {
    fn new() -> Self {
        Self {
            world: World::new(Receiver::new([7; 16])),
            sent: Vec::new(),
            said: Vec::new(),
            now: Instant::now(),
        }
    }

    fn with(scripts: &[(Feature, Frames)]) -> Self {
        let mut bench = Self::new();
        for (feature, frames) in scripts {
            let turn = bench.world.enable(Script::new(*feature, *frames, "0;"));
            bench.take(turn);
        }
        bench
    }

    fn take(&mut self, turn: Turn) {
        for call in turn.calls {
            self.sent
                .push(serde_json::from_slice(call.as_bytes()).unwrap_or_default());
        }
        self.said.extend(turn.said);
    }

    fn hear(&mut self, message: Value) -> bool {
        let heard = self
            .world
            .received(message.to_string().as_bytes(), self.now);
        self.take(heard.turn);
        heard.ours
    }

    fn event(&mut self, session: &str, method: &str, params: Value) {
        let mut message = json!({"method": method, "params": params});
        if !session.is_empty() {
            message["sessionId"] = session.into();
        }
        self.hear(message);
    }

    fn navigated(&mut self, session: &str, frame: &str, parent: Option<&str>, url: &str) {
        let mut frame = json!({"id": frame, "url": url});
        if let Some(parent) = parent {
            frame["parentId"] = parent.into();
        }
        self.event(session, "Page.frameNavigated", json!({ "frame": frame }));
    }

    fn post(&mut self, session: &str, context: i64, payload: Value) {
        self.event(
            session,
            "Runtime.bindingCalled",
            json!({"name": BINDING, "executionContextId": context, "payload": payload.to_string()}),
        );
    }

    fn hello(&mut self, session: &str, context: i64) {
        self.post(
            session,
            context,
            json!({"kind": "hello", "document": TOKEN, "top": true, "url": "https://a.example/"}),
        );
    }

    /// A hello of the top session with the `n`-th of other tokens.
    fn hello_as(&mut self, context: i64, n: u32) {
        let token = format!("{n:032x}");
        self.post(
            "",
            context,
            json!({"kind": "hello", "document": token, "top": true, "url": ""}),
        );
    }

    fn say(&mut self, session: &str, context: i64) {
        self.post(
            session,
            context,
            json!({"kind": "say", "from": "reader", "text": "readable"}),
        );
    }

    fn attach(&mut self, session: &str) {
        self.event(
            "",
            ATTACHED,
            json!({"sessionId": session, "waitingForDebugger": true,
                   "targetInfo": {"type": "iframe", "targetId": "F", "url": ""}}),
        );
    }

    fn send(&mut self, to: FrameId) -> bool {
        let (taken, turn) = self.world.send(to, Feature::Reader, "{}");
        self.take(turn);
        taken
    }

    /// Features' scripts registered since the last look.
    fn scripts(&self) -> usize {
        let source = |m: &&Value| {
            m["params"]["source"]
                .as_str()
                .is_some_and(|s| s.contains("beriloChannel.begin"))
        };
        self.sent.iter().filter(source).count()
    }

    /// The answer to call `id`, its number first as DevTools writes it.
    fn answer(&mut self, id: i64, result: &str) -> Heard {
        let message = format!("{{\"id\":{id},\"result\":{result}}}");
        let mut heard = self.world.received(message.as_bytes(), self.now);
        self.take(Turn {
            calls: std::mem::take(&mut heard.turn.calls),
            ..Turn::default()
        });
        heard
    }

    fn last_call(&self) -> i64 {
        self.sent
            .last()
            .map_or(0, |m| m["id"].as_i64().unwrap_or(0))
    }

    /// Starts a screenshot of a page this tall in a view of 600 and answers
    /// as far as the picture's call.
    fn shooting(&mut self, height: f64, scale: f32) -> i64 {
        let turn = self.world.capture(600, scale).unwrap_or_default();
        self.take(turn);
        let call = self.last_call();
        self.answer(call, &metrics(height, 1.0));
        let turn = self.world.shoot();
        self.take(turn);
        let call = self.last_call();
        self.answer(call, &metrics(height, 1.0));
        self.last_call()
    }

    /// Methods sent since the last look, with their sessions.
    fn methods(&mut self) -> Vec<(String, String)> {
        self.sent
            .drain(..)
            .map(|m| {
                (
                    m["sessionId"].as_str().unwrap_or_default().to_owned(),
                    m["method"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }

    /// A page with the reader on, its document known.
    fn page() -> (Self, FrameId) {
        let mut bench = Self::with(&[(Feature::Reader, Frames::Top)]);
        bench.navigated("", "T", None, "https://a.example/");
        bench.hello("", 4);
        bench.say("", 4);
        let frame = bench.said.last().map_or(FrameId(0), |s| s.frame.id);
        bench.sent.clear();
        (bench, frame)
    }
}

fn metrics(height: f64, zoom: f64) -> String {
    json!({
        "cssContentSize": {"width": 800, "height": height},
        "cssVisualViewport": {"pageX": 0, "pageY": 120, "zoom": zoom},
    })
    .to_string()
}

fn platform(url: &str) -> bool {
    url.starts_with("https://consent.example/")
}

fn count(methods: &[(String, String)], method: &str) -> usize {
    methods.iter().filter(|(_, m)| m == method).count()
}

#[test]
fn no_call_outside_the_table() {
    let mut bench = Bench::with(&[
        (Feature::Reader, Frames::Top),
        (Feature::Cookies, Frames::Inner(platform)),
        (Feature::Float, Frames::Top),
    ]);
    bench.navigated("", "T", None, "https://a.example/");
    bench.hello("", 4);
    bench.say("", 4);
    if let Some(frame) = bench.said.first().map(|s| s.frame.id) {
        bench.send(frame);
        let (taken, turn) = bench.world.float(frame);
        assert_eq!(taken, Pressed::Sent);
        bench.take(turn);
    }
    bench.attach("S");
    bench.navigated("S", "F", None, "https://consent.example/n");
    for id in FIRST_CALL..FIRST_CALL + 20 {
        bench.hear(json!({"id": id, "result": {"identifier": "1"}}));
    }
    let turn = bench.world.disable(Feature::Cookies);
    bench.take(turn);
    bench.shooting(3000.0, 1.0);
    let sent = bench.methods();
    for (_, method) in &sent {
        assert!(TABLE.contains(&method.as_str()), "{method}");
    }
    for method in TABLE {
        assert!(count(&sent, method) > 0, "{method} was not exercised");
    }
    assert!(!TABLE.contains(&"Runtime.enable"));
}

/// Only `World::float` lends a gesture, always with the one fixed word, and
/// never later than the press.
#[test]
fn only_the_persons_press_lends_a_gesture() {
    let mut bench = Bench::with(&[
        (Feature::Reader, Frames::Top),
        (Feature::Float, Frames::Top),
    ]);
    bench.navigated("", "T", None, "https://a.example/");
    bench.hello("", 4);
    let say = json!({"kind": "say", "from": "float", "text": "playing"});
    bench.post("", 4, say);
    let frame = bench.said[0].frame.id;
    for text in ["go", "{}"] {
        let (taken, turn) = bench.world.send(frame, Feature::Float, text);
        assert!(taken);
        bench.take(turn);
    }
    let lent = |bench: &mut Bench| -> Vec<Value> {
        let sent = bench.sent.drain(..);
        sent.filter(|m| !m["params"]["userGesture"].is_null())
            .collect()
    };
    assert!(lent(&mut bench).is_empty());

    let (taken, turn) = bench.world.float(frame);
    assert_eq!(taken, Pressed::Sent);
    bench.take(turn);
    let calls = lent(&mut bench);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["method"], "Runtime.evaluate");
    assert_eq!(
        calls[0]["params"],
        json!({
            "contextId": 4,
            "expression": Receiver::new([7; 16]).call(Feature::Float, "go"),
            "silent": true,
            "userGesture": true,
        })
    );

    // While its page may be another one, it is refused and never held.
    bench.world.leaving();
    assert_eq!(bench.world.float(frame).0, Pressed::NotNow);
    bench.hello("", 4);
    assert!(lent(&mut bench).is_empty());
    assert_eq!(bench.world.float(frame).0, Pressed::Sent);
    // A frame of it going somewhere says nothing of this document.
    bench.navigated("", "I", Some("T"), "https://a.example/inner");
    assert_eq!(bench.world.float(frame).0, Pressed::NotNow);
    bench.navigated("", "T", None, "https://b.example/");
    assert_eq!(bench.world.float(frame).0, Pressed::Gone);
    bench.world.disable(Feature::Float);
    assert_eq!(bench.world.float(frame).0, Pressed::Gone, "off");
}

#[test]
fn a_translation_waits_whole_and_takes_no_room_of_others() {
    let scripts = [Feature::Translate, Feature::Float, Feature::Reader];
    let mut bench = Bench::with(&scripts.map(|feature| (feature, Frames::Top)));
    bench.navigated("", "T", None, "https://a.example/");
    bench.hello("", 4);
    bench.say("", 4);
    let frame = bench.said[0].frame.id;
    bench.world.leaving();
    bench.sent.clear();
    let text = "a".repeat(128 * 1024);
    let fits = HELD_TRANSLATION_MAX / text.len();
    for _ in 0..fits {
        assert!(bench.world.send(frame, Feature::Translate, &text).0);
    }
    assert!(!bench.world.send(frame, Feature::Translate, "a").0);
    assert!(bench.world.send(frame, Feature::Float, "check").0);
    bench.hello("", 4);
    assert_eq!(count(&bench.methods(), "Runtime.evaluate"), fits + 1);

    // What makes the rest moot always has room, and goes alone.
    bench.world.leaving();
    bench.sent.clear();
    while bench.world.send(frame, Feature::Translate, &text).0 {}
    assert!(
        bench
            .world
            .send_anew(frame, Feature::Translate, "restore")
            .0
    );
    bench.hello("", 4);
    assert_eq!(count(&bench.methods(), "Runtime.evaluate"), 1);
    bench.navigated("", "T", None, "https://b.example/");
    assert!(
        !bench
            .world
            .send_anew(frame, Feature::Translate, "restore")
            .0
    );
}

#[test]
fn a_navigation_drops_every_number() {
    let (mut bench, frame) = Bench::page();
    assert!(bench.send(frame));
    assert_eq!(count(&bench.methods(), "Runtime.evaluate"), 1);
    bench.navigated("", "T", None, "https://b.example/");
    assert!(!bench.send(frame), "the document is gone");
    bench.say("", 4);
    assert_eq!(bench.said.len(), 1, "a number from before is nobody");
    assert_eq!(count(&bench.methods(), "Runtime.evaluate"), 0);
}

#[test]
fn a_message_waits_for_the_next_hello() {
    let (mut bench, frame) = Bench::page();
    // Some other frame of the same process: which one is not said.
    bench.navigated("", "I", Some("T"), "https://a.example/inner");
    for _ in 0..HELD_MAX {
        assert!(bench.send(frame));
    }
    assert!(!bench.send(frame), "the wait is bounded");
    assert_eq!(count(&bench.methods(), "Runtime.evaluate"), 0);
    bench.hello("", 4);
    assert_eq!(count(&bench.methods(), "Runtime.evaluate"), HELD_MAX);
    assert!(bench.send(frame), "the same document keeps its id");

    bench.world.leaving();
    bench.sent.clear();
    assert!(bench.send(frame));
    assert_eq!(count(&bench.methods(), "Runtime.evaluate"), 0);
    // The navigation became a download: the document stays.
    bench.hear(json!({"id": FIRST_CALL + 2, "result": {}}));
    let turn = bench.world.settled();
    bench.take(turn);
    bench.hello("", 4);
    assert_eq!(count(&bench.methods(), "Runtime.evaluate"), 1);
}

#[test]
fn a_reused_number_is_another_document() {
    let (mut bench, frame) = Bench::page();
    bench.navigated("", "I", Some("T"), "https://a.example/inner");
    assert!(bench.send(frame));
    bench.post(
        "",
        4,
        json!({"kind": "hello", "document": "f".repeat(32), "top": true, "url": ""}),
    );
    assert_eq!(count(&bench.methods(), "Runtime.evaluate"), 0);
    assert!(!bench.send(frame));
}

#[test]
fn a_flooding_document_is_ignored_until_it_navigates() {
    let (mut bench, _) = Bench::page();
    bench.said.clear();
    for _ in 0..500 {
        bench.say("", 4);
    }
    assert!(bench.said.len() <= PER_SECOND as usize);
    bench.now += Duration::from_secs(60);
    bench.said.clear();
    bench.say("", 4);
    bench.hello("", 4);
    bench.say("", 4);
    assert!(bench.said.is_empty(), "the limit does not lapse");
    bench.hello_as(4, 1);
    bench.say("", 4);
    assert!(bench.said.is_empty(), "nor does a new token lift it");
    bench.navigated("", "T", None, "https://a.example/2");
    bench.hello("", 6);
    bench.say("", 6);
    assert_eq!(bench.said.len(), 1);
}

#[test]
fn a_new_token_for_each_message_is_a_flood_too() {
    let (mut bench, _) = Bench::page();
    bench.said.clear();
    for token in 0..500 {
        bench.hello_as(4, token);
        bench.say("", 4);
    }
    assert!(bench.said.len() <= PER_SECOND as usize);
}

#[test]
fn a_long_message_is_read_only_when_its_method_is_the_attach() {
    let long = "a".repeat(DEVTOOLS_MAX);
    let ours = |head: &str| {
        let message = format!(r#"{{{head}"url":"{long}"}},"sessionId":"S"}}"#);
        let mut world = World::new(Receiver::new([7; 16]));
        world.received(message.as_bytes(), Instant::now()).ours
    };
    assert!(ours(
        r#""method":"Target.attachedToTarget","params":{"sessionId":"T","#
    ));
    for head in [
        r#""method":"Page.frameNavigated","params":{"name":"Target.attachedToTarget","#,
        r#""method":"Target.attachedToTargetToo","params":{"#,
    ] {
        assert!(!ours(head), "{head}");
    }
}

#[test]
fn the_navigations_of_other_frames_mute_no_document() {
    let (mut bench, _) = Bench::page();
    bench.said.clear();
    for n in 0..400 {
        bench.navigated("", "I", Some("T"), "https://a.example/inner");
        for id in 0..2 {
            bench.hear(json!({"id": FIRST_CALL + n * 2 + id, "result": {}}));
        }
        for (_, method) in bench.methods() {
            if method == "Runtime.addBinding" {
                bench.hello("", 4);
            }
        }
    }
    bench.say("", 4);
    assert_eq!(bench.said.len(), 1);
}

#[test]
fn a_feature_that_is_off_is_not_heard() {
    let (mut bench, frame) = Bench::page();
    bench.said.clear();
    bench.post(
        "",
        4,
        json!({"kind": "say", "from": "cookies", "text": "sent"}),
    );
    assert!(bench.said.is_empty(), "never on");
    let turn = bench.world.disable(Feature::Reader);
    bench.take(turn);
    bench.say("", 4);
    assert!(bench.said.is_empty(), "turned off");
    assert!(!bench.send(frame));
}

#[test]
fn a_script_turned_off_before_its_answer_is_removed() {
    let mut bench = Bench::with(&[(Feature::Reader, Frames::Top)]);
    let script = bench
        .sent
        .iter()
        .find(|m| m["method"] == "Page.addScriptToEvaluateOnNewDocument")
        .and_then(|m| m["id"].as_i64());
    let turn = bench.world.disable(Feature::Reader);
    bench.take(turn);
    bench.sent.clear();
    bench.hear(json!({"id": script, "result": {"identifier": "3"}}));
    assert_eq!(bench.sent.len(), 1);
    assert_eq!(
        bench.sent[0]["method"],
        "Page.removeScriptToEvaluateOnNewDocument"
    );
    assert_eq!(bench.sent[0]["params"]["identifier"], "3");
}

#[test]
fn an_attached_frame_is_always_resumed() {
    let resumed = |bench: &mut Bench, session: &str| {
        let sent = bench.methods();
        let own: Vec<_> = sent.iter().filter(|(s, _)| s == session).collect();
        own.last()
            .is_some_and(|(_, m)| m == "Runtime.runIfWaitingForDebugger")
    };
    let mut bench = Bench::with(&[(Feature::Cookies, Frames::Inner(platform))]);
    for n in 0..SESSIONS_MAX + 5 {
        let session = format!("S{n}");
        bench.attach(&session);
        assert!(resumed(&mut bench, &session), "{session}");
    }
    assert_eq!(bench.world.sessions.len(), SESSIONS_MAX);
    bench.attach("S0");
    assert!(resumed(&mut bench, "S0"), "twice");
    // Turned off while DevTools was attaching one, and one too long to read.
    let turn = bench.world.disable(Feature::Cookies);
    bench.take(turn);
    bench.attach("late");
    assert!(resumed(&mut bench, "late"));
    bench.event(
        "",
        ATTACHED,
        json!({"sessionId": "long", "targetInfo": {"url": "a".repeat(DEVTOOLS_MAX)}}),
    );
    assert!(resumed(&mut bench, "long"));
}

#[test]
fn only_a_named_address_gets_the_script_in_a_frame() {
    let mut bench = Bench::with(&[
        (Feature::Reader, Frames::Top),
        (Feature::Cookies, Frames::Inner(platform)),
    ]);
    bench.sent.clear();
    bench.attach("S");
    bench.navigated("S", "F", None, "https://ads.example/");
    let sent = bench.methods();
    assert_eq!(count(&sent, "Page.addScriptToEvaluateOnNewDocument"), 0);
    assert_eq!(count(&sent, "Runtime.addBinding"), 0);
    bench.navigated("S", "F", None, "https://consent.example/n");
    assert_eq!(bench.scripts(), 1);
    assert!(count(&bench.methods(), "Runtime.addBinding") > 0);
    bench.hello("S", 2);
    bench.post(
        "S",
        2,
        json!({"kind": "say", "from": "cookies", "text": "sent"}),
    );
    assert_eq!(bench.said.len(), 1);
    assert!(!bench.said[0].frame.top, "a frame of another site is not");
}

#[test]
fn frames_attach_only_while_a_script_runs_in_them() {
    let mut bench = Bench::with(&[(Feature::Reader, Frames::Top)]);
    assert_eq!(count(&bench.methods(), "Target.setAutoAttach"), 0);
    let turn = bench
        .world
        .enable(Script::new(Feature::Cookies, Frames::Inner(platform), "0;"));
    bench.take(turn);
    assert_eq!(count(&bench.methods(), "Target.setAutoAttach"), 1);
    let turn = bench.world.disable(Feature::Cookies);
    bench.take(turn);
    let off = bench
        .sent
        .iter()
        .find(|m| m["method"] == "Target.setAutoAttach");
    assert_eq!(off.map(|m| &m["params"]["autoAttach"]), Some(&json!(false)));
}

#[test]
fn documents_are_bounded_and_other_calls_are_not_ours() {
    let (mut bench, _) = Bench::page();
    for context in 10..2000 {
        bench.hello("", context);
    }
    let documents = bench.world.sessions.get("").map(|s| s.documents.len());
    assert_eq!(documents, Some(DOCUMENTS_MAX));
    assert!(!bench.hear(json!({"id": 3, "result": {"data": "x"}})));
    assert!(bench.hear(json!({"id": FIRST_CALL, "result": {}})));
    assert!(bench.hear(json!({"id": 3, "sessionId": "S", "result": {}})));
    assert!(!bench.hear(json!("x")));
}

/// The view asked for after the first look, and the scroll to come back to.
fn asked(page: f64, zoom: f64, view: u32, scale: f32) -> Option<Measured> {
    let mut bench = Bench::new();
    let turn = bench.world.capture(view, scale).unwrap_or_default();
    bench.take(turn);
    let call = bench.last_call();
    bench.answer(call, &metrics(page, zoom)).turn.measured
}

#[test]
fn the_view_grows_to_the_page_within_the_cap() {
    let height = |m: Option<Measured>| m.map(|m| m.height);
    assert_eq!(height(asked(3000.0, 1.0, 600, 1.0)), Some(3000));
    assert_eq!(height(asked(41_200.0, 1.0, 600, 1.0)), Some(16_000));
    assert_eq!(height(asked(41_200.0, 1.0, 600, 1.5)), Some(10_666));
    assert_eq!(height(asked(3000.0, 1.5, 600, 1.0)), Some(4500), "zoomed");
    assert_eq!(
        height(asked(100.0, 1.0, 600, 1.0)),
        Some(600),
        "never shorter"
    );
    assert_eq!(
        asked(3000.0, 1.0, 600, 1.0).map(|m| m.scroll),
        Some((0.0, 120.0))
    );
}

#[test]
fn the_picture_is_asked_once_the_view_is_tall() {
    let mut bench = Bench::new();
    assert!(bench.world.shoot().calls.is_empty(), "nothing to shoot");
    let call = bench.shooting(41_200.0, 1.5);
    assert_eq!(
        bench.sent.last().map(|m| m["method"].clone()),
        Some("Page.captureScreenshot".into())
    );
    assert!(bench.world.capture(600, 1.0).is_none(), "one at a time");
    assert!(bench.world.shoot().calls.is_empty());
    let heard = bench.answer(call, "{\"data\":\"aGk=\"}");
    assert!(heard.ours);
    let shot = heard.turn.captured.and_then(Result::ok);
    let shot = shot.map(|c| (c.base64().map(str::to_owned), c.height, c.full));
    assert_eq!(shot, Some((Some("aGk=".to_owned()), 15_999, 61_800)));
}

#[test]
fn a_screenshot_longer_than_other_messages_is_read_up_to_its_bound() {
    let mut bench = Bench::new();
    let long = |size: usize| format!("{{\"data\":\"{}\"}}", "A".repeat(size));
    let call = bench.shooting(600.0, 1.0);
    let heard = bench.answer(call, &long(DEVTOOLS_MAX + 1));
    let read = heard.turn.captured.and_then(Result::ok);
    assert_eq!(
        read.and_then(|c| c.base64().map(str::len)),
        Some(DEVTOOLS_MAX + 1)
    );
    let call = bench.shooting(600.0, 1.0);
    let heard = bench.answer(call, &long(ANSWER_MAX));
    assert_eq!(heard.turn.captured, Some(Err(CaptureError::TooLarge)));
}

#[test]
fn a_screenshot_that_cannot_come_says_so() {
    let mut bench = Bench::new();
    bench.shooting(600.0, 1.0);
    assert_eq!(
        bench.world.crashed().captured,
        Some(Err(CaptureError::Failed))
    );
    let turn = bench.world.capture(600, 1.0).unwrap_or_default();
    bench.take(turn);
    let call = bench.last_call();
    let refused = format!("{{\"id\":{call},\"error\":{{\"code\":-1}}}}");
    let heard = bench.world.received(refused.as_bytes(), bench.now);
    assert_eq!(heard.turn.captured, Some(Err(CaptureError::Failed)));
}

#[test]
fn a_cancelled_screenshot_ends_in_nothing() {
    let mut bench = Bench::new();
    let call = bench.shooting(600.0, 1.0);
    bench.world.cancel_capture();
    assert!(bench
        .answer(call, "{\"data\":\"aGk=\"}")
        .turn
        .captured
        .is_none());
}
