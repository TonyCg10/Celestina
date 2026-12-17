//! `telephony` (capability 12): what the phone is doing with a call, the
//! three things the desktop may do about it, the call log, and dialling.
//!
//! The log and dial kinds (3..=6) ride on this same capability: a session
//! uses telephony only when both hellos offer it, and an older phone drops
//! kinds it does not know. `CallAction` stays three `Copy` verbs; dialling
//! carries a number, so it is its own kind ([`CallDial`]).

use crate::bound::{self, MAX_IDENT, MAX_LIST};
use crate::codec::{self, count, required, Map};
use crate::error::DecodeError;

/// Where a call is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallState {
    Ringing,
    Answered,
    Missed,
    Ended,
}

/// Phone → desktop: a call changed state. Kind 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallEvent {
    pub state: CallState,
    /// The number as the phone has it, at most [`MAX_IDENT`] bytes.
    pub number: String,
    /// The contact name the phone resolved, when it could.
    pub name: Option<String>,
    pub timestamp_ms: u64,
}

/// What the desktop may do about a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallAction {
    Mute,
    Answer,
    HangUp,
}

/// Desktop → phone: do this. Kind 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallCommand {
    pub action: CallAction,
}

/// How a log entry's call went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    In,
    Out,
    Missed,
    Rejected,
}

/// One call in the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallEntry {
    /// At most [`MAX_IDENT`] bytes.
    pub number: String,
    pub name: Option<String>,
    pub kind: CallKind,
    pub start_ms: u64,
    pub duration_s: u32,
}

/// Desktop → phone: the calls that started after `since_ms` (0 for all). Kind 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallLogRequest {
    pub since_ms: u64,
}

/// Phone → desktop: the call log, newest first, at most [`MAX_LIST`]. Kind 4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallLog {
    pub entries: Vec<CallEntry>,
}

/// Desktop → phone: dial this number. Kind 5.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallDial {
    pub number: String,
}

/// Phone → desktop: a dial or log request failed. Kind 6.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallError {
    /// The phone's words, at most [`MAX_IDENT`] bytes.
    pub reason: String,
}

impl CallKind {
    fn to_wire(self) -> u8 {
        match self {
            Self::In => 0,
            Self::Out => 1,
            Self::Missed => 2,
            Self::Rejected => 3,
        }
    }

    fn from_wire(v: u8) -> Result<Self, DecodeError> {
        Ok(match v {
            0 => Self::In,
            1 => Self::Out,
            2 => Self::Missed,
            3 => Self::Rejected,
            _ => return Err(DecodeError::OutOfRange("kind")),
        })
    }
}

impl CallState {
    fn to_wire(self) -> u8 {
        match self {
            Self::Ringing => 0,
            Self::Answered => 1,
            Self::Missed => 2,
            Self::Ended => 3,
        }
    }

    fn from_wire(v: u8) -> Result<Self, DecodeError> {
        Ok(match v {
            0 => Self::Ringing,
            1 => Self::Answered,
            2 => Self::Missed,
            3 => Self::Ended,
            _ => return Err(DecodeError::OutOfRange("state")),
        })
    }
}

impl CallAction {
    fn to_wire(self) -> u8 {
        match self {
            Self::Mute => 0,
            Self::Answer => 1,
            Self::HangUp => 2,
        }
    }

    fn from_wire(v: u8) -> Result<Self, DecodeError> {
        Ok(match v {
            0 => Self::Mute,
            1 => Self::Answer,
            2 => Self::HangUp,
            _ => return Err(DecodeError::OutOfRange("action")),
        })
    }
}

impl CallEvent {
    pub const KIND: u16 = 1;

