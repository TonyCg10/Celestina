//! The floating video window: who gets one, how many, its size, and what ends it.

use std::time::Instant;

use berilo_core::TabId;
use berilo_engine::world::{Feature, FrameId, Said, WorldFrame, FLOAT_CHECK};
use berilo_engine::{
    bridge::{BridgeMessage, FloatState, FrameRef},
    EngineEvent, Request, RequestId, ViewId,
};
use celestina_app::{App, LayerId, UiEvent};
use celestina_app_contract::SurfaceAsk;

use super::bench::*;
use crate::{
    guard::Loaded,
    ui::{address, page_menu::PageAction},
    web::float,
};

const FIRST: ViewId = ViewId(900);
const SECOND: ViewId = ViewId(901);

fn bench() -> Result<(Bench, ViewId), &'static str> {
    let mut b = Bench::new();
    b.browser.guard.loaded(Loaded::default(), Instant::now());
    let opener = b.browser.active_view().ok_or("no view")?;
    Ok((b, opener))
}

impl Bench {
    fn hear(&mut self, events: Vec<EngineEvent>) {
        self.browser.engine.events = events;
        self.browser.pump(&mut self.main.cx());
    }

    /// The page of `opener` asks for the window `float`.
    fn asks_to_float(&mut self, opener: ViewId, float: ViewId) {
        self.browser.engine.float = Some((opener, float));
        let (id, request) = (RequestId(float.0), Request::Float);
        self.hear(vec![EngineEvent::Request {
            view: opener,
            id,
            request,
        }]);
    }

    /// The layers opened over everything, and the ones closed.
    fn layers(&self) -> (Vec<LayerId>, Vec<LayerId>) {
        let (mut opened, mut closed) = (Vec::new(), Vec::new());
        for ask in &self.main.asks.surfaces {
            match ask {
                SurfaceAsk::OpenOverlay(id, _, spec) => {
                    assert_eq!(spec.size, (480, 270));
                    opened.push(*id);
                }
                SurfaceAsk::CloseLayer(id) => closed.push(*id),
                _ => {}
            }
        }
        (opened, closed)
    }

    fn floats(&self) -> Option<ViewId> {
        self.browser.floating.as_ref().map(|f| f.view)
    }
}

#[test]
fn a_page_without_input_gets_no_window() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    b.asks_to_float(opener, FIRST);
    assert_eq!(b.floats(), None);
    assert!(b.layers().0.is_empty());
    assert_eq!(b.browser.engine.closed, [FIRST]);
    // Asked from Berilo's own controls, it needs none.
    b.browser.guard.float_asked(opener, Instant::now());
    b.asks_to_float(opener, SECOND);
    assert_eq!(b.floats(), Some(SECOND));
    Ok(())
}

#[test]
fn one_at_a_time() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    b.browser.guard.input(opener, Instant::now());
    b.asks_to_float(opener, FIRST);
    b.browser.guard.input(opener, Instant::now());
    b.asks_to_float(opener, SECOND);
    assert_eq!(b.floats(), Some(SECOND));
    assert_eq!(b.browser.engine.closed, [FIRST]);
    let (opened, closed) = b.layers();
    assert_eq!((opened.len(), closed.len()), (2, 1));
    assert_eq!(opened.first(), closed.first());
    // The first one's end, heard late, is not the second's.
    b.hear(vec![EngineEvent::Closed { view: FIRST }]);
    assert_eq!(b.floats(), Some(SECOND));
    Ok(())
}

#[test]
fn the_size_is_berilos() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    b.browser.guard.input(opener, Instant::now());
    b.asks_to_float(opener, FIRST);
    let sized = &b.browser.engine.sized;
    let of_float: Vec<_> = sized.iter().filter(|(v, _)| *v == FIRST).collect();
    assert_eq!(of_float, [&(FIRST, (480, 270))]);
    Ok(())
}

#[test]
fn navigation_returns_the_video() -> Result<(), &'static str> {
    let gone = |view| {
        [
            EngineEvent::CertState { view, error: false },
            EngineEvent::Crashed { view },
            EngineEvent::Closed { view },
        ]
    };
    for event in 0..3 {
        let (mut b, opener) = bench()?;
        b.browser.guard.input(opener, Instant::now());
        b.asks_to_float(opener, FIRST);
        // The same document under another address keeps it.
        let url = format!("{URL}#t=3");
        b.hear(vec![EngineEvent::Url { view: opener, url }]);
        assert_eq!(b.floats(), Some(FIRST));
        b.hear(gone(opener).into_iter().skip(event).take(1).collect());
        assert_eq!(b.floats(), None);
        assert!(b.browser.engine.closed.contains(&FIRST));
        let (opened, closed) = b.layers();
        assert_eq!(opened, closed);
        assert_eq!(b.browser.ui.web.floating, None);
        let told = b.main.asks.notice.as_ref().map(|n| n.text.as_str());
        let words = (event == 0).then_some(crate::copy::FLOAT_PAGE_CHANGED);
        assert_eq!(told, words);
    }
    Ok(())
}

