//! Prompt policy tests: gestures, stored decisions, expiry, arming.

use std::time::{Duration, Instant};

use berilo_core::permissions::{Decision, Kind, Permissions};
use berilo_engine::{Answer, CertError, DialogKind, PermissionKind, Request, RequestId, ViewId};

use berilo_settings::{CertificateMemory, Certificates, Guarded, Phishing, SilenceAfter};

use super::*;

const V: ViewId = ViewId(1);

fn setup(url: &str) -> (Prompts, Instant) {
    let now = Instant::now();
    let mut p = Prompts::new(Permissions::default(), now);
    p.committed(V, url);
    (p, now)
}

fn mic(origin: &str) -> Request {
    Request::Permission {
        origin: origin.to_owned(),
        kinds: vec![PermissionKind::Microphone],
    }
}

fn show_and_choose(
    p: &mut Prompts,
    now: Instant,
    choice: Choice,
) -> Result<Vec<Action>, Box<dyn std::error::Error>> {
    let id = p.front(V, now).map(|f| f.id).ok_or("value missing")?;
    Ok(p.choose(id, choice, now + ARM_AFTER))
}

#[test]
fn buttons_ignore_input_before_armed() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://meet.example.org/");
    assert!(p
        .request(V, RequestId(1), mic("https://meet.example.org"), now)
        .is_empty());
    let id = p.front(V, now).ok_or("value missing")?.id;
    assert!(p
        .choose(id, Choice::Allow, now + Duration::from_millis(100))
        .is_empty());
    assert_eq!(
        p.choose(id, Choice::Allow, now + ARM_AFTER),
        vec![Action::Answer(RequestId(1), Answer::Allow)]
    );
    Ok(())
}

#[test]
fn allow_always_answers_next_time_without_asking() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://meet.example.org/a");
    p.request(V, RequestId(1), mic("https://meet.example.org"), now);
    let actions = show_and_choose(&mut p, now, Choice::AllowAlways)?;
    assert!(actions.contains(&Action::SavePermissions));
    assert_eq!(
        p.request(V, RequestId(2), mic("https://meet.example.org"), now),
        vec![Action::Answer(RequestId(2), Answer::Allow)]
    );
    assert_eq!(
        p.permissions()
            .decided("https://example.org", Kind::Microphone),
        Some(Decision::Allow)
    );
    Ok(())
}

#[test]
fn cross_site_frame_permission_denied() {
    let (mut p, now) = setup("https://news.example.org/");
    assert_eq!(
        p.request(V, RequestId(1), mic("https://ads.example.net"), now),
        vec![Action::Answer(RequestId(1), Answer::Deny)]
    );
}

#[test]
fn third_refusal_silences_the_kind() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://spam.example/");
    for n in 1..=3 {
        p.request(V, RequestId(n), mic("https://spam.example"), now);
        show_and_choose(&mut p, now, Choice::Deny)?;
    }
    assert_eq!(
        p.request(V, RequestId(9), mic("https://spam.example"), now),
        vec![Action::Answer(RequestId(9), Answer::Deny)]
    );
    assert!(p.front(V, now).is_none());
    Ok(())
}

#[test]
fn unanswered_prompt_expires_as_denial() {
    let (mut p, now) = setup("https://a.example/");
    p.request(V, RequestId(1), mic("https://a.example"), now);
    assert!(p.expire(now + Duration::from_secs(10)).is_empty());
    assert_eq!(
        p.expire(now + EXPIRE_AFTER),
        vec![Action::Answer(RequestId(1), Answer::Deny)]
    );
}

#[test]
fn navigation_to_another_site_refuses_open_prompts() {
    let (mut p, now) = setup("https://a.example/");
    p.request(V, RequestId(1), mic("https://a.example"), now);
    assert!(p.committed(V, "https://a.example/other").is_empty());
    assert_eq!(
        p.committed(V, "https://b.example/"),
        vec![Action::Answer(RequestId(1), Answer::Deny)]
    );
}

#[test]
fn popup_needs_fresh_input_once() {
    let (mut p, now) = setup("https://a.example/");
    let popup = |url: &str| Request::NewWindow {
        url: url.to_owned(),
        gesture: true,
        background: true,
        popup: true,
    };
    let blocked = p.request(V, RequestId(1), popup("https://b.example/"), now);
    assert_eq!(blocked, vec![Action::Answer(RequestId(1), Answer::Deny)]);
    assert!(matches!(
        p.front(V, now).map(|f| &f.kind),
        Some(PromptKind::PopupBlocked { .. })
    ));
    p.input(V, now);
    let opened = p.request(
        V,
        RequestId(2),
        popup("https://c.example/"),
        now + Duration::from_millis(300),
    );
    assert!(opened.contains(&Action::OpenTab {
        view: V,
        url: "https://c.example/".to_owned(),
        background: true,
    }));
    let second = p.request(
        V,
        RequestId(3),
        popup("https://d.example/"),
        now + Duration::from_millis(400),
    );
    assert!(!second.iter().any(|a| matches!(a, Action::OpenTab { .. })));
}

