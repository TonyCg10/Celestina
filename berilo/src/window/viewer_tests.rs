//! The image viewer's size keys in the window's own order: the report, a drawn frame, and `+` and `−` as the toolkit hands them over.

use std::time::{Duration, Instant};

use berilo_engine::{
    bridge::{BridgeMessage, FrameRef, ViewerState},
    EngineEvent, InputEvent, ViewId,
};
use celestina_app::{App, AreaInput, Modifiers, TickCx};
use celestina_ui::Interaction;

use super::{bench::*, page_key, viewer::LEASE};
use crate::{guard::Loaded, prefs::Settings};

const PLUS: u32 = 0x2b;
const MINUS: u32 = 0x2d;
const KP_ADD: u32 = 0xffab;

struct Desk {
    b: Bench,
    pointer: Interaction,
}

impl Desk {
    /// A bench on a page that has the keys.
    fn new() -> Self {
        let mut b = Bench::new();
        b.browser.guard.loaded(Loaded::default(), Instant::now());
        let mut desk = Self {
            b,
            pointer: Interaction::new(),
        };
        let view = desk.view();
        let url = URL.to_owned();
        let commit = EngineEvent::CertState { view, error: false };
        desk.events(vec![commit, EngineEvent::Url { view, url }]);
        for _ in 0..2 {
            let win = &mut desk.b.main;
            let mut cx = TickCx::new(Instant::now(), true, &mut win.tree, win.view.as_ref());
            App::tick(&mut desk.b.browser, &mut cx);
            win.draw(&desk.b.browser);
            assert!(desk.pointer.focus_key(&mut win.tree, page_key()));
        }
        desk
    }

    fn view(&self) -> ViewId {
        match self.b.browser.active_view() {
            Some(view) => view,
            None => unreachable!("no page"),
        }
    }

    fn events(&mut self, events: Vec<EngineEvent>) {
        let mut cx = self.b.main.cx();
        self.b.browser.pump_window(events, Instant::now(), &mut cx);
    }

    fn viewer(&mut self, state: ViewerState) {
        self.viewer_in(URL, true, state);
    }

    fn viewer_in(&mut self, url: &str, main: bool, state: ViewerState) {
        let frame = FrameRef {
            id: "f".into(),
            url: url.into(),
            main,
        };
        let message = BridgeMessage::Viewer(state);
        let view = self.view();
        self.events(vec![EngineEvent::Bridge {
            view,
            frame,
            message,
        }]);
    }

    /// A press; `true`: Berilo kept it.
    fn press(&mut self, keysym: u32, held: Modifiers) -> bool {
        App::grab_key(&mut self.b.browser, keysym, held, &mut self.b.main.cx())
    }

    fn area_key(&mut self, keysym: u32, pressed: bool, repeat: bool) {
        let ev = AreaInput::Key {
            keysym,
            code: 0,
            text: None,
            mods: Modifiers::default(),
            pressed,
            repeat,
        };
        App::area_input(&mut self.b.browser, page_key(), ev, &mut self.b.main.cx());
    }

    fn release(&mut self, keysym: u32) {
        self.area_key(keysym, false, false);
    }

    /// A repeat goes to the page's area, never through `grab_key`.
    fn repeat(&mut self, keysym: u32) {
        self.area_key(keysym, true, true);
    }

    fn tap(&mut self, keysym: u32) -> bool {
        let kept = self.press(keysym, Modifiers::default());
        self.release(keysym);
        kept
    }

    fn size(&self) -> u32 {
        self.b.browser.settings.image_zoom_percent
    }

    /// The sizes told to the page.
    fn told(&self) -> Vec<&str> {
        let sent = self.b.browser.engine.sent.iter();
        sent.filter(|(_, frame, kind, _)| frame.as_deref() == Some("f") && kind == "viewer-size")
            .map(|(.., payload)| payload.as_str())
            .collect()
    }

    fn page_got_keys(&mut self) -> usize {
        let got = std::mem::take(&mut self.b.browser.engine.inputs);
        got.iter()
            .filter(|e| matches!(e, InputEvent::Key { .. }))
            .count()
    }
}

#[test]
fn plus_changes_the_size_and_saves_it() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Ask);
    assert_eq!(desk.told(), ["50"]);
    desk.viewer(ViewerState::Open);
    assert!(desk.tap(PLUS));
    assert_eq!(desk.size(), 55);
    assert_eq!(desk.told(), ["50", "55"]);
    assert!(desk.b.browser.settings_changed);
    assert!(desk.tap(MINUS));
    assert!(desk.tap(MINUS));
    assert_eq!(desk.size(), 45);
    assert_eq!(desk.page_got_keys(), 0);
}

#[test]
fn a_held_key_steps_once() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Open);
    assert!(desk.press(MINUS, Modifiers::default()));
    for _ in 0..3 {
        desk.repeat(MINUS);
    }
    assert_eq!(desk.size(), 45);
    desk.release(MINUS);
    assert!(desk.tap(KP_ADD));
    assert!(desk.tap(KP_ADD));
    assert_eq!(desk.size(), 55);
    assert_eq!(desk.page_got_keys(), 0);
}

#[test]
fn ends_of_the_scale_stay() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Open);
    for _ in 0..10 {
        assert!(desk.tap(PLUS));
    }
    assert_eq!(desk.size(), 90);
    assert_eq!(
        desk.told(),
        ["55", "60", "65", "70", "75", "80", "85", "90", "90", "90"]
    );
}

