//! Test-only (feature `testing`): a scripted HID++ transport that emulates
//! the devices of the dump fixtures, for this crate's and the daemon's tests.

use crate::{HidppError, Transport};
use std::collections::{HashMap, VecDeque};
use std::time::Duration;

pub const MOUSE: &str = include_str!("../tests/fixtures/mx_master_3s.txt");
pub const KEYBOARD: &str = include_str!("../tests/fixtures/mx_keys_s.txt");

pub struct Slot {
    pub features: Vec<(u16, u8, u8)>,
    pub name: String,
    pub answers: HashMap<(u16, u8), [u8; 16]>,
    pub controls: Vec<[u8; 16]>,
}

fn hex_bytes(s: &str) -> Vec<u8> {
    s.split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).expect("hex byte"))
        .collect()
}

fn hex_id(s: &str) -> u16 {
    u16::from_str_radix(s.trim_start_matches("0x"), 16).expect("hex id")
}

impl Slot {
    pub fn parse(text: &str) -> (u8, Slot) {
        let mut slot = 0;
        let mut s = Slot {
            features: Vec::new(),
            name: String::new(),
            answers: HashMap::new(),
            controls: Vec::new(),
        };
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let (head, rest) = line.split_once(' ').expect("fixture line");
            match head {
                "slot" => slot = rest.parse().expect("slot"),
                "name" => s.name = rest.to_string(),
                "feat" => {
                    let f: Vec<&str> = rest.split_whitespace().collect();
                    s.features.push((
                        hex_id(f[1]),
                        hex_id(f[2]) as u8,
                        f[3].parse().expect("version"),
                    ));
                }
                "ans" => {
                    let (id, rest) = rest.split_once(' ').expect("ans id");
                    let (func, bytes) = rest.split_once(' ').expect("ans fn");
                    let mut p = [0u8; 16];
                    p.copy_from_slice(&hex_bytes(bytes));
                    s.answers.insert((hex_id(id), func.parse().expect("fn")), p);
                }
                "ctl" => {
                    let mut p = [0u8; 16];
                    p.copy_from_slice(&hex_bytes(rest));
                    s.controls.push(p);
                }
                other => panic!("fixture line {other}"),
            }
        }
        (slot, s)
    }

    pub fn index_of(&self, id: u16) -> Option<u8> {
        self.features
            .iter()
            .position(|f| f.0 == id)
            .map(|i| i as u8)
    }

    fn feature_at(&self, index: u8) -> Option<u16> {
        self.features.get(index as usize).map(|f| f.0)
    }
}

/// Answers like a device behind a receiver; empty slots answer HID++ 1.0 error 0x09.
pub struct Emu {
    pub slots: HashMap<u8, Slot>,
    pub sent: Vec<Vec<u8>>,
    pub inbox: VecDeque<Vec<u8>>,
    /// Reports delivered before the answer to the next request.
    pub noise: Vec<Vec<u8>>,
    pub silent: bool,
    /// Slots that never answer (asleep, out of range).
    pub silent_slots: Vec<u8>,
}

/// A set function and the get function whose answer it changes, so a
/// read-back sees what was written.
const MIRRORS: &[(u16, u8, u8)] = &[
    (0x2201, 3, 2),
    (0x2110, 1, 0),
    (0x2121, 2, 1),
    (0x2150, 2, 1),
    (0x40a3, 1, 0),
];

impl Emu {
    pub fn new(fixtures: &[&str]) -> Emu {
        let slots = fixtures.iter().map(|t| Slot::parse(t)).collect();
        Emu {
            slots,
            sent: Vec::new(),
            inbox: VecDeque::new(),
            noise: Vec::new(),
            silent: false,
            silent_slots: Vec::new(),
        }
    }

    fn answer(&mut self, req: &[u8]) {
        let (slot, index, fn_sw) = (req[1], req[2], req[3]);
        if self.silent || self.silent_slots.contains(&slot) {
            return;
        }
        let func = fn_sw >> 4;
        let params = &req[4..];
        let mut reply = |p: &[u8]| {
            let mut r = vec![0x11, slot, index, fn_sw];
            r.extend_from_slice(p);
            r.resize(20, 0);
            self.inbox.push_back(r);
        };
        let Some(s) = self.slots.get(&slot) else {
            self.inbox
                .push_back(vec![0x10, slot, 0x8F, index, fn_sw, 0x09, 0x00]);
            return;
        };
        if index == 0 {
            match func {
                0 => {
                    let id = u16::from_be_bytes([params[0], params[1]]);
                    match s.index_of(id) {
                        Some(i) => reply(&[i, 0, s.features[i as usize].2]),
                        None => reply(&[0, 0, 0]),
                    }
                }
                1 => reply(&[4, 5, params[2]]),
                _ => {}
            }
            return;
        }
        let Some(id) = s.feature_at(index) else {
            self.inbox
                .push_back(vec![0x11, slot, 0xFF, index, fn_sw, 0x01]);
            return;
        };
        let out: Vec<u8> = match (id, func) {
            (0x0001, 0) => vec![s.features.len() as u8 - 1],
            (0x0001, 1) => {
                let f = &s.features[params[0] as usize];
                vec![(f.0 >> 8) as u8, f.0 as u8, f.1, f.2]
            }
            (0x0005, 0) => vec![s.name.len() as u8],
            (0x0005, 1) => s
                .name
                .as_bytes()
                .iter()
                .skip(params[0] as usize)
                .take(16)
                .copied()
                .collect(),
            (0x1b04, 0) => vec![s.controls.len() as u8],
            (0x1b04, 1) => s.controls[params[0] as usize].to_vec(),
            _ if MIRRORS.iter().any(|m| m.0 == id && m.1 == func) => {
                if let Some(&(_, _, get)) = MIRRORS.iter().find(|m| m.0 == id && m.1 == func) {
                    let mut written = [0u8; 16];
                    written.copy_from_slice(params);
                    if let Some(s) = self.slots.get_mut(&slot) {
                        s.answers.insert((id, get), written);
                    }
                }
                params.to_vec()
            }
            _ => match s.answers.get(&(id, func)) {
                Some(a) => a.to_vec(),
                None => params.to_vec(),
            },
        };
        reply(&out);
    }
}

impl Transport for Emu {
    fn send(&mut self, report: &[u8; 20]) -> Result<(), HidppError> {
        self.sent.push(report.to_vec());
        for n in std::mem::take(&mut self.noise) {
            self.inbox.push_back(n);
        }
        self.answer(report);
        Ok(())
    }

    fn send_short(&mut self, report: &[u8; 7]) -> Result<(), HidppError> {
        self.sent.push(report.to_vec());
        for n in std::mem::take(&mut self.noise) {
            self.inbox.push_back(n);
        }
        if report[2] == 0x80 && !self.silent {
            self.inbox
                .push_back(vec![0x10, report[1], 0x80, report[3], 0, 0, 0]);
        }
        Ok(())
    }

    fn recv(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, HidppError> {
        Ok(self.inbox.pop_front())
    }
}
