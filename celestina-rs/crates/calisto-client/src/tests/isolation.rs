//! Protocols 8 and 9 on the wire: negotiation down to 7 and 8, the bounds, `profile_find`.

use super::*;

/// A service whose newest version is `newest`, over a fake socket.
fn service(dir: &Dir, newest: u32) -> Server {
    Server::start(&dir.socket(), move |version, request, stream, stop| {
        let all: Vec<u32> = (1..=newest).collect();
        if version > newest {
            reject_newer(stream, &all);
            return;
        }
        match request {
            Request::Hello => send(
                stream,
                version,
                &hello(Mode::Manage, &all, &[ActionKind::DriftAck]),
            ),
            Request::Subscribe { .. } => hold(stop),
            Request::Act { .. } => send(stream, version, &applied()),
            Request::ProfileFind { .. } => send(
                stream,
                version,
                &Message::FoundFolders {
                    folders: vec![FoundFolder {
                        path: "/home/u/.config/mpv".to_owned(),
                        why: "w".to_owned(),
                    }],
                },
            ),
            Request::AppimageInspect { path } => send(
                stream,
                version,
                &if path.ends_with("good.AppImage") {
                    Message::Inspected(Box::new(sample_inspected()))
                } else {
                    refused(Reason::NotAppimage)
                },
            ),
            Request::AppimageCheck { .. } => send(
                stream,
                version,
                &Message::Checked {
                    results: vec![CheckResult {
                        name: "krita".to_owned(),
                        available: Some("5.2.10".to_owned()),
                        error: None,
                    }],
                },
            ),
            _ => {}
        }
    })
}

fn refused(reason: Reason) -> Message {
    Message::Result(ActionResult {
        status: ResultStatus::Refused,
        dry_run: false,
        undo_id: None,
        reason: Some(reason),
        protected_by: Vec::new(),
        warnings: Vec::new(),
        effects: Vec::new(),
        job: None,
    })
}

fn remove(name: &str) -> Action {
    Action::ProfileRemove {
        name: name.to_owned(),
    }
}

fn update(name: &str) -> Action {
    Action::AppimageUpdate {
        name: name.to_owned(),
    }
}

#[test]
fn a_v7_only_service_never_gets_v8_or_v9_and_their_areas_need_newer() {
    let dir = Dir::new("v7iso");
    let server = service(&dir, 7);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &Area::ALL);
    wait_until("ready", || client.link() == Link::Ready);
    for area in [Area::Profiles, Area::ProfileCandidates, Area::Appimages] {
        wait_until("needs newer", || {
            client.area(area).reason.as_deref() == Some(NEEDS_NEWER)
        });
        assert_eq!(client.area(area).state, AreaState::Unavailable);
    }
    for action in [remove("mpv"), Action::Panic { on: true }, update("krita")] {
        assert!(matches!(
            client.act(&[action], false),
            Err(CallError::Incompatible)
        ));
    }
    assert!(matches!(
        client.profile_find("mpv"),
        Err(CallError::Incompatible)
    ));
    assert_eq!(
        server.count(|r| matches!(r, Request::Act { .. } | Request::ProfileFind { .. })),
        0
    );
    assert_eq!(
        server.count(|r| matches!(r, Request::Subscribe { areas, .. }
            if areas.iter().any(|a| a.min_version() > 7))),
        0
    );
}

#[test]
fn a_v8_service_takes_profile_calls_and_no_appimage_ones() {
    let dir = Dir::new("v8iso");
    let server = service(&dir, 8);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &Area::ALL);
    wait_until("ready", || client.link() == Link::Ready);
    wait_until("appimages need newer", || {
        client.area(Area::Appimages).reason.as_deref() == Some(NEEDS_NEWER)
    });
    assert_ne!(
        client.area(Area::Profiles).reason.as_deref(),
        Some(NEEDS_NEWER)
    );
    assert!(client.act(&[remove("mpv")], false).is_ok());
    assert_eq!(client.profile_find("mpv").map(|f| f.len()).ok(), Some(1));
    assert!(matches!(
        client.act(&[update("krita")], false),
        Err(CallError::Incompatible)
    ));
    let seen = server.requests.lock().expect("lock").clone();
    assert!(seen
        .iter()
        .filter(|(_, r)| matches!(r, Request::Act { .. } | Request::ProfileFind { .. }))
        .all(|(v, _)| *v == 8));
    assert_eq!(server.count(|r| matches!(r, Request::Act { .. })), 1);
}

