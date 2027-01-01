//! The image viewer's size keys in the window's own order: the report, a drawn frame, and `+` and `−` as the toolkit hands them over.

use std::time::{Duration, Instant};

use berilo_data::zoom_memory::{self, Memory};
use berilo_engine::{
    bridge::{BridgeMessage, FrameRef, ViewerState, ZoomFind, ZoomKind},
    EngineEvent, InputEvent, Look, Sample, Unseen, ViewId,
};
use celestina_app::{App, AreaInput, Modifiers, PointerPhase, TickCx};
use celestina_ui::Interaction;

use super::{
    bench::*,
    page_key,
    viewer::{COMPARE_WAIT, COMPARE_WAIT_NAMED, LEASE, RESOLVE_WAIT},
    Message,
};
use crate::{guard::Loaded, prefs::Settings};
use berilo_settings::History;

const PLUS: u32 = 0x2b;
const MINUS: u32 = 0x2d;
const KP_ADD: u32 = 0xffab;

const SHOWN: &str = "https://banco.example/f-800x450.jpg";
const GUESS: &str = r#"{"kind":"rewrite","url":"https://banco.example/f.jpg"}"#;
const RULED: &str = r#"{"kind":"rules","url":"https://cdn.example/o.jpg"}"#;

fn search_of(token: u32) -> ZoomFind {
    ZoomFind {
        token,
        shown: SHOWN.into(),
        width: 800,
        height: 450,
        link: None,
        named: Vec::new(),
        page: Vec::new(),
    }
}

/// A picture of one grey, 16:9 as the one on show.
fn seen(width: u32, grey: u8) -> Look {
    let grey = Box::new([grey; berilo_zoom::GREY_LEN]);
    let size = (width, width * 9 / 16);
    Ok(Sample { size, grey })
}

