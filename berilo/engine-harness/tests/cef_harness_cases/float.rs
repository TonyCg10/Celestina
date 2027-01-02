//! Harness cases of Berilo's own request to float a video (threat model 6.13): the gesture lent to its isolated world opens the window and moves the video there and back, a frame of another site fills the view, and a word without the gesture does nothing.

use std::time::Duration;

use berilo_engine::{
    world::{float_script, Feature, FrameId, Pressed, Said},
    Engine, EngineEvent, Request, ViewId, ViewSize,
};

use super::{click_at, fullscreen_event, next_request, serve, title, world::page, Harness, SIZE};

const WAIT: Duration = Duration::from_secs(8);
/// The middle of the button that brings the video back: in a box of 200 by
/// 112 the icon, the words and the button fill 28 + 12 + one line + 12 + 28.
const BRING_Y: f32 = 91.0;
const SMALL: ViewSize = ViewSize {
    width: 480,
    height: 270,
    scale: 1.0,
};

/// Records two seconds of a moving canvas and plays them from a `blob:`. The
/// page then tells where its video is and what it does: whose document, time,
/// its box against the window, and whether a gesture is left for the page.
const PLAYER: &str = "<!doctype html><body style='margin:0;background:#345'><video id=v muted loop style='width:200px'></video><script>\
    const c = document.createElement('canvas'); c.width = 320; c.height = 180;\
    const g = c.getContext('2d'); let n = 0;\
    const draw = setInterval(() => { g.fillStyle = `hsl(${n++ * 9} 90% 50%)`; g.fillRect(0, 0, 320, 180); }, 30);\
    const r = new MediaRecorder(c.captureStream(30), {mimeType: 'video/webm;codecs=vp8'}); const parts = [];\
    r.ondataavailable = (e) => parts.push(e.data);\
    r.onstop = () => { clearInterval(draw); v.src = URL.createObjectURL(new Blob(parts)); v.play(); };\
    r.start(); setTimeout(() => r.stop(), 2000);\
    let seen = 0; let moved = 0; let last = 0;\
    const v = document.getElementById('v');\
    let used = false;\
    setInterval(() => {\
      if (v.currentTime !== last) moved++; last = v.currentTime;\
      if (navigator.userActivation.isActive) used = true;\
      const home = v.ownerDocument === document;\
      const w = v.ownerDocument.defaultView; const b = v.getBoundingClientRect();\
      const full = w && b.width === w.innerWidth && b.height === w.innerHeight;\
      const text = `${home ? 'home' : 'away'}:${v.isConnected}:${v.paused}:${full}:${w && w.innerWidth}x${w && w.innerHeight}:left=${used}:moved=${moved}`;\
      if (top === window) document.title = text; else top.postMessage(text, '*');\
    }, 50);</script>";

fn open(h: &mut Harness, url: &str) -> Result<ViewId, String> {
    let view = h.view("trabajo", "about:blank")?;
    h.engine.world(view, &float_script("held", "bring"));
    h.engine.navigate(view, url);
    Ok(view)
}

/// The document whose script says a video plays.
fn plays(h: &mut Harness, view: ViewId) -> Result<FrameId, String> {
    let mut last: Option<Said> = None;
    h.spin(WAIT, |_, events| {
        last = events.iter().rev().find_map(|e| match e {
            EngineEvent::World { view: v, said } if *v == view => Some(said.clone()),
            _ => None,
        });
        last.as_ref().is_some_and(|s| s.text == "playing")
    });
    match last {
        Some(s) if s.text == "playing" && s.feature == Feature::Float => Ok(s.frame.id),
        other => Err(format!(
            "no video was told of: {other:?}, the page says {:?}",
            h.titles.get(&view)
        )),
    }
}

/// The press reaches the document, which says its video floats before what
/// `wanted` finds comes: Berilo lets nothing in without that word.
fn press(
    h: &mut Harness,
    view: ViewId,
    frame: FrameId,
    wanted: fn(&EngineEvent) -> bool,
) -> Result<(), String> {
    let sent = h.engine.world_float(view, frame);
    if sent != Pressed::Sent {
        return Err(format!("the press was not taken: {sent:?}"));
    }
    let mut order = Vec::new();
    h.spin(WAIT, |_, events| {
        let told = |e: &EngineEvent| match e {
            EngineEvent::World { said, .. } => said.frame.id == frame && said.text == "floats",
            _ => false,
        };
        let of = events.iter().filter(|e| told(e) || wanted(e));
        order = of.map(told).collect();
        order.contains(&false)
    });
    if order == [true, false] {
        Ok(())
    } else {
        Err(format!("the word and then the video: {order:?}"))
    }
}