#[test]
fn without_a_viewer_the_key_reaches_the_page() {
    let mut desk = Desk::new();
    assert!(!desk.press(PLUS, Modifiers::default()));
    desk.viewer(ViewerState::Open);
    desk.viewer(ViewerState::Closed);
    assert!(!desk.press(PLUS, Modifiers::default()));
    desk.viewer(ViewerState::Open);
    let view = desk.view();
    let url = URL.to_owned();
    desk.events(vec![EngineEvent::Url { view, url }]);
    assert!(!desk.press(PLUS, Modifiers::default()));
    assert_eq!(desk.size(), 50);
}

#[test]
fn ctrl_plus_is_still_the_zoom() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Open);
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    desk.press(PLUS, ctrl);
    assert_eq!(desk.size(), 50);
    assert!(desk.told().is_empty());
}

#[test]
fn a_viewer_message_changes_no_setting() {
    let mut desk = Desk::new();
    let before: Settings = desk.b.browser.settings.clone();
    for state in [ViewerState::Ask, ViewerState::Open, ViewerState::Closed] {
        desk.viewer(state);
    }
    assert_eq!(desk.b.browser.settings, before);
    assert!(!desk.b.browser.settings_changed);
}

#[test]
fn image_zoom_off_ignores_it() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Open);
    let mut values = desk.b.browser.settings.clone();
    values.image_zoom = false;
    desk.b.browser.apply_settings(values, false);
    assert!(!desk.press(PLUS, Modifiers::default()));
    desk.viewer(ViewerState::Ask);
    desk.viewer(ViewerState::Open);
    assert!(!desk.press(PLUS, Modifiers::default()));
    assert!(desk.told().is_empty());
}

/// Only the page's own site may take keys of the whole tab.
#[test]
fn a_frame_of_another_site_takes_no_keys() {
    let mut desk = Desk::new();
    desk.viewer_in("https://ads.example/", false, ViewerState::Open);
    desk.viewer_in("about:blank", false, ViewerState::Open);
    assert!(!desk.press(PLUS, Modifiers::default()));
    assert_eq!(desk.size(), 50);
    desk.viewer_in("https://fotos.banco.example/", false, ViewerState::Open);
    // An ad neither closes nor replaces it.
    desk.viewer_in("https://ads.example/", false, ViewerState::Open);
    assert!(desk.tap(PLUS));
    assert_eq!(desk.size(), 55);
}

/// A frame removed from the page says nothing at its end.
#[test]
fn a_viewer_that_goes_quiet_is_forgotten() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Open);
    let ago = LEASE + Duration::from_millis(1);
    let quiet = |desk: &mut Desk| match &mut desk.b.browser.viewer {
        Some(viewer) => viewer.heard -= ago,
        None => unreachable!("no viewer"),
    };
    quiet(&mut desk);
    // Said again in time, it is still up.
    desk.viewer(ViewerState::Open);
    assert!(desk.tap(PLUS));
    quiet(&mut desk);
    assert!(!desk.press(MINUS, Modifiers::default()));
    assert_eq!(desk.size(), 55);
}

/// The window that lost the keyboard hears no release: nothing stays held.
#[test]
fn a_window_that_loses_the_keyboard_holds_no_key() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Open);
    assert!(desk.press(PLUS, Modifiers::default()));
    for active in [false, true] {
        App::window_activated(&mut desk.b.browser, None, active, &mut desk.b.main.cx());
    }
    desk.repeat(PLUS);
    desk.release(PLUS);
    assert_eq!(desk.page_got_keys(), 2);
}

#[test]
fn the_page_tooltip_stays_off_an_open_viewer() {
    let mut desk = Desk::new();
    let view = desk.view();
    let tip = |desk: &mut Desk, text: &str| {
        let text = Some(text.to_owned());
        desk.events(vec![EngineEvent::Tooltip { view, text }]);
    };
    let later = || Instant::now() + Duration::from_secs(10);
    desk.b
        .browser
        .ui
        .web
        .hover
        .moved(100.0, 100.0, Instant::now());
    // Asked before the viewer opened: taken back by it.
    tip(&mut desk, "foto.jpg");
    desk.viewer(ViewerState::Open);
    assert!(!desk.b.browser.ui.web.hover.ripen(later()));
    // Asked while it is up: never set.
    tip(&mut desk, "otra.jpg");
    assert!(!desk.b.browser.ui.web.hover.ripen(later()));
    desk.viewer(ViewerState::Closed);
    tip(&mut desk, "foto.jpg");
    assert!(desk.b.browser.ui.web.hover.ripen(later()));
}

#[test]
fn the_side_buttons_move_through_history() {
    let mut desk = Desk::new();
    for forward in [false, true] {
        App::navigate(&mut desk.b.browser, forward, &mut desk.b.main.cx());
    }
    assert_eq!(desk.b.browser.engine.history, [false, true]);
}

#[test]
fn ctrl_wheel_sizes_the_open_image_and_not_the_page() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Open);
    desk.b.main.asks.mods = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let turn = AreaInput::Wheel {
        dx: 0.0,
        dy: -10.0,
        notches: -1.0,
        x: 5.0,
        y: 5.0,
    };
    App::area_input(&mut desk.b.browser, page_key(), turn, &mut desk.b.main.cx());
    assert_ne!(desk.size(), 50);
    assert!(desk.b.browser.engine.inputs.is_empty());
}