#[test]
fn its_tab_stays_awake_behind_another_and_comes_back() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    b.browser.guard.input(opener, Instant::now());
    b.asks_to_float(opener, FIRST);
    assert_eq!(b.browser.ui.web.floating, Some(TabId(1)));
    let space = b.browser.ui.space();
    let url = "https://beside.example/";
    let effects = b
        .browser
        .ui
        .open_url_tab_in(&mut b.browser.profile, space, url);
    b.browser.apply(effects, &mut b.main.cx());
    assert_ne!(b.browser.active, Some(TabId(1)));
    assert!(!b.browser.engine.hidden.contains(&(opener, true)));

    let back = UiEvent::Click(float::k_back());
    assert!(b.browser.float_event(&back, &mut b.main.cx()));
    assert_eq!(b.browser.active, Some(TabId(1)));
    assert_eq!(b.floats(), None);
    assert!(!b.browser.float_event(&back, &mut b.main.cx()));
    Ok(())
}

#[test]
fn closed_behind_another_tab_its_own_hides() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    b.browser.guard.input(opener, Instant::now());
    b.asks_to_float(opener, FIRST);
    b.browser.show(None);
    let close = UiEvent::Click(float::k_close());
    assert!(b.browser.float_event(&close, &mut b.main.cx()));
    assert_eq!(b.browser.engine.hidden.last(), Some(&(opener, true)));
    Ok(())
}

#[test]
fn the_floating_page_asks_for_nothing_and_its_tab_is_commanded() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    b.browser.guard.input(opener, Instant::now());
    b.asks_to_float(opener, FIRST);
    // Not even a floating window of its own.
    b.browser.guard.input(FIRST, Instant::now());
    b.asks_to_float(FIRST, SECOND);
    assert_eq!(b.floats(), Some(FIRST));
    assert!(b.browser.engine.closed.contains(&SECOND));
    b.hear(vec![EngineEvent::Bridge {
        view: opener,
        frame: FrameRef {
            id: "m".into(),
            url: URL.into(),
            main: true,
        },
        message: BridgeMessage::FloatState(FloatState {
            paused: false,
            muted: false,
            at: 1,
            length: 9,
        }),
    }]);
    let play = UiEvent::Click(float::k_play());
    assert!(b.browser.float_event(&play, &mut b.main.cx()));
    let sent: Vec<_> = b
        .browser
        .engine
        .sent
        .iter()
        .filter(|(_, _, kind, _)| kind == "float-do")
        .map(|(view, _, _, payload)| (*view, payload.as_str()))
        .collect();
    let (watch, toggle) = (r#"{"act":"watch","by":0}"#, r#"{"act":"play","by":0}"#);
    assert_eq!(sent, [(opener, watch), (opener, toggle)]);
    // Somewhere else, it goes.
    let url = "https://elsewhere.example/".to_owned();
    b.hear(vec![EngineEvent::Url { view: FIRST, url }]);
    assert_eq!(b.floats(), None);
    Ok(())
}

const TOP: u64 = 7;
const INNER: u64 = 8;

/// A document's script says what its video does.
fn says(view: ViewId, frame: u64, word: &str) -> EngineEvent {
    let frame = WorldFrame {
        id: FrameId::fake(frame),
        top: frame == TOP,
        url: URL.into(),
    };
    EngineEvent::World {
        view,
        said: Said {
            frame,
            feature: Feature::Float,
            text: word.into(),
        },
    }
}

impl Bench {
    /// Hears them and brings the interface up to date.
    fn learns(&mut self, events: Vec<EngineEvent>) {
        self.hear(events);
        self.browser.sync_safety(Instant::now());
    }

    fn press_float(&mut self) {
        let button = UiEvent::Click(address::k_float());
        self.browser.event(button, &mut self.main.cx());
    }

    fn pressed(&self) -> Vec<(ViewId, FrameId)> {
        self.browser.engine.pressed.clone()
    }
}

#[test]
fn a_video_that_plays_is_offered_and_only_the_person_asks() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    b.press_float();
    assert!(!b.browser.ui.web.floatable);
    b.learns(vec![says(opener, TOP, "playing"), says(opener, TOP, "go")]);
    assert!(b.browser.ui.web.floatable);
    assert!(b.pressed().is_empty(), "a message floats nothing");
    b.learns(vec![says(opener, TOP, "idle")]);
    assert!(!b.browser.ui.web.floatable);
    // The page's own video goes before a frame's.
    b.learns(vec![
        says(opener, TOP, "playing"),
        says(opener, INNER, "playing"),
    ]);
    b.press_float();
    assert_eq!(b.pressed(), [(opener, FrameId::fake(TOP))]);
    // No input reached the page: the press lets the window in, once the
    // document it went to says it is its video's.
    b.asks_to_float(opener, SECOND);
    assert_eq!(b.floats(), None);
    b.learns(vec![says(opener, INNER, "floats")]);
    b.asks_to_float(opener, SECOND);
    assert_eq!(b.floats(), None, "another document's word");
    b.learns(vec![
        says(opener, TOP, "floats"),
        says(opener, TOP, "stays"),
    ]);
    b.asks_to_float(opener, SECOND);
    assert_eq!(b.floats(), None, "it took its word back");
    b.press_float();
    b.browser.engine.float = Some((opener, FIRST));
    let (id, request) = (RequestId(FIRST.0), Request::Float);
    let window = EngineEvent::Request {
        view: opener,
        id,
        request,
    };
    b.learns(vec![says(opener, TOP, "floats"), window]);
    assert_eq!(b.floats(), Some(FIRST));
    // The button now brings it back.
    b.press_float();
    assert_eq!((b.floats(), b.pressed().len()), (None, 2));
    let row = b
        .browser
        .page_action(opener, PageAction::Float, &mut b.main.cx());
    assert!(row.is_empty());
    assert_eq!(b.pressed().len(), 3);
    Ok(())
}

