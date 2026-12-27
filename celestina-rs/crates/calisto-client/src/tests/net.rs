//! Network blocks on the wire: version negotiation, the bounds, the held connection and the
//! `net_rules` detail over a fake socket.

use super::*;
use crate::{classify_destination, NetRequest, NetResult, RuleDest};

const CHANGE: &str = "0123456789abcdef0123456789abcdef";

fn net_result(change: Option<&str>, rule: Option<&str>) -> Message {
    Message::NetResult {
        change: change.map(str::to_owned),
        rule: rule.map(str::to_owned),
    }
}

fn add() -> NetRequest {
    NetRequest::Add {
        app: "desktop:firefox".to_owned(),
        dest: None,
    }
}

fn keep() -> NetRequest {
    NetRequest::Keep {
        change: CHANGE.to_owned(),
    }
}

/// Which connection (by order) carried each request.
type Log = Arc<Mutex<Vec<(usize, Request)>>>;

/// Answers net requests on their connection, one after another, noting which connection carried
/// each; `keep_answers` is consumed one per keep or revert.
fn net_server(dir: &Dir, keep_answers: Vec<Message>) -> (Server, Log) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&log);
    let answers = Mutex::new(std::collections::VecDeque::from(keep_answers));
    let connections = AtomicU32::new(0);
    let server = Server::start(&dir.socket(), move |version, request, stream, stop| {
        let all = [1, 2, 3, 4, 5, 6, 7];
        match request {
            Request::Hello => send(stream, version, &hello(Mode::Manage, &all, &[])),
            Request::Subscribe { .. } => hold(stop),
            first => {
                let connection = connections.fetch_add(1, Ordering::Relaxed) as usize;
                let Ok(clone) = stream.try_clone() else {
                    return;
                };
                let mut reader = BufReader::new(clone);
                let mut request = first.clone();
                loop {
                    seen.lock()
                        .expect("lock")
                        .push((connection, request.clone()));
                    let answer = match request {
                        Request::NetRuleAdd { .. } => net_result(Some(CHANGE), Some("n3")),
                        Request::NetResume => net_result(Some(CHANGE), None),
                        Request::NetKeep { .. } | Request::NetRevert { .. } => answers
                            .lock()
                            .expect("lock")
                            .pop_front()
                            .unwrap_or_else(|| net_result(None, None)),
                        _ => net_result(None, None),
                    };
                    send(stream, version, &answer);
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    match decode_request(line.as_bytes()) {
                        Ok((_, next)) => request = next,
                        Err(_) => return,
                    }
                }
            }
        }
    });
    (server, log)
}

fn ready(dir: &Dir) -> Client {
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    client
}

fn connections_of(log: &Mutex<Vec<(usize, Request)>>) -> Vec<usize> {
    log.lock().expect("lock").iter().map(|(c, _)| *c).collect()
}

#[test]
fn a_keep_goes_on_the_connection_that_got_the_change_and_only_once() {
    let dir = Dir::new("net-keep");
    let (_server, log) = net_server(&dir, Vec::new());
    let client = ready(&dir);
    let made = client.net(&add()).expect("add");
    assert_eq!(
        made,
        NetResult {
            change: Some(CHANGE.to_owned()),
            rule: Some("n3".to_owned()),
        }
    );
    assert_eq!(client.net(&keep()).expect("keep"), NetResult::default());
    assert_eq!(connections_of(&log), [0, 0]);
    assert!(matches!(client.net(&keep()), Err(CallError::ChangeLost)));
    assert_eq!(connections_of(&log), [0, 0], "nothing was sent again");
}

#[test]
fn a_change_without_a_held_connection_is_lost_and_nothing_is_sent() {
    let dir = Dir::new("net-lost");
    let (server, _) = net_server(&dir, Vec::new());
    let client = ready(&dir);
    for request in [
        keep(),
        NetRequest::Revert {
            change: CHANGE.to_owned(),
        },
    ] {
        assert!(matches!(client.net(&request), Err(CallError::ChangeLost)));
    }
    assert_eq!(server.count(|r| matches!(r, Request::NetKeep { .. })), 0);
}