#[test]
fn public_host_never_bypassable() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://bank.example/");
    let req = Request::Certificate {
        url: "https://bank.example/".to_owned(),
        error: CertError::Date,
        fingerprint: Some([1; 32]),
    };
    p.request(V, RequestId(1), req, now);
    match p.front(V, now).map(|f| f.kind.clone()) {
        Some(PromptKind::Certificate { may_continue, .. }) => assert!(!may_continue),
        other => return Err(format!("{other:?}").into()),
    }
    assert_eq!(
        show_and_choose(&mut p, now, Choice::Allow)?,
        vec![Action::Answer(RequestId(1), Answer::Deny)]
    );
    Ok(())
}

#[test]
fn local_exception_dies_when_tab_leaves_host() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://nas.local/");
    let req = |_| Request::Certificate {
        url: "https://nas.local/".to_owned(),
        error: CertError::Authority,
        fingerprint: Some([7; 32]),
    };
    p.request(V, RequestId(1), req(1), now);
    assert_eq!(
        show_and_choose(&mut p, now, Choice::Allow)?,
        vec![Action::Answer(RequestId(1), Answer::Allow)]
    );
    assert!(p.on_cert_exception(V));
    assert_eq!(
        p.request(V, RequestId(2), req(2), now),
        vec![Action::Answer(RequestId(2), Answer::Allow)]
    );
    assert_eq!(
        p.committed(V, "https://example.org/"),
        vec![Action::ClearCertExceptions]
    );
    assert!(!p.on_cert_exception(V));
    Ok(())
}

#[test]
fn final_cert_error_never_continues() {
    let (mut p, now) = setup("https://nas.local/");
    let req = Request::Certificate {
        url: "https://nas.local/".to_owned(),
        error: CertError::Final(-201),
        fingerprint: Some([7; 32]),
    };
    p.request(V, RequestId(1), req, now);
    assert!(matches!(
        p.front(V, now).map(|f| &f.kind),
        Some(PromptKind::Certificate {
            may_continue: false,
            ..
        })
    ));
}

#[test]
fn dialogs_mute_after_three_and_text_is_cut() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://a.example/");
    let long = "x".repeat(5000);
    for n in 1..=3 {
        let d = Request::Dialog {
            origin: "https://a.example".to_owned(),
            kind: DialogKind::Alert,
            message: long.clone(),
            default: String::new(),
        };
        assert!(p.request(V, RequestId(n), d, now).is_empty());
        match p.front(V, now).map(|f| f.kind.clone()) {
            Some(PromptKind::Dialog { message, .. }) => {
                assert_eq!(message.chars().count(), MAX_PAGE_TEXT)
            }
            other => return Err(format!("{other:?}").into()),
        }
        show_and_choose(&mut p, now, Choice::Allow)?;
    }
    let d = Request::Dialog {
        origin: "https://a.example".to_owned(),
        kind: DialogKind::Alert,
        message: "4".to_owned(),
        default: String::new(),
    };
    assert_eq!(
        p.request(V, RequestId(4), d, now),
        vec![Action::Answer(RequestId(4), Answer::Deny)]
    );
    Ok(())
}

#[test]
fn cross_site_subresource_auth_cancelled() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://a.example/");
    let auth = |origin: &str| Request::Auth {
        origin: origin.to_owned(),
        host: "h".to_owned(),
        realm: "r".repeat(500),
        proxy: false,
    };
    assert_eq!(
        p.request(V, RequestId(1), auth("https://evil.example"), now),
        vec![Action::Answer(RequestId(1), Answer::Deny)]
    );
    p.request(V, RequestId(2), auth("https://a.example"), now);
    match p.front(V, now).map(|f| f.kind.clone()) {
        Some(PromptKind::Auth { realm, .. }) => assert_eq!(realm.len(), MAX_REALM),
        other => return Err(format!("{other:?}").into()),
    }
    Ok(())
}

#[test]
fn external_protocol_rules() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://a.example/");
    let ext = |url: &str| Request::ExternalProtocol {
        url: url.to_owned(),
        scheme: url.split(':').next().unwrap_or_default().to_owned(),
    };
    // No input: refused without a prompt.
    p.request(V, RequestId(1), ext("mailto:x@example.org"), now);
    assert!(p.front(V, now).is_none());
    p.input(V, now);
    p.request(V, RequestId(2), ext("ssh://host"), now);
    assert!(p.front(V, now).is_none(), "forbidden scheme never offered");
    p.input(V, now);
    p.request(V, RequestId(3), ext("mailto:x@example.org"), now);
    assert_eq!(
        show_and_choose(&mut p, now, Choice::Allow)?,
        vec![Action::Launch {
            url: "mailto:x@example.org".to_owned()
        }]
    );
    assert_eq!(
        external_target(&format!("mailto:{}", "a".repeat(3000))),
        None
    );
    assert_eq!(external_target("javascript:alert(1)"), None);
    Ok(())
}

#[test]
fn notifications_capped_per_site() {
    let now = Instant::now();
    let mut stored = Permissions::default();
    stored.remember("https://a.example", Kind::Notifications, Decision::Allow);
    let mut p = Prompts::new(stored, now);
    for _ in 0..NOTIFICATIONS_PER_MINUTE {
        assert!(p.notification_allowed(V, "https://a.example", now));
    }
    assert!(!p.notification_allowed(V, "https://a.example", now));
    assert!(p.notification_allowed(V, "https://a.example", now + Duration::from_secs(61)));
    assert!(
        !p.notification_allowed(ViewId(2), "https://b.example", now),
        "no permission"
    );
    let (title, body) = notification_text("https://a.example", &"t".repeat(500), "hi");
    assert_eq!(title.len(), NOTIFICATION_TITLE);
    assert!(body.ends_with("https://a.example"));
}

