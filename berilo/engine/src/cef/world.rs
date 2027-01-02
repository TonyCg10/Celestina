//! Berilo's isolated world over CEF (threat model 6.7): hands each view's DevTools messages to `berilo-world` and sends the calls it answers with. The only code that sends them.

use std::{
    collections::{HashMap, VecDeque},
    io::Read,
    sync::OnceLock,
    time::Instant,
};

use berilo_world::{Feature, FrameId, Pressed, Receiver, Script, Turn, Wire, World};
use cef::*;

use super::{capture as shot, state};
use crate::seam::EngineEvent;

/// One view's world, by browser id in the shared state.
pub struct Live {
    world: World,
    browser: Browser,
    /// Calls in the order they must go. DevTools can answer inside a send,
    /// and what that answer asks for goes after the rest.
    outbox: VecDeque<Wire>,
    sending: bool,
}

pub type Worlds = HashMap<i32, Live>;

/// The receiver's name for this run; `None` when the kernel gives no random
/// bytes, and then no view gets a world.
fn receiver() -> Option<Receiver> {
    static RECEIVER: OnceLock<Option<Receiver>> = OnceLock::new();
    RECEIVER
        .get_or_init(|| {
            let mut random = [0u8; 16];
            let read = std::fs::File::open("/dev/urandom")
                .and_then(|mut source| source.read_exact(&mut random));
            if read.is_err() {
                tracing::warn!("no random bytes: pages get no script of Berilo's world");
            }
            read.ok().map(|()| Receiver::new(random))
        })
        .clone()
}

/// Runs one step of a view's world and queues what was said and what to send.
/// `None` when the view has no world.
///
/// The calls go in a task of their own: a frame resumed inside the message
/// that told of it is not waiting yet, and then waits for ever.
fn step<R>(browser: i32, step: impl FnOnce(&mut World) -> (R, Turn)) -> Option<R> {
    let (result, send, measured, captured) = state::with(|s| {
        let live = s.worlds.get_mut(&browser)?;
        let (result, turn) = step(&mut live.world);
        live.outbox.extend(turn.calls);
        let send = !live.sending && !live.outbox.is_empty();
        live.sending |= send;
        if let Some(view) = s.views.get(&browser).map(|v| v.id) {
            s.events.extend(
                turn.said
                    .into_iter()
                    .map(|said| EngineEvent::World { view, said }),
            );
        }
        Some((result, send, turn.measured, turn.captured))
    })
    .flatten()?;
    // Both resize the view: not inside the message that brought them.
    if let Some(measured) = measured {
        state::post_ui(move || shot::measured(browser, measured));
    }
    if let Some(result) = captured {
        state::post_ui(move || shot::ended(browser, result));
    }
    if send {
        state::post_ui(move || empty_outbox(browser));
    }
    Some(result)
}

fn empty_outbox(browser: i32) {
    loop {
        // CEF is called with the state free: it may answer at once.
        let next = state::with(|s| {
            let live = s.worlds.get_mut(&browser)?;
            let Some(call) = live.outbox.pop_front() else {
                live.sending = false;
                return None;
            };
            Some((live.browser.host()?, call))
        })
        .flatten();
        let Some((host, call)) = next else { return };
        host.send_dev_tools_message(Some(call.as_bytes()));
    }
}

/// The view's world, made on first use; its browser id.
fn open(browser: &Browser) -> Option<i32> {
    let id = browser.identifier();
    let known = state::with(|s| s.worlds.contains_key(&id)).unwrap_or(true);
    if !known {
        let receiver = receiver()?;
        let live = Live {
            world: World::new(receiver),
            browser: browser.clone(),
            outbox: VecDeque::new(),
            sending: false,
        };
        state::with(|s| s.worlds.insert(id, live));
    }
    Some(id)
}

pub fn enable(browser: &Browser, script: Script) {
    if let Some(id) = open(browser) {
        step(id, |world| ((), world.enable(script)));
    }
}

/// The DevTools side of a shot; `false` when one is under way.
pub fn capture(browser: &Browser, height: u32, scale: f32) -> bool {
    let Some(id) = open(browser) else {
        return false;
    };
    step(id, |world| match world.capture(height, scale) {
        Some(turn) => (true, turn),
        None => (false, Turn::default()),
    })
    .unwrap_or(false)
}

pub fn shoot(browser: i32) {
    step(browser, |world| ((), world.shoot()));
}

pub fn cancel_capture(browser: i32) {
    step(browser, |world| (world.cancel_capture(), Turn::default()));
}

pub fn disable(browser: i32, feature: Feature) {
    step(browser, |world| ((), world.disable(feature)));
}

pub fn send(browser: i32, frame: FrameId, feature: Feature, text: &str) -> bool {
    step(browser, |world| world.send(frame, feature, text)).unwrap_or(false)
}

pub fn send_anew(browser: i32, frame: FrameId, feature: Feature, text: &str) -> bool {
    step(browser, |world| world.send_anew(frame, feature, text)).unwrap_or(false)
}

/// The person's press on Berilo's control, lent to the one call that floats a
/// video (6.13).
pub fn float(browser: i32, frame: FrameId) -> Pressed {
    step(browser, |world| world.float(frame)).unwrap_or(Pressed::Gone)
}

/// A navigation of the top frame was let through, before it starts.
pub fn leaving(browser: i32) {
    step(browser, |world| (world.leaving(), Turn::default()));
}

pub fn settled(browser: i32) {
    step(browser, |world| ((), world.settled()));
}

pub fn crashed(browser: i32) {
    step(browser, |world| ((), world.crashed()));
}

pub fn forget(browser: i32) {
    // Dropped with the state free: it may hold the last reference.
    drop(state::with(|s| s.worlds.remove(&browser)));
}

/// Takes one DevTools message; whether nobody else has a use for it.
pub fn received(browser: i32, message: &[u8]) -> bool {
    match state::with(|s| s.worlds.contains_key(&browser)) {
        Some(true) => {}
        Some(false) => return false,
        // Never lost, or an attached frame would stay paused.
        None => {
            let message = message.to_vec();
            state::post_ui(move || {
                received(browser, &message);
            });
            return false;
        }
    }
    let now = Instant::now();
    step(browser, |world| {
        let heard = world.received(message, now);
        (heard.ours, heard.turn)
    })
    .unwrap_or(false)
}
