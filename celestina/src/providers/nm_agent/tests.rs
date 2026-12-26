//! The secret agent against a private `dbus-daemon` with a fake
//! NetworkManager, and the VPN dialog runner with fake dialogs. No test
//! touches the system bus.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use celestina_shell::nm_secrets::{
    Ending, FieldLabel, Request, Value as Plain, VpnDialogInput, AGENT_IDENTIFIER, AGENT_PATH,
    ALLOW_INTERACTION, CAP_VPN_HINTS, ERROR_PERMISSION_DENIED, ERROR_PREFIX, NM_NAME, NO_ERRORS,
    REQUEST_NEW,
};
use celestina_ui::Secret;
use zbus::blocking::Connection;
use zbus::message::Message;
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zeroize::Zeroizing;

use super::bus::{
    settings, Connections, ACTIVATED, ACTIVE_INTERFACE, AGENT_INTERFACE, MANAGER_INTERFACE,
    MANAGER_PATH, NM_PATH, STATE_CHANGED,
};
use super::reply::Kept;
use super::vpn::{self, Dialogs, Failure, Outcome, Wanted, MAX_OUTPUT};
use super::{NmAgentBus, NmAgentEvent, NmAgentWorker, RequestId, SecretReply, Status};
use crate::providers::polkit::testing::{client, eventually, unique, Service};
use crate::tray::test_bus::PrivateBus;

/// Generous: the host may be building something else.
const WAIT: Duration = Duration::from_secs(20);
/// How long "nothing happens" is watched for.
const QUIET: Duration = Duration::from_millis(400);
const WIFI_PATH: &str = "/org/freedesktop/NetworkManager/Settings/7";
const VPN_PATH: &str = "/org/freedesktop/NetworkManager/Settings/9";
const ACTIVE_PATH: &str = "/org/freedesktop/NetworkManager/ActiveConnection/3";
const WIFI_SECURITY: &str = "802-11-wireless-security";
const OPENVPN: &str = "org.freedesktop.NetworkManager.openvpn";
const UUID: &str = "00000000-0000-0000-0000-000000000000";
const STORED: &str = "stored-secret-value";
const PASSWORD_UI: &str = include_str!("fixtures/openvpn-external-ui.ini");
const CHALLENGE_UI: &str = include_str!("fixtures/openvpn-external-ui-challenge.ini");
const NOTHING_UI: &str = include_str!("fixtures/openvpn-external-ui-nothing.ini");

type Settings = HashMap<String, HashMap<String, OwnedValue>>;
type Pending = Receiver<zbus::Result<Message>>;

// ---- values -------------------------------------------------------------------------------

fn owned(value: Value<'_>) -> OwnedValue {
    OwnedValue::try_from(value).expect("an ownable value")
}

fn object(path: &str) -> OwnedObjectPath {
    ObjectPath::try_from(path).expect("a path").into()
}

fn setting(pairs: Vec<(&str, Value<'_>)>) -> HashMap<String, OwnedValue> {
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_owned(), owned(value)))
        .collect()
}

fn wifi() -> Settings {
    HashMap::from([
        (
            "connection".to_owned(),
            setting(vec![
                ("id", Value::from("Home")),
                ("type", Value::from("802-11-wireless")),
                ("uuid", Value::from(UUID)),
            ]),
        ),
        (
            "802-11-wireless".to_owned(),
            setting(vec![("ssid", Value::from(b"Home".to_vec()))]),
        ),
        (
            WIFI_SECURITY.to_owned(),
            setting(vec![
                ("key-mgmt", Value::from("wpa-psk")),
                ("psk", Value::from(STORED)),
            ]),
        ),
    ])
}

fn vpn_connection() -> Settings {
    let data = HashMap::from([("username", "tester"), ("password", STORED)]);
    let secrets = HashMap::from([("password", STORED)]);
    HashMap::from([
        (
            "connection".to_owned(),
            setting(vec![
                ("id", Value::from("Work")),
                ("type", Value::from("vpn")),
                ("uuid", Value::from(UUID)),
            ]),
        ),
        (
            "vpn".to_owned(),
            setting(vec![
                ("service-type", Value::from(OPENVPN)),
                ("data", Value::from(data)),
                ("secrets", Value::from(secrets)),
            ]),
        ),
    ])
}

fn typed(key: &str, text: &str) -> SecretReply {
    let mut secret = Secret::new();
    for c in text.chars() {
        secret.push(c).expect("room");
    }
    SecretReply::new(vec![(key.to_owned(), secret)])
}

fn error_name(outcome: Option<zbus::Result<Message>>) -> String {
    match outcome {
        None => "no answer".to_owned(),
        Some(Ok(_)) => "normal".to_owned(),
        Some(Err(zbus::Error::MethodError(name, _, _))) => name
            .as_str()
            .strip_prefix(ERROR_PREFIX)
            .unwrap_or(name.as_str())
            .to_owned(),
        Some(Err(other)) => format!("other: {other}"),
    }
}

fn ended(pending: &Pending) -> String {
    error_name(pending.recv_timeout(WAIT).ok())
}

/// The secrets of a normal `GetSecrets` reply.
fn secrets(pending: &Pending) -> Settings {
    let message = pending
        .recv_timeout(WAIT)
        .expect("an answer")
        .expect("no error");
    message.body().deserialize().expect("a{sa{sv}}")
}

