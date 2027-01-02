//! Harness cases of Berilo's isolated world (threat model 6.7): what the page sees of it, which frames it reaches, and that nothing waits for it.

use std::time::{Duration, Instant};

use berilo_engine::{
    world::{Feature, FrameId, Frames, Said, Script},
    Answer, Engine, EngineEvent, Request, ViewId,
};

use super::{next_request, serve, serve_raw, title, Harness};

const WAIT: Duration = Duration::from_secs(5);

/// Says its address, whether its built-ins are the browser's own, and echoes
/// what it is sent. Leaves a name on its globals and on the shared document.
const PROBE: &str = "globalThis.beriloProbe = document.beriloProbe = 1;\
    const say = REPORT;\
    (HEAR)((text) => say('echo ' + text));\
    const own = [JSON.stringify, JSON.parse, Array.prototype.push, Map.prototype.get, Object.defineProperty]\
        .every((f) => Function.prototype.toString.call(f).includes('[native code]'));\
    say(`ran ${own ? 'clean' : 'patched'} ${location.href}`);";

fn probe(frames: Frames) -> Script {
    let feature = Feature::Cookies;
    Script::new(
        feature,
        frames,
        PROBE
            .replace("REPORT", feature.report())
            .replace("HEAR", feature.hear()),
    )
}

fn everywhere(_: &str) -> bool {
    true
}

fn nowhere(_: &str) -> bool {
    false
}

pub(super) fn page(html: String) -> Result<u16, String> {
    serve(Box::leak(html.into_boxed_str()))
}

/// A view on `port` of `localhost` with `script` in its world from the start.
fn open(h: &mut Harness, port: u16, script: &Script) -> Result<ViewId, String> {
    let view = h.view("trabajo", "about:blank")?;
    h.engine.world(view, script);
    h.engine
        .navigate(view, &format!("http://localhost:{port}/"));
    Ok(view)
}

/// What the view's world said until `enough` of it, or for `limit`.
fn said(
    h: &mut Harness,
    view: ViewId,
    limit: Duration,
    enough: impl Fn(&[Said]) -> bool,
) -> Vec<Said> {
    let mut all = Vec::new();
    h.spin(limit, |_, events| {
        all = events
            .iter()
            .filter_map(|e| match e {
                EngineEvent::World { view: v, said } if *v == view => Some(said.clone()),
                _ => None,
            })
            .collect();
        enough(&all)
    });
    all
}

fn ran(h: &mut Harness, view: ViewId) -> Result<Said, String> {
    let has = |all: &[Said]| all.iter().any(|s| s.text.starts_with("ran "));
    said(h, view, WAIT, has)
        .into_iter()
        .find(|s| s.text.starts_with("ran "))
        .ok_or_else(|| "the script never reported".to_owned())
}

fn echoes(h: &mut Harness, view: ViewId, frame: FrameId, text: &str) -> Result<(), String> {
    if !h.engine.world_send(view, frame, Feature::Cookies, text) {
        return Err(format!("{text} was not taken"));
    }
    let wanted = format!("echo {text}");
    let all = said(h, view, WAIT, |all| all.iter().any(|s| s.text == wanted));
    match all.iter().find(|s| s.text == wanted) {
        Some(s) if s.frame.id == frame => Ok(()),
        other => Err(format!("{text} came back as {other:?}")),
    }
}

pub fn page_sees_neither_world_nor_binding(h: &mut Harness) -> Result<(), String> {
    let port = serve(
        "<script>let n = 0; setInterval(() => {\
           const names = new Set();\
           for (const root of [window, document]) for (let o = root; o; o = Object.getPrototypeOf(o))\
             Reflect.ownKeys(o).forEach((k) => names.add(String(k)));\
           const seen = [...names].filter((k) => /berilo/i.test(k));\
           if (typeof beriloPost !== 'undefined' || typeof beriloChannel !== 'undefined') seen.push('global');\
           document.title = `seen:${++n}:${seen}`; }, 50);</script>",
    )?;
    let view = open(h, port, &probe(Frames::Top))?;
    let first = ran(h, view)?;
    echoes(h, view, first.frame.id, "hi")?;
    // A look of the page that began after the world ran.
    h.titles.remove(&view);
    h.spin(Duration::from_millis(300), |_, _| false);
    let seen = title(h, view, "seen:", WAIT).ok_or("the page never looked")?;
    if seen.ends_with(':') {
        Ok(())
    } else {
        Err(seen)
    }
}

