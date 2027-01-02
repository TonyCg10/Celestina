//! The translator (BER-32, threat model 6.15): a hidden view of Berilo's own that runs Firefox's translation engine over
//! the blocks of a page's text. It reaches no network: engine and models come to it as messages in shared memory.

use std::time::{Duration, Instant};

use berilo_translate::{queue::Queue, translator, Batch, BatchId, Kind, Model, Route, Told};
use cef::*;

use super::{
    bridge_cef::text,
    confined::{self, to_browser, to_renderer, Life, Role, Stage, OPEN_WITHIN},
    region, state, CefEngine,
};
use crate::seam::{EngineEvent, ModelFiles};

/// The view's script: the function takes what it is to do, a value, whether a
/// text is HTML, and the native answer, called with a text or, when it could
/// not, with nothing. Models are used in the order they were built, one or two;
/// the engine splits sentences by the language they are built for.
pub(super) const SCRIPT: &str = r##"(function () {
  const quiet = () => {};
  const aligned = { model: 256, lex: 64, vocab: 64, srcvocab: 64, trgvocab: 64 };
  const settings = { "beam-size": 1, normalize: "1.0", "word-penalty": 0, "max-length-break": 128,
    "mini-batch-words": 1024, workspace: 128, "max-length-factor": "2.0", "skip-cost": "true",
    "cpu-threads": 0, quiet: "true", "quiet-translation": "true",
    "gemm-precision": "int8shiftAlphaAll", alignment: "soft" };
  const config = Object.entries(settings).map(([k, v]) => `${k}: ${v}\n`).join("");
  const models = [];
  let glue, engine, service, started, files = {};
  const start = (wasmBinary) => new Promise((ready, dead) => {
    (0, eval)(new TextDecoder().decode(glue));
    engine = loadBergamot({ INITIAL_MEMORY: 41943040, wasmBinary, print: quiet, printErr: quiet,
      onAbort: dead, onRuntimeInitialized: () => Promise.resolve().then(ready) });
  });
  const build = async (from, to) => {
    await started;
    service ??= new engine.BlockingService({ cacheSize: 0 });
    const memory = (kind) => {
      const held = new engine.AlignedMemory(files[kind].byteLength, aligned[kind]);
      held.getByteArrayView().set(new Uint8Array(files[kind]));
      return held;
    };
    const words = new engine.AlignedMemoryList();
    for (const kind of files.vocab ? ["vocab"] : ["srcvocab", "trgvocab"]) words.push_back(memory(kind));
    models.push(new engine.TranslationModel(from, to, config, memory("model"), memory("lex"), words, null));
    files = {};
    return "";
  };
  const translate = (text, html) => {
    const texts = new engine.VectorString(), options = new engine.VectorResponseOptions();
    texts.push_back(text);
    options.push_back({ qualityScores: false, alignment: true, html });
    const all = models.length === 1
      ? service.translate(models[0], texts, options)
      : service.translateViaPivoting(models[0], models[1], texts, options);
    const said = all.get(0).getTranslatedText();
    texts.delete(); options.delete(); all.delete();
    return said;
  };
  return (what, value, html, done) => {
    if (what === "glue") glue = value;
    else if (what === "wasm") (started = start(value)).catch(quiet);
    else if (what === "build") build(...value.split(" ")).then(done, () => done());
    else if (what === "translate") { let said; try { said = translate(value, html); } catch (e) {} done(said); }
    else files[what] = value;
  };
})()"##;

/// How long the view stays open with nothing to do.
pub(super) const IDLE: Duration = Duration::from_secs(120);
/// How long Berilo may take to hand a model over, the view to make the engine
/// and the model ready, and the view over one block.
const MODEL_WITHIN: Duration = Duration::from_secs(30);
const BUILD_WITHIN: Duration = Duration::from_secs(30);
const BLOCK_WITHIN: Duration = Duration::from_secs(30);