/// The answer to search `token`.
fn found(token: u32, urls: &[&str]) -> String {
    format!(r#"{{"token":{token},"urls":[{}]}}"#, urls.join(","))
}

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
        self.says(url, main, BridgeMessage::Viewer(state));
    }

    fn says(&mut self, url: &str, main: bool, message: BridgeMessage) {
        let frame = FrameRef {
            id: "f".into(),
            url: url.into(),
            main,
        };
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
        self.sent("viewer-size")
    }

    fn search(&mut self, token: u32) {
        let search = search_of(token);
        self.says(URL, true, BridgeMessage::ZoomFind(Box::new(search)));
    }

    /// A second search, once the guard takes one again.
    fn search_again(&mut self, token: u32) {
        self.moves();
        let later = Instant::now() + Duration::from_millis(300);
        let message = BridgeMessage::ZoomFind(Box::new(search_of(token)));
        let frame = FrameRef {
            id: "f".into(),
            url: URL.into(),
            main: true,
        };
        let view = self.view();
        let event = EngineEvent::Bridge {
            view,
            frame,
            message,
        };
        let mut cx = self.b.main.cx();
        self.b.browser.pump_window(vec![event], later, &mut cx);
    }

    fn resolved(&mut self, id: u32, urls: &[&str]) {
        let urls = urls.iter().map(|u| (*u).to_owned()).collect();
        self.events(vec![EngineEvent::Resolved { id, urls }]);
    }

    fn sampled(&mut self, id: u32, look: Look) {
        self.events(vec![EngineEvent::Sampled { id, look }]);
    }

    /// A search answered by the resolver with [`RULED`]'s address, whose
    /// three samples the engine was asked for.
    fn comparing() -> Self {
        let mut desk = Self::new();
        desk.b.browser.engine.resolves = true;
        desk.b.browser.engine.samples = true;
        desk.moves();
        desk.search(1);
        desk.resolved(1, &["https://cdn.example/o.jpg"]);
        desk
    }

    /// Every search being looked at has waited `wait`.
    fn looks_take(&mut self, wait: Duration) {
        for compared in &mut self.b.browser.zoom_compared {
            compared.due -= wait;
        }
        self.b.say(Message::ZoomDue);
    }

    /// Every waiting search has waited its time.
    fn time_passes(&mut self) {
        for asked in &mut self.b.browser.zoom_asked {
            asked.due -= RESOLVE_WAIT;
        }
        self.b.say(Message::ZoomDue);
    }

    /// The window's own pointer moves over the page.
    fn moves(&mut self) {
        let motion = AreaInput::Pointer {
            phase: PointerPhase::Motion,
            x: 5.0,
            y: 5.0,
        };
        let cx = &mut self.b.main.cx();
        App::area_input(&mut self.b.browser, page_key(), motion, cx);
    }

    /// The payloads of `kind` sent to the page.
    fn sent(&self, kind: &str) -> Vec<&str> {
        let sent = self.b.browser.engine.sent.iter();
        sent.filter(|(_, frame, of, _)| frame.as_deref() == Some("f") && of == kind)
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

#[test]
fn a_search_is_answered_after_the_pointer_moved_over_the_page() {
    let mut desk = Desk::new();
    desk.search(1);
    assert!(desk.sent("zoom-found").is_empty());
    desk.moves();
    desk.search(2);
    desk.search(3);
    // The engine asks nothing (question 0): answered at once.
    assert_eq!(desk.sent("zoom-found"), [found(2, &[GUESS])]);
    assert!(desk.b.browser.zoom_asked.is_empty());
}

#[test]
fn the_resolvers_answer_is_added_to_the_rewrites() {
    let mut desk = Desk::new();
    desk.b.browser.engine.resolves = true;
    desk.b.browser.engine.samples = true;
    desk.moves();
    desk.search(1);
    assert_eq!(desk.b.browser.engine.resolved, [SHOWN]);
    assert!(desk.sent("zoom-found").is_empty());
    desk.resolved(
        1,
        &["http://cdn.example/n.jpg", "https://cdn.example/o.jpg"],
    );
    assert_eq!(
        desk.b.browser.engine.sampled,
        [
            SHOWN,
            "https://banco.example/f.jpg",
            "https://cdn.example/o.jpg"
        ]
    );
    for (id, width) in [(1, 800), (2, 1600), (3, 3200)] {
        assert!(desk.sent("zoom-found").is_empty());
        desk.sampled(id, seen(width, 90));
    }
    assert_eq!(desk.sent("zoom-found"), [found(1, &[GUESS, RULED])]);
    desk.resolved(1, &["https://cdn.example/o.jpg"]);
    assert_eq!(desk.sent("zoom-found").len(), 1);
}

#[test]
fn a_silent_resolver_is_not_waited_for_and_its_late_answer_is_dropped() {
    let mut desk = Desk::new();
    desk.b.browser.engine.resolves = true;
    desk.moves();
    desk.search(1);
    desk.b.say(Message::ZoomDue);
    assert!(desk.sent("zoom-found").is_empty());
    desk.time_passes();
    assert_eq!(desk.sent("zoom-found"), [found(1, &[GUESS])]);
    desk.resolved(1, &["https://cdn.example/o.jpg"]);
    assert_eq!(desk.sent("zoom-found").len(), 1);
}

#[test]
fn a_newer_search_replaces_the_one_waiting() {
    let mut desk = Desk::new();
    desk.b.browser.engine.resolves = true;
    desk.moves();
    desk.search(1);
    desk.search_again(2);
    assert_eq!(desk.b.browser.zoom_asked.len(), 1);
    desk.resolved(1, &["https://cdn.example/o.jpg"]);
    assert!(desk.sent("zoom-found").is_empty());
    desk.resolved(2, &[]);
    assert_eq!(desk.sent("zoom-found"), [found(2, &[GUESS])]);
}

#[test]
fn a_guess_that_is_another_picture_is_not_answered() {
    let mut desk = Desk::comparing();
    desk.sampled(1, seen(800, 90));
    desk.sampled(3, seen(3200, 200));
    desk.sampled(2, Err(Unseen::NoPicture));
    assert_eq!(desk.sent("zoom-found"), [found(1, &[])]);
}

#[test]
fn samples_that_never_come_are_not_waited_for() {
    let mut desk = Desk::comparing();
    desk.sampled(1, seen(800, 90));
    desk.sampled(3, seen(3200, 90));
    desk.looks_take(COMPARE_WAIT_NAMED);
    assert!(desk.sent("zoom-found").is_empty());
    desk.looks_take(COMPARE_WAIT - COMPARE_WAIT_NAMED);
    // The one not seen goes by its name.
    assert_eq!(desk.sent("zoom-found"), [found(1, &[GUESS, RULED])]);
    assert_eq!(desk.b.browser.engine.forgotten, [2]);
    desk.sampled(2, seen(1600, 200));
    assert_eq!(desk.sent("zoom-found").len(), 1);
}

#[test]
fn what_the_page_names_waits_less_and_needs_no_sample() {
    let mut desk = Desk::new();
    desk.b.browser.engine.samples = true;
    desk.moves();
    let mut search = search_of(1);
    search.link = Some("https://banco.example/big.jpg".into());
    let message = BridgeMessage::ZoomFind(Box::new(search));
    desk.says(URL, true, message);
    assert_eq!(desk.b.browser.engine.sampled.len(), 2);
    desk.looks_take(COMPARE_WAIT_NAMED);
    let named = r#"{"kind":"link","url":"https://banco.example/big.jpg"}"#;
    assert_eq!(desk.sent("zoom-found"), [found(1, &[named, GUESS])]);
}

#[test]
fn a_newer_search_stops_the_samples_of_the_older() {
    let mut desk = Desk::comparing();
    desk.sampled(1, seen(800, 90));
    desk.search_again(2);
    assert_eq!(desk.b.browser.engine.forgotten, [2, 3]);
    assert!(desk.b.browser.zoom_compared.is_empty());
    desk.sampled(2, seen(1600, 90));
    desk.sampled(3, seen(1600, 90));
    assert!(desk.sent("zoom-found").is_empty());
    let view = desk.view();
    desk.resolved(2, &[]);
    assert_eq!(desk.b.browser.zoom_compared.len(), 1);
    desk.events(vec![EngineEvent::Closed { view }]);
    assert!(desk.b.browser.zoom_compared.is_empty());
}

/// The pointer left the picture: nobody waits for what is still on its way.
#[test]
fn a_closed_viewer_stops_its_search() {
    let mut desk = Desk::comparing();
    // Of another frame, it stops nothing.
    let view = desk.view();
    let frame = FrameRef {
        id: "g".into(),
        url: URL.into(),
        main: false,
    };
    desk.events(vec![EngineEvent::Bridge {
        view,
        frame,
        message: BridgeMessage::Viewer(ViewerState::Closed),
    }]);
    assert_eq!(desk.b.browser.zoom_compared.len(), 1);
    desk.viewer(ViewerState::Closed);
    assert!(desk.b.browser.zoom_compared.is_empty());
    assert_eq!(desk.b.browser.engine.forgotten, [1, 2, 3]);
    desk.search_again(2);
    desk.viewer(ViewerState::Closed);
    assert!(desk.b.browser.zoom_asked.is_empty());
    assert!(desk.sent("zoom-found").is_empty());
}

/// Tokens start again in each document: an older search must not outlive a
/// newer one that was refused.
#[test]
fn a_refused_search_still_ends_the_older() {
    let mut desk = Desk::comparing();
    desk.b.browser.settings.image_zoom_originals = false;
    desk.search_again(1);
    assert_eq!(desk.b.browser.engine.forgotten, [1, 2, 3]);
    assert!(desk.b.browser.zoom_compared.is_empty());
}

#[test]
fn a_source_that_is_not_https_finds_nothing() {
    let mut desk = Desk::new();
    desk.b.browser.engine.resolves = true;
    desk.b.browser.engine.samples = true;
    desk.moves();
    let mut search = search_of(1);
    search.shown = "http://banco.example/f-800x450.jpg".into();
    search.named = vec!["https://banco.example/big.jpg".into()];
    let message = BridgeMessage::ZoomFind(Box::new(search));
    desk.says(URL, true, message);
    assert_eq!(desk.sent("zoom-found"), [found(1, &[])]);
    let engine = &desk.b.browser.engine;
    assert!(engine.resolved.is_empty() && engine.sampled.is_empty());
}

/// Neither the resolver's answer nor a sample has a view, so it arrives at
/// whichever window is being handled.
#[test]
fn an_answer_reaches_the_window_that_asked() {
    let mut desk = Desk::new();
    desk.b.browser.engine.resolves = true;
    desk.b.browser.engine.samples = true;
    desk.moves();
    desk.search(1);
    let profile = desk.b.browser.profile().id.clone();
    desk.b
        .browser
        .open_window_with(profile, vec![URL.to_owned()], &mut desk.b.main.cx());
    let second = desk.b.browser.live_window();
    assert!(second.is_some());
    desk.resolved(1, &[]);
    assert_eq!(desk.b.browser.live_window(), second);
    desk.sampled(1, seen(800, 90));
    desk.sampled(2, seen(1600, 90));
    assert_eq!(desk.sent("zoom-found"), [found(1, &[GUESS])]);
    assert_eq!(desk.b.browser.live_window(), second);
}

/// An ad's searches are dropped, so it is told not to make any.
#[test]
fn only_the_pages_own_frames_are_told_to_search() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Ask);
    desk.viewer_in("https://ads.example/", false, ViewerState::Ask);
    assert_eq!(
        desk.sent("zoom-settings"),
        [
            r#"{"linked_page":true,"originals":true}"#,
            r#"{"linked_page":false,"originals":false}"#
        ]
    );
}

