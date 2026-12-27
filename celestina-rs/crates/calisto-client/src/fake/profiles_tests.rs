//! The fake's isolation: preview data, `act`/`undo` on profiles, panic and `AppImage`s.

use super::*;
use crate::proto::{
    AppimageItem, AppimageJobKind, Grants, Inspected, JobPhase, PathMode, PortalKey, ProfileItem,
    ProfileKey, ReviewKind, SignatureState, X11Rule,
};

fn profile(source: &FakeSource, name: &str) -> Option<ProfileItem> {
    source.profiles().into_iter().find(|p| p.key == name)
}

fn appimage(source: &FakeSource, name: &str) -> Option<AppimageItem> {
    source.appimages().into_iter().find(|a| a.key == name)
}

fn create(entry: &str) -> Action {
    Action::ProfileCreate {
        entry: entry.to_owned(),
    }
}

fn set(name: &str, key: ProfileKey, value: bool) -> Action {
    Action::ProfileSet {
        name: name.to_owned(),
        key,
        value,
    }
}

fn one(source: &FakeSource, action: Action) -> ActionResult {
    source.act(&[action], false).expect("act")
}

fn refused(source: &FakeSource, action: Action) -> Option<Reason> {
    let result = one(source, action);
    assert_eq!(result.status, ResultStatus::Refused, "{result:?}");
    result.reason
}

#[test]
fn the_preview_holds_every_kind_of_profile_candidate_and_appimage() {
    let source = FakeSource::preview();
    let profiles = source.profiles();
    assert_eq!(profiles.len(), 8);
    assert!(profiles.iter().any(|p| p.hand_edited));
    assert!(profiles.iter().any(|p| p.error.is_some()));
    assert!(profiles.iter().any(|p| p.running > 0));
    assert!(profiles.iter().any(|p| p.last_failure.is_some()));
    let candidates = source.profile_candidates();
    assert!(candidates.iter().any(|c| c.shell_exec));
    assert!(candidates.iter().any(|c| c.own_entry));
    assert!(candidates.iter().any(|c| c.chromium.is_some()));
    assert!(candidates
        .iter()
        .any(|c| c.x11 == Some(X11Rule::LoadsX11Only)));
    let apps = source.appimages();
    assert_eq!(apps.len(), 5);
    assert!(apps.iter().any(|a| a.electron));
    assert!(apps.iter().any(|a| !a.proposals.is_empty()));
    for kind in [ReviewKind::KeyChanged, ReviewKind::UnsignedAfterSigned] {
        assert!(apps
            .iter()
            .any(|a| a.review.as_ref().is_some_and(|r| r.kind == kind)));
    }
    assert!(apps
        .iter()
        .all(|a| profiles.iter().any(|p| p.key == a.profile)));
    assert_eq!(source.panic_on(), Some(false));
}

#[test]
fn a_created_profile_starts_closed_and_undo_brings_the_candidate_back() {
    let source = FakeSource::preview();
    let dry = source
        .act(&[create("ardour9.desktop")], true)
        .expect("dry run");
    assert_eq!(dry.effects.len(), 3, "{dry:?}");
    assert!(profile(&source, "ardour9").is_none());
    let done = one(&source, create("ardour9.desktop"));
    assert_eq!(done.status, ResultStatus::Applied);
    let made = profile(&source, "ardour9").expect("profile");
    assert!(!made.values.network && !made.values.dri && made.values.look);
    assert!(source
        .profile_candidates()
        .iter()
        .all(|c| c.entry != "ardour9.desktop"));
    let undone = source.undo(&done.undo_id.expect("id")).expect("undo");
    assert_eq!(undone.status, ResultStatus::Applied);
    assert!(profile(&source, "ardour9").is_none());
    assert_eq!(source.profile_candidates().len(), 7);
}

#[test]
fn what_cannot_be_isolated_or_edited_is_refused_with_its_reason() {
    let source = FakeSource::preview();
    source.set_x11_ready(Some(false));
    assert_eq!(
        refused(&source, create("audacity.desktop")),
        Some(Reason::X11Required)
    );
    assert_eq!(
        refused(&source, create("scrcpy.desktop")),
        Some(Reason::ShellExec)
    );
    assert_eq!(
        refused(&source, set("gimp", ProfileKey::Network, true)),
        Some(Reason::InvalidTarget)
    );
    let ssh = Action::ProfilePath {
        name: "mpv".to_owned(),
        path: "~/.ssh".to_owned(),
        mode: Some(PathMode::Ro),
    };
    assert_eq!(refused(&source, ssh), Some(Reason::ForbiddenPath));
    let owned = Action::ProfileRemove {
        name: "krita".to_owned(),
    };
    assert_eq!(refused(&source, owned), Some(Reason::Appimage));
}

