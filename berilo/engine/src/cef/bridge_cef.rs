//! The bridge's transport (threat model 6.1): in the renderer, one native
//! function handed to the page script's closure (no global name) that
//! forwards typed arguments as a process message; in the browser process,
//! the message attributed to the `CefFrame` CEF names, parsed and flood
//! guarded. Berilo's messages back go to the script's receiver.

use std::{cell::RefCell, collections::HashMap};

use cef::*;

use super::{
    page_rules::{self, PageScript},
    page_script, state,
};
use crate::{
    bridge::{self, Arg, FrameRef},
    seam::EngineEvent,
};

pub const MESSAGE: &str = "berilo-bridge";
/// Sent by the renderer's own code (never the page) once a frame's receiver
/// exists, so Berilo's `config` finds it.
pub const READY: &str = "berilo-ready";
/// Arguments after the kind, at most.
const MAX_ARGS: usize = 6;

thread_local! {
    /// Renderer: each frame's context and the script's receiver.
    static RECEIVERS: RefCell<HashMap<String, (V8Context, V8Value)>> = RefCell::new(HashMap::new());
}

pub(super) fn text(value: CefStringUserfree) -> String {
    CefString::from(&value).to_string()
}

wrap_v8_handler! {
    pub struct Send;

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let Some(arguments) = arguments else { return 1 };
            if arguments.is_empty() || arguments.len() > MAX_ARGS + 1 {
                return 1;
            }
            let Some(frame) = v8_context_get_current_context().and_then(|c| c.frame()) else { return 1 };
            let Some(mut message) = process_message_create(Some(&MESSAGE.into())) else { return 1 };
            let Some(list) = message.argument_list() else { return 1 };
            if list.set_size(arguments.len()) == 0 {
                return 1;
            }
            for (i, value) in arguments.iter().enumerate() {
                let Some(value) = value else { return 1 };
                if !forward(&list, i, value) {
                    return 1;
                }
            }
            frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
            1
        }
    }
}

/// Copies one V8 argument into the message, within the caps; `false` drops
/// the whole message.
fn forward(list: &ListValue, i: usize, value: &V8Value) -> bool {
    if value.is_string() != 0 {
        let s = zeroize::Zeroizing::new(text(value.string_value()));
        if s.len() > bridge::MAX_TEXT {
            return false;
        }
        list.set_string(i, Some(&s.as_str().into())) != 0
    } else if value.is_bool() != 0 {
        list.set_bool(i, value.bool_value()) != 0
    } else if value.is_int() != 0 || value.is_double() != 0 {
        list.set_double(i, value.double_value()) != 0
    } else if value.is_array_buffer() != 0 {
        let len = value.array_buffer_byte_length();
        let data = value.array_buffer_data();
        if len > bridge::MAX_PNG || data.is_null() {
            return false;
        }
        // SAFETY: V8 owns `len` readable bytes at `data` while this call runs
        // on the renderer thread; they are copied before it returns.
        let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) };
        let Some(mut binary) = binary_value_create(Some(bytes)) else {
            return false;
        };
        list.set_binary(i, Some(&mut binary)) != 0
    } else {
        false
    }
}

/// Renderer: runs the page script with the native function and keeps its
/// receiver for the frame. The ready message carries what the page engine
/// decided for the frame.
pub fn context_created(frame: &Frame, context: &mut V8Context, decided: PageScript) {
    if text(frame.url()).starts_with("devtools://") {
        return;
    }
    let code: CefString = page_script::BRIDGE.into();
    let mut retval = None;
    let mut exception = None;
    if context.eval(
        Some(&code),
        None,
        0,
        Some(&mut retval),
        Some(&mut exception),
    ) == 0
    {
        return;
    }
    let Some(script) = retval.filter(|f| f.is_function() != 0) else {
        return;
    };
    let mut handler = Send::new();
    let Some(native) = v8_value_create_function(Some(&"send".into()), Some(&mut handler)) else {
        return;
    };
    let Some(receiver) =
        script.execute_function_with_context(Some(context), None, Some(&[Some(native)]))
    else {
        return;
    };
    if receiver.is_function() == 0 {
        return;
    }
    let id = text(frame.identifier());
    let context = context.clone();
    RECEIVERS.with(|r| r.borrow_mut().insert(id, (context, receiver)));
    if let Some(mut ready) = process_message_create(Some(&READY.into())) {
        if let Some(list) = ready.argument_list() {
            list.set_int(0, decided.code());
            let held = page_rules::rules_held().to_string();
            list.set_string(1, Some(&held.as_str().into()));
        }
        frame.send_process_message(ProcessId::BROWSER, Some(&mut ready));
    }
}

/// Renderer: one screen-share frame for this frame's script, as
/// `receive("share-frame", buffer, width, height)`.
pub fn deliver_frame(frame: &Frame, width: u32, height: u32, pixels: &[u8]) {
    let id = text(frame.identifier());
    let target = RECEIVERS.with(|r| r.borrow().get(&id).map(|(c, f)| (c.clone(), f.clone())));
    let Some((mut context, receiver)) = target else {
        return;
    };
    // V8 makes an ArrayBuffer only inside an entered context.
    if context.enter() == 0 {
        return;
    }
    // The copy is V8's; the pointer is only read.
    let buffer = v8_value_create_array_buffer_with_copy(pixels.as_ptr().cast_mut(), pixels.len());
    let _ = context.exit();
    let Some(buffer) = buffer else { return };
    let args = [
        v8_value_create_string(Some(&"share-frame".into())),
        Some(buffer),
        v8_value_create_int(width as i32),
        v8_value_create_int(height as i32),
    ];
    let _ = receiver.execute_function_with_context(Some(&mut context), None, Some(&args));
}

