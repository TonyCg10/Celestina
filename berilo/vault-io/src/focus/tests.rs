//! The focus list's rules: nothing leaves without a choice on an armed list, and nothing of the vault outlives it.

use berilo_settings::VaultMatch;

use super::*;
use crate::{
    control::{
        tests::{item, rules, secret, target, ID, TEXTS},
        Done,
    },
    items::{ItemAnswer, ItemJob, OwnKind},
    lock::Signal,
    menu::{MenuClick, Off},
};

const OTHER: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334466";
const VIEW: ViewId = ViewId(1);

fn request(kind: FieldKind) -> FieldRequest {
    FieldRequest {
        view: VIEW,
        kind,
        sure: true,
        target: target(),
    }
}

fn moved() -> Target {
    Target {
        commits: 2,
        ..target()
    }
}

fn control(status: Status) -> Control {
    let mut c = Control::new(&TEXTS);
    // These tests are about the question a first fill asks, which is off
    // unless set.
    c.set_rules(rules(|s| s.vault_confirm = VaultConfirm::First), "x");
    c.status = status;
    c
}

/// Two accounts of the site and one of another.
fn items() -> Vec<Item> {
    vec![
        Item {
            id: OTHER.into(),
            name: "la caja".into(),
            user: "ana".into(),
            uris: vec!["https://www.banco.example".into()],
        },
        Item {
            id: "0b5f7c4e-1a2b-4c3d-8e9f-001122334477".into(),
            name: "Ajeno".into(),
            uris: vec!["https://otro.example".into()],
            ..item()
        },
        item(),
    ]
}

fn read(items: Vec<Item>) -> Result<FocusAnswer, Failure> {
    Ok(FocusAnswer::List(Found::new(items)))
}

fn token(c: &Control) -> u32 {
    c.focus.as_ref().map_or(u32::MAX, |list| list.token)
}

fn done(c: &mut Control, done: Done, now: Instant) -> Vec<Out> {
    c.done(done, |_| Some(target()), now)
}

fn answer(c: &mut Control, result: Result<FocusAnswer, Failure>, now: Instant) -> Vec<Out> {
    let token = token(c);
    done(c, Done::Focus { token, result }, now)
}

fn click(c: &mut Control, click: FocusClick, now: Instant) -> Vec<Out> {
    c.focus_click(click, Some(target()), now)
}

fn key(c: &mut Control, key: FocusKey, now: Instant) -> (bool, Vec<Out>) {
    c.focus_key(key, Some(target()), now)
}

fn page(c: &Control, now: Instant) -> Option<FocusPage> {
    c.focus.as_ref().map(|list| list.shown(now).page)
}

/// A list with its accounts on show since `now`.
fn accounts(kind: FieldKind, now: Instant) -> Control {
    let mut c = control(Status::Open);
    let outs = c.field(request(kind), now);
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Focus {
            ask: FocusAsk::List,
            ..
        })]
    ));
    assert_eq!(page(&c, now), Some(FocusPage::Loading));
    assert!(answer(&mut c, read(items()), now).is_empty());
    c
}

/// A code field's list, one code read and one that asks the person.
fn codes(now: Instant) -> Control {
    let mut c = control(Status::Open);
    c.field(request(FieldKind::Code), now);
    let outs = answer(&mut c, read(items()), now);
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Focus { ask: FocusAsk::Codes(ids), .. })] if *ids == [ID, OTHER]
    ));
    let until = now + Duration::from_secs(18);
    let read = vec![
        CodeRead {
            item: ID.into(),
            code: Some(secret("481293")),
            until,
        },
        CodeRead {
            item: OTHER.into(),
            code: None,
            until,
        },
    ];
    assert!(answer(&mut c, Ok(FocusAnswer::Codes(read)), now).is_empty());
    c
}

/// The first row is chosen and its first-fill line accepted.
fn choose(c: &mut Control, now: Instant) -> (Vec<Out>, Instant) {
    assert!(click(c, FocusClick::Row(0), now + ARM_AFTER).is_empty());
    let at = now + ARM_AFTER * 2;
    (click(c, FocusClick::Row(0), at), at)
}

