//! The finder in the window's own order: Ctrl+K and the double click under the tabs, the frame that
//! draws the card, and the keys and presses as the toolkit hands them over.

use std::time::Instant;

use berilo_core::{HistoryEntry, Profile, ProfileId, SidebarMode, Space, SpaceId, Tab, TabId};
use celestina_app::{App, Key, Modifiers, Rect, UiEvent};
use celestina_ui::Interaction;
use celestina_wayland::InputEvent as Window;

use super::{bench::*, page_key};
use crate::{
    ui::{address, k_tab, list::k_tab_wheel},
    web::finder::{k_card, k_scrim},
};

const RETURN: u32 = 0xff0d;
const CTRL: Modifiers = Modifiers {
    ctrl: true,
    alt: false,
    shift: false,
    logo: false,
    caps_lock: false,
};
const ALT: Modifiers = Modifiers {
    ctrl: false,
    alt: true,
    shift: false,
    logo: false,
    caps_lock: false,
};

fn drawn(b: &Bench, key: Key) -> bool {
    b.main.tree.node_by_key(key).is_some()
}

fn open(b: &Bench) -> bool {
    assert_eq!(b.browser.ui.finder_open(), drawn(b, k_card()));
    drawn(b, k_card())
}

/// Ctrl+K as the host takes it: the grab first, then the registered keys.
fn ctrl_k(b: &mut Bench) {
    let k = u32::from(b'k');
    if !App::grab_key(&mut b.browser, k, CTRL, &mut b.main.cx()) {
        let id = App::shortcuts(&b.browser).and_then(|keys| {
            let of = keys.iter().find(|s| s.keysym == k && s.ctrl && !s.shift);
            of.map(|s| s.id)
        });
        if let Some(id) = id {
            App::shortcut(&mut b.browser, id, &mut b.main.cx());
        }
    }
    b.main.draw(&b.browser);
}

fn event(b: &mut Bench, ev: UiEvent) {
    b.browser.window_event_here(ev, &mut b.main.cx());
    b.main.draw(&b.browser);
}

fn enter(b: &mut Bench, held: Modifiers) {
    b.main.asks.key = Some((RETURN, held));
    event(b, UiEvent::Activate(address::k_address_field()));
    b.main.asks.key = None;
}

fn typed(b: &mut Bench, text: &str) {
    b.type_field(address::FIELD, text);
    b.main.draw(&b.browser);
}

/// A press and its release at `at`, told first to what a press outside closes.
fn click_at(b: &mut Bench, pointer: &mut Interaction, (x, y): (f32, f32)) {
    let under = b.main.tree.keys_at(x, y, Instant::now());
    for key in App::dismissable(&b.browser) {
        let tree = &b.main.tree;
        let outside = tree
            .node_by_key(key)
            .is_some_and(|id| !tree.rect(id).contains(x, y));
        if outside {
            App::pressed_outside(&mut b.browser, key, &under, &mut b.main.cx());
        }
    }
    let inputs = [
        Window::PointerMotion { x, y },
        Window::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 1,
        },
        Window::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        },
    ];
    for input in inputs {
        for ev in pointer.pointer(&mut b.main.tree, &input, Instant::now()) {
            App::event(&mut b.browser, ev, &mut b.main.cx());
        }
    }
    b.main.draw(&b.browser);
}

fn rect(b: &Bench, key: Key) -> Rect {
    let Some(node) = b.main.tree.node_by_key(key) else {
        unreachable!("{key:?} is not drawn");
    };
    b.main.tree.rect(node)
}