pub fn patched_prototypes_do_not_reach_it(h: &mut Harness) -> Result<(), String> {
    let port = serve(
        "<script>let hits = 0; const patch = (o, k) => { const f = o[k];\
           o[k] = function (...a) { hits++; return f.apply(this, a); }; };\
         patch(JSON, 'stringify'); patch(JSON, 'parse'); patch(Array.prototype, 'push');\
         patch(Map.prototype, 'get'); patch(Object, 'defineProperty'); patch(Crypto.prototype, 'getRandomValues');\
         let n = 0; setInterval(() => { document.title = `hits:${hits}:${++n}`; }, 50);</script>",
    )?;
    let view = open(h, port, &probe(Frames::Top))?;
    let first = ran(h, view)?;
    if !first.text.starts_with("ran clean ") {
        return Err(first.text);
    }
    echoes(h, view, first.frame.id, "hi")?;
    h.titles.remove(&view);
    h.spin(Duration::from_millis(300), |_, _| false);
    match title(h, view, "hits:", WAIT).as_deref() {
        Some(hits) if hits.starts_with("hits:0:") => Ok(()),
        other => Err(format!("the page's functions ran: {other:?}")),
    }
}

pub fn a_cross_site_and_nested_frame_are_armed(h: &mut Harness) -> Result<(), String> {
    let leaf = serve("leaf")?;
    let middle = page(format!("<iframe src='http://localhost:{leaf}/'></iframe>"))?;
    let top = page(format!(
        "<iframe src='http://127.0.0.1:{middle}/'></iframe>"
    ))?;
    let view = open(h, top, &probe(Frames::Inner(everywhere)))?;
    let all = said(h, view, WAIT, |all| all.len() >= 3);
    for (port, is_top) in [(top, true), (middle, false), (leaf, false)] {
        let found = all
            .iter()
            .find(|s| s.text.contains(&format!(":{port}/")))
            .ok_or_else(|| format!("no script in {port}: {all:?}"))?
            .clone();
        if found.frame.top != is_top || !found.frame.url.contains(&format!(":{port}/")) {
            return Err(format!("wrong frame {found:?}"));
        }
        echoes(h, view, found.frame.id, &format!("to {port}"))?;
    }
    Ok(())
}

/// The time until ten frames of other sites loaded, by the page's clock.
fn frames_loaded(h: &mut Harness, view: ViewId) -> Result<f64, String> {
    title(h, view, "loaded:", Duration::from_secs(20))
        .and_then(|t| t.strip_prefix("loaded:")?.parse().ok())
        .ok_or_else(|| "a frame never loaded".to_owned())
}

/// Ten frames load as they do without the world, give or take a second,
/// whether their script fits, is wanted nowhere, or cannot even be parsed;
/// and after the world was turned off.
pub fn an_attached_frame_never_hangs(h: &mut Harness) -> Result<(), String> {
    let leaf = serve("<script>top.postMessage('here', '*')</script>")?;
    let port = page(format!(
        "<script>const t = performance.now(); let n = 0;\
         onmessage = () => {{ if (++n === 10) document.title = 'loaded:' + (performance.now() - t); }};\
         for (let i = 0; i < 10; i++) document.write(`<iframe src='http://127.0.0.1:{leaf}/${{i}}'></iframe>`);</script>"
    ))?;
    let url = format!("http://localhost:{port}/");
    let bare = h.view("trabajo", &url)?;
    let usual = frames_loaded(h, bare)?;
    let broken = Script::new(Feature::Cookies, Frames::Inner(everywhere), "this is not (");
    for (name, script) in [
        ("fits", probe(Frames::Inner(everywhere))),
        ("nowhere", probe(Frames::Inner(nowhere))),
        ("broken", broken),
    ] {
        let view = open(h, port, &script)?;
        let took = frames_loaded(h, view)?;
        println!("  {name}: {took:.0} ms, {usual:.0} without");
        if took > usual + 1000.0 {
            return Err(format!("{name}: {took:.0} ms, {usual:.0} without"));
        }
        h.engine.world_off(view, Feature::Cookies);
        h.titles.remove(&view);
        h.engine.navigate(view, &url);
        frames_loaded(h, view).map_err(|e| format!("{name}, off: {e}"))?;
    }
    Ok(())
}