fn password(list: Option<u32>) -> Done {
    Done::Password {
        view: VIEW,
        item: ID.into(),
        target: target(),
        list,
        result: Ok(secret("s3cr3t")),
    }
}

fn code(list: Option<u32>) -> Done {
    Done::Code {
        view: VIEW,
        item: ID.into(),
        target: target(),
        list,
        result: Ok(secret("123456")),
    }
}

fn sends(outs: &[Out]) -> bool {
    outs.iter().any(|out| {
        matches!(
            out,
            Out::Send { .. }
                | Out::Copy(_)
                | Out::Run(Job::Password { .. } | Job::Code { .. } | Job::Unlock)
                | Out::Run(Job::Items(ItemJob::UnlockOwn))
        )
    })
}

#[test]
fn nothing_is_sent_without_a_choice() {
    let now = Instant::now();
    let messages: [fn(&mut Control, Instant) -> Vec<Out>; 9] = [
        |c, now| c.field(request(FieldKind::Login), now),
        |c, now| c.field(request(FieldKind::User), now),
        |c, now| c.field(request(FieldKind::Code), now),
        |c, now| answer(c, read(items()), now),
        |c, now| {
            let read = CodeRead {
                item: ID.into(),
                code: Some(secret("481293")),
                until: now + Duration::from_secs(9),
            };
            answer(c, Ok(FocusAnswer::Codes(vec![read])), now)
        },
        |c, now| {
            let list = Some(token(c));
            done(c, password(list), now)
        },
        |c, now| {
            let list = Some(token(c));
            done(c, code(list), now)
        },
        |c, now| done(c, Done::Unlocked(Ok(true)), now),
        |c, now| done(c, Done::Status(Status::Locked), now),
    ];
    for status in [Status::Unknown, Status::Locked, Status::Open] {
        for order in 0..messages.len().pow(4) {
            let mut c = control(status);
            // Even where no line would be asked.
            c.set_rules(rules(|s| s.vault_confirm = VaultConfirm::Never), "x");
            let mut order = order;
            for step in 0..4 {
                let now = now + ARM_AFTER * step;
                let outs = messages[order % messages.len()](&mut c, now);
                assert!(!sends(&outs), "{status:?}");
                order /= messages.len();
            }
        }
    }
}

#[test]
fn a_choice_waits_500_ms() {
    let now = Instant::now();
    let mut c = accounts(FieldKind::Login, now);
    let early = now + ARM_AFTER - Duration::from_millis(1);
    assert!(key(&mut c, FocusKey::Down, now).0);
    for asked in [FocusClick::Row(0), FocusClick::Search] {
        assert!(click(&mut c, asked, early).is_empty());
    }
    let (taken, outs) = key(&mut c, FocusKey::Enter, early);
    assert!(taken && outs.is_empty(), "swallowed");
    assert!(matches!(page(&c, early), Some(FocusPage::Accounts(_))));
    click(&mut c, FocusClick::Row(0), now + ARM_AFTER);
    assert!(matches!(page(&c, now), Some(FocusPage::Confirm(_))));

    let mut c = control(Status::Locked);
    c.field(request(FieldKind::Login), now);
    assert!(click(&mut c, FocusClick::Unlock, early).is_empty());
    assert_eq!(c.status, Status::Locked);
}

#[test]
fn rows_and_confirm_rearm() {
    let now = Instant::now();
    let mut c = control(Status::Open);
    c.field(request(FieldKind::Login), now);
    // The rows came late: the wait starts with them.
    let shown = now + ARM_AFTER;
    answer(&mut c, read(items()), shown);
    click(&mut c, FocusClick::Row(0), shown);
    assert!(matches!(page(&c, shown), Some(FocusPage::Accounts(_))));
    c.focus_moved(shown + ARM_AFTER);
    click(&mut c, FocusClick::Row(0), shown + ARM_AFTER);
    assert!(matches!(page(&c, shown), Some(FocusPage::Accounts(_))));
    let asked = shown + ARM_AFTER * 2;
    click(&mut c, FocusClick::Row(0), asked);
    assert_eq!(
        page(&c, asked),
        Some(FocusPage::Confirm("Banco on banco.example".into()))
    );
    // A double click does not accept the line it opened.
    assert!(click(
        &mut c,
        FocusClick::Row(0),
        asked + Duration::from_millis(200)
    )
    .is_empty());
    let outs = click(&mut c, FocusClick::Row(0), asked + ARM_AFTER);
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::SaveSeen(seen)), Out::Run(Job::Password { item, list: Some(_), .. })]
            if seen.contains(ID, "banco.example") && item == ID
    ));
    assert!(c.focus_waits());
    // One choice, one job.
    assert!(click(&mut c, FocusClick::Row(0), asked + ARM_AFTER * 3).is_empty());
}