#[test]
fn the_profile_and_appimage_bounds_answer_invalid_before_anything_is_sent() {
    let dir = Dir::new("v9bounds");
    let server = service(&dir, 9);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    let install = |path: &str, sha256: String| Action::AppimageInstall {
        path: path.to_owned(),
        sha256,
        replace: false,
        grants: Grants {
            network: false,
            dri: false,
            pulseaudio: false,
        },
    };
    let set_path = |path: String| Action::ProfilePath {
        name: "mpv".to_owned(),
        path,
        mode: Some(PathMode::Ro),
    };
    let bad = [
        remove(""),
        remove("-a"),
        remove("A"),
        remove(&"a".repeat(64)),
        update("a/b"),
        Action::ProfileCreate {
            entry: "../x.desktop".to_owned(),
        },
        Action::ProfileSet {
            name: "mpv".to_owned(),
            key: ProfileKey::Other("x".to_owned()),
            value: true,
        },
        set_path(String::new()),
        set_path("p".repeat(4097)),
        Action::ProfileBus {
            name: "mpv".to_owned(),
            bus_name: "b".repeat(256),
            policy: None,
        },
        install("relative", sha('a', 64)),
        install("/a", sha('A', 64)),
        Action::AppimageKeyAccept {
            name: "krita".to_owned(),
            fingerprint: Some(String::new()),
            typed: "krita".to_owned(),
        },
    ];
    for action in bad {
        let label = format!("{action:?}");
        assert!(
            matches!(client.act(&[action], false), Err(CallError::Invalid(_))),
            "{label}"
        );
    }
    assert!(matches!(
        client.profile_find("Mpv"),
        Err(CallError::Invalid(_))
    ));
    assert_eq!(
        server.count(|r| matches!(r, Request::Act { .. } | Request::ProfileFind { .. })),
        0
    );
    let good = [
        remove(&"a".repeat(63)),
        set_path("p".repeat(4096)),
        install("/a", sha('a', 64)),
    ];
    for action in good {
        assert!(client.act(&[action], false).is_ok());
    }
}

pub(crate) fn sample_inspected() -> Inspected {
    serde_json::from_value(
        serde_json::from_str::<Value>(
            include_str!("../../fixtures/v9/appimage_inspect.jsonl")
                .lines()
                .find(|line| line.contains("\"inspected\""))
                .expect("an inspected line"),
        )
        .expect("json")["message"]
            .clone(),
    )
    .expect("an inspected message")
}

#[test]
fn appimage_inspect_and_check_answer_and_refuse() {
    let dir = Dir::new("v9inspect");
    let server = service(&dir, 9);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    let good = client.appimage_inspect("/tmp/good.AppImage").expect("call");
    assert_eq!(good.map(|i| i.name), Ok("krita".to_owned()));
    let bad = client.appimage_inspect("/tmp/bad.AppImage").expect("call");
    assert_eq!(bad, Err(Reason::NotAppimage));
    let checked = client.appimage_check(None).expect("call").expect("allowed");
    assert_eq!(checked.len(), 1);
    let before = server.count(|r| matches!(r, Request::AppimageInspect { .. }));
    assert!(matches!(
        client.appimage_inspect("relative.AppImage"),
        Err(CallError::Invalid(_))
    ));
    assert!(matches!(
        client.appimage_check(Some("../x")),
        Err(CallError::Invalid(_))
    ));
    assert_eq!(
        server.count(|r| matches!(r, Request::AppimageInspect { .. })),
        before
    );
}

#[test]
fn a_v8_service_is_never_asked_to_inspect() {
    let dir = Dir::new("v8inspect");
    let server = service(&dir, 8);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    assert!(matches!(
        client.appimage_inspect("/tmp/good.AppImage"),
        Err(CallError::Incompatible)
    ));
    assert!(matches!(
        client.appimage_check(None),
        Err(CallError::Incompatible)
    ));
    assert_eq!(
        server.count(|r| matches!(
            r,
            Request::AppimageInspect { .. } | Request::AppimageCheck { .. }
        )),
        0
    );
}
