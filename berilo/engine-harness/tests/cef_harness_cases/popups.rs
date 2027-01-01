//! A sign-in in a pop-up: the pop-up reaches the page that opened it and
//! closes itself. Without its opener it stayed black.

use std::time::Duration;

use berilo_engine::{Engine, EngineEvent, Request};

use super::{click_at, next_request, serve, title, Harness};

const PAGE: &str =
    "<body style=margin:0><button style='width:100vw;height:100vh'>go</button><script>\
    if (location.pathname === '/child') {\
      window.opener && window.opener.postMessage('signed-in', location.origin); window.close();\
    } else {\
      onmessage = (e) => { document.title = 'got:' + e.data; };\
      onclick = () => { window.open('/child'); };\
      document.title = 'ready';\
    }</script>";

pub fn popup_reaches_its_opener(h: &mut Harness) -> Result<(), String> {
    let port = serve(PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("the page did not load")?;
    click_at(h, view, 40.0, 40.0);
    let Some((_, Request::NewWindow { url, .. })) = next_request(h, view, Duration::from_secs(5))
    else {
        return Err("no new window request".to_owned());
    };
    let popup = h
        .engine
        .take_popup(view, &url)
        .ok_or("no pop-up to adopt")?;
    let mut closed = false;
    h.spin(Duration::from_secs(5), |_, events| {
        closed |= events
            .iter()
            .any(|e| matches!(e, EngineEvent::Closed { view } if *view == popup));
        closed
    });
    match title(h, view, "got:", Duration::from_secs(5)).as_deref() {
        Some("got:signed-in") if closed => Ok(()),
        other => Err(format!("the opener saw {other:?}, closed {closed}")),
    }
}