#[test]
fn enter_needs_a_selected_row() {
    let now = Instant::now();
    let mut c = accounts(FieldKind::Login, now);
    let armed = now + ARM_AFTER;
    let (taken, outs) = key(&mut c, FocusKey::Enter, armed);
    assert!(!taken && outs.is_empty(), "the page's form submits");
    // Round: two accounts, then the search row.
    let selected = |c: &Control| c.focus.as_ref().and_then(|l| l.shown(armed).selected);
    for at in [0, 1, 2, 0] {
        assert!(key(&mut c, FocusKey::Down, armed).0);
        assert_eq!(selected(&c), Some(at));
    }
    assert!(key(&mut c, FocusKey::Up, armed).0);
    assert_eq!(selected(&c), Some(2));
    key(&mut c, FocusKey::Down, armed);
    assert!(key(&mut c, FocusKey::Enter, armed).0);
    assert!(matches!(page(&c, armed), Some(FocusPage::Confirm(_))));
    // The line takes Enter by itself.
    let (taken, outs) = key(&mut c, FocusKey::Enter, armed + ARM_AFTER);
    assert!(taken && sends(&outs));

    // Nothing drawn, nothing taken.
    let mut c = control(Status::Open);
    c.field(request(FieldKind::Login), now);
    for page_key in [FocusKey::Up, FocusKey::Down, FocusKey::Enter] {
        assert!(!key(&mut c, page_key, armed).0);
    }
    assert!(!key(&mut c, FocusKey::Escape, armed).0);
    assert!(c.focus.is_none());
    assert!(!key(&mut c, FocusKey::Down, armed).0);
}

#[test]
fn typing_closes_and_passes_the_key() {
    let now = Instant::now();
    let mut c = accounts(FieldKind::Login, now);
    assert!(!key(&mut c, FocusKey::Other, now).0);
    assert!(c.focus.is_none());
    let mut c = accounts(FieldKind::Login, now);
    assert!(key(&mut c, FocusKey::Escape, now).0);
    assert!(c.focus.is_none());
}

#[test]
fn the_first_fill_line_also_holds_here() {
    let now = Instant::now();
    let armed = now + ARM_AFTER;
    for (confirm, seen, asks) in [
        (VaultConfirm::First, false, true),
        (VaultConfirm::First, true, false),
        (VaultConfirm::Always, true, true),
        (VaultConfirm::Never, false, false),
    ] {
        let mut c = accounts(FieldKind::Login, now);
        c.rules.fill.confirm = confirm;
        if seen {
            c.seen.record(ID, "banco.example", "x");
        }
        let outs = click(&mut c, FocusClick::Row(0), armed);
        assert_eq!(!sends(&outs), asks, "{confirm:?} {seen}");
        assert_eq!(matches!(page(&c, now), Some(FocusPage::Confirm(_))), asks);
        if !asks {
            assert!(c.seen.contains(ID, "banco.example"), "recorded");
        }
    }
    let mut c = codes(now);
    let (outs, _) = choose(&mut c, now);
    assert_eq!(
        page(&c, now),
        Some(FocusPage::Confirm("code of Banco on banco.example".into()))
    );
    assert!(matches!(outs.last(), Some(Out::Run(Job::Code { .. }))));
}

