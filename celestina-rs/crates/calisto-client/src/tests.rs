//! Protocol and client tests: fixtures, the fake service on a temporary socket, link states.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::proto::*;
use crate::{backoff, CalistoConfig, CallError, Client, Link, NEEDS_NEWER};

mod footprint;
mod handed;
pub(crate) mod isolation;
mod net;
mod x11;

const FIXTURES: &[(&str, &str)] = &[
    ("v1/drift", include_str!("../fixtures/v1/drift.jsonl")),
    ("v1/errors", include_str!("../fixtures/v1/errors.jsonl")),
    ("v1/hello", include_str!("../fixtures/v1/hello.jsonl")),
    (
        "v1/listeners",
        include_str!("../fixtures/v1/listeners.jsonl"),
    ),
    ("v1/overview", include_str!("../fixtures/v1/overview.jsonl")),
    (
        "v1/permissions",
        include_str!("../fixtures/v1/permissions.jsonl"),
    ),
    ("v1/reviews", include_str!("../fixtures/v1/reviews.jsonl")),
    ("v1/sensors", include_str!("../fixtures/v1/sensors.jsonl")),
    ("v1/services", include_str!("../fixtures/v1/services.jsonl")),
    (
        "v1/vulnerabilities",
        include_str!("../fixtures/v1/vulnerabilities.jsonl"),
    ),
    ("v2/act", include_str!("../fixtures/v2/act.jsonl")),
    ("v2/errors", include_str!("../fixtures/v2/errors.jsonl")),
    ("v2/flatpak", include_str!("../fixtures/v2/flatpak.jsonl")),
    ("v2/hello", include_str!("../fixtures/v2/hello.jsonl")),
    ("v2/journal", include_str!("../fixtures/v2/journal.jsonl")),
    ("v2/result", include_str!("../fixtures/v2/result.jsonl")),
    ("v3/act", include_str!("../fixtures/v3/act.jsonl")),
    (
        "v3/connections",
        include_str!("../fixtures/v3/connections.jsonl"),
    ),
    (
        "v3/destinations",
        include_str!("../fixtures/v3/destinations.jsonl"),
    ),
    ("v3/errors", include_str!("../fixtures/v3/errors.jsonl")),
    ("v3/hello", include_str!("../fixtures/v3/hello.jsonl")),
    (
        "v3/listeners",
        include_str!("../fixtures/v3/listeners.jsonl"),
    ),
    ("v3/overview", include_str!("../fixtures/v3/overview.jsonl")),
    ("v4/act", include_str!("../fixtures/v4/act.jsonl")),
    (
        "v4/aur_pending",
        include_str!("../fixtures/v4/aur_pending.jsonl"),
    ),
    ("v4/errors", include_str!("../fixtures/v4/errors.jsonl")),
    ("v4/hello", include_str!("../fixtures/v4/hello.jsonl")),
    ("v4/result", include_str!("../fixtures/v4/result.jsonl")),
    ("v5/act", include_str!("../fixtures/v5/act.jsonl")),
    ("v5/errors", include_str!("../fixtures/v5/errors.jsonl")),
    ("v5/hello", include_str!("../fixtures/v5/hello.jsonl")),
    ("v5/journal", include_str!("../fixtures/v5/journal.jsonl")),
    ("v5/result", include_str!("../fixtures/v5/result.jsonl")),
    ("v5/services", include_str!("../fixtures/v5/services.jsonl")),
    (
        "v6/connections",
        include_str!("../fixtures/v6/connections.jsonl"),
    ),
    (
        "v6/destinations",
        include_str!("../fixtures/v6/destinations.jsonl"),
    ),
    ("v6/errors", include_str!("../fixtures/v6/errors.jsonl")),
    ("v6/hello", include_str!("../fixtures/v6/hello.jsonl")),
    (
        "v6/net_rules",
        include_str!("../fixtures/v6/net_rules.jsonl"),
    ),
    ("v6/requests", include_str!("../fixtures/v6/requests.jsonl")),
    ("v7/act", include_str!("../fixtures/v7/act.jsonl")),
    ("v7/errors", include_str!("../fixtures/v7/errors.jsonl")),
    ("v7/hello", include_str!("../fixtures/v7/hello.jsonl")),
    ("v7/overview", include_str!("../fixtures/v7/overview.jsonl")),
    (
        "v7/quarantine",
        include_str!("../fixtures/v7/quarantine.jsonl"),
    ),
    ("v7/scan", include_str!("../fixtures/v7/scan.jsonl")),
    ("v7/scans", include_str!("../fixtures/v7/scans.jsonl")),
    ("v8/act", include_str!("../fixtures/v8/act.jsonl")),
    ("v8/errors", include_str!("../fixtures/v8/errors.jsonl")),
    ("v8/hello", include_str!("../fixtures/v8/hello.jsonl")),
    ("v8/overview", include_str!("../fixtures/v8/overview.jsonl")),
    (
        "v8/profile_candidates",
        include_str!("../fixtures/v8/profile_candidates.jsonl"),
    ),
    (
        "v8/profile_find",
        include_str!("../fixtures/v8/profile_find.jsonl"),
    ),
    ("v8/profiles", include_str!("../fixtures/v8/profiles.jsonl")),
    ("v8/result", include_str!("../fixtures/v8/result.jsonl")),
    ("v9/act", include_str!("../fixtures/v9/act.jsonl")),
    (
        "v9/appimage_check",
        include_str!("../fixtures/v9/appimage_check.jsonl"),
    ),
    (
        "v9/appimage_inspect",
        include_str!("../fixtures/v9/appimage_inspect.jsonl"),
    ),
    (
        "v9/appimages",
        include_str!("../fixtures/v9/appimages.jsonl"),
    ),
    ("v9/errors", include_str!("../fixtures/v9/errors.jsonl")),
    ("v9/hello", include_str!("../fixtures/v9/hello.jsonl")),
    ("v9/overview", include_str!("../fixtures/v9/overview.jsonl")),
    ("v9/result", include_str!("../fixtures/v9/result.jsonl")),
    ("v10/act", include_str!("../fixtures/v10/act.jsonl")),
    ("v10/errors", include_str!("../fixtures/v10/errors.jsonl")),
    ("v10/handed", include_str!("../fixtures/v10/handed.jsonl")),
    ("v10/hello", include_str!("../fixtures/v10/hello.jsonl")),
    ("v10/journal", include_str!("../fixtures/v10/journal.jsonl")),
    ("v10/result", include_str!("../fixtures/v10/result.jsonl")),
    ("v11/act", include_str!("../fixtures/v11/act.jsonl")),
    ("v11/errors", include_str!("../fixtures/v11/errors.jsonl")),
    ("v11/hello", include_str!("../fixtures/v11/hello.jsonl")),
    (
        "v11/overview",
        include_str!("../fixtures/v11/overview.jsonl"),
    ),
    (
        "v11/profiles",
        include_str!("../fixtures/v11/profiles.jsonl"),
    ),
    ("v11/result", include_str!("../fixtures/v11/result.jsonl")),
];

