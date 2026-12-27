//! Permisos: tests of what the isolation profiles must not do (grant what nobody confirmed, send
//! a stale key, paste a shell word) and of what they say when a file or a server is hostile.
// language-contract: product-copy

use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaView, CallError, Effect, FakeSource, FoundFolder,
    Item, Link, ProfileItem, Reason, ResultStatus, Source, X11Support,
};
use celestina_app::{FieldId, Fields, UiEvent};
use celestina_ui::Key;

use super::{
    dialogs, list,
    list::Target,
    profile, profile_appimage as image,
    profile_dialogs::{self as modals, Modal},
    tests::{
        build, click, dialog_texts, drive, env_of, find, has, page_texts, preview, select, texts_of,
    },
    Outcome, Permissions,
};
use crate::{
    copy_profiles as words,
    source::{Env, Found},
    widgets::tilde_under,
};

/// The preview with the answers one test wants instead.
struct Tweaked {
    inner: FakeSource,
    on: Arc<AtomicBool>,
    areas: fn(Area, &mut AreaView),
    accepts: bool,
    answer: Option<ActionResult>,
    acts: Arc<AtomicUsize>,
}

impl Tweaked {
    fn new(areas: fn(Area, &mut AreaView)) -> Tweaked {
        Tweaked {
            inner: FakeSource::preview(),
            on: Arc::new(AtomicBool::new(true)),
            areas,
            accepts: true,
            answer: None,
            acts: Arc::default(),
        }
    }
}

impl Source for Tweaked {
    fn link(&self) -> Link {
        Link::Ready
    }

    fn actions(&self) -> Vec<ActionKind> {
        let mut actions = self.inner.actions();
        if !self.accepts && self.on.load(Ordering::SeqCst) {
            actions.retain(|a| *a != ActionKind::AppimageKeyAccept);
        }
        actions
    }

    fn area(&self, area: Area) -> AreaView {
        let mut view = self.inner.area(area);
        if self.on.load(Ordering::SeqCst) {
            (self.areas)(area, &mut view);
        }
        view
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.acts.fetch_add(1, Ordering::SeqCst);
        match &self.answer {
            Some(answer) => Ok(answer.clone()),
            None => self.inner.act(actions, dry_run),
        }
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.inner.undo(id)
    }
}

fn same(_: Area, _: &mut AreaView) {}

struct Typed(&'static str, &'static str);

impl Fields for Typed {
    fn text(&self, id: FieldId) -> Option<String> {
        let text = if id == profile::PATH_FIELD {
            self.0
        } else {
            self.1
        };
        (!text.is_empty()).then(|| text.to_owned())
    }

    fn set_text(&mut self, _: FieldId, _: &str) -> bool {
        false
    }
}

fn on(env: &Env, name: &str) -> Permissions {
    let mut p = Permissions::new();
    select(&mut p, env, Target::Profile(name.to_owned()));
    p
}

fn press(p: &mut Permissions, env: &Env, key: Key) -> Outcome {
    drive(p, env, &click(key))
}

fn item(env: &Env, name: &str) -> ProfileItem {
    env.source
        .profiles()
        .into_iter()
        .find(|item| item.key == name)
        .unwrap_or_else(|| unreachable!("{name} is in the preview"))
}

fn contains(found: &[String], part: &str) -> bool {
    found.iter().any(|text| text.contains(part))
}

fn typed(p: &mut Permissions, env: &Env, field: FieldId, text: &str) {
    assert!(
        p.handle(&UiEvent::FieldChanged(field), env, Some(text))
            .taken
    );
}

fn reviewing(env: &Env, name: &str) -> Permissions {
    let mut p = on(env, name);
    press(&mut p, env, image::review_key());
    typed(&mut p, env, modals::KEY_FIELD, name);
    p
}

#[test]
fn a_click_inside_a_field_grants_nothing_and_enter_does() {
    let env = preview();
    let mut p = on(&env, "mpv");
    let before = item(&env, "mpv");
    typed(&mut p, &env, profile::PATH_FIELD, "~/Sam");
    typed(&mut p, &env, profile::BUS_FIELD, "org.example");
    for key in [profile::path_field_key(), profile::bus_field_key()] {
        assert_eq!(press(&mut p, &env, key), Outcome::Quiet);
    }
    assert_eq!(item(&env, "mpv").paths, before.paths);
    assert_eq!(item(&env, "mpv").bus, before.bus);
    for key in [profile::path_field_key(), profile::bus_field_key()] {
        drive(&mut p, &env, &UiEvent::Activate(key));
    }
    let after = item(&env, "mpv");
    assert!(after.paths.iter().any(|a| a.path == "~/Sam"));
    assert!(after.bus.iter().any(|b| b.name == "org.example"));
}

