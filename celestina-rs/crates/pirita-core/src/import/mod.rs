//! Reading Bottles bottles (`bottle.yml`, `library.yml`) into Pirita's model, once, at import.
//! Bounded, defensive YAML: bad keys become warnings, never a failed bottle.

mod bottle_yml;
mod launchers;
mod library_yml;

use std::path::PathBuf;
use yaml_rust2::parser::{Event, Parser};

use crate::{Bottle, Program, ProgramId};

pub use bottle_yml::{read_bottle, read_bottle_with};
pub use launchers::group_launchers;
pub use library_yml::{read_library, read_library_icons};

/// Largest YAML text accepted, in bytes.
pub const MAX_YAML_BYTES: usize = 2 * 1024 * 1024;
/// Deepest nesting accepted (indent levels + flow brackets + inline `- ` markers).
pub const MAX_DEPTH: usize = 32;

/// What `read_bottle` found in one Bottles bottle.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedBottle {
    pub bottle: Bottle,
    pub programs: Vec<Program>,
    /// The runner's name as Bottles wrote it, to match against installed runners.
    pub runner_name: String,
    pub dxvk: Option<String>,
    pub vkd3d: Option<String>,
    /// Always empty from `read_bottle` (covers live in `library.yml`); `read_library` fills them.
    pub covers: Vec<(ProgramId, PathBuf)>,
    pub warnings: Vec<ImportWarning>,
}

/// Something skipped or guessed; the import went on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportWarning {
    /// The program it concerns, when it concerns one.
    pub program: Option<ProgramId>,
    pub message: String,
}

impl ImportWarning {
    pub(crate) fn bottle(message: impl Into<String>) -> Self {
        Self {
            program: None,
            message: message.into(),
        }
    }

    pub(crate) fn program(id: &ProgramId, message: impl Into<String>) -> Self {
        Self {
            program: Some(id.clone()),
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("YAML is {0} bytes; the limit is {MAX_YAML_BYTES}")]
    TooLarge(usize),
    #[error("YAML nests deeper than {MAX_DEPTH} levels")]
    TooDeep,
    #[error("YAML uses anchors or aliases, which a bottle file never needs")]
    Anchors,
    #[error("YAML does not parse: {0}")]
    Parse(String),
    #[error("not a bottle file: {0}")]
    Shape(&'static str),
}

/// Rejects text the loader could not take safely, before it builds a tree.
/// yaml-rust2 expands an alias by cloning its anchor, so a few lines can grow
/// into gigabytes; its event parser keeps its state on the heap, so a pass over
/// the events is safe and sees anchors, aliases and depth the way the loader
/// will. Bottles never writes an anchor.
pub(crate) fn check_text(text: &str) -> Result<(), ImportError> {
    if text.len() > MAX_YAML_BYTES {
        return Err(ImportError::TooLarge(text.len()));
    }
    let mut parser = Parser::new_from_str(text);
    let mut depth = 0usize;
    loop {
        let (event, _) = parser
            .next_token()
            .map_err(|e| ImportError::Parse(e.to_string()))?;
        match event {
            Event::StreamEnd => return Ok(()),
            Event::Alias(_) => return Err(ImportError::Anchors),
            Event::Scalar(_, _, anchor, _) if anchor > 0 => return Err(ImportError::Anchors),
            Event::SequenceStart(anchor, _) | Event::MappingStart(anchor, _) => {
                if anchor > 0 {
                    return Err(ImportError::Anchors);
                }
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(ImportError::TooDeep);
                }
            }
            Event::SequenceEnd | Event::MappingEnd => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
}