fn vpn_secrets(pending: &Pending) -> HashMap<String, String> {
    let mut reply = secrets(pending);
    assert_eq!(reply.len(), 1);
    let mut vpn = reply.remove("vpn").expect("the vpn setting");
    assert_eq!(vpn.len(), 1);
    HashMap::try_from(vpn.remove("secrets").expect("its secrets")).expect("a{ss}")
}

// ---- the fake NetworkManager --------------------------------------------------------------

#[derive(Default)]
struct NmState {
    refuse: bool,
    /// Each registration: the agent's unique name, its identifier and its
    /// capabilities.
    registered: Vec<(String, String, u32)>,
    unregistered: usize,
    /// `(object, connection, state)` of each active connection.
    active: Vec<(String, String, u32)>,
}

struct FakeNm {
    state: Arc<Mutex<NmState>>,
    service: Service,
}

impl FakeNm {
    fn start(bus: &PrivateBus, refuse: bool) -> FakeNm {
        let state = Arc::new(Mutex::new(NmState {
            refuse,
            ..NmState::default()
        }));
        let own = Arc::clone(&state);
        let service = Service::start(bus, NM_NAME, move |connection, message| {
            let mut state = own.lock().expect("the state");
            serve(&mut state, connection, message);
        });
        FakeNm { state, service }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, NmState> {
        self.state.lock().expect("the state")
    }

    /// The agent's unique name, once it registered.
    fn agent(&self) -> String {
        assert!(eventually(WAIT, || !self.state().registered.is_empty()));
        self.state().registered[0].0.clone()
    }

    fn state_changed(&self, state: u32) {
        emit_state(&self.service.connection, None, state);
    }
}

fn serve(state: &mut NmState, connection: &Connection, message: &Message) {
    let header = message.header();
    let member = header.member().map(|m| m.as_str().to_owned());
    let path = header.path().map(|p| p.as_str().to_owned());
    let sent = match member.as_deref() {
        Some("RegisterWithCapabilities") => {
            assert_eq!(path.as_deref(), Some(MANAGER_PATH));
            assert_eq!(
                header.interface().map(|i| i.as_str()),
                Some(MANAGER_INTERFACE)
            );
            let (identifier, capabilities) = message.body().deserialize().expect("su");
            let sender = header.sender().expect("a sender").as_str().to_owned();
            state.registered.push((sender, identifier, capabilities));
            if state.refuse {
                connection.reply_error(&header, "org.freedesktop.DBus.Error.Failed", &("no",))
            } else {
                connection.reply(&header, &())
            }
        }
        Some("Unregister") => {
            state.unregistered += 1;
            connection.reply(&header, &())
        }
        Some("Get") => {
            assert_eq!(path.as_deref(), Some(NM_PATH));
            let list: Vec<OwnedObjectPath> =
                state.active.iter().map(|(at, _, _)| object(at)).collect();
            connection.reply(&header, &Value::from(list))
        }
        Some("GetAll") => {
            let found = state
                .active
                .iter()
                .find(|(at, _, _)| Some(at) == path.as_ref());
            let (_, of, now) = found.expect("a known activation");
            let properties = setting(vec![
                ("Connection", Value::from(object(of))),
                ("State", Value::from(*now)),
            ]);
            connection.reply(&header, &properties)
        }
        _ => connection.reply_error(&header, "org.freedesktop.DBus.Error.UnknownMethod", &("",)),
    };
    let _ = sent;
}

fn emit_state(connection: &Connection, destination: Option<&str>, state: u32) {
    connection
        .emit_signal(
            destination,
            ACTIVE_PATH,
            ACTIVE_INTERFACE,
            STATE_CHANGED,
            &(state, 0u32),
        )
        .expect("the signal is sent");
}

/// Calls `member` of the agent at `agent` on a thread of its own, so a held
/// call does not block the test.
fn send<B>(from: &Connection, agent: &str, member: &'static str, body: B) -> Pending
where
    B: zbus::export::serde::ser::Serialize + DynamicType + Send + 'static,
{
    let connection = from.clone();
    let agent = agent.to_owned();
    let (done, pending) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(connection.call_method(
            Some(agent.as_str()),
            AGENT_PATH,
            Some(AGENT_INTERFACE),
            member,
            &body,
        ));
    });
    pending
}

// ---- the harness --------------------------------------------------------------------------

fn worker(bus: &PrivateBus, dialogs: Dialogs) -> (NmAgentWorker, Receiver<NmAgentEvent>) {
    let (sender, events) = mpsc::channel();
    let worker = NmAgentWorker::spawn_with(
        NmAgentBus::Address(bus.address().to_owned()),
        dialogs,
        Box::new(move |event| sender.send(event).is_ok()),
        &Arc::new(AtomicBool::new(false)),
    )
    .expect("the worker starts");
    (worker, events)
}

fn wait_for(
    events: &Receiver<NmAgentEvent>,
    mut wanted: impl FnMut(&NmAgentEvent) -> bool,
) -> bool {
    let until = Instant::now() + WAIT;
    while let Ok(event) = events.recv_timeout(until.saturating_duration_since(Instant::now())) {
        if wanted(&event) {
            return true;
        }
    }
    false
}

