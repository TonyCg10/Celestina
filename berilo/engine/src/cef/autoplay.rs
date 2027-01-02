//! "Never" autoplay (threat model 11): the block a document gets in its
//! renderer before any script of its own, and how each renderer learns the
//! setting. A renderer kept without a document while the setting changes
//! follows the old one for its next document, until that one's message.

use std::sync::atomic::{AtomicU64, Ordering};

use cef::*;

use super::bridge_cef::text;
use crate::policy::AutoplayPolicy;

/// Pauses what plays before the document had a gesture, and makes `play()`
/// refuse as Chromium's own policy does for sound.
const SCRIPT: &str = "(() => {\
    const idle = () => !(navigator.userActivation && navigator.userActivation.hasBeenActive);\
    const stop = (m) => { if (m instanceof HTMLMediaElement && idle()) m.pause(); };\
    for (const kind of ['play', 'playing']) document.addEventListener(kind, (e) => stop(e.target), true);\
    document.querySelectorAll('video,audio').forEach((m) => { if (!m.paused) stop(m); });\
    const play = HTMLMediaElement.prototype.play;\
    HTMLMediaElement.prototype.play = function () {\
      return idle() ? Promise.reject(new DOMException('play() needs a user gesture', 'NotAllowedError'))\
        : play.apply(this, arguments); };\
    })();";

/// The message, command line switch and `extra_info` key the setting rides in.
const NAME: &str = "berilo-autoplay";

/// Twice the number of changes, plus one under "never": the higher of two is
/// the newer. The browser process writes it; a renderer keeps the highest it
/// is told, since an `extra_info` is as old as its browser.
static HELD: AtomicU64 = AtomicU64::new(0);

/// Browser process: the setting changed.
pub(super) fn set(autoplay: AutoplayPolicy) {
    let never = u64::from(autoplay == AutoplayPolicy::Never);
    let changes = (HELD.load(Ordering::SeqCst) >> 1) + 1;
    HELD.store((changes << 1) | never, Ordering::SeqCst);
}

fn held() -> String {
    HELD.load(Ordering::SeqCst).to_string()
}

fn hold(value: &str) {
    if let Ok(value) = value.parse() {
        HELD.fetch_max(value, Ordering::SeqCst);
    }
}

fn never() -> bool {
    HELD.load(Ordering::SeqCst) & 1 == 1
}

/// Browser process: `info`, or a new one, with the setting for a new browser.
pub(super) fn extra_info(info: Option<DictionaryValue>) -> Option<DictionaryValue> {
    let info = info.or_else(dictionary_value_create)?;
    info.set_string(Some(&NAME.into()), Some(&held().as_str().into()));
    Some(info)
}

/// Browser process: the command line of a child about to start, so a renderer
/// born after a change has it even for a browser made before.
pub(super) fn child_launch(line: &CommandLine) {
    line.append_switch_with_value(Some(&NAME.into()), Some(&held().as_str().into()));
}

/// Browser process: tells the renderer of `frame`.
pub(super) fn tell(frame: &Frame) {
    let Some(mut message) = process_message_create(Some(&NAME.into())) else {
        return;
    };
    if let Some(list) = message.argument_list() {
        list.set_string(0, Some(&held().as_str().into()));
        frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
    }
}

/// Renderer: a browser was created in this process.
pub(super) fn browser_created(extra_info: Option<&DictionaryValue>) {
    if let Some(line) = command_line_get_global() {
        hold(&text(line.switch_value(Some(&NAME.into()))));
    }
    if let Some(info) = extra_info {
        hold(&text(info.string(Some(&NAME.into()))));
    }
}

/// Renderer: a document's context exists and none of its scripts has run.
pub(super) fn context_created(context: &V8Context) {
    if !never() {
        return;
    }
    let (mut retval, mut exception) = (None, None);
    let code: CefString = SCRIPT.into();
    context.eval(
        Some(&code),
        None,
        0,
        Some(&mut retval),
        Some(&mut exception),
    );
}

/// Renderer: the setting, sent for a document already there; `false` when the
/// message is another. The block runs again where it already ran, which does
/// no harm: a frame's first document can hand its context to the next one,
/// whose listeners only this run adds, and a document without scripts has no
/// context until it is asked to run one.
pub(super) fn received(frame: &Frame, message: &ProcessMessage) -> bool {
    if text(message.name()) != NAME {
        return false;
    }
    if let Some(list) = message.argument_list() {
        hold(&text(list.string(0)));
    }
    if never() {
        frame.execute_java_script(Some(&SCRIPT.into()), None, 0);
    }
    true
}
