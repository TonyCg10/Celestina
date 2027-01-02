//! What Berilo says about a page's cookie notice: the script's hints are never a result, only what the site stored is (design 3.3).

use std::time::Duration;

use crate::stored::Stored;

/// Reads of the storage after one hint, and in the life of a document: a page
/// that repeats its hints gets no more.
const READS_PER_HINT: u8 = 4;
const READS_MAX: u8 = 12;
/// The wait before a read: the site writes its cookie after the click.
const FIRST_READ: Duration = Duration::from_millis(500);
const NEXT_READ: Duration = Duration::from_secs(1);

/// What the script says of its own run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    /// It is about to click.
    Rejecting,
    /// It clicked and ended; the engine's "done" is this and no more.
    Sent,
    /// A click was refused, or the rules broke half way.
    Refused,
    /// The notice is a pay-or-accept wall; nothing was touched.
    Pay,
}

impl Hint {
    /// The script's word, of a closed set.
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "rejecting" => Self::Rejecting,
            "sent" => Self::Sent,
            "refused" => Self::Refused,
            "pay" => Self::Pay,
            _ => return None,
        })
    }
}

/// What the shield shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Rejecting,
    /// Rejected, and read in what the site stored.
    Rejected,
    /// The clicks were made; what the site stored does not say.
    NotChecked,
    /// Not rejected. `accepted`: the site stored an acceptance.
    Failed {
        accepted: bool,
    },
    PayOrAccept,
}

/// One document's notice, from its first hint to its result. A navigation
/// starts a new one.
#[derive(Clone, Debug, Default)]
pub struct Watch {
    shown: Option<Notice>,
    refused: bool,
    /// Reads left of this hint's, and made in all.
    left: u8,
    made: u8,
    last: Option<Stored>,
    told: bool,
}

impl Watch {
    /// What to show; `None` while the page has no notice Berilo knows.
    pub fn shown(&self) -> Option<Notice> {
        self.shown
    }

    /// Takes a hint of the page's script. `Some`: read the storage after that
    /// long and hand it to [`Self::read`].
    pub fn hint(&mut self, hint: Hint) -> Option<Duration> {
        match hint {
            Hint::Rejecting => {
                self.shown.get_or_insert(Notice::Rejecting);
                return None;
            }
            Hint::Pay => {
                if matches!(self.shown, None | Some(Notice::Rejecting)) {
                    self.shown = Some(Notice::PayOrAccept);
                }
                return None;
            }
            Hint::Refused => {
                self.refused = true;
                if !matches!(self.shown, Some(Notice::Failed { .. })) {
                    self.shown = Some(Notice::Failed { accepted: false });
                }
            }
            Hint::Sent => {
                if matches!(self.shown, Some(Notice::PayOrAccept)) {
                    return None;
                }
            }
        }
        self.look()
    }

    /// The script began and never said how it ended: the storage decides.
    pub fn overdue(&mut self) -> Option<Duration> {
        (self.shown == Some(Notice::Rejecting) && self.left == 0)
            .then(|| self.look())
            .flatten()
    }

    /// Starts the reads of one hint, if the document has any left.
    fn look(&mut self) -> Option<Duration> {
        let running = self.left > 0;
        self.left = READS_PER_HINT.min(READS_MAX - self.made);
        self.last = None;
        if self.left == 0 {
            if matches!(self.shown, None | Some(Notice::Rejecting)) {
                self.shown = Some(Notice::NotChecked);
            }
            return None;
        }
        if !matches!(self.shown, Some(Notice::Failed { .. })) {
            self.shown = Some(Notice::Rejecting);
        }
        (!running).then_some(FIRST_READ)
    }

