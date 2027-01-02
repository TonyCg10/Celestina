//! The translation of one page: what is offered when its language is known, its text out to the translator in
//! batches and back into the page, seeing the original again, and what its card shows. State alone: the page
//! and the translator are [`Ends`].

use std::collections::VecDeque;

use crate::{
    queue::{BATCH_MAX, BLOCKS_MAX, BLOCK_MAX},
    Batch, BatchId, Block, Lang, Route, Rules, Told,
};

/// The most blocks and text, in bytes, translated of one page; what comes
/// after stays as it was.
pub const PAGE_BLOCKS_MAX: usize = 16 * 1024;
pub const PAGE_TEXT_MAX: usize = 4 * 1024 * 1024;

/// What the person set for pages without a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offers {
    pub on: bool,
    /// The language they are offered in.
    pub into: Lang,
}

/// What a page in a known language gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// No button: the language is refused, already the person's, or not one
    /// there are models for.
    Nothing,
    /// The button offers it.
    Offer(Lang, Lang),
    /// A rule translates it without a question.
    Translate(Lang, Lang),
}

impl Rules {
    /// What a page in `from` gets. A rule holds with the offers off.
    pub fn arrival(&self, from: Lang, offers: Offers) -> Arrival {
        let Offers { on, into } = offers;
        match self.rule(from) {
            Some(rule) => Arrival::Translate(rule.from, rule.to),
            None if on && self.offers(from, into) => Arrival::Offer(from, into),
            None => Arrival::Nothing,
        }
    }
}

/// What a page gives of its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// With the page's own numbers, what the person sees first.
    pub blocks: Vec<Block>,
    /// As [`Batch::markup`].
    pub markup: bool,
    /// The page has more to give.
    pub more: bool,
}

/// The two ends of a translation: the page and the translator. `run` names
/// one translation of one document; the page's answers repeat it.
pub trait Ends {
    /// The page gives its blocks, with [`Page::found`]. `false`: it was not
    /// asked.
    fn blocks(&mut self, run: u32) -> bool;
    /// The page shows `text` in the place of a block's own. It is as hostile
    /// as the page: only its text may be used. `false`: it never will.
    fn put(&mut self, run: u32, block: u32, text: &str) -> bool;
    /// The page shows its own text again, everywhere `run` changed it, and
    /// gives no more blocks of that run.
    fn restore(&mut self, run: u32);
    /// Batch 0: the translator takes none.
    fn translate(&mut self, route: Route, batch: Batch) -> BatchId;
    fn stop(&mut self, batch: BatchId);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// In its own language.
    Original,
    /// The models are being asked for or downloaded.
    Models,
    /// The page was asked for its text.
    Reading,
    Working,
    Translated,
    Failed(Fault),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The translator or a model of it; the page shows its own text.
    Translator,
    /// The page gave no text.
    NoText,
}

/// What a page's card shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub from: Lang,
    pub to: Lang,
    pub stage: Stage,
    /// Blocks translated, and the ones known of.
    pub done: usize,
    pub all: usize,
    /// A rule translates this pair always.
    pub always: bool,
}

/// One document and its translation.
#[derive(Debug)]
pub struct Page {
    from: Lang,
    to: Lang,
    stage: Stage,
    /// The person has its card open.
    pub open: bool,
    run: u32,
    more: bool,
    /// One batch of a page is out at a time, so that pages take turns.
    out: Option<BatchId>,
    waiting: VecDeque<Batch>,
    taken: usize,
    bytes: usize,
    done: usize,
    all: usize,
    put: usize,
}

impl Page {
    pub fn new(from: Lang, to: Lang) -> Self {
        Self {
            from,
            to,
            stage: Stage::Original,
            open: false,
            run: 0,
            more: false,
            out: None,
            waiting: VecDeque::new(),
            taken: 0,
            bytes: 0,
            done: 0,
            all: 0,
            put: 0,
        }
    }

