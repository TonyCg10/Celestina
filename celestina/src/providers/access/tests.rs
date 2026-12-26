//! The access backend's worker against a private `dbus-daemon` (plan Task 2):
//! a fake xdg-desktop-portal that owns its name and calls `AccessDialog`. No
//! test touches the session bus or the real permission store.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use celestina_shell::access::{AppId, Identity, Kind, Reply, Request};
use zbus::blocking::Connection;
use zbus::message::Message;
use zbus::names::BusName;
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::{
    AccessBus, AccessEvent, AccessWorker, RequestId, Status, BUS_NAME, CALL_TIMEOUT,
    ERROR_ACCESS_DENIED, ERROR_FAILED, ERROR_INVALID_ARGS, HANDLE_PREFIX, INTERFACE, PATH,
    PORTAL_NAME, REQUEST_INTERFACE,
};
use crate::providers::polkit::testing::{client, unique};
use crate::tray::test_bus::PrivateBus;

const WAIT: Duration = Duration::from_secs(5);
/// How long "nothing happens" is watched for.
const QUIET: Duration = Duration::from_millis(400);
const CAMERA: &str = "camera-web-symbolic";
const SPIKE: &str = "org.calisto.Spike";

type Options = HashMap<String, OwnedValue>;
/// An `AccessDialog` body.
type DialogBody = (
    OwnedObjectPath,
    String,
    String,
    String,
    String,
    String,
    Options,
);
/// An `AccessDialog` answer.
type ResponseBody = (u32, HashMap<String, OwnedValue>);
type Pending = Receiver<zbus::Result<Message>>;

// ---- helpers ------------------------------------------------------------------------------

fn handle(name: &str) -> String {
    format!("{HANDLE_PREFIX}{name}")
}

fn owned(value: Value<'_>) -> OwnedValue {
    match OwnedValue::try_from(value) {
        Ok(owned) => owned,
        Err(err) => panic!("not ownable: {err}"),
    }
}

fn options(pairs: Vec<(&str, Value<'_>)>) -> Options {
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_owned(), owned(value)))
        .collect()
}

fn camera() -> Options {
    options(vec![("icon", Value::from(CAMERA))])
}

fn object(path: &str) -> OwnedObjectPath {
    match ObjectPath::try_from(path) {
        Ok(path) => path.into(),
        Err(err) => panic!("bad path {path}: {err}"),
    }
}

fn error_name(outcome: &zbus::Result<Message>) -> String {
    match outcome {
        Ok(_) => "normal".to_owned(),
        Err(zbus::Error::MethodError(name, _, _)) => name.as_str().to_owned(),
        Err(other) => format!("other: {other}"),
    }
}

/// The answer to a call made with [`FakePortal::send`], within `wait`.
fn answered(pending: &Pending, wait: Duration) -> Option<zbus::Result<Message>> {
    pending.recv_timeout(wait).ok()
}

fn response(outcome: Option<zbus::Result<Message>>) -> ResponseBody {
    match outcome {
        Some(Ok(message)) => match message.body().deserialize::<ResponseBody>() {
            Ok(body) => body,
            Err(err) => panic!("a response with a bad body: {err}"),
        },
        Some(Err(err)) => panic!("an error instead of a response: {err}"),
        None => panic!("no answer"),
    }
}

/// The unique name that owns `name`, if any.
fn owner_of(connection: &Connection, name: &'static str) -> Option<String> {
    let dbus = zbus::blocking::fdo::DBusProxy::new(connection).ok()?;
    let name = BusName::from_static_str(name).ok()?;
    dbus.get_name_owner(name)
        .ok()
        .map(|unique| unique.as_str().to_owned())
}

/// A worker on `bus` and the receiver of its events.
fn worker(bus: &str) -> (AccessWorker, Receiver<AccessEvent>) {
    let (sender, events) = mpsc::channel();
    let shutdown = Arc::new(AtomicBool::new(false));
    let started = AccessWorker::spawn(
        AccessBus::Address(bus.to_owned()),
        move |event| sender.send(event).is_ok(),
        &shutdown,
    );
    match started {
        Ok(worker) => (worker, events),
        Err(err) => panic!("the worker did not start: {err}"),
    }
}

