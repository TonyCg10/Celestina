//! Bolt pairing as a state machine over the receiver's link: discovery,
//! the device chosen, its passkey, and the slot it got.
//!
//! The exchange (facts: Solaar, lib/logitech_receiver/receiver.py
//! `BoltReceiver.discover`/`pair_device`, hidpp10_constants.py `Registers`,
//! `BoltPairingError`, notifications.py `handle_device_discovery`,
//! `handle_discovery_status`, `handle_pairing_status`,
//! `handle_passkey_request`; lib/solaar/ui/pair_window.py for the entropy
//! and the passkey shown; no second reference documents it: logiops has no
//! Bolt pairing). A notice is `[report, 0xFF, sub id, address, data..]`.
//!
//! | Step | Bytes |
//! |---|---|
//! | start discovery | short `10 ff 80 c0 <seconds> 01 00` |
//! | cancel discovery | short `10 ff 80 c0 <seconds> 02 00` |
//! | pair | long `11 ff 82 c1 01 00 <address 6> <authentication> <entropy> 00..` |
//! | cancel pairing | long `11 ff 82 c1 02 00 ..` |
//! | `0x4F` device found | counter = address + data[0] × 256; data[1] 0: data[3] kind (1 keyboard, 2 mouse), data[6..12] address, data[14] authentication; data[1] 1: data[2] name length, data[3..] name |
//! | `0x53` discovery status | address 0 = open; data[0] error (1 device timeout, 2 failed) |
//! | `0x54` pairing status | address 0 = open; address 2 with data[0] 0 = paired in slot data[7]; data[0] error |
//! | `0x4D` passkey | data[0..6] ASCII digits |
//! | `0x4E` passkey pressed | progress only |
//!
//! Passkey: authentication bit 0 means digits typed then Enter; otherwise the
//! digits as a number, its 10 low bits from the highest, 1 right and 0 left,
//! then both buttons together. Entropy: 20 for a keyboard, 10 otherwise.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use turmalina_core::{bounded, Kind};

use crate::error::HidppError;
use crate::link::Link;
use crate::message::{Event, PARAMS, RECEIVER_SLOT};
use crate::transport::Transport;

const DISCOVERY: u8 = 0xC0;
const PAIRING: u8 = 0xC1;
const DEVICE_FOUND: u8 = 0x4F;
const DISCOVERY_STATUS: u8 = 0x53;
const PAIRING_STATUS: u8 = 0x54;
const PASSKEY: u8 = 0x4D;
/// The receiver looks this long; the window offers a new search after.
pub const DISCOVERY_SECONDS: u8 = 30;
/// Candidates kept from one discovery.
const CANDIDATES_MAX: usize = 8;

/// A device the receiver found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    pub kind: Kind,
    pub address: [u8; 6],
    authentication: u8,
}

impl Candidate {
    /// The address as lowercase hex, the bus contract's form.
    pub fn address_hex(&self) -> String {
        self.address.iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// What the person does on the new device to finish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Passkey {
    /// Type these digits on the keyboard, then Enter.
    Digits(String),
    /// Click these buttons in order, then both together.
    Clicks(Vec<Side>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Nothing finished before the deadline.
    Timeout,
    /// The device stopped answering (Bolt error 1).
    DeviceTimeout,
    /// The receiver refused (Bolt error 2 or another code).
    Refused(u8),
    /// The receiver closed the search or the pairing without a result.
    Closed,
}

/// Where the exchange stands, after each event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Searching(Vec<Candidate>),
    Pairing(Candidate),
    Passkey(Passkey),
    Done(u8),
    Failed(Failure),
    Cancelled,
}

#[derive(Default)]
struct Partial {
    info: Option<(Kind, [u8; 6], u8)>,
    name: Option<String>,
}

pub struct Pairing {
    state: State,
    deadline: Instant,
    found: BTreeMap<u16, Partial>,
}

impl Pairing {
    /// Opens the receiver's discovery for `timeout` (whole seconds, at most 255).
    pub fn start<T: Transport>(
        link: &mut Link<T>,
        timeout: Duration,
    ) -> Result<Pairing, HidppError> {
        let seconds = u8::try_from(timeout.as_secs().max(1)).unwrap_or(u8::MAX);
        link.write_register(RECEIVER_SLOT, DISCOVERY, [seconds, 0x01, 0x00])?;
        Ok(Pairing {
            state: State::Searching(Vec::new()),
            deadline: Instant::now() + timeout + Duration::from_secs(5),
            found: BTreeMap::new(),
        })
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Pairs the candidate with `address`, one of those found.
    pub fn pair<T: Transport>(
        &mut self,
        link: &mut Link<T>,
        address: [u8; 6],
    ) -> Result<(), HidppError> {
        let State::Searching(candidates) = &self.state else {
            return Err(HidppError::Malformed);
        };
        let Some(candidate) = candidates.iter().find(|c| c.address == address).cloned() else {
            return Err(HidppError::Malformed);
        };
        let entropy = if candidate.kind == Kind::Keyboard {
            20
        } else {
            10
        };
        let mut value = [0u8; PARAMS];
        value[0] = 0x01;
        value[2..8].copy_from_slice(&candidate.address);
        value[8] = candidate.authentication;
        value[9] = entropy;
        link.write_long_register(RECEIVER_SLOT, PAIRING, value)?;
        self.deadline = Instant::now() + Duration::from_secs(60);
        self.state = State::Pairing(candidate);
        Ok(())
    }

    /// Closes the discovery or the pairing in progress.
    pub fn cancel<T: Transport>(&mut self, link: &mut Link<T>) -> Result<(), HidppError> {
        let result = match self.state {
            State::Searching(_) => {
                link.write_register(RECEIVER_SLOT, DISCOVERY, [DISCOVERY_SECONDS, 0x02, 0x00])
            }
            State::Pairing(_) | State::Passkey(_) => {
                let mut value = [0u8; PARAMS];
                value[0] = 0x02;
                link.write_long_register(RECEIVER_SLOT, PAIRING, value)
            }
            _ => Ok(()),
        };
        self.state = State::Cancelled;
        result
    }

    /// Whether the exchange has ended.
    pub fn is_over(&self) -> bool {
        matches!(
            self.state,
            State::Done(_) | State::Failed(_) | State::Cancelled
        )
    }

    /// Fails an exchange past its deadline; `true` when the state changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        if !self.is_over() && now >= self.deadline {
            self.state = State::Failed(Failure::Timeout);
            return true;
        }
        false
    }

