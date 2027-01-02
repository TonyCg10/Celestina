//! The full-page screenshot (design 2 row 12, threat model 6.8): the view made as tall as the page with its tall frames kept off the screen and its input held, the shot, and everything back.

use std::{collections::HashMap, time::Duration};

use berilo_world::{CaptureError, Captured, Measured};
use cef::*;

use super::{state, world};
use crate::seam::{EngineEvent, InputEvent, ViewId, ViewSize};

/// After the view grows, for the page to lay out and load what came into it.
const SETTLE: Duration = Duration::from_millis(500);
/// A shot that has not ended by then never will.
const DEADLINE: Duration = Duration::from_secs(30);
/// The scroll goes back with the first frame of the view's size, or by then.
const SCROLL_BY: Duration = Duration::from_secs(1);

/// The one shot under way.
struct Shot {
    browser: Browser,
    id: i32,
    view: ViewId,
    serial: u64,
    /// Where the page was scrolled to, CSS pixels.
    scroll: (f64, f64),
    /// The view's height while it is enlarged, logical pixels.
    tall: Option<u32>,
}

/// A view that was enlarged, until a frame of its own size comes again.
struct Held {
    browser: Browser,
    /// Frames taller than this, in pixels, are the enlarged view's.
    most: u32,
    /// Still to be scrolled back there.
    scroll: Option<(f64, f64)>,
}

#[derive(Default)]
pub struct Captures {
    shot: Option<Shot>,
    held: HashMap<i32, Held>,
    serial: u64,
}

impl Captures {
    /// The height a view has in place of its own while it is shot.
    pub fn tall(&self, browser: i32) -> Option<u32> {
        self.shot.as_ref().filter(|s| s.id == browser)?.tall
    }

    fn running(&self, browser: i32) -> bool {
        self.shot.as_ref().is_some_and(|s| s.id == browser)
    }
}

/// The tallest frame a view of this size paints, in pixels.
fn own_height(size: ViewSize) -> u32 {
    // A float to integer cast saturates. Two pixels of rounding.
    ((size.height as f32 * size.scale).ceil() as u32).saturating_add(2)
}

/// Starts a shot of the view's page, unless one is under way, of any view.
pub fn start(browser: &Browser) -> Result<(), CaptureError> {
    let id = browser.identifier();
    let started = state::with(|s| {
        let view = s.views.get(&id).filter(|v| !v.devtools);
        let view = view.ok_or(CaptureError::Failed)?;
        if s.captures.shot.is_some() {
            return Err(CaptureError::Busy);
        }
        s.captures.serial += 1;
        s.captures.shot = Some(Shot {
            browser: browser.clone(),
            id,
            view: view.id,
            serial: s.captures.serial,
            scroll: (0.0, 0.0),
            tall: None,
        });
        Ok((s.captures.serial, view.size))
    });
    let (serial, size) = started.unwrap_or(Err(CaptureError::Failed))?;
    if !world::capture(browser, size.height, size.scale) {
        drop(state::with(|s| s.captures.shot.take()));
        return Err(CaptureError::Failed);
    }
    state::post_ui_after(DEADLINE, move || late(serial));
    Ok(())
}

/// The page is measured: grow the view and let it settle.
pub fn measured(browser: i32, measured: Measured) {
    let next = state::with(|s| {
        let size = s.views.get(&browser)?.size;
        let shot = s.captures.shot.as_mut().filter(|shot| shot.id == browser)?;
        shot.scroll = measured.scroll;
        let grows = measured.height > size.height;
        shot.tall = grows.then_some(measured.height);
        let (serial, host) = (shot.serial, shot.browser.host()?);
        let (page, scrolled) = (shot.browser.clone(), shot.scroll != (0.0, 0.0));
        if grows {
            let held = Held {
                browser: shot.browser.clone(),
                most: own_height(size),
                scroll: None,
            };
            s.captures.held.insert(browser, held);
        }
        Some((serial, grows.then_some((host, page, scrolled))))
    })
    .flatten();
    match next {
        // CEF is called with the state free: it asks the view's size at once.
        Some((serial, Some((host, page, scrolled)))) => {
            // The picture starts at the page's top: a page taller than the
            // cap would keep its scroll in the taller view.
            if scrolled {
                scroll_to(&page, (0.0, 0.0));
            }
            host.was_resized();
            state::post_ui_after(SETTLE, move || shoot(serial));
        }
        Some((serial, None)) => shoot(serial),
        None => {}
    }
}

fn shoot(serial: u64) {
    let shot = state::with(|s| {
        s.captures
            .shot
            .as_ref()
            .filter(|shot| shot.serial == serial)
            .map(|shot| shot.id)
    })
    .flatten();
    if let Some(browser) = shot {
        world::shoot(browser);
    }
}