fn floats(event: &EngineEvent) -> bool {
    matches!(
        event,
        EngineEvent::Request {
            request: Request::Float,
            ..
        }
    )
}

fn fills(event: &EngineEvent) -> bool {
    matches!(event, EngineEvent::Fullscreen { on: true, .. })
}

/// The page's word once it starts with `prefix` and its video moved on.
fn state(h: &mut Harness, view: ViewId, prefix: &str) -> Result<String, String> {
    h.titles.remove(&view);
    let first = title(h, view, prefix, WAIT)
        .ok_or_else(|| format!("not {prefix}: {:?}", h.titles.get(&view)))?;
    h.titles.remove(&view);
    h.spin(Duration::from_millis(500), |_, _| false);
    let then = title(h, view, prefix, WAIT).ok_or("it did not last")?;
    let moved = |t: &str| -> u32 {
        let after = t.split("moved=").nth(1).unwrap_or_default();
        after
            .split(':')
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    };
    println!("  {then}");
    if moved(&then) > moved(&first) {
        Ok(then)
    } else {
        Err(format!("the video stands still: {first} then {then}"))
    }
}

pub fn the_persons_press_floats_the_video(h: &mut Harness) -> Result<(), String> {
    let port = serve(PLAYER)?;
    let view = open(h, &format!("http://localhost:{port}/"))?;
    let frame = plays(h, view)?;
    // The word alone, as any other feature's text goes: no gesture, no window.
    if !h.engine.world_send(view, frame, Feature::Float, "go") {
        return Err("the word was not taken".to_owned());
    }
    if let Some(got) = next_request(h, view, Duration::from_millis(800)) {
        return Err(format!("without the press: {got:?}"));
    }
    press(h, view, frame, floats)?;
    let small = h.engine.take_float(view).ok_or("no window to take")?;
    h.engine.resize(small, SMALL);
    let away = state(h, view, "away:true:false:true:480x270")?;
    if !away.contains(":left=false:") {
        return Err(format!("the page got the gesture: {away}"));
    }
    let drawn = h.engine.frames(small).0;
    h.spin(Duration::from_secs(1), |_, _| false);
    let drawn = h.engine.frames(small).0 - drawn;
    println!("  {drawn} frames in a second");
    if drawn < 5 {
        return Err(format!("the window drew {drawn} frames in a second"));
    }
    h.engine.close(small);
    state(h, view, "home:true:false:false")?;
    // Again, and back with the button where the video was.
    press(h, view, frame, floats)?;
    h.engine
        .take_float(view)
        .ok_or("no second window to take")?;
    state(h, view, "away:true:false")?;
    click_at(h, view, 100.0, BRING_Y);
    state(h, view, "home:true:false:false")?;
    Ok(())
}

/// The frame's video fills the view at the floating window's size: what the
/// view draws is then the video alone.
pub fn a_cross_site_video_fills_the_small_view(h: &mut Harness) -> Result<(), String> {
    let inner = serve(PLAYER)?;
    let port = page(format!(
        "<body style='margin:0;height:3000px'><p>outside<iframe allow='fullscreen; autoplay' src='http://127.0.0.1:{inner}/' \
         style='width:280px;height:160px'></iframe><script>onmessage = (e) => {{ document.title = e.data + (navigator.userActivation.isActive ? ':lent' : ''); }};</script>"
    ))?;
    let view = open(h, &format!("http://localhost:{port}/"))?;
    let frame = plays(h, view)?;
    press(h, view, frame, fills)?;
    h.engine.resize(view, SMALL);
    let full = state(h, view, "home:true:false:true:480x270")?;
    let drawn = h.engine.frames(view).0;
    h.spin(Duration::from_secs(1), |_, _| false);
    let drawn = h.engine.frames(view).0 - drawn;
    println!("  {full}; {drawn} frames in a second");
    // `:lent`, the page above seeing the press for an instant, is allowed (6.13).
    if !full.contains(":left=false:") {
        return Err(format!("a page got the gesture: {full}"));
    }
    h.engine.exit_fullscreen(view);
    if !fullscreen_event(h, view, false) {
        return Err("it stayed full".to_owned());
    }
    h.engine.resize(view, SIZE);
    state(h, view, "home:true:false:false")?;
    if drawn < 5 {
        return Err(format!("the view drew {drawn} frames in a second"));
    }
    Ok(())
}

/// Hides the video.
const HIDES: &str = "v.style.display = 'none'";
/// Makes the video one that cannot fill the view.
const POPS: &str = "v.popover = 'manual'; v.showPopover()";
/// And the page's own root too.
const POPS_ALL: &str = "v.style.display = 'none'; document.documentElement.popover = 'manual'; document.documentElement.showPopover()";

