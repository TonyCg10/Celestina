//! Protocol 11 on the wire and in the fake: an X server of its own per profile.

use super::*;
use crate::{FakeSource, ProfileKey, Source, X11Support};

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
            _ => {}
        }
    })
}

fn set(key: ProfileKey, value: bool) -> Action {
    Action::ProfileSet {
        name: "audacity".to_owned(),
        key,
        value,
    }
}

#[test]
fn a_v10_service_never_gets_the_x11_key() {
    let dir = Dir::new("v10x11");
    let server = service(&dir, 10);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    for value in [true, false] {
        assert!(matches!(
            client.act(&[set(ProfileKey::X11, value)], false),
            Err(CallError::Incompatible)
        ));
    }
    assert_eq!(server.count(|r| matches!(r, Request::Act { .. })), 0);
    assert!(client.act(&[set(ProfileKey::Dri, true)], false).is_ok());
}

#[test]
fn a_v11_service_gets_it() {
    let dir = Dir::new("v11x11");
    let server = service(&dir, 11);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    assert!(client.act(&[set(ProfileKey::X11, true)], false).is_ok());
    assert_eq!(server.count(|r| matches!(r, Request::Act { .. })), 1);
}

#[test]
fn a_v10_overview_says_nothing_about_the_bridge() {
    let old = include_str!("../../fixtures/v9/overview.jsonl");
    assert!(!old.contains("x11_ready"));
    let profiles: crate::OverviewProfiles =
        serde_json::from_str(r#"{"count":1,"running":0,"panic":false,"errors":0}"#)
            .expect("v8 shape");
    assert_eq!(profiles.x11_ready, None);
}

#[test]
fn the_fake_follows_the_bridge_in_its_three_states() {
    let create = Action::ProfileCreate {
        entry: "audacity.desktop".to_owned(),
    };
    for state in [None, Some(false)] {
        let source = FakeSource::preview();
        source.set_x11_ready(state);
        let support = match state {
            None => X11Support::Older,
            _ => X11Support::BridgeMissing,
        };
        assert_eq!(source.x11_support(), support);
        let refused = source
            .act(std::slice::from_ref(&create), false)
            .expect("act");
        assert_eq!(refused.reason, Some(Reason::X11Required), "{state:?}");
        let on = source.act(&[set_on("mpv", true)], false).expect("act");
        assert_eq!(on.reason, Some(Reason::X11Required), "{state:?}");
        let off = source.act(&[set_on("mpv", false)], false).expect("act");
        assert_eq!(off.status, ResultStatus::Already, "{state:?}");
    }
    let source = FakeSource::preview();
    assert_eq!(source.x11_support(), X11Support::Ready);
    let made = source.act(&[create], false).expect("act");
    assert_eq!(made.status, ResultStatus::Applied);
    let audacity = source
        .profiles()
        .into_iter()
        .find(|p| p.key == "audacity")
        .expect("profile");
    assert!(audacity.values.x11);
}

fn set_on(name: &str, value: bool) -> Action {
    Action::ProfileSet {
        name: name.to_owned(),
        key: ProfileKey::X11,
        value,
    }
}