/// Bytes in shared memory: one of [`PARTS`]' places, then the part.
const GIVE: &str = "berilo-translator-give";
const ASK: &str = "berilo-translator-ask";
const ANSWER: &str = "berilo-translator-answer";

/// What the script calls each part.
const PARTS: [&str; 7] = [
    "glue", "wasm", "model", "lex", "vocab", "srcvocab", "trgvocab",
];

fn part(kind: Kind) -> u8 {
    match kind {
        Kind::Model => 2,
        Kind::Lex => 3,
        Kind::Vocab => 4,
        Kind::SourceVocab => 5,
        Kind::TargetVocab => 6,
    }
}

/// The turn that asks for the model of the files given last, its text the two
/// languages; a block's are from 1 on.
const BUILT: i32 = 0;

/// What the open view has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    /// Its script at most.
    #[default]
    Bare,
    /// The engine; the route's model of this place is on its way from Berilo.
    Wants(usize),
    /// It makes that model ready.
    Builds(usize),
    Ready,
}

/// The translator as the handlers see it, in the shared state.
#[derive(Default)]
pub struct Translator {
    pub(super) life: Life,
    queue: Queue,
    step: Step,
    /// What the open view translates by. Another route gets another view, so
    /// its memory holds one route's models.
    route: Option<Route>,
    handed: Option<ModelFiles>,
    /// Until when the view may be at what it is at.
    until: Option<Instant>,
    /// When it last had work.
    used: Option<Instant>,
}

impl Translator {
    /// Goes on to the model of place `at`, or to the texts after the last.
    fn model(&mut self, at: usize, now: Instant) -> Option<EngineEvent> {
        let model = self.route.and_then(|route| route.models().nth(at));
        (self.step, self.until) = match model {
            Some(_) => (Step::Wants(at), Some(now + MODEL_WITHIN)),
            None => (Step::Ready, None),
        };
        model.map(EngineEvent::ModelWanted)
    }

    /// The model it waits for.
    fn wanted(&self) -> Option<&'static Model> {
        match self.step {
            Step::Wants(at) => self.route?.models().nth(at),
            _ => None,
        }
    }

    /// The view's answer of `turn`; `false` when the view is not to be used
    /// any more.
    fn answered(
        &mut self,
        turn: i32,
        said: Option<String>,
        now: Instant,
        events: &mut Vec<EngineEvent>,
    ) -> bool {
        let Some(said) = said else { return false };
        match self.step {
            Step::Builds(at) if turn == BUILT => {
                events.extend(self.model(at + 1, now));
                true
            }
            Step::Ready => match self.queue.said(turn, said) {
                Ok(told) => {
                    self.until = None;
                    tell(events, told);
                    true
                }
                Err(_) => false,
            },
            _ => false,
        }
    }
}

fn tell(events: &mut Vec<EngineEvent>, told: impl IntoIterator<Item = Told>) {
    events.extend(told.into_iter().map(EngineEvent::Translated));
}

/// Nobody waits for `batch` any more; the view finishes the block it is at.
pub(super) fn stop(batch: BatchId) {
    state::with(|s| s.translator.queue.stop(batch));
}

// Browser process.

/// What to send the view now.
enum Send {
    Engine,
    Model(&'static Model, ModelFiles),
    Ask(berilo_translate::queue::Ask),
}

impl CefEngine {
    pub(super) fn translate_batch(&mut self, route: Route, batch: Batch) -> BatchId {
        let id = state::with(|s| {
            let (id, told) = s.translator.queue.push(route, batch);
            tell(&mut s.events, told);
            id
        });
        self.translator_step();
        id.unwrap_or_default()
    }

    pub(super) fn model_handed(&mut self, model: &'static Model, files: Option<ModelFiles>) {
        let stuck = state::with(|s| {
            let t = &mut s.translator;
            let own = t.wanted() == Some(model);
            if files.is_none() {
                tell(&mut s.events, t.queue.no_model(model));
                return own;
            }
            if own {
                t.handed = files;
            }
            false
        });
        // The next batch asks for the model again, with a new view.
        if stuck == Some(true) {
            self.close_translator();
        }
        self.translator_step();
    }

