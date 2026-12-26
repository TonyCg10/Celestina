//! Network blocks (Calisto F7): the 60 s window a change opens, the change this window holds, the
//! call in flight, and how Calisto's `net_rules` area says a window ended.

mod calls;
pub mod dialog;
pub mod editor;
pub mod page;
mod window;

#[cfg(test)]
mod page_tests;
#[cfg(test)]
mod tests;

use std::{thread, time::Duration};

use calisto_client::{
    Area, AreaState, AreaView, Item, Link, NetDetail, NetPendingItem, NetRuleItem, NetRulesItem,
    RevertWhy, RevertedItem, RuleDest, RuleState, NEEDS_NEWER, RESUME_RULE,
};

pub use calls::{Ask, Job, Outcome, UNDO};
pub use window::{keep_key, undo_key, Bar, Control};

use calls::Inflight;

use crate::{
    app::Message,
    clock::parse_iso,
    copy::blocks as words,
    source::{self, Env},
    widgets::visible,
};

/// How long a window lasts (Calisto's), for the ring's share.
const WINDOW_SECS: u32 = 60;

/// The change whose keep and revert only this window's connection may send.
#[derive(Debug)]
struct Held {
    change: String,
    /// The `change_rule` of its window.
    rule: String,
}

/// The window last seen in the area, to tell how it ended once it is gone.
#[derive(Debug)]
struct Watched {
    rule: String,
    /// Seconds since the epoch.
    deadline: i64,
    /// The deadline as Calisto wrote it.
    stamp: String,
}

/// A window this one ended: its rule, and its deadline when it was watched.
#[derive(Debug)]
struct Ended {
    rule: String,
    stamp: Option<String>,
}

impl Ended {
    fn is(&self, rule: &str, stamp: &str) -> bool {
        self.rule == rule && self.stamp.as_deref().is_none_or(|s| s == stamp)
    }
}

impl Watched {
    /// The same window: a freed rule id can open a new one, told apart by its deadline.
    fn is(&self, pending: &NetPendingItem) -> bool {
        pending.change_rule == self.rule && pending.deadline == self.stamp
    }
}

/// What the whole window knows about network blocks.
#[derive(Debug, Default)]
pub struct Blocks {
    held: Option<Held>,
    watched: Option<Watched>,
    inflight: Option<Inflight>,
    /// The window this one ended itself, until the area drops it: told already.
    ended_here: Option<Ended>,
    /// What the notice of a removal asks for again on «Deshacer».
    removed: Option<(String, Option<RuleDest>)>,
    next_tag: u64,
    /// A worker is sleeping out the current second.
    ticking: bool,
}

/// The `net_rules` area only while it can be read: a lost link empties it, which ends nothing.
fn rules_area(env: &Env) -> Option<AreaView> {
    Some(env.source.area(Area::NetRules)).filter(|view| view.state == AreaState::Ready)
}

fn net_items(view: &AreaView) -> impl Iterator<Item = &NetRulesItem> {
    view.items.iter().filter_map(|item| match item {
        Item::NetRules(item) => Some(item),
        _ => None,
    })
}

fn pending_of(view: &AreaView) -> Option<&NetPendingItem> {
    net_items(view).find_map(|item| match item {
        NetRulesItem::Pending(pending) => Some(pending),
        _ => None,
    })
}

fn rule_of<'a>(view: &'a AreaView, id: &str) -> Option<&'a NetRuleItem> {
    net_items(view).find_map(|item| match item {
        NetRulesItem::Rule(rule) if rule.id == id => Some(rule),
        _ => None,
    })
}

/// The newest undone change of the window `gone`: Calisto gives a freed rule id to the next rule,
/// so the session's last 16 may hold several for one id; one that ended before `gone` opened is
/// another window's. Same-format RFC 3339 stamps sort as text.
fn reverted_of<'a>(view: &'a AreaView, gone: &Watched) -> Option<&'a RevertedItem> {
    let opened = gone.deadline.saturating_sub(i64::from(WINDOW_SECS) + 1);
    net_items(view)
        .filter_map(|item| match item {
            NetRulesItem::Reverted(reverted) if reverted.rule == gone.rule => Some(reverted),
            _ => None,
        })
        .filter(|reverted| parse_iso(&reverted.at).is_none_or(|at| at >= opened))
        .max_by(|a, b| a.at.cmp(&b.at))
}

