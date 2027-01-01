//! A pop-up the engine made becomes a tab, and leaves with its page.

use std::time::Instant;

use berilo_engine::{EngineEvent, Request, RequestId, ViewId};

use super::bench::*;
use crate::guard::Loaded;

#[test]
fn a_popup_is_a_tab_until_it_closes_itself() -> Result<(), &'static str> {
    let mut b = Bench::new();
    b.browser.guard.loaded(Loaded::default(), Instant::now());
    let opener = b.browser.active_view().ok_or("no view")?;
    let opener_tab = b.browser.active.ok_or("no tab")?;
    let popup = ViewId(900);
    // A tab beside the opener: closing must not land there.
    let space = b.browser.ui.space();
    b.browser
        .ui
        .open_url_tab_in(&mut b.browser.profile, space, "https://beside.example/");
    b.browser.engine.popup = Some((opener, popup));
    let url = "https://id.example/signin".to_owned();
    let request = Request::NewWindow {
        url,
        gesture: true,
        background: false,
        popup: true,
    };
    b.browser.guard.input(opener, Instant::now());
    let events = vec![EngineEvent::Request {
        view: opener,
        id: RequestId(3),
        request,
    }];
    b.browser
        .pump_window(events, Instant::now(), &mut b.main.cx());
    assert_eq!(b.browser.active_view(), Some(popup));
    b.browser.pump_window(
        vec![EngineEvent::Closed { view: popup }],
        Instant::now(),
        &mut b.main.cx(),
    );
    assert_eq!(b.browser.active, Some(opener_tab));
    assert_eq!(b.browser.tabs.tab_of(popup), None);
    Ok(())
}

#[test]
fn a_popup_closed_at_once_leaves_no_tab() -> Result<(), &'static str> {
    let mut b = Bench::new();
    b.browser.guard.loaded(Loaded::default(), Instant::now());
    let opener = b.browser.active_view().ok_or("no view")?;
    let opener_tab = b.browser.active.ok_or("no tab")?;
    let popup = ViewId(901);
    b.browser.engine.popup = Some((opener, popup));
    b.browser.guard.input(opener, Instant::now());
    let request = Request::NewWindow {
        url: "about:blank".to_owned(),
        gesture: true,
        background: false,
        popup: true,
    };
    let events = vec![
        EngineEvent::Request {
            view: opener,
            id: RequestId(4),
            request,
        },
        EngineEvent::Closed { view: popup },
    ];
    b.browser
        .pump_window(events, Instant::now(), &mut b.main.cx());
    assert_eq!(b.browser.tabs.tab_of(popup), None);
    assert_eq!(b.browser.active, Some(opener_tab));
    Ok(())
}
