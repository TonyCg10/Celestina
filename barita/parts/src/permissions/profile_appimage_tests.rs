//! Permisos: tests of what an AppImage adds to its profile's editor, over the preview's data.
// language-contract: product-copy

use calisto_client::{Action, ProfileKey, Reason, X11Support};
use celestina_ui::{Key, UiEvent};

use super::{
    dialogs,
    list::Target,
    profile, profile_appimage as image,
    profile_dialogs::{self as modals, Modal},
    tests::{
        click, dialog_texts, drive, find, focusable, has, page, page_texts, preview, select,
        NARROW, WIDE,
    },
    Outcome, Permissions, UNDO,
};
use crate::{copy_profiles as words, source::Env};

fn on(env: &Env, name: &str) -> Permissions {
    let mut p = Permissions::new();
    select(&mut p, env, Target::Profile(name.to_owned()));
    p
}

fn press(p: &mut Permissions, env: &Env, key: Key) -> Outcome {
    drive(p, env, &click(key))
}

fn version(env: &Env, name: &str) -> Option<String> {
    image::of(env, name).and_then(|app| app.version)
}

fn reviewing(env: &Env, name: &str) -> bool {
    image::of(env, name).is_some_and(|app| app.review.is_some())
}

fn typed(p: &mut Permissions, env: &Env, text: &str) {
    let handled = p.handle(&UiEvent::FieldChanged(modals::KEY_FIELD), env, Some(text));
    assert!(handled.taken);
}

fn contains(found: &[String], part: &str) -> bool {
    found.iter().any(|text| text.contains(part))
}

#[test]
fn the_rows_say_the_version_the_new_one_and_a_waiting_review() {
    let env = preview();
    let found = page_texts(&Permissions::new(), &env);
    assert!(has(&found, "AppImage · 1.9.10"), "{found:?}");
    assert!(has(&found, "AppImage · 5.2.9 · hay 5.2.10"), "{found:?}");
    assert!(has(&found, words::SUB_APPIMAGE_REVIEW));
}

#[test]
fn the_origin_block_stands_before_sharing_with_only_what_calisto_says() {
    let env = preview();
    let found = page_texts(&on(&env, "obsidian"), &env);
    let at = |text: &str| found.iter().position(|t| t == text);
    let origin = at(&words::ORIGIN.to_uppercase());
    assert!(
        origin.is_some() && origin < at(&words::SHARE.to_uppercase()),
        "{found:?}"
    );
    for text in [
        "AppImage 1.9.10",
        words::OPEN_MALAQUITA,
        words::UNSIGNED,
        words::UNSIGNED_TEXT,
        words::UNSIGNED_CHIP,
        words::ELECTRON_TITLE,
        words::ELECTRON_TEXT,
        words::PROGRAM,
        words::ICON_ROW,
    ] {
        assert!(has(&found, text), "{text:?} {found:#?}");
    }
    assert!(found
        .iter()
        .any(|t| t.starts_with("org.calisto.run.obsidian")));
    assert!(contains(&found, "Desde github.com."), "{found:#?}");
    assert!(contains(&found, "Guardada la 1.9.4"));
    assert!(contains(&found, "· limpio."));
    assert!(!contains(&found, "Instalado desde"));
    assert!(!contains(&found, "previous.AppImage"));
    assert!(
        !has(&found, words::HIDES) && !has(&found, words::HIDES_OWN),
        "no entry is hidden"
    );
    let mpv = page_texts(&on(&env, "mpv"), &env);
    assert!(!has(&mpv, &words::ORIGIN.to_uppercase()));
    assert!(!has(&mpv, words::PROGRAM));
}

#[test]
fn a_signed_one_shows_its_key_and_proposes_without_granting() {
    let env = preview();
    let mut p = on(&env, "krita");
    let found = page_texts(&p, &env);
    assert!(has(&found, "huella … D2F1 8C03 55E7 A9B4"), "{found:#?}");
    assert!(has(&found, words::SIGNED_CHIP));
    assert!(contains(
        &found,
        "Hay una versión nueva: 5.2.10. Se instala desde Malaquita."
    ));
    assert!(has(&found, words::NO_PREVIOUS));
    assert!(has(&found, words::FRESH_TITLE));
    let gpu = words::proposes("usr/lib/libGL.so.1");
    assert!(has(&found, &gpu));
    assert!(has(&found, &words::proposes("usr/lib/libpulse.so.0")));
    assert_eq!(
        found.iter().filter(|t| *t == words::PROPOSED).count(),
        2,
        "{found:#?}"
    );
    let profile = env.source.profiles().into_iter().find(|i| i.key == "krita");
    assert!(profile.is_some_and(|i| !i.values.dri && !i.values.pulseaudio && !i.values.network));
    press(&mut p, &env, profile::switch_key(&ProfileKey::Dri));
    let found = page_texts(&p, &env);
    assert!(!has(&found, &gpu), "granted: nothing left to propose");
    assert!(!has(&found, words::FRESH_TITLE));
}

#[test]
fn a_detection_is_said_and_so_is_the_last_failure() {
    let env = preview();
    let found = page_texts(&on(&env, "muestra"), &env);
    assert!(has(&found, words::DETECTED_TITLE), "{found:#?}");
    assert!(has(
        &found,
        &words::detected_text(Some("Eicar-Test-Signature"))
    ));
    assert!(contains(&found, "detectado: Eicar-Test-Signature."));
    assert!(contains(&found, words::NO_UPDATES));
    assert!(has(&found, words::FAILED_LAST));
}

