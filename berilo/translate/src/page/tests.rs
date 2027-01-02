//! A page's translation against a made-up page and translator.

use super::*;
use crate::{Failure, Rule};

const EN: Lang = Lang::ENGLISH;
const ES: Lang = Lang::SPANISH;
const INTO: Offers = Offers { on: true, into: ES };

type Checked = Result<(), &'static str>;

/// A page of texts that changes as it is told, and a translator that keeps
/// what it was handed.
#[derive(Default)]
struct Fake {
    own: Vec<String>,
    shown: Vec<String>,
    asked: Vec<u32>,
    batches: Vec<Batch>,
    stopped: Vec<BatchId>,
    deaf: bool,
    /// The page takes nothing.
    gone: bool,
}

impl Fake {
    fn with(texts: &[&str]) -> Self {
        let own: Vec<String> = texts.iter().map(|t| (*t).to_owned()).collect();
        Self {
            shown: own.clone(),
            own,
            ..Self::default()
        }
    }

    fn found(&self) -> Found {
        let blocks = self.own.iter().zip(0..).map(|(text, id)| Block {
            id,
            text: text.clone(),
        });
        Found {
            blocks: blocks.collect(),
            ..Found::default()
        }
    }

    /// The translator says every block of the last batch in capitals, then
    /// that it ended.
    fn says(&mut self, page: &mut Page) -> Checked {
        let batch = BatchId(self.batches.len() as u32);
        let blocks = self.batches.last().ok_or("no batch")?.blocks.clone();
        for block in blocks {
            let told = Told::Block {
                batch,
                block: block.id,
                text: Some(block.text.to_uppercase()),
            };
            assert!(page.heard(&told, self));
        }
        let result = Ok(());
        assert!(page.heard(&Told::Ended { batch, result }, self));
        Ok(())
    }
}

impl Ends for Fake {
    fn blocks(&mut self, run: u32) -> bool {
        self.asked.push(run);
        !self.gone
    }
    fn put(&mut self, _: u32, block: u32, text: &str) -> bool {
        if let Some(shown) = self.shown.get_mut(block as usize).filter(|_| !self.gone) {
            text.clone_into(shown);
        }
        !self.gone
    }
    fn restore(&mut self, _: u32) {
        self.shown.clone_from(&self.own);
    }
    fn translate(&mut self, _: Route, batch: Batch) -> BatchId {
        if self.deaf {
            return BatchId::default();
        }
        self.batches.push(batch);
        BatchId(self.batches.len() as u32)
    }
    fn stop(&mut self, batch: BatchId) {
        self.stopped.push(batch);
    }
}

fn translated() -> Result<(Page, Fake), &'static str> {
    let mut ends = Fake::with(&["one", "two"]);
    let mut page = Page::new(EN, ES);
    page.begin(1, &mut ends);
    page.found(1, ends.found(), &mut ends);
    ends.says(&mut page)?;
    assert_eq!(page.stage(), Stage::Translated);
    Ok((page, ends))
}

#[test]
fn never_offer_offers_nothing() {
    let mut rules = Rules::default();
    assert_eq!(rules.arrival(EN, INTO), Arrival::Offer(EN, ES));
    assert_eq!(rules.arrival(ES, INTO), Arrival::Nothing);
    rules.refuse(EN);
    assert_eq!(rules.arrival(EN, INTO), Arrival::Nothing);
    rules.offer_again(EN);
    assert_eq!(rules.arrival(EN, INTO), Arrival::Offer(EN, ES));
    let off = Offers { on: false, ..INTO };
    assert_eq!(rules.arrival(EN, off), Arrival::Nothing);
}

#[test]
fn a_rule_translates_by_itself() -> Checked {
    let french = Lang::of("fr").ok_or("no French")?;
    let mut rules = Rules::default();
    rules.put(Rule {
        from: EN,
        to: french,
        waiting: false,
    });
    // The rule holds for a refused language and with the offers off, into its
    // own target.
    rules.refuse(EN);
    let off = Offers { on: false, ..INTO };
    let Arrival::Translate(from, to) = rules.arrival(EN, off) else {
        return Err("the rule did not hold");
    };
    assert_eq!((from, to), (EN, french));
    let mut page = Page::new(from, to);
    let mut ends = Fake::with(&["one", " ", "two"]);
    page.begin(7, &mut ends);
    assert_eq!(ends.asked, [7]);
    page.found(7, ends.found(), &mut ends);
    ends.says(&mut page)?;
    assert_eq!(ends.shown, ["ONE", " ", "TWO"]);
    assert!(page.lit() && !page.open, "no card came up");
    assert!(page.card(&rules).always);
    Ok(())
}

#[test]
fn see_original_restores() -> Checked {
    let (mut page, mut ends) = translated()?;
    page.original(&mut ends);
    assert_eq!(ends.shown, ends.own);
    assert!(!page.lit());
    // The same page can be translated again, by another run.
    page.begin(2, &mut ends);
    page.found(1, ends.found(), &mut ends);
    assert_eq!(page.stage(), Stage::Reading, "an answer to the last run");
    page.found(2, ends.found(), &mut ends);
    ends.says(&mut page)?;
    assert_eq!(ends.shown, ["ONE", "TWO"]);
    Ok(())
}

