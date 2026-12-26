//! Permisos: tests of the isolation profiles' group, editor and calls, over the preview's data.
// language-contract: product-copy

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaState, AreaView, CallError, FakeSource, Link,
    PathMode, PortalKey, ProfileBusPolicy, ProfileItem, Source, NEEDS_NEWER,
};
use celestina_ui::{Key, UiEvent};

use super::{
    dialogs,
    list::{self, Target},
    profile,
    profile_dialogs::{self as modals, Modal},
    profile_page::{typed_bus, typed_path},
    tests::{
        click, dialog_texts, drive, env_of, find, focusable, has, page, page_texts, preview,
        select, NARROW, WIDE,
    },
    Outcome, Permissions, UNDO,
};
use crate::{copy, copy_profiles as words, source::Env};

/// A Calisto older than protocol 8: the profile areas are unreadable for that reason.
struct Older(FakeSource);

impl Source for Older {
    fn link(&self) -> Link {
        Link::Ready
    }

    fn actions(&self) -> Vec<ActionKind> {
        Vec::new()
    }

    fn area(&self, area: Area) -> AreaView {
        if area == Area::Profiles {
            return AreaView {
                state: AreaState::Unavailable,
                reason: Some(NEEDS_NEWER.to_owned()),
                ..AreaView::default()
            };
        }
        self.0.area(area)
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.0.act(actions, dry_run)
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.0.undo(id)
    }
}

fn item(env: &Env, name: &str) -> ProfileItem {
    env.source
        .profiles()
        .into_iter()
        .find(|item| item.key == name)
        .unwrap_or_else(|| unreachable!("{name} is in the preview"))
}

fn profile_of(name: &str) -> Target {
    Target::Profile(name.to_owned())
}

fn on(env: &Env, name: &str) -> Permissions {
    let mut p = Permissions::new();
    select(&mut p, env, profile_of(name));
    p
}

fn typed(p: &mut Permissions, env: &Env, field: celestina_app::FieldId, text: &str) {
    let handled = p.handle(&UiEvent::FieldChanged(field), env, Some(text));
    assert!(handled.taken);
}

fn said(outcome: &Outcome) -> &str {
    match outcome {
        Outcome::Said { text, undoable } => {
            assert!(*undoable, "a profile change can be undone");
            text
        }
        Outcome::Quiet => unreachable!("the change said nothing"),
    }
}

#[test]
fn the_group_of_profiles_stands_between_the_global_entry_and_flatpak() {
    let env = preview();
    let found = page_texts(&Permissions::new(), &env);
    let at = |text: &str| found.iter().position(|t| t == text);
    let global = at(copy::permissions::GLOBAL_NAME);
    let group = at(&words::GROUP.to_uppercase());
    let add = at(words::ADD);
    let flatpak = at(&words::FLATPAK_GROUP.to_uppercase());
    assert!(global < group && group < add && add < flatpak, "{found:?}");
    assert!(at("zen") > group && at("zen") < add);
    assert!(has(&found, words::SUB_OPEN), "mpv runs");
    assert!(has(&found, words::SUB_BAD), "gimp has an error");
    let p = Permissions::new();
    let view = page(&p, &env, WIDE);
    let mut keys = Vec::new();
    focusable(&view, &mut keys);
    assert!(keys.contains(&list::add_key()));
    assert!(keys.contains(&list::row_key(&profile_of("mpv"))));
}

#[test]
fn an_older_calisto_shows_no_group_and_a_read_only_one_adds_nothing() {
    let env = env_of(Older(FakeSource::preview()));
    let found = page_texts(&Permissions::new(), &env);
    assert!(!has(&found, &words::GROUP.to_uppercase()), "{found:?}");
    assert!(!has(&found, words::ADD));
    let env = env_of(FakeSource::preview().with_link(Link::ReadOnly));
    let found = page_texts(&Permissions::new(), &env);
    assert!(has(&found, &words::GROUP.to_uppercase()));
    assert!(!has(&found, words::ADD));
}