#[test]
fn switches_paths_portals_and_removal_apply_and_undo() {
    let source = FakeSource::preview();
    let already = one(&source, set("mpv", ProfileKey::Network, false));
    assert_eq!(already.status, ResultStatus::Already);
    let batch = [
        set("mpv", ProfileKey::Network, true),
        Action::ProfilePath {
            name: "mpv".to_owned(),
            path: "xdg-videos".to_owned(),
            mode: None,
        },
        Action::ProfilePortal {
            name: "mpv".to_owned(),
            portal: PortalKey::Screencast,
            on: true,
        },
    ];
    let done = source.act(&batch, false).expect("act");
    let mpv = profile(&source, "mpv").expect("mpv");
    assert!(mpv.values.network && mpv.paths.len() == 1);
    assert!(mpv.portals.contains(&PortalKey::Screencast));
    source.undo(&done.undo_id.expect("id")).expect("undo");
    let mpv = profile(&source, "mpv").expect("mpv");
    assert!(!mpv.values.network && mpv.paths.len() == 2);
    let gone = one(
        &source,
        Action::ProfileRemove {
            name: "mpv".to_owned(),
        },
    );
    assert!(profile(&source, "mpv").is_none());
    assert!(source
        .profile_candidates()
        .iter()
        .any(|c| c.entry == "mpv.desktop"));
    source.undo(&gone.undo_id.expect("id")).expect("undo");
    assert!(profile(&source, "mpv").is_some());
}

#[test]
fn panic_shows_in_the_overview_and_undo_lifts_it() {
    let source = FakeSource::preview();
    let on = one(&source, Action::Panic { on: true });
    assert_eq!(
        on.effects,
        [Effect::Panic {
            before: false,
            after: true
        }]
    );
    assert_eq!(source.panic_on(), Some(true));
    assert_eq!(
        one(&source, Action::Panic { on: true }).status,
        ResultStatus::Already
    );
    source.undo(&on.undo_id.expect("id")).expect("undo");
    assert_eq!(source.panic_on(), Some(false));
}

#[test]
fn a_key_is_accepted_only_with_the_name_typed() {
    let source = FakeSource::preview();
    let item = appimage(&source, "kdenlive").expect("kdenlive");
    let wrong = item.accept_key_action("Kdenlive").expect("review");
    assert_eq!(refused(&source, wrong), Some(Reason::TypedMismatch));
    let done = one(&source, item.accept_key_action("kdenlive").expect("review"));
    let after = appimage(&source, "kdenlive").expect("kdenlive");
    assert!(after.review.is_none());
    assert_eq!(after.version.as_deref(), Some("25.12.0"));
    assert_eq!(
        after.signature.fingerprint,
        item.review.as_ref().and_then(|r| r.fingerprint.clone())
    );
    source.undo(&done.undo_id.expect("id")).expect("undo");
    assert_eq!(appimage(&source, "kdenlive"), Some(item));

    let unsigned = appimage(&source, "cuaderno").expect("cuaderno");
    one(
        &source,
        unsigned.accept_key_action("cuaderno").expect("review"),
    );
    let after = appimage(&source, "cuaderno").expect("cuaderno");
    assert_eq!(after.signature.state, SignatureState::Unsigned);
}

#[test]
fn rejecting_dismissing_rolling_back_and_removing_appimages() {
    let source = FakeSource::preview();
    let item = appimage(&source, "kdenlive").expect("kdenlive");
    one(&source, item.reject_key_action());
    assert_eq!(
        refused(&source, item.reject_key_action()),
        Some(Reason::NotPending)
    );

    let dismiss = Action::AppimageDismiss {
        name: "muestra".to_owned(),
    };
    assert_eq!(one(&source, dismiss.clone()).undo_id, None);
    assert_eq!(one(&source, dismiss).status, ResultStatus::Already);

    let back = |name: &str| Action::AppimageRollback {
        name: name.to_owned(),
    };
    assert_eq!(refused(&source, back("krita")), Some(Reason::NoUpdate));
    let started = one(&source, back("obsidian"));
    assert_eq!(started.status, ResultStatus::Accepted);
    assert_eq!(started.job.as_deref(), Some("obsidian"));
    let version = appimage(&source, "obsidian").and_then(|a| a.version);
    assert_eq!(version.as_deref(), Some("1.9.4"));

    let remove = Action::AppimageRemove {
        name: "krita".to_owned(),
    };
    let gone = one(&source, remove);
    assert!(gone
        .effects
        .iter()
        .any(|e| matches!(e, Effect::Trash { .. })));
    assert!(appimage(&source, "krita").is_none() && profile(&source, "krita").is_none());
    source.undo(&gone.undo_id.expect("id")).expect("undo");
    assert!(appimage(&source, "krita").is_some() && profile(&source, "krita").is_some());
}

