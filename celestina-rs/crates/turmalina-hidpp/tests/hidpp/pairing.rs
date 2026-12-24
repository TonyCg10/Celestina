//! Bolt pairing on a scripted receiver: what is sent, and how notices move
//! the state. Nothing reaches a device.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use turmalina_core::Kind;
use turmalina_hidpp::message::Event;
use turmalina_hidpp::pairing::{Failure, Pairing, Passkey, Side, State};
use turmalina_hidpp::{HidppError, Link, Transport};

/// Acknowledges every register write and records it.
#[derive(Default)]
struct Receiver {
    sent: Vec<Vec<u8>>,
    inbox: VecDeque<Vec<u8>>,
}

impl Transport for Receiver {
    fn send(&mut self, report: &[u8; 20]) -> Result<(), HidppError> {
        self.sent.push(report.to_vec());
        self.inbox
            .push_back(report[..4].iter().copied().chain([0; 16]).collect());
        Ok(())
    }
    fn send_short(&mut self, report: &[u8; 7]) -> Result<(), HidppError> {
        self.sent.push(report.to_vec());
        self.inbox
            .push_back(report[..4].iter().copied().chain([0; 3]).collect());
        Ok(())
    }
    fn recv(&mut self, _: Duration) -> Result<Option<Vec<u8>>, HidppError> {
        Ok(self.inbox.pop_front())
    }
}

const ADDRESS: [u8; 6] = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];

fn notice(sub_id: u8, address: u8, data: &[u8]) -> Event {
    let mut raw = vec![0x11, 0xFF, sub_id, address];
    raw.extend_from_slice(data);
    raw.resize(20, 0);
    Event::from_report(&raw).unwrap_or_else(|| panic!("notice"))
}

/// The two halves of a `0x4F` notice for one device.
fn found(kind: u8, authentication: u8, name: &str) -> [Event; 2] {
    let mut info = vec![0x00, 0x00, 0x00, kind, 0x00, 0x00];
    info.extend_from_slice(&ADDRESS);
    info.extend_from_slice(&[0x00, 0x00, authentication]);
    let mut named = vec![0x00, 0x01, name.len() as u8];
    named.extend_from_slice(name.as_bytes());
    [notice(0x4F, 0x07, &info), notice(0x4F, 0x07, &named)]
}

fn start() -> (Link<Receiver>, Pairing) {
    let mut link = Link::new(Receiver::default());
    let pairing =
        Pairing::start(&mut link, Duration::from_secs(30)).unwrap_or_else(|e| panic!("start: {e}"));
    (link, pairing)
}

fn paired_through(kind: u8, authentication: u8, name: &str) -> (Link<Receiver>, Pairing) {
    let (mut link, mut pairing) = start();
    for event in found(kind, authentication, name) {
        pairing.on_event(&event);
    }
    pairing
        .pair(&mut link, ADDRESS)
        .unwrap_or_else(|e| panic!("pair: {e}"));
    (link, pairing)
}

#[test]
fn discovery_then_pair_then_done() {
    let (mut link, mut pairing) = start();
    assert_eq!(
        link.transport().sent[0],
        vec![0x10, 0xFF, 0x80, 0xC0, 30, 0x01, 0x00]
    );
    let [info, name] = found(2, 0x00, "MX Master 3S");
    assert!(
        !pairing.on_event(&info),
        "half a notice is no candidate yet"
    );
    assert!(pairing.on_event(&name));
    let State::Searching(candidates) = pairing.state() else {
        panic!("searching");
    };
    assert_eq!(candidates[0].name, "MX Master 3S");
    assert_eq!(candidates[0].kind, Kind::Mouse);
    assert_eq!(candidates[0].address_hex(), "112233445566");
    pairing
        .pair(&mut link, ADDRESS)
        .unwrap_or_else(|e| panic!("pair: {e}"));
    let sent = &link.transport().sent[1];
    assert_eq!(&sent[..4], &[0x11, 0xFF, 0x82, 0xC1]);
    assert_eq!(
        &sent[4..14],
        &[0x01, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x00, 10]
    );
    assert!(pairing.on_event(&notice(0x54, 0x02, &[0, 0, 0, 0, 0, 0, 0, 3])));
    assert_eq!(pairing.state(), &State::Done(3));
}

#[test]
fn passkey_digits_for_a_keyboard() {
    let (mut link, mut pairing) = paired_through(1, 0x01, "MX Keys S");
    assert_eq!(
        link.transport_mut().sent[1][13],
        20,
        "a keyboard pairs with entropy 20"
    );
    assert!(pairing.on_event(&notice(0x4D, 0x00, b"012345")));
    assert_eq!(
        pairing.state(),
        &State::Passkey(Passkey::Digits("012345".into()))
    );
}

#[test]
fn passkey_clicks_for_a_mouse() {
    let (_link, mut pairing) = paired_through(2, 0x00, "MX Master 3S");
    // 000005 = 0b0000000101.
    assert!(pairing.on_event(&notice(0x4D, 0x00, b"000005")));
    let mut expected = vec![Side::Left; 10];
    expected[7] = Side::Right;
    expected[9] = Side::Right;
    assert_eq!(pairing.state(), &State::Passkey(Passkey::Clicks(expected)));
}

#[test]
fn cancel_stops_discovery() {
    let (mut link, mut pairing) = start();
    pairing
        .cancel(&mut link)
        .unwrap_or_else(|e| panic!("cancel: {e}"));
    assert_eq!(
        link.transport().sent[1],
        vec![0x10, 0xFF, 0x80, 0xC0, 30, 0x02, 0x00]
    );
    assert_eq!(pairing.state(), &State::Cancelled);
    assert!(!pairing.on_event(&found(2, 0, "late")[1]));
}

#[test]
fn timeout_fails() {
    let (_link, mut pairing) = start();
    assert!(!pairing.tick(Instant::now()));
    assert!(pairing.tick(Instant::now() + Duration::from_secs(120)));
    assert_eq!(pairing.state(), &State::Failed(Failure::Timeout));
    let (_link, mut pairing) = start();
    assert!(pairing.on_event(&notice(0x53, 0x01, &[0x01])));
    assert_eq!(pairing.state(), &State::Failed(Failure::DeviceTimeout));
}
