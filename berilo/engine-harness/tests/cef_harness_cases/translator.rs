//! The translator (BER-32): Firefox's engine in a confined view that reaches no network, a fixture translated with
//! models the run is given (`BERILO_TEST_MODELS`, a folder as Berilo keeps them; never fetched), and its closing.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use berilo_engine::{Engine, EngineEvent, ModelFiles};
use berilo_translate::{store, Batch, BatchId, Block, Failure, Lang, Model, Route, Told};

use super::{resolver, Harness};

type Blocks = Vec<(u32, Option<String>)>;

fn route(from: &str, to: &str) -> Result<Route, String> {
    let lang = |code| Lang::of(code).ok_or_else(|| format!("no language {code}"));
    Route::between(lang(from)?, lang(to)?).ok_or_else(|| "no route".to_owned())
}

fn batch(texts: &[&str], markup: bool) -> Batch {
    let blocks = texts.iter().zip(1..).map(|(text, id)| Block {
        id,
        text: (*text).to_owned(),
    });
    Batch {
        blocks: blocks.collect(),
        markup,
    }
}

/// The batch's blocks and how it ended, with `model` answering what the
/// translator asks for.
fn finish(
    h: &mut Harness,
    batch: BatchId,
    limit: Duration,
    model: impl Fn(&Model) -> Option<ModelFiles>,
) -> Result<(Blocks, Result<(), Failure>), String> {
    let (mut blocks, mut ended, mut read) = (Blocks::new(), None, 0);
    h.spin(limit, |engine, events| {
        for event in &events[read..] {
            match event {
                EngineEvent::ModelWanted(wanted) => engine.hand_model(wanted, model(wanted)),
                EngineEvent::Translated(Told::Block { block, text, .. }) => {
                    blocks.push((*block, text.clone()));
                }
                EngineEvent::Translated(Told::Ended { batch: b, result }) if *b == batch => {
                    ended = Some(*result);
                }
                _ => {}
            }
        }
        read = events.len();
        ended.is_some()
    });
    let ended = ended.ok_or_else(|| format!("the batch did not end; so far {blocks:?}"))?;
    Ok((blocks, ended))
}

/// Opens the view with its engine, waiting for a model that does not come.
fn open(h: &mut Harness) -> Result<BatchId, String> {
    let batch = h
        .engine
        .translate(route("en", "es")?, batch(&["One."], false));
    let wanted = h.spin(Duration::from_secs(20), |_, events| {
        events
            .iter()
            .any(|e| matches!(e, EngineEvent::ModelWanted(_)))
    });
    wanted
        .then_some(batch)
        .ok_or_else(|| "the translator asked for no model".to_owned())
}

/// Whether the view has a page.
fn is_open(h: &mut Harness) -> bool {
    h.engine.translator_script_for_harness("0")
}

pub fn translator_has_no_network(h: &mut Harness) -> Result<(), String> {
    let batch = open(h)?;
    // The engine itself asked for nothing.
    let refused = h.engine.resolver_facts_for_harness().0;
    h.spin(Duration::from_secs(1), |_, _| false);
    if h.engine.resolver_facts_for_harness().0 != refused {
        return Err("the engine asked for an address".to_owned());
    }
    let leaked = resolver::attempted(h, |h, code| h.engine.translator_script_for_harness(code))?;
    if !leaked.is_empty() {
        return Err(format!("the view reached {leaked:?}"));
    }
    resolver::without_webrtc(h, |h, code| h.engine.translator_script_for_harness(code))?;
    // Files that are no model lose the view, not Berilo: three times, and the
    // batch ends.
    let (blocks, ended) = finish(h, batch, Duration::from_secs(60), |model| {
        let files = model.files().iter();
        Some(files.map(|f| (f.kind(), vec![7; 4096])).collect())
    })?;
    if !blocks.is_empty() || ended != Err(Failure::Translator) {
        return Err(format!("files of no model gave {blocks:?}, {ended:?}"));
    }
    Ok(())
}

fn words(said: &Option<String>) -> String {
    said.as_deref().unwrap_or_default().to_lowercase()
}