    pub fn encode(&self) -> Vec<u8> {
        let mut m = Map::new(count(3, &[self.name.is_some()]))
            .u8(0, self.state.to_wire())
            .text(1, &self.number);
        if let Some(n) = &self.name {
            m = m.text(2, n);
        }
        m.u64(3, self.timestamp_ms).finish()
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let (mut state, mut number, mut name, mut ts) = (None, None, None, None);
        codec::read(body, "call", |k, d| {
            match k {
                0 => state = Some(CallState::from_wire(bound::u8(d, "state")?)?),
                1 => number = Some(bound::text(d, "number", MAX_IDENT)?),
                2 => name = Some(bound::text(d, "name", MAX_IDENT)?),
                3 => ts = Some(bound::u64(d, "timestamp_ms")?),
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        Ok(Self {
            state: required(state, "state")?,
            number: required(number, "number")?,
            name,
            timestamp_ms: required(ts, "timestamp_ms")?,
        })
    }
}

impl CallCommand {
    pub const KIND: u16 = 2;

    pub fn encode(&self) -> Vec<u8> {
        Map::new(1).u8(0, self.action.to_wire()).finish()
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let mut action = None;
        codec::read(body, "call command", |k, d| {
            match k {
                0 => action = Some(CallAction::from_wire(bound::u8(d, "action")?)?),
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        Ok(Self {
            action: required(action, "action")?,
        })
    }
}

fn encode_entry(e: &CallEntry) -> Vec<u8> {
    let mut m = Map::new(count(4, &[e.name.is_some()]))
        .text(0, &e.number)
        .u8(1, e.kind.to_wire())
        .u64(2, e.start_ms)
        .u32(3, e.duration_s);
    if let Some(n) = &e.name {
        m = m.text(4, n);
    }
    m.finish()
}

fn decode_entry(d: &mut minicbor::Decoder<'_>) -> Result<CallEntry, DecodeError> {
    let (mut number, mut kind, mut start, mut dur, mut name) = (None, None, None, None, None);
    codec::read_map(d, "call entry", |k, d| {
        match k {
            0 => number = Some(bound::text(d, "number", MAX_IDENT)?),
            1 => kind = Some(CallKind::from_wire(bound::u8(d, "kind")?)?),
            2 => start = Some(bound::u64(d, "start_ms")?),
            3 => dur = Some(bound::u32(d, "duration_s")?),
            4 => name = Some(bound::text(d, "name", MAX_IDENT)?),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok(CallEntry {
        number: required(number, "number")?,
        name,
        kind: required(kind, "kind")?,
        start_ms: required(start, "start_ms")?,
        duration_s: dur.unwrap_or(0),
    })
}

impl CallLogRequest {
    pub const KIND: u16 = 3;

    pub fn encode(&self) -> Vec<u8> {
        Map::new(1).u64(0, self.since_ms).finish()
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let mut since = None;
        codec::read(body, "call log request", |k, d| {
            match k {
                0 => since = Some(bound::u64(d, "since_ms")?),
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        Ok(Self {
            since_ms: required(since, "since_ms")?,
        })
    }
}

impl CallLog {
    pub const KIND: u16 = 4;

    pub fn encode(&self) -> Vec<u8> {
        let mut m = Map::new(1).list(0, self.entries.len());
        for e in &self.entries {
            m = m.item(&encode_entry(e));
        }
        m.finish()
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let mut list = None;
        codec::read(body, "call log", |k, d| {
            match k {
                0 => list = Some(codec::read_list(d, "entries", MAX_LIST, decode_entry)?),
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        Ok(Self {
            entries: required(list, "entries")?,
        })
    }
}

impl CallDial {
    pub const KIND: u16 = 5;

    pub fn encode(&self) -> Vec<u8> {
        Map::new(1).text(0, &self.number).finish()
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let mut number = None;
        codec::read(body, "dial", |k, d| {
            match k {
                0 => number = Some(bound::text(d, "number", MAX_IDENT)?),
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        Ok(Self {
            number: required(number, "number")?,
        })
    }
}

impl CallError {
    pub const KIND: u16 = 6;

    pub fn encode(&self) -> Vec<u8> {
        Map::new(1).text(0, &self.reason).finish()
    }

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let mut reason = None;
        codec::read(body, "call error", |k, d| {
            match k {
                0 => reason = Some(bound::text(d, "reason", MAX_IDENT)?),
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        Ok(Self {
            reason: required(reason, "reason")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::testing::{hex, unhex};

    const VECTOR: &str = "a40000016c2b33343630303030303030300263416e61031b000001a0845c4063";

    #[test]
    fn golden_vector_round_trips() {
        let e = CallEvent {
            state: CallState::Ringing,
            number: "+34600000000".into(),
            name: Some("Ana".into()),
            timestamp_ms: 1_788_927_033_443,
        };
        assert_eq!(hex(&e.encode()), VECTOR);
        assert_eq!(CallEvent::decode(&unhex(VECTOR)).unwrap(), e);
        let anon = CallEvent { name: None, ..e };
        assert_eq!(CallEvent::decode(&anon.encode()).unwrap(), anon);
        let c = CallCommand {
            action: CallAction::HangUp,
        };
        assert_eq!(hex(&c.encode()), "a10002");
        assert_eq!(CallCommand::decode(&c.encode()).unwrap(), c);
    }

    #[test]
    fn unknown_states_and_actions_are_refused() {
        assert_eq!(
            CallCommand::decode(&Map::new(1).u8(0, 3).finish()),
            Err(DecodeError::OutOfRange("action"))
        );
        assert_eq!(
            CallEvent::decode(&Map::new(3).u8(0, 4).text(1, "1").u64(3, 1).finish()),
            Err(DecodeError::OutOfRange("state"))
        );
    }

    #[test]
    fn call_log_dial_and_error_round_trip() {
        let log = CallLog {
            entries: vec![
                CallEntry {
                    number: "+34600000000".into(),
                    name: Some("Ana".into()),
                    kind: CallKind::Missed,
                    start_ms: 1_788_927_033_443,
                    duration_s: 0,
                },
                CallEntry {
                    number: "912345678".into(),
                    name: None,
                    kind: CallKind::Out,
                    start_ms: 5,
                    duration_s: 61,
                },
            ],
        };
        assert_eq!(CallLog::decode(&log.encode()).unwrap(), log);
        let req = CallLogRequest { since_ms: 99 };
        assert_eq!(CallLogRequest::decode(&req.encode()).unwrap(), req);
        let dial = CallDial {
            number: "+34 600-000-000".into(),
        };
        assert_eq!(CallDial::decode(&dial.encode()).unwrap(), dial);
        let err = CallError {
            reason: "sin permiso".into(),
        };
        assert_eq!(CallError::decode(&err.encode()).unwrap(), err);
    }

    #[test]
    fn call_log_is_bounded_and_kinds_checked() {
        let entry = CallEntry {
            number: "1".into(),
            name: None,
            kind: CallKind::In,
            start_ms: 1,
            duration_s: 1,
        };
        let too_many = CallLog {
            entries: vec![entry; MAX_LIST + 1],
        };
        assert!(CallLog::decode(&too_many.encode()).is_err());
        let long = CallDial {
            number: "1".repeat(MAX_IDENT + 1),
        };
        assert!(CallDial::decode(&long.encode()).is_err());
        let bad = Map::new(1)
            .list(0, 1)
            .item(&Map::new(3).text(0, "1").u8(1, 4).u64(2, 1).finish())
            .finish();
        assert_eq!(CallLog::decode(&bad), Err(DecodeError::OutOfRange("kind")));
    }
}
