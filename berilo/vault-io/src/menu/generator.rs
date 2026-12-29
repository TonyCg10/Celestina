//! The generator tab and the form's `"Generar"`: `rbw generate`'s options and the last result.

use super::{super::items::GenSpec, ItemJob, Menu, Out, Place, Text, Want};

/// The switches; `Words` makes a phrase instead of characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenOption {
    Symbols,
    DigitsOnly,
    Nonconfusable,
    Words,
}

pub(super) struct Generator {
    spec: GenSpec,
    pub output: Option<Text>,
}

const CHARS: u8 = 16;
const WORDS: u8 = 5;

impl Default for Generator {
    fn default() -> Self {
        Self {
            spec: GenSpec {
                len: CHARS,
                symbols: true,
                digits_only: false,
                nonconfusable: false,
                words: false,
            },
            output: None,
        }
    }
}

impl Generator {
    pub fn toggle(&mut self, option: GenOption) {
        let spec = &mut self.spec;
        match option {
            GenOption::Symbols => spec.symbols = !spec.symbols,
            GenOption::DigitsOnly => spec.digits_only = !spec.digits_only,
            GenOption::Nonconfusable => spec.nonconfusable = !spec.nonconfusable,
            GenOption::Words => {
                spec.words = !spec.words;
                spec.len = if spec.words { WORDS } else { CHARS };
            }
        }
    }

    pub fn spec(&self) -> GenSpec {
        self.spec
    }

    pub fn set_len(&mut self, len: u8) {
        let (low, high) = if self.spec.words { (3, 12) } else { (8, 128) };
        self.spec.len = len.clamp(low, high);
    }

    pub fn shown(&self, sharing: bool) -> GenShown {
        GenShown {
            spec: self.spec,
            output: self.output.clone().filter(|_| !sharing),
            hidden: sharing,
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct GenShown {
    /// The options as set.
    pub spec: GenSpec,
    /// `None`: not made yet, or hidden.
    pub output: Option<Text>,
    /// The screen is shared.
    pub hidden: bool,
}

impl Menu {
    /// One `rbw generate`; only the last one asked for is waited for.
    pub(super) fn generate(&mut self, want: Want) -> Vec<Out> {
        self.pending
            .retain(|(_, w)| !matches!(w, Want::Output | Want::FormPassword));
        vec![self.ask_rbw(ItemJob::Generate(self.generator.spec), want)]
    }

    /// Another one, for whichever screen is on show.
    pub(super) fn regenerate(&mut self) -> Vec<Out> {
        match self.place {
            Place::Generator => {
                self.generator.output = None;
                self.generate(Want::Output)
            }
            Place::Form(_) => self.form_generate(),
            _ => Vec::new(),
        }
    }

    pub(super) fn copy_generated(&mut self) -> Vec<Out> {
        match self.generator.output.clone() {
            Some(output) => self.copy(&output),
            None => Vec::new(),
        }
    }
}