fn middle_of(b: &Bench, key: Key) -> (f32, f32) {
    let r = rect(b, key);
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn profile(urls: &[&str]) -> Profile {
    let mut profile = Profile::new(ProfileId("personal".into()), "P");
    let mut space = Space::new(SpaceId(1), "S");
    for (i, url) in urls.iter().enumerate() {
        space.tabs.push(Tab::new(TabId(i as u64 + 1), *url));
    }
    profile.spaces.push(space);
    profile
}

fn bench(urls: &[&str]) -> Bench {
    let mut b = Bench::with(profile(urls));
    b.main.draw(&b.browser);
    b
}

fn visit(b: &mut Bench, host: &str, visits: u32) {
    b.browser.ui.note_visit(HistoryEntry {
        url: format!("https://{host}/"),
        title: format!("Sitio {host}"),
        time: super::now_secs(),
        visits,
    });
}

fn tabs(b: &Bench) -> Vec<String> {
    let space = &b.browser.profile().spaces[0];
    space.tabs.iter().map(|t| t.url.clone()).collect()
}

#[test]
fn ctrl_k_opens_over_page_home_and_settings() {
    for over in ["page", "home", "settings"] {
        let url = if over == "home" { "about:blank" } else { URL };
        let mut b = bench(&[url]);
        for n in 1..=7 {
            visit(&mut b, &format!("s{n}.example"), n);
        }
        if over == "settings" {
            event(&mut b, UiEvent::Click(crate::ui::k_settings()));
            assert!(b.browser.ui.settings_page().is_some());
        }
        ctrl_k(&mut b);
        assert!(open(&b), "{over}");
        if over == "page" {
            let (page, card) = (rect(&b, page_key()), rect(&b, k_card()));
            let middle = |r: Rect| r.x + r.w / 2.0;
            assert_eq!(card.w, (page.w - 48.0).min(896.0));
            assert!((middle(card) - middle(page)).abs() <= 2.0, "{card:?}");
        }
        assert!(drawn(&b, address::k_address_field()), "{over}");
        assert_eq!(b.main.field(address::FIELD), "");
        let rows = b.browser.ui.address().items().len();
        assert_eq!(rows, 5, "{over}: the most visited, five of seven");
        assert!(drawn(&b, address::k_suggestion(4)));
        assert!(!drawn(&b, crate::ui::suggestions::k_card()));
        ctrl_k(&mut b);
        assert!(!open(&b), "{over}: again closes");
    }
}

#[test]
fn it_offers_the_most_visited_with_homes_sites_off() {
    let mut b = bench(&[URL]);
    visit(&mut b, "uno.example", 3);
    let mut values = b.browser.ui.settings_values().clone();
    values.home_sites = false;
    b.browser.apply_settings(values, false);
    ctrl_k(&mut b);
    assert_eq!(b.browser.ui.address().items().len(), 1);
}

#[test]
fn enter_opens_a_tab_alt_enter_a_glance() {
    let mut b = bench(&[URL]);
    ctrl_k(&mut b);
    enter(&mut b, Modifiers::default());
    assert!(open(&b), "nothing typed and no row: nothing happens");
    assert_eq!(tabs(&b).len(), 1);

    typed(&mut b, "https://otra.example/");
    enter(&mut b, Modifiers::default());
    assert!(!open(&b));
    assert_eq!(tabs(&b), [URL, "https://otra.example/"]);
    assert_eq!(b.browser.active, Some(TabId(2)));

    ctrl_k(&mut b);
    typed(&mut b, "tercera.example");
    enter(&mut b, ALT);
    assert!(!open(&b));
    assert!(b.browser.tabs.glance().is_some());
    assert_eq!(tabs(&b).len(), 2);
}

#[test]
fn a_row_of_the_empty_finder_opens_by_key_and_by_pointer() {
    let mut b = bench(&[URL]);
    visit(&mut b, "uno.example", 3);
    ctrl_k(&mut b);
    enter(&mut b, Modifiers::default());
    assert_eq!(tabs(&b)[1], "https://uno.example/");

    ctrl_k(&mut b);
    typed(&mut b, "x");
    typed(&mut b, "");
    let at = middle_of(&b, address::k_suggestion(0));
    click_at(&mut b, &mut Interaction::new(), at);
    assert!(!open(&b));
    assert_eq!(tabs(&b).len(), 3);
}

#[test]
fn an_open_tab_is_switched_to() {
    let mut b = bench(&[URL, "https://abierta.example/"]);
    ctrl_k(&mut b);
    typed(&mut b, "abierta");
    // The first row is the search; the tab is under it.
    let down = celestina_ui::ListKey::Down;
    let field = address::k_address_field();
    event(&mut b, UiEvent::Key(field, down, Default::default()));
    enter(&mut b, Modifiers::default());
    assert!(!open(&b));
    assert_eq!(b.browser.active, Some(TabId(2)));
    assert_eq!(tabs(&b).len(), 2);
}

#[test]
fn escape_and_outside_close() {
    let mut b = bench(&[URL]);
    ctrl_k(&mut b);
    b.main.asks.focus = None;
    event(&mut b, UiEvent::Escape);
    assert!(!open(&b));
    assert_eq!(b.main.asks.focus, Some(page_key()), "the page has the keys");

    // Beside the card, over the page.
    ctrl_k(&mut b);
    let scrim = rect(&b, k_scrim());
    b.browser.engine.inputs.clear();
    let beside = (scrim.x + 10.0, scrim.y + scrim.h - 10.0);
    assert_ne!(
        b.main.tree.raw_area_at(beside.0, beside.1, Instant::now()),
        Some(page_key())
    );
    click_at(&mut b, &mut Interaction::new(), beside);
    assert!(!open(&b));
    assert!(b.browser.engine.inputs.is_empty());

    // The pointer beside the card lights nothing up: it is no button.
    ctrl_k(&mut b);
    assert_eq!(b.main.lift_under(k_scrim(), beside), (None, None));
    event(&mut b, UiEvent::Escape);

    // Inside the card nothing closes; on the sidebar it does.
    ctrl_k(&mut b);
    let head = middle_of(&b, Key::named("finder-lead"));
    click_at(&mut b, &mut Interaction::new(), head);
    assert!(open(&b));
    click_at(&mut b, &mut Interaction::new(), (20.0, SIZE.1 / 2.0));
    assert!(!open(&b));
}

#[test]
fn a_taken_ctrl_k_is_kept() {
    let mut b = bench(&[URL]);
    let loaded = crate::prefs::parse("[shortcuts]\nkey_new_tab = \"ctrl+k\"\n");
    assert!(loaded.bad.is_empty(), "{:?}", loaded.bad);
    b.browser.apply_settings(loaded.settings, false);
    ctrl_k(&mut b);
    assert!(!open(&b));
    assert_eq!(tabs(&b).len(), 2, "it opened a tab, as it was set to");
}

#[test]
fn the_bar_closes_when_the_finder_opens() {
    let mut b = bench(&[URL]);
    event(&mut b, UiEvent::Click(address::k_address()));
    typed(&mut b, "banco");
    assert!(drawn(&b, crate::ui::suggestions::k_card()));
    ctrl_k(&mut b);
    assert!(open(&b));
    assert!(!drawn(&b, crate::ui::suggestions::k_card()));
    assert_eq!(b.main.field(address::FIELD), "");
    let field = middle_of(&b, address::k_address_field());
    let card = middle_of(&b, k_card());
    assert!((field.0 - card.0).abs() < 60.0, "one field, the finder's");
}

/// Two presses on the empty part of the tab list.
fn double_click(b: &mut Bench, at: (f32, f32)) {
    let mut pointer = Interaction::new();
    click_at(b, &mut pointer, at);
    assert!(!open(b), "one click does nothing");
    click_at(b, &mut pointer, at);
}

/// The bottom of the list, under its rows.
fn gap(b: &Bench) -> (f32, f32) {
    let (x, _) = middle_of(b, k_tab_wheel());
    let r = rect(b, k_tab_wheel());
    (x, r.y + r.h - 6.0)
}

#[test]
fn double_click_on_the_gap_opens_it() {
    for mode in [SidebarMode::Full, SidebarMode::Rail] {
        for urls in [&[URL][..], &[]] {
            let mut b = bench(urls);
            b.browser.ui.set_mode(mode);
            b.main.draw(&b.browser);
            let at = gap(&b);
            double_click(&mut b, at);
            assert!(open(&b), "{mode:?}, {} tabs", urls.len());
        }
    }
}

#[test]
fn one_click_or_a_row_does_not() {
    for mode in [SidebarMode::Full, SidebarMode::Rail] {
        let mut b = bench(&[URL]);
        b.browser.ui.set_mode(mode);
        b.main.draw(&b.browser);
        let at = gap(&b);
        click_at(&mut b, &mut Interaction::new(), at);
        assert!(!open(&b), "{mode:?}");
        let row = middle_of(&b, k_tab(TabId(1)));
        let mut pointer = Interaction::new();
        click_at(&mut b, &mut pointer, row);
        click_at(&mut b, &mut pointer, row);
        assert!(!open(&b), "{mode:?}: the row keeps its clicks");
    }
}