#[test]
fn removing_the_pending_rule_drops_its_connection() {
    let dir = Dir::new("net-remove");
    let (_server, log) = net_server(&dir, Vec::new());
    let client = ready(&dir);
    client.net(&add()).expect("add");
    client
        .net(&NetRequest::Remove {
            id: "n3".to_owned(),
        })
        .expect("remove");
    assert_eq!(connections_of(&log), [0, 1]);
    assert!(matches!(client.net(&keep()), Err(CallError::ChangeLost)));
}

#[test]
fn an_idle_connection_is_dropped_after_its_limit() {
    let dir = Dir::new("net-idle");
    let (_server, log) = net_server(&dir, Vec::new());
    let mut client = ready(&dir);
    client.net_idle = Duration::from_millis(50);
    client.net(&NetRequest::Resume).expect("resume");
    std::thread::sleep(Duration::from_millis(80));
    assert!(matches!(client.net(&keep()), Err(CallError::ChangeLost)));
    assert_eq!(connections_of(&log), [0]);
}

#[test]
fn a_busy_keep_can_be_tried_again_and_an_unauthorized_one_cannot() {
    let error = |code| {
        Message::Error(ProtocolError {
            code,
            message: "no".to_owned(),
            supported_versions: Vec::new(),
            reason: None,
        })
    };
    let dir = Dir::new("net-retry");
    let (_server, log) = net_server(
        &dir,
        vec![error(ErrorCode::Busy), error(ErrorCode::Unauthorized)],
    );
    let client = ready(&dir);
    client.net(&add()).expect("add");
    for code in [ErrorCode::Busy, ErrorCode::Unauthorized] {
        assert!(matches!(
            client.net(&keep()),
            Err(CallError::Service(e)) if e.code == code
        ));
    }
    assert!(matches!(client.net(&keep()), Err(CallError::ChangeLost)));
    assert_eq!(connections_of(&log), [0, 0, 0]);
}

#[test]
fn net_bounds_answer_invalid_before_anything_is_sent() {
    let dir = Dir::new("net-bounds");
    let (server, _) = net_server(&dir, Vec::new());
    let client = ready(&dir);
    let add = |app: &str, dest: Option<RuleDest>| NetRequest::Add {
        app: app.to_owned(),
        dest,
    };
    let name = |name: String| {
        Some(RuleDest::Name {
            name,
            subdomains: false,
        })
    };
    let addr = |addr: String| Some(RuleDest::Addr { addr });
    let change = |change: String| NetRequest::Keep { change };
    let bad = [
        add("", None),
        add(&"a".repeat(513), None),
        add(&"\u{1f600}".repeat(257), None),
        add("desktop:a\nb", None),
        add("desktop:a", name(String::new())),
        add("desktop:a", name("n".repeat(254))),
        add("desktop:a", addr(String::new())),
        add("desktop:a", addr("1".repeat(65))),
        NetRequest::Remove { id: "n".to_owned() },
        NetRequest::Remove { id: "3".to_owned() },
        NetRequest::Remove {
            id: "n3a".to_owned(),
        },
        change("a".repeat(31)),
        change("A".repeat(32)),
        NetRequest::Revert {
            change: "g".repeat(32),
        },
    ];
    for request in bad {
        assert!(
            matches!(client.net(&request), Err(CallError::Invalid(_))),
            "{request:?}"
        );
    }
    assert_eq!(server.count(|r| matches!(r, Request::NetRuleAdd { .. })), 0);
    for request in [
        add(&"a".repeat(512), name("n".repeat(253))),
        add("desktop:a", addr("1".repeat(64))),
    ] {
        assert!(client.net(&request).is_ok(), "{request:?}");
    }
}