pub fn a_main_world_message_is_dropped(h: &mut Harness) -> Result<(), String> {
    let port = serve(
        "<script>const forged = JSON.stringify({kind: 'say', from: 'cookies', text: 'forged'});\
         window.beriloChannel = {begin: () => true, say: () => {}, hear: () => {}};\
         window.beriloPost = () => { document.title = 'called'; };\
         const post = window.beriloPost;\
         setInterval(() => { try { beriloPost(forged); } catch {}\
           console.debug(forged); window.postMessage(forged, '*');\
           document.dispatchEvent(new CustomEvent('beriloPost', {detail: forged})); }, 20);</script>",
    )?;
    let view = open(h, port, &probe(Frames::Top))?;
    let first = ran(h, view)?;
    echoes(h, view, first.frame.id, "hi")?;
    let all = said(h, view, Duration::from_secs(1), |_| false);
    if all.is_empty() {
        Ok(())
    } else {
        Err(format!("taken: {all:?}"))
    }
}

/// What `Runtime.enable` changes for a page (measured on CEF 158), counted
/// with the world on and without it.
pub fn runtime_enable_is_never_noticed(h: &mut Harness) -> Result<(), String> {
    let port = serve(
        "<script>let prepared = 0, named = 0;\
         setTimeout(() => {\
           Error.prepareStackTrace = () => { prepared++; return ''; };\
           console.debug(new Error('x'));\
           const e = new Error('y'); e.name = {toString() { named++; return 'n'; }}; console.debug(e);\
           setTimeout(() => { document.title = `noticed:${prepared}:${named}`; }, 300); }, 700);</script>",
    )?;
    let bare = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let usual = title(h, bare, "noticed:", WAIT).ok_or("the page never counted")?;
    let view = open(h, port, &probe(Frames::Inner(everywhere)))?;
    ran(h, view)?;
    let with = title(h, view, "noticed:", WAIT).ok_or("the page never counted")?;
    if with == usual && with.starts_with("noticed:0:") {
        Ok(())
    } else {
        Err(format!("{with} with the world, {usual} without"))
    }
}

/// A document's id ends with it; one that stays keeps answering when a frame
/// beside it navigates, and when a navigation turned into a download.
pub fn a_document_answers_for_as_long_as_it_stays(h: &mut Harness) -> Result<(), String> {
    let leaf_page = "<script>setTimeout(() => { if (location.hash.length < 4) {\
        location.replace(location.pathname + '?' + Math.random() + location.hash + '#'); } }, 100);</script>";
    let port = page(format!(
        "{leaf_page}<script>if (window === top) document.write(\"<iframe src='/inner#a'></iframe>\");</script>"
    ))?;
    let other = serve("other")?;
    let file = serve_raw(
        "Content-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"x.bin\"",
        "x",
    )?;
    let view = h.view("trabajo", "about:blank")?;
    h.engine.world(view, &probe(Frames::Top));
    h.engine
        .navigate(view, &format!("http://localhost:{port}/#aaaa"));
    let first = ran(h, view)?.frame.id;
    for n in 0..20 {
        echoes(h, view, first, &format!("n{n}"))?;
    }
    h.engine
        .navigate(view, &format!("http://localhost:{file}/x.bin"));
    let Some((id, Request::Download { .. })) = next_request(h, view, WAIT) else {
        return Err("no download".to_owned());
    };
    echoes(h, view, first, "during a download")?;
    h.engine.answer(id, Answer::Deny);
    echoes(h, view, first, "after a download")?;
    h.engine
        .navigate(view, &format!("http://127.0.0.1:{other}/"));
    let second = ran(h, view)?;
    if second.frame.id == first || !second.frame.url.contains("127.0.0.1") {
        return Err(format!("the second document is {second:?}"));
    }
    if h.engine.world_send(view, first, Feature::Cookies, "late") {
        return Err("a text was taken for a document that is gone".to_owned());
    }
    echoes(h, view, second.frame.id, "hi")
}

/// A script turned on in a page that is already there runs in it; the DevTools
/// page domain keeps no dialog from Berilo; a renderer that died gets the
/// script again.
pub fn a_page_already_open_gets_the_script(h: &mut Harness) -> Result<(), String> {
    let port = serve("<title>open</title><script>onmessage = () => alert('x')</script>")?;
    let url = format!("http://localhost:{port}/");
    let view = h.view("trabajo", &url)?;
    title(h, view, "open", WAIT).ok_or("the page did not load")?;
    let asks = format!("{PROBE}setTimeout(() => window.postMessage('x', '*'), 500);")
        .replace("REPORT", Feature::Cookies.report())
        .replace("HEAR", Feature::Cookies.hear());
    h.engine
        .world(view, &Script::new(Feature::Cookies, Frames::Top, asks));
    ran(h, view)?;
    let Some((id, Request::Dialog { .. })) = next_request(h, view, WAIT) else {
        return Err("the dialog did not reach Berilo".to_owned());
    };
    h.engine.answer(id, Answer::Allow);
    h.engine.navigate(view, "chrome://crash");
    let crashed = h.spin(WAIT, |_, events| {
        events
            .iter()
            .any(|e| matches!(e, EngineEvent::Crashed { view: v } if *v == view))
    });
    if !crashed {
        return Err("the renderer did not crash".to_owned());
    }
    h.engine.navigate(view, &url);
    let again = Instant::now();
    ran(h, view).map_err(|e| format!("after the crash: {e}"))?;
    println!("  {} ms after the crash", again.elapsed().as_millis());
    Ok(())
}