#[test]
fn an_injected_outcome_answers_once_and_changes_nothing() {
    let source = FakeSource::preview();
    source.set_outcome(Some((ResultStatus::Denied, None)));
    assert_eq!(
        one(&source, Action::Panic { on: true }).status,
        ResultStatus::Denied
    );
    assert_eq!(source.panic_on(), Some(false));
    assert_eq!(
        one(&source, Action::Panic { on: true }).status,
        ResultStatus::Applied
    );
}

#[test]
fn folders_are_proposed_for_a_known_name_only() {
    let source = FakeSource::preview();
    assert_eq!(source.profile_find("mpv").map(|f| f.len()).ok(), Some(2));
    assert_eq!(
        source.profile_find("ardour9").map(|f| f.len()).ok(),
        Some(0)
    );
    assert!(source.profile_find("nope").is_err());
    assert!(source.profile_find("../x").is_err());
}

#[test]
fn a_profile_is_named_as_calisto_names_it() {
    let source = FakeSource::preview();
    one(&source, create("com.anthropic.Claude.desktop"));
    let made = profile(&source, "com-anthropic-claude");
    assert!(made.is_some_and(|p| p.name == p.key));
}

#[test]
fn an_appimage_runs_from_its_tree_on_the_host() {
    let source = FakeSource::preview();
    for app in source.appimages() {
        let exec = profile(&source, &app.profile).map(|p| p.exec);
        let program = exec
            .as_ref()
            .and_then(|e| e.first())
            .cloned()
            .unwrap_or_default();
        assert!(program.ends_with(&format!("/appimages/{}/current/tree/AppRun", app.key)));
        assert!(exec.is_some_and(|e| !e.iter().any(|a| a == "--no-sandbox")));
    }
}

const PATH: &str = "/home/user/Descargas/Obsidian.AppImage";

fn inspected(name: &str) -> Inspected {
    let mut inspected = crate::tests::isolation::sample_inspected();
    inspected.name = name.to_owned();
    inspected.display = "Obsidian".to_owned();
    inspected.version = Some("2.0.0".to_owned());
    inspected.exists = None;
    inspected
}

fn install(sha256: &str, replace: bool) -> Action {
    Action::AppimageInstall {
        path: PATH.to_owned(),
        sha256: sha256.to_owned(),
        replace,
        grants: Grants {
            network: true,
            dri: false,
            pulseaudio: false,
        },
    }
}

fn staged(name: &str) -> (FakeSource, String) {
    let source = FakeSource::preview();
    let info = inspected(name);
    let sha = info.sha256.clone();
    source.set_inspected(PATH, Ok(info));
    (source, sha)
}

fn finish(source: &FakeSource) {
    for _ in 0..8 {
        source.advance_job();
    }
}

#[test]
fn inspect_answers_what_was_set_and_refuses_the_rest() {
    let (source, _) = staged("nuevo");
    let found = source.appimage_inspect(PATH).expect("call");
    assert_eq!(found.map(|i| i.name), Ok("nuevo".to_owned()));
    assert_eq!(
        source.appimage_inspect("/x.AppImage").expect("call"),
        Err(Reason::NotAppimage)
    );
    assert!(source.appimage_inspect("x.AppImage").is_err());
    let down = FakeSource::preview().with_link(Link::Stopped);
    assert!(matches!(
        down.appimage_inspect(PATH),
        Err(CallError::Unreachable(Link::Stopped))
    ));
}

#[test]
fn check_derives_from_the_items_unless_set() {
    let source = FakeSource::preview();
    let all = source.appimage_check(None).expect("call").expect("allowed");
    assert_eq!(all.len(), 5);
    let one = source
        .appimage_check(Some("obsidian"))
        .expect("call")
        .expect("allowed");
    assert_eq!(one.len(), 1);
    source.set_checked(Vec::new());
    assert!(source
        .appimage_check(None)
        .expect("call")
        .expect("allowed")
        .is_empty());
}

