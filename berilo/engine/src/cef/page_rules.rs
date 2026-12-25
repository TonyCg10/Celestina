//! Scriptlets at document start (threat model 5.7): the rules ride in each
//! browser's `extra_info`, the renderer builds its page engine from them and
//! runs a frame's script before the page's own; the shield's off sites
//! follow, and a renderer with older rules or a wrong shield is corrected.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use cef::*;

use super::bridge_cef::text;

const RULES_KEY: &str = "berilo-page-rules";
const OFF_KEY: &str = "berilo-shield-off";
const GENERATION_KEY: &str = "berilo-shield-generation";
const RULES_GENERATION_KEY: &str = "berilo-rules-generation";
/// Newer rules to a renderer whose browser was made before them.
const RULES: &str = "berilo-page-rules-update";
/// The rules update's third argument when the main frame may reload.
const RELOAD_IF_RAN: &str = "reload";
/// Berilo's shield sites to a renderer, one per line.
pub const SHIELD: &str = "berilo-shield";
/// The renderer's answer once it holds them: the view may reload.
const SHIELD_APPLIED: &str = "berilo-shield-applied";
/// Rules handed to one browser at most; a longer text is cut at a line.
pub const MAX_RULES_BYTES: usize = 4 * 1024 * 1024;
/// The same correction is sent to a view at most this often.
const HEAL_EVERY: Duration = Duration::from_secs(10);

/// What a frame's renderer did with the page engine, reported with the
/// frame's ready message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageScript {
    /// No rule for this frame.
    Nothing,
    /// The script ran.
    Ran,
    /// A rule matched, the shield was off for the site.
    Skipped,
}

impl PageScript {
    pub(crate) fn code(self) -> i32 {
        match self {
            Self::Nothing => 0,
            Self::Ran => 1,
            Self::Skipped => 2,
        }
    }

    pub(crate) fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Ran,
            2 => Self::Skipped,
            _ => Self::Nothing,
        }
    }
}

/// The renderer's page engine (set in every process before
/// `run_subprocess`).
pub trait PageScripts: Send + Sync {
    /// The rules a browser came with.
    fn load(&self, rules: &str);
    fn set_off(&self, off: &[String]);
    /// The script for a frame at `url` whose top frame is at `top` (empty
    /// when this process cannot see it), and what was decided. The shield
    /// goes by the top's site, or the frame's when the top is unseen.
    fn script(&self, url: &str, top: &str) -> (PageScript, Option<String>);
}

/// The browser process's side: the current rules and shield.
pub trait PageSource: Send + Sync {
    /// The rules and a number that grows whenever they are replaced.
    fn rules(&self) -> (u64, Arc<str>);
    /// The off sites and a number that grows with every change.
    fn shield(&self) -> (u64, Vec<String>);
    fn is_off(&self, top: &str) -> bool;
}

static SCRIPTS: OnceLock<Box<dyn PageScripts>> = OnceLock::new();
static SOURCE: OnceLock<Arc<dyn PageSource>> = OnceLock::new();
/// Browser process: a frame's last correction.
#[derive(Clone, Copy)]
struct Healed {
    at: Instant,
    rules: u64,
    shield: u64,
}

/// Keyed by browser and frame identifier.
static HEALED: OnceLock<Mutex<HashMap<(i32, String), Healed>>> = OnceLock::new();
/// Renderer: one more than the shield and rules generations it holds (0:
/// none yet). CEF announces the browser again on every navigation, with the
/// `extra_info` of its creation: an older copy never replaces a newer one.
static HELD: AtomicU64 = AtomicU64::new(0);
static RULES_HELD: AtomicU64 = AtomicU64::new(0);

pub fn set_page_scripts(scripts: Box<dyn PageScripts>) {
    let _ = SCRIPTS.set(scripts);
}

pub(crate) fn set_page_source(source: Arc<dyn PageSource>) {
    let _ = SOURCE.set(source);
}