/// `connections: null` and an absent `connections` mean the same to the client, which writes
/// neither back as null; the same holds for `antivirus`.
fn without_null_connections(mut value: Value) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                for key in ["connections", "antivirus", "profiles", "appimages"] {
                    if map.get(key).is_some_and(Value::is_null) {
                        map.remove(key);
                    }
                }
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut value);
    value
}

const LINES: usize = 49 + 36 + 18 + 14 + 36 + 44 + 107 + 25 + 12;

#[test]
fn every_fixture_line_parses_and_writes_back_to_the_same_json() {
    let mut lines = 0;
    for (name, text) in FIXTURES {
        for line in text.lines() {
            lines += 1;
            let original: Value = serde_json::from_str(line).unwrap_or(Value::Null);
            if let Ok((version, request)) = decode_request(line.as_bytes()) {
                let again = encode_request(version, &request).expect("encode request");
                assert_eq!(
                    serde_json::from_slice::<Value>(&again).ok(),
                    Some(original),
                    "{name}: {line}"
                );
                continue;
            }
            let (version, message) =
                decode_message(line.as_bytes()).unwrap_or_else(|e| panic!("{name}: {e}: {line}"));
            assert_ne!(message, Message::Unknown, "{name}: {line}");
            let again = encode_message(version, &message).expect("encode message");
            assert_eq!(
                serde_json::from_slice::<Value>(&again)
                    .ok()
                    .map(without_null_connections),
                Some(without_null_connections(original)),
                "{name}: {line}"
            );
            if let Message::Snapshot { area, items, .. } = message {
                for item in items {
                    let decoded =
                        Item::decode(area, item.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
                    assert_eq!(
                        without_null_connections(decoded.to_value()),
                        without_null_connections(item),
                        "{name}: item round trip"
                    );
                }
            }
        }
    }
    assert_eq!(lines, LINES, "the v1 to v11 fixtures hold {LINES} lines");
}

#[test]
fn backoff_doubles_from_250_ms_and_stops_at_10_s() {
    let steps: Vec<u64> = (0..8)
        .map(|n| u64::try_from(backoff(n).as_millis()).unwrap_or(0))
        .collect();
    assert_eq!(steps, [250, 500, 1000, 2000, 4000, 8000, 10_000, 10_000]);
    assert_eq!(backoff(u32::MAX), Duration::from_secs(10));
}

#[test]
fn only_a_real_act_or_an_undo_may_wait_for_the_password_prompt() {
    use crate::client::call_timeout;
    let act = |dry_run| Request::Act {
        dry_run,
        actions: Vec::new(),
    };
    assert_eq!(call_timeout(&act(false)), Duration::from_secs(330));
    assert_eq!(
        call_timeout(&Request::Undo { id: "j-1".into() }),
        Duration::from_secs(330)
    );
    assert_eq!(call_timeout(&act(true)), Duration::from_secs(60));
    assert_eq!(call_timeout(&Request::Hello), Duration::from_secs(60));
}

#[test]
fn accepting_a_key_waits_for_the_extraction_and_the_scan() {
    use crate::client::call_timeout;
    let accept = |dry_run| Request::Act {
        dry_run,
        actions: vec![Action::AppimageKeyAccept {
            name: "krita".into(),
            fingerprint: None,
            typed: "krita".into(),
        }],
    };
    assert_eq!(call_timeout(&accept(false)), Duration::from_secs(990));
    assert_eq!(call_timeout(&accept(true)), Duration::from_secs(60));
}

#[test]
fn snapshot_then_changes_give_the_items_of_the_final_snapshot() {
    let item = |key: &str, detail: &str| json!({"key": key, "kind": "unit_added", "subject": key, "detail": detail, "first_seen": "2026-12-24T10:00:00Z"});
    let mut live = crate::client::AreaStore::default();
    live.snapshot(Area::Drift, 1, vec![item("a", "1"), item("b", "1")]);
    live.changes(
        Area::Drift,
        2,
        vec![
            Change::Remove {
                key: "a".to_owned(),
            },
            Change::Upsert {
                key: "c".to_owned(),
                item: item("c", "1"),
            },
            Change::Upsert {
                key: "b".to_owned(),
                item: item("b", "2"),
            },
        ],
    );
    let mut fresh = crate::client::AreaStore::default();
    fresh.snapshot(Area::Drift, 2, vec![item("b", "2"), item("c", "1")]);
    assert_eq!(live.view(), fresh.view());
}

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        static N: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "calisto-client-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temp dir");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).expect("chmod dir");
        Dir(path)
    }

    fn socket(&self) -> PathBuf {
        self.0.join("calisto.sock")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Handler = dyn Fn(u32, &Request, &mut UnixStream, &AtomicBool) + Send + Sync;

/// A fake Calisto: one thread per connection reads one request line and calls the handler,
/// which writes messages and may hold the connection open until the server is dropped.
struct Server {
    requests: Arc<Mutex<Vec<(u32, Request)>>>,
    done: Arc<AtomicBool>,
}

impl Server {
    fn start(
        path: &std::path::Path,
        handler: impl Fn(u32, &Request, &mut UnixStream, &AtomicBool) + Send + Sync + 'static,
    ) -> Server {
        let listener = UnixListener::bind(path).expect("bind");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .expect("chmod socket");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let done = Arc::new(AtomicBool::new(false));
        let handler: Arc<Handler> = Arc::new(handler);
        let (seen, stop) = (Arc::clone(&requests), Arc::clone(&done));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let (handler, seen, stop) =
                    (Arc::clone(&handler), Arc::clone(&seen), Arc::clone(&stop));
                std::thread::spawn(move || {
                    let mut line = String::new();
                    let mut reader = BufReader::new(stream);
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    let Ok((version, request)) = decode_request(line.as_bytes()) else {
                        return;
                    };
                    seen.lock().expect("lock").push((version, request.clone()));
                    let mut stream = reader.into_inner();
                    handler(version, &request, &mut stream, &stop);
                });
            }
        });
        Server { requests, done }
    }

    fn count(&self, wanted: impl Fn(&Request) -> bool) -> usize {
        self.requests
            .lock()
            .expect("lock")
            .iter()
            .filter(|(_, r)| wanted(r))
            .count()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Relaxed);
    }
}