#[test]
fn seeing_the_original_or_leaving_stops_what_is_under_way() {
    for leaves in [false, true] {
        let mut ends = Fake::with(&["one", "two"]);
        let mut page = Page::new(EN, ES);
        page.begin(1, &mut ends);
        page.found(1, ends.found(), &mut ends);
        let batch = BatchId(1);
        let (block, text) = (0, Some("ONE".to_owned()));
        page.heard(&Told::Block { batch, block, text }, &mut ends);
        if leaves {
            page.leave(&mut ends);
        } else {
            page.original(&mut ends);
            assert_eq!(ends.shown, ends.own);
        }
        assert_eq!(ends.stopped, [batch]);
        let result = Ok(());
        assert!(!page.heard(&Told::Ended { batch, result }, &mut ends));
        assert_eq!(page.stage(), Stage::Original);
    }
}

#[test]
fn text_goes_out_in_order_within_the_queues_bounds() -> Checked {
    let block = |id: u32, size: usize| Block {
        id,
        text: "a".repeat(size),
    };
    let mut blocks: Vec<Block> = (0..300).map(|id| block(id, 10)).collect();
    blocks.extend((300..340).map(|id| block(id, BLOCK_MAX)));
    blocks.push(block(340, BLOCK_MAX + 1));
    let mut ends = Fake::default();
    let mut page = Page::new(EN, ES);
    page.begin(1, &mut ends);
    let found = Found {
        blocks,
        markup: true,
        more: false,
    };
    page.found(1, found, &mut ends);
    assert_eq!(ends.batches.len(), 1, "one batch at a time");
    while page.stage() == Stage::Working {
        ends.says(&mut page)?;
    }
    for batch in &ends.batches {
        let bytes: usize = batch.blocks.iter().map(|b| b.text.len()).sum();
        assert!(batch.markup && batch.blocks.len() <= BLOCKS_MAX && bytes <= BATCH_MAX);
    }
    let ids = ends.batches.iter().flat_map(|b| &b.blocks).map(|b| b.id);
    assert_eq!(ids.collect::<Vec<_>>(), (0..340).collect::<Vec<_>>());
    Ok(())
}

#[test]
fn a_page_gives_its_text_in_parts_and_goes_on_growing() -> Checked {
    let mut ends = Fake::with(&["one", "two", "three"]);
    let mut page = Page::new(EN, ES);
    let all = ends.found().blocks;
    let part = |at: usize, more| Found {
        blocks: all.get(at).cloned().into_iter().collect(),
        markup: false,
        more,
    };
    page.begin(1, &mut ends);
    page.found(1, part(0, true), &mut ends);
    ends.says(&mut page)?;
    assert_eq!(page.stage(), Stage::Working);
    page.found(1, part(1, false), &mut ends);
    ends.says(&mut page)?;
    assert_eq!(page.stage(), Stage::Translated);
    page.found(1, part(2, false), &mut ends);
    assert_eq!(page.stage(), Stage::Translated);
    ends.says(&mut page)?;
    assert_eq!(ends.shown, ["ONE", "TWO", "THREE"]);
    Ok(())
}

#[test]
fn a_failure_gives_the_page_its_own_text_back() {
    let mut ends = Fake::with(&["one", "two"]);
    let mut page = Page::new(EN, ES);
    page.begin(1, &mut ends);
    page.found(1, ends.found(), &mut ends);
    let batch = BatchId(1);
    let (block, text) = (0, Some("ONE".to_owned()));
    page.heard(&Told::Block { batch, block, text }, &mut ends);
    let result = Err(Failure::Translator);
    page.heard(&Told::Ended { batch, result }, &mut ends);
    assert_eq!(page.stage(), Stage::Failed(Fault::Translator));
    assert_eq!(ends.shown, ends.own);

    ends.deaf = true;
    page.begin(2, &mut ends);
    page.found(2, ends.found(), &mut ends);
    assert_eq!(page.stage(), Stage::Failed(Fault::Translator));

    page.begin(3, &mut ends);
    page.found(3, Found::default(), &mut ends);
    assert_eq!(page.stage(), Stage::Failed(Fault::NoText));
}

#[test]
fn a_text_the_page_does_not_take_is_a_failure() {
    let mut ends = Fake::with(&["one", "two"]);
    let mut page = Page::new(EN, ES);
    page.begin(1, &mut ends);
    page.found(1, ends.found(), &mut ends);
    let batch = BatchId(1);
    let told = |block, text: &str| Told::Block {
        batch,
        block,
        text: Some(text.to_owned()),
    };
    page.heard(&told(0, "ONE"), &mut ends);
    ends.gone = true;
    page.heard(&told(1, "TWO"), &mut ends);
    assert_eq!(page.stage(), Stage::Failed(Fault::Translator));
    assert_eq!((&ends.shown, &ends.stopped), (&ends.own, &vec![batch]));

    page.begin(2, &mut ends);
    assert_eq!(
        page.stage(),
        Stage::Failed(Fault::NoText),
        "not reading for ever"
    );
}

#[test]
fn no_page_hands_over_more_than_its_share() {
    let mut ends = Fake::default();
    let mut page = Page::new(EN, ES);
    page.begin(1, &mut ends);
    for part in 0..3 {
        let first = part * PAGE_BLOCKS_MAX as u32;
        let ids = first..first + PAGE_BLOCKS_MAX as u32;
        let text = || "a".to_owned();
        let found = Found {
            blocks: ids.map(|id| Block { id, text: text() }).collect(),
            markup: false,
            more: true,
        };
        page.found(1, found, &mut ends);
    }
    assert_eq!(page.card(&Rules::default()).all, PAGE_BLOCKS_MAX);
}
