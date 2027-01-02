//! Harness cases of page translation in a page (BER-32, threat model 6.16): what the real script gives of a page's text, what a translation may change in it, and the page as it was.

use std::time::Duration;

use berilo_engine::{
    world::{Feature, FrameId, Frames, Script},
    Engine, EngineEvent, ViewId,
};
use berilo_translate::{
    message::{text, Command, Report},
    script::script,
    Block,
};

use super::{title, world::page, Harness};

const WAIT: Duration = Duration::from_secs(10);

/// A page with the script, and the document that said its language.
struct Open {
    view: ViewId,
    frame: FrameId,
    lang: Option<String>,
    sample: String,
}

/// What `wanted` finds first in the view's reports, and who said it.
fn heard<T>(
    h: &mut Harness,
    view: ViewId,
    limit: Duration,
    mut wanted: impl FnMut(Report) -> Option<T>,
) -> Option<(FrameId, T)> {
    let (mut found, mut read) = (None, 0);
    h.spin(limit, |_, events| {
        for event in &events[read..] {
            match event {
                EngineEvent::World { view: v, said } if *v == view && found.is_none() => {
                    let got = Report::parse(&said.text).and_then(&mut wanted);
                    found = got.map(|got| (said.frame.id, got));
                }
                _ => {}
            }
        }
        read = events.len();
        found.is_some()
    });
    found
}

fn open(h: &mut Harness, html: String) -> Result<Open, String> {
    let port = page(html)?;
    let view = h.view("trabajo", "about:blank")?;
    let feature = Feature::Translate;
    let source = script(feature.report(), feature.hear());
    h.engine
        .world(view, &Script::new(feature, Frames::Top, source));
    h.engine
        .navigate(view, &format!("http://localhost:{port}/"));
    let (frame, (lang, sample)) = heard(h, view, WAIT, |report| match report {
        Report::Language { lang, sample } => Some((lang, sample)),
        Report::Blocks { .. } => None,
    })
    .ok_or("the page never said its language")?;
    Ok(Open {
        view,
        frame,
        lang,
        sample,
    })
}

impl Open {
    fn send(&self, h: &mut Harness, command: Command<'_>) -> Result<(), String> {
        let sent = h
            .engine
            .world_send(self.view, self.frame, Feature::Translate, &text(command));
        sent.then_some(())
            .ok_or_else(|| format!("{command:?} was not taken"))
    }

    /// The blocks of `run` until the page has no more.
    fn blocks(&self, h: &mut Harness, run: u32) -> Result<Vec<Block>, String> {
        let mut all = Vec::new();
        heard(h, self.view, WAIT, |report| match report {
            Report::Blocks { run: r, found } if r == run => {
                all.extend(found.blocks);
                (!found.more).then_some(())
            }
            _ => None,
        })
        .ok_or("the page gave no text")?;
        Ok(all)
    }

    fn take(&self, h: &mut Harness, run: u32) -> Result<Vec<Block>, String> {
        self.send(h, Command::Take { run })?;
        self.blocks(h, run)
    }

    /// The page's next title that begins with `prefix`, without it.
    fn title(&self, h: &mut Harness, prefix: &str) -> Result<String, String> {
        h.titles.remove(&self.view);
        let title = title(h, self.view, prefix, WAIT).ok_or(format!("no title {prefix}"))?;
        Ok(title.replacen(prefix, "", 1))
    }
}

/// The number of the block whose text has `part`.
fn with(blocks: &[Block], part: &str) -> Result<u32, String> {
    let mut found = blocks.iter().filter(|b| b.text.contains(part));
    match (found.next(), found.next()) {
        (Some(block), None) => Ok(block.id),
        _ => Err(format!("{part:?} is not in one block: {blocks:?}")),
    }
}