fn send(stream: &mut UnixStream, version: u32, message: &Message) {
    let line = encode_message(version, message).expect("encode");
    let _ = stream.write_all(&line);
}

fn hold(stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What a service that stops at `supported` answers to a newer protocol.
fn reject_newer(stream: &mut UnixStream, supported: &[u32]) {
    let error = ProtocolError {
        code: ErrorCode::IncompatibleVersion,
        message: "unsupported".to_owned(),
        supported_versions: supported.to_vec(),
        reason: None,
    };
    send(
        stream,
        supported.iter().copied().max().unwrap_or(1),
        &Message::Error(error),
    );
}

fn hello(mode: Mode, versions: &[u32], actions: &[ActionKind]) -> Message {
    Message::Hello(Hello {
        service: "calisto-session".to_owned(),
        calisto_version: "0.3.0".to_owned(),
        supported_versions: versions.to_vec(),
        mode,
        areas: Area::ALL
            .iter()
            .filter(|a| a.min_version() <= *versions.iter().max().unwrap_or(&1))
            .map(|a| {
                (
                    a.name().to_owned(),
                    AreaStatus {
                        state: AreaState::Ready,
                        reason: None,
                        detail: None,
                    },
                )
            })
            .collect(),
        actions: actions.to_vec(),
    })
}

fn drift_item(key: &str) -> Value {
    json!({"key": key, "kind": "unit_added", "subject": key, "detail": "d", "first_seen": "2026-12-24T10:00:00Z"})
}

fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn spawn(config: CalistoConfig, areas: &[Area]) -> (Client, Arc<AtomicU32>) {
    let wakes = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&wakes);
    (
        Client::spawn(config, areas, move || {
            counter.fetch_add(1, Ordering::Relaxed);
        }),
        wakes,
    )
}

#[test]
fn a_manage_service_streams_a_snapshot_and_then_changes() {
    let dir = Dir::new("stream");
    let server = Server::start(
        &dir.socket(),
        |version, request, stream, stop| match request {
            Request::Hello => send(
                stream,
                version,
                &hello(Mode::Manage, &[1, 2], &[ActionKind::DriftAck]),
            ),
            Request::Subscribe { .. } => {
                let items = vec![drift_item("a"), drift_item("b")];
                send(
                    stream,
                    version,
                    &Message::Snapshot {
                        area: Area::Drift,
                        revision: 1,
                        truncated: false,
                        items,
                    },
                );
                let changes = vec![
                    Change::Remove {
                        key: "a".to_owned(),
                    },
                    Change::Upsert {
                        key: "c".to_owned(),
                        item: drift_item("c"),
                    },
                ];
                send(
                    stream,
                    version,
                    &Message::Changes {
                        area: Area::Drift,
                        revision: 2,
                        changes,
                    },
                );
                hold(stop);
            }
            _ => {}
        },
    );
    let (client, wakes) = spawn(
        CalistoConfig::at(dir.socket()),
        &[Area::Drift, Area::Flatpak],
    );
    wait_until("revision 2", || client.area(Area::Drift).revision == 2);
    let view = client.area(Area::Drift);
    assert_eq!(view.state, AreaState::Ready);
    let keys: Vec<&str> = view.items.iter().map(Item::key).collect();
    assert_eq!(keys, ["b", "c"]);
    assert_eq!(client.link(), Link::Ready);
    assert_eq!(client.actions(), [ActionKind::DriftAck]);
    assert!(wakes.load(Ordering::Relaxed) > 0);
    assert_eq!(
        server.count(|r| matches!(r, Request::Subscribe { areas, .. } if areas.len() == 2)),
        1
    );
}

#[test]
fn a_service_that_rejects_v2_is_spoken_to_in_v1_and_is_read_only() {
    let dir = Dir::new("v1");
    let server = Server::start(&dir.socket(), |version, request, stream, stop| {
        if version >= 2 {
            let error = ProtocolError {
                code: ErrorCode::IncompatibleVersion,
                message: "unsupported".to_owned(),
                supported_versions: vec![1],
                reason: None,
            };
            send(stream, 1, &Message::Error(error));
            return;
        }
        match request {
            Request::Hello => send(stream, 1, &hello(Mode::Observe, &[1], &[])),
            Request::Subscribe { areas, .. } => {
                assert!(
                    !areas.contains(&Area::Flatpak),
                    "a v1 peer never asks for a v2 area"
                );
                let items = vec![drift_item("a")];
                send(
                    stream,
                    1,
                    &Message::Snapshot {
                        area: Area::Drift,
                        revision: 1,
                        truncated: false,
                        items,
                    },
                );
                hold(stop);
            }
            _ => {}
        }
    });
    let (client, _) = spawn(
        CalistoConfig::at(dir.socket()),
        &[Area::Drift, Area::Flatpak],
    );
    wait_until("v1 data", || client.area(Area::Drift).items.len() == 1);
    assert_eq!(client.link(), Link::ReadOnly);
    assert!(client.actions().is_empty());
    let action = Action::DriftAck {
        key: "a".to_owned(),
    };
    assert!(matches!(
        client.act(&[action], false),
        Err(CallError::ReadOnly)
    ));
    assert_eq!(
        server.count(|r| matches!(r, Request::Act { .. })),
        0,
        "a v1 link is known read-only, so the action is not even sent"
    );
    assert_eq!(
        client.area(Area::Flatpak).reason.as_deref(),
        Some(NEEDS_NEWER)
    );
}