#[test]
fn an_install_walks_the_phases_and_ends_with_a_version() {
    let (source, sha) = staged("nuevo");
    let started = one(&source, install(&sha, false));
    assert_eq!(started.status, ResultStatus::Accepted);
    assert_eq!(started.job.as_deref(), Some("nuevo"));
    let mut phases = Vec::new();
    while let Some(job) = appimage(&source, "nuevo").and_then(|a| a.job) {
        assert_eq!(job.kind, AppimageJobKind::Install);
        assert_eq!(appimage(&source, "nuevo").and_then(|a| a.version), None);
        phases.push(job.phase);
        source.advance_job();
    }
    assert_eq!(
        phases,
        [
            JobPhase::Download,
            JobPhase::Verify,
            JobPhase::Extract,
            JobPhase::Scan,
            JobPhase::Switch
        ]
    );
    let done = appimage(&source, "nuevo").expect("item");
    assert_eq!(done.version.as_deref(), Some("2.0.0"));
    assert!(done.installed_at.is_some() && done.last_failure.is_none());
    assert!(profile(&source, "nuevo").is_some_and(|p| p.values.network && !p.values.dri));
}

#[test]
fn an_install_is_refused_for_a_changed_file_an_existing_name_or_a_busy_job() {
    let (source, sha) = staged("obsidian");
    assert_eq!(
        refused(&source, install(&"b".repeat(64), true)),
        Some(Reason::ChangedSince)
    );
    assert_eq!(refused(&source, install(&sha, false)), Some(Reason::Exists));
    assert_eq!(
        one(&source, install(&sha, true)).status,
        ResultStatus::Accepted
    );
    assert_eq!(refused(&source, install(&sha, true)), Some(Reason::Busy));
    let update = Action::AppimageUpdate {
        name: "krita".to_owned(),
    };
    assert_eq!(refused(&source, update), Some(Reason::Busy));
}

#[test]
fn an_update_moves_to_the_available_version() {
    let source = FakeSource::preview();
    let update = |name: &str| Action::AppimageUpdate {
        name: name.to_owned(),
    };
    assert_eq!(refused(&source, update("muestra")), Some(Reason::NoUpdate));
    let waiting = source
        .appimages()
        .into_iter()
        .find(|a| a.update.available.is_some() && a.review.is_none())
        .expect("an update waits");
    one(&source, update(&waiting.key));
    let job = appimage(&source, &waiting.key).and_then(|a| a.job);
    assert_eq!(job.map(|j| j.kind), Some(AppimageJobKind::Update));
    finish(&source);
    let after = appimage(&source, &waiting.key).expect("item");
    assert_eq!(after.version, waiting.update.available);
    assert_eq!(after.update.available, None);
    assert_eq!(after.previous.and_then(|p| p.version), waiting.version);
}

#[test]
fn cancel_fail_and_review_end_a_job() {
    let (source, sha) = staged("nuevo");
    let cancel = Action::AppimageCancel {
        name: "nuevo".to_owned(),
    };
    one(&source, install(&sha, false));
    assert_eq!(one(&source, cancel.clone()).status, ResultStatus::Applied);
    assert!(appimage(&source, "nuevo").is_none());
    assert!(profile(&source, "nuevo").is_none());

    one(&source, install(&sha, false));
    for _ in 0..4 {
        source.advance_job();
    }
    assert_eq!(one(&source, cancel).status, ResultStatus::Already);
    source.fail_job(Reason::Detected);
    let failed = appimage(&source, "nuevo").expect("item");
    assert!(failed.job.is_none());
    assert_eq!(
        failed.last_failure.map(|f| f.reason),
        Some(Reason::Detected)
    );
    let dismiss = Action::AppimageDismiss {
        name: "nuevo".to_owned(),
    };
    one(&source, dismiss);
    assert_eq!(
        appimage(&source, "nuevo").and_then(|a| a.last_failure),
        None
    );

    let waiting = source
        .appimages()
        .into_iter()
        .find(|a| a.update.available.is_some() && a.review.is_none())
        .expect("an update waits");
    one(
        &source,
        Action::AppimageUpdate {
            name: waiting.key.clone(),
        },
    );
    source.review_job();
    let item = appimage(&source, &waiting.key).expect("item");
    assert!(item.job.is_none() && item.review.is_some());
}