#[test]
fn bridge_notification_request_asks_then_answers_the_frame(
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://chat.example/");
    assert!(p.ask_notifications(V, "f1".to_owned(), now).is_empty());
    assert!(
        p.ask_notifications(V, "f1".to_owned(), now).is_empty(),
        "one prompt at a time"
    );
    let actions = show_and_choose(&mut p, now, Choice::AllowAlways)?;
    assert!(actions.contains(&Action::SavePermissions));
    assert!(actions.contains(&Action::NotifyAnswer {
        view: V,
        frame: "f1".to_owned(),
        granted: true
    }));
    assert_eq!(
        p.ask_notifications(V, "f2".to_owned(), now),
        vec![Action::NotifyAnswer {
            view: V,
            frame: "f2".to_owned(),
            granted: true
        }]
    );
    assert!(p.notification_allowed(V, "https://chat.example", now));
    Ok(())
}

#[test]
fn refused_bridge_notification_answers_once() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://chat.example/");
    p.ask_notifications(V, "f1".to_owned(), now);
    let actions = show_and_choose(&mut p, now, Choice::Deny)?;
    assert_eq!(
        actions,
        vec![Action::NotifyAnswer {
            view: V,
            frame: "f1".to_owned(),
            granted: false
        }]
    );
    Ok(())
}

#[test]
fn screen_sheet_answers_the_frame_and_stores_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://meet.example/");
    p.ask_screen(V, "f1".to_owned(), now);
    let actions = show_and_choose(&mut p, now, Choice::AllowAlways)?;
    assert_eq!(
        actions,
        vec![Action::ShareAnswer {
            view: V,
            frame: "f1".to_owned(),
            granted: false
        }],
        "no always"
    );
    p.ask_screen(V, "f1".to_owned(), now);
    let actions = show_and_choose(&mut p, now, Choice::Allow)?;
    assert_eq!(
        actions,
        vec![Action::ShareAnswer {
            view: V,
            frame: "f1".to_owned(),
            granted: true
        }]
    );
    assert_eq!(p.permissions(), &Permissions::default());
    Ok(())
}

fn ext(url: &str) -> Request {
    Request::ExternalProtocol {
        url: url.to_owned(),
        scheme: url.split(':').next().unwrap_or_default().to_owned(),
    }
}

#[test]
fn remembered_external_protocol_covers_its_scheme_only() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://a.example/");
    p.input(V, now);
    p.request(V, RequestId(1), ext("mailto:x@example.org"), now);
    let actions = show_and_choose(&mut p, now, Choice::AllowAlways)?;
    assert!(actions.contains(&Action::SaveProtocols));
    assert!(!actions.contains(&Action::SavePermissions));
    p.input(V, now);
    assert!(p
        .request(V, RequestId(2), ext("mailto:y@example.org"), now)
        .contains(&Action::Launch {
            url: "mailto:y@example.org".to_owned()
        }));
    p.input(V, now);
    let magnet = p.request(V, RequestId(3), ext("magnet:?xt=urn:btih:abc"), now);
    assert!(
        !magnet.iter().any(|a| matches!(a, Action::Launch { .. })),
        "another scheme is asked again"
    );
    match p.front(V, now).map(|f| f.kind.clone()) {
        Some(PromptKind::ExternalProtocol { scheme, .. }) => assert_eq!(scheme, "magnet"),
        other => return Err(format!("{other:?}").into()),
    }
    Ok(())
}

#[test]
fn old_site_wide_external_protocol_entry_grants_nothing() -> Result<(), Box<dyn std::error::Error>>
{
    let now = Instant::now();
    let mut stored = Permissions::default();
    stored.remember("https://a.example", Kind::ExternalProtocol, Decision::Allow);
    let mut p = Prompts::new(stored, now);
    p.committed(V, "https://a.example/");
    p.input(V, now);
    let actions = p.request(V, RequestId(1), ext("mailto:x@example.org"), now);
    assert!(!actions.iter().any(|a| matches!(a, Action::Launch { .. })));
    assert!(p.front(V, now).is_some(), "asked instead");
    Ok(())
}

#[test]
fn scheme_must_match_the_url() {
    let (mut p, now) = setup("https://a.example/");
    p.input(V, now);
    let spoofed = Request::ExternalProtocol {
        url: "magnet:?xt=urn:btih:abc".to_owned(),
        scheme: "mailto".to_owned(),
    };
    p.request(V, RequestId(1), spoofed, now);
    assert!(p.front(V, now).is_none());
}