    /// Moves the translator on: opens its view at the first text, hands it the
    /// engine, the models and one block at a time, and closes it when it dies,
    /// goes silent, is of another route or has had nothing to do.
    pub(super) fn translator_step(&mut self) {
        if self.sandbox.failed.is_some() {
            self.end_translator();
            return;
        }
        let now = Instant::now();
        let idle = self.translator_idle;
        let (route, lost, over) = state::with(|s| {
            let t = &mut s.translator;
            let route = t.queue.route();
            if route.is_some() || t.queue.at_work() {
                t.used = Some(now);
            }
            let lost = t.life.stage == Stage::Gone || t.until.is_some_and(|at| at <= now);
            let other = route.is_some() && route != t.route && !t.queue.at_work();
            let idle = t
                .used
                .is_some_and(|at| now.saturating_duration_since(at) >= idle);
            (route, lost, other || idle)
        })
        .unwrap_or_default();
        if lost {
            self.lose_translator();
            return;
        }
        if over && self.translator.is_some() {
            self.close_translator();
        }
        if route.is_none() || !self.sandbox_proven() {
            return;
        }
        if self.translator.is_none() {
            state::with(|s| {
                s.translator.route = route;
                s.translator.until = Some(now + OPEN_WITHIN);
            });
        }
        let held = self.translator.take();
        self.translator = self.confine(held, Role::Words);
        match self.translator.as_ref().map(confined::View::frame) {
            Some(Some(frame)) => {
                if send_next(&frame, now).is_none() {
                    self.lose_translator();
                }
            }
            Some(None) => {}
            None => self.lose_translator(),
        }
    }

    /// The view failed: what it was at is not translated.
    fn lose_translator(&mut self) {
        tracing::warn!("the translator's view was lost");
        self.close_translator();
        state::with(|s| {
            let told = s.translator.queue.lost();
            tell(&mut s.events, told);
        });
    }

    fn close_translator(&mut self) {
        if let Some(view) = self.translator.take() {
            view.close();
        }
        state::with(|s| {
            let t = &mut s.translator;
            t.life.end();
            (t.step, t.route, t.handed, t.until) = (Step::Bare, None, None, None);
        });
    }

    /// Closes the view and ends every batch.
    pub(super) fn end_translator(&mut self) {
        self.close_translator();
        state::with(|s| {
            let told = s.translator.queue.end_all();
            tell(&mut s.events, told);
        });
    }

    /// Runs `code` in the translator's page, as an engine or a model gone
    /// wrong would.
    #[cfg(feature = "harness")]
    pub fn translator_script_for_harness(&mut self, code: &str) -> bool {
        self.translator.as_ref().is_some_and(|view| view.run(code))
    }