fn late(serial: u64) {
    let shot = state::with(|s| {
        s.captures
            .shot
            .as_ref()
            .filter(|shot| shot.serial == serial)
            .map(|shot| shot.id)
    })
    .flatten();
    if let Some(browser) = shot {
        abort(browser, Some(CaptureError::Failed), true);
    }
}

/// DevTools answered: the view goes back and Berilo hears of it.
pub fn ended(browser: i32, result: Result<Captured, CaptureError>) {
    let Some(shot) = take(browser) else { return };
    let view = shot.view;
    restore(shot, true);
    state::with(|s| s.events.push(EngineEvent::Captured { view, result }));
}

/// Gives up the view's shot, if it has one. `why` `None`: Berilo asked, and
/// hears nothing more. `scroll`: the page is still the one that was shot.
pub fn abort(browser: i32, why: Option<CaptureError>, scroll: bool) {
    let Some(shot) = take(browser) else { return };
    world::cancel_capture(browser);
    let view = shot.view;
    restore(shot, scroll);
    if let Some(why) = why {
        let result = Err(why);
        state::with(|s| s.events.push(EngineEvent::Captured { view, result }));
    }
}

fn take(browser: i32) -> Option<Shot> {
    state::with(|s| {
        if !s.captures.running(browser) {
            return None;
        }
        s.captures.shot.take()
    })
    .flatten()
}

fn restore(shot: Shot, scroll: bool) {
    if shot.tall.is_none() {
        return;
    }
    let browser = shot.id;
    if scroll && shot.scroll != (0.0, 0.0) {
        state::with(|s| {
            if let Some(held) = s.captures.held.get_mut(&browser) {
                held.scroll = Some(shot.scroll);
            }
        });
        state::post_ui_after(SCROLL_BY, move || scroll_back(browser));
    }
    if let Some(host) = shot.browser.host() {
        host.was_resized();
        host.invalidate(PaintElementType::VIEW);
    }
}

fn scroll_back(browser: i32) {
    let due = state::with(|s| {
        let held = s.captures.held.get_mut(&browser)?;
        Some((held.browser.clone(), held.scroll.take()?))
    })
    .flatten();
    if let Some((browser, to)) = due {
        scroll_to(&browser, to);
    }
}

/// A fixed line with two numbers of DevTools' in it. A page that replaced
/// `scrollTo` only misleads its own picture.
fn scroll_to(browser: &Browser, (x, y): (f64, f64)) {
    if let Some(frame) = browser.main_frame() {
        let line = format!("window.scrollTo({{left:{x},top:{y},behavior:'instant'}})");
        frame.execute_java_script(Some(&line.as_str().into()), None, 0);
    }
}

/// Whether a page frame of `height` pixels stays off the screen, which keeps
/// the last one: every frame while a view that grew is shot, then any still
/// as tall as it was, and the first of its own size when the page is still to
/// be scrolled back.
pub fn holds_frame(browser: i32, height: u32) -> bool {
    let (drop, scroll) = state::with(|s| {
        let running = s.captures.running(browser);
        let Some(held) = s.captures.held.get(&browser) else {
            return (false, false);
        };
        if running || height > held.most {
            return (true, false);
        }
        if held.scroll.is_some() {
            return (true, true);
        }
        s.captures.held.remove(&browser);
        (false, false)
    })
    .unwrap_or((false, false));
    if scroll {
        state::post_ui(move || scroll_back(browser));
    }
    drop
}

/// The person resized a view: what is held is measured against the new size.
pub fn resized(browser: i32, size: ViewSize) {
    state::with(|s| {
        if let Some(held) = s.captures.held.get_mut(&browser) {
            held.most = own_height(size);
        }
    });
}

/// Whether the event waits: nothing new reaches a page that is being shot.
/// Releases pass, so no button or key stays down.
pub fn holds_input(browser: i32, event: &InputEvent) -> bool {
    let new = match event {
        InputEvent::PointerMove { .. } | InputEvent::Wheel { .. } => true,
        InputEvent::PointerButton { pressed, .. } | InputEvent::Key { pressed, .. } => *pressed,
        _ => false,
    };
    new && running(browser)
}

pub fn running(browser: i32) -> bool {
    state::with(|s| s.captures.running(browser)).unwrap_or(false)
}

/// The view is closing.
pub fn forget(browser: i32) {
    let gone = state::with(|s| {
        let shot = s
            .captures
            .running(browser)
            .then(|| s.captures.shot.take())
            .flatten();
        (shot, s.captures.held.remove(&browser))
    });
    // Dropped with the state free: they may hold the last references.
    drop(gone);
}
