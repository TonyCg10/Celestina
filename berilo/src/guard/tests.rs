//! Guard tests: sheets, downloads, shield and dark switches over fake files.

use std::time::Duration;

use berilo_engine::DialogKind;

use super::*;

const A: ViewId = ViewId(1);
const B: ViewId = ViewId(2);

fn guard() -> (Guard, Instant) {
    let now = Instant::now();
    let mut guard = Guard::new(now);
    guard.loaded(Loaded::default(), now);
    (guard, now)
}

fn at(guard: &mut Guard, view: ViewId, url: &str, now: Instant) {
    guard.on_event(
        &EngineEvent::Url {
            view,
            url: url.to_owned(),
        },
        now,
    );
}

fn dialog(view: ViewId, id: u64) -> EngineEvent {
    EngineEvent::Request {
        view,
        id: RequestId(id),
        request: Request::Dialog {
            origin: "https://a.example".to_owned(),
            kind: DialogKind::Alert,
            message: "hola".to_owned(),
            default: String::new(),
        },
    }
}

fn download(view: ViewId, id: u64) -> EngineEvent {
    EngineEvent::Request {
        view,
        id: RequestId(id),
        request: Request::Download {
            id: DownloadId(id as u32),
            url: "https://a.example/f.zip".to_owned(),
            original_url: "https://a.example/f.zip".to_owned(),
            suggested_name: "f.zip".to_owned(),
            mime: "application/zip".to_owned(),
            total: Some(10),
        },
    }
}

#[test]
fn background_dialog_marks_tab() -> Result<(), Box<dyn std::error::Error>> {
    let (mut guard, now) = guard();
    at(&mut guard, A, "https://a.example/", now);
    at(&mut guard, B, "https://a.example/other", now);
    assert!(guard.on_event(&dialog(B, 7), now).is_empty());
    assert!(guard.waiting(B));
    assert!(!guard.waiting(A));
    // The tab in front shows nothing; the background one keeps its sheet.
    assert!(guard.sheet(A, now).is_none());
    let sheet = guard
        .sheet(B, now)
        .ok_or("a sheet for the background tab")?;
    assert_eq!(sheet.site, "a.example");
    assert!(!sheet.armed);
    Ok(())
}

#[test]
fn buttons_ignore_input_until_armed_then_answer() -> Result<(), Box<dyn std::error::Error>> {
    let (mut guard, now) = guard();
    at(&mut guard, A, "https://a.example/", now);
    guard.on_event(&dialog(A, 7), now);
    let sheet = guard.sheet(A, now).ok_or("sheet")?;
    assert!(guard
        .choose(sheet.id, Choice::Allow, now + Duration::from_millis(100))
        .is_empty());
    let later = now + ARM_AFTER;
    assert!(guard.sheet(A, later).is_some_and(|s| s.armed));
    assert_eq!(
        guard.choose(sheet.id, Choice::Allow, later),
        vec![Task::Answer(RequestId(7), Answer::Allow)]
    );
    assert!(!guard.waiting(A));
    Ok(())
}

#[test]
fn navigating_away_refuses_the_open_sheet() {
    let (mut guard, now) = guard();
    at(&mut guard, A, "https://a.example/", now);
    guard.on_event(&dialog(A, 7), now);
    let tasks = guard.on_event(
        &EngineEvent::Url {
            view: A,
            url: "https://b.example/".to_owned(),
        },
        now,
    );
    assert!(tasks.contains(&Task::Answer(RequestId(7), Answer::Deny)));
}

#[test]
fn download_second_without_input_asks() -> Result<(), Box<dyn std::error::Error>> {
    let (mut guard, now) = guard();
    at(&mut guard, A, "https://a.example/", now);
    guard.input(A, now);
    let first = guard.on_event(&download(A, 1), now);
    assert!(matches!(first.as_slice(), [Task::Reserve(job)] if job.download == DownloadId(1)));
    assert!(guard.on_event(&download(A, 2), now).is_empty());
    let sheet = guard.sheet(A, now).ok_or("the confirmation sheet")?;
    assert!(matches!(sheet.kind, SheetKind::Download { .. }));
    // Unarmed buttons do nothing; armed, "Descargar" reserves the file.
    assert!(guard.choose(sheet.id, Choice::Allow, now).is_empty());
    let tasks = guard.choose(sheet.id, Choice::Allow, now + ARM_AFTER);
    assert!(matches!(tasks.as_slice(), [Task::Reserve(job)] if job.download == DownloadId(2)));
    // Real input lets the next one through.
    guard.input(A, now);
    assert!(matches!(
        guard.on_event(&download(A, 3), now).as_slice(),
        [Task::Reserve(_)]
    ));
    Ok(())
}