pub fn context_released(frame: &Frame) {
    let id = text(frame.identifier());
    RECEIVERS.with(|r| r.borrow_mut().remove(&id));
}

/// Renderer: Berilo's message to this frame's script (kind, payload).
pub fn deliver(frame: &Frame, message: &ProcessMessage) -> bool {
    if text(message.name()) != MESSAGE {
        return false;
    }
    let Some(list) = message.argument_list() else {
        return true;
    };
    if list.size() != 2 {
        return true;
    }
    let kind = text(list.string(0));
    let payload = text(list.string(1));
    let id = text(frame.identifier());
    let target = RECEIVERS.with(|r| r.borrow().get(&id).map(|(c, f)| (c.clone(), f.clone())));
    let Some((mut context, receiver)) = target else {
        return true;
    };
    let args = [
        v8_value_create_string(Some(&kind.as_str().into())),
        v8_value_create_string(Some(&payload.as_str().into())),
    ];
    let _ = receiver.execute_function_with_context(Some(&mut context), None, Some(&args));
    true
}

/// Browser process: a page message, attributed to `frame`.
pub fn received(browser: &Browser, frame: &Frame, message: &ProcessMessage) -> bool {
    let name = text(message.name());
    if name != MESSAGE && name != READY {
        return false;
    }
    let browser_id = browser.identifier();
    let from = FrameRef {
        id: text(frame.identifier()),
        url: text(frame.url()),
        main: frame.is_main() != 0,
    };
    if state::with(|s| s.views.get(&browser_id).is_some_and(|v| v.devtools)).unwrap_or(true) {
        return true;
    }
    if name == READY {
        let (decided, held) = message.argument_list().map_or((0, 0), |l| {
            (l.int(0), text(l.string(1)).parse().unwrap_or(0))
        });
        page_rules::check(browser, frame, PageScript::from_code(decided), held);
        state::with(|s| {
            let Some(view) = s.views.get(&browser_id).map(|v| v.id) else {
                return;
            };
            s.events.push(EngineEvent::FrameReady { view, frame: from });
        });
        return true;
    }
    let Some(list) = message.argument_list() else {
        return true;
    };
    let size = list.size();
    if size == 0 || size > MAX_ARGS + 1 || list.get_type(0) != ValueType::STRING {
        state::with(|s| s.bridge_dropped += 1);
        return true;
    }
    if state::with(|s| s.flood.muted(browser_id, &from.id)).unwrap_or(true) {
        return true;
    }
    let kind = text(list.string(0));
    let mut bytes = kind.len();
    let mut args = Vec::with_capacity(size - 1);
    for i in 1..size {
        let arg = match list.get_type(i) {
            t if t == ValueType::STRING => {
                let s = text(list.string(i));
                bytes = bytes.saturating_add(s.len());
                Arg::Str(s.into())
            }
            t if t == ValueType::BOOL => Arg::Bool(list.bool(i) != 0),
            t if t == ValueType::DOUBLE => Arg::Num(list.double(i)),
            t if t == ValueType::INT => Arg::Num(f64::from(list.int(i))),
            t if t == ValueType::BINARY => {
                let Some(binary) = list.binary(i) else {
                    return true;
                };
                let mut data = vec![0u8; binary.size().min(bridge::MAX_PNG + 1)];
                let n = binary.data(Some(&mut data), 0);
                data.truncate(n);
                bytes = bytes.saturating_add(n);
                Arg::Bytes(data)
            }
            _ => {
                state::with(|s| s.bridge_dropped += 1);
                return true;
            }
        };
        args.push(arg);
    }
    let admitted = state::with(|s| {
        s.flood
            .admit(browser_id, &from, bytes, std::time::Instant::now())
    })
    .unwrap_or(false);
    if !admitted {
        return true;
    }
    let Some(parsed) = bridge::parse(&kind, args) else {
        state::with(|s| s.bridge_dropped += 1);
        return true;
    };
    state::with(|s| {
        let Some(view) = s.views.get(&browser_id).map(|v| v.id) else {
            return;
        };
        s.events.push(EngineEvent::Bridge {
            view,
            frame: from,
            message: parsed,
        });
    });
    true
}

/// Browser process: sends `kind` with `payload` to one frame's script; the
/// focused frame when `frame_id` is `None` (6.3: a paste goes where the
/// caret is), else the main frame.
pub fn send(browser: &Browser, frame_id: Option<&str>, kind: &str, payload: &str) {
    let frame = match frame_id {
        Some(id) => browser.frame_by_identifier(Some(&id.into())),
        // The gallery lists the top document alone, and only that one floats
        // a window.
        None if matches!(kind, "gallery-find" | "float-do") => browser.main_frame(),
        None => browser.focused_frame().or_else(|| browser.main_frame()),
    };
    let Some(frame) = frame else { return };
    let Some(mut message) = process_message_create(Some(&MESSAGE.into())) else {
        return;
    };
    let Some(list) = message.argument_list() else {
        return;
    };
    list.set_size(2);
    list.set_string(0, Some(&kind.into()));
    list.set_string(1, Some(&payload.into()));
    frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
}