#[test]
fn a_typed_destination_is_an_address_or_a_name() {
    let addr = |text: &str| RuleDest::Addr {
        addr: text.to_owned(),
    };
    for text in ["192.0.2.1", "10.0.0.0/8", "2001:db8::1", "2001:db8::/32"] {
        assert_eq!(classify_destination(text, true), addr(text));
    }
    assert_eq!(
        classify_destination(" 192.0.2.1 ", false),
        addr("192.0.2.1")
    );
    for text in ["example.com", "10.0.0.0/33", "192.0.2.1/x", "1.2.3"] {
        assert_eq!(
            classify_destination(text, true),
            RuleDest::Name {
                name: text.to_owned(),
                subdomains: true,
            }
        );
    }
}

/// A service that lists up to `top`, with the versions of every request it got.
fn capped(dir: &Dir, top: u32) -> Server {
    Server::start(&dir.socket(), move |version, request, stream, stop| {
        let supported: Vec<u32> = (1..=top).collect();
        if version > top {
            reject_newer(stream, &supported);
            return;
        }
        match request {
            Request::Hello => send(stream, version, &hello(Mode::Manage, &supported, &[])),
            Request::Subscribe { .. } => hold(stop),
            _ => send(stream, version, &net_result(None, None)),
        }
    })
}

fn hello_versions(server: &Server) -> Vec<u32> {
    let seen = server.requests.lock().expect("lock");
    seen.iter()
        .filter(|(_, r)| matches!(r, Request::Hello))
        .map(|(v, _)| *v)
        .collect()
}

#[test]
fn negotiation_starts_at_12_and_jumps_to_the_services_newest() {
    for (top, expected) in [
        (12, vec![12]),
        (10, vec![12, 10]),
        (7, vec![12, 7]),
        (5, vec![12, 5]),
    ] {
        let dir = Dir::new("net-nego");
        let server = capped(&dir, top);
        let _client = ready(&dir);
        assert_eq!(hello_versions(&server)[..expected.len()], expected[..]);
    }
}

#[test]
fn below_version_6_no_net_request_is_sent_and_net_rules_need_newer() {
    let dir = Dir::new("net-old");
    let server = capped(&dir, 5);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &Area::ALL);
    wait_until("ready", || client.link() == Link::Ready);
    wait_until("needs newer", || {
        client.area(Area::NetRules).reason.as_deref() == Some(NEEDS_NEWER)
    });
    assert!(matches!(client.net(&add()), Err(CallError::Incompatible)));
    assert_eq!(server.count(|r| matches!(r, Request::NetRuleAdd { .. })), 0);
}

#[test]
fn the_detail_of_hello_follows_the_window() {
    let dir = Dir::new("net-detail");
    let paused = Arc::new(AtomicBool::new(true));
    let flag = Arc::clone(&paused);
    let _server = Server::start(&dir.socket(), move |version, request, stream, stop| {
        let paused = flag.load(Ordering::Relaxed);
        match request {
            Request::Hello => {
                let Message::Hello(mut reply) = hello(Mode::Manage, &[1, 2, 3, 4, 5, 6, 7], &[])
                else {
                    return;
                };
                if let Some(status) = reply.areas.get_mut("net_rules") {
                    status.detail = paused.then(|| json!("paused"));
                }
                send(stream, version, &Message::Hello(reply));
            }
            Request::Subscribe { .. } => {
                send(
                    stream,
                    version,
                    &Message::Snapshot {
                        area: Area::NetRules,
                        revision: 1,
                        truncated: false,
                        items: Vec::new(),
                    },
                );
                while flag.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                send(
                    stream,
                    version,
                    &Message::Changes {
                        area: Area::NetRules,
                        revision: 2,
                        changes: vec![Change::Upsert {
                            key: "pending".to_owned(),
                            item: json!({"key": "pending", "change_rule": "resume",
                                "deadline": "2026-12-25T10:16:00Z"}),
                        }],
                    },
                );
                hold(stop);
            }
            _ => {}
        }
    });
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[Area::NetRules]);
    wait_until("paused", || client.net_detail() == Some(NetDetail::Paused));
    paused.store(false, Ordering::Relaxed);
    wait_until("window", || client.area(Area::NetRules).items.len() == 1);
    assert_eq!(client.net_detail(), None);
}