    pub fn pair(&self) -> (Lang, Lang) {
        (self.from, self.to)
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn card(&self, rules: &Rules) -> Card {
        Card {
            from: self.from,
            to: self.to,
            stage: self.stage,
            done: self.done,
            all: self.all,
            always: rules.rule(self.from).is_some_and(|r| r.to == self.to),
        }
    }

    /// Whether the page shows, or is getting, another language's text.
    pub fn lit(&self) -> bool {
        matches!(
            self.stage,
            Stage::Reading | Stage::Working | Stage::Translated
        )
    }

    /// The person chose other languages before translating.
    pub fn choose(&mut self, from: Lang, to: Lang) -> bool {
        let free = matches!(self.stage, Stage::Original | Stage::Models);
        if free {
            (self.from, self.to, self.stage) = (from, to, Stage::Original);
        }
        free
    }

    pub fn await_models(&mut self) {
        self.stage = Stage::Models;
    }

    /// The models did not come, or nobody wants them.
    pub fn no_models(&mut self) {
        if self.stage == Stage::Models {
            self.stage = Stage::Original;
        }
    }

    /// The models are there: asks the page for its text, as `run`, a number
    /// no document had.
    pub fn begin(&mut self, run: u32, ends: &mut impl Ends) {
        self.halt(ends);
        *self = Self {
            stage: Stage::Reading,
            open: self.open,
            run,
            more: true,
            ..Self::new(self.from, self.to)
        };
        if !ends.blocks(run) {
            self.stage = Stage::Failed(Fault::NoText);
        }
    }

    /// Text of the page, at its own pace, also once what came before is
    /// translated. An answer to another run is dropped.
    pub fn found(&mut self, run: u32, found: Found, ends: &mut impl Ends) {
        if run != self.run || !self.lit() {
            return;
        }
        self.more = found.more;
        let blocks = found.blocks.into_iter().filter(|block| {
            let size = block.text.len();
            let fits = size <= BLOCK_MAX
                && self.taken < PAGE_BLOCKS_MAX
                && self.bytes + size <= PAGE_TEXT_MAX;
            let takes = fits && !block.text.trim().is_empty();
            if takes {
                self.taken += 1;
                self.bytes += size;
            }
            takes
        });
        let batches = split(blocks, found.markup);
        self.all += batches.iter().map(|b| b.blocks.len()).sum::<usize>();
        self.waiting.extend(batches);
        if self.stage == Stage::Reading && self.all > 0 {
            self.stage = Stage::Working;
        }
        self.go_on(ends);
    }

    /// What came back of a batch; `false` when it is not this page's.
    pub fn heard(&mut self, told: &Told, ends: &mut impl Ends) -> bool {
        let (Told::Block { batch, .. } | Told::Ended { batch, .. }) = told;
        if self.out != Some(*batch) {
            return false;
        }
        match told {
            Told::Block { block, text, .. } => {
                self.done += 1;
                if let Some(text) = text {
                    if ends.put(self.run, *block, text) {
                        self.put += 1;
                    } else {
                        // Never a page said to be translated with a hole.
                        self.halt(ends);
                        self.broke(ends);
                    }
                }
            }
            Told::Ended { result, .. } => {
                self.out = None;
                match result {
                    Ok(()) => self.go_on(ends),
                    Err(_) => self.broke(ends),
                }
            }
        }
        true
    }

    /// Hands the next batch out, or ends.
    fn go_on(&mut self, ends: &mut impl Ends) {
        if self.out.is_some() {
            return;
        }
        if let Some(batch) = self.waiting.pop_front() {
            let id = Route::between(self.from, self.to).map(|r| ends.translate(r, batch));
            self.out = id.filter(|id| *id != BatchId::default());
            if self.out.is_none() {
                self.broke(ends);
            }
            return;
        }
        if self.more || self.stage == Stage::Translated {
            return;
        }
        if self.all == 0 {
            self.stage = Stage::Failed(Fault::NoText);
        } else if self.put == 0 {
            self.broke(ends);
        } else {
            self.stage = Stage::Translated;
        }
    }

    /// Nothing more comes. A page that was whole stays translated, without
    /// what it got since; another goes back to its own text.
    fn broke(&mut self, ends: &mut impl Ends) {
        if self.stage == Stage::Translated {
            self.waiting.clear();
            return;
        }
        self.original(ends);
        self.stage = Stage::Failed(Fault::Translator);
    }

    /// The page as it came: a translation under way stops too.
    pub fn original(&mut self, ends: &mut impl Ends) {
        if self.lit() {
            self.halt(ends);
            ends.restore(self.run);
        }
        self.stage = Stage::Original;
    }

    /// The document is gone: nothing more is asked for it.
    pub fn leave(&mut self, ends: &mut impl Ends) {
        self.halt(ends);
        self.stage = Stage::Original;
    }

    fn halt(&mut self, ends: &mut impl Ends) {
        self.waiting.clear();
        if let Some(batch) = self.out.take() {
            ends.stop(batch);
        }
    }
}

/// `blocks` in their order, in batches the queue takes. Each is within
/// [`BLOCK_MAX`].
fn split(blocks: impl Iterator<Item = Block>, markup: bool) -> Vec<Batch> {
    let mut batches: Vec<Batch> = Vec::new();
    let mut bytes = 0;
    for block in blocks {
        let size = block.text.len();
        match batches.last_mut() {
            Some(last) if last.blocks.len() < BLOCKS_MAX && bytes + size <= BATCH_MAX => {
                bytes += size;
                last.blocks.push(block);
            }
            _ => {
                bytes = size;
                batches.push(Batch {
                    blocks: vec![block],
                    markup,
                });
            }
        }
    }
    batches
}

#[cfg(test)]
mod tests;
