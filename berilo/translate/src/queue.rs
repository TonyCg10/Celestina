//! The text waiting for the translator: batches of a page's blocks, one block at a time, bounded both ways,
//! and what is believed of the answers. State alone: the engine runs the view and keeps the clock.

use std::collections::VecDeque;

use crate::catalogue::{Model, Route};

/// The longest text of a block, and the most blocks and text of a batch, in
/// bytes. A batch past any of them is refused whole.
pub const BLOCK_MAX: usize = 16 * 1024;
pub const BLOCKS_MAX: usize = 256;
pub const BATCH_MAX: usize = 256 * 1024;
/// Batches waiting at once, of every page.
pub const WAITING_MAX: usize = 32;

/// How much longer than its source a translation may be.
const GROWTH: usize = 8;
const GROWTH_FLOOR: usize = 1024;
/// Translators a batch may lose before it ends.
const LOSSES_MAX: u8 = 3;

/// One piece of text, with the caller's own number for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub id: u32,
    pub text: String,
}

/// Blocks to translate in their order: what the person sees first goes
/// first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Batch {
    pub blocks: Vec<Block>,
    /// The texts are HTML: their tags come back around the translated words.
    /// Otherwise `<` and `&` are text.
    pub markup: bool,
}

impl Batch {
    fn fits(&self) -> bool {
        self.blocks.len() <= BLOCKS_MAX
            && self.blocks.iter().all(|b| b.text.len() <= BLOCK_MAX)
            && self.blocks.iter().map(|b| b.text.len()).sum::<usize>() <= BATCH_MAX
    }
}

/// A batch handed in. 0 is none: an engine that translates nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BatchId(pub u32);

/// What comes back of a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// One block. The text is third-party code's word over a page's text:
    /// bounded, and otherwise as hostile as the page, also where it looks like
    /// HTML. `None`: it could not be translated, the rest goes on.
    Block {
        batch: BatchId,
        block: u32,
        text: Option<String>,
    },
    /// Nothing more comes of this batch.
    Ended {
        batch: BatchId,
        result: Result<(), Failure>,
    },
}

/// Why a batch ended with blocks left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Too much text at once, or too many batches waiting.
    TooMuch,
    /// A model could not be read, or never came.
    NoModel,
    /// The translator does not open, or fails again and again.
    Translator,
}

/// What the view is asked next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// Its answer carries it back; from 1 on.
    pub turn: i32,
    pub text: String,
    pub markup: bool,
}

/// The view answered what it was not asked, or what no translation is:
/// nothing of it is kept, and the caller closes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Distrusted;

#[derive(Debug)]
struct Waiting {
    id: BatchId,
    route: Route,
    markup: bool,
    blocks: VecDeque<Block>,
    losses: u8,
}

/// The block the view is at. It stays while the view works, also once its
/// batch was stopped.
#[derive(Debug)]
struct Out {
    turn: i32,
    batch: BatchId,
    block: Block,
}

#[derive(Debug, Default)]
pub struct Queue {
    last: u32,
    turn: i32,
    waiting: VecDeque<Waiting>,
    out: Option<Out>,
}

impl Queue {
    pub fn push(&mut self, route: Route, batch: Batch) -> (BatchId, Option<Told>) {
        self.last = self.last % u32::MAX + 1;
        let id = BatchId(self.last);
        let ended = |result| Some(Told::Ended { batch: id, result });
        if !batch.fits() || self.waiting.len() >= WAITING_MAX {
            return (id, ended(Err(Failure::TooMuch)));
        }
        if batch.blocks.is_empty() {
            return (id, ended(Ok(())));
        }
        self.waiting.push_back(Waiting {
            id,
            route,
            markup: batch.markup,
            blocks: batch.blocks.into(),
            losses: 0,
        });
        (id, None)
    }

    /// Nobody waits for `id` any more: nothing more is told of it.
    pub fn stop(&mut self, id: BatchId) {
        self.waiting.retain(|w| w.id != id);
    }

    /// What the next block is translated by.
    pub fn route(&self) -> Option<Route> {
        self.waiting.front().map(|w| w.route)
    }

    /// Whether the view is at a block.
    pub fn at_work(&self) -> bool {
        self.out.is_some()
    }

    /// The next block, unless the view is at one.
    pub fn ask_next(&mut self) -> Option<Ask> {
        if self.out.is_some() {
            return None;
        }
        let first = self.waiting.front_mut()?;
        let block = first.blocks.pop_front()?;
        self.turn = self.turn % i32::MAX + 1;
        let ask = Ask {
            turn: self.turn,
            text: block.text.clone(),
            markup: first.markup,
        };
        self.out = Some(Out {
            turn: self.turn,
            batch: first.id,
            block,
        });
        Some(ask)
    }

    /// The view's answer of `turn`.
    pub fn said(&mut self, turn: i32, text: String) -> Result<Vec<Told>, Distrusted> {
        let own = |out: &mut Out| out.turn == turn && believable(&out.block.text, &text);
        let out = self.out.take_if(own).ok_or(Distrusted)?;
        Ok(self.done(&out, Some(text)))
    }

    fn done(&mut self, out: &Out, text: Option<String>) -> Vec<Told> {
        let Some(at) = self.waiting.iter().position(|w| w.id == out.batch) else {
            return Vec::new();
        };
        let batch = out.batch;
        let mut told = vec![Told::Block {
            batch,
            block: out.block.id,
            text,
        }];
        if self.waiting.get(at).is_some_and(|w| w.blocks.is_empty()) {
            self.waiting.remove(at);
            told.push(Told::Ended {
                batch,
                result: Ok(()),
            });
        }
        told
    }

    /// The view is gone: the block it was at stays untranslated, and the batch
    /// it worked for ends when it lost too many.
    pub fn lost(&mut self) -> Vec<Told> {
        let out = self.out.take();
        let first = self.waiting.front().map(|w| w.id);
        let batch = out.as_ref().map(|out| out.batch).or(first);
        let mut told = out.map_or_else(Vec::new, |out| self.done(&out, None));
        let Some(at) = self.waiting.iter().position(|w| Some(w.id) == batch) else {
            return told;
        };
        if let Some(waiting) = self.waiting.get_mut(at) {
            waiting.losses += 1;
            if waiting.losses >= LOSSES_MAX {
                told.push(ended(waiting.id, Failure::Translator));
                self.waiting.remove(at);
            }
        }
        told
    }

    /// `model` cannot be had: what needs it ends.
    pub fn no_model(&mut self, model: &Model) -> Vec<Told> {
        self.end(Failure::NoModel, |w| w.route.models().any(|m| m == model))
    }

    /// Nothing can be translated any more.
    pub fn end_all(&mut self) -> Vec<Told> {
        self.out = None;
        self.end(Failure::Translator, |_| true)
    }

    fn end(&mut self, why: Failure, which: impl Fn(&Waiting) -> bool) -> Vec<Told> {
        let told = self.waiting.iter().filter(|w| which(w));
        let told = told.map(|w| ended(w.id, why)).collect();
        self.waiting.retain(|w| !which(w));
        told
    }
}

fn ended(batch: BatchId, why: Failure) -> Told {
    Told::Ended {
        batch,
        result: Err(why),
    }
}

/// Whether `text` can be a translation of `source`: not far longer, and with no
/// control character the source did not have.
fn believable(source: &str, text: &str) -> bool {
    text.len() <= source.len() * GROWTH + GROWTH_FLOOR
        && text
            .chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\t') || source.contains(c))
}

#[cfg(test)]
mod tests;