#[test]
fn a_missing_socket_is_absent() {
    let dir = Dir::new("absent");
    let (client, _) = spawn(CalistoConfig::at(dir.0.join("nope.sock")), &[Area::Drift]);
    wait_until("a reason", || client.link_reason().is_some());
    assert_eq!(client.link(), Link::Absent);
    assert!(client
        .link_reason()
        .unwrap_or_default()
        .contains("does not exist"));
    assert!(matches!(
        client.undo("j-000001"),
        Err(CallError::Unreachable(Link::Absent))
    ));
}

#[test]
fn an_unconfigured_client_is_absent() {
    let (client, _) = spawn(CalistoConfig::default(), &[Area::Drift]);
    wait_until("a reason", || client.link_reason().is_some());
    assert_eq!(client.link(), Link::Absent);
}

#[test]
fn a_socket_with_the_wrong_mode_is_absent_with_its_reason() {
    let dir = Dir::new("mode");
    let _listener = UnixListener::bind(dir.socket()).expect("bind");
    std::fs::set_permissions(dir.socket(), std::fs::Permissions::from_mode(0o666)).expect("chmod");
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[Area::Drift]);
    wait_until("a reason", || client.link_reason().is_some());
    assert_eq!(client.link(), Link::Absent);
    assert!(client
        .link_reason()
        .unwrap_or_default()
        .contains("open to group or others"));
}

#[test]
fn a_socket_with_the_wrong_owner_is_absent_with_its_reason() {
    let dir = Dir::new("owner");
    let _listener = UnixListener::bind(dir.socket()).expect("bind");
    std::fs::set_permissions(dir.socket(), std::fs::Permissions::from_mode(0o600)).expect("chmod");
    let mut config = CalistoConfig::at(dir.socket());
    config.expect_uid = Some(celestina_core::xdg::effective_uid().expect("uid") + 1);
    let (client, _) = spawn(config, &[Area::Drift]);
    wait_until("a reason", || client.link_reason().is_some());
    assert_eq!(client.link(), Link::Absent);
    assert!(client
        .link_reason()
        .unwrap_or_default()
        .contains("belongs to uid"));
}

#[test]
fn a_trusted_socket_nobody_answers_is_stopped() {
    let dir = Dir::new("stopped");
    drop(UnixListener::bind(dir.socket()).expect("bind"));
    std::fs::set_permissions(dir.socket(), std::fs::Permissions::from_mode(0o600)).expect("chmod");
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[Area::Drift]);
    wait_until("a reason", || client.link_reason().is_some());
    assert_eq!(client.link(), Link::Stopped);
}

#[test]
fn a_kill_switch_hello_is_disabled() {
    let dir = Dir::new("disabled");
    let _server = Server::start(&dir.socket(), |version, request, stream, _| {
        if matches!(request, Request::Hello) {
            send(stream, version, &hello(Mode::Disabled, &[1, 2], &[]));
        }
    });
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[Area::Drift]);
    wait_until("disabled", || client.link() == Link::Disabled);
}

#[test]
fn act_returns_the_services_result() {
    let dir = Dir::new("act");
    let expected = ActionResult {
        status: ResultStatus::Applied,
        dry_run: true,
        undo_id: None,
        reason: None,
        protected_by: Vec::new(),
        warnings: vec![Warning::Broad],
        effects: vec![Effect::Drift {
            key: "k".to_owned(),
        }],
        job: None,
    };
    let answer = expected.clone();
    let server = Server::start(
        &dir.socket(),
        move |version, request, stream, _| match request {
            Request::Hello => send(
                stream,
                version,
                &hello(Mode::Manage, &[1, 2], &[ActionKind::DriftAck]),
            ),
            Request::Act { .. } => send(stream, version, &Message::Result(answer.clone())),
            _ => {}
        },
    );
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    let result = client
        .act(
            &[Action::DriftAck {
                key: "k".to_owned(),
            }],
            true,
        )
        .expect("result");
    assert_eq!(result, expected);
    assert!(matches!(client.act(&[], false), Err(CallError::Invalid(_))));
    assert_eq!(server.count(|r| matches!(r, Request::Act { .. })), 1);
}

#[test]
fn a_dropped_connection_fails_the_pending_call_once() {
    let dir = Dir::new("dropped");
    // Every request but hello closes with no answer: the act may or may not have happened.
    let server = Server::start(&dir.socket(), |version, request, stream, _| {
        if matches!(request, Request::Hello) {
            send(
                stream,
                version,
                &hello(Mode::Manage, &[1, 2], &[ActionKind::DriftAck]),
            );
        }
    });
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    let action = Action::DriftAck {
        key: "k".to_owned(),
    };
    assert!(matches!(
        client.act(&[action], false),
        Err(CallError::Dropped)
    ));
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(
        server.count(|r| matches!(r, Request::Act { .. })),
        1,
        "the action is never sent again"
    );
}

fn destination_item(app: &str, name: &str) -> Value {
    json!({"key": format!("{app}|{name}:443/tcp"), "app": app, "name": name, "addresses": ["192.0.2.1"],
        "port": 443, "proto": "tcp", "reach": "internet", "count": 1,
        "first_seen": "2026-12-24T10:00:00Z", "last_seen": "2026-12-24T10:00:00Z", "new": false})
}

