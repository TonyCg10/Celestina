//! Harness cases of the full-page screenshot (design 2 row 12): a page far taller than its off-screen view comes whole and painted up to the height cap, no tall frame is kept for the screen, and the view, its scroll and its input come back. The harness paints on the CPU: the GPU path is not seen here.

use std::time::{Duration, Instant};

use berilo_engine::{
    world::{CaptureError, Captured, HEIGHT_MAX},
    Engine, EngineEvent, InputEvent, ViewId, ViewSize,
};

use super::{serve, Harness, SIZE};

const WAIT: Duration = Duration::from_secs(40);
/// Each band of the page has a colour of its own, so a piece painted twice or
/// not at all is seen.
const BAND: u32 = 500;
/// The band the page is scrolled to before the shot.
const AT: u32 = 4;

fn colour(band: u32) -> [u8; 3] {
    let step = (band * 6 % 256) as u8;
    [step, 255 - step, 60 + (band % 3) as u8 * 60]
}

/// A page of `bands`, after `head`, that says its scroll, its view's height
/// and what input reached it.
fn page(bands: u32, head: &str) -> Result<u16, String> {
    let mut html = format!(
        "<!doctype html><body style=\"margin:0\">\
         <script>let keys=0;addEventListener('keydown',()=>keys++,true);\
         setInterval(()=>{{document.title='s '+Math.round(scrollY)+' '+innerHeight+' '+keys}},30)</script>{head}"
    );
    for band in 0..bands {
        let [r, g, b] = colour(band);
        let id = if band == AT { " id=\"at\"" } else { "" };
        html.push_str(&format!(
            "<div{id} style=\"height:{BAND}px;background:rgb({r},{g},{b})\"></div>"
        ));
    }
    serve(Box::leak(html.into_boxed_str()))
}

/// What the page says now, after `wait`.
fn says(h: &mut Harness, view: ViewId, wait: Duration) -> String {
    h.spin(wait, |_, _| false);
    h.titles.get(&view).cloned().unwrap_or_default()
}

fn loaded(h: &mut Harness, port: u16, scale: f32) -> Result<ViewId, String> {
    let view = h.view("trabajo", "about:blank")?;
    h.engine.resize(view, ViewSize { scale, ..SIZE });
    h.engine
        .navigate(view, &format!("http://localhost:{port}/#at"));
    let end = Instant::now() + WAIT;
    while !says(h, view, Duration::from_millis(100)).starts_with("s ") {
        if Instant::now() > end {
            return Err("the page did not load".to_owned());
        }
    }
    h.spin(Duration::from_millis(500), |_, _| false);
    Ok(view)
}

type Shot = Result<Captured, CaptureError>;

fn start(h: &mut Harness, view: ViewId) -> Result<(), String> {
    let started = h.engine.capture(view);
    started.map_err(|why| format!("no shot started: {why:?}"))
}

/// Waits for the shot to end; also the tallest frame kept for the screen
/// while it ran.
fn ended(h: &mut Harness, view: ViewId, limit: Duration) -> (Option<Shot>, u32) {
    let (mut result, mut tallest) = (None, 0);
    h.spin(limit, |engine, events| {
        if let Some((_, (_, height))) = engine.take_cpu_frame(view, false) {
            tallest = tallest.max(height);
        }
        result = events.iter().find_map(|e| match e {
            EngineEvent::Captured { view: v, result } if *v == view => Some(result.clone()),
            _ => None,
        });
        result.is_some()
    });
    (result, tallest)
}

/// The picture's size and whether every band is where and what it should be,
/// `band` picture pixels tall.
fn check(shot: &Captured, band: f64) -> Result<(u32, u32), String> {
    let text = shot.base64().ok_or("the answer holds no picture")?;
    let bytes = berilo_print::decode_base64(text, 64 << 20).ok_or("not base64")?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
        .read_info()
        .map_err(|e| e.to_string())?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("too large")?];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    let channels = info.color_type.samples();
    let mut wrong = Vec::new();
    let mut seen_bands = 0;
    for n in 0.. {
        let y = ((f64::from(n) + 0.5) * band) as u32;
        if y >= info.height {
            break;
        }
        seen_bands += 1;
        let start = y as usize * info.line_size + (info.width / 2) as usize * channels;
        let seen = pixels.get(start..start + 3);
        if seen != Some(&colour(n)[..]) {
            wrong.push((y, seen.map(<[u8]>::to_vec), colour(n)));
        }
    }
    println!(
        "    {}x{} px of {}, {} bytes of PNG, {} of {seen_bands} bands wrong",
        info.width,
        info.height,
        shot.full,
        bytes.len(),
        wrong.len()
    );
    if wrong.is_empty() {
        Ok((info.width, info.height))
    } else {
        Err(format!(
            "not painted as the page (row, seen, page): {wrong:?}"
        ))
    }
}