#[test]
fn prompt_queues_deduped_and_capped() {
    let (mut p, now) = setup("https://a.example/");
    let popup = |n: u64| Request::NewWindow {
        url: format!("https://a.example/{n}"),
        gesture: false,
        background: false,
        popup: true,
    };
    for n in 0..50 {
        p.request(V, RequestId(n), popup(n), now);
    }
    let unload = Request::BeforeUnload { reload: false };
    assert!(
        p.request(V, RequestId(100), unload.clone(), now).is_empty(),
        "the first waits"
    );
    assert_eq!(
        p.request(V, RequestId(101), unload, now),
        vec![Action::Answer(RequestId(101), Answer::Deny)],
        "a second of the kind is refused"
    );
    let mut answers = Vec::new();
    for n in 0..(MAX_OPEN_PER_VIEW as u64 + 5) {
        let req = Request::Auth {
            origin: "https://a.example".to_owned(),
            host: "a.example".to_owned(),
            realm: format!("r{n}"),
            proxy: false,
        };
        answers.extend(p.request(V, RequestId(200 + n), req, now));
    }
    let mut queued = 0;
    while let Some(id) = p.front(V, now).map(|f| f.id) {
        p.choose(id, Choice::Deny, now + ARM_AFTER);
        queued += 1;
    }
    // Popup and unload hold two places; auth took the rest of the cap.
    assert_eq!(queued, MAX_OPEN_PER_VIEW);
    assert_eq!(
        answers.len(),
        7,
        "auth requests past the cap refused at once"
    );
}

#[test]
fn once_notification_grant_lasts_the_visit() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://chat.example/");
    p.ask_notifications(V, "f1".to_owned(), now);
    let actions = show_and_choose(&mut p, now, Choice::Allow)?;
    assert!(!actions.contains(&Action::SavePermissions), "not stored");
    assert!(p.notification_allowed(V, "https://chat.example", now));
    assert!(
        !p.notification_allowed(ViewId(2), "https://chat.example", now),
        "another tab has no grant"
    );
    assert_eq!(
        p.ask_notifications(V, "f2".to_owned(), now),
        vec![Action::NotifyAnswer {
            view: V,
            frame: "f2".to_owned(),
            granted: true
        }]
    );
    p.committed(V, "https://chat.example/other");
    assert!(
        !p.notification_allowed(V, "https://chat.example", now),
        "a navigation ends it"
    );
    Ok(())
}

#[test]
fn cross_site_frame_alert_names_the_frame() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://news.example.org/");
    let alert = Request::Dialog {
        origin: "https://ads.example.net/x".to_owned(),
        kind: DialogKind::Alert,
        message: "hi".to_owned(),
        default: String::new(),
    };
    p.request(V, RequestId(1), alert, now);
    assert_eq!(
        p.front(V, now).map(|f| f.site.clone()).ok_or("no sheet")?,
        "https://example.net"
    );
    Ok(())
}

#[test]
fn expired_frame_prompts_answer_the_frame() {
    let (mut p, now) = setup("https://meet.example/");
    p.ask_screen(V, "f1".to_owned(), now);
    p.ask_notifications(V, "f2".to_owned(), now);
    let actions = p.expire(now + EXPIRE_AFTER);
    assert!(actions.contains(&Action::ShareAnswer {
        view: V,
        frame: "f1".to_owned(),
        granted: false
    }));
    assert!(actions.contains(&Action::NotifyAnswer {
        view: V,
        frame: "f2".to_owned(),
        granted: false
    }));
}

fn with_rules(url: &str, rules: Rules) -> (Prompts, Instant) {
    let (mut p, now) = setup(url);
    assert!(p.set_rules(rules).is_empty());
    (p, now)
}

/// Every setting at the value given to the kinds that may be allowed.
fn all(rule: Permission) -> Rules {
    Rules {
        camera: rule,
        microphone: rule,
        notifications: rule,
        ..Rules::default()
    }
}

fn media(kinds: &[PermissionKind]) -> Request {
    Request::Permission {
        origin: "https://a.example".to_owned(),
        kinds: kinds.to_vec(),
    }
}

/// Granted or refused without a sheet; `None` when the sheet shows.
fn unasked(p: &mut Prompts, kind: Kind, now: Instant) -> Option<bool> {
    let actions = match kind {
        Kind::Camera => p.request(V, RequestId(1), media(&[PermissionKind::Camera]), now),
        Kind::Microphone => p.request(V, RequestId(1), media(&[PermissionKind::Microphone]), now),
        Kind::Notifications => p.ask_notifications(V, "f".to_owned(), now),
        Kind::ClipboardRead => p.ask_clipboard(V, "f".to_owned(), false, now),
        _ => Vec::new(),
    };
    let answer = actions.iter().find_map(|a| match a {
        Action::Answer(_, answer) => Some(*answer == Answer::Allow),
        Action::NotifyAnswer { granted, .. } | Action::ClipboardAnswer { granted, .. } => {
            Some(*granted)
        }
        _ => None,
    });
    assert_eq!(answer.is_none(), p.front(V, now).is_some(), "{kind:?}");
    answer
}

const ASKED: [Kind; 4] = [
    Kind::Camera,
    Kind::Microphone,
    Kind::Notifications,
    Kind::ClipboardRead,
];

#[test]
fn block_never_prompts_and_is_no_refusal_of_the_person() {
    for kind in ASKED {
        let (mut p, now) = with_rules("https://a.example/", all(Permission::Block));
        for _ in 0..5 {
            assert_eq!(unasked(&mut p, kind, now), Some(false), "{kind:?}");
        }
        p.set_rules(Rules {
            clipboard_read: Guarded::Ask,
            ..Rules::default()
        });
        assert_eq!(unasked(&mut p, kind, now), None, "{kind:?} asks again");
    }
}