pub fn it_translates_a_fixture(h: &mut Harness) -> Result<(), String> {
    let Some(dir) = std::env::var_os("BERILO_TEST_MODELS").map(PathBuf::from) else {
        eprintln!("    translator: SKIPPED, BERILO_TEST_MODELS names no folder of models");
        return Ok(());
    };
    let load = |model: &Model| match store::load(&dir, model) {
        Ok(files) => Some(files),
        Err(error) => {
            eprintln!("    translator: {error} in {}", dir.display());
            None
        }
    };
    let limit = Duration::from_secs(60);
    let plain = [
        "The house is red.",
        "",
        "Water & salt: 3 < 5",
        "I have two dogs and a cat.",
    ];
    let start = Instant::now();
    let id = h.engine.translate(route("en", "es")?, batch(&plain, false));
    let (said, ended) = finish(h, id, limit, load)?;
    eprintln!("    translator: cold in {:?}: {said:?}", start.elapsed());
    let [(1, house), (2, _), (3, water), (4, dogs)] = said.as_slice() else {
        return Err(format!("not every block, in order: {said:?}"));
    };
    let right = words(house).contains("casa")
        && words(water).ends_with("3 < 5")
        && words(dogs).contains("dos perros");
    if ended != Ok(()) || !right {
        return Err(format!("{said:?}, {ended:?}"));
    }
    // HTML comes back with its tags, and the view is the same.
    let start = Instant::now();
    let html = ["The <b>red</b> house is <a>very old</a>."];
    let id = h.engine.translate(route("en", "es")?, batch(&html, true));
    let (said, _) = finish(h, id, limit, |_| None)?;
    eprintln!("    translator: warm in {:?}: {said:?}", start.elapsed());
    if !said.first().is_some_and(|(_, t)| words(t).contains("<b>")) {
        return Err(format!("{said:?}"));
    }
    // A block of several nodes, as the page's script writes it.
    let marked = "<span id=\"0\">We know that 3 &lt; 5 in the </span><span id=\"1\">old house</span><span id=\"2\"> of my friend.</span>";
    let id = h
        .engine
        .translate(route("en", "es")?, batch(&[marked], true));
    let (said, _) = finish(h, id, limit, |_| None)?;
    eprintln!("    translator: marked {said:?}");
    let text = said
        .first()
        .and_then(|(_, t)| t.clone())
        .unwrap_or_default();
    let marks = (0..3).all(|slot| text.contains(&format!("<span id=\"{slot}\">")));
    if !marks || !text.contains("3 &lt; 5") || !text.contains("casa") {
        return Err(format!("the marks came back as {text:?}"));
    }
    // A page's text that is no whole HTML, and one after it.
    let id = h.engine.translate(
        route("en", "es")?,
        batch(&["<b><i></b> x <", "Water."], true),
    );
    let (said, ended) = finish(h, id, limit, load)?;
    eprintln!("    translator: broken HTML gave {said:?}");
    if ended != Ok(()) || !said.last().is_some_and(|(_, t)| words(t).contains("agua")) {
        return Err(format!("after broken HTML: {said:?}, {ended:?}"));
    }
    // Two models, one after another.
    let id = h
        .engine
        .translate(route("fr", "es")?, batch(&["La maison est rouge."], false));
    let (said, ended) = finish(h, id, limit, load)?;
    eprintln!("    translator: by way of English {said:?}");
    if ended != Ok(()) || !said.first().is_some_and(|(_, t)| words(t).contains("casa")) {
        return Err(format!("through English: {said:?}, {ended:?}"));
    }
    Ok(())
}

pub fn it_closes_when_idle(h: &mut Harness) -> Result<(), String> {
    let batch = open(h)?;
    h.engine
        .translator_idle_for_harness(Some(Duration::from_secs(2)));
    let stayed = !h.spin(Duration::from_secs(3), |_, _| false) && is_open(h);
    h.engine.stop_translating(batch);
    let start = Instant::now();
    let closed = h.spin(Duration::from_secs(10), |engine, _| {
        !engine.translator_script_for_harness("0")
    });
    h.engine.translator_idle_for_harness(None);
    eprintln!(
        "    translator: closed {:?} after its last work",
        start.elapsed()
    );
    if !stayed {
        return Err("it closed with a batch waiting".to_owned());
    }
    if !closed || start.elapsed() < Duration::from_secs(1) {
        return Err("it did not close when its time came".to_owned());
    }
    // It opens again, and a model that cannot be had ends the batch.
    let again = h
        .engine
        .translate(route("en", "es")?, self::batch(&["One."], false));
    let (blocks, ended) = finish(h, again, Duration::from_secs(20), |_| None)?;
    if !blocks.is_empty() || ended != Err(Failure::NoModel) || is_open(h) {
        return Err(format!("without its model: {blocks:?}, {ended:?}"));
    }
    Ok(())
}