#[test]
fn a_v2_only_service_keeps_its_link_and_connections_need_a_newer_calisto() {
    let dir = Dir::new("v2only");
    let server = Server::start(&dir.socket(), |version, request, stream, stop| {
        if version >= 3 {
            let error = ProtocolError {
                code: ErrorCode::IncompatibleVersion,
                message: "unsupported".to_owned(),
                supported_versions: vec![1, 2],
                reason: None,
            };
            send(stream, 2, &Message::Error(error));
            return;
        }
        match request {
            Request::Hello => send(
                stream,
                version,
                &hello(Mode::Manage, &[1, 2], &[ActionKind::DriftAck]),
            ),
            Request::Subscribe { areas, .. } => {
                assert!(
                    !areas.contains(&Area::Connections),
                    "a v2 peer never asks for a v3 area"
                );
                send(
                    stream,
                    version,
                    &Message::Snapshot {
                        area: Area::Drift,
                        revision: 1,
                        truncated: false,
                        items: vec![drift_item("a")],
                    },
                );
                hold(stop);
            }
            _ => {}
        }
    });
    let (client, _) = spawn(
        CalistoConfig::at(dir.socket()),
        &[Area::Drift, Area::Connections],
    );
    wait_until("data and the reason", || {
        client.area(Area::Drift).items.len() == 1 && client.area(Area::Connections).reason.is_some()
    });
    assert_eq!(client.link(), Link::Ready);
    assert_eq!(client.actions(), [ActionKind::DriftAck]);
    let view = client.area(Area::Connections);
    assert_eq!(view.state, AreaState::Unavailable);
    assert_eq!(view.reason.as_deref(), Some(NEEDS_NEWER));
    let notify = Action::ConnectionNotify {
        app: "flatpak:a".to_owned(),
        on: Some(true),
    };
    assert!(matches!(
        client.act(&[notify], false),
        Err(CallError::Incompatible)
    ));
    assert_eq!(
        server.count(|r| matches!(r, Request::Act { .. })),
        0,
        "a v3 action is never sent to a v2 service"
    );
}

fn unit_stop(unit: &str) -> Action {
    Action::UnitStop {
        scope: Scope::System,
        unit: unit.to_owned(),
    }
}

#[test]
fn a_v3_only_service_lists_no_unit_kind_and_never_gets_one() {
    let dir = Dir::new("v3units");
    let server = Server::start(&dir.socket(), |version, request, stream, _| {
        if version > 3 {
            reject_newer(stream, &[1, 2, 3]);
        } else if matches!(request, Request::Hello) {
            send(
                stream,
                version,
                &hello(Mode::Manage, &[1, 2, 3], &[ActionKind::DriftAck]),
            );
        }
    });
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    assert_eq!(client.actions(), [ActionKind::DriftAck]);
    assert!(matches!(
        client.act(&[unit_stop("avahi-daemon.service")], false),
        Err(CallError::Incompatible)
    ));
    assert_eq!(server.count(|r| matches!(r, Request::Act { .. })), 0);
}

#[test]
fn a_bad_unit_name_is_invalid_before_anything_is_sent() {
    let (client, _) = spawn(CalistoConfig::default(), &[]);
    for name in ["", ".service", "a/b.service", "x.mount", "foo@.service"] {
        assert!(
            matches!(
                client.act(&[unit_stop(name)], false),
                Err(CallError::Invalid(_))
            ),
            "{name:?}"
        );
    }
    // A good name passes the check and only then finds no socket.
    assert!(matches!(
        client.act(&[unit_stop("avahi-daemon.service")], false),
        Err(CallError::Unreachable(_))
    ));
}

#[test]
fn valid_unit_name_follows_protocol_4() {
    for good in [
        "avahi-daemon.service",
        "getty@tty1.service",
        "dbus-org.freedesktop.login1.service",
        "systemd-fsck@dev-disk-by\\x2duuid.service",
        "a.timer",
        "x.socket",
    ] {
        assert!(valid_unit_name(good), "{good}");
    }
    let long = format!("{}.service", "a".repeat(250));
    for bad in [
        "",
        ".service",
        "a/b.service",
        "../x.service",
        "x.mount",
        "foo@.service",
        "nul\0.service",
        "sp ace.service",
        long.as_str(),
    ] {
        assert!(!valid_unit_name(bad), "{bad:?}");
    }
}

#[test]
fn a_v3_service_is_spoken_to_in_v3_and_reasons_come_from_hello_and_clear_on_a_snapshot() {
    let dir = Dir::new("v3");
    let server = Server::start(&dir.socket(), |version, request, stream, stop| {
        if version > 3 {
            reject_newer(stream, &[1, 2, 3]);
            return;
        }
        assert_eq!(version, 3);
        match request {
            Request::Hello => {
                let mut message = hello(Mode::Manage, &[1, 2, 3], &[ActionKind::ConnectionNotify]);
                if let Message::Hello(hello) = &mut message {
                    hello.areas.insert(
                        "connections".to_owned(),
                        AreaStatus {
                            state: AreaState::Unavailable,
                            reason: Some("calistod is not running".to_owned()),
                            detail: None,
                        },
                    );
                }
                send(stream, version, &message);
            }
            Request::Subscribe { .. } => hold(stop),
            Request::Act { actions, .. } => {
                assert!(matches!(
                    actions.as_slice(),
                    [Action::ConnectionNotify { on: None, .. }]
                ));
                let result = ActionResult {
                    status: ResultStatus::Applied,
                    dry_run: false,
                    undo_id: Some("j-000050".to_owned()),
                    reason: None,
                    protected_by: Vec::new(),
                    warnings: Vec::new(),
                    effects: Vec::new(),
                    job: None,
                };
                send(stream, version, &Message::Result(result));
            }
            _ => {}
        }
    });
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[Area::Connections]);
    wait_until("the hello reason", || {
        client.area(Area::Connections).reason.is_some()
    });
    let view = client.area(Area::Connections);
    assert_eq!(view.state, AreaState::Unavailable);
    assert_eq!(view.reason.as_deref(), Some("calistod is not running"));
    let notify = Action::ConnectionNotify {
        app: "flatpak:a".to_owned(),
        on: None,
    };
    let result = client.act(&[notify], false).expect("result");
    assert_eq!(result.undo_id.as_deref(), Some("j-000050"));
    assert_eq!(server.count(|r| matches!(r, Request::Act { .. })), 1);
}