    /// Feeds one report from the receiver; `true` when the state changed.
    pub fn on_event(&mut self, event: &Event) -> bool {
        if self.is_over() {
            return false;
        }
        let raw = event.raw();
        if raw.len() < 5 {
            return false;
        }
        let (sub_id, address, data) = (raw[2], raw[3], &raw[4..]);
        match sub_id {
            DEVICE_FOUND => self.on_found(address, data),
            DISCOVERY_STATUS => {
                let error = data.first().copied().unwrap_or(0);
                if error != 0 {
                    self.fail(error);
                    true
                } else if address != 0 && matches!(self.state, State::Searching(_)) {
                    self.state = State::Failed(Failure::Closed);
                    true
                } else {
                    false
                }
            }
            PAIRING_STATUS => {
                let error = data.first().copied().unwrap_or(0);
                if error != 0 {
                    self.fail(error);
                    true
                } else if address == 0x02 {
                    match data.get(7) {
                        Some(&slot) if (1..=6).contains(&slot) => self.state = State::Done(slot),
                        _ => self.state = State::Failed(Failure::Closed),
                    }
                    true
                } else if address != 0 && !matches!(self.state, State::Searching(_)) {
                    self.state = State::Failed(Failure::Closed);
                    true
                } else {
                    false
                }
            }
            PASSKEY => self.on_passkey(data),
            _ => false,
        }
    }

    fn fail(&mut self, error: u8) {
        self.state = State::Failed(match error {
            1 => Failure::DeviceTimeout,
            other => Failure::Refused(other),
        });
    }

    fn on_found(&mut self, address: u8, data: &[u8]) -> bool {
        let State::Searching(candidates) = &mut self.state else {
            return false;
        };
        if data.len() < 2 {
            return false;
        }
        let counter = u16::from(address) | (u16::from(data[0]) << 8);
        if !self.found.contains_key(&counter) && self.found.len() >= CANDIDATES_MAX {
            return false;
        }
        let partial = self.found.entry(counter).or_default();
        match data[1] {
            0 if data.len() >= 15 => {
                let kind = match data[3] {
                    1 => Kind::Keyboard,
                    2 => Kind::Mouse,
                    _ => Kind::Other,
                };
                let mut addr = [0u8; 6];
                addr.copy_from_slice(&data[6..12]);
                partial.info = Some((kind, addr, data[14]));
            }
            1 if data.len() >= 3 => {
                let len = usize::from(data[2]).min(data.len() - 3);
                let name = String::from_utf8_lossy(&data[3..3 + len]);
                partial.name = Some(bounded::text(&name, bounded::NAME_MAX));
            }
            _ => return false,
        }
        let (Some((kind, address, authentication)), Some(name)) =
            (partial.info, partial.name.clone())
        else {
            return false;
        };
        if candidates.iter().any(|c| c.address == address) {
            return false;
        }
        candidates.push(Candidate {
            name,
            kind,
            address,
            authentication,
        });
        true
    }

    fn on_passkey(&mut self, data: &[u8]) -> bool {
        let candidate = match &self.state {
            State::Pairing(c) => c.clone(),
            _ => return false,
        };
        let Some(digits) = data.get(..6).and_then(|d| std::str::from_utf8(d).ok()) else {
            return false;
        };
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let passkey = if candidate.authentication & 0x01 != 0 {
            Passkey::Digits(digits.to_owned())
        } else {
            let number: u32 = digits.parse().unwrap_or(0);
            Passkey::Clicks(
                (0..10)
                    .rev()
                    .map(|bit| {
                        if number >> bit & 1 == 1 {
                            Side::Right
                        } else {
                            Side::Left
                        }
                    })
                    .collect(),
            )
        };
        self.state = State::Passkey(passkey);
        true
    }
}