#[test]
fn a_press_while_the_page_navigates_floats_no_other_video() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    b.learns(vec![
        says(opener, TOP, "playing"),
        says(opener, INNER, "playing"),
    ]);
    b.browser.engine.navigating = true;
    b.press_float();
    assert_eq!(b.pressed(), [(opener, FrameId::fake(TOP))]);
    b.browser.sync_safety(Instant::now());
    assert!(b.browser.ui.web.floatable, "the offer stays");
    // A word nobody pressed for lets nothing in.
    b.learns(vec![says(opener, TOP, "floats")]);
    b.asks_to_float(opener, FIRST);
    assert_eq!(b.floats(), None);
    b.browser.engine.navigating = false;
    b.press_float();
    assert_eq!(b.pressed().last(), Some(&(opener, FrameId::fake(TOP))));
    // Gone, it gives way to the frame's.
    b.browser.engine.gone = true;
    b.press_float();
    assert_eq!(b.pressed().last(), Some(&(opener, FrameId::fake(INNER))));
    Ok(())
}

#[test]
fn a_document_that_is_gone_offers_nothing() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    b.learns(vec![says(opener, TOP, "playing")]);
    let moved = || EngineEvent::CertState {
        view: opener,
        error: false,
    };
    // It spoke before its own commit was heard.
    b.learns(vec![moved()]);
    assert!(b.browser.ui.web.floatable);
    let check = (Feature::Float, FLOAT_CHECK.to_owned());
    assert!(b.browser.engine.sends.contains(&check));
    b.browser.engine.gone = true;
    b.learns(vec![moved()]);
    assert!(!b.browser.ui.web.floatable);
    b.browser.engine.gone = false;
    b.learns(vec![says(opener, TOP, "playing")]);
    b.learns(vec![EngineEvent::Crashed { view: opener }]);
    assert!(!b.browser.ui.web.floatable);
    Ok(())
}

#[test]
fn a_frames_video_fills_the_tabs_own_view_in_the_window() -> Result<(), &'static str> {
    let (mut b, opener) = bench()?;
    let full = |on| EngineEvent::Fullscreen { view: opener, on };
    b.learns(vec![says(opener, INNER, "playing")]);
    b.press_float();
    assert_eq!(b.pressed(), [(opener, FrameId::fake(INNER))]);
    b.learns(vec![full(true)]);
    assert_eq!(b.floats(), None, "the frame did not say it is its video");
    b.learns(vec![says(opener, INNER, "floats"), full(true)]);
    assert_eq!(b.floats(), Some(opener));
    assert_eq!(b.browser.ui.web.fullscreen.view(), None);
    assert_eq!(b.layers().0.len(), 1);
    assert_eq!(b.browser.engine.sized.last(), Some(&(opener, (480, 270))));
    // Its page's events are still the tab's.
    b.learns(vec![says(opener, INNER, "idle")]);
    assert!(!b.browser.ui.web.floatable);

    let bring = UiEvent::Click(float::k_bring());
    b.browser.event(bring, &mut b.main.cx());
    assert_eq!(b.floats(), None);
    assert!(!b.browser.engine.closed.contains(&opener), "the tab stays");
    assert_ne!(b.browser.engine.sized.last(), Some(&(opener, (480, 270))));

    // The page leaving full screen by itself ends it too.
    b.learns(vec![says(opener, INNER, "playing")]);
    b.press_float();
    b.learns(vec![says(opener, INNER, "floats"), full(true)]);
    assert_eq!(b.floats(), Some(opener));
    b.learns(vec![full(false)]);
    assert_eq!(b.floats(), None);
    // Neither is one after the frame's word that its video stays.
    b.learns(vec![says(opener, INNER, "playing")]);
    b.press_float();
    let (floats, stays) = (says(opener, INNER, "floats"), says(opener, INNER, "stays"));
    b.learns(vec![floats, stays, full(true)]);
    assert_eq!(b.floats(), None);
    // One nobody asked for is no floating window.
    b.learns(vec![full(true)]);
    assert_eq!(b.floats(), None);
    Ok(())
}
