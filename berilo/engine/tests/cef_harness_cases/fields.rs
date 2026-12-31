//! Harness cases of the focused field report (threat model 7.5): what the page script tells Berilo about a login, user or code field, and the fill of a user name alone.

use std::time::Duration;

use berilo_engine::{
    bridge::{BridgeMessage, FieldKind, FieldRect, FormKind, FrameRef, ViewerState},
    EngineEvent, ViewId,
};

use super::{click_at, serve, title, Harness, SIZE};

type Report = (FrameRef, FieldKind, bool, FieldRect);

const WAIT: Duration = Duration::from_secs(5);
/// Long enough for a report that must not come.
const QUIET: Duration = Duration::from_millis(1500);

fn reported(events: &[EngineEvent], of: ViewId) -> Option<Report> {
    events.iter().find_map(|e| match e {
        EngineEvent::Bridge {
            view,
            frame,
            message: BridgeMessage::Field { kind, sure, rect },
        } if *view == of => Some((frame.clone(), *kind, *sure, *rect)),
        _ => None,
    })
}

fn next_field(h: &mut Harness, view: ViewId, limit: Duration) -> Option<Report> {
    let mut found = None;
    h.spin(limit, |_, events| {
        found = reported(events, view);
        found.is_some()
    });
    found
}

/// Whether `rect` is the field at these page pixels.
fn is_at(rect: FieldRect, x: f32, y: f32, w: f32, h: f32) -> bool {
    let (width, height) = (SIZE.width as f32, SIZE.height as f32);
    let close = |got: f32, want: f32| (got - want).abs() < 0.005;
    close(rect.x(), x / width)
        && close(rect.y(), y / height)
        && close(rect.w(), w / width)
        && close(rect.h(), h / height)
}

const CLICKED_PAGE: &str = "<body style='margin:0'><style>\
    input { position:absolute; left:20px; width:160px; height:30px; box-sizing:border-box }\
    </style><form><input name=u style='top:40px'><input type=password style='top:100px'></form>\
    <script>document.title = 'ready';</script></body>";

