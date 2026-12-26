//! Network blocks (protocol 6): the `net_rules` items, the five net requests with their bounds, and
//! the connection held for each change so that only it keeps or reverts.

use std::net::IpAddr;
use std::sync::{MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::{call_timeout, exchange, CallError, Client};
use crate::proto::{ErrorCode, Message, Request, RevertWhy, RuleState};
use crate::socket::Wire;

/// The first protocol version with network rules.
pub(crate) const NET_VERSION: u32 = 6;
/// The session closes a net connection after this long without a request.
pub(crate) const NET_IDLE: Duration = Duration::from_secs(90);

const MAX_APP_UNITS: usize = 512;
const MAX_NAME_BYTES: usize = 253;
const MAX_ADDR_BYTES: usize = 64;
const MAX_ID_DIGITS: usize = 20;
const CHANGE_LEN: usize = 32;

/// What a rule matches besides the application; `None` where one is expected is its whole network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RuleDest {
    Name {
        name: String,
        subdomains: bool,
    },
    /// An address or a CIDR.
    Addr {
        addr: String,
    },
}

/// One rule (key = id, `n<k>`). `hits_today` and `name` come from `calisto-session` only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetRuleItem {
    pub key: String,
    pub id: String,
    /// A `connections` key.
    pub app: String,
    pub dest: Option<RuleDest>,
    pub state: RuleState,
    /// RFC 3339 UTC.
    pub since: String,
    pub hits: u64,
    pub addresses: u32,
    pub cgroups: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hits_today: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Key `pending`: present while a change window runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetPendingItem {
    pub key: String,
    /// The rule the window is about, or [`RESUME_RULE`].
    pub change_rule: String,
    /// RFC 3339 UTC, absolute.
    pub deadline: String,
}

/// A change that ended without a keep (key `reverted:<...>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevertedItem {
    pub key: String,
    pub rule: String,
    pub app: String,
    pub dest: Option<RuleDest>,
    pub why: RevertWhy,
    /// RFC 3339 UTC.
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `change_rule` of the window a `net_resume` opens.
pub const RESUME_RULE: &str = "resume";
pub const PENDING_KEY: &str = "pending";
pub const REVERTED_PREFIX: &str = "reverted:";

/// An item of the `net_rules` area, told apart by its key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetRulesItem {
    Rule(NetRuleItem),
    Pending(NetPendingItem),
    Reverted(RevertedItem),
}

impl NetRulesItem {
    pub(crate) fn decode(value: Value) -> Result<NetRulesItem, serde_json::Error> {
        let key = value.get("key").and_then(Value::as_str).unwrap_or_default();
        Ok(if key == PENDING_KEY {
            NetRulesItem::Pending(serde_json::from_value(value)?)
        } else if key.starts_with(REVERTED_PREFIX) {
            NetRulesItem::Reverted(serde_json::from_value(value)?)
        } else {
            NetRulesItem::Rule(serde_json::from_value(value)?)
        })
    }

    #[must_use]
    pub fn key(&self) -> &str {
        match self {
            NetRulesItem::Rule(i) => &i.key,
            NetRulesItem::Pending(i) => &i.key,
            NetRulesItem::Reverted(i) => &i.key,
        }
    }

    pub(crate) fn to_value(&self) -> Result<Value, serde_json::Error> {
        match self {
            NetRulesItem::Rule(i) => serde_json::to_value(i),
            NetRulesItem::Pending(i) => serde_json::to_value(i),
            NetRulesItem::Reverted(i) => serde_json::to_value(i),
        }
    }
}

/// One net request of PROTOCOL-V6 section 3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetRequest {
    /// `dest: None` blocks the whole network of `app`. Opens a window.
    Add {
        app: String,
        dest: Option<RuleDest>,
    },
    Remove {
        id: String,
    },
    Keep {
        change: String,
    },
    Revert {
        change: String,
    },
    /// Applies the paused rules again. Opens a window.
    Resume,
}

impl NetRequest {
    #[must_use]
    pub fn request(&self) -> Request {
        match self.clone() {
            NetRequest::Add { app, dest } => Request::NetRuleAdd { app, dest },
            NetRequest::Remove { id } => Request::NetRuleRemove { id },
            NetRequest::Keep { change } => Request::NetKeep { change },
            NetRequest::Revert { change } => Request::NetRevert { change },
            NetRequest::Resume => Request::NetResume,
        }
    }
}

/// A `net_result`: `add` sets both fields, `resume` only `change`, the rest neither.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetResult {
    pub change: Option<String>,
    pub rule: Option<String>,
}

/// The address and prefix length of `text`, an address or a CIDR.
pub(crate) fn parse_net(text: &str) -> Option<(IpAddr, u8)> {
    let (address, prefix) = match text.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (text, None),
    };
    let address: IpAddr = address.parse().ok()?;
    let width = if address.is_ipv4() { 32 } else { 128 };
    let prefix = match prefix {
        Some(prefix) => prefix.parse::<u8>().ok().filter(|p| *p <= width)?,
        None => width,
    };
    Some((address, prefix))
}