/// [`PLAYER`], which after a second does `act`, without a media event, and
/// from then on tries for a window or a full screen of its own.
fn losing(act: &str) -> String {
    PLAYER
        .replace(
            "const home =",
            &format!("if (moved > 20 && !lost) {{ lost = true; {act}; }} const home ="),
        )
        .replace(
            "let used = false;",
            "let used = false; let own = false; let lost = false; const tries = () => {\
               if (navigator.userActivation.isActive) used = true;\
               const asked = top === window ? documentPictureInPicture.requestWindow() : document.body.requestFullscreen();\
               asked.then(() => { own = true; }, () => {}); };\
             setInterval(() => { if (lost) tries(); }, 5);",
        )
        .replace(":moved=", ":own=${own}:moved=")
}

/// The press finds no video: the document says so, and neither it nor the
/// page around it has a gesture left to use.
fn nothing_to_float(h: &mut Harness, view: ViewId) -> Result<(), String> {
    let frame = plays(h, view)?;
    let idle = h.spin(WAIT, |_, events| {
        events
            .iter()
            .any(|e| matches!(e, EngineEvent::World { said, .. } if said.text == "idle"))
    });
    if !idle {
        return Err("a video that cannot float is still offered".to_owned());
    }
    let sent = h.engine.world_float(view, frame);
    if sent != Pressed::Sent {
        return Err(format!("the press was not taken: {sent:?}"));
    }
    let (mut words, mut asked, mut read) = (Vec::new(), 0, 0);
    h.spin(Duration::from_secs(3), |engine, events| {
        for event in &events[read..] {
            match event {
                EngineEvent::World { said, .. } => words.push(said.text.clone()),
                EngineEvent::Fullscreen { on: true, .. } => asked += 1,
                e if floats(e) => asked += 1,
                _ => {}
            }
        }
        read = events.len();
        // As the window does after each round.
        engine.close_unclaimed_popups();
        false
    });
    h.titles.remove(&view);
    let after = title(h, view, "home:", WAIT).ok_or("the page is silent")?;
    println!("  {after}; {words:?}; {asked} asked");
    if words != ["idle"] {
        return Err(format!("it says {words:?}"));
    }
    // `:lent`, the page above seeing the press for an instant, is allowed (6.13).
    if !after.contains(":left=false:own=false:") {
        return Err(format!("the page got the gesture: {after}"));
    }
    // The script's own, which spent it.
    if asked != 1 {
        return Err(format!("{asked} windows or full screens were asked for"));
    }
    Ok(())
}

pub fn a_press_without_a_video_leaves_no_gesture(h: &mut Harness) -> Result<(), String> {
    let port = page(losing(HIDES))?;
    let view = open(h, &format!("http://localhost:{port}/"))?;
    nothing_to_float(h, view)?;
    h.engine.close(view);
    for act in [HIDES, POPS, POPS_ALL] {
        in_a_frame(h, act).map_err(|e| format!("{act}: {e}"))?;
    }
    Ok(())
}

fn in_a_frame(h: &mut Harness, act: &str) -> Result<(), String> {
    let inner = page(losing(act))?;
    let port = page(format!(
        "<body style='margin:0'><iframe allow='fullscreen; autoplay' src='http://127.0.0.1:{inner}/' \
         style='width:280px;height:160px'></iframe><script>let lent = '';\
         setInterval(() => {{ if (navigator.userActivation.isActive) lent = ':lent'; }}, 5);\
         onmessage = (e) => {{ document.title = e.data + lent; }};</script>"
    ))?;
    let view = open(h, &format!("http://localhost:{port}/"))?;
    // Closed on failure too: its page asks every 5 ms and would go on.
    let found = nothing_to_float(h, view);
    h.engine.close(view);
    found
}

/// The site's own button, with the person's click on the page: the window is
/// made and can be taken. Without a click the page gets none.
pub fn a_sites_own_button_floats_after_a_click(h: &mut Harness) -> Result<(), String> {
    let port = serve(
        "<body style='margin:0'><button style='width:200px;height:100px'>float</button><script>\
         const ask = () => documentPictureInPicture.requestWindow().then(() => document.title = 'got', () => document.title = 'refused');\
         document.querySelector('button').onclick = ask; ask();</script>",
    )?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "refused", WAIT).ok_or("a window without a click")?;
    click_at(h, view, 100.0, 50.0);
    let Some((_, Request::Float)) = next_request(h, view, WAIT) else {
        return Err("no floating window".to_owned());
    };
    h.engine.take_float(view).ok_or("no window to take")?;
    title(h, view, "got", WAIT).ok_or("the page did not get it")?;
    Ok(())
}