#[test]
fn add_takes_what_the_field_shows_not_what_was_once_typed() {
    let env = preview();
    let mut p = on(&env, "mpv");
    let before = item(&env, "mpv");
    typed(&mut p, &env, profile::PATH_FIELD, "~/Sam");
    // The window has emptied its fields. Then the section changed and came back: empty again.
    p.iso.clear = false;
    p.iso.read_fields(&Typed("", ""));
    assert_eq!(press(&mut p, &env, profile::path_add_key()), Outcome::Quiet);
    assert_eq!(item(&env, "mpv").paths, before.paths);
    p.iso.read_fields(&Typed("~/Shown", ""));
    press(&mut p, &env, profile::path_add_key());
    assert!(item(&env, "mpv").paths.iter().any(|a| a.path == "~/Shown"));
}

#[test]
fn text_typed_on_one_profile_is_not_added_to_the_next() {
    let env = preview();
    let mut p = on(&env, "mpv");
    typed(&mut p, &env, profile::PATH_FIELD, "~/Sam");
    // Another profile opens before the window could empty its field.
    p.open_profile("zen".to_owned());
    let before = item(&env, "zen");
    p.iso.read_fields(&Typed("~/Sam", ""));
    assert_eq!(press(&mut p, &env, profile::path_add_key()), Outcome::Quiet);
    assert_eq!(item(&env, "zen").paths, before.paths);
}

#[test]
fn every_field_of_barita_has_its_own_id() {
    fn scan(dir: &std::path::Path, found: &mut Vec<String>) {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        for path in entries.map(|entry| entry.path()) {
            if path.is_dir() {
                scan(&path, found);
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                let marker = concat!("FieldId", "(0x");
                found.extend(
                    text.split(marker)
                        .skip(1)
                        .filter_map(|rest| rest.split(')').next())
                        .map(str::to_lowercase),
                );
            }
        }
    }
    let parts = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    scan(&parts.join("src"), &mut found);
    scan(&parts.join("../src"), &mut found);
    assert!(found.len() >= 11, "{found:?}");
    let mut unique = found.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), found.len(), "{found:?}");
}

#[test]
fn the_confirm_is_what_calisto_says_it_would_write() {
    let env = preview();
    let mut p = Permissions::new();
    press(&mut p, &env, list::add_key());
    press(
        &mut p,
        &env,
        modals::candidate_key("com.anthropic.Claude.desktop"),
    );
    press(&mut p, &env, dialogs::ok_key());
    let asked = dialog_texts(&p, &env);
    assert!(
        contains(&asked, "profiles/com-anthropic-claude.toml"),
        "{asked:#?}"
    );
    press(&mut p, &env, dialogs::ok_key());
    assert_eq!(
        item(&env, "com-anthropic-claude").entry,
        "com.anthropic.Claude.desktop"
    );
    assert_eq!(
        p.current(&env),
        Some(Target::Profile("com-anthropic-claude".to_owned()))
    );
}

#[test]
fn a_refusal_is_said_before_the_person_agrees() {
    let mut source = Tweaked::new(same);
    source.answer = Some(ActionResult {
        status: ResultStatus::Refused,
        dry_run: true,
        undo_id: None,
        reason: Some(Reason::Exists),
        protected_by: Vec::new(),
        warnings: Vec::new(),
        effects: Vec::new(),
        job: None,
    });
    let env = env_of(source);
    let mut p = Permissions::new();
    press(&mut p, &env, list::add_key());
    press(&mut p, &env, modals::candidate_key("ardour9.desktop"));
    press(&mut p, &env, dialogs::ok_key());
    assert!(p.iso_modal().is_none());
    let said = dialog_texts(&p, &env);
    let words_of = calisto_client::copy::reason(&ResultStatus::Refused, Some(&Reason::Exists));
    assert!(has(&said, words_of), "{said:?}");
}

