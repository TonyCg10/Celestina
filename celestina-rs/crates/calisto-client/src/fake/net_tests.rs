//! The fake's network blocks: the window's ends, refusals, injected outcomes and the marks.

use super::*;
use crate::net::{classify_destination, NetRulesItem, RuleDest};
use crate::proto::{ErrorCode, RefusalReason, RevertWhy, RuleState};

const FLOORP: &str = "flatpak:one.ablaze.floorp";
const NOW: i64 = 1_800_000_000;

fn fake() -> FakeSource {
    let source = FakeSource::preview();
    source.set_now(NOW);
    source
}

fn add(source: &FakeSource, app: &str, dest: Option<RuleDest>) -> Result<NetResult, CallError> {
    source.net(&NetRequest::Add {
        app: app.to_owned(),
        dest,
    })
}

fn items(source: &FakeSource) -> Vec<NetRulesItem> {
    source
        .area(Area::NetRules)
        .items
        .into_iter()
        .filter_map(|item| match item {
            Item::NetRules(item) => Some(item),
            _ => None,
        })
        .collect()
}

fn rule_state(source: &FakeSource, id: &str) -> Option<RuleState> {
    items(source).into_iter().find_map(|item| match item {
        NetRulesItem::Rule(r) if r.id == id => Some(r.state),
        _ => None,
    })
}

fn deadline(source: &FakeSource) -> Option<String> {
    items(source).into_iter().find_map(|item| match item {
        NetRulesItem::Pending(p) => Some(p.deadline),
        _ => None,
    })
}

fn reverted(source: &FakeSource) -> Vec<(String, RevertWhy)> {
    items(source)
        .into_iter()
        .filter_map(|item| match item {
            NetRulesItem::Reverted(r) => Some((r.rule, r.why)),
            _ => None,
        })
        .collect()
}

fn cut(source: &FakeSource, key: &str) -> Option<String> {
    source
        .area(Area::Connections)
        .items
        .into_iter()
        .find_map(|item| match item {
            Item::Connection(c) if c.key == key => c.cut,
            _ => None,
        })
}

fn blocked(source: &FakeSource) -> usize {
    source.focus_destinations(Some(FLOORP));
    source
        .area(Area::Destinations)
        .items
        .iter()
        .filter(|item| matches!(item, Item::Destination(d) if d.blocked.is_some()))
        .count()
}

fn refusal_of(result: Result<NetResult, CallError>) -> Option<RefusalReason> {
    match result {
        Err(CallError::Service(e)) if e.code == ErrorCode::Refused => e.reason,
        _ => None,
    }
}

fn code_of(result: Result<NetResult, CallError>) -> Option<ErrorCode> {
    match result {
        Err(CallError::Service(e)) => Some(e.code),
        _ => None,
    }
}

#[test]
fn the_preview_has_kept_rules_and_one_undone() {
    let source = fake();
    assert_eq!(rule_state(&source, "n1"), Some(RuleState::Kept));
    assert_eq!(rule_state(&source, "n2"), Some(RuleState::Kept));
    assert_eq!(deadline(&source), None);
    assert_eq!(reverted(&source), [("n3".to_owned(), RevertWhy::Timeout)]);
    assert_eq!(blocked(&source), 1);
    assert_eq!(
        cut(&source, "desktop:com.anthropic.Claude"),
        Some("n2".to_owned())
    );
}

#[test]
fn add_opens_a_window_of_60_seconds_and_keep_closes_it() {
    let source = fake();
    let before = blocked(&source);
    let made = add(
        &source,
        FLOORP,
        Some(classify_destination("example.com", true)),
    )
    .expect("add");
    let rule = made.rule.expect("rule");
    let change = made.change.expect("change");
    assert_eq!(change.len(), 32);
    assert_eq!(rule_state(&source, &rule), Some(RuleState::Pending));
    assert_eq!(deadline(&source), Some(rfc3339(NOW + 60)));
    assert!(blocked(&source) > before);
    assert_eq!(
        code_of(add(&source, FLOORP, None)),
        Some(ErrorCode::Busy),
        "one change at a time"
    );
    assert_eq!(
        code_of(source.net(&NetRequest::Keep {
            change: "f".repeat(32)
        })),
        Some(ErrorCode::Unauthorized)
    );
    source.net(&NetRequest::Keep { change }).expect("keep");
    assert_eq!(rule_state(&source, &rule), Some(RuleState::Kept));
    assert_eq!(deadline(&source), None);
}