#[test]
fn a_chosen_login_or_code_is_sent_once_to_its_frame() {
    let now = Instant::now();
    for (mut c, answer, sent, said) in [
        (
            accounts(FieldKind::Login, now),
            password as fn(Option<u32>) -> Done,
            "fill",
            r#"{"user":"toni","password":"s3cr3t"}"#,
        ),
        (codes(now), code, "fill-code", r#"{"code":"123456"}"#),
    ] {
        let (_, at) = choose(&mut c, now);
        let list = Some(token(&c));
        let outs = done(&mut c, answer(list), at);
        assert!(matches!(
            outs.as_slice(),
            [Out::Send { view: VIEW, frame, kind, payload }]
                if frame == "f" && *kind == sent && payload.as_str() == said
        ));
        assert!(c.focus.is_none() && !c.focus_waits());
        assert!(done(&mut c, answer(list), at).is_empty(), "once");
    }
}

#[test]
fn a_user_field_reads_no_password_and_saves_no_pair() {
    let now = Instant::now();
    let mut c = accounts(FieldKind::User, now);
    let asked = now + ARM_AFTER;
    assert!(click(&mut c, FocusClick::Row(0), asked).is_empty());
    assert_eq!(
        page(&c, asked),
        Some(FocusPage::Confirm("user of Banco on banco.example".into()))
    );
    let outs = click(&mut c, FocusClick::Row(0), asked + ARM_AFTER);
    assert!(matches!(
        outs.as_slice(),
        [Out::Send { frame, kind: "fill-user", payload, .. }]
            if frame == "f" && payload.as_str() == r#"{"user":"toni"}"#
    ));
    assert!(!c.seen.contains(ID, "banco.example"));
    assert!(c.focus.is_none());

    // An account without a user name has nothing to give there.
    let mut c = control(Status::Open);
    c.field(request(FieldKind::User), now);
    let nameless = Item {
        user: String::new(),
        ..item()
    };
    answer(&mut c, read(vec![nameless]), now);
    assert_eq!(page(&c, now), Some(FocusPage::Empty));
}

#[test]
fn a_navigated_frame_gets_nothing() {
    let now = Instant::now();
    let other_frame = Target {
        frame_id: "g".into(),
        ..target()
    };
    for gone in [Some(moved()), Some(other_frame), None] {
        // At the choice, whatever it is.
        for asked in [FocusClick::Row(0), FocusClick::Search] {
            let mut c = accounts(FieldKind::Login, now);
            let outs = c.focus_click(asked, gone.clone(), now + ARM_AFTER);
            assert!(outs.is_empty() && c.focus.is_none() && !c.is_open());
        }
        let mut c = control(Status::Locked);
        c.field(request(FieldKind::Login), now);
        let outs = c.focus_click(FocusClick::Unlock, gone.clone(), now + ARM_AFTER);
        assert!(outs.is_empty() && c.status == Status::Locked);
        // When the password is there.
        let mut c = accounts(FieldKind::Login, now);
        let (_, at) = choose(&mut c, now);
        let list = Some(token(&c));
        assert!(c.done(password(list), |_| gone.clone(), at).is_empty());
        assert!(c.focus.is_none());
        // When the accounts are.
        let mut c = control(Status::Open);
        c.field(request(FieldKind::Login), now);
        let list = Done::Focus {
            token: token(&c),
            result: read(items()),
        };
        assert!(c.done(list, |_| gone.clone(), now).is_empty());
        assert!(c.focus.is_none());
    }
    // A frame 7.5 refuses opens nothing.
    for refused in [
        Target {
            top_url: "https://otro.example/".into(),
            ..target()
        },
        Target {
            cert_exception: true,
            ..target()
        },
        Target {
            frame_url: "http://banco.example/".into(),
            ..target()
        },
    ] {
        let mut c = control(Status::Open);
        let request = FieldRequest {
            target: refused,
            ..request(FieldKind::Login)
        };
        assert!(c.field(request, now).is_empty() && c.focus.is_none());
    }
}

#[test]
fn a_late_answer_is_dropped() {
    let now = Instant::now();
    let mut c = control(Status::Open);
    c.field(request(FieldKind::Login), now);
    let old = token(&c);
    c.field(request(FieldKind::Login), now);
    let late = Done::Focus {
        token: old,
        result: read(items()),
    };
    assert!(done(&mut c, late, now).is_empty());
    assert_eq!(page(&c, now), Some(FocusPage::Loading));
    // The list that asked for the password closed; another one is up.
    let mut c = accounts(FieldKind::Login, now);
    c.rules.fill.confirm = VaultConfirm::Always;
    let (_, at) = choose(&mut c, now);
    let list = Some(token(&c));
    c.close_focus();
    assert!(done(&mut c, password(list), at).is_empty());
    c.field(request(FieldKind::Login), at);
    answer(&mut c, read(items()), at);
    let (_, at) = choose(&mut c, at);
    assert!(done(&mut c, password(list), at).is_empty());
    assert!(c.focus_waits(), "its own is still to come");
}

#[test]
fn sharing_reads_no_name() {
    let now = Instant::now();
    for status in [Status::Unknown, Status::Locked, Status::Open] {
        let mut c = control(status);
        c.set_sharing(true);
        let mut outs = c.field(request(FieldKind::Login), now);
        if status == Status::Unknown {
            assert!(matches!(outs.as_slice(), [Out::Run(Job::Status)]));
            outs = done(&mut c, Done::Status(Status::Open), now);
        }
        assert!(outs.is_empty(), "{status:?}");
        assert_eq!(page(&c, now), Some(FocusPage::Sharing));
        assert!(!key(&mut c, FocusKey::Down, now).0, "nothing to select");
        // A share that ends does not bring the names by itself.
        c.set_sharing(false);
        assert!(c.focus.is_none());
        c.set_sharing(true);
        let guess = FieldRequest {
            sure: false,
            ..request(FieldKind::User)
        };
        c.field(guess, now);
        done(&mut c, Done::Status(Status::Open), now);
        assert!(c.focus.is_none());
    }
}

#[test]
fn an_unsure_field_without_accounts_shows_nothing() {
    let now = Instant::now();
    let guess = |kind| FieldRequest {
        sure: false,
        ..request(kind)
    };
    for kind in [FieldKind::User, FieldKind::Code] {
        let mut c = control(Status::Open);
        c.field(guess(kind), now);
        assert_eq!(page(&c, now), Some(FocusPage::Loading));
        answer(&mut c, read(Vec::new()), now);
        assert!(c.focus.is_none());
        let mut c = control(Status::Locked);
        assert!(c.field(guess(kind), now).is_empty() && c.focus.is_none());
        let mut c = control(Status::Unknown);
        c.field(guess(kind), now);
        done(&mut c, Done::Status(Status::Locked), now);
        assert!(c.focus.is_none());
    }
    // An account, but none with a code: never "there is no account".
    for request in [guess(FieldKind::Code), request(FieldKind::Code)] {
        let mut c = control(Status::Open);
        c.field(request, now);
        answer(&mut c, read(items()), now);
        answer(&mut c, Ok(FocusAnswer::Codes(Vec::new())), now);
        assert!(c.focus.is_none());
    }
    let mut c = control(Status::Open);
    c.field(guess(FieldKind::User), now);
    answer(&mut c, read(items()), now);
    assert!(matches!(page(&c, now), Some(FocusPage::Accounts(_))));
    // A certain one says there is none.
    for kind in [FieldKind::Login, FieldKind::Code] {
        let mut c = control(Status::Open);
        c.field(request(kind), now);
        answer(&mut c, read(Vec::new()), now);
        assert_eq!(page(&c, now), Some(FocusPage::Empty));
    }
}

#[test]
fn only_the_sites_accounts_are_kept_under_the_persons_rule() {
    let now = Instant::now();
    let c = accounts(FieldKind::Login, now);
    let Some(FocusPage::Accounts(rows)) = page(&c, now) else {
        unreachable!("accounts");
    };
    let ids: Vec<_> = rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, [ID, OTHER], "by name");
    assert!(!format!("{:?}{c:?}", page(&c, now), c = c.focus).contains("Banco"));

    let mut c = control(Status::Open);
    c.set_rules(rules(|s| s.vault_match = VaultMatch::Host), "x");
    c.field(request(FieldKind::Login), now);
    answer(&mut c, read(items()), now);
    assert!(matches!(page(&c, now), Some(FocusPage::Accounts(rows)) if rows.len() == 1));
}

