//! Guard tests: sheets, downloads, shield and dark switches over fake files.

use std::time::Duration;

use berilo_core::{
    download::Class,
    permissions::{Decision, Kind},
};
use berilo_engine::{
    bridge::{FieldKind, FieldRect, ZoomFind, ZoomKind},
    DialogKind, PermissionKind,
};
use berilo_settings::{Guarded, Permission};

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
fn a_gallery_press_asks_no_second_question_and_keeps_images_alone() {
    let (mut guard, now) = guard();
    at(&mut guard, A, "https://a.example/", now);
    let list = r#"[["https://a.example/1.jpg"],["https://a.example/2.jpg"]]"#;
    let choice = berilo_gallery::Choice::new(berilo_gallery::parse(list, "https://a.example/"));
    let folder = berilo_gallery::Target::Site("a.example".to_owned());
    guard.gallery = choice.press().map(|q| (A, folder.clone(), q));
    assert_eq!(
        guard.gallery_due(now).map(|(_, due)| due.len()),
        Some(2),
        "both start at once"
    );
    let image = |id: u64, url: &str, mime: &str| EngineEvent::Request {
        view: A,
        id: RequestId(id),
        request: Request::Download {
            id: DownloadId(id as u32),
            url: url.to_owned(),
            original_url: url.to_owned(),
            suggested_name: "1.jpg".to_owned(),
            mime: mime.to_owned(),
            total: None,
        },
    };
    let first = guard.on_event(&image(1, "https://a.example/1.jpg", "image/jpeg"), now);
    assert!(matches!(first.as_slice(), [Task::Reserve(job)]
        if job.folder.as_ref() == Some(&folder) && !job.gesture));
    assert_eq!(
        guard.on_event(&image(2, "https://a.example/2.jpg", "text/html"), now),
        vec![Task::Answer(RequestId(2), Answer::Deny)]
    );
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
        dangerous: false,
        gesture: true,
        folder: None,
        phone: false,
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
        dangerous: false,
        gesture: true,
        folder: None,
        phone: false,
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
    let program = Finished {
        class: Class::Executable,
        pdf: false,
    };
    guard.classified(Path::new("/tmp/x.sh"), program);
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
    let blocker = Arc::new(Blocker::new(Arc::new(berilo_blocker::Lists::empty())));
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
    berilo_page::shield::save(&dir.join(SHIELD_FILE), &expected)?;
    let back = Loaded::read(&dir);
    assert_eq!(back.shield, Some(expected));
    let mut next = Guard::new(now);
    let fresh = Arc::new(Blocker::new(Arc::new(berilo_blocker::Lists::empty())));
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
    let tasks = guard.set_dark(A, Some(SiteDark::Original));
    assert!(tasks.contains(&Task::Cdp(A, CdpCall::EmulatedColorScheme { dark: false })));
    assert!(tasks.iter().any(
        |t| matches!(t, Task::SaveDark { on: true, sites } if sites.original.contains("https://example.com"))
    ));
    assert!(guard
        .shield_info(A)
        .is_some_and(|i| i.dark == Some(SiteDark::Original)));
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
    assert_eq!(berilo_vault_io::fill::check(&target), Ok(()));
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
        berilo_vault_io::fill::check(&target),
        Err(berilo_vault_io::fill::Refusal::CertException)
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
    let rules = berilo_blocker::lists::prepare(
        b"##.ad-banner\nforum.example##div.post:has-text(Sponsored)\n",
        0,
    )?;
    let blocker = Arc::new(Blocker::new(Arc::new(berilo_blocker::Lists::build(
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

#[test]
fn a_dark_setting_steers_the_pages() {
    use berilo_settings::{DarkMode, Settings};
    let now = Instant::now();
    let mut guard = Guard::new(now);
    guard.loaded(Loaded::default(), now);
    at(&mut guard, A, "https://example.com/", now);
    let with = |dark| Settings {
        dark,
        ..Settings::default()
    };
    let off = guard.apply_settings(&with(DarkMode::Off));
    assert!(off.contains(&Task::Cdp(A, CdpCall::EmulatedColorScheme { dark: false })));
    let always = guard.apply_settings(&with(DarkMode::Always));
    assert!(always.contains(&Task::Cdp(
        A,
        CdpCall::AutoDarkMode {
            enabled: Some(true)
        }
    )));
    let auto = guard.apply_settings(&with(DarkMode::Auto));
    assert!(auto.contains(&Task::Cdp(A, CdpCall::AutoDarkMode { enabled: None })));
    assert!(guard.apply_settings(&with(DarkMode::Auto)).is_empty());
}

#[test]
fn a_listed_dark_site_can_be_taken_off_the_list() {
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
    guard.set_dark(A, Some(SiteDark::Original));
    assert_eq!(
        guard.dark_sites(),
        [("https://example.com".to_owned(), SiteDark::Original)]
    );
    let tasks = guard.set_dark_site("https://example.com", None);
    assert!(guard.dark_sites().is_empty());
    assert!(tasks
        .iter()
        .any(|t| matches!(t, Task::SaveDark { sites, .. } if sites.original.is_empty())));
}

#[test]
fn every_dark_choice_is_listed_and_can_go_back_to_the_setting() {
    let now = Instant::now();
    let mut guard = Guard::new(now);
    guard.loaded(
        Loaded {
            dark: Some(Dark::new(true, HashSet::new())),
            ..Loaded::default()
        },
        now,
    );
    guard.set_dark_site("https://c.com", Some(SiteDark::Dark));
    guard.set_dark_site("https://a.com", Some(SiteDark::Dimmed));
    at(&mut guard, A, "https://b.com/", now);
    guard.set_dark(A, Some(SiteDark::Original));
    let kept = |site: &str, choice| (format!("https://{site}"), choice);
    assert_eq!(
        guard.dark_sites(),
        [
            kept("a.com", SiteDark::Dimmed),
            kept("b.com", SiteDark::Original),
            kept("c.com", SiteDark::Dark)
        ]
    );
    let info = guard.shield_info(A).map(|i| (i.dark, i.dark_setting));
    assert_eq!(info, Some((Some(SiteDark::Original), SiteDark::Dark)));
    guard.set_dark(A, None);
    let info = guard.shield_info(A).map(|i| (i.dark, i.dark_setting));
    assert_eq!(info, Some((None, SiteDark::Dark)));
    assert_eq!(guard.dark_sites().len(), 2);
}

#[test]
fn a_middle_click_set_to_show_opens_in_front() {
    use berilo_settings::{MiddleClick, Settings};
    for (middle_click, behind) in [(MiddleClick::Behind, true), (MiddleClick::Show, false)] {
        let now = Instant::now();
        let mut guard = Guard::new(now);
        guard.loaded(Loaded::default(), now);
        guard.apply_settings(&Settings {
            middle_click,
            ..Settings::default()
        });
        at(&mut guard, A, "https://example.com/", now);
        guard.input(A, now);
        let tasks = guard.on_event(
            &EngineEvent::Request {
                view: A,
                id: RequestId(9),
                request: Request::NewWindow {
                    url: "https://b.example/".into(),
                    gesture: true,
                    background: true,
                    popup: false,
                },
            },
            now,
        );
        assert!(
            tasks.iter().any(|t| matches!(
                t,
                Task::OpenTab { background, .. } if *background == behind
            )),
            "{tasks:?}"
        );
    }
}

#[test]
fn every_download_asks_only_when_set() -> Result<(), Box<dyn std::error::Error>> {
    use berilo_settings::Settings;
    for ask_downloads in [false, true] {
        let (mut guard, now) = guard();
        guard.apply_settings(&Settings {
            ask_downloads,
            ..Settings::default()
        });
        at(&mut guard, A, "https://example.com/", now);
        guard.input(A, now);
        let tasks = guard.on_event(&download(A, 1), now);
        let reserved = tasks.iter().any(|t| matches!(t, Task::Reserve(_)));
        assert_eq!(reserved, !ask_downloads, "{tasks:?}");
    }
    Ok(())
}

#[test]
fn the_folder_and_print_settings_name_where_files_go() {
    use berilo_settings::{DownloadFolder, Print, Settings};
    let mut values = Settings::default();
    assert_eq!(download_folder(&values, "Personal"), Default::default());
    assert_eq!(print_folder(&values, "Personal"), None);
    values.download_folder = DownloadFolder::Other;
    values.download_dir = "/srv/x".into();
    values.folder_per_profile = true;
    values.print = Print::Save;
    let folder = print_folder(&values, "Personal").unwrap_or_default();
    assert_eq!(folder.chosen.as_deref(), Some(Path::new("/srv/x")));
    assert_eq!(folder.per_profile.as_deref(), Some("Personal"));
}

#[test]
fn a_page_without_encryption_covers_the_tab_and_names_its_own_host(
) -> Result<(), Box<dyn std::error::Error>> {
    for refused in [false, true] {
        let (mut guard, now) = guard();
        at(&mut guard, A, "https://a.example/", now);
        let request = EngineEvent::Request {
            view: A,
            id: RequestId(7),
            request: Request::Http {
                url: "http://plain.example/x".to_owned(),
                refused,
            },
        };
        assert!(guard.on_event(&request, now).is_empty());
        let sheet = guard.sheet(A, now).ok_or("the interstitial")?;
        assert_eq!(sheet.site, "plain.example");
        assert!(sheet.blocks_page());
        let answer = if refused { Answer::Deny } else { Answer::Allow };
        assert_eq!(
            guard.choose(sheet.id, Choice::Allow, now + ARM_AFTER),
            vec![Task::Answer(RequestId(7), answer)]
        );
    }
    Ok(())
}

#[test]
fn several_downloads_follow_the_setting() {
    for (many, asks, reserves) in [
        (ManyDownloads::Ask, true, false),
        (ManyDownloads::Block, false, false),
        (ManyDownloads::Allow, false, true),
    ] {
        let (mut guard, now) = guard();
        guard.apply_settings(&Settings {
            many_downloads: many,
            ..Settings::default()
        });
        at(&mut guard, A, "https://a.example/", now);
        guard.on_event(&download(A, 1), now);
        let tasks = guard.on_event(&download(A, 2), now);
        assert_eq!(guard.sheet(A, now).is_some(), asks, "{many:?}");
        assert_eq!(
            matches!(tasks.as_slice(), [Task::Reserve(_)]),
            reserves,
            "{many:?}"
        );
        assert_eq!(
            tasks == [Task::Answer(RequestId(2), Answer::Deny)],
            !asks && !reserves
        );
    }
}

fn dangerous_guard(values: &Settings) -> (Guard, Instant, Arc<Blocker>) {
    let (mut guard, now) = guard();
    let lists = berilo_blocker::Lists::build(&[], &["||a.example^".to_owned()]);
    let blocker = Arc::new(Blocker::new(Arc::new(lists)));
    guard.set_blocker(Arc::clone(&blocker));
    guard.apply_settings(values);
    at(&mut guard, A, "https://b.example/", now);
    guard.input(A, now);
    (guard, now, blocker)
}

#[test]
fn a_file_of_a_listed_host_stops_or_arrives_marked_and_never_opens(
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut guard, now, blocker) = dangerous_guard(&Settings::default());
    assert!(blocker.stops_download("https://a.example/f.zip"));
    assert_eq!(
        guard.on_event(&download(A, 1), now),
        vec![Task::Answer(RequestId(1), Answer::Deny)]
    );
    let (mut guard, now, blocker) = dangerous_guard(&Settings {
        dangerous_files: DangerousFiles::Warn,
        open_pdfs: true,
        ..Settings::default()
    });
    assert!(!blocker.stops_download("https://a.example/f.zip"));
    let tasks = guard.on_event(&download(A, 1), now);
    let [Task::Reserve(job)] = tasks.as_slice() else {
        return Err(format!("{tasks:?}").into());
    };
    let path = PathBuf::from("/tmp/f.pdf");
    guard.reserved(job.clone(), Some(path.clone()));
    let id = DownloadId(1);
    guard
        .downloads
        .update(id, 1, None, DownloadState::Done(path.clone()));
    let pdf = Finished {
        class: Class::Document,
        pdf: true,
    };
    assert!(guard.classified(&path, pdf).is_empty());
    assert!(guard.downloads.rows[0].dangerous);
    assert!(guard
        .download_action(id, downloads::Action::Open)
        .is_empty());
    Ok(())
}

#[test]
fn a_finished_pdf_opens_only_when_set() -> Result<(), Box<dyn std::error::Error>> {
    for open_pdfs in [false, true] {
        let (mut guard, now) = guard();
        guard.apply_settings(&Settings {
            open_pdfs,
            ..Settings::default()
        });
        at(&mut guard, A, "https://a.example/", now);
        guard.input(A, now);
        let tasks = guard.on_event(&download(A, 1), now);
        let [Task::Reserve(job)] = tasks.as_slice() else {
            return Err(format!("{tasks:?}").into());
        };
        let path = PathBuf::from("/tmp/f.pdf");
        guard.reserved(job.clone(), Some(path.clone()));
        let pdf = Finished {
            class: Class::Document,
            pdf: true,
        };
        let want = if open_pdfs {
            vec![Task::Open(path.clone())]
        } else {
            Vec::new()
        };
        assert_eq!(guard.classified(&path, pdf), want);
    }
    Ok(())
}

#[test]
fn a_zoom_step_starts_at_the_setting_and_is_kept_by_site() {
    let now = Instant::now();
    let mut guard = Guard::new(now);
    let loaded = Loaded {
        zoom: Some(Zooms::default()),
        ..Loaded::default()
    };
    assert!(guard
        .loaded(loaded, now)
        .contains(&Task::Zooms(Zooms::default())));
    guard.apply_settings(&Settings {
        zoom: berilo_settings::Zoom::P110,
        ..Settings::default()
    });
    at(&mut guard, A, "https://www.a.example/x", now);
    let mut want = Zooms::default();
    want.step("a.example", 110, Step::In);
    assert_eq!(
        guard.zoom(A, Step::In),
        vec![Task::Zooms(want.clone()), Task::SaveZoom(want)]
    );
    assert_eq!(
        guard.zoom(A, Step::Reset),
        vec![
            Task::Zooms(Zooms::default()),
            Task::SaveZoom(Zooms::default())
        ]
    );
    assert!(guard.zoom(A, Step::Reset).is_empty());
    at(&mut guard, A, "about:blank", now);
    assert!(guard.zoom(A, Step::In).is_empty());
}

fn from_frame(url: &str, main: bool, message: BridgeMessage) -> EngineEvent {
    EngineEvent::Bridge {
        view: A,
        frame: FrameRef {
            id: "f".into(),
            url: url.into(),
            main,
        },
        message,
    }
}

/// A guard steered by `change`, on a page shown at `url` with fresh input.
fn steered(url: &str, change: impl FnOnce(&mut Settings)) -> (Guard, Instant) {
    let (mut guard, now) = guard();
    let mut values = Settings::default();
    change(&mut values);
    guard.apply_settings(&values);
    at(&mut guard, A, url, now);
    guard.set_visible(&[A]);
    guard.input(A, now);
    (guard, now)
}

const CLIPBOARD: BridgeMessage = BridgeMessage::ClipboardRead { images: false };

#[test]
fn a_page_reads_the_clipboard_only_after_a_yes() -> Result<(), Box<dyn std::error::Error>> {
    let page = "https://a.example/";
    let refused = vec![clipboard_answer(A, "f".into(), None)];
    let (mut guard, now) = steered(page, |_| {});
    let tasks = guard.on_event(&from_frame(page, true, CLIPBOARD), now);
    assert_eq!(tasks, refused, "blocked at first");

    let ask = |s: &mut Settings| s.clipboard_read = Guarded::Ask;
    let (mut guard, now) = steered(page, ask);
    let other = from_frame("https://b.example/", false, CLIPBOARD);
    assert_eq!(guard.on_event(&other, now), refused, "another site's frame");
    let same = from_frame("https://www.a.example/x", false, CLIPBOARD);
    assert_eq!(guard.on_event(&same, now), vec![]);
    let sheet = guard.sheet(A, now).ok_or("no sheet")?;
    assert_eq!(
        guard.choose(sheet.id, Choice::Allow, now + ARM_AFTER),
        vec![Task::ReadClipboard {
            view: A,
            frame: "f".into(),
            images: false
        }]
    );
    guard.set_visible(&[B]);
    let hidden = guard.on_event(&from_frame(page, true, CLIPBOARD), now);
    assert_eq!(hidden, refused, "a tab behind");

    let plain = "http://a.example/";
    let (mut guard, now) = steered(plain, ask);
    let tasks = guard.on_event(&from_frame(plain, true, CLIPBOARD), now);
    assert_eq!(tasks, refused, "a page the network can write");
    Ok(())
}

#[test]
fn a_blocked_share_opens_no_sheet() {
    let page = "https://a.example/";
    let ask = from_frame(page, true, BridgeMessage::DisplayMedia { audio: false });
    for (screen_share, rejected) in [(ScreenShare::Block, true), (ScreenShare::Ask, false)] {
        let (mut guard, now) = steered(page, |s| s.screen_share = screen_share);
        let tasks = guard.on_event(&ask, now);
        let out = matches!(
            tasks.as_slice(),
            [Task::Share(berilo_share::Out::Reject { .. })]
        );
        assert_eq!(out, rejected, "{tasks:?}");
        assert_eq!(guard.sheet(A, now).is_none(), rejected);
    }
}

#[test]
fn a_page_starts_with_the_notification_default() {
    let page = "https://a.example/";
    for (rule, word) in [
        (Permission::Ask, "default"),
        (Permission::Block, "denied"),
        (Permission::Allow, "granted"),
    ] {
        let (mut guard, now) = steered(page, |s| s.notifications = rule);
        let frame = FrameRef {
            id: "f".into(),
            url: page.into(),
            main: true,
        };
        let tasks = guard.on_event(&EngineEvent::FrameReady { view: A, frame }, now);
        assert!(
            matches!(&tasks[0], Task::BridgeSend { payload, .. }
                if payload.contains(&format!("\"notify\":\"{word}\""))),
            "{word}: {tasks:?}"
        );
    }
}

#[test]
fn the_rules_survive_the_profile_files() {
    let now = Instant::now();
    let mut guard = Guard::new(now);
    guard.apply_settings(&Settings {
        camera: Permission::Block,
        ..Settings::default()
    });
    guard.loaded(Loaded::default(), now);
    at(&mut guard, A, "https://a.example/", now);
    let camera = EngineEvent::Request {
        view: A,
        id: RequestId(1),
        request: Request::Permission {
            origin: "https://a.example".into(),
            kinds: vec![PermissionKind::Camera],
        },
    };
    assert_eq!(
        guard.on_event(&camera, now),
        vec![Task::Answer(RequestId(1), Answer::Deny)]
    );
}

#[test]
fn forgetting_a_site_writes_the_file() {
    let now = Instant::now();
    let mut stored = Permissions::default();
    stored.remember("https://a.example", Kind::Camera, Decision::Allow);
    let mut guard = Guard::new(now);
    guard.loaded(
        Loaded {
            permissions: Some(stored),
            protocols: Some(Protocols::default()),
            ..Loaded::default()
        },
        now,
    );
    let key = guard.site_rows()[0].key();
    assert_eq!(
        guard.forget_site_row(Some(&key)),
        vec![Task::SavePermissions(Permissions::default())]
    );
    assert_eq!(guard.site_rows(), vec![]);
    assert_eq!(guard.forget_site_row(None).len(), 2, "both files");
}

#[test]
fn a_recording_page_is_named_and_kept_awake() {
    let (mut guard, now) = guard();
    let event = |camera, microphone| EngineEvent::Capturing {
        view: A,
        camera,
        microphone,
    };
    guard.on_event(&event(false, true), now);
    assert_eq!(guard.capturing().get(&A), Some(&(false, true)));
    assert!(guard.busy_views().contains(&A));
    guard.on_event(&event(false, false), now);
    assert!(guard.capturing().is_empty());
    guard.on_event(&event(true, true), now);
    guard.on_event(&EngineEvent::Crashed { view: A }, now);
    assert!(guard.capturing().is_empty());
}

/// The person's memory of certificates, from the file to the vault's refusal.
#[test]
fn a_remembered_certificate_keeps_the_vault_out_and_dies_with_the_setting(
) -> Result<(), Box<dyn std::error::Error>> {
    use berilo_prompts::certs::{now_secs, Remembered};
    use berilo_settings::{CertificateMemory, Certificates};
    let dir = std::env::temp_dir().join(format!("berilo-guard-certs-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(CERTS_FILE);
    let mut kept = Remembered::load(&file);
    kept.remember("nas.lan", [7; 32], now_secs());
    kept.snapshot().ok_or("no path")?.save()?;

    let now = Instant::now();
    let remember = Settings {
        certificate_memory: CertificateMemory::Week,
        ..Settings::default()
    };
    let mut guard = Guard::new(now);
    // The files may come before the settings: nothing is judged until then.
    assert!(!guard
        .loaded(Loaded::read(&dir), now)
        .iter()
        .any(|t| matches!(t, Task::SaveCerts(_))));
    guard.apply_settings(&remember);
    let request = EngineEvent::Request {
        view: A,
        id: RequestId(1),
        request: Request::Certificate {
            url: "https://nas.lan/".to_owned(),
            error: berilo_engine::CertError::Authority,
            fingerprint: Some([7; 32]),
        },
    };
    assert_eq!(
        guard.on_event(&request, now),
        vec![Task::Answer(RequestId(1), Answer::Allow)]
    );
    at(&mut guard, A, "https://nas.lan/", now);
    assert!(guard.on_cert_exception(A));

    for (certificates, certificate_memory) in [
        (Certificates::Local, CertificateMemory::Tab),
        (Certificates::Never, CertificateMemory::Always),
    ] {
        kept.snapshot().ok_or("no path")?.save()?;
        let mut guard = Guard::new(now);
        guard.apply_settings(&remember);
        guard.loaded(Loaded::read(&dir), now);
        let tasks = guard.apply_settings(&Settings {
            certificates,
            certificate_memory,
            ..Settings::default()
        });
        assert!(tasks.contains(&Task::ClearCertExceptions));
        for task in tasks {
            if let Task::SaveCerts(snapshot) = task {
                snapshot.save()?;
            }
        }
        assert!(!file.exists(), "{certificates:?} {certificate_memory:?}");
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn the_settings_reach_the_blocker_and_the_packages() {
    let blocker = Arc::new(Blocker::new(Arc::new(berilo_blocker::Lists::empty())));
    let mut guard = Guard::new(Instant::now());
    let mut values = Settings {
        blocker: false,
        package_blocked: vec!["a.example".to_owned()],
        ..Settings::default()
    };
    guard.apply_settings(&values);
    guard.set_blocker(Arc::clone(&blocker));
    assert!(!blocker.config().on, "settings before the blocker");
    values.blocker = true;
    guard.apply_settings(&values);
    assert!(blocker.config().on);
    let runs = |g: &Guard, url: &str| !g.packages.for_frame(url).scripts.is_empty();
    guard.set_packages(berilo_packages::Packages::house().0);
    assert!(!runs(&guard, "https://a.example/"), "kept across a reload");
    assert!(runs(&guard, "https://b.example/"));
    guard.set_packages_on(false);
    guard.set_packages(berilo_packages::Packages::house().0);
    assert!(!runs(&guard, "https://b.example/"));
}

#[test]
fn a_typed_site_joins_the_shield_list_and_leaves_it() {
    let mut guard = Guard::new(Instant::now());
    let loaded = Loaded {
        shield: Some(HashSet::new()),
        ..Loaded::default()
    };
    guard.loaded(loaded, Instant::now());
    let tasks = guard.set_blocking_site("www.shop.example", true);
    assert!(matches!(tasks.as_slice(), [Task::SaveShield(_)]));
    let both = ["http://shop.example", "https://shop.example"];
    assert_eq!(guard.blocking_off_sites(), both);
    guard.set_blocking_site("https://shop.example", false);
    assert_eq!(guard.blocking_off_sites(), ["http://shop.example"]);
    guard.set_blocking_site("http://shop.example", false);
    assert!(guard.blocking_off_sites().is_empty());
}

#[test]
fn no_package_runs_on_the_persons_vault_server() {
    let mut guard = Guard::new(Instant::now());
    guard.set_packages(berilo_packages::Packages::house().0);
    let own = Settings {
        vault_server: berilo_settings::VaultServer::Own,
        vault_url: "https://vault.example:8443".to_owned(),
        ..Settings::default()
    };
    let runs = |g: &Guard| {
        !g.packages
            .for_frame("https://vault.example:8443/")
            .scripts
            .is_empty()
    };
    guard.apply_settings(&own);
    assert!(!runs(&guard));
    guard.apply_settings(&Settings::default());
    assert!(runs(&guard));
}

#[test]
fn a_blocked_site_gets_no_package_in_its_frames_either() {
    let now = Instant::now();
    let mut guard = Guard::new(now);
    guard.set_packages(berilo_packages::Packages::house().0);
    guard.apply_settings(&Settings {
        package_blocked: vec!["a.example".to_owned()],
        ..Settings::default()
    });
    for (page, runs) in [("https://a.example/", false), ("https://b.example/", true)] {
        at(&mut guard, A, page, now);
        let frame = FrameRef {
            id: "sub".to_owned(),
            url: "https://embed.example/".to_owned(),
            main: false,
        };
        let tasks = guard.on_event(&EngineEvent::FrameReady { view: A, frame }, now);
        assert_eq!(tasks.len() > 1, runs, "{page}");
    }
}

#[test]
fn a_glance_gets_no_camera_and_no_share_even_when_the_site_may() {
    let page = "https://a.example/";
    let (mut guard, now) = steered(page, |s| s.camera = Permission::Allow);
    let camera = |id| EngineEvent::Request {
        view: A,
        id: RequestId(id),
        request: Request::Permission {
            origin: page.to_owned(),
            kinds: vec![PermissionKind::Camera],
        },
    };
    let allowed = |tasks: Vec<Task>| tasks == vec![Task::Answer(RequestId(1), Answer::Allow)];
    assert!(allowed(guard.on_event(&camera(1), now)), "a tab gets it");
    guard.set_glances([A]);
    assert_eq!(
        guard.on_event(&camera(2), now),
        [Task::Answer(RequestId(2), Answer::Deny)]
    );
    guard.set_visible(&[A]);
    guard.input(A, now);
    let ask = from_frame(page, true, BridgeMessage::DisplayMedia { audio: false });
    let tasks = guard.on_event(&ask, now);
    assert!(
        matches!(tasks[..], [Task::Share(berilo_share::Out::Reject { .. })]),
        "{tasks:?}"
    );
    assert!(guard.sheet(A, now).is_none());
}

#[test]
fn a_glances_other_questions_get_their_sheet() {
    let (mut guard, now) = guard();
    guard.set_glances([A]);
    at(&mut guard, A, "https://a.example/", now);
    assert!(guard.on_event(&dialog(A, 3), now).is_empty());
    assert!(guard.sheet(A, now).is_some());
}

#[test]
fn a_site_written_in_two_dark_lists_is_listed_once() {
    let now = Instant::now();
    let mut guard = Guard::new(now);
    let both: HashSet<String> = ["https://a.com".to_owned()].into();
    let sites = berilo_dark::Sites {
        original: both.clone(),
        dimmed: both,
        ..berilo_dark::Sites::default()
    };
    guard.loaded(
        Loaded {
            dark: Some(Dark::with_sites(true, sites)),
            ..Loaded::default()
        },
        now,
    );
    assert_eq!(
        guard.dark_sites(),
        [("https://a.com".to_owned(), SiteDark::Original)]
    );
}

fn field(kind: FieldKind) -> BridgeMessage {
    let Some(rect) = FieldRect::clamped(0.1, 0.1, 0.2, 0.1) else {
        unreachable!("a sane rectangle");
    };
    BridgeMessage::Field {
        kind,
        sure: true,
        rect,
    }
}

fn a_frame(id: &str, url: &str, main: bool) -> FrameRef {
    FrameRef {
        id: id.into(),
        url: url.into(),
        main,
    }
}

fn says(guard: &mut Guard, frame: &FrameRef, message: BridgeMessage, now: Instant) -> Vec<Task> {
    let event = EngineEvent::Bridge {
        view: A,
        frame: frame.clone(),
        message,
    };
    guard.on_event(&event, now)
}

/// One list for the window under the field of `frame`, and nothing else.
fn only_lists(tasks: &[Task], frame: &str) -> bool {
    matches!(tasks, [Task::Field { view: A, frame: from, .. }] if from.id == frame)
}

fn commits(guard: &mut Guard, url: &str, now: Instant) {
    let state = EngineEvent::CertState {
        view: A,
        error: false,
    };
    guard.on_event(&state, now);
    at(guard, A, url, now);
}

#[test]
fn the_target_is_the_reporting_frame() -> Result<(), Box<dyn std::error::Error>> {
    let page = "https://a.example/";
    let (mut guard, now) = steered(page, |_| {});
    let main = a_frame("m", page, true);
    let inner = a_frame("i", "https://login.a.example/", false);
    let ready = |frame: &FrameRef| EngineEvent::FrameReady {
        view: A,
        frame: frame.clone(),
    };
    guard.on_event(&ready(&inner), now);
    // The key's frame is another one.
    let form = BridgeMessage::Form {
        kind: FormKind::Login,
        fields: 2,
    };
    says(&mut guard, &main, form, now);
    let tasks = says(&mut guard, &inner, field(FieldKind::Login), now);
    assert!(only_lists(&tasks, "i"), "{tasks:?}");
    let gone = says(&mut guard, &inner, BridgeMessage::FieldGone, now);
    assert_eq!(
        gone,
        [Task::FieldGone {
            view: A,
            frame: inner.clone()
        }]
    );

    let opened = guard.field_target(A, &inner, false).ok_or("no target")?;
    assert_eq!(opened.frame_id, "i");
    assert_eq!(opened.frame_url, "https://login.a.example/");
    assert_eq!(opened.top_url, page);
    assert_eq!(fill::check(&opened), Ok(()));
    let again = |guard: &Guard| {
        let now = guard.field_target(A, &inner, false);
        fill::recheck(&opened, now.as_ref())
    };
    assert_eq!(again(&guard), Ok(()));

    // Another frame's new document leaves the target, its own does not.
    let ad = a_frame("ad", "https://ads.example/", false);
    guard.on_event(&ready(&ad), now);
    assert_eq!(again(&guard), Ok(()));
    let moved = a_frame("i", "https://evil.example/", false);
    guard.on_event(&ready(&moved), now);
    assert_eq!(again(&guard), Err(fill::Refusal::Changed));

    let opened = guard.field_target(A, &main, false).ok_or("no target")?;
    at(&mut guard, A, page, now);
    assert_eq!(
        fill::recheck(&opened, guard.field_target(A, &main, false).as_ref()),
        Err(fill::Refusal::Changed)
    );
    assert_eq!(guard.field_target(B, &main, false), None, "no such view");
    Ok(())
}

#[test]
fn more_frames_than_counted_make_every_target_stale() -> Result<(), Box<dyn std::error::Error>> {
    let page = "https://a.example/";
    let (mut guard, now) = steered(page, |_| {});
    let main = a_frame("m", page, true);
    let opened = guard.field_target(A, &main, false).ok_or("no target")?;
    for n in 0..=MAX_FRAMES {
        let frame = a_frame(&n.to_string(), page, false);
        guard.on_event(&EngineEvent::FrameReady { view: A, frame }, now);
    }
    assert!(guard.commits[&A].frames.len() <= MAX_FRAMES);
    assert_eq!(
        fill::recheck(&opened, guard.field_target(A, &main, false).as_ref()),
        Err(fill::Refusal::Changed)
    );
    Ok(())
}

#[test]
fn a_frame_without_fill_does_not_use_up_the_input() {
    let page = "https://a.example/";
    let (mut guard, now) = steered(page, |_| {});
    let ad = a_frame("ad", "https://ads.example/", false);
    for _ in 0..50 {
        assert_eq!(says(&mut guard, &ad, field(FieldKind::Login), now), []);
    }
    let own = guard
        .bridge
        .message(A, a_frame("m", page, true), field(FieldKind::Login), now);
    assert!(matches!(own, Outcome::Field { .. }));
}

#[test]
fn a_fill_or_password_field_makes_the_page_private_until_it_commits() {
    let page = "https://a.example/";
    let main = a_frame("m", page, true);
    let form = |kind| BridgeMessage::Form { kind, fields: 1 };
    let (mut guard, now) = steered(page, |_| {});
    assert!(!guard.private_page(A));
    let tasks = says(&mut guard, &main, field(FieldKind::User), now);
    assert!(only_lists(&tasks, "m"), "{tasks:?}");
    assert!(!guard.private_page(A), "a user name alone");

    for message in [
        form(FormKind::Login),
        form(FormKind::Signup),
        form(FormKind::Change),
        form(FormKind::Code),
        field(FieldKind::Login),
        field(FieldKind::Code),
    ] {
        let lights =
            matches!(&message, BridgeMessage::Form { kind, .. } if *kind != FormKind::Code);
        let is_field = matches!(message, BridgeMessage::Field { .. });
        guard.input(A, now);
        let tasks = says(&mut guard, &main, message, now);
        assert!(tasks.is_empty() || is_field && only_lists(&tasks, "m"));
        assert!(guard.private_page(A));
        assert_eq!(guard.login_form(A), lights);
        at(&mut guard, A, "https://a.example/#pushed", now);
        assert!(guard.private_page(A), "the same document");
        commits(&mut guard, page, now);
        assert!(!guard.private_page(A));
    }

    guard.filled(A);
    assert!(guard.private_page(A));
    assert!(!guard.private_page(B));
    commits(&mut guard, page, now);
    assert!(!guard.private_page(A));

    let error = EngineEvent::CertState {
        view: A,
        error: true,
    };
    guard.on_event(&error, now);
    assert!(guard.private_page(A));
}

#[test]
fn a_signup_is_a_task_and_never_a_message_to_the_page() {
    let page = "https://a.example/alta";
    let (mut guard, now) = steered(page, |_| {});
    let main = a_frame("m", page, true);
    let inner = a_frame("i", "https://cuentas.a.example/", false);
    let ad = a_frame("ad", "https://ads.example/", false);
    let signup = || BridgeMessage::Signup {
        user: "ana".into(),
        password: "clave".into(),
    };
    let gone = |frame: &str| Task::SignupGone {
        view: A,
        frame: frame.into(),
    };
    assert_eq!(says(&mut guard, &ad, signup(), now), []);
    let tasks = says(&mut guard, &main, signup(), now);
    let printed = format!("{tasks:?}");
    assert!(!printed.contains("ana") && !printed.contains("clave"));
    assert_eq!(
        tasks,
        [Task::Signup {
            view: A,
            frame: "m".into(),
            origin: "https://a.example".into(),
            user: "ana".into(),
            password: "clave".into(),
        }]
    );
    let field_left = says(&mut guard, &main, BridgeMessage::SignupGone, now);
    assert_eq!(field_left, [gone("m")]);

    // A frame's new document, then the page's.
    guard.input(A, now);
    assert_eq!(says(&mut guard, &inner, signup(), now).len(), 1);
    let ready = |frame: &FrameRef| EngineEvent::FrameReady {
        view: A,
        frame: frame.clone(),
    };
    assert!(!guard.on_event(&ready(&ad), now).contains(&gone("i")));
    assert!(guard.on_event(&ready(&inner), now).contains(&gone("i")));

    assert_eq!(says(&mut guard, &inner, signup(), now).len(), 1);
    at(&mut guard, A, "https://a.example/alta#error", now);
    let committed = EngineEvent::CertState {
        view: A,
        error: false,
    };
    assert_eq!(guard.on_event(&committed, now), [gone("i")]);
    assert_eq!(guard.on_event(&committed, now), []);
}

#[test]
fn a_signup_on_a_certificate_exception_is_dropped() {
    let page = "https://a.example/alta";
    let (mut guard, now) = steered(page, |_| {});
    let main = a_frame("m", page, true);
    for (error, taken) in [(true, 0), (false, 1)] {
        guard.on_event(&EngineEvent::CertState { view: A, error }, now);
        let signup = BridgeMessage::Signup {
            user: "ana".into(),
            password: "clave".into(),
        };
        assert_eq!(says(&mut guard, &main, signup, now).len(), taken, "{error}");
    }
}

const ZOOM_PAGE: &str = "https://a.example/";

fn zoom_find(token: u32) -> BridgeMessage {
    BridgeMessage::ZoomFind(Box::new(ZoomFind {
        token,
        shown: "https://a.example/f-800x450.jpg".into(),
        width: 800,
        height: 450,
        link: None,
        named: Vec::new(),
        page: Vec::new(),
    }))
}

fn searches(tasks: &[Task], token: u32) -> bool {
    matches!(tasks, [Task::ZoomFind { view: A, search, .. }] if search.token == token)
}

#[test]
fn a_search_without_pointer_input_is_dropped() {
    let (mut guard, now) = steered(ZOOM_PAGE, |_| {});
    let main = a_frame("m", ZOOM_PAGE, true);
    // A press and a key are not motion, nor is motion over another view.
    guard.pointer(B, now);
    for n in 0..50 {
        assert_eq!(says(&mut guard, &main, zoom_find(n), now), []);
    }
    guard.pointer(A, now);
    let late = now + Duration::from_millis(2001);
    assert_eq!(says(&mut guard, &main, zoom_find(1), late), []);
    // Motion over the document before this one.
    commits(&mut guard, ZOOM_PAGE, now);
    assert_eq!(says(&mut guard, &main, zoom_find(1), now), []);

    guard.pointer(A, now);
    let soon = now + Duration::from_secs(2);
    assert!(searches(&says(&mut guard, &main, zoom_find(1), soon), 1));
}

#[test]
fn a_search_of_a_foreign_frame_is_dropped() {
    let (mut guard, now) = steered(ZOOM_PAGE, |_| {});
    guard.pointer(A, now);
    for url in [
        "https://ads.example/",
        "http://a.example/",
        "about:blank",
        "",
    ] {
        let ad = a_frame("ad", url, false);
        assert_eq!(says(&mut guard, &ad, zoom_find(1), now), [], "{url}");
    }
    // They used up nothing.
    let inner = a_frame("i", "https://fotos.a.example/", false);
    assert!(searches(&says(&mut guard, &inner, zoom_find(1), now), 1));
}

#[test]
fn a_search_from_behind_is_dropped() {
    let (mut guard, now) = steered(ZOOM_PAGE, |_| {});
    let main = a_frame("m", ZOOM_PAGE, true);
    guard.pointer(A, now);
    guard.set_visible(&[B]);
    assert_eq!(says(&mut guard, &main, zoom_find(1), now), []);
    guard.set_visible(&[A]);
    assert!(searches(&says(&mut guard, &main, zoom_find(1), now), 1));
}

#[test]
fn one_search_a_resting_pointer() {
    let (mut guard, now) = steered(ZOOM_PAGE, |_| {});
    let main = a_frame("m", ZOOM_PAGE, true);
    guard.pointer(A, now);
    assert!(searches(&says(&mut guard, &main, zoom_find(1), now), 1));
    for n in 2..1000 {
        let at = now + Duration::from_millis(u64::from(n));
        assert_eq!(says(&mut guard, &main, zoom_find(n), at), []);
    }
    // A pointer that never stops is no flood either.
    let taken = (0..1000u32)
        .filter(|ms| {
            let at = now + Duration::from_secs(5) + Duration::from_millis(u64::from(*ms));
            guard.pointer(A, at);
            !says(&mut guard, &main, zoom_find(*ms), at).is_empty()
        })
        .count();
    assert_eq!(taken, 4);
}

#[test]
fn a_used_picture_is_of_the_last_search_and_told_once() {
    let (mut guard, now) = steered(ZOOM_PAGE, |_| {});
    let main = a_frame("m", ZOOM_PAGE, true);
    let inner = a_frame("i", ZOOM_PAGE, false);
    let kind = ZoomKind::Rewrite;
    let used = |token| BridgeMessage::ZoomUsed { token, kind };
    assert_eq!(says(&mut guard, &main, used(0), now), []);
    guard.pointer(A, now);
    says(&mut guard, &main, zoom_find(7), now);
    assert!(guard.zoom_searching(A, "m", 7));
    assert_eq!(says(&mut guard, &main, used(6), now), []);
    assert_eq!(says(&mut guard, &inner, used(7), now), []);
    let frame = main.clone();
    assert_eq!(
        says(&mut guard, &main, used(7), now),
        [Task::ZoomUsed {
            view: A,
            frame,
            kind
        }]
    );
    assert_eq!(says(&mut guard, &main, used(7), now), []);

    let later = now + Duration::from_secs(1);
    guard.pointer(A, later);
    says(&mut guard, &main, zoom_find(8), later);
    commits(&mut guard, ZOOM_PAGE, later);
    assert!(!guard.zoom_searching(A, "m", 8), "another document");
    assert_eq!(says(&mut guard, &main, used(8), later), []);
}

#[test]
fn a_zoom_that_is_off_searches_nothing() {
    let (mut guard, now) = steered(ZOOM_PAGE, |s| s.image_zoom = false);
    guard.pointer(A, now);
    let main = a_frame("m", ZOOM_PAGE, true);
    assert_eq!(says(&mut guard, &main, zoom_find(1), now), []);
}

fn gallery_of(urls: &str) -> (ViewId, berilo_gallery::Target, berilo_gallery::Queue) {
    let images = berilo_gallery::parse(urls, "https://a.example/");
    let queue = berilo_gallery::Choice::new(images).press();
    let folder = berilo_gallery::Target::Site("a.example".to_owned());
    (A, folder, queue.unwrap_or_default())
}

fn image_download(id: u64, url: &str) -> EngineEvent {
    EngineEvent::Request {
        view: A,
        id: RequestId(id),
        request: Request::Download {
            id: DownloadId(id as u32),
            url: url.to_owned(),
            original_url: url.to_owned(),
            suggested_name: "1.jpg".to_owned(),
            mime: "image/jpeg".to_owned(),
            total: None,
        },
    }
}

#[test]
fn a_stopped_gallery_s_late_answers_are_dropped_after_the_next_press() {
    let (mut guard, now) = guard();
    at(&mut guard, A, "https://a.example/", now);
    guard.start_gallery(gallery_of(r#"[["https://a.example/1.jpg"]]"#), now);
    guard.gallery_due(now);
    for (_, _, queue) in guard.gallery.iter_mut() {
        queue.cancel();
    }
    guard.start_gallery(gallery_of(r#"[["https://a.example/2.jpg"]]"#), now);
    guard.gallery_due(now);
    assert_eq!(
        guard.on_event(&image_download(1, "https://a.example/1.jpg"), now),
        vec![Task::Answer(RequestId(1), Answer::Deny)]
    );
    assert!(matches!(
        guard
            .on_event(&image_download(2, "https://a.example/2.jpg"), now)
            .as_slice(),
        [Task::Reserve(_)]
    ));
}

#[test]
fn a_gallery_stopped_while_a_file_is_reserved_leaves_no_row() {
    let (mut guard, now) = guard();
    at(&mut guard, A, "https://a.example/", now);
    guard.start_gallery(gallery_of(r#"[["https://a.example/1.jpg"]]"#), now);
    guard.gallery_due(now);
    let tasks = guard.on_event(&image_download(1, "https://a.example/1.jpg"), now);
    let [Task::Reserve(job)] = tasks.as_slice() else {
        unreachable!("the gallery's: {tasks:?}");
    };
    for (_, _, queue) in guard.gallery.iter_mut() {
        queue.cancel();
    }
    let path = PathBuf::from("/tmp/a.example/1.jpg");
    assert_eq!(
        guard.reserved(job.clone(), Some(path.clone())),
        vec![
            Task::Answer(RequestId(1), Answer::Deny),
            Task::Discard(path)
        ]
    );
    assert!(guard.downloads.rows.is_empty());
}