fn platform(url: &str) -> bool {
    url.ends_with("/platform")
}

/// A frame of another site gets the script once it committed an address the
/// script names, and keeps none when it leaves it.
pub fn a_frame_gets_the_script_by_its_address(h: &mut Harness) -> Result<(), String> {
    let leaf = serve(
        "<script>if (location.pathname === '/platform') setTimeout(() => location.replace('/ad2'), 500);\
         setTimeout(() => top.postMessage(location.pathname, '*'), 300)</script>",
    )?;
    let port = page(format!(
        "<iframe src='http://127.0.0.1:{leaf}/ad'></iframe><iframe src='http://127.0.0.1:{leaf}/platform'></iframe>\
         <script>onmessage = (e) => {{ if (e.data === '/ad2') document.title = 'left'; }};</script>"
    ))?;
    let view = open(h, port, &probe(Frames::Inner(platform)))?;
    let mut all = said(h, view, WAIT, |all| all.len() >= 2);
    title(h, view, "left", WAIT).ok_or("the frame did not move on")?;
    all.extend(said(h, view, Duration::from_millis(300), |_| false));
    let mut inner = all.iter().filter(|s| !s.frame.top);
    match (inner.next(), inner.next()) {
        (Some(s), None) if s.text.ends_with("/platform") => Ok(()),
        _ => Err(format!("reported by {all:?}")),
    }
}

/// The reading script and the cookie notices' one, as Berilo runs them, in
/// one world over one channel.
pub fn the_real_scripts_share_the_world(h: &mut Harness) -> Result<(), String> {
    let text = "A paragraph of an article, long enough to count as one. ".repeat(8);
    let port = page(format!(
        "<!doctype html><title>Article</title><button id='onetrust-reject-all-handler' \
         onclick=\"document.title = 'rejected'; this.remove()\">Reject all</button><article><h1>Article</h1>{}</article>",
        format!("<p>{text}</p>").repeat(6)
    ))?;
    let (notices, reader) = (Feature::Cookies, Feature::Reader);
    let view = open(h, port, &berilo_consent::in_world())?;
    h.engine.world(
        view,
        &Script::new(
            reader,
            Frames::Top,
            berilo_reader::script(reader.report(), reader.hear()),
        ),
    );
    let has = |all: &[Said], f: Feature, t: &str| all.iter().any(|s| s.feature == f && s.text == t);
    let waits = said(h, view, WAIT, |all| {
        has(all, notices, berilo_consent::READY) && has(all, reader, "readable")
    });
    let waiting = waits.iter().find(|s| s.feature == notices);
    let go = waiting.is_some_and(|s| {
        h.engine
            .world_send(view, s.frame.id, notices, berilo_consent::GO)
    });
    if !go {
        return Err(format!("the notices' script does not wait: {waits:?}"));
    }
    let mut all = waits;
    all.extend(said(h, view, WAIT, |all| has(all, notices, "sent")));
    if !has(&all, notices, "sent") {
        return Err(format!("no rejection: {all:?}"));
    }
    title(h, view, "rejected", WAIT).ok_or("the button was not pressed")?;
    let Some(frame) = all.iter().find(|s| s.feature == reader).map(|s| s.frame.id) else {
        return Err(format!("the reader said nothing: {all:?}"));
    };
    let enter = berilo_reader::Command::Enter(berilo_reader::Appearance::default());
    for (command, word) in [(enter, "reading"), (berilo_reader::Command::Leave, "left")] {
        if !h
            .engine
            .world_send(view, frame, reader, &berilo_reader::text(command))
        {
            return Err(format!("{word}: not taken"));
        }
        let all = said(h, view, WAIT, |all| has(all, reader, word));
        if !has(&all, reader, word) {
            return Err(format!("{word}: {all:?}"));
        }
    }
    Ok(())
}
