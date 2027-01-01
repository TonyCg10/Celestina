//! The glance in the window's own order: the gesture over the page area, the frame that draws the card, and its buttons pressed by pointer.

use std::time::Instant;

use berilo_core::{Profile, ProfileId, Space, SpaceId, Tab, TabId};
use berilo_engine::{EngineEvent, InputEvent};
use celestina_app::{App, AreaInput, Key, Modifiers, PointerPhase};
use celestina_paint::Role;
use celestina_ui::Interaction;
use celestina_wayland::InputEvent as Window;

use super::{bench::*, page_key};
use crate::{
    guard::{Sheet, SheetId, SheetKind},
    prompts::{PromptId, PromptKind},
    ui::safety::k_sheet,
    web::glance::{card_rect, k_area, k_close, k_promote, k_scrim},
};

const ALT: Modifiers = Modifiers {
    ctrl: false,
    alt: true,
    shift: false,
    logo: false,
    caps_lock: false,
};

fn rect(b: &Bench, key: Key) -> celestina_app::Rect {
    let Some(node) = b.main.tree.node_by_key(key) else {
        unreachable!("{key:?} is not drawn");
    };
    b.main.tree.rect(node)
}

/// A press and its release on the window's own nodes, as the host routes them.
fn click(b: &mut Bench, (x, y): (f32, f32)) {
    let mut pointer = Interaction::new();
    let button = BTN_LEFT;
    let inputs = [
        Window::PointerMotion { x, y },
        Window::PointerPress {
            x,
            y,
            button,
            serial: 1,
        },
        Window::PointerRelease {
            x,
            y,
            button,
            serial: 2,
        },
    ];
    for input in inputs {
        for event in pointer.pointer(&mut b.main.tree, &input, Instant::now()) {
            App::event(&mut b.browser, event, &mut b.main.cx());
        }
    }
    b.main.draw(&b.browser);
}

fn press(b: &mut Bench, key: Key) {
    let at = rect(b, key);
    click(b, (at.x + at.w / 2.0, at.y + at.h / 2.0));
}

/// Alt and the left button over the page, on a selection.
fn alt_click_on_a_selection(b: &mut Bench) {
    let Some(view) = b.browser.active_view() else {
        unreachable!("no page");
    };
    let text = "unas palabras".to_owned();
    let selected = EngineEvent::Selection { view, text };
    b.browser
        .pump_window(vec![selected], Instant::now(), &mut b.main.cx());
    b.main.draw(&b.browser);
    let page = rect(b, page_key());
    let (x, y) = (page.x + 20.0, page.y + 20.0);
    assert_eq!(
        b.main.tree.raw_area_at(x, y, Instant::now()),
        Some(page_key())
    );
    b.main.asks.mods = ALT;
    b.browser.engine.inputs.clear();
    let motion = AreaInput::Pointer {
        phase: PointerPhase::Motion,
        x,
        y,
    };
    App::area_input(&mut b.browser, page_key(), motion, &mut b.main.cx());
    for pressed in [true, false] {
        let button = AreaInput::Button {
            button: BTN_LEFT,
            pressed,
            x,
            y,
        };
        App::area_input(&mut b.browser, page_key(), button, &mut b.main.cx());
    }
    b.main.asks.mods = Modifiers::default();
    b.main.draw(&b.browser);
}

#[test]
fn alt_click_opens_the_glance_and_its_buttons_answer_the_pointer() {
    let mut b = Bench::new();
    b.main.draw(&b.browser);

    alt_click_on_a_selection(&mut b);
    assert!(b.browser.tabs.glance().is_some());
    assert!(
        !b.browser
            .engine
            .inputs
            .iter()
            .any(|e| matches!(e, InputEvent::PointerButton { .. })),
        "the page got neither the press nor its release"
    );
    let page = rect(&b, page_key());
    let want = card_rect((page.w, page.h));
    let card = rect(&b, k_area());
    assert!((card.x - page.x - want.x).abs() <= 2.0, "{card:?} {want:?}");
    assert!((card.w - want.w).abs() <= 3.0, "{card:?} {want:?}");

    press(&mut b, k_close());
    assert!(b.browser.tabs.glance().is_none());

    alt_click_on_a_selection(&mut b);
    let page = rect(&b, page_key());
    let beside = (page.x + 10.0, page.y + page.h / 2.0);
    let lit = b.main.lift_under(k_scrim(), beside);
    assert_eq!(lit, (None, None), "the scrim is no button");
    click(&mut b, beside);
    assert!(b.browser.tabs.glance().is_none(), "{:?}", k_scrim());

    alt_click_on_a_selection(&mut b);
    let tabs = |b: &Bench| b.browser.profile().spaces[0].tabs.len();
    let before = tabs(&b);
    press(&mut b, k_promote());
    assert!(b.browser.tabs.glance().is_none());
    assert_eq!(tabs(&b), before + 1);
}

#[test]
fn over_the_home_page_the_card_and_its_buttons_are_there_too() {
    let mut profile = Profile::new(ProfileId("personal".into()), "P");
    let mut space = Space::new(SpaceId(1), "S");
    space.tabs.push(Tab::new(TabId(1), "about:blank"));
    profile.spaces.push(space);
    let mut b = Bench::with(profile);
    b.main.draw(&b.browser);
    b.browser
        .open_glance("https://otra.example/", &mut b.main.cx());
    b.main.draw(&b.browser);
    assert!(b.main.tree.node_by_key(page_key()).is_none(), "home");
    let card = rect(&b, k_area());
    assert!(card.w > 0.0 && card.h > 0.0, "{card:?}");
    press(&mut b, k_close());
    assert!(b.browser.tabs.glance().is_none());
}

/// A warning over the whole page is no button: it stays as it is under the
/// pointer.
#[test]
fn a_page_warning_does_not_light_up() {
    let mut b = Bench::new();
    let url = "https://x.test/".into();
    b.browser.ui.set_sheet(Some(Sheet {
        id: SheetId::Prompt(PromptId(1)),
        site: "x.test".into(),
        kind: SheetKind::Prompt(PromptKind::PhishingBlocked { url }),
        armed: true,
    }));
    b.main.draw(&b.browser);
    let page = rect(&b, k_sheet());
    let corner = (page.x + 10.0, page.y + page.h - 10.0);
    let lit = b.main.lift_under(k_sheet(), corner);
    assert_eq!(lit, (Some(Role::Canvas), None));
}
