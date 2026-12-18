//! Syntax colouring (grammars, roles, checkpointed background parse) and bracket pairing.

mod brackets;
mod colourer;
mod grammar;

pub use brackets::{pair_at_caret, partner, BracketPair, BRACKET_SCAN_BOUND};
pub use colourer::{Colourer, GIANT_LINE};
pub use grammar::{GrammarId, Grammars, SyntaxError};

/// What a span of text is, as the palette sees it. Text with no role stays in
/// the editor's plain colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Keyword,
    Function,
    Type,
    BuiltIn,
    Attribute,
    String,
    Escape,
    Number,
    Comment,
    Operator,
    Warning,
    Error,
}

/// The text the colourer and the bracket scan read, one line per entry and
/// without its line break. The host implements it over its editor buffer.
pub trait Lines {
    fn len(&self) -> usize;
    fn line(&self, n: usize) -> &str;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<S: AsRef<str>> Lines for Vec<S> {
    fn len(&self) -> usize {
        self.as_slice().len()
    }

    fn line(&self, n: usize) -> &str {
        self.get(n).map_or("", AsRef::as_ref)
    }
}