    /// How long the view stays open with nothing to do, in place of two
    /// minutes.
    #[cfg(feature = "harness")]
    pub fn translator_idle_for_harness(&mut self, idle: Option<Duration>) {
        self.translator_idle = idle.unwrap_or(IDLE);
    }
}

/// Sends the view what it is ready for, if anything; `None` when it cannot be
/// sent.
fn send_next(frame: &Frame, now: Instant) -> Option<()> {
    let next = state::with(|s| {
        let t = &mut s.translator;
        if t.life.stage != Stage::Ready {
            return None;
        }
        match t.step {
            Step::Bare => {
                let wanted = t.model(0, now);
                s.events.extend(wanted);
                Some(Send::Engine)
            }
            Step::Wants(at) => {
                let (model, files) = (t.wanted()?, t.handed.take()?);
                (t.step, t.until) = (Step::Builds(at), Some(now + BUILD_WITHIN));
                Some(Send::Model(model, files))
            }
            Step::Builds(_) => None,
            Step::Ready => {
                let ask = t.queue.ask_next()?;
                t.until = Some(now + BLOCK_WITHIN);
                Some(Send::Ask(ask))
            }
        }
    })
    .flatten();
    match next {
        None => {}
        Some(Send::Engine) => {
            give(frame, 0, translator::GLUE)?;
            give(frame, 1, translator::WASM)?;
        }
        Some(Send::Model(model, files)) => {
            for (kind, bytes) in files {
                give(frame, part(kind), &bytes)?;
            }
            let pair = format!("{} {}", model.from(), model.to());
            ask(frame, BUILT, &pair, false);
        }
        Some(Send::Ask(one)) => ask(frame, one.turn, &one.text, one.markup),
    }
    Some(())
}

fn give(frame: &Frame, part: u8, bytes: &[u8]) -> Option<()> {
    let mut message = region::message(GIVE, &[&[part], bytes])?;
    frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
    Some(())
}

fn ask(frame: &Frame, turn: i32, text: &str, markup: bool) {
    to_renderer(frame, ASK, |list| {
        list.set_int(0, turn);
        list.set_bool(1, i32::from(markup));
        list.set_string(2, Some(&text.into()));
    });
}

/// What the translator's renderer says beside its opening. An answer that does
/// not fit what it was asked ends the view.
pub(super) fn heard(run: u32, name: &str, list: &ListValue) {
    let said = (name == ANSWER && list.size() == 2 && list.get_type(1) == ValueType::STRING)
        .then(|| text(list.string(1)));
    let turn = list.int(0);
    state::with(|s| {
        let t = &mut s.translator;
        if t.life.run == run && !t.answered(turn, said, Instant::now(), &mut s.events) {
            t.life.stage = Stage::Gone;
        }
    });
}

// Renderer.

/// Hands the script a part as an `ArrayBuffer` of its own.
pub(super) fn given(name: &str, message: &ProcessMessage) -> Option<()> {
    if name != GIVE {
        return None;
    }
    region::read(message, |bytes| {
        let (place, part) = bytes.split_first()?;
        let what = *PARTS.get(usize::from(*place))?;
        confined::call(|| {
            [
                v8_value_create_string(Some(&what.into())),
                // V8 copies from it and writes nothing.
                v8_value_create_array_buffer_with_copy(part.as_ptr().cast_mut(), part.len()),
            ]
        })
    })?
}

/// Calls the script with the text as a V8 string, never as source.
pub(super) fn asked(name: &str, list: &ListValue) -> Option<()> {
    if name != ASK {
        return None;
    }
    let (turn, markup, value) = (list.int(0), list.bool(1), text(list.string(2)));
    let what = if turn == BUILT { "build" } else { "translate" };
    confined::call(|| {
        [
            v8_value_create_string(Some(&what.into())),
            v8_value_create_string(Some(&value.as_str().into())),
            v8_value_create_bool(markup),
            v8_value_create_function(Some(&"done".into()), Some(&mut Done::new(turn))),
        ]
    })
}

wrap_v8_handler! {
    struct Done {
        turn: i32,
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
            let said = arguments.unwrap_or_default().first().and_then(Option::as_ref);
            to_browser(&frame, ANSWER, |list| {
                list.set_int(0, self.turn);
                if let Some(said) = said.filter(|v| v.is_string() != 0) {
                    list.set_string(1, Some(&text(said.string_value()).as_str().into()));
                }
            });
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_goes_to_the_part_of_its_kind() {
        for (kind, name) in [
            (Kind::Model, "model"),
            (Kind::Lex, "lex"),
            (Kind::Vocab, "vocab"),
            (Kind::SourceVocab, "srcvocab"),
            (Kind::TargetVocab, "trgvocab"),
        ] {
            assert_eq!(PARTS.get(usize::from(part(kind))), Some(&name));
        }
    }
}