#[test]
fn a_file_that_cannot_be_read_names_no_folder_to_remove() {
    let env = preview();
    let mut p = on(&env, "gimp");
    let found = page_texts(&p, &env);
    assert!(!contains(&found, "tapa "), "{found:#?}");
    assert!(!contains(&found, "Exec="));
    assert!(
        has(&found, "gimp.desktop"),
        "the entry it hides: {found:#?}"
    );
    press(&mut p, &env, profile::remove_key());
    let asked = dialog_texts(&p, &env);
    assert!(
        !asked.iter().any(|t| t.ends_with("/applications/")),
        "{asked:#?}"
    );
    assert!(contains(&asked, "applications/gimp.desktop"), "{asked:#?}");
}

#[test]
fn the_unsigned_review_says_the_pin_goes() {
    let env = preview();
    let unsigned = dialog_texts(&reviewing(&env, "cuaderno"), &env);
    assert!(has(&unsigned, words::KEY_UNSIGNED_CHECK_TEXT));
    assert!(!has(&unsigned, words::KEY_CHECK_TEXT));
    let changed = dialog_texts(&reviewing(&env, "kdenlive"), &env);
    assert!(has(&changed, words::KEY_CHECK_TEXT));
}

fn moved_on(area: Area, view: &mut AreaView) {
    if area != Area::Appimages {
        return;
    }
    for item in &mut view.items {
        if let Item::Appimage(app) = item {
            if let Some(review) = &mut app.review {
                review.since = "2030-01-01T00:00:00Z".to_owned();
            }
        }
    }
}

#[test]
fn a_review_that_changed_under_the_dialog_sends_nothing() {
    let source = Tweaked::new(moved_on);
    let (on_flag, acts) = (Arc::clone(&source.on), Arc::clone(&source.acts));
    on_flag.store(false, Ordering::SeqCst);
    let env = env_of(source);
    let mut p = reviewing(&env, "kdenlive");
    on_flag.store(true, Ordering::SeqCst);
    assert_eq!(press(&mut p, &env, dialogs::ok_key()), Outcome::Quiet);
    assert_eq!(acts.load(Ordering::SeqCst), 0);
    let said = dialog_texts(&p, &env);
    let why = words::appimage_reason(&Reason::Changed, "kdenlive", X11Support::Ready);
    assert!(why.is_some_and(|text| has(&said, &text)), "{said:?}");
}

#[test]
fn a_calisto_that_stopped_taking_keys_is_sent_none() {
    let mut source = Tweaked::new(same);
    source.accepts = false;
    let (on_flag, acts) = (Arc::clone(&source.on), Arc::clone(&source.acts));
    on_flag.store(false, Ordering::SeqCst);
    let env = env_of(source);
    let mut p = reviewing(&env, "kdenlive");
    on_flag.store(true, Ordering::SeqCst);
    press(&mut p, &env, dialogs::ok_key());
    assert_eq!(acts.load(Ordering::SeqCst), 0);
    assert!(p.iso_modal().is_none());
}

fn hostile(area: Area, view: &mut AreaView) {
    if area != Area::Appimages {
        return;
    }
    for item in &mut view.items {
        if let Item::Appimage(app) = item {
            app.name = "evil\u{202e}name".to_owned();
            if app.update.available.is_some() {
                app.update.available = Some(format!("9\u{202e}{}", "9".repeat(100)));
            }
        }
    }
}

#[test]
fn words_from_an_image_cannot_reorder_or_widen_the_page() {
    let env = env_of(Tweaked::new(hostile));
    let p = on(&env, "krita");
    let found = page_texts(&p, &env);
    assert!(!contains(&found, "\u{202e}"), "{found:#?}");
    assert!(
        contains(&found, &"9".repeat(100)),
        "the sentence has it all"
    );
    assert!(
        found
            .iter()
            .all(|t| !t.starts_with("9\u{fffd}") || t.chars().count() <= 24),
        "{found:#?}"
    );
}

#[test]
fn the_long_dialogs_scroll_and_keep_their_buttons_outside() {
    let env = preview();
    let p = reviewing(&env, "kdenlive");
    let view = build((640.0, 420.0), |cx| {
        p.modal(&env, cx)
            .unwrap_or_else(|| unreachable!("no dialog"))
    });
    let body = find(&view, modals::list_key());
    assert!(body.is_some_and(|body| {
        find(body, modals::key_field_key()).is_some() && find(body, dialogs::ok_key()).is_none()
    }));
    assert!(has(&texts_of(&view), words::KEEP_OLD));
}

