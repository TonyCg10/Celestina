//! Prompt policy tests: gestures, stored decisions, expiry, arming.

use std::time::{Duration, Instant};

use berilo_core::permissions::{Decision, Kind, Permissions};
use berilo_engine::{Answer, CertError, DialogKind, PermissionKind, Request, RequestId, ViewId};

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
