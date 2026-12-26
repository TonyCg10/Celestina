//! Fake network blocks: add, keep, revert, timeout, remove and resume over `net_rules`, with the
//! `cut` and `blocked` marks of `connections` and `destinations` and a clock tests can move.

use std::net::IpAddr;

use super::{real_now, rfc3339, FakeSource, FakeState};
use crate::client::{CallError, Link};
use crate::net::{
    parse_net, NetPendingItem, NetRequest, NetResult, NetRuleItem, NetRulesItem, RevertedItem,
    RuleDest, PENDING_KEY, RESUME_RULE, REVERTED_PREFIX,
};
use crate::proto::{
    Area, BlockWhy, ErrorCode, Item, NetDetail, ProtocolError, Reason, RefusalReason, ResultStatus,
    RevertWhy, RuleState,
};

const WINDOW_SECS: i64 = 60;
const KEPT_REVERTED: usize = 16;

/// The one change that waits for a keep.
#[derive(Clone)]
pub(super) struct Window {
    change: String,
    rule: String,
    deadline: i64,
}

fn service(code: ErrorCode, message: &str) -> CallError {
    CallError::Service(ProtocolError {
        code,
        message: message.to_owned(),
        supported_versions: Vec::new(),
        reason: None,
    })
}

fn refused(reason: RefusalReason) -> CallError {
    CallError::Service(ProtocolError {
        code: ErrorCode::Refused,
        message: "the rule was refused".to_owned(),
        supported_versions: Vec::new(),
        reason: Some(reason),
    })
}

/// Whether `rule` covers a destination with this name and these addresses.
fn covers(rule: &RuleDest, name: Option<&str>, addresses: &[String]) -> bool {
    match rule {
        RuleDest::Name {
            name: wanted,
            subdomains,
        } => name.is_some_and(|name| {
            name == wanted
                || (*subdomains
                    && name
                        .strip_suffix(wanted.as_str())
                        .is_some_and(|head| head.ends_with('.')))
        }),
        RuleDest::Addr { addr } => parse_net(addr).is_some_and(|net| {
            addresses
                .iter()
                .filter_map(|a| a.parse::<IpAddr>().ok())
                .any(|ip| in_net(net, ip))
        }),
    }
}

fn in_net((base, prefix): (IpAddr, u8), ip: IpAddr) -> bool {
    let differs =
        |a: u128, b: u128, width: u32| (a ^ b).checked_shr(width - u32::from(prefix)).unwrap_or(0);
    match (base, ip) {
        (IpAddr::V4(a), IpAddr::V4(b)) => {
            differs(u32::from(a).into(), u32::from(b).into(), 32) == 0
        }
        (IpAddr::V6(a), IpAddr::V6(b)) => differs(a.into(), b.into(), 128) == 0,
        _ => false,
    }
}

impl FakeSource {
    /// Stops the fake's clock at `unix_seconds` (the real clock runs until then). A window whose
    /// deadline is past is undone on the next read.
    pub fn set_now(&self, unix_seconds: i64) {
        let mut state = self.lock();
        state.clock = Some(unix_seconds);
        state.expire_window();
    }

    /// Stops the clock `seconds` later than it reads now.
    pub fn advance(&self, seconds: u32) {
        let now = self.lock().now();
        self.set_now(now.saturating_add(i64::from(seconds)));
    }

    /// The `net_rules` detail of `hello`: `Paused` waits for a resume.
    pub fn set_net_detail(&self, detail: Option<NetDetail>) {
        self.lock().net_detail = detail;
    }
}

impl FakeState {
    pub(super) fn now(&self) -> i64 {
        self.clock.unwrap_or_else(real_now)
    }

    pub(super) fn expire_window(&mut self) {
        if self
            .window
            .as_ref()
            .is_some_and(|window| self.now() >= window.deadline)
        {
            self.undo_window(RevertWhy::Timeout);
        }
    }