fn status(events: &Receiver<NmAgentEvent>, status: Status) -> bool {
    let wanted = NmAgentEvent::Status(status);
    wait_for(events, |event| *event == wanted)
}

fn asked(events: &Receiver<NmAgentEvent>) -> (RequestId, Request) {
    match events.recv_timeout(WAIT) {
        Ok(NmAgentEvent::Asked { id, request }) => (id, request),
        other => panic!("no request: {other:?}"),
    }
}

fn quiet(events: &Receiver<NmAgentEvent>) -> bool {
    events.recv_timeout(QUIET).is_err()
}

/// A registered worker. Fields drop in order: the worker, NetworkManager, the
/// bus, the plugins.
struct Harness {
    worker: NmAgentWorker,
    events: Receiver<NmAgentEvent>,
    agent: String,
    nm: FakeNm,
    bus: PrivateBus,
    plugins: Plugins,
}

impl Harness {
    fn start(name: &str) -> Option<Harness> {
        let bus = PrivateBus::start(name)?;
        let plugins = Plugins::new(name);
        let nm = FakeNm::start(&bus, false);
        let (worker, events) = worker(&bus, plugins.dialogs(WAIT));
        assert!(status(&events, Status::Registered));
        let agent = nm.agent();
        Some(Harness {
            worker,
            events,
            agent,
            nm,
            bus,
            plugins,
        })
    }