#[test]
fn the_editor_names_every_block_and_every_control_is_reachable() {
    let env = preview();
    let p = on(&env, "mpv");
    for size in [WIDE, NARROW] {
        let view = page(&p, &env, size);
        let mut keys = Vec::new();
        focusable(&view, &mut keys);
        for key in [
            profile::remove_key(),
            profile::switch_key(&calisto_client::ProfileKey::Network),
            profile::portal_key(&PortalKey::Camera),
            profile::path_key("xdg-videos"),
            profile::path_add_key(),
            profile::bus_key("org.mpris.MediaPlayer2.mpv"),
            profile::find_key(),
        ] {
            assert!(keys.contains(&key), "{key:?} at {size:?}");
            assert!(find(&view, key)
                .is_some_and(|node| !node.children.is_empty() || node.label.is_some()));
        }
    }
    let found = page_texts(&p, &env);
    for title in [
        words::SHARE,
        words::SOCKETS,
        words::DEVICES,
        words::FILES,
        words::PORTALS,
        words::BUS,
        words::LAUNCHER,
    ] {
        assert!(has(&found, &title.to_uppercase()), "{title}");
    }
    for text in [
        words::OPEN_BANNER,
        words::SOUND,
        words::MIC_CHIP,
        words::LOOK,
        words::NOT_OFFERED[0].0,
        "org.calisto.run.mpv · tapa",
        "~/.local/share/calisto/homes/org.calisto.run.mpv",
        "~/Vídeos",
        "en el menú · Exec=calisto-run mpv -- /usr/bin/mpv --player-operation-mode=pseudo-gui --",
    ] {
        assert!(
            found.iter().any(|t| t == text || t.starts_with(text)),
            "{text:?} {found:#?}"
        );
    }
    assert_eq!(p.status(&env), Some(words::status(8)));
}

#[test]
fn hand_edits_the_mime_line_and_a_broken_file_are_said() {
    let env = preview();
    let zen = page_texts(&on(&env, "zen"), &env);
    assert!(has(&zen, words::HAND_EDITED));
    assert!(
        has(
            &zen,
            "xdg-mime default org.calisto.run.zen.desktop application/xhtml+xml x-scheme-handler/https"
        ),
        "{zen:#?}"
    );
    let gimp = page_texts(&on(&env, "gimp"), &env);
    assert!(has(&gimp, words::BAD_TITLE));
    assert!(
        has(
            &gimp,
            &words::bad_line(Some(14), Some("filesystem"), "unknown key `filesystem`")
        ),
        "{gimp:#?}"
    );
    assert!(
        !has(&gimp, &words::SHARE.to_uppercase()),
        "nothing else is known"
    );
    let mut p = on(&env, "gimp");
    let key = profile::switch_key(&calisto_client::ProfileKey::Network);
    assert_eq!(drive(&mut p, &env, &click(key)), Outcome::Quiet);
}

#[test]
fn a_switch_asks_calisto_says_it_and_undoes() {
    let env = preview();
    let mut p = on(&env, "mpv");
    let key = profile::switch_key(&calisto_client::ProfileKey::Network);
    let outcome = drive(&mut p, &env, &click(key));
    assert_eq!(
        said(&outcome),
        words::changed("mpv", words::NETWORK, true, true)
    );
    assert!(item(&env, "mpv").values.network);
    let undone = drive(&mut p, &env, &UiEvent::NoticeAction(UNDO));
    assert_eq!(
        undone,
        Outcome::Said {
            text: copy::drift::UNDONE.to_owned(),
            undoable: false
        }
    );
    assert!(!item(&env, "mpv").values.network);
}

#[test]
fn portals_paths_and_bus_names_go_one_action_each() {
    let env = preview();
    let mut p = on(&env, "mpv");
    drive(
        &mut p,
        &env,
        &click(profile::portal_key(&PortalKey::Camera)),
    );
    assert!(item(&env, "mpv").portals.contains(&PortalKey::Camera));
    drive(&mut p, &env, &click(profile::path_key("xdg-music")));
    assert!(item(&env, "mpv")
        .paths
        .iter()
        .all(|path| path.path != "xdg-music"));
    typed(&mut p, &env, profile::PATH_FIELD, " ~/Samples:ro ");
    drive(&mut p, &env, &click(profile::path_add_key()));
    let added = item(&env, "mpv").paths;
    assert!(added
        .iter()
        .any(|a| a.path == "~/Samples" && a.mode == PathMode::Ro));
    typed(&mut p, &env, profile::BUS_FIELD, "org.example.Player:own");
    drive(&mut p, &env, &UiEvent::Activate(profile::bus_field_key()));
    assert!(item(&env, "mpv")
        .bus
        .iter()
        .any(|b| b.name == "org.example.Player" && b.policy == ProfileBusPolicy::Own));
    drive(&mut p, &env, &click(profile::bus_key("org.example.Player")));
    assert_eq!(item(&env, "mpv").bus.len(), 1);
}

