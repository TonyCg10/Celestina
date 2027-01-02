//! Screen-share frames into a page (threat model 6.4): raw RGBA in shared
//! memory, one frame in flight per view, so a lagging renderer drops frames
//! instead of queueing them. The renderer's ack comes from its own code,
//! never the page's.

use std::{cell::RefCell, collections::HashSet};

use cef::*;

use super::{bridge_cef, region};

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
    let (width, height) = (width.to_le_bytes(), height.to_le_bytes());
    let Some(mut message) = region::message(FRAME, &[&width, &height, rgba]) else {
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
    region::read(message, |bytes| {
        let (size, pixels) = bytes.split_at_checked(HEADER)?;
        let width = u32::from_le_bytes(size[..4].try_into().ok()?);
        let height = u32::from_le_bytes(size[4..].try_into().ok()?);
        let len = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if width > MAX_WIDTH || height > MAX_HEIGHT {
            return None;
        }
        bridge_cef::deliver_frame(frame, width, height, pixels.get(..len)?);
        Some(())
    })?
}
