//! Chunk 4 tests: link, feature table, identity, battery.
use crate::common::{Emu, KEYBOARD, MOUSE};
use std::time::Duration;
use turmalina_core::Kind;
use turmalina_hidpp::{battery, device, Event, FeatureTable, HidppError, Link};

fn link() -> Link<Emu> {
    Link::new(Emu::new(&[KEYBOARD, MOUSE]))
}

#[test]
fn feature_table_of_the_mx_master_3s() {
    let mut l = link();
    let t = FeatureTable::read(&mut l, 2).unwrap();
    assert_eq!(t.index_of(0x1b04), Some(9));
    assert_eq!(t.index_of(0x2201), Some(13));
    assert_eq!(t.entries().len(), 37);
    assert_eq!(t.index_of(0x1982), None);
}

#[test]
fn feature_table_of_the_mx_keys_s() {
    let mut l = link();
    let t = FeatureTable::read(&mut l, 1).unwrap();
    assert_eq!(t.index_of(0x1004), Some(8));
    assert_eq!(t.index_of(0x1982), Some(12));
    assert_eq!(t.index_of(0x40a3), Some(13));
    assert_eq!(t.version_of(0x1b04), Some(5));
    assert!(t.has(0x4521));
    assert!(!t.has(0x2201));
}

#[test]
fn name_is_read_in_chunks() {
    let mut emu = Emu::new(&[KEYBOARD]);
    let long = "Logitech Test Keyboard With A Long Name Of Forty";
    emu.slots.get_mut(&1).unwrap().name = long.to_string();
    let mut l = Link::new(emu);
    let t = FeatureTable::read(&mut l, 1).unwrap();
    let id = device::identify(&mut l, 1, &t).unwrap();
    assert_eq!(id.name, long);
    let name_index = t.index_of(0x0005).unwrap();
    let reads: Vec<u8> = l
        .transport()
        .sent
        .iter()
        .filter(|r| r[2] == name_index && r[3] >> 4 == 1)
        .map(|r| r[4])
        .collect();
    assert_eq!(reads, vec![0, 16, 32]);
}

#[test]
fn identify_gives_kind_and_unit_id() {
    let mut emu = Emu::new(&[KEYBOARD, MOUSE]);
    for s in emu.slots.values_mut() {
        let mut p = [0u8; 16];
        p[..5].copy_from_slice(&[3, 0xde, 0xad, 0xbe, 0xef]);
        s.answers.insert((0x0003, 0), p);
    }
    let mut l = Link::new(emu);
    let t = FeatureTable::read(&mut l, 2).unwrap();
    let id = device::identify(&mut l, 2, &t).unwrap();
    assert_eq!(id.name, "MX Master 3S");
    assert_eq!(id.kind, Kind::Mouse);
    assert_eq!(id.unit_id, Some([0xde, 0xad, 0xbe, 0xef]));
    let t = FeatureTable::read(&mut l, 1).unwrap();
    assert_eq!(
        device::identify(&mut l, 1, &t).unwrap().kind,
        Kind::Keyboard
    );
}

#[test]
fn empty_slot_is_error_09() {
    let mut l = link();
    let e = FeatureTable::read(&mut l, 3).unwrap_err();
    assert_eq!(e, HidppError::Hidpp10(0x09));
    assert!(e.is_slot_empty());
}

#[test]
fn unrelated_reports_become_events() {
    let mut emu = Emu::new(&[MOUSE]);
    let other_slot = vec![0x11, 1, 9, 0x00, 1, 2, 3];
    let own_event = vec![0x11, 2, 9, 0x00, 0, 0x52, 0, 0];
    let notice = vec![0x10, 2, 0x41, 0x10, 0, 0x34, 0xb0];
    emu.noise = vec![other_slot.clone(), own_event.clone(), notice.clone()];
    let mut l = Link::new(emu);
    let t = FeatureTable::read(&mut l, 2).unwrap();
    assert!(t.has(0x1b04));
    let events: Vec<Event> = l.drain_events();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].slot(), 1);
    assert_eq!(events[1].index(), 9);
    assert_eq!(events[1].function(), 0);
    assert_eq!(events[1].sw(), 0);
    assert_eq!(events[2].raw(), notice.as_slice());
    assert!(l.events().is_empty());
}

#[test]
fn event_queue_drops_the_oldest() {
    let mut emu = Emu::new(&[MOUSE]);
    emu.noise = (0..300u16)
        .map(|i| vec![0x11, 1, 9, 0, (i >> 8) as u8, i as u8])
        .collect();
    let mut l = Link::new(emu);
    FeatureTable::read(&mut l, 2).unwrap();
    let e = l.drain_events();
    assert_eq!(e.len(), 256);
    assert_eq!(e[0].raw()[5], 44);
}

#[test]
fn timeout_is_an_error() {
    let mut emu = Emu::new(&[MOUSE]);
    emu.silent = true;
    let mut l = Link::new(emu);
    assert_eq!(
        FeatureTable::read(&mut l, 2).unwrap_err(),
        HidppError::Timeout
    );
    assert_eq!(
        turmalina_hidpp::REQUEST_TIMEOUT,
        Duration::from_millis(1500)
    );
}

#[test]
fn battery_reads_70_and_20() {
    let mut l = link();
    let tm = FeatureTable::read(&mut l, 2).unwrap();
    let tk = FeatureTable::read(&mut l, 1).unwrap();
    let m = battery::read(&mut l, 2, &tm).unwrap();
    let k = battery::read(&mut l, 1, &tk).unwrap();
    assert_eq!((m.percent, k.percent), (70, 20));
    assert_eq!(m.status, battery::ChargeStatus::Discharging);
    assert!(!m.charging() && !k.charging());
    assert_eq!(m.level, 8);
    assert_eq!(k.level, 2);
    let cells = m.cells();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].percent, 70);
}

#[test]
fn battery_event_decodes_and_ignores_others() {
    let mut l = link();
    let t = FeatureTable::read(&mut l, 2).unwrap();
    let idx = t.index_of(0x1004).unwrap();
    let ev = |index, function_sw, p0, p1, p2| {
        let mut r = vec![0x11, 2, index, function_sw, p0, p1, p2];
        r.resize(20, 0);
        Event::from_report(&r).unwrap()
    };
    let b = battery::from_event(&t, &ev(idx, 0x00, 55, 4, 1)).unwrap();
    assert_eq!((b.percent, b.charging()), (55, true));
    assert_eq!(battery::from_event(&t, &ev(idx, 0x10, 55, 4, 1)), None);
    assert_eq!(battery::from_event(&t, &ev(idx, 0x0a, 55, 4, 1)), None);
    assert_eq!(battery::from_event(&t, &ev(idx + 1, 0x00, 55, 4, 1)), None);
}
