//! Harness case of reading mode (threat model 6.9): the real script reads a local article with Readability, draws it and gives the page back.

use std::time::Duration;

use berilo_engine::{
    world::{Feature, FrameId, Frames, Script},
    Engine, EngineEvent, ViewId,
};
use berilo_reader::{text, Appearance, Command, Message};

use super::{world::page, Harness};

/// What the script says next of `view`, and the document that says it.
fn next(h: &mut Harness, view: ViewId, want: Message) -> Result<FrameId, String> {
    let mut heard = None;
    h.spin(Duration::from_secs(10), |_, events| {
        heard = events.iter().rev().find_map(|event| match event {
            EngineEvent::World { view: v, said } if *v == view => {
                (Message::parse(&said.text) == Some(want)).then_some(said.frame.id)
            }
            _ => None,
        });
        heard.is_some()
    });
    heard.ok_or(format!("never said {want:?}"))
}

/// The page titles itself by whether the reader's element is in it.
pub fn reading_mode_draws_an_article_and_leaves(h: &mut Harness) -> Result<(), String> {
    let paragraph = format!(
        "<p>{}</p>",
        "One long sentence of the article about the lighthouse. ".repeat(20)
    );
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>lighthouse</title><nav><a href=/>Home</a></nav>\
         <article><h1>The lighthouse</h1>{}</article>\
         <script>setInterval(() => document.title = document.querySelector('berilo-reader')\
         ? 'drawn' : 'plain', 50);</script>",
        paragraph.repeat(6)
    );
    let port = page(html)?;
    let view = h.view("trabajo", "about:blank")?;
    let feature = Feature::Reader;
    let source = berilo_reader::script(feature.report(), feature.hear());
    h.engine
        .world(view, &Script::new(feature, Frames::Top, source));
    h.engine
        .navigate(view, &format!("http://localhost:{port}/"));
    let frame = next(h, view, Message::Readable)?;
    for (command, said, title) in [
        (
            Command::Enter(Appearance::default()),
            Message::Reading,
            "drawn",
        ),
        (Command::Leave, Message::Left, "plain"),
    ] {
        h.titles.remove(&view);
        if !h.engine.world_send(view, frame, feature, &text(command)) {
            return Err(format!("the document is gone before {command:?}"));
        }
        next(h, view, said)?;
        h.spin(Duration::from_secs(5), |_, events| {
            events.iter().any(|e| {
                matches!(e, EngineEvent::Title { view: v, title: t } if *v == view && t == title)
            })
        });
        let shown = h.titles.get(&view).cloned().unwrap_or_default();
        if shown != title {
            return Err(format!("after {command:?} the page says {shown:?}"));
        }
    }
    h.engine.close(view);
    Ok(())
}
