//! Fake unit actions: state table, protected reach and per-unit effects over the `services` area
//! and the preview's `units.jsonl` (stop, mask and wanted-by reach, protected hits).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::{done, refusal, FakeState, Snap};
use crate::proto::{
    Action, ActionResult, Area, Effect, Item, Reason, ResultStatus, Scope, ServiceItem, UnitOp,
    UnitState, Warning,
};

/// One line of `units.jsonl`: what stopping, masking or disabling the unit reaches.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct UnitMeta {
    key: String,
    #[serde(default)]
    stop: Vec<String>,
    #[serde(default)]
    mask: Vec<String>,
    #[serde(default)]
    wanted_by: Vec<String>,
    /// Protected units each op reaches, by op word.
    #[serde(default)]
    hit: BTreeMap<String, Vec<String>>,
}

pub(crate) fn load(text: &str) -> BTreeMap<String, UnitMeta> {
    text.lines()
        .filter_map(|line| serde_json::from_str::<UnitMeta>(line).ok())
        .map(|meta| (meta.key.clone(), meta))
        .collect()
}

pub(crate) fn key_of(scope: &Scope, unit: &str) -> String {
    format!("{}:{unit}", scope.as_str())
}

enum Plan {
    Invalid,
    Protected(Vec<String>),
    Ready {
        effects: Vec<Effect>,
        before: Vec<ServiceItem>,
        after: Vec<ServiceItem>,
    },
}

fn op_of(action: &Action) -> Option<UnitOp> {
    match action {
        Action::UnitDisable { .. } => Some(UnitOp::Disable),
        Action::UnitMask { .. } => Some(UnitOp::Mask),
        Action::UnitStop { .. } => Some(UnitOp::Stop),
        _ => None,
    }
}

fn allowed(op: &UnitOp, state: &ServiceItem) -> bool {
    crate::proto::unit_op_applies(op, &state.enabled, &state.active)
}

fn plan(
    services: &BTreeMap<String, ServiceItem>,
    units: &BTreeMap<String, UnitMeta>,
    actions: &[Action],
) -> Plan {
    // Units in order of first appearance, with what the batch does to each.
    let mut order: Vec<String> = Vec::new();
    let mut work: BTreeMap<String, (ServiceItem, Vec<UnitOp>)> = BTreeMap::new();
    let mut protected = BTreeSet::new();
    let mut steps = Vec::new();
    for action in actions {
        let (Some((scope, unit)), Some(op)) = (action.unit(), op_of(action)) else {
            return Plan::Invalid;
        };
        let key = key_of(scope, unit);
        let Some(item) = services.get(&key) else {
            return Plan::Invalid;
        };
        if let Some(hit) = units.get(&key).and_then(|meta| meta.hit.get(op.as_str())) {
            protected.extend(hit.iter().cloned());
        }
        if item.protected {
            match item.protected_by.as_deref() {
                Some([]) | None => protected.insert(item.unit.clone()),
                Some(list) => {
                    protected.extend(list.iter().cloned());
                    true
                }
            };
        }
        if !work.contains_key(&key) {
            order.push(key.clone());
            work.insert(key.clone(), (item.clone(), Vec::new()));
        }
        steps.push((key, op));
    }
    if !protected.is_empty() {
        return Plan::Protected(protected.into_iter().collect());
    }
    for (key, op) in steps {
        let Some((state, ops)) = work.get_mut(&key) else {
            return Plan::Invalid;
        };
        if !allowed(&op, state) {
            return Plan::Invalid;
        }
        match op {
            UnitOp::Disable => "disabled".clone_into(&mut state.enabled),
            UnitOp::Mask => "masked".clone_into(&mut state.enabled),
            _ => "inactive".clone_into(&mut state.active),
        }
        ops.push(op);
    }
    let outside = |scope: &Scope, names: &[String]| -> Vec<String> {
        names
            .iter()
            .filter(|name| !work.contains_key(&key_of(scope, name)))
            .cloned()
            .collect()
    };
    let (mut effects, mut before, mut after) = (Vec::new(), Vec::new(), Vec::new());
    for key in &order {
        let (Some((state, ops)), Some(item)) = (work.get(key), services.get(key)) else {
            continue;
        };
        let meta = units.get(key);
        let reach = |pick: fn(&UnitMeta) -> &Vec<String>, wanted: bool| match (wanted, meta) {
            (true, Some(meta)) => outside(&item.scope, pick(meta)),
            _ => Vec::new(),
        };
        let has = |op: UnitOp| ops.contains(&op);
        let mut ops_in_order: Vec<UnitOp> = ops
            .iter()
            .filter(|op| **op != UnitOp::Stop)
            .cloned()
            .collect();
        ops_in_order.extend(ops.iter().filter(|op| **op == UnitOp::Stop).cloned());
        effects.push(Effect::Unit {
            scope: item.scope.clone(),
            unit: item.unit.clone(),
            ops: ops_in_order,
            before: UnitState {
                enabled: item.enabled.clone(),
                active: item.active.clone(),
            },
            after: UnitState {
                enabled: state.enabled.clone(),
                active: state.active.clone(),
            },
            stops_with: reach(|m| &m.stop, has(UnitOp::Stop)),
            stops_with_more: 0,
            cannot_start: reach(|m| &m.mask, has(UnitOp::Mask)),
            cannot_start_more: 0,
            wanted_by: reach(|m| &m.wanted_by, has(UnitOp::Disable) || has(UnitOp::Mask)),
            wanted_by_more: 0,
            triggered_by: outside(
                &item.scope,
                item.triggered_by.as_deref().unwrap_or_default(),
            ),
            triggered_by_more: item.triggered_by_more,
        });
        before.push(item.clone());
        after.push(state.clone());
    }
    Plan::Ready {
        effects,
        before,
        after,
    }
}