/// The running window, when there is one.
pub(crate) fn pending(env: &Env) -> Option<NetPendingItem> {
    pending_of(&rules_area(env)?).cloned()
}

/// The rule `id`, kept or pending.
pub(crate) fn rule(env: &Env, id: &str) -> Option<NetRuleItem> {
    rule_of(&rules_area(env)?, id).cloned()
}

/// Every rule, kept or pending; none while the area cannot be read.
pub(crate) fn rules(env: &Env) -> Vec<NetRuleItem> {
    rules_area(env).map_or_else(Vec::new, |view| {
        net_items(&view)
            .filter_map(|item| match item {
                NetRulesItem::Rule(rule) => Some(rule.clone()),
                _ => None,
            })
            .collect()
    })
}

/// The changes that ended without a keep, newest first.
pub(crate) fn reverted(env: &Env) -> Vec<RevertedItem> {
    let mut found: Vec<RevertedItem> = rules_area(env).map_or_else(Vec::new, |view| {
        net_items(&view)
            .filter_map(|item| match item {
                NetRulesItem::Reverted(reverted) => Some(reverted.clone()),
                _ => None,
            })
            .collect()
    });
    found.sort_by(|a, b| b.at.cmp(&a.at));
    found
}

/// Whether Calisto takes a removal now.
pub(crate) fn removable(env: &Env) -> bool {
    env.source.link() == Link::Ready && rules_area(env).is_some()
}

/// Why nothing can be blocked now; `None` when it can.
pub(crate) fn stopped(env: &Env) -> Option<&'static str> {
    if env.source.link() != Link::Ready {
        return Some(words::READ_ONLY);
    }
    let view = env.source.area(Area::NetRules);
    let reason = view.reason.as_deref().unwrap_or_default();
    Some(match view.state {
        AreaState::Ready => match env.source.net_detail()? {
            NetDetail::Paused => words::PAUSED,
            NetDetail::BadFile => words::BAD_FILE,
            NetDetail::Other(_) => return None,
        },
        AreaState::Disabled => words::SWITCHED_OFF,
        AreaState::Starting => words::LOADING,
        _ if reason == NEEDS_NEWER => words::OLD_CALISTO,
        _ if reason.contains("CAP_NET_ADMIN") => words::NO_PERMISSION,
        _ if reason.ends_with("is disabled") => words::SWITCHED_OFF,
        _ => words::DOWN,
    })
}

/// What `dest` is called; `None` is the whole network.
pub(crate) fn dest_text(dest: Option<&RuleDest>) -> Option<String> {
    dest.map(|dest| match dest {
        RuleDest::Name { name, .. } => visible(name),
        RuleDest::Addr { addr } => visible(addr),
    })
}

/// What application `key` is called: the rule's word, else the connection's, else the key.
pub(crate) fn app_name(env: &Env, key: &str, of_rule: Option<&str>) -> String {
    if let Some(name) = of_rule.filter(|name| !name.is_empty()) {
        return visible(name);
    }
    let area = env.source.area(Area::Connections);
    let found = source::connections(&area)
        .into_iter()
        .find(|item| item.key == key)
        .and_then(|item| {
            [&item.app.name, &item.app.id]
                .into_iter()
                .find(|name| !name.is_empty())
        });
    visible(found.map_or(key, String::as_str))
}

impl Blocks {
    pub fn new() -> Blocks {
        Blocks::default()
    }

    /// A call is in flight or a window runs: Calisto takes no other block now.
    pub fn busy(&self, env: &Env) -> bool {
        self.inflight.is_some() || pending(env).is_some()
    }

