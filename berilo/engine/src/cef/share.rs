//! Screen-share frames into a page (threat model 6.4): raw RGBA in shared
//! memory, one frame in flight per view, so a lagging renderer drops frames
//! instead of queueing them. The renderer's ack comes from its own code,
//! never the page's.

use std::{cell::RefCell, collections::HashSet};

use cef::*;

use super::bridge_cef;

pub const FRAME: &str = "berilo-share-frame";
pub const ACK: &str = "berilo-share-ack";
/// Width and height, little-endian `u32`s, before the pixels.
const HEADER: usize = 8;
pub const MAX_WIDTH: u32 = 1920;
pub const MAX_HEIGHT: u32 = 1080;

thread_local! {
    /// Browser process: views with a frame the renderer has not taken yet.
    static IN_FLIGHT: RefCell<HashSet<i32>> = RefCell::new(HashSet::new());
}

/// Browser process: sends one frame to `frame_id` of `browser`. False when
/// the last frame is still in flight (this one is dropped), the size is out
/// of bounds or the frame is gone.
pub fn send(browser: &Browser, frame_id: &str, width: u32, height: u32, rgba: &[u8]) -> bool {
    let id = browser.identifier();
    if IN_FLIGHT.with(|f| f.borrow().contains(&id)) {
        return false;
    }
    let pixels = (width as usize) * (height as usize) * 4;
    if width == 0 || height == 0 || width > MAX_WIDTH || height > MAX_HEIGHT || rgba.len() != pixels
    {
        return false;
    }
    let Some(frame) = browser.frame_by_identifier(Some(&frame_id.into())) else {
        return false;
    };
    let Some(builder) = shared_process_message_builder_create(Some(&FRAME.into()), HEADER + pixels)
    else {
        return false;
    };
    let memory = builder.memory().cast::<u8>();
    if builder.is_valid() == 0 || memory.is_null() || builder.size() < HEADER + pixels {
        return false;
    }
    // SAFETY: the builder owns `size()` writable bytes at `memory` until
    // `build`, checked above to hold the header and the pixels; nothing else
    // aliases them on this thread.
    let region = unsafe { std::slice::from_raw_parts_mut(memory, HEADER + pixels) };
    region[..4].copy_from_slice(&width.to_le_bytes());
    region[4..HEADER].copy_from_slice(&height.to_le_bytes());
    region[HEADER..].copy_from_slice(rgba);
    let Some(mut message) = builder.build() else {
        return false;
    };
    frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
    IN_FLIGHT.with(|f| f.borrow_mut().insert(id));
    true
}

/// Browser process: the share of `browser` ended; nothing stays in flight.
pub fn ended(browser_id: i32) {
    IN_FLIGHT.with(|f| f.borrow_mut().remove(&browser_id));
}

/// Browser process: the renderer took a frame.
pub fn acked(browser: &Browser, message: &ProcessMessage) -> bool {
    if CefString::from(&message.name()).to_string() != ACK {
        return false;
    }
    ended(browser.identifier());
    true
}

/// Renderer: a frame for this frame's script, then the ack.
pub fn deliver(frame: &Frame, message: &ProcessMessage) -> bool {
    if CefString::from(&message.name()).to_string() != FRAME {
        return false;
    }
    let _ = take(frame, message);
    if let Some(mut ack) = process_message_create(Some(&ACK.into())) {
        frame.send_process_message(ProcessId::BROWSER, Some(&mut ack));
    }
    true
}

fn take(frame: &Frame, message: &ProcessMessage) -> Option<()> {
    let region = message.shared_memory_region()?;
    let memory = region.memory().cast::<u8>();
    if region.is_valid() == 0 || memory.is_null() || region.size() < HEADER {
        return None;
    }
    // SAFETY: the region maps `size()` readable bytes at `memory` while the
    // message lives, which outlasts this call.
    let bytes = unsafe { std::slice::from_raw_parts(memory, region.size()) };
    let width = u32::from_le_bytes(bytes[..4].try_into().ok()?);
    let height = u32::from_le_bytes(bytes[4..HEADER].try_into().ok()?);
    let pixels = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if width > MAX_WIDTH || height > MAX_HEIGHT || bytes.len() < HEADER + pixels {
        return None;
    }
    bridge_cef::deliver_frame(frame, width, height, &bytes[HEADER..HEADER + pixels]);
    Some(())
}