#[test]
fn an_unavailable_message_keeps_its_reason_and_a_snapshot_clears_it() {
    let mut store = crate::client::AreaStore::default();
    store.lose(
        AreaState::Unavailable,
        Some(3),
        Some("calistod refused this session".to_owned()),
    );
    assert_eq!(
        store.view().reason.as_deref(),
        Some("calistod refused this session")
    );
    store.snapshot(Area::Connections, 4, Vec::new());
    let view = store.view();
    assert_eq!((view.state, view.reason), (AreaState::Ready, None));
}

#[test]
fn notify_and_ack_write_null_where_the_protocol_wants_it() {
    let notify = Request::Act {
        dry_run: false,
        actions: vec![
            Action::ConnectionNotify {
                app: "a".to_owned(),
                on: None,
            },
            Action::DestinationAck {
                app: "a".to_owned(),
                keys: None,
            },
        ],
    };
    let line = String::from_utf8(encode_request(3, &notify).expect("encode")).expect("utf8");
    assert!(
        line.contains(r#""kind":"connection_notify","app":"a","on":null"#),
        "{line}"
    );
    assert!(
        line.contains(r#""kind":"destination_ack","app":"a","keys":null"#),
        "{line}"
    );
    let get = Request::Get {
        area: Area::Overview,
        app: None,
    };
    let line = String::from_utf8(encode_request(3, &get).expect("encode")).expect("utf8");
    assert!(!line.contains("app"), "{line}");
}

#[test]
fn an_ack_of_none_or_too_many_keys_is_invalid_before_anything_is_sent() {
    let (client, _) = spawn(CalistoConfig::default(), &[]);
    let ack = |keys: Vec<String>| Action::DestinationAck {
        app: "a".to_owned(),
        keys: Some(keys),
    };
    let keys = |n: usize| (0..n).map(|i| format!("a|h{i}:443/tcp")).collect();
    assert!(matches!(
        client.act(&[ack(Vec::new())], false),
        Err(CallError::Invalid(_))
    ));
    assert!(matches!(
        client.act(&[ack(keys(65))], false),
        Err(CallError::Invalid(_))
    ));
    // 64 passes the bound and only then finds no socket.
    assert!(matches!(
        client.act(&[ack(keys(64))], false),
        Err(CallError::Unreachable(_))
    ));
}

#[test]
fn a_new_focus_replaces_the_old_one_and_drops_its_late_messages() {
    let dir = Dir::new("focus");
    let switched = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&switched);
    let server = Server::start(
        &dir.socket(),
        move |version, request, stream, stop| match request {
            Request::Hello => send(stream, version, &hello(Mode::Manage, &[1, 2, 3], &[])),
            Request::Subscribe { areas, app } => {
                assert_eq!(areas.as_slice(), [Area::Destinations]);
                let app = app.clone().expect("a focus subscription names its app");
                send(
                    stream,
                    version,
                    &Message::Snapshot {
                        area: Area::Destinations,
                        revision: 1,
                        truncated: false,
                        items: vec![destination_item(&app, "first.example.com")],
                    },
                );
                if app == "a" {
                    // Sent after the switch: a message of the replaced subscription.
                    while !flag.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    send(
                        stream,
                        version,
                        &Message::Changes {
                            area: Area::Destinations,
                            revision: 2,
                            changes: vec![Change::Upsert {
                                key: "b|late.example.com:443/tcp".to_owned(),
                                item: destination_item("b", "late.example.com"),
                            }],
                        },
                    );
                }
                hold(stop);
            }
            _ => {}
        },
    );
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    assert_eq!(client.area(Area::Destinations).items.len(), 0);
    client.focus_destinations(Some("a"));
    wait_until("a's items", || {
        client.area(Area::Destinations).items.len() == 1
    });
    client.focus_destinations(Some("b"));
    assert!(
        client.area(Area::Destinations).items.is_empty(),
        "the old app's items go at once"
    );
    switched.store(true, Ordering::Relaxed);
    wait_until("b's items", || {
        client.area(Area::Destinations).items.len() == 1
    });
    std::thread::sleep(Duration::from_millis(700));
    let keys: Vec<String> = client
        .area(Area::Destinations)
        .items
        .iter()
        .map(|i| i.key().to_owned())
        .collect();
    assert_eq!(
        keys,
        ["b|first.example.com:443/tcp"],
        "the late item never lands"
    );
    assert_eq!(
        server.count(|r| matches!(r, Request::Subscribe { app: Some(a), .. } if a == "a")),
        1
    );
    client.focus_destinations(None);
    assert_eq!(client.area(Area::Destinations), crate::AreaView::default());
}

/// A service that lists 1 to 5 and 7.
fn v7_service(stream: &mut UnixStream, version: u32, request: &Request, stop: &AtomicBool) {
    let all = [1, 2, 3, 4, 5, 7];
    match request {
        Request::Hello => send(
            stream,
            version,
            &hello(Mode::Manage, &all, &[ActionKind::DriftAck]),
        ),
        Request::Subscribe { .. } => hold(stop),
        Request::Scan { .. } | Request::ScanStop => send(stream, version, &applied()),
        Request::Act { .. } => send(stream, version, &applied()),
        _ => {}
    }
}

fn applied() -> Message {
    Message::Result(ActionResult {
        status: ResultStatus::Applied,
        dry_run: false,
        undo_id: None,
        reason: None,
        protected_by: Vec::new(),
        warnings: Vec::new(),
        effects: Vec::new(),
        job: None,
    })
}

fn sha(c: char, len: usize) -> String {
    std::iter::repeat_n(c, len).collect()
}

#[test]
fn the_antivirus_bounds_answer_invalid_before_anything_is_sent() {
    let dir = Dir::new("v7bounds");
    let server = Server::start(&dir.socket(), |version, request, stream, stop| {
        v7_service(stream, version, request, stop);
    });
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    let act = |action: Action| client.act(&[action], false);
    let restore = |id: &str| Action::QuarantineRestore {
        id: id.to_owned(),
        allow: false,
    };
    let revoke = |sha256: String, signature: String| Action::ScanAllowRevoke { sha256, signature };
    let nul = "a\0b".to_owned();
    let long_path = "p".repeat(4097);
    let long_sig = "s".repeat(513);

    let bad: Vec<(&str, Action)> = vec![
        ("id empty", restore("")),
        ("id five digits", restore("q-00001")),
        ("id seven digits", restore("q-0000001")),
        ("id uppercase q", restore("Q-000001")),
        ("id letter", restore("q-00000a")),
        ("id wrong prefix", restore("x-000001")),
        (
            "move bad id",
            Action::QuarantineMove {
                id: "q-1".to_owned(),
            },
        ),
        ("hash uppercase", revoke(sha('A', 64), "S".to_owned())),
        ("hash 63", revoke(sha('a', 63), "S".to_owned())),
        ("hash 65", revoke(sha('a', 65), "S".to_owned())),
        ("hash not hex", revoke(sha('g', 64), "S".to_owned())),
        ("signature empty", revoke(sha('a', 64), String::new())),
        ("signature 513", revoke(sha('a', 64), long_sig)),
        (
            "add empty",
            Action::ScanPathAdd {
                path: String::new(),
            },
        ),
        (
            "add 4097",
            Action::ScanPathAdd {
                path: long_path.clone(),
            },
        ),
        ("add NUL", Action::ScanPathAdd { path: nul.clone() }),
        (
            "remove empty",
            Action::ScanPathRemove {
                path: String::new(),
            },
        ),
        (
            "remove 4097",
            Action::ScanPathRemove {
                path: long_path.clone(),
            },
        ),
        ("remove NUL", Action::ScanPathRemove { path: nul.clone() }),
    ];
    for (name, action) in bad {
        assert!(matches!(act(action), Err(CallError::Invalid(_))), "{name}");
    }
    for path in [String::new(), long_path, nul] {
        assert!(matches!(
            client.scan(&ScanWhat::Path(path)),
            Err(CallError::Invalid(_))
        ));
    }
    assert_eq!(server.count(|r| matches!(r, Request::Act { .. })), 0);
    assert_eq!(server.count(|r| matches!(r, Request::Scan { .. })), 0);

    let good = [
        restore("q-000007"),
        Action::QuarantineMove {
            id: "q-999999".to_owned(),
        },
        revoke(sha('a', 64), "s".repeat(512)),
        revoke(sha('0', 64), "S".to_owned()),
        Action::ScanPathAdd {
            path: "p".repeat(4096),
        },
        Action::ScanPathRemove {
            path: "/home/u/x".to_owned(),
        },
    ];
    for action in good {
        assert!(act(action).is_ok());
    }
    assert!(client.scan(&ScanWhat::Path("p".repeat(4096))).is_ok());
    assert_eq!(server.count(|r| matches!(r, Request::Act { .. })), 6);
    assert_eq!(server.count(|r| matches!(r, Request::Scan { .. })), 1);
}

#[test]
fn scan_requests_go_out_as_protocol_7_and_skip_6() {
    let dir = Dir::new("v7scan");
    let server = Server::start(&dir.socket(), |version, request, stream, stop| {
        if version == 6 || version > 7 {
            let error = ProtocolError {
                code: ErrorCode::IncompatibleVersion,
                message: "unsupported".to_owned(),
                supported_versions: vec![1, 2, 3, 4, 5, 7],
                reason: None,
            };
            send(stream, version, &Message::Error(error));
        } else {
            v7_service(stream, version, request, stop);
        }
    });
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    assert!(client.scan(&ScanWhat::Quick).is_ok());
    assert!(client
        .scan(&ScanWhat::Path("/home/u/a.zip".to_owned()))
        .is_ok());
    assert!(client.scan_stop().is_ok());
    let seen = server.requests.lock().expect("lock").clone();
    let versions: Vec<u32> = seen
        .iter()
        .filter(|(_, r)| matches!(r, Request::Scan { .. } | Request::ScanStop))
        .map(|(v, _)| *v)
        .collect();
    assert_eq!(versions, [7, 7, 7]);
    assert!(
        seen.iter().all(|(v, _)| *v != 6),
        "version 6 is never spoken"
    );
    let path = seen.iter().find_map(|(_, r)| match r {
        Request::Scan {
            what: ScanWord::Path,
            path,
        } => path.clone(),
        _ => None,
    });
    assert_eq!(path.as_deref(), Some("/home/u/a.zip"));
}

#[test]
fn a_v5_only_service_never_gets_a_v7_kind_and_antivirus_areas_need_newer() {
    let dir = Dir::new("v5av");
    let server = Server::start(&dir.socket(), |version, request, stream, stop| {
        if version > 5 {
            let error = ProtocolError {
                code: ErrorCode::IncompatibleVersion,
                message: "unsupported".to_owned(),
                supported_versions: vec![1, 2, 3, 4, 5],
                reason: None,
            };
            send(stream, version, &Message::Error(error));
        } else {
            match request {
                Request::Hello => send(
                    stream,
                    version,
                    &hello(Mode::Manage, &[1, 2, 3, 4, 5], &[ActionKind::DriftAck]),
                ),
                Request::Subscribe { .. } => hold(stop),
                _ => {}
            }
        }
    });
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &Area::ALL);
    wait_until("ready", || client.link() == Link::Ready);
    wait_until("needs newer", || {
        client.area(Area::Scans).reason.as_deref() == Some(NEEDS_NEWER)
    });
    for area in [Area::Scans, Area::Quarantine] {
        let view = client.area(area);
        assert_eq!(view.state, AreaState::Unavailable, "{area:?}");
        assert_eq!(view.reason.as_deref(), Some(NEEDS_NEWER), "{area:?}");
    }
    assert!(matches!(
        client.scan(&ScanWhat::Quick),
        Err(CallError::Incompatible)
    ));
    assert!(matches!(client.scan_stop(), Err(CallError::Incompatible)));
    let revoke = Action::QuarantineMove {
        id: "q-000001".to_owned(),
    };
    assert!(matches!(
        client.act(&[revoke], false),
        Err(CallError::Incompatible)
    ));
    assert_eq!(
        server.count(|r| matches!(
            r,
            Request::Scan { .. } | Request::ScanStop | Request::Act { .. }
        )),
        0
    );
    assert_eq!(
        server.count(|r| matches!(r, Request::Subscribe { areas, .. }
            if areas.contains(&Area::Scans) || areas.contains(&Area::Quarantine))),
        0
    );
}

