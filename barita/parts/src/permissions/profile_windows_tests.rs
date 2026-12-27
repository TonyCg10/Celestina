//! Permisos: tests of the «Ventanas» row and of what an own X11 server changes in the dialogs.
// language-contract: product-copy

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaView, CallError, FakeSource, Link, ProfileKey,
    Reason, Source, X11Support,
};
use celestina_app::controls::segment_key;
use celestina_ui::{Key, UiEvent};

use super::{
    dialogs,
    list::{self, Target},
    profile_dialogs as modals, profile_windows as windows,
    tests::{
        click, dialog_texts, drive, env_of, find, focusable, has, page, page_texts, select, WIDE,
    },
    Outcome, Permissions,
};
use crate::{copy_profiles as words, source::Env};

const SIZES: [(f32, f32); 2] = [(1000.0, 680.0), (640.0, 420.0)];

/// The preview with `mpv` on an own X server if `on`, and the bridge in `ready`.
fn env(on: bool, ready: Option<bool>) -> Env {
    let source = FakeSource::preview();
    let set = Action::ProfileSet {
        name: "mpv".to_owned(),
        key: ProfileKey::X11,
        value: on,
    };
    source.act(&[set], false).expect("set x11");
    source.set_x11_ready(ready);
    env_of(source)
}

fn editor(env: &Env) -> Permissions {
    let mut p = Permissions::new();
    select(&mut p, env, Target::Profile("mpv".to_owned()));
    p
}

fn own_x11(env: &Env) -> bool {
    env.source
        .profiles()
        .iter()
        .any(|p| p.key == "mpv" && p.values.x11)
}

fn segment(at: usize) -> Key {
    segment_key(&windows::windows_key(), at)
}

fn next(env: &Env, entry: &str) -> Permissions {
    let mut p = Permissions::new();
    for key in [
        list::add_key(),
        modals::candidate_key(entry),
        dialogs::ok_key(),
    ] {
        drive(&mut p, env, &click(key));
    }
    p
}

#[test]
fn the_windows_row_follows_the_bridge() {
    for size in SIZES {
        for on in [false, true] {
            let env = env(on, Some(true));
            let p = editor(&env);
            let view = page(&p, &env, size);
            assert!(find(&view, segment(0)).is_some(), "{size:?}");
            let found = page_texts(&p, &env);
            assert!(has(&found, words::WINDOWS), "{found:?}");
            assert!(!has(&found, words::X11));
            assert!(has(
                &found,
                if on { "sockets=x11" } else { "sockets=wayland" }
            ));
            assert_eq!(has(&found, words::OWN_X11_TEXT), on);
            assert_eq!(has(&found, words::WINDOWS_WAYLAND_TEXT), !on);
            assert!(!has(&found, words::BRIDGE_GONE));
        }
    }
    let gone = env(true, Some(false));
    let found = page_texts(&editor(&gone), &gone);
    assert!(has(&found, words::BRIDGE_GONE), "{found:?}");

    let older = env(false, None);
    let p = editor(&older);
    let found = page_texts(&p, &older);
    assert!(has(&found, words::WAYLAND) && has(&found, words::X11));
    assert!(!has(&found, words::WINDOWS) && !has(&found, words::BRIDGE_GONE));
    assert!(find(&page(&p, &older, WIDE), segment(0)).is_none());
}

#[test]
fn choosing_by_keyboard_sends_one_change() {
    let env = env(false, Some(true));
    let mut p = editor(&env);
    let outcome = drive(&mut p, &env, &UiEvent::Activate(segment(1)));
    assert!(own_x11(&env));
    let text = match outcome {
        Outcome::Said { text, .. } => text,
        other => panic!("{other:?}"),
    };
    assert!(
        text.starts_with("mpv: ventanas por su propio X11"),
        "{text}"
    );
    // The side already chosen sends nothing.
    let again = drive(&mut p, &env, &UiEvent::Activate(segment(1)));
    assert_eq!(again, Outcome::Quiet);
}