#[test]
fn a_reprompt_code_shows_no_digits() {
    let now = Instant::now();
    let mut c = codes(now);
    let row = |name: &str, code: Option<&str>, left| CodeRow {
        name: name.into(),
        code: code.map(Text::from),
        left,
    };
    let rows = |digits, left| {
        let rows = vec![row("Banco", digits, left), row("la caja", None, 0)];
        Some(FocusPage::Codes(rows))
    };
    assert_eq!(page(&c, now), rows(Some("481293"), 18));
    // Its time over, the digits go and are wiped.
    let over = now + Duration::from_secs(18);
    assert_eq!(c.next_deadline(), Some(over));
    assert_eq!(page(&c, over), rows(None, 0));
    c.tick(over);
    assert_eq!(c.next_deadline(), None);
    // The click asks, with the person there.
    c.rules.fill.confirm = VaultConfirm::Never;
    let outs = click(&mut c, FocusClick::Row(1), over);
    assert!(matches!(
        outs.last(),
        Some(Out::Run(Job::Code { item, .. })) if item == OTHER
    ));
}

#[test]
fn every_close_wipes() {
    let now = Instant::now();
    type Close = fn(&mut Control, Instant);
    let closes: [(&str, Close); 12] = [
        ("asked", |c, _| c.close_focus()),
        ("escape", |c, now| {
            key(c, FocusKey::Escape, now);
        }),
        ("typing", |c, now| {
            key(c, FocusKey::Other, now);
        }),
        ("share", |c, _| {
            c.set_sharing(true);
        }),
        ("lock", |c, _| {
            c.lock_now();
        }),
        ("signal", |c, _| {
            c.signalled(&Signal::Lock);
        }),
        ("menu", |c, _| {
            c.toggle(Some((VIEW, None)));
        }),
        ("menu closed", |c, _| {
            c.toggle(None);
        }),
        ("disconnect", |c, _| {
            c.disconnect();
        }),
        ("locked by itself", |c, now| {
            done(c, Done::Status(Status::Locked), now);
        }),
        ("off", |c, now| {
            done(c, Done::Status(Status::Off(Off::Config)), now);
        }),
        ("a failed lock", |c, now| {
            done(c, Done::Locked(false), now);
        }),
    ];
    for (name, close) in closes {
        for mut c in [
            accounts(FieldKind::Login, now),
            accounts(FieldKind::User, now),
            codes(now),
        ] {
            let list = Some(token(&c));
            close(&mut c, now);
            assert!(c.focus.is_none(), "{name}");
            for late in [password(list), code(list)] {
                assert!(!sends(&done(&mut c, late, now)), "{name}");
            }
            assert!(!sends(&click(&mut c, FocusClick::Row(0), now + ARM_AFTER)));
        }
    }
    // What a close drops is emptied first, whoever holds it.
    let mut c = codes(now);
    if let Some(list) = &mut c.focus {
        list.forget();
        assert!(list.rows.is_empty() && list.codes.is_empty() && list.line.is_empty());
    }
}