/// The page asks again at the next rest over an image, so a switch reaches it
/// then.
#[test]
fn the_switches_reach_an_open_page_at_the_next_hover() {
    let mut desk = Desk::new();
    desk.viewer(ViewerState::Ask);
    for (originals, linked_page) in [(true, false), (false, true)] {
        let mut values = desk.b.browser.settings.clone();
        values.image_zoom_originals = originals;
        values.image_zoom_linked_page = linked_page;
        desk.b.browser.apply_settings(values, false);
        desk.viewer(ViewerState::Ask);
    }
    assert_eq!(
        desk.sent("zoom-settings"),
        [
            r#"{"linked_page":true,"originals":true}"#,
            r#"{"linked_page":false,"originals":true}"#,
            r#"{"linked_page":false,"originals":false}"#
        ]
    );
}

#[test]
fn with_originals_off_a_search_asks_and_fetches_nothing() {
    let mut desk = Desk::new();
    desk.b.browser.engine.resolves = true;
    desk.b.browser.engine.samples = true;
    desk.b.browser.settings.image_zoom_originals = false;
    desk.moves();
    desk.search(1);
    let engine = &desk.b.browser.engine;
    assert!(engine.resolved.is_empty() && engine.sampled.is_empty());
    assert!(desk.b.browser.zoom_asked.is_empty() && desk.b.browser.zoom_compared.is_empty());
    assert!(desk.sent("zoom-found").is_empty());
}