fn pending_item(pkgbase: &str) -> Value {
    json!({"key": pkgbase, "pkgbase": pkgbase, "version": "1.0-1", "kind": "gate", "dir": "/home/u/.cache/paru/clone/x",
        "content_hash": "ab12", "warnings": [], "hosts": [], "payload_kinds": [], "maintainer": null,
        "created": "2026-12-25T10:00:00Z"})
}

fn approve(pkgbase: &str) -> Action {
    Action::AurApprove {
        pkgbase: pkgbase.to_owned(),
        content_hash: "ab12".to_owned(),
        typed: None,
    }
}

#[test]
fn a_v4_service_is_spoken_to_in_v4_and_serves_pending_reviews_and_the_aur_actions() {
    let dir = Dir::new("v4");
    let server = Server::start(&dir.socket(), |version, request, stream, stop| {
        if version > 4 {
            reject_newer(stream, &[1, 2, 3, 4]);
            return;
        }
        assert_eq!(version, 4);
        match request {
            Request::Hello => send(
                stream,
                version,
                &hello(
                    Mode::Manage,
                    &[1, 2, 3, 4],
                    &[ActionKind::AurApprove, ActionKind::AurReject],
                ),
            ),
            Request::Subscribe { areas, .. } => {
                assert!(areas.contains(&Area::AurPending));
                send(
                    stream,
                    version,
                    &Message::Snapshot {
                        area: Area::AurPending,
                        revision: 1,
                        truncated: false,
                        items: vec![pending_item("example-bin")],
                    },
                );
                hold(stop);
            }
            Request::Act { actions, .. } => {
                assert!(matches!(
                    actions.as_slice(),
                    [Action::AurApprove { typed: None, .. }]
                ));
                let result = ActionResult {
                    status: ResultStatus::Refused,
                    dry_run: false,
                    undo_id: None,
                    reason: Some(Reason::Changed),
                    protected_by: Vec::new(),
                    warnings: Vec::new(),
                    effects: Vec::new(),
                    job: None,
                };
                send(stream, version, &Message::Result(result));
            }
            _ => {}
        }
    });
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[Area::AurPending]);
    wait_until("the pending review", || {
        client.area(Area::AurPending).items.len() == 1
    });
    assert_eq!(client.link(), Link::Ready);
    let reviews = crate::Source::pending_reviews(&client);
    assert_eq!(reviews.len(), 1);
    assert_eq!(reviews[0].pkgbase, "example-bin");
    let result = client
        .act(&[approve("example-bin")], false)
        .expect("result");
    assert_eq!(result.reason, Some(Reason::Changed));
    assert!(matches!(
        client.act(&[unit_stop("avahi-daemon.service")], false),
        Err(CallError::Incompatible)
    ));
    assert_eq!(
        server.count(|r| matches!(r, Request::Act { .. })),
        1,
        "a v5 action is never sent to a v4 service"
    );
}

