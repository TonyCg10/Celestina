//! "Cambiar portada": what a search for a program's cover shows, in the
//! window's dialog and in console mode's panel.

use std::{collections::HashMap, path::PathBuf};

use pirita_core::ProgramId;
use pirita_io::{
    covers::CoverResult,
    steamgriddb::{Grid, SgdbError},
};

/// What the search shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Searching,
    Choices(Vec<Grid>),
    NoKey,
    Offline,
    NotFound,
    Rejected,
}

/// One program's cover search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverSearch {
    pub program: ProgramId,
    pub name: String,
    /// What the last search asked for.
    pub term: String,
    pub stage: Stage,
    /// The index in `Stage::Choices` the person picked.
    pub chosen: Option<usize>,
    /// Downloaded thumbnails by grid id.
    pub thumbs: HashMap<u64, PathBuf>,
    /// The number of the last search: answers of an older one are dropped.
    pub seq: u64,
}

impl CoverSearch {
    pub fn new(program: ProgramId, name: &str) -> CoverSearch {
        CoverSearch {
            program,
            name: name.to_owned(),
            term: name.to_owned(),
            stage: Stage::Searching,
            chosen: None,
            thumbs: HashMap::new(),
            seq: 0,
        }
    }

    /// A new search starts: the choices and thumbnails of the last one go.
    pub fn searching(&mut self, term: &str) {
        self.term = term.to_owned();
        self.stage = Stage::Searching;
        self.chosen = None;
        self.thumbs.clear();
        self.seq += 1;
    }

    /// The grid "Usar esta" would take.
    pub fn chosen_grid(&self) -> Option<&Grid> {
        match (&self.stage, self.chosen) {
            (Stage::Choices(grids), Some(index)) => grids.get(index),
            _ => None,
        }
    }

    /// What a failed search leaves on screen.
    pub fn failed(&mut self, error: &SgdbError) {
        self.stage = match error {
            SgdbError::NoKey => Stage::NoKey,
            SgdbError::Rejected => Stage::Rejected,
            SgdbError::NotFound => Stage::NotFound,
            _ => Stage::Offline,
        };
    }

    /// Takes the worker's answer when it is this search's: its choices and
    /// thumbnails, or what a failed search says. True when a file that was
    /// asked for afterwards was refused, which the person is owed a word of.
    pub fn take(&mut self, result: &CoverResult) -> bool {
        match result {
            CoverResult::Choices {
                program,
                grids,
                seq,
            } if *program == self.program && *seq == self.seq => {
                self.stage = Stage::Choices(grids.clone());
                self.chosen = None;
            }
            CoverResult::Thumb {
                program,
                grid,
                path,
                seq,
            } if *program == self.program && *seq == self.seq => {
                self.thumbs.insert(*grid, path.clone());
            }
            CoverResult::Failed {
                program,
                error,
                auto: false,
            } if *program == self.program => {
                if self.stage != Stage::Searching {
                    return true;
                }
                self.failed(error);
            }
            _ => {}
        }
        false
    }
}