#[test]
fn revert_and_timeout_undo_the_rule_and_say_why() {
    let source = fake();
    let made = add(&source, FLOORP, None).expect("add");
    assert_eq!(cut(&source, FLOORP), made.rule);
    let change = made.change.expect("change");
    source.net(&NetRequest::Revert { change }).expect("revert");
    assert_eq!(cut(&source, FLOORP), None);

    let made = add(&source, FLOORP, None).expect("add again");
    let rule = made.rule.expect("rule");
    source.advance(59);
    assert_eq!(rule_state(&source, &rule), Some(RuleState::Pending));
    source.advance(1);
    assert_eq!(rule_state(&source, &rule), None);
    assert_eq!(cut(&source, FLOORP), None);
    let why: Vec<RevertWhy> = reverted(&source).into_iter().map(|(_, w)| w).collect();
    assert!(why.contains(&RevertWhy::Reverted) && why.contains(&RevertWhy::Timeout));
    let change = made.change.expect("change");
    assert_eq!(
        code_of(source.net(&NetRequest::Keep { change })),
        Some(ErrorCode::Unauthorized)
    );
}

#[test]
fn remove_acts_at_once() {
    let source = fake();
    source
        .net(&NetRequest::Remove {
            id: "n2".to_owned(),
        })
        .expect("remove");
    assert_eq!(rule_state(&source, "n2"), None);
    assert_eq!(cut(&source, "desktop:com.anthropic.Claude"), None);
    assert_eq!(deadline(&source), None);

    let rule = add(&source, FLOORP, None).expect("add").rule.expect("rule");
    source
        .net(&NetRequest::Remove { id: rule.clone() })
        .expect("remove the pending rule");
    assert_eq!(deadline(&source), None);
    assert!(reverted(&source).contains(&(rule, RevertWhy::Reverted)));
    assert_eq!(
        code_of(source.net(&NetRequest::Remove {
            id: "n99".to_owned()
        })),
        Some(ErrorCode::InvalidRequest)
    );
}

#[test]
fn resume_opens_a_window_and_timeout_pauses_again() {
    let source = fake();
    assert_eq!(
        code_of(source.net(&NetRequest::Resume)),
        Some(ErrorCode::InvalidRequest)
    );
    source.set_net_detail(Some(NetDetail::Paused));
    let made = source.net(&NetRequest::Resume).expect("resume");
    assert_eq!(made.rule, None);
    assert_eq!(source.net_detail(), None);
    assert!(deadline(&source).is_some());
    let undone = reverted(&source).len();
    source.advance(60);
    assert_eq!(source.net_detail(), Some(NetDetail::Paused));
    assert_eq!(
        reverted(&source).len(),
        undone,
        "a resume leaves nothing undone"
    );

    let change = source
        .net(&NetRequest::Resume)
        .expect("resume")
        .change
        .expect("change");
    source.net(&NetRequest::Keep { change }).expect("keep");
    assert_eq!(source.net_detail(), None);
}

#[test]
fn protected_executable_duplicate_and_loopback_are_refused() {
    let source = fake();
    for (app, dest, reason) in [
        (
            "system:NetworkManager.service",
            None,
            RefusalReason::Protected,
        ),
        (
            "exe:/usr/bin/opencode",
            None,
            RefusalReason::UnblockableKind,
        ),
        (
            "desktop:com.anthropic.Claude",
            None,
            RefusalReason::Duplicate,
        ),
        (
            FLOORP,
            Some(classify_destination("127.0.0.1", false)),
            RefusalReason::NeverDestination,
        ),
    ] {
        assert_eq!(refusal_of(add(&source, app, dest)), Some(reason), "{app}");
    }
    assert_eq!(deadline(&source), None);
}

#[test]
fn a_set_outcome_answers_one_request_and_changes_nothing() {
    let source = fake();
    for (status, reason, code) in [
        (ResultStatus::Denied, None, ErrorCode::Unauthorized),
        (ResultStatus::NoAgent, None, ErrorCode::Unauthorized),
        (ResultStatus::Failed, None, ErrorCode::Unavailable),
        (
            ResultStatus::Refused,
            Some(Reason::Other("limit".to_owned())),
            ErrorCode::Refused,
        ),
    ] {
        source.set_outcome(Some((status, reason)));
        assert_eq!(code_of(add(&source, FLOORP, None)), Some(code));
        assert_eq!(deadline(&source), None);
    }
    assert!(add(&source, FLOORP, None).is_ok());
}

#[test]
fn only_the_last_16_undone_changes_stay() {
    let source = fake();
    for _ in 0..20 {
        source.advance(1);
        let change = add(&source, FLOORP, None)
            .expect("add")
            .change
            .expect("change");
        source.net(&NetRequest::Revert { change }).expect("revert");
    }
    assert_eq!(reverted(&source).len(), 16);
}

#[test]
fn the_link_and_the_bounds_are_checked() {
    let source = FakeSource::preview().with_link(Link::ReadOnly);
    assert!(matches!(
        add(&source, FLOORP, None),
        Err(CallError::ReadOnly)
    ));
    assert!(matches!(add(&fake(), "", None), Err(CallError::Invalid(_))));
}
