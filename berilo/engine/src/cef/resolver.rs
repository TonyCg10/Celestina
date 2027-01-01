//! The image resolver (BER-29): a hidden view of Berilo's own that runs Image Max URL over one address and
//! answers with the addresses of larger pictures. Its request context reaches no network.

use std::time::{Duration, Instant};

use cef::*;

use super::{
    bridge_cef::text,
    confined::{self, to_browser, to_renderer, Life, Role, Stage, OPEN_WITHIN},
    state, CefEngine,
};
use crate::seam::{EngineEvent, RESOLVED_MAX, RESOLVE_URL_MAX};

/// Image Max URL, never edited (Apache-2.0, `LICENSE.txt` beside it). The
/// renderer is this same binary, so the text never crosses a process.
const RULES: &str = include_str!("../../../zoom/third-party/maxurl/userscript_smaller.user.js");

/// Runs [`RULES`] as the module it exports itself as outside a browser: with
/// `window` or `document` in sight it would act as a userscript instead. The
/// other names hidden are hygiene; what keeps it off the network is
/// its view's confinement (`confined`).
const BEFORE_RULES: &str = r#"(function () {
  const module = { exports: {} };
  const bytes = (s) => String.fromCharCode(...new TextEncoder().encode(s));
  const plain = (s) => { try { return atob(s.replace(/-/g, "+").replace(/_/g, "/").replace(/[^A-Za-z0-9+/]/g, "")); } catch (e) { return ""; } };
  const Buffer = { from: (s, kind) => ({ toString: () => kind === "base64" ? plain(String(s)) : btoa(bytes(String(s))) }) };
  const quiet = () => {};
  const console = { log: quiet, warn: quiet, error: quiet, debug: quiet, info: quiet, trace: quiet };
  (function (module, Buffer, console, window, self, document, navigator, location, chrome, require,
             Image, XMLHttpRequest, fetch, WebSocket) {
"#;

/// Returns the function [`ask`] calls with the address and the native answer.
const AFTER_RULES: &str = r#"
  }).call(undefined, module, Buffer, console);
  const rules = module.exports;
  if (typeof rules !== "function") return null;
  return (url, done) => {
    let told = false;
    const tell = (found) => {
      if (told) return;
      told = true;
      const urls = [];
      for (const one of Array.isArray(found) ? found : [found]) {
        if (!one || one.bad || one.fake || one.is_pagelink || one.video || (one.media_info && one.media_info.type !== "image")) continue;
        for (const u of Array.isArray(one.url) ? one.url : [one.url]) {
          if (typeof u === "string" && u !== url && !urls.includes(u)) urls.push(u);
        }
      }
      done(...urls.slice(0, 16));
    };
    try {
      rules(url, { fill_object: true, allow_thirdparty: false, allow_thirdparty_code: false,
        allow_thirdparty_libs: false, do_request: null, cb: tell });
    } catch (e) { tell([]); }
  };
})()"#;

/// How long the view may take to answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// Questions waiting at once; one more is answered with nothing.
const ASKED_MAX: usize = 32;

const ASK: &str = "berilo-resolver-ask";
const ANSWER: &str = "berilo-resolver-answer";

struct Asked {
    id: u32,
    url: String,
    deadline: Instant,
    sent: bool,
}

/// The resolver as the handlers see it, in the shared state.
#[derive(Default)]
pub struct Resolver {
    next: u32,
    pub(super) life: Life,
    asked: Vec<Asked>,
}

// Browser process.

impl CefEngine {
    pub(super) fn resolve_url(&mut self, url: &str) -> u32 {
        let id = state::with(|s| {
            let r = &mut s.resolver;
            // 1 to `i32::MAX`: it crosses to the renderer as a CEF int.
            r.next = r.next % 0x7fff_ffff + 1;
            let id = r.next;
            if url.len() > RESOLVE_URL_MAX || r.asked.len() >= ASKED_MAX {
                let urls = Vec::new();
                s.events.push(EngineEvent::Resolved { id, urls });
            } else {
                r.asked.push(Asked {
                    id,
                    url: url.to_owned(),
                    deadline: Instant::now() + OPEN_WITHIN,
                    sent: false,
                });
            }
            id
        })
        .unwrap_or(0);
        self.resolver_step();
        id
    }