#[test]
fn a_locked_vault_unlocks_and_then_lists() {
    let now = Instant::now();
    let armed = now + ARM_AFTER;
    let mut c = control(Status::Unknown);
    let outs = c.field(request(FieldKind::Login), now);
    assert!(matches!(outs.as_slice(), [Out::Run(Job::Status)]));
    let outs = done(&mut c, Done::Status(Status::Locked), now);
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Suite))]
    ));
    assert_eq!(page(&c, now), Some(FocusPage::Locked { own: false }));
    for answer in [
        Done::Items(ItemJob::Suite, Ok(ItemAnswer::Suite(true))),
        Done::Items(
            ItemJob::OwnStatus,
            Ok(ItemAnswer::OwnStatus(OwnKind::Memory)),
        ),
    ] {
        done(&mut c, answer, now);
    }
    assert_eq!(page(&c, now), Some(FocusPage::Locked { own: true }));
    let outs = click(&mut c, FocusClick::Unlock, armed);
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::UnlockOwn))]
    ));
    assert!(c.focus_waits() && c.dim());
    // Cancelled: still there, and its row waits again.
    let cancelled = Done::Items(ItemJob::UnlockOwn, Err(Failure::Cancelled));
    assert!(done(&mut c, cancelled, armed).is_empty());
    assert!(click(&mut c, FocusClick::Unlock, armed).is_empty());
    let again = armed + ARM_AFTER;
    assert!(sends(&click(&mut c, FocusClick::Unlock, again)));
    let opened = || {
        Done::Items(
            ItemJob::UnlockOwn,
            Ok(ItemAnswer::Unlocked { synced: true }),
        )
    };
    let outs = done(&mut c, opened(), again);
    assert!(matches!(outs.as_slice(), [Out::Run(Job::Focus { .. })]));
    // The agent locked by itself before the read: the row is back.
    answer(&mut c, Err(Failure::Locked), again);
    assert_eq!(page(&c, again), Some(FocusPage::Locked { own: true }));
    assert_eq!(c.status, Status::Locked);
    // The page went on while the dialog was up.
    click(&mut c, FocusClick::Unlock, again + ARM_AFTER);
    assert!(c.done(opened(), |_| Some(moved()), again).is_empty());
    assert!(c.focus.is_none());
}