/// A page that titles itself `same:N:` while its body is as it came and
/// `other:N:` when not, then the text of `#target`.
fn watched(body: &str) -> String {
    format!(
        "<!doctype html><html lang=en><meta charset=utf-8><title>x</title><body>{body}</body>\
         <script>const first = document.body.innerHTML; let n = 0; setInterval(() => {{\
         document.title = (document.body.innerHTML === first ? 'same:' : 'other:')\
         + document.querySelector('#target').textContent + ':' + ++n; }}, 50);</script></html>"
    )
}

pub fn field_values_are_never_sent(h: &mut Harness) -> Result<(), String> {
    let prose = "These plain words of the page are for everybody to read. ".repeat(6);
    let page = open(
        h,
        format!(
            "<!doctype html><html lang=en><meta charset=utf-8><body><p>{prose}</p>\
             <form><input name=translate value='SECRET one'><input type=password value='SECRET two'>\
             <input name=isContentEditable><input name=childNodes>\
             <textarea>SECRET three</textarea><select><option>SECRET four</option></select>\
             <output>SECRET five</output><button>Send it</button></form>\
             <div contenteditable>SECRET six <b>SECRET seven</b></div>\
             <div role=textbox><p>SECRET eight</p></div>\
             <div role='SearchBox button'><p>SECRET seventeen</p></div>\
             <pre>SECRET nine</pre><p>Run <code>SECRET ten</code> now</p>\
             <p translate=no>SECRET eleven</p><noscript>SECRET twelve</noscript>\
             <script>'SECRET thirteen'</script><style>/* SECRET fourteen */</style>\
             <template>SECRET fifteen</template><svg><text>SECRET sixteen</text></svg>\
             <p id=late></p></body><script>\
             document.querySelector('textarea').value = 'SECRET typed';</script></html>"
        ),
    )?;
    if page.lang.as_deref() != Some("en") || !page.sample.starts_with("These plain words") {
        return Err(format!("it says {:?}, {:?}", page.lang, page.sample));
    }
    let blocks = page.take(h, 1)?;
    let said = format!("{} {blocks:?}", page.sample);
    if said.contains("SECRET") {
        return Err(said);
    }
    for part in ["These plain", "Send it", "Run", "now"] {
        with(&blocks, part)?;
    }
    h.engine.close(page.view);
    Ok(())
}

pub fn output_creates_no_element(h: &mut Harness) -> Result<(), String> {
    let html = watched("<p id=target>One <b>red</b> house</p><p>Plain words</p>").replace(
        "'other:')",
        "'other:') + document.querySelectorAll('*').length + ','\
         + document.querySelectorAll('#target *').length + ':'",
    );
    let page = open(h, html)?;
    let before = page.title(h, "same:")?;
    let blocks = page.take(h, 1)?;
    let (marked, single) = (with(&blocks, "house")?, with(&blocks, "Plain")?);
    let hostile =
        "<span id=\"0\"><img src=x onerror=\"document.title='ran'\"></span><script>1</script>\
         <span id=\"1\" onclick=x>&lt;i&gt;</span><span id=\"999\"><b>end";
    for block in [marked, single] {
        page.send(
            h,
            Command::Put {
                run: 1,
                block,
                text: hostile,
            },
        )?;
    }
    let after = page.title(h, "other:")?;
    let count = |title: &str| title.split(':').next().unwrap_or_default().to_owned();
    if count(&before) != count(&after) {
        return Err(format!("elements before {before:?}, after {after:?}"));
    }
    if !after.contains("<img src=x onerror") || !after.contains("<i>") {
        return Err(format!("its text is not shown as text: {after:?}"));
    }
    h.engine.close(page.view);
    Ok(())
}