    /// One net request; `set_outcome` answers it once and changes nothing.
    pub(super) fn net(&mut self, request: &NetRequest) -> Result<NetResult, CallError> {
        match self.link {
            Link::Ready => {}
            Link::ReadOnly => return Err(CallError::ReadOnly),
            Link::Incompatible => return Err(CallError::Incompatible),
            link => return Err(CallError::Unreachable(link)),
        }
        self.expire_window();
        if let Some((status, reason)) = self.outcome.take() {
            return Err(injected(&status, reason.as_ref()));
        }
        match request {
            NetRequest::Add { app, dest } => self.add_rule(app, dest.as_ref()),
            NetRequest::Remove { id } => self.remove_rule(id),
            NetRequest::Keep { change } => {
                let rule = self.window_of(change)?;
                self.window = None;
                if let Some(Item::NetRules(NetRulesItem::Rule(item))) =
                    self.rules_mut().remove(&rule)
                {
                    let kept = NetRuleItem {
                        state: RuleState::Kept,
                        ..item
                    };
                    self.put_rule_item(NetRulesItem::Rule(kept));
                }
                self.rules_mut().remove(PENDING_KEY);
                self.touched();
                Ok(NetResult::default())
            }
            NetRequest::Revert { change } => {
                self.window_of(change)?;
                self.undo_window(RevertWhy::Reverted);
                Ok(NetResult::default())
            }
            NetRequest::Resume => {
                if self.window.is_some() {
                    return Err(service(ErrorCode::Busy, "a change window is open"));
                }
                if self.net_detail != Some(NetDetail::Paused) {
                    return Err(service(ErrorCode::InvalidRequest, "nothing is paused"));
                }
                self.net_detail = None;
                let change = self.open_window(RESUME_RULE);
                Ok(NetResult {
                    change: Some(change),
                    rule: None,
                })
            }
        }
    }

    fn window_of(&self, change: &str) -> Result<String, CallError> {
        self.window
            .as_ref()
            .filter(|window| window.change == change)
            .map(|window| window.rule.clone())
            .ok_or_else(|| {
                service(
                    ErrorCode::Unauthorized,
                    "this connection did not make that change",
                )
            })
    }

    fn rules_mut(&mut self) -> &mut std::collections::BTreeMap<String, Item> {
        &mut self.areas.entry(Area::NetRules).or_default().items
    }

    fn put_rule_item(&mut self, item: NetRulesItem) {
        self.rules_mut()
            .insert(item.key().to_owned(), Item::NetRules(item));
    }

    fn rules(&self) -> Vec<NetRuleItem> {
        let Some(store) = self.areas.get(&Area::NetRules) else {
            return Vec::new();
        };
        store
            .items
            .values()
            .filter_map(|item| match item {
                Item::NetRules(NetRulesItem::Rule(rule)) => Some(rule.clone()),
                _ => None,
            })
            .collect()
    }

    fn add_rule(&mut self, app: &str, dest: Option<&RuleDest>) -> Result<NetResult, CallError> {
        if self.window.is_some() {
            return Err(service(ErrorCode::Busy, "a change window is open"));
        }
        if app.starts_with("exe:") || app.starts_with("unknown") {
            return Err(refused(RefusalReason::UnblockableKind));
        }
        let connection = match self
            .areas
            .get(&Area::Connections)
            .and_then(|store| store.items.get(app))
        {
            Some(Item::Connection(item)) => Some(item.clone()),
            _ => None,
        };
        if let Some(connection) = connection.as_ref().filter(|c| !c.blockable) {
            return Err(refused(match connection.why {
                Some(BlockWhy::Exe) => RefusalReason::UnblockableKind,
                _ => RefusalReason::Protected,
            }));
        }
        if let Some(RuleDest::Addr { addr }) = dest {
            if parse_net(addr).is_some_and(|(ip, _)| ip.is_loopback()) {
                return Err(refused(RefusalReason::NeverDestination));
            }
        }
        let rules = self.rules();
        if rules
            .iter()
            .any(|r| r.app == app && r.dest.as_ref() == dest)
        {
            return Err(refused(RefusalReason::Duplicate));
        }
        // As Calisto's `next_id`: the highest live id plus one, so a freed id is given again.
        let number = rules
            .iter()
            .filter_map(|r| r.id.strip_prefix('n')?.parse::<u32>().ok())
            .max()
            .map_or(1, |n| n.saturating_add(1));
        let id = format!("n{number}");
        let addresses = dest.map_or(0, |dest| self.addresses_of(app, dest));
        let since = rfc3339(self.now());
        self.put_rule_item(NetRulesItem::Rule(NetRuleItem {
            key: id.clone(),
            id: id.clone(),
            app: app.to_owned(),
            dest: dest.cloned(),
            state: RuleState::Pending,
            since,
            hits: 0,
            addresses,
            cgroups: 1,
            hits_today: Some(0),
            name: connection.map(|c| c.app.name),
        }));
        let change = self.open_window(&id);
        Ok(NetResult {
            change: Some(change),
            rule: Some(id),
        })
    }