#[test]
fn a_refused_path_says_why_and_an_empty_field_asks_nothing() {
    let env = preview();
    let mut p = on(&env, "mpv");
    assert!(p
        .handle(&click(profile::path_add_key()), &env, None)
        .job
        .is_none());
    typed(&mut p, &env, profile::PATH_FIELD, "~/.ssh");
    assert_eq!(
        drive(&mut p, &env, &click(profile::path_add_key())),
        Outcome::Quiet
    );
    assert!(p.dialog().is_some(), "the refusal opens its dialog");
    assert_eq!(typed_path(""), None);
    assert_eq!(
        typed_path("xdg-music:ro"),
        Some(("xdg-music".to_owned(), PathMode::Ro))
    );
    assert_eq!(typed_path("~/a"), Some(("~/a".to_owned(), PathMode::Rw)));
    assert_eq!(
        typed_bus("org.a.B"),
        Some(("org.a.B".to_owned(), ProfileBusPolicy::Talk))
    );
}

#[test]
fn panic_shows_on_the_row_the_banner_and_the_status() {
    let source = FakeSource::preview();
    let on_result = source.act(&[Action::Panic { on: true }], false);
    assert!(on_result.is_ok());
    let env = env_of(source);
    let p = on(&env, "mpv");
    let found = page_texts(&p, &env);
    assert!(has(&found, words::SUB_PANIC));
    assert!(has(&found, words::PANIC_BANNER));
    assert!(!has(&found, words::OPEN_BANNER));
    assert_eq!(p.status(&env).as_deref(), Some(words::PANIC_STATUS));
}

#[test]
fn a_key_of_nothing_is_not_taken() {
    let env = preview();
    let mut p = on(&env, "mpv");
    assert!(!p.handle(&click(Key::named("nothing")), &env, None).taken);
}

fn press(p: &mut Permissions, env: &Env, key: Key) -> Outcome {
    drive(p, env, &click(key))
}

/// The create dialog with `entry` picked and «Siguiente» pressed.
fn next(env: &Env, entry: &str) -> Permissions {
    let mut p = Permissions::new();
    press(&mut p, env, list::add_key());
    press(&mut p, env, modals::candidate_key(entry));
    press(&mut p, env, dialogs::ok_key());
    p
}

#[test]
fn the_create_dialog_puts_what_cannot_be_isolated_last_and_searches() {
    let env = preview();
    let mut p = Permissions::new();
    press(&mut p, &env, list::add_key());
    let all = modals::candidates(&env, "");
    let first_blocked = all.iter().position(|c| c.x11.is_some() || c.shell_exec);
    assert!(all[first_blocked.unwrap_or(0)..]
        .iter()
        .all(|c| c.x11.is_some() || c.shell_exec));
    let found = dialog_texts(&p, &env);
    assert!(has(&found, words::CREATE_TEXT));
    assert!(has(&found, words::NEEDS_X11));
    assert!(has(&found, words::IS_SHELL));
    typed(&mut p, &env, modals::SEARCH_FIELD, "ardour");
    let found = dialog_texts(&p, &env);
    assert!(
        has(&found, "Ardour") && !has(&found, "Audacity"),
        "{found:?}"
    );
    // «Siguiente» waits for a pick.
    press(&mut p, &env, dialogs::ok_key());
    assert!(matches!(p.iso_modal(), Some(Modal::Create { .. })));
}

#[test]
fn x11_and_shell_entries_are_refused_with_the_reason() {
    let env = preview();
    let audacity = dialog_texts(&next(&env, "audacity.desktop"), &env);
    assert!(has(&audacity, &words::x11_title("Audacity")));
    assert!(has(
        &audacity,
        &words::x11_text(&words::x11_forces("GDK_BACKEND=x11"))
    ));
    assert!(!has(&audacity, words::ISOLATE));
    let sampler = dialog_texts(&next(&env, "decent-sampler.desktop"), &env);
    assert!(has(&sampler, &words::x11_text(words::X11_WHY_LOADS)));
    let shell = dialog_texts(&next(&env, "scrcpy.desktop"), &env);
    assert!(has(&shell, words::SHELL_TEXT));
}