#[test]
fn allow_answers_authentic_pages_only() {
    for (url, wanted) in [
        ("https://a.example/", Some(true)),
        ("http://localhost:8080/", Some(true)),
        ("http://a.example/", None),
        ("http://192.168.1.1/", None),
    ] {
        let (mut p, now) = with_rules(url, all(Permission::Allow));
        assert_eq!(unasked(&mut p, Kind::Notifications, now), wanted, "{url}");
        let held = p.notifications_held(url);
        assert_eq!(held, wanted, "{url}");
    }
    let (mut p, now) = with_rules("https://a.example/", all(Permission::Allow));
    for kind in [Kind::Camera, Kind::Microphone] {
        assert_eq!(unasked(&mut p, kind, now), Some(true), "{kind:?}");
    }
    assert!(p.notification_allowed(V, "https://a.example", now));
    assert!(!p.notification_allowed(V, "https://b.example", now));
    // Another site's frame is still refused.
    let cross = p.request(V, RequestId(2), mic("https://ads.example.net"), now);
    assert_eq!(cross, vec![Action::Answer(RequestId(2), Answer::Deny)]);
}

#[test]
fn allow_never_reaches_a_kind_fixed_by_decision() {
    let (mut p, now) = with_rules("https://a.example/", all(Permission::Allow));
    assert_eq!(unasked(&mut p, Kind::ClipboardRead, now), Some(false));
    assert!(p.ask_screen(V, "f".to_owned(), now).is_empty());
    assert_eq!(
        p.front(V, now).map(|f| f.kind.clone()),
        Some(PromptKind::Screen),
        "a share is always asked"
    );
    // An empty request, as an unknown kind would leave it, is refused.
    let none = p.request(V, RequestId(3), media(&[]), now);
    assert_eq!(none, vec![Action::Answer(RequestId(3), Answer::Deny)]);
}

#[test]
fn a_stored_decision_beats_the_default() {
    let site = "https://a.example";
    for (rule, stored, wanted) in [
        (Permission::Allow, Decision::Deny, false),
        (Permission::Block, Decision::Allow, true),
    ] {
        for kind in ASKED {
            let now = Instant::now();
            let mut file = Permissions::default();
            file.remember(site, kind, stored);
            let mut p = Prompts::new(file, now);
            p.set_rules(all(rule));
            p.committed(V, "https://a.example/");
            assert_eq!(unasked(&mut p, kind, now), Some(wanted), "{kind:?}");
        }
    }
}

#[test]
fn a_block_of_either_blocks_camera_with_microphone() {
    use Permission::{Allow, Ask, Block};
    let both = [PermissionKind::Camera, PermissionKind::Microphone];
    for (camera, microphone, wanted) in [
        (Block, Allow, Some(Answer::Deny)),
        (Ask, Block, Some(Answer::Deny)),
        (Allow, Allow, Some(Answer::Allow)),
        (Allow, Ask, None),
        (Ask, Ask, None),
    ] {
        let rules = Rules {
            camera,
            microphone,
            ..Rules::default()
        };
        let (mut p, now) = with_rules("https://a.example/", rules);
        let actions = p.request(V, RequestId(1), media(&both), now);
        assert_eq!(p.front(V, now).is_some(), wanted.is_none());
        let wanted: Vec<Action> = wanted
            .map(|a| Action::Answer(RequestId(1), a))
            .into_iter()
            .collect();
        assert_eq!(actions, wanted, "{camera:?} {microphone:?}");
    }
}

#[test]
fn silence_follows_the_setting() -> Result<(), Box<dyn std::error::Error>> {
    for (silence_after, sheets) in [
        (SilenceAfter::One, 1),
        (SilenceAfter::Three, 3),
        (SilenceAfter::Never, 6),
    ] {
        let rules = Rules {
            silence_after,
            ..Rules::default()
        };
        let (mut p, now) = with_rules("https://a.example/", rules);
        let mut shown = 0;
        for _ in 0..6 {
            if unasked(&mut p, Kind::Camera, now).is_none() {
                shown += 1;
                show_and_choose(&mut p, now, Choice::Deny)?;
            }
        }
        assert_eq!(shown, sheets, "{silence_after:?}");
    }
    Ok(())
}

#[test]
fn clipboard_read_is_asked_every_time_unless_always() -> Result<(), Box<dyn std::error::Error>> {
    let rules = Rules {
        clipboard_read: Guarded::Ask,
        ..Rules::default()
    };
    let answered = |granted| Action::ClipboardAnswer {
        view: V,
        frame: "f".to_owned(),
        images: false,
        granted,
    };
    let (mut p, now) = with_rules("https://a.example/", rules);
    assert_eq!(unasked(&mut p, Kind::ClipboardRead, now), None);
    assert_eq!(
        show_and_choose(&mut p, now, Choice::Allow)?,
        vec![answered(true)]
    );
    assert_eq!(unasked(&mut p, Kind::ClipboardRead, now), None, "once");
    assert_eq!(
        show_and_choose(&mut p, now, Choice::Deny)?,
        vec![answered(false)]
    );
    assert_eq!(unasked(&mut p, Kind::ClipboardRead, now), None);
    let always = show_and_choose(&mut p, now, Choice::AllowAlways)?;
    assert_eq!(always, vec![Action::SavePermissions, answered(true)]);
    assert_eq!(unasked(&mut p, Kind::ClipboardRead, now), Some(true));
    Ok(())
}

