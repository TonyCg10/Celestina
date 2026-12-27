//! Protocol 10 on the wire and in the fake: `handed`, its bounds and `handed_withdraw`.

use super::*;
use crate::{FakeSource, Source};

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
            Request::Handed { .. } => send(
                stream,
                version,
                &Message::Handed {
                    items: Vec::new(),
                    more: 2,
                },
            ),
            _ => {}
        }
    })
}

fn withdraw(ids: Option<Vec<String>>) -> Action {
    Action::HandedWithdraw {
        name: "obsidian".to_owned(),
        ids,
    }
}

#[test]
fn a_v9_service_needs_newer_and_nothing_is_sent() {
    let dir = Dir::new("v9handed");
    let server = service(&dir, 9);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    assert!(matches!(
        client.handed("obsidian"),
        Err(CallError::Incompatible)
    ));
    assert!(matches!(
        client.act(&[withdraw(None)], false),
        Err(CallError::Incompatible)
    ));
    assert_eq!(
        server.count(|r| matches!(r, Request::Handed { .. } | Request::Act { .. })),
        0
    );
}

#[test]
fn a_v10_service_answers_and_the_bounds_are_checked_first() {
    let dir = Dir::new("v10handed");
    let server = service(&dir, 10);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    assert_eq!(client.handed("obsidian").map(|h| h.more).ok(), Some(2));
    let id = |text: &str| Some(vec![text.to_owned()]);
    for bad in [
        vec![withdraw(Some(Vec::new()))],
        vec![withdraw(Some(vec!["a".to_owned(); 257]))],
        vec![withdraw(id("a/b"))],
        vec![withdraw(id(""))],
        vec![withdraw(id(&"a".repeat(65)))],
        vec![withdraw(None), withdraw(None)],
    ] {
        assert!(matches!(
            client.act(&bad, false),
            Err(CallError::Invalid(_))
        ));
    }
    assert!(matches!(client.handed("A"), Err(CallError::Invalid(_))));
    assert_eq!(server.count(|r| matches!(r, Request::Act { .. })), 0);
    assert!(client.act(&[withdraw(id(&"a".repeat(64)))], false).is_ok());
    assert!(client.act(&[withdraw(None)], false).is_ok());
}

#[test]
fn the_fake_lists_the_preview_and_withdraws_without_undo() {
    let source = FakeSource::preview();
    let paths = |name: &str| -> Vec<String> {
        source
            .handed(name)
            .map(|handed| handed.items.into_iter().map(|item| item.path).collect())
            .unwrap_or_default()
    };
    assert_eq!(paths("obsidian").len(), 3);
    assert!(paths("mpv").is_empty());
    let one = Some(vec!["Qm_7-bZ2".to_owned()]);
    let dry = source.act(&[withdraw(one.clone())], true).expect("dry run");
    assert_eq!((dry.effects.len(), paths("obsidian").len()), (1, 3));
    let done = source.act(&[withdraw(one.clone())], false).expect("act");
    assert_eq!(done.status, ResultStatus::Applied);
    assert_eq!(done.undo_id, None);
    assert_eq!(paths("obsidian").len(), 2);
    let again = source.act(&[withdraw(one)], false).expect("act");
    assert_eq!(again.status, ResultStatus::Already);
    let all = source.act(&[withdraw(None)], false).expect("act");
    assert_eq!((all.effects.len(), paths("obsidian").len()), (2, 0));
}