#[test]
fn declined_download_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    let (mut guard, now) = guard();
    at(&mut guard, A, "https://a.example/", now);
    guard.on_event(&download(A, 1), now);
    guard.on_event(&download(A, 2), now);
    let sheet = guard.sheet(A, now).ok_or("sheet")?;
    assert_eq!(
        guard.choose(sheet.id, Choice::Deny, now + ARM_AFTER),
        vec![Task::Answer(RequestId(2), Answer::Deny)]
    );
    let again = guard.expire(now + EXPIRE_AFTER);
    assert!(again.is_empty());
    Ok(())
}

#[test]
fn reserved_file_becomes_a_row_and_answers_save_to() {
    let (mut guard, _) = guard();
    let job = ReserveJob {
        view: A,
        request: RequestId(1),
        download: DownloadId(1),
        name: "f.zip".to_owned(),
        mime: String::new(),
        total: Some(10),
    };
    let path = PathBuf::from("/tmp/f.zip");
    let tasks = guard.reserved(job.clone(), Some(path.clone()));
    assert_eq!(
        tasks,
        vec![Task::Answer(RequestId(1), Answer::SaveTo(path))]
    );
    assert_eq!(guard.downloads.rows.len(), 1);
    assert_eq!(guard.ring(), Some(0.0));
    assert_eq!(
        guard.reserved(job, None),
        vec![Task::Answer(RequestId(1), Answer::Deny)]
    );
}

#[test]
fn an_executable_row_only_shows_its_folder() {
    let (mut guard, now) = guard();
    let job = ReserveJob {
        view: A,
        request: RequestId(1),
        download: DownloadId(1),
        name: "x.sh".to_owned(),
        mime: String::new(),
        total: None,
    };
    guard.reserved(job, Some(PathBuf::from("/tmp/x.sh")));
    let done = EngineEvent::Download {
        view: A,
        id: DownloadId(1),
        received: 5,
        total: None,
        state: DownloadState::Done(PathBuf::from("/tmp/x.sh")),
    };
    let tasks = guard.on_event(&done, now);
    assert!(matches!(tasks.as_slice(), [Task::Finish { .. }]));
    guard.classified(Path::new("/tmp/x.sh"), Class::Executable);
    assert!(guard
        .download_action(DownloadId(1), downloads::Action::Open)
        .is_empty());
    assert_eq!(
        guard.download_action(DownloadId(1), downloads::Action::ShowInFolder),
        vec![Task::Reveal(PathBuf::from("/tmp/x.sh"))]
    );
}