    /// What the floating bar shows now.
    pub fn bar(&self, env: &Env) -> Option<Bar> {
        let waiting = self
            .inflight
            .as_ref()
            .is_some_and(Inflight::asks_password)
            .then_some(Bar::Waiting);
        let Some(view) = rules_area(env) else {
            return waiting;
        };
        // A window this one ended stays in the area until Calisto's change arrives.
        let Some(pending) = pending_of(&view).filter(|p| {
            !self
                .ended_here
                .as_ref()
                .is_some_and(|ended| ended.is(&p.change_rule, &p.deadline))
        }) else {
            return waiting;
        };
        let resume = pending.change_rule == RESUME_RULE;
        let rule = rule_of(&view, &pending.change_rule);
        // The area may announce our own window before the worker brings its change id, and a
        // removal of the running window waits on the password like an add.
        if self.inflight.as_ref().is_some_and(|call| {
            call.opens(rule, resume)
                || (call.asks_password() && call.takes_back(&pending.change_rule))
        }) {
            return waiting;
        }
        let held = self
            .held
            .as_ref()
            .is_some_and(|held| held.rule == pending.change_rule);
        let left = parse_iso(&pending.deadline)
            .map_or(0, |deadline| deadline.saturating_sub(env.now()))
            .clamp(0, i64::from(WINDOW_SECS));
        let control = if held {
            Control::Held
        } else {
            Control::Elsewhere {
                rule: (!resume).then(|| pending.change_rule.clone()),
            }
        };
        Some(Bar::Open {
            app: (!resume).then(|| {
                rule.map_or_else(
                    || pending.change_rule.clone(),
                    |rule| app_name(env, &rule.app, rule.name.as_deref()),
                )
            }),
            dest: rule.and_then(|rule| dest_text(rule.dest.as_ref())),
            left: u32::try_from(left).unwrap_or(0),
            share: left as f32 / WINDOW_SECS as f32,
            control,
        })
    }

    /// Reads the area again: says how a window that is gone ended, and remembers the one that runs.
    pub(crate) fn sync(&mut self, env: &Env) -> Option<Outcome> {
        let view = rules_area(env)?;
        let pending = pending_of(&view);
        let gone = self
            .watched
            .take_if(|watched| pending.is_none_or(|p| !watched.is(p)));
        let told = gone.and_then(|watched| self.ended(env, &view, &watched));
        if pending.is_none() {
            self.ended_here = None;
        }
        if let Some(pending) = pending {
            self.watched = Some(Watched {
                rule: pending.change_rule.clone(),
                deadline: parse_iso(&pending.deadline).unwrap_or_else(|| env.now()),
                stamp: pending.deadline.clone(),
            });
        }
        told
    }

    /// What to tell about a window that left the area without this window having ended it.
    fn ended(&mut self, env: &Env, view: &AreaView, gone: &Watched) -> Option<Outcome> {
        self.held.take_if(|held| held.rule == gone.rule);
        let own = self
            .ended_here
            .as_ref()
            .is_some_and(|ended| ended.is(&gone.rule, &gone.stamp))
            || self
                .inflight
                .as_ref()
                .is_some_and(|call| call.takes_back(&gone.rule));
        if own {
            return None;
        }
        // Calisto's clock is this machine's; its stamps drop the fraction of a second.
        let late = env.now() >= gone.deadline.saturating_sub(1);
        let timed_out = || Outcome::Failed(words::TIMED_OUT.to_owned());
        let undone = || Outcome::said(words::UNDONE);
        if gone.rule == RESUME_RULE {
            return (env.source.net_detail() == Some(NetDetail::Paused)).then(|| {
                if late {
                    timed_out()
                } else {
                    undone()
                }
            });
        }
        // Kept, here or by another client; a pending rule of that id is a newer window.
        if rule_of(view, &gone.rule).is_some_and(|rule| rule.state == RuleState::Kept) {
            return None;
        }
        match reverted_of(view, gone) {
            Some(reverted) if reverted.why == RevertWhy::Timeout => Some(timed_out()),
            Some(_) => Some(undone()),
            None => late.then(timed_out),
        }
    }

    /// Sleeps out one second on a worker while a window runs, so the countdown redraws once a
    /// second and not on every frame.
    fn keep_time(&mut self, env: &Env) {
        if self.ticking || pending(env).is_none() {
            return;
        }
        let started = env.workers.spawn(
            || thread::sleep(Duration::from_secs(1)),
            |()| Message::Countdown,
        );
        self.ticking = matches!(started, Ok(true));
    }
}