    fn call<B>(&self, member: &'static str, body: B) -> Pending
    where
        B: zbus::export::serde::ser::Serialize + DynamicType + Send + 'static,
    {
        send(&self.nm.service.connection, &self.agent, member, body)
    }

    fn get(&self, connection: Settings, path: &str, setting: &str, flags: u32) -> Pending {
        self.call(
            "GetSecrets",
            (
                connection,
                object(path),
                setting.to_owned(),
                Vec::<String>::new(),
                flags,
            ),
        )
    }

    fn get_wifi(&self) -> Pending {
        self.get(wifi(), WIFI_PATH, WIFI_SECURITY, ALLOW_INTERACTION)
    }

    fn get_vpn(&self, flags: u32) -> Pending {
        self.get(vpn_connection(), VPN_PATH, "vpn", ALLOW_INTERACTION | flags)
    }

    /// Answers a Wi-Fi request whose activation NetworkManager lists.
    fn answered_wifi(&self) {
        self.nm.state().active = vec![(ACTIVE_PATH.to_owned(), WIFI_PATH.to_owned(), 1)];
        let call = self.get_wifi();
        let (id, _) = asked(&self.events);
        self.worker.answer(id, Ok(typed("psk", "12345678")));
        assert_eq!(secrets(&call).len(), 1);
    }
}

// ---- fake VPN plugins ---------------------------------------------------------------------

/// A tree with a plugin directory, removed when dropped.
struct Plugins(PathBuf);

impl Plugins {
    fn new(name: &str) -> Plugins {
        let root = std::env::temp_dir().join(format!("celestina-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("the tree");
        let root = fs::canonicalize(root).expect("the tree");
        fs::create_dir(root.join("VPN")).expect("the directory");
        for dir in [&root, &root.join("VPN")] {
            chmod(dir, 0o755);
        }
        Plugins(root)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Trusts this tree's owner in place of root.
    fn dialogs(&self, deadline: Duration) -> Dialogs {
        Dialogs {
            dir: self.at("VPN"),
            owner: fs::metadata(&self.0).expect("the tree").uid(),
            top: self.0.clone(),
            deadline,
        }
    }

    /// Installs a plugin for [`OPENVPN`] whose dialog is the shell script
    /// `body`.
    fn install(&self, body: &str, external_ui: bool) {
        let (source, dialog) = (self.at("dialog.sh"), self.at("dialog"));
        fs::write(&source, format!("#!/bin/sh\n{body}\n")).expect("the script");
        // Copied by another process: a descriptor of this one open for
        // writing, inherited by another test's child, makes the start fail
        // with "text file busy".
        let copied = Process::new("cp").arg(&source).arg(&dialog).status();
        assert!(copied.expect("cp").success());
        chmod(&dialog, 0o755);
        let name = self.at("VPN/openvpn.name");
        let text = format!(
            "# a plugin\n[VPN Connection]\nname=openvpn\nservice={OPENVPN}\n\n[GNOME]\n\
             auth-dialog={}\nsupports-external-ui-mode={external_ui}\nsupports-hints=true\n",
            dialog.display()
        );
        fs::write(&name, text).expect("the name file");
        chmod(&name, 0o644);
    }

    /// Installs a dialog that notes its arguments, environment and input, and
    /// prints `output`.
    fn install_printing(&self, output: &str) {
        fs::write(self.at("output"), output).expect("the output");
        let root = self.0.display();
        self.install(
            &format!(
                "printf '%s\\n' \"$@\" > {root}/args\nenv > {root}/env\n\
                 cat > {root}/stdin\ncat {root}/output"
            ),
            true,
        );
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.at(name)).expect("the note")
    }
}

impl Drop for Plugins {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn chmod(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("chmod");
}

fn input() -> VpnDialogInput {
    VpnDialogInput {
        uuid: UUID.to_owned(),
        name: "Work".to_owned(),
        service: OPENVPN.to_owned(),
        data: vec![("username".to_owned(), "tester".to_owned())],
        hints: vec!["x-vpn-message:Enter code".to_owned()],
        request_new: true,
    }
}

fn ask(dialogs: &Dialogs) -> Outcome {
    vpn::ask(dialogs, &input(), &AtomicBool::new(false))
}

fn failure(outcome: &Outcome) -> Option<Failure> {
    match outcome {
        Outcome::Failed(failure) => Some(*failure),
        Outcome::Wanted(_) | Outcome::Unsupported => None,
    }
}

fn parsed(text: &str) -> Option<Wanted> {
    vpn::parse(text.as_bytes()).ok()
}

fn names(wanted: &Wanted) -> Vec<(&str, FieldLabel)> {
    let fields = wanted.fields.iter();
    fields
        .map(|field| (field.key.as_str(), field.label.clone()))
        .collect()
}

fn kept(wanted: &Wanted) -> Vec<(&str, &[u8])> {
    let kept = wanted.kept.iter();
    kept.map(|(key, value)| (key.as_str(), value.as_slice()))
        .collect()
}

// ---- registration and callers -------------------------------------------------------------

#[test]
fn it_registers_with_vpn_hints() {
    let Some(h) = Harness::start("nm-registers") else {
        return;
    };
    let (_, identifier, capabilities) = h.nm.state().registered[0].clone();
    assert_eq!(identifier, AGENT_IDENTIFIER);
    assert_eq!(capabilities, CAP_VPN_HINTS);
}

#[test]
fn a_stranger_gets_permission_denied_and_no_card() {
    let Some(h) = Harness::start("nm-stranger") else {
        return;
    };
    let stranger = client(&h.bus, WAIT);
    let body = (
        wifi(),
        object(WIFI_PATH),
        WIFI_SECURITY.to_owned(),
        Vec::<String>::new(),
        ALLOW_INTERACTION,
    );
    let denied = ERROR_PERMISSION_DENIED
        .strip_prefix(ERROR_PREFIX)
        .expect("the prefix");
    let get = send(&stranger, &h.agent, "GetSecrets", body);
    assert_eq!(ended(&get), denied);
    let cancel = (object(WIFI_PATH), WIFI_SECURITY.to_owned());
    let cancel = send(&stranger, &h.agent, "CancelGetSecrets", cancel);
    assert_eq!(ended(&cancel), denied);
    assert!(quiet(&h.events));
}

#[test]
fn a_forged_owner_change_is_ignored() {
    let Some(h) = Harness::start("nm-forged") else {
        return;
    };
    let stranger = client(&h.bus, WAIT);
    let forged = (NM_NAME, unique(&h.nm.service.connection), unique(&stranger));
    for destination in [None, Some(h.agent.as_str())] {
        stranger
            .emit_signal(
                destination,
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameOwnerChanged",
                &forged,
            )
            .expect("the forgery is sent");
    }
    assert!(quiet(&h.events));
    let cancel = (object(WIFI_PATH), WIFI_SECURITY.to_owned());
    let cancel = send(&stranger, &h.agent, "CancelGetSecrets", cancel);
    assert_eq!(ended(&cancel), "PermissionDenied");
    // The real one is still obeyed.
    let _call = h.get_wifi();
    asked(&h.events);
}

#[test]
fn a_new_nm_owner_ends_old_requests_and_registers_again() {
    let Some(mut h) = Harness::start("nm-restart") else {
        return;
    };
    let _call = h.get_wifi();
    let (id, _) = asked(&h.events);
    h.nm.service.stop();
    assert_eq!(
        h.events.recv_timeout(WAIT),
        Ok(NmAgentEvent::Canceled { id })
    );
    assert!(status(&h.events, Status::Unregistered));
    h.nm = FakeNm::start(&h.bus, false);
    assert!(status(&h.events, Status::Registered));
    assert_eq!(h.nm.agent(), h.agent);
    // The old id is dead; the new owner is served.
    h.worker.answer(id, Ok(typed("psk", "12345678")));
    let call = h.get_wifi();
    let (fresh, _) = asked(&h.events);
    assert_ne!(fresh, id);
    h.worker.answer(fresh, Err(Ending::Canceled));
    assert_eq!(ended(&call), "UserCanceled");
}

#[test]
fn a_refused_registration_is_tried_again() {
    let Some(bus) = PrivateBus::start("nm-refused") else {
        return;
    };
    let plugins = Plugins::new("nm-refused");
    let nm = FakeNm::start(&bus, true);
    let (_worker, events) = worker(&bus, plugins.dialogs(WAIT));
    assert!(status(&events, Status::Unregistered));
    assert!(quiet(&events));
    assert_eq!(nm.state().registered.len(), 1, "not at once");
    nm.state().refuse = false;
    assert!(status(&events, Status::Registered));
    assert_eq!(nm.state().registered.len(), 2);
    // The next owner is asked again too.
    drop(nm);
    assert!(status(&events, Status::Unregistered));
    let _nm = FakeNm::start(&bus, false);
    assert!(status(&events, Status::Registered));
}

#[test]
fn without_networkmanager_it_waits_for_one() {
    let Some(bus) = PrivateBus::start("nm-absent") else {
        return;
    };
    let plugins = Plugins::new("nm-absent");
    let (_worker, events) = worker(&bus, plugins.dialogs(WAIT));
    assert!(status(&events, Status::Unregistered));
    let _nm = FakeNm::start(&bus, false);
    assert!(status(&events, Status::Registered));
}

// ---- requests and answers -----------------------------------------------------------------

#[test]
fn an_answer_reaches_nm_as_psk() {
    let Some(h) = Harness::start("nm-psk") else {
        return;
    };
    let call = h.get_wifi();
    let (id, request) = asked(&h.events);
    assert_eq!(request.path, WIFI_PATH);
    assert_eq!(request.name.as_deref(), Some("Home"));
    assert!(!format!("{request:?}").contains(STORED));
    h.worker.answer(id, Ok(typed("psk", "correct horse")));
    let mut reply = secrets(&call);
    assert_eq!(reply.len(), 1);
    let mut security = reply.remove(WIFI_SECURITY).expect("the setting");
    assert_eq!(security.len(), 1);
    let psk = String::try_from(security.remove("psk").expect("psk"));
    assert_eq!(psk.as_deref(), Ok("correct horse"));
}

#[test]
fn a_cancel_answers_agent_canceled() {
    let Some(h) = Harness::start("nm-cancel") else {
        return;
    };
    let call = h.get_wifi();
    let (id, _) = asked(&h.events);
    let other = (object(WIFI_PATH), "802-1x".to_owned());
    assert_eq!(ended(&h.call("CancelGetSecrets", other)), "normal");
    assert!(quiet(&h.events), "another setting's request is untouched");
    let cancel = (object(WIFI_PATH), WIFI_SECURITY.to_owned());
    assert_eq!(ended(&h.call("CancelGetSecrets", cancel)), "normal");
    assert_eq!(ended(&call), "AgentCanceled");
    assert_eq!(
        h.events.recv_timeout(WAIT),
        Ok(NmAgentEvent::Canceled { id })
    );
}

#[test]
fn a_repeated_request_replaces_the_held_one() {
    let Some(h) = Harness::start("nm-repeat") else {
        return;
    };
    let old = h.get_wifi();
    let (id, _) = asked(&h.events);
    let new = h.get_wifi();
    assert_eq!(ended(&old), "AgentCanceled");
    assert_eq!(
        h.events.recv_timeout(WAIT),
        Ok(NmAgentEvent::Canceled { id })
    );
    let (id, _) = asked(&h.events);
    h.worker.refuse(id);
    assert_eq!(ended(&new), "NoSecrets");
}

#[test]
fn save_and_delete_reply_empty() {
    let Some(h) = Harness::start("nm-save") else {
        return;
    };
    for member in ["SaveSecrets", "DeleteSecrets"] {
        let call = h.call(member, (wifi(), object(WIFI_PATH)));
        let reply = call.recv_timeout(WAIT).expect("an answer").expect(member);
        assert_eq!(*reply.header().signature(), "");
    }
    let unknown = h.call("Unheard", ());
    assert_eq!(ended(&unknown), "org.freedesktop.DBus.Error.UnknownMethod");
    assert!(quiet(&h.events));
}

#[test]
fn without_interaction_answers_no_secrets_at_once() {
    let Some(h) = Harness::start("nm-silent") else {
        return;
    };
    let call = h.get(wifi(), WIFI_PATH, WIFI_SECURITY, REQUEST_NEW);
    assert_eq!(ended(&call), "NoSecrets");
    assert!(quiet(&h.events));
}

#[test]
fn a_silent_request_leaves_the_card_of_the_same_connection_alone() {
    let Some(h) = Harness::start("nm-silent-beside") else {
        return;
    };
    let shown = h.get_wifi();
    let (id, _) = asked(&h.events);
    let silent = h.get(wifi(), WIFI_PATH, WIFI_SECURITY, 0);
    assert_eq!(ended(&silent), "NoSecrets");
    assert!(quiet(&h.events));
    h.worker.refuse(id);
    assert_eq!(ended(&shown), "NoSecrets");
}

#[test]
fn stored_secrets_are_left_out_of_the_model() {
    for (connection, dropped) in [(wifi(), "psk"), (vpn_connection(), "secrets")] {
        let lent: Connections<'_> = connection
            .iter()
            .map(|(name, keys)| {
                let keys = keys
                    .iter()
                    .map(|(key, value)| (key.as_str(), (**value).clone()));
                (name.as_str(), keys.collect())
            })
            .collect();
        let model = settings(&lent).expect("within bounds");
        assert_eq!(model.len(), connection.len());
        for (key, value) in model.iter().flat_map(|(_, keys)| keys) {
            assert_ne!(key, dropped);
            match value {
                Plain::Str(text) => assert_ne!(text, STORED),
                Plain::StrMap(map) => {
                    assert_eq!(map, &[("username".to_owned(), "tester".to_owned())]);
                }
                _ => {}
            }
        }
    }
}

#[test]
fn an_oversized_connection_is_refused() {
    let Some(h) = Harness::start("nm-oversized") else {
        return;
    };
    let mut many = wifi();
    for n in 0..100 {
        many.insert(format!("setting-{n}"), HashMap::new());
    }
    let mut keys = wifi();
    let wide = keys.entry("vpn".to_owned()).or_default();
    for n in 0..10_000 {
        wide.insert(format!("key-{n}"), owned(Value::from(1u32)));
    }
    let mut long = wifi();
    let ssid = setting(vec![("ssid", Value::from(vec![b'a'; 1 << 20]))]);
    long.insert("802-11-wireless".to_owned(), ssid);
    for connection in [many, keys, long] {
        let call = h.get(connection, WIFI_PATH, WIFI_SECURITY, ALLOW_INTERACTION);
        assert_eq!(ended(&call), "InvalidConnection");
    }
    assert!(quiet(&h.events));
}

#[test]
fn a_second_answer_is_ignored() {
    let Some(h) = Harness::start("nm-second") else {
        return;
    };
    let call = h.get_wifi();
    let (id, _) = asked(&h.events);
    h.worker.answer(id, Err(Ending::Canceled));
    h.worker.answer(id, Ok(typed("psk", "12345678")));
    assert_eq!(ended(&call), "UserCanceled");
    // The worker is still well.
    let call = h.get_wifi();
    let (id, _) = asked(&h.events);
    h.worker.answer(id, Ok(typed("psk", "12345678")));
    assert_eq!(secrets(&call).len(), 1);
}

#[test]
fn an_activation_settles_the_answered_path() {
    let Some(h) = Harness::start("nm-settles") else {
        return;
    };
    h.answered_wifi();
    h.nm.state_changed(1);
    assert!(quiet(&h.events), "still activating");
    h.nm.state_changed(ACTIVATED);
    assert_eq!(
        h.events.recv_timeout(WAIT),
        Ok(NmAgentEvent::Settled {
            path: WIFI_PATH.to_owned()
        })
    );
    h.nm.state_changed(4);
    assert!(quiet(&h.events), "settled once");
}

#[test]
fn a_stranger_state_signal_is_ignored() {
    let Some(h) = Harness::start("nm-false-state") else {
        return;
    };
    h.answered_wifi();
    let stranger = client(&h.bus, WAIT);
    emit_state(&stranger, None, ACTIVATED);
    emit_state(&stranger, Some(&h.agent), ACTIVATED);
    assert!(quiet(&h.events));
    h.nm.state_changed(4);
    assert!(matches!(
        h.events.recv_timeout(WAIT),
        Ok(NmAgentEvent::Settled { .. })
    ));
}

#[test]
fn a_silent_lookup_does_not_hold_the_reply() {
    let Some(h) = Harness::start("nm-slow-lookup") else {
        return;
    };
    let call = h.get_wifi();
    let (id, _) = asked(&h.events);
    // NetworkManager's side stops answering while the state is locked.
    let state = h.nm.state();
    h.worker.answer(id, Ok(typed("psk", "12345678")));
    assert_eq!(secrets(&call).len(), 1);
    drop(state);
}

#[test]
fn retire_unregisters_and_ends_the_held_calls() {
    let Some(h) = Harness::start("nm-retire") else {
        return;
    };
    let call = h.get_wifi();
    let (id, _) = asked(&h.events);
    h.worker.retire().wait();
    assert_eq!(ended(&call), "UserCanceled");
    assert_eq!(h.events.try_recv(), Ok(NmAgentEvent::Canceled { id }));
    assert_eq!(h.nm.state().unregistered, 1);
}

#[test]
fn an_unreachable_bus_is_unavailable() {
    let (sender, events) = mpsc::channel();
    let _worker = NmAgentWorker::spawn(
        NmAgentBus::Address("unix:path=/nonexistent/celestina-bus".to_owned()),
        move |event| sender.send(event).is_ok(),
        &Arc::new(AtomicBool::new(false)),
    )
    .expect("the worker starts");
    assert!(matches!(
        events.recv_timeout(WAIT),
        Ok(NmAgentEvent::Status(Status::Unavailable(_)))
    ));
}

#[test]
fn the_reply_buffer_is_zeroized_type() {
    /// Compiles only while `$ty` implements none of the traits: an
    /// implementation makes the call ambiguous.
    macro_rules! assert_not_impl {
        ($ty:ty: $($absent:path),+) => {$({
            trait Ambiguous<A> {
                fn check() {}
            }
            impl<T: ?Sized> Ambiguous<()> for T {}
            struct Present;
            impl<T: ?Sized + $absent> Ambiguous<Present> for T {}
            <$ty as Ambiguous<_>>::check();
        })+};
    }
    assert_not_impl!(SecretReply: std::fmt::Debug, std::fmt::Display, Clone, PartialEq);
    // `Kept` is what a reply holds: this line fails to compile if its buffers
    // stop wiping themselves.
    let kept: Kept = vec![(String::new(), Zeroizing::<Vec<u8>>::new(Vec::new()))];
    drop(SecretReply::of_kept(kept));
    let source = include_str!("reply.rs");
    assert!(source.contains("pub struct SecretReply {\n    secrets: Kept,\n}"));
}

// ---- the VPN dialog -----------------------------------------------------------------------

#[test]
fn the_fixture_gives_one_password_field() {
    let wanted = parsed(PASSWORD_UI).expect("the fixture reads");
    assert_eq!(
        names(&wanted),
        [("password", FieldLabel::Plugin("Password".to_owned()))]
    );
    assert!(wanted.kept.is_empty(), "empty values are not sent");

    let wanted = parsed(CHALLENGE_UI).expect("the fixture reads");
    assert_eq!(
        names(&wanted),
        [(
            "x-dynamic-challenge:challenge-response",
            FieldLabel::Plugin("Challenge response".to_owned())
        )]
    );

    let wanted = parsed(NOTHING_UI).expect("the fixture reads");
    assert!(wanted.fields.is_empty());
    assert_eq!(kept(&wanted), [("no-secret", b"true".as_slice())]);
}

#[test]
fn a_malformed_dialog_answer_is_refused() {
    let group = |name: &str, value: &str| {
        format!("[{name}]\nValue={value}\nLabel=L\nIsSecret=true\nShouldAsk=false\n")
    };
    let header = "[VPN Plugin UI]\nVersion=2\n";
    let good = parsed(&format!("{header}{}", group("a", r"\sb\\c\t"))).expect("it reads");
    assert_eq!(kept(&good), [("a", b" b\\c\t".as_slice())]);
    let vpnc = parsed(&format!("{header}{}", group("Xauth password", "x"))).expect("it reads");
    assert_eq!(kept(&vpnc), [("Xauth password", b"x".as_slice())]);
    for text in [
        String::new(),
        "stray=1\n".to_owned(),
        group("a", "x"),
        "[VPN Plugin UI]\nVersion=1\n".to_owned(),
        format!("{header}no equals sign\n"),
        format!("{header}[a]\nShouldAsk=maybe\nIsSecret=true\n"),
        format!("{header}[a]\nValue=x\n"),
        format!("{header}{}{}", group("a", "x"), group("a", "y")),
        format!("{header}{}", group("a", r"\q")),
        format!("{header}{}", group("", "x")),
        format!("{header}{}", group("a\tb", "x")),
        format!("{header}{}", group("\u{e9}", "x")),
        format!("{header}{}", group(&"k".repeat(200), "x")),
    ] {
        assert!(parsed(&text).is_none(), "{text}");
    }
    assert!(vpn::parse(b"[VPN Plugin UI]\nVersion=2\n\xff=1\n").is_err());
}

#[test]
fn an_untrusted_auth_dialog_is_never_run() {
    let plugins = Plugins::new("nm-untrusted");
    plugins.install_printing(PASSWORD_UI);
    let trusted = plugins.dialogs(WAIT);
    let run = |dialogs: &Dialogs| {
        let outcome = ask(dialogs);
        let ran = plugins.at("args").exists();
        let _ = fs::remove_file(plugins.at("args"));
        (matches!(outcome, Outcome::Unsupported), ran)
    };
    let refused = (true, false);
    assert_eq!(run(&trusted), (false, true), "the tree itself works");

    // The test's user is not the owner that is trusted.
    let root = Dialogs {
        owner: 0,
        ..trusted.clone()
    };
    assert_eq!(run(&root), refused);
    for (name, open, closed) in [
        ("dialog", 0o775, 0o755),
        ("VPN/openvpn.name", 0o666, 0o644),
        ("VPN", 0o777, 0o755),
        ("", 0o775, 0o755),
    ] {
        chmod(&plugins.at(name), open);
        assert_eq!(run(&trusted), refused, "{name}");
        chmod(&plugins.at(name), closed);
    }
    assert_eq!(run(&trusted), (false, true), "and works again");
}

#[test]
fn a_plugin_without_external_ui_answers_no_secrets() {
    let Some(h) = Harness::start("nm-no-ui") else {
        return;
    };
    h.plugins.install("exit 0", false);
    let call = h.get_vpn(0);
    assert_eq!(ended(&call), "NoSecrets");
    assert_eq!(
        h.events.recv_timeout(WAIT),
        Ok(NmAgentEvent::Unsupported {
            name: Some("Work".to_owned())
        })
    );
    let call = h.get_vpn(NO_ERRORS);
    assert_eq!(ended(&call), "NoSecrets");
    assert!(quiet(&h.events));
}

#[test]
fn a_hanging_dialog_is_killed_after_five_seconds() {
    let plugins = Plugins::new("nm-hangs");
    let deadline = Duration::from_secs(2);
    let dialogs = plugins.dialogs(deadline);
    assert_eq!(Dialogs::system().deadline, Duration::from_secs(5));
    let pid = plugins.at("pid");
    plugins.install(&format!("echo $$ > {}\nexec sleep 60", pid.display()), true);
    let mut large = input();
    large.data = vec![("k".to_owned(), "v".repeat(4000)); 256];
    let started = Instant::now();
    // It does not read its input either, and that is more than a pipe holds.
    let outcome = vpn::ask(&dialogs, &large, &AtomicBool::new(false));
    assert_eq!(failure(&outcome), Some(Failure::TimedOut));
    assert!(started.elapsed() >= deadline);
    let pid = fs::read_to_string(pid).expect("it started");
    // Killed and reaped: a zombie would still have its directory.
    assert!(!Path::new("/proc").join(pid.trim()).exists());

    // A grandchild that keeps the output open does not extend the deadline.
    plugins.install("sleep 5 &\nexit 0", true);
    let started = Instant::now();
    let dialogs = plugins.dialogs(Duration::from_millis(500));
    assert_eq!(failure(&ask(&dialogs)), Some(Failure::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn stdout_over_64k_is_refused() {
    let plugins = Plugins::new("nm-floods");
    plugins.install("exec yes", true);
    let outcome = ask(&plugins.dialogs(WAIT));
    assert_eq!(failure(&outcome), Some(Failure::Oversized));
    // At the limit it is still read.
    let filler = "#".repeat(MAX_OUTPUT - NOTHING_UI.len() - 1);
    plugins.install_printing(&format!("{filler}\n{NOTHING_UI}"));
    assert!(matches!(ask(&plugins.dialogs(WAIT)), Outcome::Wanted(_)));
}

#[test]
fn a_failed_exit_is_refused() {
    let plugins = Plugins::new("nm-exit");
    fs::write(plugins.at("output"), PASSWORD_UI).expect("the output");
    let output = plugins.at("output");
    plugins.install(&format!("cat {}\nexit 3", output.display()), true);
    let outcome = ask(&plugins.dialogs(WAIT));
    assert_eq!(failure(&outcome), Some(Failure::ExitStatus));
}

#[test]
fn the_dialog_gets_the_protocol_arguments_and_a_bare_environment() {
    let plugins = Plugins::new("nm-args");
    plugins.install_printing(PASSWORD_UI);
    assert!(matches!(ask(&plugins.dialogs(WAIT)), Outcome::Wanted(_)));
    let expected = [
        "-u",
        UUID,
        "-n",
        "Work",
        "-s",
        OPENVPN,
        "--external-ui-mode",
        "-i",
        "-r",
        "-t",
        "x-vpn-message:Enter code",
    ];
    assert_eq!(plugins.read("args").lines().collect::<Vec<_>>(), expected);
    assert_eq!(
        plugins.read("stdin"),
        "DATA_KEY=username\nDATA_VAL=tester\n\nDONE\n\n"
    );
    for line in plugins.read("env").lines() {
        let name = line.split('=').next().unwrap_or_default();
        // The last three are the shell's own.
        assert!(
            ["PATH", "LANG", "LC_ALL", "PWD", "SHLVL", "_"].contains(&name),
            "{name}"
        );
    }
}

#[test]
fn no_secret_is_written_to_the_dialog() {
    let Some(h) = Harness::start("nm-vpn") else {
        return;
    };
    // The dialog already has one secret and asks for another.
    h.plugins.install_printing(&PASSWORD_UI.replacen(
        "[cert-pass]\nValue=",
        "[cert-pass]\nValue=from the dialog",
        1,
    ));
    let call = h.get_vpn(0);
    let (id, request) = asked(&h.events);
    assert_eq!(request.fields.len(), 1);
    assert_eq!(request.fields[0].key, "password");
    for note in ["args", "stdin", "env"] {
        assert!(!h.plugins.read(note).contains(STORED), "{note}");
    }
    assert!(h.plugins.read("stdin").contains("DATA_VAL=tester"));
    h.worker.answer(id, Ok(typed("password", "typed")));
    assert_eq!(
        vpn_secrets(&call),
        HashMap::from([
            ("password".to_owned(), "typed".to_owned()),
            ("cert-pass".to_owned(), "from the dialog".to_owned()),
        ])
    );
}

#[test]
fn a_vpn_with_nothing_to_ask_is_answered_without_a_card() {
    let Some(h) = Harness::start("nm-vpn-nothing") else {
        return;
    };
    h.plugins.install_printing(NOTHING_UI);
    assert_eq!(
        vpn_secrets(&h.get_vpn(0)),
        HashMap::from([("no-secret".to_owned(), "true".to_owned())])
    );
    assert!(quiet(&h.events));
}

#[test]
fn a_cancel_kills_the_running_dialog_and_frees_its_place() {
    let Some(h) = Harness::start("nm-vpn-cancel") else {
        return;
    };
    let pid = h.plugins.at("pid");
    let script = format!("echo $$ > {}\nexec sleep 60", pid.display());
    h.plugins.install(&script, true);
    // More times than dialogs may run at once.
    for _ in 0..3 {
        let _ = fs::remove_file(&pid);
        let call = h.get_vpn(0);
        let started = || fs::read_to_string(&pid).is_ok_and(|text| text.ends_with('\n'));
        assert!(eventually(WAIT, started));
        let running = fs::read_to_string(&pid).expect("a pid");
        let cancel = (object(VPN_PATH), "vpn".to_owned());
        assert_eq!(ended(&h.call("CancelGetSecrets", cancel)), "normal");
        assert_eq!(ended(&call), "AgentCanceled");
        let process = Path::new("/proc").join(running.trim());
        assert!(eventually(WAIT, || !process.exists()));
        // The place is freed when the dialog's report is read.
        thread::sleep(Duration::from_millis(50));
    }
    assert!(quiet(&h.events), "the loop was never told of them");
}

#[test]
fn a_third_dialog_at_once_is_refused() {
    let Some(h) = Harness::start("nm-vpn-third") else {
        return;
    };
    h.plugins.install("exec sleep 60", true);
    let get = |path: &str| h.get(vpn_connection(), path, "vpn", ALLOW_INTERACTION);
    let first = get(VPN_PATH);
    // `send` runs each call on its own thread: the first is in before the rest.
    thread::sleep(QUIET);
    let second = get(WIFI_PATH);
    thread::sleep(QUIET);
    assert_eq!(ended(&get(ACTIVE_PATH)), "NoSecrets");
    // A stop ends the dialogs and answers for them, with no card to close.
    h.worker.retire().wait();
    assert_eq!(ended(&first), "NoSecrets");
    assert_eq!(ended(&second), "NoSecrets");
    assert!(h.events.try_recv().is_err());
}
