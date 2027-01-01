//! The comparison of a zoom search: which candidates Berilo fetches, what it saw of each, and the ones that may replace the picture on show.

use crate::{same_picture, Candidate, Kind, Search};

/// Candidates fetched in one search, beside the picture on show.
pub const FETCHED_MAX: usize = 4;
/// The side of the greyscale two pictures are compared by.
pub const GREY_SIDE: usize = 32;
pub const GREY_LEN: usize = GREY_SIDE * GREY_SIDE;

/// What a decoder saw of a picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// As shown, so after a JPEG's own turn.
    pub size: (u32, u32),
    /// The picture squeezed to [`GREY_SIDE`] squared, by rows.
    pub grey: Box<[u8; GREY_LEN]>,
}

impl Sample {
    /// The mean difference of two greyscales, of 255, rounded up.
    pub fn mean_diff(&self, other: &Self) -> u8 {
        let pairs = self.grey.iter().zip(other.grey.iter());
        let sum: usize = pairs.map(|(a, b)| usize::from(a.abs_diff(*b))).sum();
        u8::try_from(sum.div_ceil(GREY_LEN)).unwrap_or(u8::MAX)
    }
}

/// Why there is no sample of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unseen {
    /// Nothing is known of it: no answer in time, too large to take or to
    /// decode, or a decoder that said nothing it could stand by.
    Unknown,
    /// The address may not be fetched, or answered no picture.
    NoPicture,
}

pub type Look = Result<Sample, Unseen>;

struct Wanted {
    /// The engine's number of the sample.
    id: u32,
    look: Option<Look>,
}

impl Wanted {
    fn new(id: u32) -> Self {
        let look = (id == 0).then_some(Err(Unseen::Unknown));
        Self { id, look }
    }
}

/// A search whose guesses are being looked at.
pub struct Comparison {
    search: Search,
    candidates: Vec<Candidate>,
    shown: Wanted,
    /// By place in `candidates`.
    looked: Vec<(usize, Wanted)>,
}

/// The places of the candidates to fetch: one of each kind in turn, so that
/// no kind takes every fetch.
fn picks(candidates: &[Candidate]) -> Vec<usize> {
    let mut ranked: Vec<(usize, usize)> = Vec::new();
    for (place, one) in candidates.iter().enumerate() {
        if one.kind.needs_comparison() {
            let before = candidates[..place].iter().filter(|c| c.kind == one.kind);
            ranked.push((before.count(), place));
        }
    }
    ranked.sort_unstable();
    ranked.truncate(FETCHED_MAX);
    ranked.into_iter().map(|(_, place)| place).collect()
}

impl Comparison {
    /// Asks for a sample of the picture on show and of each candidate to
    /// compare; `sample` gives its number, 0 when none will come. Without
    /// anything to compare it asks for nothing and is [`settled`].
    ///
    /// [`settled`]: Self::settled
    pub fn start(
        search: Search,
        candidates: Vec<Candidate>,
        mut sample: impl FnMut(&str) -> u32,
    ) -> Self {
        let picked = picks(&candidates);
        let shown = if picked.is_empty() {
            0
        } else {
            sample(&search.shown)
        };
        let looked = picked
            .into_iter()
            .map(|place| (place, Wanted::new(sample(&candidates[place].url))))
            .collect();
        Self {
            search,
            candidates,
            shown: Wanted::new(shown),
            looked,
        }
    }

    fn wanted(&self) -> impl Iterator<Item = &Wanted> {
        std::iter::once(&self.shown).chain(self.looked.iter().map(|(_, w)| w))
    }

    /// Whether a sample is still to come.
    pub fn settled(&self) -> bool {
        self.wanted().all(|w| w.look.is_some())
    }

    /// The samples still to come.
    pub fn pending(&self) -> Vec<u32> {
        let waiting = self.wanted().filter(|w| w.look.is_none());
        waiting.map(|w| w.id).collect()
    }

    /// Sample `id` came; `false`: it is not of this search.
    pub fn heard(&mut self, id: u32, look: &Look) -> bool {
        let others = self.looked.iter_mut().map(|(_, w)| w);
        let mut all = std::iter::once(&mut self.shown).chain(others);
        let Some(wanted) = all.find(|w| w.id == id && w.look.is_none()) else {
            return false;
        };
        wanted.look = Some(look.clone());
        true
    }

    /// Whether what was seen of the candidate at `place` is the picture on
    /// show. One that was not fetched, or that answered no picture, never is.
    fn passes(&self, place: usize) -> bool {
        let Some(one) = self.candidates.get(place) else {
            return false;
        };
        if !one.kind.needs_comparison() {
            return true;
        }
        let Some((_, wanted)) = self.looked.iter().find(|(at, _)| *at == place) else {
            return false;
        };
        let said = (self.search.width, self.search.height);
        let (from, to) = (&self.search.shown, &one.url);
        match (&self.shown.look, &wanted.look) {
            (_, Some(Err(Unseen::NoPicture))) => false,
            (Some(Ok(shown)), Some(Ok(seen))) => {
                let diff = Some(shown.mean_diff(seen));
                same_picture(shown.size, seen.size, diff, from, to)
            }
            (_, Some(Ok(seen))) => same_picture(said, seen.size, None, from, to),
            // Its size is not known: the page checks it as it loads.
            (_, None | Some(Err(Unseen::Unknown))) => same_picture(said, said, None, from, to),
        }
    }

    /// The candidates that may replace the picture, in their order, by what
    /// was seen until now.
    pub fn answer(&self) -> Vec<(String, Kind)> {
        let places = 0..self.candidates.len();
        places
            .filter(|place| self.passes(*place))
            .filter_map(|place| self.candidates.get(place))
            .map(|one| (one.url.clone(), one.kind))
            .collect()
    }
}

#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;
