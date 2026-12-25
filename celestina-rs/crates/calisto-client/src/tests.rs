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
use crate::{backoff, CalistoConfig, CallError, Client, Link};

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
];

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
                serde_json::from_slice::<Value>(&again).ok(),
                Some(original),
                "{name}: {line}"
            );
            if let Message::Snapshot { area, items, .. } = message {
                for item in items {
                    let decoded =
                        Item::decode(area, item.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
                    assert_eq!(decoded.to_value(), item, "{name}: item round trip");
                }
            }
        }
    }
    assert_eq!(lines, 49, "the E1 fixtures hold 49 lines");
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
        server.count(|r| matches!(r, Request::Subscribe { areas } if areas.len() == 2)),
        1
    );
}

#[test]
fn a_service_that_rejects_v2_is_spoken_to_in_v1_and_is_read_only() {
    let dir = Dir::new("v1");
    let server = Server::start(&dir.socket(), |version, request, stream, stop| {
        if version == 2 {
            let error = ProtocolError {
                code: ErrorCode::IncompatibleVersion,
                message: "unsupported".to_owned(),
                supported_versions: vec![1],
            };
            send(stream, 1, &Message::Error(error));
            return;
        }
        match request {
            Request::Hello => send(stream, 1, &hello(Mode::Observe, &[1], &[])),
            Request::Subscribe { areas } => {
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
        1,
        "sent once, at v2"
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
        warnings: vec![Warning::Broad],
        effects: vec![Effect::Drift {
            key: "k".to_owned(),
        }],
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