/// The first event that `wanted` accepts within `wait`; others are skipped.
fn wait_for(
    events: &Receiver<AccessEvent>,
    wait: Duration,
    mut wanted: impl FnMut(&AccessEvent) -> bool,
) -> Option<AccessEvent> {
    let until = Instant::now() + wait;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match events.recv_timeout(left) {
            Ok(event) if wanted(&event) => return Some(event),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

fn status(events: &Receiver<AccessEvent>, status: &Status) -> bool {
    wait_for(events, WAIT, |e| e == &AccessEvent::Status(status.clone())).is_some()
}

/// The next `Open`.
fn opened(events: &Receiver<AccessEvent>) -> (RequestId, Request) {
    match wait_for(events, WAIT, |e| matches!(e, AccessEvent::Open { .. })) {
        Some(AccessEvent::Open { id, request }) => (id, request),
        other => panic!("no Open: {other:?}"),
    }
}

fn closed(events: &Receiver<AccessEvent>, id: RequestId) -> bool {
    wait_for(events, WAIT, |e| e == &AccessEvent::Closed { id }).is_some()
}

fn quiet(events: &Receiver<AccessEvent>) -> bool {
    wait_for(events, QUIET, |_| true).is_none()
}

// ---- the fake portal ----------------------------------------------------------------------

/// A peer that plays xdg-desktop-portal: it owns [`PORTAL_NAME`] (or not,
/// as a stranger) and calls the backend. Each call runs on a thread of its
/// own, so a held `AccessDialog` does not block the test.
struct FakePortal {
    connection: Connection,
}

impl FakePortal {
    fn start(bus: &PrivateBus, owner: bool) -> FakePortal {
        let connection = client(bus, WAIT);
        if owner {
            if let Err(err) = connection.request_name(PORTAL_NAME) {
                panic!("cannot own {PORTAL_NAME}: {err}");
            }
        }
        FakePortal { connection }
    }

    /// Calls `member` on `path` and `interface` of the backend with `body`.
    fn send<B>(&self, path: &str, interface: &'static str, member: &'static str, body: B) -> Pending
    where
        B: zbus::export::serde::ser::Serialize + DynamicType + Send + 'static,
    {
        let connection = self.connection.clone();
        let path = object(path);
        let (done, pending) = mpsc::channel();
        thread::spawn(move || {
            let outcome = connection.call_method(
                Some(BUS_NAME),
                path.as_ref(),
                Some(interface),
                member,
                &body,
            );
            let _ = done.send(outcome);
        });
        pending
    }

    fn dialog(&self, handle: &str, app_id: &str, options: Options) -> Pending {
        let body: DialogBody = (
            object(handle),
            app_id.to_owned(),
            String::new(),
            "Access the camera".to_owned(),
            "An app asks for the camera".to_owned(),
            String::new(),
            options,
        );
        self.send(PATH, INTERFACE, "AccessDialog", body)
    }

    fn close(&self, handle: &str) -> Option<zbus::Result<Message>> {
        answered(&self.send(handle, REQUEST_INTERFACE, "Close", ()), WAIT)
    }

    fn unique(&self) -> String {
        unique(&self.connection)
    }
}

/// A worker serving a fake portal on a private bus. Fields drop in order:
/// the worker, the portal, then the bus.
struct Harness {
    worker: AccessWorker,
    events: Receiver<AccessEvent>,
    portal: FakePortal,
    bus: PrivateBus,
}

impl Harness {
    fn start(name: &str) -> Option<Harness> {
        let bus = PrivateBus::start(name)?;
        let portal = FakePortal::start(&bus, true);
        let (worker, events) = worker(bus.address());
        assert!(status(&events, &Status::Owned), "the worker took the name");
        Some(Harness {
            worker,
            events,
            portal,
            bus,
        })
    }

    /// A camera request from the spike, held: its id and the call.
    fn open(&self, name: &str, options: Options) -> (RequestId, Request, Pending) {
        let pending = self.portal.dialog(&handle(name), SPIKE, options);
        let (id, request) = opened(&self.events);
        (id, request, pending)
    }

    /// A request from a host app, which sends an empty id.
    fn open_host(&self, name: &str) -> (RequestId, Request, Pending) {
        let pending = self.portal.dialog(&handle(name), "", camera());
        let (id, request) = opened(&self.events);
        (id, request, pending)
    }
}

// ---- tests --------------------------------------------------------------------------------

#[test]
fn the_worker_owns_the_backend_name() {
    let Some(h) = Harness::start("access-owns") else {
        return;
    };
    let owner = owner_of(&h.portal.connection, BUS_NAME).expect("an owner");
    assert_ne!(owner, h.portal.unique());
    assert!(owner.starts_with(':'));
}

#[test]
fn a_stranger_gets_access_denied_and_no_card() {
    let Some(h) = Harness::start("access-stranger") else {
        return;
    };
    let stranger = FakePortal::start(&h.bus, false);
    let call = stranger.dialog(&handle("s1"), SPIKE, camera());
    assert_eq!(
        error_name(&answered(&call, WAIT).expect("an answer")),
        ERROR_ACCESS_DENIED
    );
    let close = stranger.close(&handle("s1")).expect("an answer");
    assert_eq!(error_name(&close), ERROR_ACCESS_DENIED);
    assert!(quiet(&h.events), "no event");
}

#[test]
fn a_forged_owner_change_is_ignored() {
    let Some(h) = Harness::start("access-forged") else {
        return;
    };
    let stranger = FakePortal::start(&h.bus, false);
    let forged = (PORTAL_NAME, h.portal.unique(), stranger.unique());
    let worker_name = owner_of(&stranger.connection, BUS_NAME).expect("the worker");
    for destination in [None, Some(worker_name.as_str())] {
        stranger
            .connection
            .emit_signal(
                destination,
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameOwnerChanged",
                &forged,
            )
            .expect("the forgery is sent");
    }
    thread::sleep(QUIET);
    let call = stranger.dialog(&handle("f1"), SPIKE, camera());
    assert_eq!(
        error_name(&answered(&call, WAIT).expect("an answer")),
        ERROR_ACCESS_DENIED
    );
    assert!(quiet(&h.events), "no card for the forger");
    // The real portal is still obeyed.
    let (_, request, _call) = h.open("f2", camera());
    assert_eq!(request.kind, Kind::Camera);
}

#[test]
fn a_new_portal_owner_ends_the_old_requests() {
    let Some(h) = Harness::start("access-new-owner") else {
        return;
    };
    let (id, _, old_call) = h.open("n1", camera());
    h.portal
        .connection
        .release_name(PORTAL_NAME)
        .expect("the old portal lets go");
    let next = FakePortal::start(&h.bus, true);
    assert!(closed(&h.events, id), "the old request is closed");
    assert!(
        answered(&old_call, QUIET).is_none(),
        "the old caller gets no reply"
    );
    // The old portal is a stranger now; the new one is obeyed.
    let stale = h.portal.dialog(&handle("n2"), SPIKE, camera());
    assert_eq!(
        error_name(&answered(&stale, WAIT).expect("an answer")),
        ERROR_ACCESS_DENIED
    );
    let fresh = next.dialog(&handle("n3"), SPIKE, camera());
    let (new_id, _) = opened(&h.events);
    assert_ne!(new_id, id);
    h.worker.answer(new_id, Reply::Error);
    assert_eq!(
        error_name(&answered(&fresh, WAIT).expect("an answer")),
        ERROR_FAILED
    );
}

#[test]
fn a_call_opens_a_request_with_the_parsed_model() {
    let Some(h) = Harness::start("access-model") else {
        return;
    };
    let (_, request, _call) = h.open("m1", camera());
    let app_id = AppId::parse(SPIKE)
        .expect("a valid id")
        .expect("not a host app");
    assert_eq!(
        request,
        Request {
            identity: Identity::Unverified(app_id),
            kind: Kind::Camera,
            modal: true,
            choices: Vec::new(),
        }
    );
    let options = options(vec![("modal", Value::from(false))]);
    let (_, generic, _call) = h.open("m2", options);
    assert!(!generic.modal);
    assert_eq!(
        generic.kind,
        Kind::Generic {
            quote: "Access the camera \u{2014} An app asks for the camera".to_owned()
        }
    );
}

#[test]
fn grant_returns_zero_and_choices() {
    let Some(h) = Harness::start("access-grant") else {
        return;
    };
    let choices = vec![(
        "audio".to_owned(),
        "Also the microphone".to_owned(),
        Vec::<(String, String)>::new(),
        "true".to_owned(),
    )];
    let mut with = camera();
    with.insert("choices".to_owned(), owned(Value::from(choices)));
    let (id, request, call) = h.open("g1", with);
    assert_eq!(request.choices.len(), 1);
    h.worker.answer(
        id,
        Reply::Response {
            code: 0,
            choices: Some(vec![("audio".to_owned(), "true".to_owned())]),
        },
    );
    let (code, results) = response(answered(&call, WAIT));
    assert_eq!(code, 0);
    let given = results.get("choices").expect("choices in the results");
    let given = Vec::<(String, String)>::try_from(given.clone()).expect("a(ss)");
    assert_eq!(given, vec![("audio".to_owned(), "true".to_owned())]);
}

#[test]
fn deny_returns_one_and_no_choices() {
    let Some(h) = Harness::start("access-deny") else {
        return;
    };
    let (id, _, call) = h.open("d1", camera());
    h.worker.answer(
        id,
        Reply::Response {
            code: 1,
            choices: None,
        },
    );
    let (code, results) = response(answered(&call, WAIT));
    assert_eq!(code, 1);
    assert!(results.is_empty());
}

#[test]
fn an_error_reply_reaches_the_portal() {
    let Some(h) = Harness::start("access-error") else {
        return;
    };
    let (id, _, call) = h.open("e1", camera());
    h.worker.answer(id, Reply::Error);
    assert_eq!(
        error_name(&answered(&call, WAIT).expect("an answer")),
        ERROR_FAILED
    );
    // A second answer to the same request changes nothing.
    h.worker.answer(id, Reply::Error);
    assert!(quiet(&h.events));
}

#[test]
fn close_from_the_portal_replies_an_error_and_returns_unit() {
    let Some(h) = Harness::start("access-close") else {
        return;
    };
    let (id, _, call) = h.open("c1", camera());
    let close = h.portal.close(&handle("c1")).expect("Close is answered");
    let close = close.expect("Close returns normally");
    assert!(close.body().signature() == "");
    assert!(closed(&h.events, id));
    assert_eq!(
        error_name(&answered(&call, WAIT).expect("an answer")),
        ERROR_FAILED
    );
    let unknown = h.portal.close(&handle("never")).expect("Close is answered");
    assert_eq!(error_name(&unknown), "normal");
    assert!(quiet(&h.events));
}

#[test]
fn a_bad_handle_is_refused() {
    let Some(h) = Harness::start("access-bad-handle") else {
        return;
    };
    for bad in [
        "/org/freedesktop/portal/desktop/session/x1",
        "/org/freedesktop/portal/desktop/request",
        "/org/evil/request/x1",
    ] {
        let call = h.portal.dialog(bad, SPIKE, camera());
        assert_eq!(
            error_name(&answered(&call, WAIT).expect("an answer")),
            ERROR_FAILED,
            "{bad}"
        );
    }
    assert!(quiet(&h.events), "no card");
}

#[test]
fn a_duplicate_handle_is_refused() {
    let Some(h) = Harness::start("access-duplicate") else {
        return;
    };
    let (id, _, first) = h.open("dup", camera());
    let second = h.portal.dialog(&handle("dup"), SPIKE, camera());
    assert_eq!(
        error_name(&answered(&second, WAIT).expect("an answer")),
        ERROR_FAILED
    );
    assert!(quiet(&h.events), "no second card");
    // The first is still held and answerable.
    h.worker.answer(
        id,
        Reply::Response {
            code: 1,
            choices: None,
        },
    );
    assert_eq!(response(answered(&first, WAIT)).0, 1);
}

#[test]
fn a_wrong_signature_is_refused() {
    let Some(h) = Harness::start("access-signature") else {
        return;
    };
    let short = h.portal.send(
        PATH,
        INTERFACE,
        "AccessDialog",
        (object(&handle("w1")), SPIKE.to_owned()),
    );
    assert_eq!(
        error_name(&answered(&short, WAIT).expect("an answer")),
        ERROR_INVALID_ARGS
    );
    // A `choices` of the wrong variant type is a malformed request too.
    let call = h.portal.dialog(
        &handle("w2"),
        SPIKE,
        options(vec![("choices", Value::from("not a list"))]),
    );
    assert_eq!(
        error_name(&answered(&call, WAIT).expect("an answer")),
        ERROR_FAILED
    );
    assert!(quiet(&h.events), "no card");
}

#[test]
fn a_bad_app_id_is_refused() {
    let Some(h) = Harness::start("access-bad-id") else {
        return;
    };
    for bad in ["org..Spike", "org.calisto.Spike.", "org.calisto.Spike/x"] {
        let call = h.portal.dialog(&handle("b1"), bad, camera());
        assert_eq!(
            error_name(&answered(&call, WAIT).expect("an answer")),
            ERROR_FAILED,
            "{bad}"
        );
    }
    assert!(quiet(&h.events), "no card");
    // A host app without an id is a request, not a refusal.
    let (_, request, _call) = h.open_host("b2");
    assert_eq!(request.identity, Identity::Host);
}

#[test]
fn oversized_choices_are_refused() {
    let Some(h) = Harness::start("access-oversized") else {
        return;
    };
    let many: Vec<celestina_shell::access::RawChoice> = (0..10_000)
        .map(|n| (format!("c{n}"), "x".to_owned(), Vec::new(), String::new()))
        .collect();
    let options_list: Vec<(String, String)> = (0..10_000)
        .map(|n| (format!("o{n}"), "x".to_owned()))
        .collect();
    let wide = vec![("c".to_owned(), "x".to_owned(), options_list, String::new())];
    for choices in [many, wide] {
        let call = h.portal.dialog(
            &handle("o1"),
            SPIKE,
            options(vec![("choices", Value::from(choices))]),
        );
        assert_eq!(
            error_name(&answered(&call, WAIT).expect("an answer")),
            ERROR_FAILED
        );
    }
    assert!(quiet(&h.events), "no card");
}

#[test]
fn an_unknown_method_gets_an_error_reply() {
    let Some(h) = Harness::start("access-unknown") else {
        return;
    };
    let unknown = "org.freedesktop.DBus.Error.UnknownMethod";
    let introspect = h.portal.send(
        PATH,
        "org.freedesktop.DBus.Introspectable",
        "Introspect",
        (),
    );
    let get_all = h.portal.send(
        PATH,
        "org.freedesktop.DBus.Properties",
        "GetAll",
        (INTERFACE.to_owned(),),
    );
    let elsewhere = h.portal.send("/org/other", INTERFACE, "AccessDialog", ());
    for call in [introspect, get_all, elsewhere] {
        let outcome = answered(&call, CALL_TIMEOUT).expect("an answer within CALL_TIMEOUT");
        assert_eq!(error_name(&outcome), unknown);
    }
    let ping = h.portal.send(PATH, "org.freedesktop.DBus.Peer", "Ping", ());
    assert_eq!(
        error_name(&answered(&ping, WAIT).expect("an answer")),
        "normal"
    );
    // A stranger still learns nothing.
    let stranger = FakePortal::start(&h.bus, false);
    let probe = stranger.send(
        PATH,
        "org.freedesktop.DBus.Introspectable",
        "Introspect",
        (),
    );
    assert_eq!(
        error_name(&answered(&probe, WAIT).expect("an answer")),
        ERROR_ACCESS_DENIED
    );
    assert!(quiet(&h.events), "no card");
}

#[test]
fn retire_releases_the_name_and_fails_live_calls() {
    let Some(bus) = PrivateBus::start("access-retire") else {
        return;
    };
    let portal = FakePortal::start(&bus, true);
    let (first, first_events) = worker(bus.address());
    assert!(status(&first_events, &Status::Owned));
    let (second, second_events) = worker(bus.address());
    assert!(status(&second_events, &Status::Queued));
    let call = portal.dialog(&handle("r1"), SPIKE, camera());
    let (id, _) = opened(&first_events);
    first.retire().wait();
    assert_eq!(
        error_name(&answered(&call, WAIT).expect("an answer")),
        ERROR_FAILED
    );
    assert!(closed(&first_events, id));
    assert!(status(&second_events, &Status::Owned));
    drop(second);
    let probe = client(&bus, WAIT);
    assert!(
        crate::providers::polkit::testing::eventually(WAIT, || owner_of(&probe, BUS_NAME)
            .is_none()),
        "the name went back to the bus"
    );
}