#[test]
fn a_page_under_a_glance_gets_no_answer() {
    let mut desk = Desk::new();
    desk.moves();
    let cx = &mut desk.b.main.cx();
    desk.b.browser.open_glance(URL, cx);
    assert!(desk.b.browser.tabs.glance().is_some());
    desk.search(1);
    assert!(desk.sent("zoom-found").is_empty());
}

/// A desk whose profile has its memory of sites read.
fn remembering() -> Desk {
    let mut desk = Desk::new();
    let id = desk.b.browser.profile.id.clone();
    desk.b.browser.zoom_memory.insert(id, Memory::default());
    desk
}

fn memory(desk: &Desk) -> &Memory {
    let id = &desk.b.browser.profile.id;
    match desk.b.browser.zoom_memory.get(id) {
        Some(memory) => memory,
        None => unreachable!("no memory"),
    }
}

/// The page says it shows the picture of `kind` that search `token` found.
fn used(desk: &mut Desk, token: u32, kind: ZoomKind) {
    desk.says(URL, true, BridgeMessage::ZoomUsed { token, kind });
}

#[test]
fn the_remembered_kind_goes_first_and_is_still_compared() {
    let mut desk = remembering();
    desk.b.browser.engine.resolves = true;
    desk.b.browser.engine.samples = true;
    desk.moves();
    desk.search(1);
    used(&mut desk, 1, ZoomKind::Rules);
    let site = zoom_memory::site(URL);
    let kept = site.as_deref().and_then(|s| memory(&desk).kind(s));
    assert_eq!(kept, Some(berilo_zoom::Kind::Rules));

    desk.search_again(2);
    desk.resolved(2, &["https://cdn.example/o.jpg"]);
    assert_eq!(
        desk.b.browser.engine.sampled,
        [
            SHOWN,
            "https://cdn.example/o.jpg",
            "https://banco.example/f.jpg"
        ]
    );
    assert!(desk.sent("zoom-found").is_empty());
    for (id, width) in [(1, 800), (2, 3200), (3, 1600)] {
        desk.sampled(id, seen(width, 90));
    }
    assert_eq!(desk.sent("zoom-found"), [found(2, &[RULED, GUESS])]);
}

#[test]
fn history_off_remembers_no_site() {
    let mut desk = remembering();
    desk.b.browser.settings.history = History::Off;
    desk.moves();
    desk.search(1);
    used(&mut desk, 1, ZoomKind::Rules);
    assert!(memory(&desk).is_empty());
}