/// Reads what a person typed as a destination: an address or CIDR is `{addr}`, anything else
/// `{name}` (Calisto decides whether the name is one). `subdomains` applies to a name only.
#[must_use]
pub fn classify_destination(text: &str, subdomains: bool) -> RuleDest {
    let text = text.trim();
    if parse_net(text).is_some() {
        RuleDest::Addr {
            addr: text.to_owned(),
        }
    } else {
        RuleDest::Name {
            name: text.to_owned(),
            subdomains,
        }
    }
}

/// The bounds of PROTOCOL-V6 section 3, checked before anything is sent; shared with the fake.
pub(crate) fn check_net(request: &NetRequest) -> Result<(), CallError> {
    match request {
        NetRequest::Add { app, dest } => {
            let units = app.encode_utf16().take(MAX_APP_UNITS + 1).count();
            if !(1..=MAX_APP_UNITS).contains(&units) || app.chars().any(char::is_control) {
                return Err(CallError::Invalid(
                    "an application key is 1 to 512 characters with no control characters",
                ));
            }
            match dest {
                Some(RuleDest::Name { name, .. })
                    if !(1..=MAX_NAME_BYTES).contains(&name.len()) =>
                {
                    Err(CallError::Invalid("a destination name is 1 to 253 bytes"))
                }
                Some(RuleDest::Addr { addr }) if !(1..=MAX_ADDR_BYTES).contains(&addr.len()) => {
                    Err(CallError::Invalid("a destination address is 1 to 64 bytes"))
                }
                _ => Ok(()),
            }
        }
        NetRequest::Remove { id } => {
            let digits = id.strip_prefix('n').unwrap_or_default();
            if (1..=MAX_ID_DIGITS).contains(&digits.len())
                && digits.bytes().all(|b| b.is_ascii_digit())
            {
                Ok(())
            } else {
                Err(CallError::Invalid("not a rule id (n<digits>)"))
            }
        }
        NetRequest::Keep { change } | NetRequest::Revert { change } => {
            if change.len() == CHANGE_LEN
                && change
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            {
                Ok(())
            } else {
                Err(CallError::Invalid(
                    "not a change id (32 lowercase hex digits)",
                ))
            }
        }
        NetRequest::Resume => Ok(()),
    }
}

/// The connection that got a change id: the session takes its keep or revert from no other.
pub(crate) struct Held {
    change: String,
    rule: Option<String>,
    version: u32,
    wire: Wire,
    since: Instant,
}

impl Client {
    fn held(&self) -> MutexGuard<'_, Vec<Held>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One blocking net request (protocol 6); never resent. Call it from a worker: it may wait on
    /// the password prompt. The connection of an `Add` or `Resume` stays open for its keep or
    /// revert until then, the removal of its rule, or 90 s.
    ///
    /// # Errors
    /// [`CallError`] when no result came back; [`CallError::ChangeLost`] for a keep or revert of
    /// a change whose connection this client no longer holds.
    pub fn net(&self, request: &NetRequest) -> Result<NetResult, CallError> {
        check_net(request)?;
        self.held()
            .retain(|held| held.since.elapsed() < self.net_idle);
        match request {
            NetRequest::Keep { change } | NetRequest::Revert { change } => {
                self.net_on_held(change, &request.request())
            }
            _ => self.net_on_new(request),
        }
    }

    fn net_on_new(&self, request: &NetRequest) -> Result<NetResult, CallError> {
        let (message, wire, version) = self.call(&request.request())?;
        let Message::NetResult { change, rule } = message else {
            return Err(CallError::Unexpected);
        };
        match (request, &change) {
            (NetRequest::Remove { id }, _) => {
                self.held().retain(|held| held.rule.as_ref() != Some(id));
            }
            (_, Some(change)) => self.held().push(Held {
                change: change.clone(),
                rule: rule.clone(),
                version,
                wire,
                since: Instant::now(),
            }),
            _ => {}
        }
        Ok(NetResult { change, rule })
    }

    /// The held entry is taken out while in use, so no lock is held during IO.
    fn net_on_held(&self, change: &str, request: &Request) -> Result<NetResult, CallError> {
        let mut held = {
            let mut list = self.held();
            let index = list
                .iter()
                .position(|held| held.change == change)
                .ok_or(CallError::ChangeLost)?;
            list.remove(index)
        };
        held.wire
            .set_timeout(call_timeout(request))
            .map_err(CallError::Write)?;
        match exchange(&mut held.wire, held.version, request)? {
            Message::NetResult { change, rule } => Ok(NetResult { change, rule }),
            Message::Error(error) => {
                // After these two the session takes nothing more from this connection.
                if !matches!(
                    error.code,
                    ErrorCode::Unauthorized | ErrorCode::InvalidRequest
                ) {
                    self.held().push(held);
                }
                Err(CallError::Service(error))
            }
            _ => Err(CallError::Unexpected),
        }
    }
}