#[test]
fn the_confirm_warns_of_an_own_entry_and_of_chromium() {
    let env = preview();
    let own = dialog_texts(&next(&env, "blueman-manager.desktop"), &env);
    assert!(has(
        &own,
        &words::own_entry_warning("blueman-manager.desktop")
    ));
    let claude = dialog_texts(&next(&env, "com.anthropic.Claude.desktop"), &env);
    assert!(has(
        &claude,
        &words::chromium_warning("/usr/lib/claude-desktop/chrome-sandbox")
    ));
}

#[test]
fn isolating_makes_the_profile_shows_it_and_undoes() {
    let env = preview();
    let mut p = next(&env, "ardour9.desktop");
    let outcome = press(&mut p, &env, dialogs::ok_key());
    assert_eq!(said(&outcome), words::isolated("Ardour"));
    assert!(p.iso_modal().is_none());
    assert_eq!(item(&env, "ardour9").entry, "ardour9.desktop");
    assert!(has(&page_texts(&p, &env), "ardour9.desktop"));
    drive(&mut p, &env, &UiEvent::NoticeAction(UNDO));
    assert!(env.source.profiles().iter().all(|i| i.key != "ardour9"));
}

#[test]
fn removing_a_profile_asks_says_so_and_comes_back_with_undo() {
    let env = preview();
    let mut p = on(&env, "mpv");
    press(&mut p, &env, profile::remove_key());
    let asked = dialog_texts(&p, &env);
    assert!(has(&asked, &words::remove_title("mpv")));
    assert!(press(&mut p, &env, dialogs::cancel_key()) == Outcome::Quiet);
    press(&mut p, &env, profile::remove_key());
    let outcome = press(&mut p, &env, dialogs::ok_key());
    assert_eq!(said(&outcome), words::profile_removed("mpv"));
    let found = page_texts(&p, &env);
    assert!(has(&found, words::REMOVED_TITLE), "{found:?}");
    drive(&mut p, &env, &UiEvent::NoticeAction(UNDO));
    assert_eq!(item(&env, "mpv").key, "mpv");
    assert!(!has(&page_texts(&p, &env), words::REMOVED_TITLE));
}

#[test]
fn found_folders_are_proposed_unticked_and_only_the_ticked_are_added() {
    let env = preview();
    let mut p = on(&env, "mpv");
    press(&mut p, &env, profile::find_key());
    assert!(has(&dialog_texts(&p, &env), words::FIND_SEARCHING));
    let job = p.take_find();
    assert!(job.is_some());
    if let Some(job) = job {
        p.found(job.run());
    }
    let found = dialog_texts(&p, &env);
    assert!(has(&found, "~/.config/mpv"), "{found:?}");
    assert!(has(&found, "carpeta con el nombre de la app en ~/.cache"));
    press(&mut p, &env, dialogs::ok_key());
    assert!(p.iso_modal().is_some(), "nothing is ticked");
    press(&mut p, &env, modals::pick_key("/home/user/.config/mpv"));
    let outcome = press(&mut p, &env, dialogs::ok_key());
    assert_eq!(said(&outcome), words::folders_added("mpv", 1));
    let paths = item(&env, "mpv").paths;
    assert!(paths
        .iter()
        .any(|a| a.path == "/home/user/.config/mpv" && a.mode == PathMode::Rw));
    assert!(paths.iter().all(|a| a.path != "/home/user/.cache/mpv"));
}

#[test]
fn an_application_without_folders_says_so_and_offers_no_add() {
    let env = preview();
    let mut p = on(&env, "obsidian");
    press(&mut p, &env, profile::find_key());
    if let Some(job) = p.take_find() {
        p.found(job.run());
    }
    let found = dialog_texts(&p, &env);
    assert!(has(&found, words::FIND_NOTHING), "{found:?}");
    assert!(!has(&found, words::ADD_BUTTON));
}

#[test]
fn a_launch_opens_on_the_profile_it_names() {
    let env = preview();
    let mut p = Permissions::new();
    p.open_profile("zen".to_owned());
    assert!(has(&page_texts(&p, &env), words::HAND_EDITED));
}
