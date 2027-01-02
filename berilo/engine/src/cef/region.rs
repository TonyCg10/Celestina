//! Process messages that carry their bytes in shared memory: screen-share frames, and the engine and models of the
//! translator. Written once before sending, read while the message lives.

use cef::*;

/// Browser process: a message `name` holding `parts` one after another;
/// `None` when CEF gives no memory for it.
pub(super) fn message(name: &str, parts: &[&[u8]]) -> Option<ProcessMessage> {
    let len = parts.iter().map(|part| part.len()).sum::<usize>();
    let builder = shared_process_message_builder_create(Some(&name.into()), len)?;
    let memory = builder.memory().cast::<u8>();
    if builder.is_valid() == 0 || memory.is_null() || builder.size() < len {
        return None;
    }
    // SAFETY: the builder owns `size()` writable bytes at `memory` until
    // `build`, checked above to hold `len`; nothing else aliases them on this
    // thread.
    let mut rest = unsafe { std::slice::from_raw_parts_mut(memory, len) };
    for part in parts {
        let (here, after) = rest.split_at_mut_checked(part.len())?;
        here.copy_from_slice(part);
        rest = after;
    }
    builder.build()
}

/// Renderer: `f` on what the message holds; `None` when it has no shared
/// memory.
pub(super) fn read<R>(message: &ProcessMessage, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    let region = message.shared_memory_region()?;
    let memory = region.memory().cast::<u8>();
    if region.is_valid() == 0 || memory.is_null() {
        return None;
    }
    // SAFETY: the region maps `size()` readable bytes at `memory` while the
    // message lives, which outlasts this call.
    Some(f(unsafe {
        std::slice::from_raw_parts(memory, region.size())
    }))
}
