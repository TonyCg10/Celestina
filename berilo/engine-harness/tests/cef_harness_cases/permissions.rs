//! Harness cases of site permissions (threat model 5.3 and 6.3): the clipboard read a page gets only from Berilo, and what the page records.

use std::time::Duration;

use berilo_engine::{
    bridge::BridgeMessage, Answer, Engine, EngineEvent, PermissionKind, Request, ViewId,
};

use super::{next_bridge, next_request, serve, title, Harness};

const WAIT: Duration = Duration::from_secs(8);

const READ_PAGE: &str = "<body><script>\
    let log = 'read:';\
    const said = (n) => (r) => { log += n + '=' + r + ';'; if (n === 'three') document.title = log; };\
    const type = (items) => items[0].types.join() + items.length;\
    navigator.clipboard.readText().then(said('one'), (e) => said('one')(e.name))\
      .then(() => navigator.clipboard.readText()).then(said('two'), (e) => said('two')(e.name))\
      .then(() => navigator.clipboard.read()).then((i) => said('three')(type(i)), (e) => said('three')(e.name));\
    </script></body>";

/// Refused, then given a text, then a picture: the page sees only what
/// Berilo sends, and Chromium's own prompt never comes.
pub fn clipboard_read_goes_through_berilo(h: &mut Harness) -> Result<(), String> {
    let port = serve(READ_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let steps = [
        (false, "null"),
        (false, "{\"text\":\"hola\"}"),
        (true, "{\"png\":\"iVBORw0KGgo=\"}"),
    ];
    for (images, payload) in steps {
        match next_bridge(h, view, WAIT) {
            Some((frame, BridgeMessage::ClipboardRead { images: i })) if i == images => {
                h.engine
                    .bridge_send(view, Some(&frame.id), "clipboard-answer", payload);
            }
            other => return Err(format!("{payload}: {other:?}, {:?}", h.titles.get(&view))),
        }
    }
    match title(h, view, "read:", WAIT).as_deref() {
        Some("read:one=NotAllowedError;two=hola;three=image/png1;") => Ok(()),
        other => Err(format!("the page saw {other:?}")),
    }
}

const RECORD_PAGE: &str = "<script>\
    navigator.mediaDevices.getUserMedia({ audio: true, video: true })\
      .then((s) => setTimeout(() => s.getTracks().forEach((t) => t.stop()), 1000),\
        (e) => { document.title = 'media:' + e.name; });\
    </script>";

fn capturing(h: &mut Harness, view: ViewId, on: bool) -> bool {
    h.spin(WAIT, |_, events| {
        events.iter().any(|e| {
            matches!(e, EngineEvent::Capturing { view: v, camera, microphone }
                if *v == view && *camera == on && *microphone == on)
        })
    })
}

/// The live indicator's facts: on while the page records, off when it stops.
pub fn recording_is_reported(h: &mut Harness) -> Result<(), String> {
    let port = serve(RECORD_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let both = [PermissionKind::Camera, PermissionKind::Microphone];
    match next_request(h, view, WAIT) {
        Some((id, Request::Permission { kinds, .. })) if kinds == both => {
            h.engine.answer(id, Answer::Allow);
        }
        other => return Err(format!("asked {other:?}, {:?}", h.titles.get(&view))),
    }
    for on in [true, false] {
        if !capturing(h, view, on) {
            return Err(format!("no report of {on}; {:?}", h.titles.get(&view)));
        }
    }
    Ok(())
}