    fn addresses_of(&self, app: &str, dest: &RuleDest) -> u32 {
        let Some(store) = self.areas.get(&Area::Destinations) else {
            return 0;
        };
        let count = store
            .items
            .values()
            .filter_map(|item| match item {
                Item::Destination(d)
                    if d.app == app && covers(dest, d.name.as_deref(), &d.addresses) =>
                {
                    Some(d.addresses.len())
                }
                _ => None,
            })
            .sum::<usize>();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    fn open_window(&mut self, rule: &str) -> String {
        self.changes_made += 1;
        let change = format!("{:032x}", self.changes_made);
        let deadline = self.now().saturating_add(WINDOW_SECS);
        self.window = Some(Window {
            change: change.clone(),
            rule: rule.to_owned(),
            deadline,
        });
        self.put_rule_item(NetRulesItem::Pending(NetPendingItem {
            key: PENDING_KEY.to_owned(),
            change_rule: rule.to_owned(),
            deadline: rfc3339(deadline),
        }));
        self.touched();
        change
    }

    /// The window ends without a keep: the new rule goes, or the resumed rules pause again.
    fn undo_window(&mut self, why: RevertWhy) {
        let Some(window) = self.window.take() else {
            return;
        };
        self.rules_mut().remove(PENDING_KEY);
        if window.rule == RESUME_RULE {
            self.net_detail = Some(NetDetail::Paused);
        } else if let Some(Item::NetRules(NetRulesItem::Rule(rule))) =
            self.rules_mut().remove(&window.rule)
        {
            self.remember_reverted(&window.change, rule, why);
        }
        self.touched();
    }

    fn remember_reverted(&mut self, change: &str, rule: NetRuleItem, why: RevertWhy) {
        let key = format!("{REVERTED_PREFIX}{change}");
        let at = rfc3339(self.now());
        self.put_rule_item(NetRulesItem::Reverted(RevertedItem {
            key,
            rule: rule.id,
            app: rule.app,
            dest: rule.dest,
            why,
            at,
            name: rule.name,
        }));
        let mut undone: Vec<(String, String)> = self
            .rules_mut()
            .values()
            .filter_map(|item| match item {
                Item::NetRules(NetRulesItem::Reverted(r)) => Some((r.at.clone(), r.key.clone())),
                _ => None,
            })
            .collect();
        undone.sort();
        let extra = undone.len().saturating_sub(KEPT_REVERTED);
        for (_, key) in undone.into_iter().take(extra) {
            self.rules_mut().remove(&key);
        }
    }

    fn remove_rule(&mut self, id: &str) -> Result<NetResult, CallError> {
        if self.window.as_ref().is_some_and(|w| w.rule == id) {
            self.undo_window(RevertWhy::Reverted);
        } else if self.rules_mut().remove(id).is_none() {
            return Err(service(ErrorCode::InvalidRequest, "no such rule"));
        } else {
            self.touched();
        }
        Ok(NetResult::default())
    }

    /// Bumps the revision and recomputes what the rules mark in the other areas.
    fn touched(&mut self) {
        if let Some(store) = self.areas.get_mut(&Area::NetRules) {
            store.revision += 1;
        }
        let rules = self.rules();
        if let Some(store) = self.areas.get_mut(&Area::Connections) {
            for item in store.items.values_mut() {
                if let Item::Connection(c) = item {
                    c.cut = rules
                        .iter()
                        .find(|r| r.app == c.key && r.dest.is_none())
                        .map(|r| r.id.clone());
                }
            }
            store.revision += 1;
        }
        if let Some(store) = self.areas.get_mut(&Area::Destinations) {
            for item in store.items.values_mut() {
                if let Item::Destination(d) = item {
                    d.blocked = rules
                        .iter()
                        .find(|r| {
                            r.app == d.app
                                && r.dest.as_ref().is_some_and(|dest| {
                                    covers(dest, d.name.as_deref(), &d.addresses)
                                })
                        })
                        .map(|r| r.id.clone());
                }
            }
            store.revision += 1;
        }
    }
}

/// The error `set_outcome` stands for on a net request.
fn injected(status: &ResultStatus, reason: Option<&Reason>) -> CallError {
    match status {
        ResultStatus::Denied => service(ErrorCode::Unauthorized, "polkit refused the request"),
        ResultStatus::NoAgent => {
            service(ErrorCode::Unauthorized, "there is no authorization agent")
        }
        ResultStatus::Refused => refused(RefusalReason::from_word(
            reason.map_or("protected", Reason::as_str),
        )),
        _ => service(ErrorCode::Unavailable, "calistod is not running"),
    }
}