/// The frame on the screen: its height and its middle pixel.
fn screen(h: &mut Harness, view: ViewId) -> Option<(u32, [u8; 3])> {
    let mut last = None;
    h.spin(Duration::from_millis(600), |engine, _| {
        if let Some(frame) = engine.take_cpu_frame(view, false) {
            last = Some(frame);
        }
        false
    });
    let (rgba, (width, height)) = last?;
    let at = ((height / 2 * width + width / 2) * 4) as usize;
    Some((height, rgba.get(at..at + 3)?.try_into().ok()?))
}

fn whole(h: &mut Harness, bands: u32, scale: f32, zoom: u32) -> Result<(), String> {
    let port = page(bands, "")?;
    let session = h
        .engine
        .data_session(&h.root.join("trabajo"))
        .map_err(|e| e.to_string())?;
    let own = [("localhost".to_owned(), zoom)].into();
    h.engine.set_zooms(&session, &own);
    let view = loaded(h, port, scale)?;
    let before = says(h, view, Duration::from_millis(200));
    // The screen's frame is asked again so that there is one to compare.
    h.engine.take_cpu_frame(view, false);
    println!("  {bands} bands, scale {scale}, zoom {zoom}: {before}");
    start(h, view)?;
    if h.engine.capture(view) != Err(CaptureError::Busy) {
        return Err("a second shot started, or was not said to be one".to_owned());
    }
    let (result, tallest) = ended(h, view, WAIT);
    let shot = result
        .ok_or("no shot came")?
        .map_err(|e| format!("the shot failed: {e:?}"))?;
    let px = f64::from(scale) * f64::from(zoom) / 100.0;
    let (width, height) = check(&shot, f64::from(BAND) * px)?;
    let page = (f64::from(bands * BAND) * px).round() as u32;
    let most = (f64::from(HEIGHT_MAX) / f64::from(scale)).floor();
    let want = page.min((most * f64::from(scale)).round() as u32);
    let view_px = (f64::from(SIZE.height) * f64::from(scale)).round() as u32;
    if height != want || shot.height != height || shot.full != page {
        return Err(format!(
            "{width}x{height}, reported {} of {}; wanted {want} of {page}",
            shot.height, shot.full
        ));
    }
    if tallest > view_px + 2 {
        return Err(format!("a frame {tallest} px tall reached the screen"));
    }
    let after = says(h, view, Duration::from_millis(1500));
    if after != before {
        return Err(format!("the page says {after:?}, before it {before:?}"));
    }
    // Something new to paint, from where the page is now.
    h.engine.set_hidden(view, true);
    h.engine.set_hidden(view, false);
    match screen(h, view) {
        Some((tall, seen)) if tall <= view_px + 2 && seen == colour(AT) => {}
        None => println!("    no frame after the shot"),
        Some(other) => return Err(format!("the screen shows {other:?}")),
    }
    h.engine.close(view);
    h.engine.set_zooms(&session, &Default::default());
    Ok(())
}

pub fn a_tall_page_is_captured_whole(h: &mut Harness) -> Result<(), String> {
    // Below and above the cap at both scales, and a zoomed page.
    for (bands, scale, zoom) in [
        (24, 1.0, 100),
        (41, 1.0, 100),
        (16, 1.5, 100),
        (30, 1.5, 100),
        (16, 1.0, 150),
    ] {
        whole(h, bands, scale, zoom)?;
    }
    // A page that fits: no resize, the view as it is.
    let port = serve("<!doctype html><title>s</title><body style=\"background:#123456\">")?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    h.spin(Duration::from_secs(1), |_, _| false);
    start(h, view)?;
    let shot = ended(h, view, WAIT).0.ok_or("no shot of a short page")?;
    let shot = shot.map_err(|e| format!("the short page: {e:?}"))?;
    if (shot.height, shot.full) != (SIZE.height, SIZE.height) {
        return Err(format!("a short page: {shot:?}"));
    }
    h.engine.close(view);
    // A part as tall as the view grows with the view: said to be cut.
    let port = page(6, "<div style=\"height:100vh;background:#000\"></div>")?;
    let view = loaded(h, port, 1.0)?;
    start(h, view)?;
    let shot = ended(h, view, WAIT).0.ok_or("no shot")?;
    let shot = shot.map_err(|e| format!("the vh page: {e:?}"))?;
    println!("    a 100vh part: {} of {} px", shot.height, shot.full);
    h.engine.close(view);
    Ok(())
}

