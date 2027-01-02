//! The page menu's keys (Alt+Left, Alt+Right, Ctrl+R): back, forward and reload from the window's own shortcut table.

use std::time::Instant;

use berilo_engine::EngineEvent;
use celestina_app::App;

use super::bench::*;
use crate::prefs::ShortcutId;
use crate::prefs_ui::Shortcut;

const LEFT: u32 = 0xff51;
const RIGHT: u32 = 0xff53;
const R: u32 = 0x72;

/// Presses a combination as the host does: the registered entry fires.
fn press(b: &mut Bench, keysym: u32, ctrl: bool, alt: bool) {
    let found = b
        .browser
        .keys
        .iter()
        .find(|k| (k.keysym, k.ctrl, k.shift, k.alt) == (keysym, ctrl, false, alt))
        .map(|k| k.id);
    if let Some(id) = found {
        b.browser.shortcut(id, &mut b.main.cx());
    }
}

#[test]
fn the_page_menus_keys_walk_history_and_reload() {
    let mut b = Bench::new();
    let Some(view) = b.browser.active_view() else {
        unreachable!("no page")
    };
    press(&mut b, LEFT, false, true);
    press(&mut b, RIGHT, false, true);
    assert!(b.browser.engine.history.is_empty(), "nothing to walk");
    let walkable = EngineEvent::Loading {
        view,
        loading: false,
        can_back: true,
        can_forward: true,
    };
    let now = Instant::now();
    b.browser.pump_window(vec![walkable], now, &mut b.main.cx());
    b.browser.sync_safety(now);
    press(&mut b, LEFT, false, true);
    press(&mut b, RIGHT, false, true);
    assert_eq!(b.browser.engine.history, [false, true]);
    press(&mut b, R, true, false);
    assert_eq!(b.browser.engine.reloads, [view]);
}

#[test]
fn a_combination_the_person_gave_away_is_theirs() {
    let mut b = Bench::new();
    let mut values = crate::prefs::Settings::default();
    let reload = Shortcut::Reload.page_combo(&values);
    assert_eq!(values.set_combo(ShortcutId::Print, reload), Ok(()));
    b.browser.apply_settings(values, false);
    press(&mut b, R, true, false);
    assert!(b.browser.engine.reloads.is_empty());
}

#[test]
fn a_glance_in_front_takes_the_keys_from_the_page_under_it() {
    let mut b = Bench::new();
    let Some(under) = b.browser.active_view() else {
        unreachable!("no page")
    };
    let opened = b
        .browser
        .tabs
        .open_glance(&mut b.browser.engine, "https://example.org/");
    assert!(opened.is_ok());
    let Some(glance) = b.browser.tabs.glance().map(|g| g.view) else {
        unreachable!("no glance")
    };
    let walkable = |view| EngineEvent::Loading {
        view,
        loading: false,
        can_back: true,
        can_forward: false,
    };
    let now = Instant::now();
    let events = vec![walkable(under), walkable(glance)];
    b.browser.pump_window(events, now, &mut b.main.cx());
    b.browser.sync_safety(now);
    press(&mut b, LEFT, false, true);
    press(&mut b, RIGHT, false, true);
    press(&mut b, R, true, false);
    assert_eq!(b.browser.engine.history, [false], "the glance's back");
    assert_eq!(b.browser.engine.reloads, [glance]);
}