#[test]
fn choosing_x11_without_the_bridge_says_what_is_missing() {
    let env = env(false, Some(false));
    let mut p = editor(&env);
    drive(&mut p, &env, &UiEvent::Activate(segment(1)));
    assert!(!own_x11(&env));
    assert!(has(&dialog_texts(&p, &env), words::BRIDGE_GONE));
}

#[test]
fn with_the_bridge_an_x11_entry_is_offered_and_confirmed_with_its_reason() {
    let env = env(false, Some(true));
    let mut p = Permissions::new();
    drive(&mut p, &env, &click(list::add_key()));
    assert!(has(&dialog_texts(&p, &env), words::HAS_OWN_X11));
    for (entry, why) in [
        ("audacity.desktop", words::X11_WHY_ENTRY),
        ("decent-sampler.desktop", words::X11_WHY_NO_WAYLAND),
    ] {
        let found = dialog_texts(&next(&env, entry), &env);
        assert!(has(&found, &words::own_x11_note(why)), "{found:?}");
        assert!(has(&found, words::ISOLATE));
    }
}

#[test]
fn without_the_bridge_the_entry_goes_last_and_is_refused() {
    for (ready, row) in [(Some(false), words::NEEDS_BRIDGE), (None, words::NEEDS_X11)] {
        let env = env(false, ready);
        let mut p = Permissions::new();
        drive(&mut p, &env, &click(list::add_key()));
        assert!(has(&dialog_texts(&p, &env), row));
        let all = modals::candidates(&env, "");
        let first = all.iter().position(|c| c.x11.is_some() || c.shell_exec);
        assert!(all[first.expect("some blocked")..]
            .iter()
            .all(|c| c.x11.is_some() || c.shell_exec));
        let found = dialog_texts(&next(&env, "audacity.desktop"), &env);
        assert!(has(&found, &words::not_yet_title("Audacity")), "{found:?}");
        assert!(!has(&found, words::ISOLATE));
        assert_eq!(has(&found, words::BRIDGE_REFUSAL), ready.is_some());
        assert_eq!(has(&found, words::SESSION_X11_NEVER), ready.is_some());
        assert_eq!(has(&found, words::OLDER_X11), ready.is_none());
    }
}

#[test]
fn a_control_that_takes_no_change_takes_no_focus() {
    let source = FakeSource::preview().with_link(Link::ReadOnly);
    let env = env_of(source);
    let p = editor(&env);
    let view = page(&p, &env, WIDE);
    let mut keys = Vec::new();
    focusable(&view, &mut keys);
    assert!(find(&view, segment(0)).is_some());
    assert!(!keys.contains(&segment(0)) && !keys.contains(&segment(1)));
}

#[test]
fn a_late_overview_does_not_call_an_own_x11_wayland() {
    let env = env(true, None);
    let found = page_texts(&editor(&env), &env);
    assert!(has(&found, words::OWN_X11_TEXT), "{found:?}");
    assert!(!has(&found, words::WAYLAND_TEXT));
}

#[test]
fn an_old_failure_does_not_say_the_programs_are_missing() {
    let said = |x11| words::appimage_reason(&Reason::X11Required, "x", x11).unwrap_or_default();
    assert!(said(X11Support::BridgeMissing).contains("xwayland-satellite"));
    for x11 in [X11Support::Ready, X11Support::Older, X11Support::Unknown] {
        assert!(!said(x11).contains("xwayland-satellite"));
    }
}

/// A service whose overview has not arrived.
struct NoOverview(FakeSource);

impl Source for NoOverview {
    fn link(&self) -> Link {
        Link::Ready
    }

    fn actions(&self) -> Vec<ActionKind> {
        self.0.actions()
    }

    fn area(&self, area: Area) -> AreaView {
        if area == Area::Overview {
            return AreaView::default();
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

#[test]
fn without_an_overview_no_version_or_program_is_blamed() {
    let env = env_of(NoOverview(FakeSource::preview()));
    assert_eq!(env.source.x11_support(), X11Support::Unknown);
    let found = dialog_texts(&next(&env, "audacity.desktop"), &env);
    assert!(has(&found, words::UNKNOWN_X11), "{found:?}");
    assert!(!has(&found, words::OLDER_X11) && !has(&found, words::BRIDGE_REFUSAL));
}