fn opened(p: &mut Prompts, view: ViewId, gesture: bool, popup: bool, now: Instant) -> bool {
    let request = Request::NewWindow {
        url: "https://b.example/".to_owned(),
        gesture,
        background: false,
        popup,
    };
    p.request(view, RequestId(1), request, now)
        .iter()
        .any(|a| matches!(a, Action::OpenTab { .. }))
}

#[test]
fn blocked_popups_offer_to_open_once_and_spare_links() -> Result<(), Box<dyn std::error::Error>> {
    let rules = Rules {
        popups: Popups::Block,
        ..Rules::default()
    };
    let (mut p, now) = with_rules("https://a.example/", rules);
    p.input(V, now);
    assert!(!opened(&mut p, V, true, true, now), "not even after input");
    let once = show_and_choose(&mut p, now, Choice::Allow)?;
    assert!(matches!(once.as_slice(), [Action::OpenTab { .. }]));
    assert!(
        opened(&mut p, V, true, false, now),
        "a middle click on a link"
    );
    Ok(())
}

#[test]
fn allowed_popups_open_without_input_up_to_the_cap() {
    let rules = Rules {
        popups: Popups::Allow,
        ..Rules::default()
    };
    let (mut p, now) = with_rules("https://a.example/", rules);
    assert!(!opened(&mut p, V, false, false, now), "only pop-ups");
    for _ in 0..POPUPS_PER_MINUTE {
        assert!(opened(&mut p, V, false, true, now));
    }
    assert!(!opened(&mut p, V, false, true, now));
    p.input(V, now);
    assert!(opened(&mut p, V, true, true, now), "a click still opens");
    let mut in_all = POPUPS_PER_MINUTE;
    for n in 0..1000 {
        in_all += usize::from(opened(&mut p, ViewId(10 + n), false, true, now));
    }
    assert_eq!(
        in_all, POPUPS_PER_MINUTE_IN_ALL,
        "tabs opening tabs run out"
    );
    assert!(opened(&mut p, V, false, true, now + MINUTE));
    let script = Request::NewWindow {
        url: "javascript:alert(1)".to_owned(),
        gesture: false,
        background: false,
        popup: true,
    };
    assert_eq!(
        p.request(V, RequestId(2), script, now + MINUTE),
        vec![Action::Answer(RequestId(2), Answer::Deny)]
    );
}

#[test]
fn external_apps_never_ignores_what_was_remembered() {
    let now = Instant::now();
    let mut protocols = Protocols::default();
    protocols.remember("https://a.example", "mailto", Decision::Allow);
    let mut p = Prompts::new(Permissions::default(), now).with_protocols(protocols);
    p.committed(V, "https://a.example/");
    let mut launched = |external_apps| {
        p.set_rules(Rules {
            external_apps,
            ..Rules::default()
        });
        p.input(V, now);
        let actions = p.request(V, RequestId(1), ext("mailto:x@example.org"), now);
        assert!(p.front(V, now).is_none());
        actions.iter().any(|a| matches!(a, Action::Launch { .. }))
    };
    assert!(!launched(ExternalApps::Never));
    assert!(launched(ExternalApps::Ask));
}

#[test]
fn a_new_block_ends_what_waits_and_the_once_grants() -> Result<(), Box<dyn std::error::Error>> {
    let (mut p, now) = setup("https://a.example/");
    p.ask_notifications(V, "f".to_owned(), now);
    show_and_choose(&mut p, now, Choice::Allow)?;
    assert!(p.notification_allowed(V, "https://a.example", now));
    p.request(V, RequestId(4), media(&[PermissionKind::Camera]), now);
    p.ask_screen(V, "s".to_owned(), now);
    let ended = p.set_rules(Rules {
        screen_share: ScreenShare::Block,
        ..all(Permission::Block)
    });
    assert_eq!(
        ended,
        vec![
            Action::Answer(RequestId(4), Answer::Deny),
            Action::ShareAnswer {
                view: V,
                frame: "s".to_owned(),
                granted: false
            }
        ]
    );
    assert!(p.front(V, now).is_none());
    assert!(!p.notification_allowed(V, "https://a.example", now));
    Ok(())
}