#[test]
fn search_opens_the_menu_on_a_login_forms_frame() {
    let now = Instant::now();
    for (kind, fills) in [(FieldKind::Login, true), (FieldKind::User, false)] {
        let mut c = accounts(kind, now);
        click(&mut c, FocusClick::Search, now + ARM_AFTER);
        assert!(c.focus.is_none());
        assert_eq!(c.panel_view(), Some(VIEW));
        assert_eq!(c.menu.as_ref().is_some_and(|m| m.can_fill()), fills);
    }
}

#[test]
fn the_menu_and_the_list_do_not_mix_answers() {
    let now = Instant::now();
    // The menu's answers leave the list as it is.
    let mut c = control(Status::Open);
    c.field(request(FieldKind::Login), now);
    done(&mut c, Done::Listed(Ok(vec![item()])), now);
    assert_eq!(page(&c, now), Some(FocusPage::Loading));
    let mut c = accounts(FieldKind::Login, now);
    let (_, at) = choose(&mut c, now);
    let live = token(&c);
    let list = Some(live);
    done(&mut c, password(None), at);
    assert!(c.focus_waits(), "the list still waits for its own");
    // The list's leave the menu as it is.
    c.toggle(Some((VIEW, Some(target()))));
    for late in [password(list), code(list)] {
        assert!(done(&mut c, late, at).is_empty());
    }
    let late = Done::Focus {
        token: live,
        result: read(items()),
    };
    assert!(done(&mut c, late, at).is_empty());
    assert!(c.is_open());
    assert!(c.menu.as_ref().is_some_and(|m| m.entry(ID).is_none()));
    // No list opens over the menu, and the menu's own fill still works.
    assert!(c.field(request(FieldKind::Login), at).is_empty() && c.focus.is_none());
    done(&mut c, Done::Listed(Ok(vec![item()])), at);
    let outs = c.menu_click(MenuClick::Fill(ID.into()), |_| Some(target()), at);
    assert!(matches!(
        outs.last(),
        Some(Out::Run(Job::Password { list: None, .. }))
    ));
    assert!(matches!(
        done(&mut c, password(None), at).as_slice(),
        [Out::Send { kind: "fill", .. }]
    ));
}

/// Showing the list asks no server for a picture, by any of its answers.
#[test]
fn focusing_a_field_asks_for_no_icon() {
    let now = Instant::now();
    let mut c = control(Status::Open);
    let mut outs = c.field(request(FieldKind::Login), now);
    outs.extend(answer(&mut c, read(items()), now));
    assert!(matches!(page(&c, now), Some(FocusPage::Accounts(_))));
    outs.extend(c.tick(now + Duration::from_secs(1)));
    assert!(!outs.iter().any(|o| matches!(o, Out::Icon { .. })));
}
