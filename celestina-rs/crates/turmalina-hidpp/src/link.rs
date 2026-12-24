//! The HID++ link: request/answer matching on a transport, with a bounded queue of other reports.
use crate::error::HidppError;
use crate::message::{
    self, Event, EVENT_QUEUE_MAX, PARAMS, REPORT_LONG, REPORT_SHORT, REQUEST_TIMEOUT,
};
use crate::transport::Transport;
use std::collections::VecDeque;
use std::time::Instant;

pub struct Link<T: Transport> {
    transport: T,
    events: VecDeque<Event>,
}

enum Matched {
    Answer(Vec<u8>),
    Unrelated,
}

impl<T: Transport> Link<T> {
    pub fn new(transport: T) -> Link<T> {
        Link {
            transport,
            events: VecDeque::new(),
        }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Sends one HID++ 2.0 request and returns the 16 answer bytes. Reports that are not its
    /// answer are queued as events. Fails with `Timeout` after `REQUEST_TIMEOUT` in all.
    pub fn call(
        &mut self,
        slot: u8,
        index: u8,
        function: u8,
        params: &[u8],
    ) -> Result<[u8; PARAMS], HidppError> {
        let req = message::request(slot, index, function, params)?;
        self.transport.send(&req)?;
        let answer = self.await_answer(|r| classify_call(&req, r))?;
        let mut out = [0u8; PARAMS];
        out.copy_from_slice(&answer[4..4 + PARAMS]);
        Ok(out)
    }

    /// Sends a request the device never answers (a host switch makes it leave).
    pub fn send_only(
        &mut self,
        slot: u8,
        index: u8,
        function: u8,
        params: &[u8],
    ) -> Result<(), HidppError> {
        let req = message::request(slot, index, function, params)?;
        self.transport.send(&req)
    }

    /// Writes a HID++ 1.0 register through a short report and waits for its acknowledgement.
    pub fn write_register(
        &mut self,
        slot: u8,
        register: u8,
        value: [u8; 3],
    ) -> Result<(), HidppError> {
        let req = message::register_write(slot, register, value);
        self.transport.send_short(&req)?;
        self.await_answer(|r| classify_register(&req, r))
            .map(|_| ())
    }

    /// Reports kept for the caller, oldest first.
    pub fn events(&self) -> &VecDeque<Event> {
        &self.events
    }

    pub fn drain_events(&mut self) -> Vec<Event> {
        self.events.drain(..).collect()
    }

    /// Writes a long register and waits for its acknowledgement.
    pub fn write_long_register(
        &mut self,
        slot: u8,
        register: u8,
        value: [u8; PARAMS],
    ) -> Result<(), HidppError> {
        let req = message::long_register_write(slot, register, value);
        self.transport.send(&req)?;
        self.await_answer(|r| classify_register(&req, r))
            .map(|_| ())
    }

    /// The next queued event, or one read from the transport within `timeout`.
    pub fn next_event(
        &mut self,
        timeout: std::time::Duration,
    ) -> Result<Option<Event>, HidppError> {
        if let Some(e) = self.events.pop_front() {
            return Ok(Some(e));
        }
        Ok(self
            .transport
            .recv(timeout)?
            .and_then(|r| Event::from_report(&r)))
    }

    fn push_event(&mut self, report: &[u8]) {
        if let Some(e) = Event::from_report(report) {
            if self.events.len() == EVENT_QUEUE_MAX {
                self.events.pop_front();
            }
            self.events.push_back(e);
        }
    }

    fn await_answer(
        &mut self,
        classify: impl Fn(&[u8]) -> Result<Matched, HidppError>,
    ) -> Result<Vec<u8>, HidppError> {
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(HidppError::Timeout);
            }
            let Some(report) = self.transport.recv(left)? else {
                return Err(HidppError::Timeout);
            };
            match classify(&report)? {
                Matched::Answer(a) => return Ok(a),
                Matched::Unrelated => self.push_event(&report),
            }
        }
    }
}

/// Error layouts: `[id, slot, 0x8F, index, fn|sw, code]` (1.0) and `[id, slot, 0xFF, index, fn|sw, code]` (2.0).
fn classify_call(req: &[u8; 20], r: &[u8]) -> Result<Matched, HidppError> {
    if r.len() < 6 || r[1] != req[1] || (r[0] != REPORT_LONG && r[0] != REPORT_SHORT) {
        return Ok(Matched::Unrelated);
    }
    if r[2] == 0x8F && r[3] == req[2] && r[4] == req[3] {
        return Err(HidppError::Hidpp10(r[5]));
    }
    if r[2] == 0xFF && r[3] == req[2] && r[4] == req[3] {
        return Err(HidppError::Hidpp20(r[5]));
    }
    if r[2] == req[2] && r[3] == req[3] {
        if r[0] != REPORT_LONG || r.len() < 4 + PARAMS {
            return Err(HidppError::Malformed);
        }
        return Ok(Matched::Answer(r.to_vec()));
    }
    Ok(Matched::Unrelated)
}

/// Register write: ack `[id, slot, 0x80, register, ..]`, error `[id, slot, 0x8F, 0x80, register, code]`.
fn classify_register(req: &[u8], r: &[u8]) -> Result<Matched, HidppError> {
    if r.len() < 6 || r[1] != req[1] || (r[0] != REPORT_LONG && r[0] != REPORT_SHORT) {
        return Ok(Matched::Unrelated);
    }
    if r[2] == 0x8F && r[3] == req[2] && r[4] == req[3] {
        return Err(HidppError::Hidpp10(r[5]));
    }
    if r[2] == req[2] && r[3] == req[3] {
        return Ok(Matched::Answer(r.to_vec()));
    }
    Ok(Matched::Unrelated)
}