#[test]
fn rows_list_and_forget_each_decision() -> Result<(), Box<dyn std::error::Error>> {
    let now = Instant::now();
    let (a, b) = ("https://a.example", "https://b.example");
    let mut stored = Permissions::default();
    stored.remember(b, Kind::Camera, Decision::Deny);
    stored.remember(a, Kind::Camera, Decision::Allow);
    stored.remember(a, Kind::Notifications, Decision::Allow);
    // Never read, so never shown.
    stored.remember(a, Kind::ExternalProtocol, Decision::Allow);
    let mut protocols = Protocols::default();
    protocols.remember(a, "mailto", Decision::Allow);
    let mut p = Prompts::new(stored, now).with_protocols(protocols);
    p.committed(V, "https://a.example/");
    let rows = p.site_rows();
    let row = |site: &str, what, allowed| SiteRow {
        site: site.to_owned(),
        what,
        allowed,
    };
    assert_eq!(
        rows,
        vec![
            row(a, What::Kind(Kind::Camera), true),
            row(a, What::Kind(Kind::Notifications), true),
            row(a, What::Protocol("mailto".to_owned()), true),
            row(b, What::Kind(Kind::Camera), false),
        ]
    );
    assert!(p.notification_allowed(V, a, now));
    assert_eq!(p.forget_row(&rows[1].key()), vec![Action::SavePermissions]);
    assert!(!p.notification_allowed(V, a, now), "the grant ends at once");
    assert_eq!(p.forget_row(&rows[2].key()), vec![Action::SaveProtocols]);
    assert_eq!(p.forget_row(&rows[2].key()), vec![], "already gone");
    assert_eq!(p.site_rows(), vec![rows[0].clone(), rows[3].clone()]);
    assert_eq!(
        unasked(&mut p, Kind::Camera, now),
        Some(true),
        "the others stay"
    );
    p.forget_all();
    assert_eq!(p.site_rows(), vec![]);
    assert_eq!(p.permissions(), &Permissions::default());
    assert_eq!(unasked(&mut p, Kind::Camera, now), None, "asked again");
    Ok(())
}

type Checked = Result<(), Box<dyn std::error::Error>>;

fn cert(url: &str, error: CertError, sha256: u8) -> Request {
    Request::Certificate {
        url: url.to_owned(),
        error,
        fingerprint: Some([sha256; 32]),
    }
}

fn cert_rules(certificates: Certificates, certificate_memory: CertificateMemory) -> Rules {
    Rules {
        certificates,
        certificate_memory,
        ..Rules::default()
    }
}

/// Prompts that remember `host` with certificate 1 since `age` seconds.
fn remembering(host: &str, age: u64) -> (Prompts, Instant) {
    let mut kept = certs::Remembered::default();
    kept.remember(host, [1; 32], certs::now_secs() - age);
    let (p, now) = setup("https://a.example/");
    (p.with_certs(kept), now)
}

fn may_continue(p: &mut Prompts, now: Instant) -> Option<bool> {
    match p.front(V, now).map(|f| &f.kind) {
        Some(PromptKind::Certificate { may_continue, .. }) => Some(*may_continue),
        _ => None,
    }
}

const ALLOWED: Action = Action::Answer(RequestId(1), Answer::Allow);

#[test]
fn a_revoked_certificate_fails_in_every_mode() -> Checked {
    let revoked = CertError::Final(-206);
    for mode in [Certificates::Never, Certificates::Local, Certificates::Any] {
        for memory in [
            CertificateMemory::Tab,
            CertificateMemory::Week,
            CertificateMemory::Always,
        ] {
            for host in ["nas.lan", "bank.example"] {
                let (mut p, now) = remembering(host, 0);
                p.set_rules(cert_rules(mode, memory));
                let url = format!("https://{host}/");
                // The tab already holds an exception for this certificate.
                assert!(p.certs.allow_any(V.0, &Url::parse(&url)?, [1; 32]));
                assert!(p
                    .request(V, RequestId(1), cert(&url, revoked, 1), now)
                    .is_empty());
                assert_eq!(may_continue(&mut p, now), Some(false), "{mode:?} {host}");
                assert_eq!(
                    show_and_choose(&mut p, now, Choice::Allow)?,
                    vec![Action::Answer(RequestId(1), Answer::Deny)]
                );
            }
        }
    }
    Ok(())
}

#[test]
fn the_certificate_setting_says_which_hosts_may_pass() -> Checked {
    for (mode, host, want) in [
        (Certificates::Never, "nas.lan", false),
        (Certificates::Never, "bank.example", false),
        (Certificates::Local, "nas.lan", true),
        (Certificates::Local, "bank.example", false),
        (Certificates::Any, "nas.lan", true),
        (Certificates::Any, "bank.example", true),
    ] {
        for error in [CertError::Date, CertError::Name, CertError::Authority] {
            let url = format!("https://{host}/");
            let (mut p, now) = setup(&url);
            p.set_rules(cert_rules(mode, CertificateMemory::Tab));
            p.request(V, RequestId(1), cert(&url, error, 1), now);
            assert_eq!(may_continue(&mut p, now), Some(want), "{mode:?} {host}");
            let answers = show_and_choose(&mut p, now, Choice::Allow)?;
            assert_eq!(answers.contains(&ALLOWED), want, "{mode:?} {host}");
            assert_eq!(p.on_cert_exception(V), want);
            assert!(!answers.contains(&Action::SaveCerts), "the tab's only");
        }
    }
    // Without a fingerprint there is nothing to tell the next one apart by.
    let (mut p, now) = setup("https://nas.lan/");
    p.set_rules(cert_rules(Certificates::Any, CertificateMemory::Always));
    let bare = Request::Certificate {
        url: "https://nas.lan/".to_owned(),
        error: CertError::Date,
        fingerprint: None,
    };
    p.request(V, RequestId(1), bare, now);
    assert_eq!(may_continue(&mut p, now), Some(false));
    Ok(())
}