/// Text goes into the nodes in reading order, the page's own changes are read
/// and never undone, and the page comes back byte for byte.
pub fn see_original_restores_the_page(h: &mut Harness) -> Result<(), String> {
    let body =
        "<p id=target>\n  The <b>red</b> <i>big</i>\n house &amp; co \n</p><div id=host></div>";
    let page = open(h, watched(body))?;
    let blocks = page.take(h, 1)?;
    let house = blocks
        .iter()
        .find(|b| b.text.contains("house"))
        .ok_or("no house")?;
    let wanted = "<span id=\"0\">The </span><span id=\"1\">red</span> <span id=\"2\">big</span>\
         <span id=\"3\"> house &amp; co</span>";
    if house.text != wanted {
        return Err(format!("it is given as {:?}", house.text));
    }
    let put = |text| Command::Put {
        run: 1,
        block: house.id,
        text,
    };
    page.send(
        h,
        Command::Put {
            run: 9,
            block: house.id,
            text: "stale",
        },
    )?;
    page.send(
        h,
        put("<span id=\"0\">La </span><span id=\"3\">casa &amp; co </span><span id=\"1\">roja</span>"),
    )?;
    let shown = page.title(h, "other:")?;
    let shown: Vec<&str> = shown.split_whitespace().collect();
    if shown.get(..5) != Some(&["La", "casa", "&", "co", "roja"]) {
        return Err(format!("it shows {shown:?}"));
    }
    page.send(h, Command::Restore { run: 1 })?;
    page.title(h, "same:")?;
    // And again, as another run.
    if page.take(h, 2)?.len() != blocks.len() {
        return Err("the second run gives other text".to_owned());
    }
    h.engine.close(page.view);
    Ok(())
}

pub fn text_that_comes_later_is_given(h: &mut Harness) -> Result<(), String> {
    let page = open(
        h,
        "<!doctype html><html lang=en><body style='margin:0'><p style='display:none'>Hidden words</p>\
         <p style='margin-top:9000px'>Low words</p>\
         <p id=top style='position:absolute;top:0'>First words</p><script>\
         let done = false; setInterval(() => { const top = document.querySelector('#top').firstChild;\
           if (done || top.data !== 'Primero') return; done = true;\
           top.data = 'Changed words';\
           const late = document.createElement('div');\
           late.attachShadow({mode: 'open'}).innerHTML = '<p>Late <b>words</b></p>';\
           document.body.append(late);\
           const field = document.createElement('div'); field.contentEditable = 'true';\
           field.textContent = 'SECRET'; document.body.append(field); }, 50);</script></html>"
            .to_owned(),
    )?;
    let blocks = page.take(h, 1)?;
    let order: Vec<&str> = blocks.iter().map(|b| b.text.as_str()).collect();
    if order != ["First words", "Low words", "Hidden words"] {
        return Err(format!("not what is seen first: {order:?}"));
    }
    let first = blocks.first().map_or(0, |b| b.id);
    page.send(
        h,
        Command::Put {
            run: 1,
            block: first,
            text: "Primero",
        },
    )?;
    let later = page.blocks(h, 1)?;
    with(&later, "Changed words")?;
    with(&later, "Late ")?;
    let again = later.iter().any(|b| b.id <= 3 || b.text.contains("SECRET"));
    if later.len() != 2 || again {
        return Err(format!("later: {later:?}"));
    }
    h.engine.close(page.view);
    Ok(())
}

/// A page of many long texts, each character costly in the channel's JSON,
/// arrives whole in messages the channel takes.
pub fn a_long_page_is_given_in_messages(h: &mut Harness) -> Result<(), String> {
    let page = open(
        h,
        "<!doctype html><html lang=en><body><script>\
         for (let i = 0; i < 1200; i++) { const p = document.createElement('p');\
           p.textContent = 'word ' + i + ' ' + '\"\\\\\\ud800'.repeat(200); document.body.append(p); }\
         </script></html>"
            .to_owned(),
    )?;
    let blocks = page.take(h, 1)?;
    let ids = blocks.iter().map(|b| b.id);
    if blocks.len() != 1200 || !ids.eq(1..=1200) {
        return Err(format!("{} blocks came", blocks.len()));
    }
    h.engine.close(page.view);
    Ok(())
}