#[test]
fn the_new_controls_are_reachable_and_named() {
    let env = preview();
    let p = on(&env, "kdenlive");
    for size in [WIDE, NARROW] {
        let view = page(&p, &env, size);
        let mut keys = Vec::new();
        focusable(&view, &mut keys);
        for key in [image::malaquita_key(), image::review_key()] {
            assert!(keys.contains(&key), "{key:?} at {size:?}");
            assert!(find(&view, key)
                .is_some_and(|node| !node.children.is_empty() || node.label.is_some()));
        }
    }
}

#[test]
fn removing_an_appimage_profile_points_to_malaquita_and_asks_calisto_nothing() {
    let env = preview();
    let mut p = on(&env, "obsidian");
    press(&mut p, &env, profile::remove_key());
    let asked = dialog_texts(&p, &env);
    assert!(has(&asked, &words::managed_title("Obsidian")), "{asked:?}");
    assert!(has(&asked, &words::managed_text("obsidian")));
    assert!(has(&asked, words::OPEN_MALAQUITA));
    assert!(!has(&asked, words::REMOVE_PROFILE));
    let handled = p.handle(&click(dialogs::ok_key()), &env, None);
    assert!(handled.taken && handled.job.is_none());
    assert!(p.iso_modal().is_none());
    assert!(env.source.profiles().iter().any(|i| i.key == "obsidian"));
}

#[test]
fn a_changed_key_is_accepted_only_with_the_name_typed_and_comes_back_with_undo() {
    let env = preview();
    let mut p = on(&env, "kdenlive");
    let found = page_texts(&p, &env);
    assert!(has(&found, &words::review_title(Some("25.12.0"), false)));
    press(&mut p, &env, image::review_key());
    let asked = dialog_texts(&p, &env);
    for text in [
        "Kdenlive 25.12.0: otra clave",
        words::KEY_CHANGED_TEXT,
        "fijada   0F3C 98A1 44D7 E2B0 6A19",
        "         C5E8 2B7D 4F60 91AE 3C27",
        "nueva    B8E2 5D07 13C9 A4F6 7E30",
        "         D91B 06C2 8A5F E347 1D9C",
        "         «KDE e.V. AppImage key»",
        "Escribe «kdenlive» para aceptar",
        words::KEEP_OLD,
        words::ACCEPT_KEY,
    ] {
        assert!(has(&asked, text), "{text:?} {asked:#?}");
    }
    typed(&mut p, &env, "Kdenlive");
    let handled = p.handle(&click(dialogs::ok_key()), &env, None);
    assert!(handled.job.is_none(), "the name is not the key");
    assert!(p.iso_modal().is_some() && reviewing(&env, "kdenlive"));
    typed(&mut p, &env, "kdenlive");
    let outcome = press(&mut p, &env, dialogs::ok_key());
    assert_eq!(
        outcome,
        Outcome::Said {
            text: words::key_accepted("Kdenlive", Some("25.12.0"), false),
            undoable: true
        }
    );
    assert_eq!(version(&env, "kdenlive").as_deref(), Some("25.12.0"));
    drive(&mut p, &env, &UiEvent::NoticeAction(UNDO));
    assert!(reviewing(&env, "kdenlive"));
}

#[test]
fn keeping_the_old_one_leaves_the_review_waiting() {
    let env = preview();
    let mut p = on(&env, "kdenlive");
    press(&mut p, &env, image::review_key());
    assert_eq!(press(&mut p, &env, dialogs::cancel_key()), Outcome::Quiet);
    assert!(p.iso_modal().is_none() && reviewing(&env, "kdenlive"));
}

#[test]
fn an_unsigned_download_has_its_own_words() {
    let env = preview();
    let mut p = on(&env, "cuaderno");
    press(&mut p, &env, image::review_key());
    let asked = dialog_texts(&p, &env);
    assert!(has(&asked, "Cuaderno de ejemplo 2.2.0 llega sin firma"));
    assert!(has(&asked, words::KEY_UNSIGNED_TEXT));
    assert!(has(&asked, words::KEY_NEW_UNSIGNED), "{asked:#?}");
    assert!(has(&asked, words::ACCEPT_UNSIGNED));
    typed(&mut p, &env, "cuaderno");
    press(&mut p, &env, dialogs::ok_key());
    assert!(!reviewing(&env, "cuaderno"));
}

#[test]
fn a_stale_review_is_refused_in_readable_words() {
    let env = preview();
    let mut p = on(&env, "kdenlive");
    press(&mut p, &env, image::review_key());
    typed(&mut p, &env, "kdenlive");
    let gone = image::of(&env, "kdenlive").map(|app| app.reject_key_action());
    assert!(gone.is_some_and(|action| env.source.act(&[action], false).is_ok()));
    assert!(matches!(p.iso_modal(), Some(Modal::Key { .. })));
    assert_eq!(press(&mut p, &env, dialogs::ok_key()), Outcome::Quiet);
    let said = dialog_texts(&p, &env);
    let words_of = words::appimage_reason(&Reason::NotPending, "kdenlive", X11Support::Ready);
    assert!(words_of.is_some_and(|text| has(&said, &text)), "{said:?}");
    let typed_wrong = words::appimage_reason(&Reason::TypedMismatch, "Kdenlive", X11Support::Ready);
    assert!(typed_wrong.is_some_and(|t| t.contains("«Kdenlive»") && !t.contains("paquete")));
    assert!(matches!(
        image::of(&env, "kdenlive").map(|app| app.reject_key_action()),
        Some(Action::AppimageKeyReject { .. })
    ));
}
