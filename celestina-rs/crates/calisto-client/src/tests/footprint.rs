//! Protocol 12 on the wire and in the fake: `footprint`, its pages and its bounds.

use super::*;
use crate::footprint::{FootprintItem, Writer, WriterKind};
use crate::{FakeSource, Source};

fn item(path: &str) -> FootprintItem {
    FootprintItem {
        path: path.to_owned(),
        writer: Writer {
            kind: WriterKind::Desktop,
            id: "zen".to_owned(),
        },
        package: Some("zen-browser-bin".to_owned()),
        created: true,
        documents: false,
        first_seen: "2026-12-27T10:00:00Z".to_owned(),
        last_seen: "2026-12-27T10:00:00Z".to_owned(),
    }
}

fn service(dir: &Dir, newest: u32) -> Server {
    Server::start(&dir.socket(), move |version, request, stream, stop| {
        let all: Vec<u32> = (1..=newest).collect();
        if version > newest {
            reject_newer(stream, &all);
            return;
        }
        match request {
            Request::Hello => send(stream, version, &hello(Mode::Manage, &all, &[])),
            Request::Subscribe { .. } => hold(stop),
            Request::Footprint { from } => send(
                stream,
                version,
                &Message::Footprint {
                    observing: true,
                    since: Some("2026-12-27T10:00:00Z".to_owned()),
                    next: (*from == 0).then_some(1),
                    items: vec![item(&format!("/home/u/.config/a{from}"))],
                },
            ),
            _ => {}
        }
    })
}

#[test]
fn every_page_is_read_and_joined() {
    let dir = Dir::new("v12footprint");
    let server = service(&dir, 12);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    let inventory = client.footprint().expect("inventory");
    assert!(inventory.observing);
    assert_eq!(inventory.items.len(), 2);
    assert_eq!(server.count(|r| matches!(r, Request::Footprint { .. })), 2);
}

#[test]
fn a_v11_service_needs_newer_and_nothing_is_sent() {
    let dir = Dir::new("v11footprint");
    let server = service(&dir, 11);
    let (client, _) = spawn(CalistoConfig::at(dir.socket()), &[]);
    wait_until("ready", || client.link() == Link::Ready);
    assert!(matches!(
        client.footprint(),
        Err(CallError::Invalid(NEEDS_NEWER))
    ));
    assert_eq!(server.count(|r| matches!(r, Request::Footprint { .. })), 0);
}

#[test]
fn the_wire_form_of_a_page_leaves_absent_fields_out() {
    let line = br#"{"version":12,"message":{"type":"footprint","observing":false,"items":[{"path":"/home/u/Descargas","writer":{"kind":"unknown"},"created":false,"documents":true,"first_seen":"a","last_seen":"b"}]}}"#;
    let Ok((
        12,
        Message::Footprint {
            since, next, items, ..
        },
    )) = decode_message(line)
    else {
        panic!("a footprint page parses");
    };
    assert_eq!((since, next), (None, None));
    assert!(items[0].documents && items[0].package.is_none());
    assert_eq!(items[0].writer.kind, WriterKind::Unknown);
}

#[test]
fn the_fake_answers_what_it_is_told() {
    let fake = FakeSource::preview();
    assert!(fake.footprint().is_ok());
    fake.set_footprint(None);
    assert!(matches!(
        fake.footprint(),
        Err(CallError::Invalid(NEEDS_NEWER))
    ));
}