/// Nothing before a click; then the field, where it is, and again when it is
/// clicked with the focus already in it.
pub fn focus_reports_the_field_once_clicked(h: &mut Harness) -> Result<(), String> {
    let port = serve(CLICKED_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", WAIT).ok_or("page not ready")?;
    if let Some(early) = next_field(h, view, QUIET) {
        return Err(format!("before a click: {early:?}"));
    }
    for (y, top) in [(55.0, 40.0), (115.0, 100.0), (115.0, 100.0)] {
        click_at(h, view, 60.0, y);
        match next_field(h, view, WAIT) {
            Some((frame, FieldKind::Login, true, rect))
                if frame.main && is_at(rect, 20.0, top, 160.0, 30.0) => {}
            other => return Err(format!("field at {top}: {other:?}")),
        }
        // The click of the same press may come after the focus.
        h.spin(Duration::from_millis(300), |_, _| false);
    }
    Ok(())
}

const AUTOFOCUS_PAGE: &str = "<body style='margin:0'>\
    <input id=u autocomplete=username autofocus style='display:block;width:200px;height:60px'>\
    <script>setInterval(() => { const u = document.getElementById('u'); u.blur(); u.focus();\
      document.title = 'focused'; }, 100);</script></body>";

/// The page's own focus says nothing, however often it moves it.
pub fn autofocus_is_ignored(h: &mut Harness) -> Result<(), String> {
    let port = serve(AUTOFOCUS_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let early = next_field(h, view, QUIET);
    if early.is_some() || title(h, view, "focused", WAIT).is_none() {
        return Err(format!("{early:?}, title {:?}", h.titles.get(&view)));
    }
    click_at(h, view, 60.0, 30.0);
    match next_field(h, view, WAIT) {
        Some((_, FieldKind::User, true, _)) => Ok(()),
        other => Err(format!("after a click: {other:?}")),
    }
}

const FRAMED_PAGE: &str = "<body style='margin:0'><script>\
    if (location.search) { document.write(\"<input autocomplete=one-time-code style='position:absolute;\
      left:10px;top:20px;width:100px;height:30px;box-sizing:border-box'>\");\
      parent.document.title = 'ready'; }\
    else document.write(\"<iframe src='/?inner' style='position:absolute;left:50px;top:60px;\
      width:200px;height:100px;border:4px solid;padding:3px'></iframe>\");\
    </script></body>";

/// A field in a same-origin frame is placed in the whole page.
pub fn same_origin_frame_adds_its_offset(h: &mut Harness) -> Result<(), String> {
    let port = serve(FRAMED_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", WAIT).ok_or("frame not ready")?;
    click_at(h, view, 90.0, 100.0);
    match next_field(h, view, WAIT) {
        Some((frame, FieldKind::Code, true, rect))
            if !frame.main
                && frame.url.ends_with("/?inner")
                && is_at(rect, 67.0, 87.0, 100.0, 30.0) =>
        {
            Ok(())
        }
        other => Err(format!("got {other:?}")),
    }
}

const CROSS_INNER: &str = "<body style='margin:0'><form>\
    <input name=u style='display:block;width:200px;height:60px'><input type=password></form>\
    <script>addEventListener('focusin', () => parent.postMessage('focused', '*'));\
      parent.postMessage('ready', '*');</script></body>";
const CROSS_OUTER: &str = "<body style='margin:0'>\
    <script>addEventListener('message', (e) => { document.title = e.data; });</script>\
    <iframe src='http://127.0.0.1:PORT/' style='border:0;width:300px;height:150px'></iframe></body>";

/// A frame that cannot say where it is in the page says nothing.
pub fn cross_origin_frame_reports_no_field(h: &mut Harness) -> Result<(), String> {
    let inner = serve(CROSS_INNER)?;
    let outer_html: &'static str = Box::leak(
        CROSS_OUTER
            .replace("PORT", &inner.to_string())
            .into_boxed_str(),
    );
    let outer = serve(outer_html)?;
    let view = h.view("trabajo", &format!("http://localhost:{outer}/"))?;
    title(h, view, "ready", WAIT).ok_or("frame not ready")?;
    click_at(h, view, 40.0, 30.0);
    let field = next_field(h, view, QUIET);
    match (field, title(h, view, "focused", WAIT)) {
        (None, Some(_)) => Ok(()),
        (field, title) => Err(format!("field {field:?}, title {title:?}")),
    }
}

const USER_ONLY_PAGE: &str = "<body><form><input type=password id=p autofocus></form>\
    <form><input type=email id=u></form><script>\
    const of = (id) => document.getElementById(id).value;\
    document.getElementById('p').focus();\
    setInterval(() => { document.title = 'fill:' + of('u') + '/' + of('p'); }, 50);\
    </script></body>";

/// The user name goes to a user field, though a password field has the focus.
pub fn user_only_fill_never_touches_a_password_field(h: &mut Harness) -> Result<(), String> {
    let port = serve(USER_ONLY_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "fill:/", WAIT).ok_or("page not ready")?;
    h.engine
        .bridge_send(view, None, "fill-user", r#"{"user":"ana"}"#);
    h.spin(QUIET, |_, _| false);
    match h.titles.get(&view).map(String::as_str) {
        Some("fill:ana/") => Ok(()),
        other => Err(format!("the page has {other:?}")),
    }
}

const FORMLESS_PAGE: &str = "<body><header><input id=q name=search></header>\
    <main><input id=u name=who><input type=password id=p></main><script>\
    const of = (id) => document.getElementById(id).value;\
    if (location.search) document.getElementById('q').autocomplete = 'username';\
    setInterval(() => { document.title = 'fill:' + of('q') + '/' + of('u') + '/' + of('p'); }, 50);\
    </script></body>";

/// Without a form, the user name goes to the field before the password, not
/// to the page's search box, unless a field says it is the one.
pub fn formless_login_takes_the_nearest_field(h: &mut Harness) -> Result<(), String> {
    let port = serve(FORMLESS_PAGE)?;
    for (query, want) in [("", "fill:/ana/s"), ("?marked", "fill:ana//s")] {
        let view = h.view("trabajo", &format!("http://localhost:{port}/{query}"))?;
        title(h, view, "fill://", WAIT).ok_or("page not ready")?;
        h.engine
            .bridge_send(view, None, "fill", r#"{"user":"ana","password":"s"}"#);
        title(h, view, want, WAIT)
            .ok_or_else(|| format!("wanted {want}, title {:?}", h.titles.get(&view)))?;
    }
    Ok(())
}

const RETYPED_PAGE: &str = "<form><input name=u><input id=p></form><script>\
    setTimeout(() => document.getElementById('p').setAttribute('type', 'password'), 1000);</script>";
const REMARKED_PAGE: &str = "<form><input id=c></form><script>\
    setTimeout(() => document.getElementById('c').setAttribute('autocomplete', 'one-time-code'),\
      1000);</script>";

/// A field turned into a password or code field by an attribute alone is
/// still reported, so its page is never pictured.
pub fn retyped_field_reports_the_form(h: &mut Harness) -> Result<(), String> {
    for (page, want) in [
        (RETYPED_PAGE, FormKind::Login),
        (REMARKED_PAGE, FormKind::Code),
    ] {
        let port = serve(page)?;
        let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
        let mut seen = None;
        h.spin(WAIT, |_, events| {
            seen = events.iter().find_map(|e| match e {
                EngineEvent::Bridge {
                    view: of,
                    message: BridgeMessage::Form { kind, .. },
                    ..
                } if *of == view => Some(*kind),
                _ => None,
            });
            seen.is_some()
        });
        if seen != Some(want) {
            return Err(format!("wanted {want:?}, got {seen:?}"));
        }
    }
    Ok(())
}

const VIEWER_PAGE: &str = "<body><script>\
    document.addEventListener('berilo-viewer-size', (e) => { document.title = 'size:' + e.detail; });\
    addEventListener('load', () => document.dispatchEvent(\
      new CustomEvent('berilo-viewer', { detail: 'ask' })));</script></body>";

/// The viewer's question reaches Berilo and the size reaches the page.
pub fn image_viewer_is_relayed(h: &mut Harness) -> Result<(), String> {
    let port = serve(VIEWER_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let mut asked = false;
    h.spin(WAIT, |_, events| {
        asked |= events.iter().any(|e| {
            matches!(e, EngineEvent::Bridge {
                view: of,
                message: BridgeMessage::Viewer(ViewerState::Ask),
                ..
            } if *of == view)
        });
        asked
    });
    if !asked {
        return Err("no question".to_owned());
    }
    h.engine.bridge_send(view, None, "viewer-size", "2");
    title(h, view, "size:2", WAIT)
        .map(|_| ())
        .ok_or_else(|| format!("title {:?}", h.titles.get(&view)))
}