/// The effect of undoing (or redoing) one unit: the words that differ, no reach lists.
pub(super) fn effect_between(old: Option<&Item>, new: Option<&Item>) -> Option<Effect> {
    let (Some(Item::Service(old)), Some(Item::Service(new))) = (old, new) else {
        return None;
    };
    let mut ops = Vec::new();
    if old.enabled != new.enabled {
        ops.push(match new.enabled.as_str() {
            "disabled" => UnitOp::Disable,
            "masked" => UnitOp::Mask,
            word => UnitOp::from_word(&format!("enable:{word}")),
        });
    }
    if old.active != new.active {
        ops.push(if new.active == "inactive" {
            UnitOp::Stop
        } else {
            UnitOp::from_word("start")
        });
    }
    let state = |item: &ServiceItem| UnitState {
        enabled: item.enabled.clone(),
        active: item.active.clone(),
    };
    Some(Effect::Unit {
        scope: new.scope.clone(),
        unit: new.unit.clone(),
        ops,
        before: state(old),
        after: state(new),
        stops_with: Vec::new(),
        stops_with_more: 0,
        cannot_start: Vec::new(),
        cannot_start_more: 0,
        wanted_by: Vec::new(),
        wanted_by_more: 0,
        triggered_by: Vec::new(),
        triggered_by_more: 0,
    })
}

impl FakeState {
    /// The injected answer of `FakeSource::set_unit_outcome`, once.
    pub(super) fn injected(&mut self) -> Option<ActionResult> {
        let (status, reason) = self.outcome.take()?;
        Some(ActionResult {
            reason,
            ..done(status, false, None, Vec::new(), Vec::new())
        })
    }

    /// `act` on a batch of unit actions, dry run or not.
    pub(super) fn act_units(&mut self, actions: &[Action], dry_run: bool) -> ActionResult {
        let services: BTreeMap<String, ServiceItem> = self
            .areas
            .get(&Area::Services)
            .map(|store| {
                store
                    .items
                    .values()
                    .filter_map(|item| match item {
                        Item::Service(s) => Some((s.key.clone(), s.clone())),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (effects, before, after) = match plan(&services, &self.units, actions) {
            Plan::Invalid => return refusal(Reason::InvalidTarget, dry_run),
            Plan::Protected(by) => {
                return ActionResult {
                    protected_by: by,
                    ..refusal(Reason::Protected, dry_run)
                }
            }
            Plan::Ready {
                effects,
                before,
                after,
            } => (effects, before, after),
        };
        let stopping = actions
            .iter()
            .any(|action| matches!(action, Action::UnitStop { .. }));
        let warnings = if stopping {
            vec![Warning::Stopping]
        } else {
            Vec::new()
        };
        if dry_run {
            return done(ResultStatus::Applied, true, None, warnings, effects);
        }
        if let Some(result) = self.injected() {
            return result;
        }
        let snap = |items: Vec<ServiceItem>| -> Vec<Snap> {
            items
                .into_iter()
                .map(|item| (Area::Services, item.key.clone(), Some(Item::Service(item))))
                .collect()
        };
        let (before, after) = (snap(before), snap(after));
        self.restore(&after);
        let id = self.record(super::summary_of(actions), before, after);
        done(ResultStatus::Applied, false, Some(id), warnings, effects)
    }
}