#[test]
fn shield_toggle_persists() -> Result<(), Box<dyn std::error::Error>> {
    let now = Instant::now();
    let mut guard = Guard::new(now);
    let loaded = Loaded {
        shield: Some(HashSet::new()),
        ..Loaded::default()
    };
    guard.loaded(loaded, now);
    let blocker = Arc::new(Blocker::new(Arc::new(crate::blocker::Lists::empty())));
    guard.set_blocker(Arc::clone(&blocker));
    at(&mut guard, A, "https://www.example.com/page", now);
    let tasks = guard.set_blocking_off(A, true);
    let site = "https://example.com".to_owned();
    let expected: HashSet<String> = [site].into();
    assert_eq!(tasks, vec![Task::SaveShield(expected.clone())]);
    assert!(blocker.site_off(&Url::parse("https://example.com/")?));
    assert!(guard
        .shield_info(A)
        .is_some_and(|i| i.blocking_off && i.site == "example.com"));
    // What the worker writes comes back on the next start.
    let dir = std::env::temp_dir().join(format!("berilo-guard-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    crate::shield::save(&dir.join(SHIELD_FILE), &expected)?;
    let back = Loaded::read(&dir);
    assert_eq!(back.shield, Some(expected));
    let mut next = Guard::new(now);
    let fresh = Arc::new(Blocker::new(Arc::new(crate::blocker::Lists::empty())));
    next.set_blocker(Arc::clone(&fresh));
    next.loaded(back, now);
    assert!(fresh.site_off(&Url::parse("https://example.com/")?));
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn dark_switch_sends_calls_and_saves() {
    let now = Instant::now();
    let mut guard = Guard::new(now);
    guard.loaded(
        Loaded {
            dark: Some(Dark::new(true, HashSet::new())),
            ..Loaded::default()
        },
        now,
    );
    at(&mut guard, A, "https://example.com/", now);
    let tasks = guard.set_dark_off(A, true);
    assert!(tasks.contains(&Task::Cdp(A, CdpCall::EmulatedColorScheme { dark: false })));
    assert!(tasks.iter().any(
        |t| matches!(t, Task::SaveDark { on: true, off } if off.contains("https://example.com"))
    ));
    assert!(guard.shield_info(A).is_some_and(|i| i.dark_off));
}

#[test]
fn requests_wait_for_the_files_then_replay() {
    let now = Instant::now();
    let mut guard = Guard::new(now);
    at(&mut guard, A, "https://a.example/", now);
    assert!(guard.on_event(&dialog(A, 7), now).is_empty());
    assert!(guard.sheet(A, now).is_none());
    guard.loaded(Loaded::default(), now);
    assert!(guard.sheet(A, now).is_some());
}

#[test]
fn download_folder_rules() {
    let home = Path::new("/home/u");
    let data = Path::new("/home/u/.local/share/berilo");
    let none = |_: &Path| false;
    let only_english = |p: &Path| p == Path::new("/home/u/Downloads");
    assert_eq!(
        download_dir(None, home, data, none),
        PathBuf::from("/home/u/Descargas")
    );
    assert_eq!(
        download_dir(None, home, data, only_english),
        PathBuf::from("/home/u/Downloads")
    );
    assert_eq!(
        download_dir(Some("/home/u/Baja"), home, data, none),
        PathBuf::from("/home/u/Baja")
    );
    for bad in [
        "/home/u/.config/x",
        "/home/u/.local/bin",
        "/home/u/.local/share/applications",
        "rel/dir",
    ] {
        assert_eq!(
            download_dir(Some(bad), home, data, none),
            PathBuf::from("/home/u/Descargas"),
            "{bad}"
        );
    }
}

#[test]
fn bytes_use_a_decimal_comma() {
    assert_eq!(crate::copy::bytes(1_200_000_000), "1,2 GB");
    assert_eq!(crate::copy::bytes(744_000_000), "744 MB");
    assert_eq!(crate::copy::bytes(212_000), "212 KB");
}

/// Chromium's certificate pass covers the whole profile: a second tab on the
/// host never asks, so its error comes from the engine's commit report, and
/// the vault refuses there too (threat model 5.4).
#[test]
fn vault_refuses_on_cert_exception() -> Result<(), Box<dyn std::error::Error>> {
    use berilo_engine::bridge::{BridgeMessage, FormKind, FrameRef};
    let (mut guard, now) = guard();
    at(&mut guard, B, "https://localhost:8443/", now);
    guard.on_event(
        &EngineEvent::Bridge {
            view: B,
            frame: FrameRef {
                id: "f".to_owned(),
                url: "https://localhost:8443/".to_owned(),
                main: true,
            },
            message: BridgeMessage::Form {
                kind: FormKind::Login,
                fields: 2,
            },
        },
        now,
    );
    let target = guard.fill_target(B, false).ok_or("no fill target")?;
    assert_eq!(crate::vault::fill::check(&target), Ok(()));
    guard.on_event(
        &EngineEvent::CertState {
            view: B,
            error: true,
        },
        now,
    );
    assert!(guard.on_cert_exception(B));
    let target = guard.fill_target(B, false).ok_or("no fill target")?;
    assert_eq!(
        crate::vault::fill::check(&target),
        Err(crate::vault::fill::Refusal::CertException)
    );
    guard.on_event(
        &EngineEvent::CertState {
            view: B,
            error: false,
        },
        now,
    );
    assert!(!guard.on_cert_exception(B));
    Ok(())
}

#[test]
fn config_carries_cosmetics_unless_shield_off() -> Result<(), Box<dyn std::error::Error>> {
    let (mut guard, now) = guard();
    let rules = crate::blocker::lists::prepare(
        b"##.ad-banner\nforum.example##div.post:has-text(Sponsored)\n",
        0,
    )?;
    let blocker = Arc::new(Blocker::new(Arc::new(crate::blocker::Lists::build(
        &rules,
        &[],
    ))));
    guard.set_blocker(Arc::clone(&blocker));
    at(&mut guard, A, "https://forum.example/t", now);
    let ready = EngineEvent::FrameReady {
        view: A,
        frame: FrameRef {
            id: "f".to_owned(),
            url: "https://forum.example/t".to_owned(),
            main: true,
        },
    };
    let config = |tasks: Vec<Task>| {
        tasks.into_iter().find_map(|t| match t {
            Task::BridgeSend {
                kind: "config",
                payload,
                ..
            } => serde_json::from_str::<serde_json::Value>(&payload).ok(),
            _ => None,
        })
    };
    let on = config(guard.on_event(&ready, now)).ok_or("no config")?;
    assert!(
        on["css"]
            .as_str()
            .is_some_and(|c| c.contains(".ad-banner {")),
        "{on}"
    );
    assert!(
        on["procedural"][0]
            .as_str()
            .is_some_and(|p| p.contains("Sponsored")),
        "{on}"
    );
    guard.set_blocking_off(A, true);
    let off = config(guard.on_event(&ready, now)).ok_or("no config")?;
    assert_eq!(off["css"], "", "{off}");
    assert_eq!(off["procedural"], serde_json::json!([]), "{off}");
    Ok(())
}