#[test]
fn a_v3_service_never_gets_a_v4_action_and_the_pending_area_needs_a_newer_calisto() {
    let dir = Dir::new("v3-aur");
    let server = Server::start(&dir.socket(), |version, request, stream, stop| {
        if version > 3 {
            reject_newer(stream, &[1, 2, 3]);
            return;
        }
        match request {
            Request::Hello => send(
                stream,
                version,
                &hello(Mode::Manage, &[1, 2, 3], &[ActionKind::DriftAck]),
            ),
            Request::Subscribe { areas, .. } => {
                assert!(
                    !areas.contains(&Area::AurPending),
                    "a v3 peer never asks for a v4 area"
                );
                send(
                    stream,
                    version,
                    &Message::Snapshot {
                        area: Area::Drift,
                        revision: 1,
                        truncated: false,
                        items: vec![drift_item("a")],
                    },
                );
                hold(stop);
            }
            _ => {}
        }
    });
    let (client, _) = spawn(
        CalistoConfig::at(dir.socket()),
        &[Area::Drift, Area::AurPending],
    );
    wait_until("data and the reason", || {
        client.area(Area::Drift).items.len() == 1 && client.area(Area::AurPending).reason.is_some()
    });
    assert_eq!(client.link(), Link::Ready);
    let view = client.area(Area::AurPending);
    assert_eq!(view.state, AreaState::Unavailable);
    assert_eq!(view.reason.as_deref(), Some(NEEDS_NEWER));
    assert!(crate::Source::pending_reviews(&client).is_empty());
    for action in [
        approve("example-bin"),
        Action::AurReject {
            pkgbase: "example-bin".to_owned(),
            content_hash: "ab12".to_owned(),
        },
    ] {
        assert!(matches!(
            client.act(&[action], false),
            Err(CallError::Incompatible)
        ));
    }
    assert_eq!(
        server.count(|r| matches!(r, Request::Act { .. })),
        0,
        "a v4 action is never sent to a v3 service"
    );
}

#[test]
fn an_aur_action_without_a_package_base_or_a_hash_is_invalid_before_anything_is_sent() {
    let client = Client::spawn(CalistoConfig::default(), &[], || {});
    for action in [
        Action::AurApprove {
            pkgbase: String::new(),
            content_hash: "ab12".to_owned(),
            typed: None,
        },
        Action::AurReject {
            pkgbase: "x".to_owned(),
            content_hash: String::new(),
        },
    ] {
        assert!(matches!(
            client.act(&[action], false),
            Err(CallError::Invalid(_))
        ));
    }
}