#[test]
fn a_folder_of_another_account_is_written_in_full() {
    let home = Some("/home/user");
    assert_eq!(tilde_under("/home/user/x", home), "~/x");
    assert_eq!(tilde_under("/home/user", home), "~");
    assert_eq!(tilde_under("/home/user2/x", home), "/home/user2/x");
    assert_eq!(tilde_under("/home/other/x", home), "/home/other/x");
    assert_eq!(tilde_under("/home/user/x", None), "/home/user/x");
    let env = preview();
    assert_eq!(profile::person_home(&item(&env, "mpv")), Some("/home/user"));
}

#[test]
fn the_pasted_command_takes_every_type_and_no_shell_word() {
    let env = preview();
    let mut mpv = item(&env, "mpv");
    mpv.mime = [
        "video/mp4",
        "a/$(id)",
        "a/b;rm",
        "a/`x`",
        "a/b&c",
        "a/b!",
        "-a/b",
        "a b/c",
        "image/svg+xml",
    ]
    .map(str::to_owned)
    .to_vec();
    assert_eq!(
        profile::mime_command(&mpv).as_deref(),
        Some("xdg-mime default org.calisto.run.mpv.desktop video/mp4 image/svg+xml")
    );
    mpv.mime = vec!["a/b;c".to_owned()];
    assert_eq!(profile::mime_command(&mpv), None);
}

#[test]
fn a_folder_already_granted_is_not_offered_again() {
    let env = preview();
    let mut p = on(&env, "mpv");
    typed(&mut p, &env, profile::PATH_FIELD, "~/.config/mpv");
    press(&mut p, &env, profile::path_add_key());
    press(&mut p, &env, profile::find_key());
    if let Some(job) = p.take_find() {
        p.found(job.run());
    }
    let found = dialog_texts(&p, &env);
    assert!(!has(&found, "~/.config/mpv"), "{found:#?}");
    assert!(has(&found, "~/.cache/mpv"), "{found:#?}");

    press(&mut p, &env, dialogs::cancel_key());
    press(&mut p, &env, profile::find_key());
    let tag = p.take_find().map(|job| job.run().tag);
    p.found(Found {
        tag: tag.unwrap_or_default(),
        result: Ok(vec![FoundFolder {
            path: "/home/user/.config/mpv/".to_owned(),
            why: String::new(),
        }]),
    });
    assert!(has(&dialog_texts(&p, &env), words::FIND_ALL_GRANTED));
}

#[test]
fn calistos_english_is_said_in_spanish() {
    let line = words::bad_line(
        Some(7),
        Some("filesystems"),
        "a path the box never gets: /etc",
    );
    assert!(line.starts_with("Línea 7, clave «filesystems»: una ruta no está permitida."));
    let rest = words::bad_line(None, None, "something new");
    assert!(rest.starts_with("el archivo tiene algo que Calisto no admite."));
    assert!(words::update_failed("curl: oh").ends_with("falló la descarga."));
    assert!(!words::failure_detail(Some("weird thing"), &Reason::Io).contains("weird"));
}

#[test]
fn a_launch_that_failed_is_said_in_the_editor() {
    let env = preview();
    let failed = item(&env, "mpv").last_failure;
    let reason = failed.map(|f| f.reason).unwrap_or_default();
    assert!(!reason.is_empty());
    assert!(contains(&page_texts(&on(&env, "mpv"), &env), &reason));
}

#[test]
fn a_removal_stopped_by_a_hand_edit_names_the_file() {
    let mut source = Tweaked::new(same);
    source.answer = Some(ActionResult {
        status: ResultStatus::Refused,
        dry_run: false,
        undo_id: None,
        reason: Some(Reason::ChangedSince),
        protected_by: Vec::new(),
        warnings: Vec::new(),
        effects: vec![Effect::DesktopEntry {
            path: "/home/user/.local/share/applications/mpv.desktop".to_owned(),
            before: None,
            after: None,
        }],
        job: None,
    });
    let env = env_of(source);
    let mut p = on(&env, "mpv");
    press(&mut p, &env, profile::remove_key());
    assert!(matches!(p.iso_modal(), Some(Modal::Remove(_))));
    press(&mut p, &env, dialogs::ok_key());
    let said = dialog_texts(&p, &env);
    let why = words::changed_file("~/.local/share/applications/mpv.desktop");
    assert!(has(&said, &why), "{said:?}");
}