    /// Moves the resolver on: opens its view at the first question, sends the
    /// waiting ones, and closes a view that died or went silent, which
    /// answers everything asked with nothing. The next question opens another.
    pub(super) fn resolver_step(&mut self) {
        let now = Instant::now();
        let (waiting, lost) = state::with(|s| {
            let r = &s.resolver;
            let late = r.asked.iter().any(|a| a.deadline <= now);
            (!r.asked.is_empty(), r.life.stage == Stage::Gone || late)
        })
        .unwrap_or_default();
        if lost || self.sandbox.failed.is_some() {
            self.close_resolver();
            return;
        }
        if !waiting || !self.sandbox_proven() {
            return;
        }
        let held = self.resolver.take();
        self.resolver = self.confine(held, Role::Rules);
        match self.resolver.as_ref().map(confined::View::frame) {
            Some(Some(frame)) => send_waiting(&frame, now),
            Some(None) => {}
            None => {
                tracing::warn!("the image resolver did not open");
                self.close_resolver();
            }
        }
    }

    pub(super) fn close_resolver(&mut self) {
        if let Some(view) = self.resolver.take() {
            view.close();
        }
        state::with(|s| {
            s.resolver.life.end();
            for asked in std::mem::take(&mut s.resolver.asked) {
                s.events.push(EngineEvent::Resolved {
                    id: asked.id,
                    urls: Vec::new(),
                });
            }
        });
    }

    /// Runs `code` in the resolver's page, as a rule gone wrong would.
    #[cfg(feature = "harness")]
    pub fn resolver_script_for_harness(&mut self, code: &str) -> bool {
        self.resolver.as_ref().is_some_and(|view| view.run(code))
    }

    /// Requests of the confined views refused so far, and what reading the
    /// rules took in the resolver's renderer.
    #[cfg(feature = "harness")]
    pub fn resolver_facts_for_harness(&self) -> (u64, Option<Duration>) {
        let loaded = state::with(|s| s.resolver.life.loaded_in).flatten();
        (confined::refused(), loaded)
    }
}

fn send_waiting(frame: &Frame, now: Instant) {
    let waiting: Vec<(u32, String)> = state::with(|s| {
        if s.resolver.life.stage != Stage::Ready {
            return Vec::new();
        }
        let unsent = s.resolver.asked.iter_mut().filter(|a| !a.sent);
        unsent
            .map(|asked| {
                asked.sent = true;
                asked.deadline = now + ANSWER_WITHIN;
                (asked.id, asked.url.clone())
            })
            .collect()
    })
    .unwrap_or_default();
    for (id, url) in waiting {
        to_renderer(frame, ASK, |list| {
            list.set_int(0, i32::try_from(id).unwrap_or(0));
            list.set_string(1, Some(&url.as_str().into()));
        });
    }
}

/// What the resolver's renderer says beside its opening.
pub(super) fn heard(run: u32, name: &str, list: &ListValue) {
    if name != ANSWER {
        return;
    }
    let id = u32::try_from(list.int(0)).unwrap_or(0);
    let urls = (1..list.size().min(RESOLVED_MAX + 1))
        .filter(|&i| list.get_type(i) == ValueType::STRING)
        .map(|i| text(list.string(i)))
        .filter(|url| !url.is_empty() && url.len() <= RESOLVE_URL_MAX)
        .collect();
    state::with(|s| {
        let asked = &mut s.resolver.asked;
        let found = asked.iter().position(|a| a.sent && a.id == id);
        if let Some(at) = found.filter(|_| s.resolver.life.run == run) {
            s.resolver.asked.remove(at);
            s.events.push(EngineEvent::Resolved { id, urls });
        }
    });
}

// Renderer.

/// The rules as the script of the view.
pub(super) fn script() -> String {
    [BEFORE_RULES, RULES, AFTER_RULES].concat()
}

/// Calls the rules with the address as a V8 string, never as source.
pub(super) fn asked(name: &str, list: &ListValue) -> Option<()> {
    if name != ASK {
        return None;
    }
    let (id, url) = (list.int(0), text(list.string(1)));
    confined::call(|| {
        [
            v8_value_create_string(Some(&url.as_str().into())),
            v8_value_create_function(Some(&"done".into()), Some(&mut Done::new(id))),
        ]
    })
}

wrap_v8_handler! {
    struct Done {
        id: i32,
    }

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let Some(frame) = v8_context_get_current_context().and_then(|c| c.frame()) else { return 1 };
            let found = arguments.unwrap_or_default().iter().flatten().filter(|v| v.is_string() != 0);
            to_browser(&frame, ANSWER, |list| {
                list.set_int(0, self.id);
                for (i, url) in found.take(RESOLVED_MAX).enumerate() {
                    list.set_string(i + 1, Some(&text(url.string_value()).as_str().into()));
                }
            });
            1
        }
    }
}
