//! Chunk 6 tests: backlight, fn inversion, hosts, receiver notices.
use crate::common::{Emu, KEYBOARD};
use turmalina_hidpp::receiver::{Receiver, ReceiverEvent, ReceiverKind};
use turmalina_hidpp::{backlight, fn_inversion, hosts, FeatureTable, HidppError, Link};

fn keyboard() -> (Link<Emu>, FeatureTable) {
    let mut l = Link::new(Emu::new(&[KEYBOARD]));
    let t = FeatureTable::read(&mut l, 1).unwrap();
    (l, t)
}

#[test]
fn backlight_decodes_the_dump() {
    let (mut l, t) = keyboard();
    let b = backlight::get(&mut l, 1, &t).unwrap();
    assert!(b.on);
    assert!(!b.auto);
    assert_eq!(b.level, 1);
    assert_eq!(b.levels, 8);
    assert_eq!(b.timeout_s, Some(30));
}

#[test]
fn backlight_write_keeps_what_it_did_not_change() {
    let (mut l, t) = keyboard();
    let b = backlight::get(&mut l, 1, &t).unwrap();
    backlight::set(&mut l, 1, &t, &b).unwrap();
    let idx = t.index_of(0x1982).unwrap();
    let sent = l.transport().sent.last().unwrap().clone();
    assert_eq!(
        &sent[..14],
        &[0x11, 1, idx, 0x1a, 0x01, 0x1d, 0xff, 0x01, 0x06, 0x00, 0x06, 0x00, 0x06, 0x00]
    );
    let mut louder = b;
    louder.level = 5;
    louder.timeout_s = Some(60);
    backlight::set(&mut l, 1, &t, &louder).unwrap();
    let sent = l.transport().sent.last().unwrap().clone();
    assert_eq!(&sent[4..11], &[0x01, 0x1d, 0xff, 0x05, 12, 0x00, 0x06]);
    let mut auto = b;
    auto.auto = true;
    backlight::set(&mut l, 1, &t, &auto).unwrap();
    let sent = l.transport().sent.last().unwrap().clone();
    assert_eq!(&sent[4..8], &[0x01, 0x0d, 0xff, 0x00]);
    let mut off = b;
    off.on = false;
    backlight::set(&mut l, 1, &t, &off).unwrap();
    assert_eq!(l.transport().sent.last().unwrap()[4], 0x00);
}

#[test]
fn fn_inversion_reads_off() {
    let (mut l, t) = keyboard();
    let f = fn_inversion::get(&mut l, 1, &t, fn_inversion::HOST_CURRENT).unwrap();
    assert!(!f.on);
    fn_inversion::set(&mut l, 1, &t, 0, true).unwrap();
    let idx = t.index_of(0x40a3).unwrap();
    assert_eq!(
        &l.transport().sent.last().unwrap()[..6],
        &[0x11, 1, idx, 0x1a, 0, 1]
    );
    assert_eq!(fn_inversion::current_host(&mut l, 1, &t).unwrap(), 0);
}

#[test]
fn hosts_are_three_current_zero() {
    let (mut l, t) = keyboard();
    let h = hosts::list(&mut l, 1, &t).unwrap();
    assert_eq!((h.count, h.current), (3, 0));
    let (slots, current) = hosts::read(&mut l, 1, &t).unwrap();
    assert_eq!((slots.len(), current), (3, 0));
    assert!(slots.iter().all(|s| s.paired && s.name.is_none()));
}

#[test]
fn host_names_come_in_chunks() {
    let mut emu = Emu::new(&[KEYBOARD]);
    let s = emu.slots.get_mut(&1).unwrap();
    let mut flags = [0u8; 16];
    flags[..4].copy_from_slice(&[0x01, 0, 3, 0]);
    s.answers.insert((0x1815, 0), flags);
    let mut info = [0u8; 16];
    info[..6].copy_from_slice(&[0, 1, 0, 0, 20, 32]);
    s.answers.insert((0x1815, 1), info);
    let mut chunk = [0u8; 16];
    chunk[2..16].copy_from_slice(b"workstation-01");
    s.answers.insert((0x1815, 3), chunk);
    let mut l = Link::new(emu);
    let t = FeatureTable::read(&mut l, 1).unwrap();
    let (slots, _) = hosts::read(&mut l, 1, &t).unwrap();
    assert_eq!(slots.len(), 3);
    assert_eq!(
        slots[0].name.as_deref(),
        Some("workstation-01workstation-01"[..20].trim_end())
    );
}

#[test]
fn host_switch_sends_without_waiting() {
    let (mut l, t) = keyboard();
    hosts::switch(&mut l, 1, &t, 2).unwrap();
    let idx = t.index_of(0x1814).unwrap();
    assert_eq!(
        &l.transport().sent.last().unwrap()[..5],
        &[0x11, 1, idx, 0x1a, 2]
    );
    assert_eq!(
        hosts::switch(&mut l, 1, &t, 3).unwrap_err(),
        HidppError::Malformed
    );
}

#[test]
fn connection_notice_marks_the_slot() {
    let r = Receiver::new(ReceiverKind::Bolt);
    let up = [0x10, 2, 0x41, 0x10, 0x00, 0x34, 0xb0];
    assert_eq!(
        r.on_report(&up),
        Some(ReceiverEvent::SlotConnected {
            slot: 2,
            wpid: 0xb034
        })
    );
    let link_lost = [0x10, 2, 0x41, 0x10, 0x40, 0x34, 0xb0];
    assert_eq!(r.on_report(&link_lost), Some(ReceiverEvent::SlotGone(2)));
    let unpaired = [0x10, 3, 0x40, 0x02, 0, 0, 0];
    assert_eq!(r.on_report(&unpaired), Some(ReceiverEvent::SlotGone(3)));
    assert_eq!(r.on_report(&[0x10, 7, 0x41, 0x10, 0, 0x34, 0xb0]), None);
    assert_eq!(r.on_report(&[0x10, 0xff, 0x41, 0x10, 0, 0x34, 0xb0]), None);
    assert_eq!(r.on_report(&[0x10, 2, 0x4f, 0x10, 0, 0x34, 0xb0]), None);
    assert_eq!(r.on_report(&[0x10, 2, 0x41]), None);
}

#[test]
fn receiver_asks_for_slots_with_register_02() {
    let r = Receiver::new(ReceiverKind::Unifying);
    assert_eq!(r.ask_for_slots(), [0x10, 0xff, 0x80, 0x02, 0x02, 0, 0]);
    let mut l = Link::new(Emu::new(&[]));
    r.request_slots(&mut l).unwrap();
    // A receiver that was powered off announces nothing until its wireless
    // notices are switched on again.
    assert_eq!(
        l.transport().sent,
        [
            vec![0x10, 0xff, 0x80, 0x00, 0x00, 0x09, 0x00],
            r.ask_for_slots().to_vec()
        ]
    );
}

#[test]
fn receiver_kinds_by_product_id() {
    assert_eq!(ReceiverKind::from_product(0xc548), Some(ReceiverKind::Bolt));
    assert_eq!(
        ReceiverKind::from_product(0xc52b),
        Some(ReceiverKind::Unifying)
    );
    assert_eq!(
        ReceiverKind::from_product(0xc532),
        Some(ReceiverKind::Unifying)
    );
    assert_eq!(ReceiverKind::from_product(0x0000), None);
}