    /// Takes what the site has stored. `Some`: read again after that long.
    ///
    /// An answer counts when two reads in a row agree: the first may be one
    /// the site is about to replace.
    pub fn read(&mut self, stored: Stored) -> Option<Duration> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        self.made += 1;
        let steady = self.last.replace(stored) == Some(stored);
        let verdict = match stored {
            Stored::Accepted if steady || self.left == 0 => Notice::Failed { accepted: true },
            Stored::Rejected if steady && !self.refused => Notice::Rejected,
            _ if self.left > 0 => return Some(NEXT_READ),
            _ if self.refused => return None,
            _ => Notice::NotChecked,
        };
        self.left = 0;
        // A stored acceptance is not taken back by a later reading.
        if self.shown != Some(Notice::Failed { accepted: true }) {
            self.shown = Some(verdict);
        }
        None
    }

    /// Whether to show the capsule now: once in a document, when the site
    /// stored an acceptance.
    pub fn take_capsule(&mut self) -> bool {
        let due = !self.told && self.shown == Some(Notice::Failed { accepted: true });
        self.told |= due;
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds `stored` until the watch asks for no more reads.
    fn settle(watch: &mut Watch, stored: Stored) -> u8 {
        let mut reads = 1;
        while watch.read(stored).is_some() {
            reads += 1;
        }
        reads
    }

    #[test]
    fn done_is_not_a_result() {
        let mut watch = Watch::default();
        assert_eq!(watch.hint(Hint::Rejecting), None);
        assert!(watch.hint(Hint::Sent).is_some());
        assert_eq!(watch.shown(), Some(Notice::Rejecting));
        assert_eq!(settle(&mut watch, Stored::Nothing), READS_PER_HINT);
        assert_eq!(watch.shown(), Some(Notice::NotChecked));

        let mut watch = Watch::default();
        watch.hint(Hint::Sent);
        settle(&mut watch, Stored::Unclear);
        assert_eq!(watch.shown(), Some(Notice::NotChecked));
    }

    #[test]
    fn rejected_needs_two_reads_that_agree() {
        let mut watch = Watch::default();
        watch.hint(Hint::Sent);
        assert!(watch.read(Stored::Rejected).is_some());
        assert_eq!(watch.shown(), Some(Notice::Rejecting));
        // The old answer gave way to a new one.
        assert!(watch.read(Stored::Accepted).is_some());
        assert_eq!(watch.read(Stored::Accepted), None);
        assert_eq!(watch.shown(), Some(Notice::Failed { accepted: true }));

        let mut watch = Watch::default();
        watch.hint(Hint::Sent);
        assert_eq!(settle(&mut watch, Stored::Rejected), 2);
        assert_eq!(watch.shown(), Some(Notice::Rejected));
    }

    #[test]
    fn a_rejection_in_the_last_read_alone_is_not_one() {
        let mut watch = Watch::default();
        watch.hint(Hint::Sent);
        for _ in 1..READS_PER_HINT {
            assert!(watch.read(Stored::Nothing).is_some());
        }
        assert_eq!(watch.read(Stored::Rejected), None);
        assert_eq!(watch.shown(), Some(Notice::NotChecked));
    }

    #[test]
    fn a_refused_click_stays_failed_and_the_capsule_waits_for_an_acceptance() {
        let mut watch = Watch::default();
        watch.hint(Hint::Rejecting);
        assert!(watch.hint(Hint::Refused).is_some());
        settle(&mut watch, Stored::Rejected);
        assert_eq!(watch.shown(), Some(Notice::Failed { accepted: false }));
        assert!(!watch.take_capsule());

        let mut watch = Watch::default();
        watch.hint(Hint::Refused);
        settle(&mut watch, Stored::Accepted);
        assert!(watch.take_capsule());
        assert!(!watch.take_capsule());
        // No later hint or reading makes it a rejection.
        watch.hint(Hint::Sent);
        settle(&mut watch, Stored::Rejected);
        assert_eq!(watch.shown(), Some(Notice::Failed { accepted: true }));
    }

    #[test]
    fn pay_wall_is_left() {
        let mut watch = Watch::default();
        assert_eq!(watch.hint(Hint::Pay), None);
        assert_eq!(watch.shown(), Some(Notice::PayOrAccept));
        assert_eq!(watch.hint(Hint::Sent), None);
        assert_eq!(watch.shown(), Some(Notice::PayOrAccept));
    }

    #[test]
    fn a_page_that_repeats_its_hints_runs_out_of_reads() {
        let mut watch = Watch::default();
        let mut reads = 0;
        for _ in 0..1000 {
            if watch.hint(Hint::Sent).is_some() {
                reads += u32::from(settle(&mut watch, Stored::Nothing));
            }
        }
        assert_eq!(reads, u32::from(READS_MAX));
        assert_eq!(watch.shown(), Some(Notice::NotChecked));
    }

    #[test]
    fn a_run_that_never_ends_is_settled_by_the_storage() {
        let mut watch = Watch::default();
        assert_eq!(watch.overdue(), None);
        watch.hint(Hint::Rejecting);
        assert!(watch.overdue().is_some());
        assert_eq!(watch.overdue(), None);
        settle(&mut watch, Stored::Rejected);
        assert_eq!(watch.shown(), Some(Notice::Rejected));
    }

    #[test]
    fn only_the_closed_set_is_a_hint() {
        for word in ["rejected", "done", "", "SENT", "sent "] {
            assert_eq!(Hint::parse(word), None, "{word}");
        }
    }
}