fn capped(rules: &str) -> &str {
    if rules.len() <= MAX_RULES_BYTES {
        return rules;
    }
    let mut end = MAX_RULES_BYTES;
    while !rules.is_char_boundary(end) {
        end -= 1;
    }
    rules[..end].rfind('\n').map_or("", |cut| &rules[..cut])
}

/// Browser process: the `extra_info` of a new browser.
pub(crate) fn extra_info() -> Option<DictionaryValue> {
    let source = SOURCE.get()?;
    let info = dictionary_value_create()?;
    let (rules_generation, rules) = source.rules();
    let (generation, off) = source.shield();
    for (key, value) in [
        (RULES_KEY, capped(&rules)),
        (RULES_GENERATION_KEY, &rules_generation.to_string()),
        (OFF_KEY, &off.join("\n")),
        (GENERATION_KEY, &generation.to_string()),
    ] {
        info.set_string(Some(&key.into()), Some(&value.into()));
    }
    Some(info)
}

fn lines(joined: &str) -> Vec<String> {
    joined
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Renderer: whether `generation` is at least the newest `held` saw, which
/// it then becomes.
fn newer(held: &AtomicU64, generation: &str) -> bool {
    let Ok(generation) = generation.parse::<u64>() else {
        return false;
    };
    let next = generation.saturating_add(1);
    held.fetch_max(next, Ordering::SeqCst) <= next
}

/// Renderer: one more than the rules generation held, for the ready message.
pub(crate) fn rules_held() -> u64 {
    RULES_HELD.load(Ordering::SeqCst)
}

/// Renderer: a browser was created in this process.
pub(crate) fn browser_created(extra_info: Option<&DictionaryValue>) {
    let (Some(scripts), Some(info)) = (SCRIPTS.get(), extra_info) else {
        return;
    };
    let get = |key: &str| text(info.string(Some(&key.into())));
    if newer(&RULES_HELD, &get(RULES_GENERATION_KEY)) {
        scripts.load(&get(RULES_KEY));
    }
    if newer(&HELD, &get(GENERATION_KEY)) {
        scripts.set_off(&lines(&get(OFF_KEY)));
    }
}

fn applied(frame: &Frame) {
    if let Some(mut applied) = process_message_create(Some(&SHIELD_APPLIED.into())) {
        frame.send_process_message(ProcessId::BROWSER, Some(&mut applied));
    }
}

/// Renderer: Berilo's shield sites or newer rules; `false` when the message
/// is another. The answer lets the browser reload only once they are held,
/// since a reload and this message do not travel in order. New rules reload
/// only a main frame they now give a script; a subframe runs it at once.
pub(crate) fn received(frame: &Frame, message: &ProcessMessage) -> bool {
    let name = text(message.name());
    if name != SHIELD && name != RULES {
        return false;
    }
    let (Some(scripts), Some(list)) = (SCRIPTS.get(), message.argument_list()) else {
        return true;
    };
    if name == SHIELD {
        if newer(&HELD, &text(list.string(1))) {
            scripts.set_off(&lines(&text(list.string(0))));
            applied(frame);
        }
    } else if newer(&RULES_HELD, &text(list.string(1))) {
        scripts.load(&text(list.string(0)));
        match decide(frame) {
            (PageScript::Ran, _) if frame.is_main() != 0 => {
                if text(list.string(2)) == RELOAD_IF_RAN {
                    applied(frame);
                }
            }
            // A subframe's renderer is new on every load (CEF hands it the
            // browser's old rules again): its script runs now, late.
            (PageScript::Ran, Some(script)) => {
                if let Some(mut context) = frame.v8_context() {
                    run(&mut context, &script);
                }
            }
            _ => {}
        }
    }
    true
}

/// Browser process: the renderer holds the shield; the view reloads.
pub(crate) fn shield_applied(browser: &Browser, message: &ProcessMessage) -> bool {
    if text(message.name()) != SHIELD_APPLIED {
        return false;
    }
    browser.reload();
    true
}

/// Renderer: the decision for `frame`, made before its context runs anything.
pub(crate) fn decide(frame: &Frame) -> (PageScript, Option<String>) {
    let Some(scripts) = SCRIPTS.get() else {
        return (PageScript::Nothing, None);
    };
    let url = text(frame.url());
    let top = frame
        .browser()
        .and_then(|b| b.main_frame())
        .map(|m| text(m.url()))
        .unwrap_or_default();
    scripts.script(&url, &top)
}

/// Renderer: runs the frame's script in its main world.
pub(crate) fn run(context: &mut V8Context, script: &str) {
    let code = format!("(function () {{ const scriptletGlobals = {{}};\n{script}\n}})();");
    let code: CefString = code.as_str().into();
    let mut retval = None;
    let mut exception = None;
    context.eval(
        Some(&code),
        None,
        0,
        Some(&mut retval),
        Some(&mut exception),
    );
}

fn send(frame: &Frame, name: &str, first: &str, generation: u64, third: &str) {
    let Some(mut message) = process_message_create(Some(&name.into())) else {
        return;
    };
    let Some(list) = message.argument_list() else {
        return;
    };
    let generation = generation.to_string();
    if list.set_string(0, Some(&first.into())) == 0
        || list.set_string(1, Some(&generation.as_str().into())) == 0
        || list.set_string(2, Some(&third.into())) == 0
    {
        return;
    }
    frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
}

/// Browser process: a frame said what its renderer decided and which rules
/// it holds. Rules older than the current ones (its browser was made before
/// the lists loaded, and CEF hands every new renderer of that browser the
/// creation's copy) are replaced in any frame; a main frame they now give a
/// script reloads. A main frame's decision the shield contradicts (the
/// renderer was made before a toggle) sends the shield and reloads the view;
/// other frames' renderers may not see the top. Each frame gets a new
/// generation at once, a repeat at most every 10 s.
pub(crate) fn check(browser: &Browser, frame: &Frame, decided: PageScript, rules_held: u64) {
    let Some(source) = SOURCE.get() else { return };
    let main = frame.is_main() != 0;
    let (rules_generation, rules) = source.rules();
    let stale = rules_held <= rules_generation;
    let top = text(frame.url());
    let wrong = main
        && match decided {
            PageScript::Ran => source.is_off(&top),
            PageScript::Skipped => !source.is_off(&top),
            PageScript::Nothing => false,
        };
    if !stale && !wrong {
        return;
    }
    let (generation, off) = source.shield();
    let key = (browser.identifier(), text(frame.identifier()));
    let now = Instant::now();
    let Ok(mut healed) = HEALED.get_or_init(|| Mutex::new(HashMap::new())).lock() else {
        return;
    };
    let sent = Healed {
        at: now,
        rules: rules_generation,
        shield: generation,
    };
    if healed.get(&key).is_some_and(|h| {
        (h.rules, h.shield) == (sent.rules, sent.shield) && now.duration_since(h.at) < HEAL_EVERY
    }) {
        return;
    }
    healed.insert(key, sent);
    drop(healed);
    if stale {
        // With the shield following, its answer alone reloads the view.
        let reload = if wrong { "" } else { RELOAD_IF_RAN };
        send(frame, RULES, capped(&rules), rules_generation, reload);
    }
    if wrong {
        send(frame, SHIELD, &off.join("\n"), generation, "");
    }
}

/// Browser process: a closed browser's heal time is dropped.
pub(crate) fn forget(browser: i32) {
    if let Some(Ok(mut healed)) = HEALED.get().map(Mutex::lock) {
        healed.retain(|(id, _), _| *id != browser);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_cut_at_a_line() {
        let rules = "a.example##+js(x)\n".repeat(MAX_RULES_BYTES / 18 + 10);
        let cut = capped(&rules);
        assert!(cut.len() <= MAX_RULES_BYTES);
        assert!(cut.ends_with("##+js(x)"));
        assert_eq!(capped("b##+js(y)"), "b##+js(y)");
    }

    #[test]
    fn decision_codes_round_trip() {
        for d in [PageScript::Nothing, PageScript::Ran, PageScript::Skipped] {
            assert_eq!(PageScript::from_code(d.code()), d);
        }
        assert_eq!(PageScript::from_code(9), PageScript::Nothing);
    }
}