#[test]
fn a_remembered_certificate_passes_and_keeps_the_tab_marked() -> Checked {
    const DAY: u64 = 86400;
    use CertificateMemory::{Always, Tab, Week};
    use Certificates::{Any, Local, Never};
    for (mode, memory, host, age, sha256, passes) in [
        (Local, Week, "nas.lan", 6 * DAY, 1, true),
        (Local, Week, "nas.lan", 8 * DAY, 1, false),
        (Local, Always, "nas.lan", 800 * DAY, 1, true),
        (Local, Always, "nas.lan", 0, 2, false),
        (Local, Always, "bank.example", 0, 1, false),
        (Any, Always, "bank.example", 0, 1, true),
        (Never, Always, "nas.lan", 0, 1, false),
        (Local, Tab, "nas.lan", 0, 1, false),
    ] {
        let (mut p, now) = remembering(host, age);
        p.set_rules(cert_rules(mode, memory));
        let request = cert(&format!("https://{host}/"), CertError::Date, sha256);
        let actions = p.request(V, RequestId(1), request, now);
        let case = format!("{mode:?} {memory:?} {host} {age} {sha256}");
        assert_eq!(actions == vec![ALLOWED], passes, "{case}");
        assert_eq!(p.on_cert_exception(V), passes, "{case}");
    }
    Ok(())
}

#[test]
fn passing_an_error_is_remembered_only_when_asked_to() -> Checked {
    let (mut p, now) = setup("https://nas.lan/");
    p.set_rules(cert_rules(Certificates::Local, CertificateMemory::Week));
    let request = || cert("https://nas.lan/", CertError::Date, 1);
    p.request(V, RequestId(1), request(), now);
    assert_eq!(
        show_and_choose(&mut p, now, Choice::Allow)?,
        vec![Action::SaveCerts, ALLOWED]
    );
    p.closed(V);
    let other = ViewId(2);
    p.committed(other, "https://a.example/");
    assert_eq!(p.request(other, RequestId(1), request(), now), [ALLOWED]);
    // Back to "until the tab closes": forgotten, and the engine asks again.
    assert_eq!(
        p.set_rules(Rules::default()),
        vec![Action::ClearCertExceptions, Action::SaveCerts]
    );
    p.closed(other);
    assert!(p.request(V, RequestId(1), request(), now).is_empty());
    Ok(())
}

#[test]
fn a_change_of_setting_reaches_the_open_interstitial() {
    let (mut p, now) = setup("https://nas.lan/");
    p.request(
        V,
        RequestId(1),
        cert("https://nas.lan/", CertError::Date, 1),
        now,
    );
    assert_eq!(may_continue(&mut p, now), Some(true));
    p.set_rules(cert_rules(Certificates::Never, CertificateMemory::Tab));
    assert_eq!(may_continue(&mut p, now), Some(false));
}

#[test]
fn a_blocked_listed_page_has_no_way_through() -> Checked {
    let request = || Request::Phishing {
        url: "https://evil.example/".to_owned(),
    };
    let block = Rules {
        phishing: Phishing::Block,
        ..Rules::default()
    };
    // Set before the page, and while its sheet is open.
    for before in [true, false] {
        let (mut p, now) = setup("https://a.example/");
        if before {
            p.set_rules(block);
        }
        p.request(V, RequestId(1), request(), now);
        p.set_rules(block);
        assert!(matches!(
            p.front(V, now).map(|f| &f.kind),
            Some(PromptKind::PhishingBlocked { .. })
        ));
        assert_eq!(
            show_and_choose(&mut p, now, Choice::Allow)?,
            vec![Action::Answer(RequestId(1), Answer::Deny)]
        );
    }
    let (mut p, now) = setup("https://a.example/");
    p.request(V, RequestId(1), request(), now);
    assert_eq!(show_and_choose(&mut p, now, Choice::Allow)?, vec![ALLOWED]);
    Ok(())
}

fn floats(p: &mut Prompts, now: Instant) -> bool {
    p.request(V, RequestId(1), Request::Float, now)
        .contains(&Action::Float { view: V })
}

#[test]
fn a_floating_window_needs_the_person() {
    let (mut p, now) = setup("https://a.example/");
    let after = |ms| now + Duration::from_millis(ms);
    assert!(!floats(&mut p, now), "a page alone");
    p.input(V, now);
    assert!(floats(&mut p, after(900)));
    assert!(!floats(&mut p, after(900)), "one for each input");
    p.input(V, now);
    assert!(!floats(&mut p, after(1_100)));
    // Asked from Berilo's own controls: longer, and once.
    p.float_asked(V, after(5_000));
    assert!(floats(&mut p, after(6_900)));
    assert!(!floats(&mut p, after(6_900)));
    p.float_asked(V, after(8_000));
    assert!(!floats(&mut p, after(10_100)));
    p.float_asked(ViewId(99), after(11_000));
    assert!(!floats(&mut p, after(11_000)), "another page's");
}

#[test]
fn blocked_popups_leave_only_berilos_own_floating_window() {
    let rules = Rules {
        popups: Popups::Block,
        ..Rules::default()
    };
    let (mut p, now) = with_rules("https://a.example/", rules);
    p.input(V, now);
    assert!(!floats(&mut p, now));
    p.float_asked(V, now);
    assert!(floats(&mut p, now));
}