pub fn a_shot_given_up_leaves_the_view_as_it_was(h: &mut Harness) -> Result<(), String> {
    let port = page(24, "")?;
    let view = loaded(h, port, 1.0)?;
    let before = says(h, view, Duration::from_millis(200));
    let grown = |h: &mut Harness| says(h, view, Duration::from_millis(250));
    let key = InputEvent::Key {
        keysym: 0x61,
        native: 38,
        text: Some("a".to_owned()),
        mods: Default::default(),
        pressed: true,
        repeat: false,
    };
    // Input waits while it is shot; a resize ends it.
    start(h, view)?;
    let during = grown(h);
    h.engine.send(view, InputEvent::Focus(true));
    h.engine.send(view, key.clone());
    let typed = grown(h);
    let wider = ViewSize { width: 400, ..SIZE };
    h.engine.resize(view, wider);
    // The resize was the app's own call: its event waits in the engine.
    let first = ended(h, view, Duration::from_secs(2)).0;
    let after = says(h, view, Duration::from_millis(800));
    println!("  before {before}, shot {during}, typed {typed}, resized {after}");
    if !during.ends_with(" 12000 0") || !typed.ends_with(" 12000 0") {
        return Err("the view did not grow, or a key reached it".to_owned());
    }
    if first != Some(Err(CaptureError::Interrupted)) || after != before {
        return Err(format!("resized: {first:?}, {after:?}"));
    }
    h.engine.send(view, key);
    if !says(h, view, Duration::from_millis(400)).ends_with(" 1") {
        return Err("input did not come back".to_owned());
    }
    let before = says(h, view, Duration::from_millis(200));
    for (what, want) in [
        ("cancel", None),
        ("hide", Some(Err(CaptureError::Interrupted))),
        ("navigate", Some(Err(CaptureError::Interrupted))),
    ] {
        start(h, view)?;
        grown(h);
        match what {
            "cancel" => h.engine.cancel_capture(view),
            "hide" => {
                h.engine.set_hidden(view, true);
                h.engine.set_hidden(view, false);
            }
            _ => h
                .engine
                .navigate(view, &format!("http://localhost:{port}/#at")),
        }
        let result = ended(h, view, Duration::from_secs(2)).0;
        let after = says(h, view, Duration::from_millis(1500));
        println!("  {what}: {result:?}, page {after}");
        if result != want {
            return Err(format!("{what}: {result:?}"));
        }
        if what != "navigate" && after != before {
            return Err(format!(
                "{what}: the page says {after:?}, before {before:?}"
            ));
        }
    }
    h.engine.close(view);
    Ok(())
}

/// A page that closes itself as the shot resizes it leaves no shot behind: the
/// next one starts at once.
pub fn a_page_that_closes_itself_ends_its_shot(h: &mut Harness) -> Result<(), String> {
    let other = loaded(h, page(6, "")?, 1.0)?;
    let port = page(
        24,
        "<script>addEventListener('resize',()=>close())</script>",
    )?;
    // The first entry of its history: a script may close only such a page.
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let up = h.spin(WAIT, |_, events| {
        let said = |e: &EngineEvent| matches!(e, EngineEvent::Title { view: v, title } if *v == view && title.starts_with("s "));
        events.iter().any(said)
    });
    if !up {
        return Err("the page did not load".to_owned());
    }
    start(h, view)?;
    let closed = h.spin(Duration::from_secs(5), |_, events| {
        let gone = |e: &EngineEvent| matches!(e, EngineEvent::Closed { view: v } if *v == view);
        events.iter().any(gone)
    });
    if !closed {
        return Err("the page did not close itself".to_owned());
    }
    start(h, other)?;
    let shot = ended(h, other, WAIT).0.ok_or("no shot came")?;
    h.engine.close(other);
    shot.map(|_| ())
        .map_err(|e| format!("the next shot: {e:?}"))
}
