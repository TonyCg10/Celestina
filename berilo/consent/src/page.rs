//! One page's run of the rejecting script as the window drives it: which frames are told to go or stop, when the storage is read, and which hints and answers count.

use std::time::{Duration, Instant};

use berilo_core::site::domain_of;
use url::Url;

use crate::{Hint, Notice, Stored, Watch};

/// The script's first word: it waits for [`GO`].
pub const READY: &str = "ready";
/// Berilo's words to the script: answer the notice, and touch nothing more.
pub const GO: &str = "go";
pub const STOP: &str = "stop";

/// Frames of one page that may run: its own and its consent platform's.
const FRAMES_MAX: usize = 32;
/// How long a run that began may go without saying how it ended.
const RUN_MAX: Duration = Duration::from_secs(15);

/// A document that said [`READY`].
#[derive(Clone, Debug)]
struct Frame<F> {
    id: F,
    /// For a top one, the host it says it is on.
    top: Option<String>,
    /// It was told to go.
    going: bool,
}

/// A tab's page. `F` names a document of it.
#[derive(Clone, Debug)]
pub struct Page<F> {
    /// The committed address; `None` unless it is a web one.
    url: Option<Url>,
    frames: Vec<Frame<F>>,
    watch: Watch,
    read_at: Option<Instant>,
    /// The read under way.
    asked: Option<u32>,
    overdue_at: Option<Instant>,
}

impl<F> Default for Page<F> {
    fn default() -> Self {
        Self {
            url: None,
            frames: Vec::new(),
            watch: Watch::default(),
            read_at: None,
            asked: None,
            overdue_at: None,
        }
    }
}

impl<F: Copy + PartialEq> Page<F> {
    /// The engine's word of where the top frame is.
    pub fn committed(&mut self, url: &str) {
        self.url = Url::parse(url)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"));
    }

    pub fn host(&self) -> Option<&str> {
        self.url.as_ref()?.host_str()
    }

    /// The registrable domain, or the host of an address that has none.
    pub fn site(&self) -> Option<String> {
        let url = self.url.as_ref()?;
        domain_of(url).or_else(|| url.host_str().map(str::to_owned))
    }

    /// The top frame has another document: nothing said of the old one counts.
    /// The frames stay, each to be told again: the new one may have spoken
    /// first, and one that is gone is found out by telling it ([`Self::gone`]).
    pub fn new_document(&mut self) {
        self.forget_result();
        self.frames.iter_mut().for_each(|frame| frame.going = false);
    }

    /// What the site stored is gone, and what was said of it with it.
    pub fn forget_result(&mut self) {
        self.watch = Watch::default();
        (self.read_at, self.asked, self.overdue_at) = (None, None, None);
    }

    /// `frame` runs the script and waits. `top` is the address a top document
    /// says it has: one that is not where the engine says the tab is waits
    /// for that word, so the rule of the site being left never covers it.
    pub fn ready(&mut self, frame: F, top: Option<&str>) {
        if self.frames.iter().any(|f| f.id == frame) || !self.has_room(top.is_some()) {
            return;
        }
        let host = |url| Url::parse(url).ok()?.host_str().map(str::to_owned);
        self.frames.push(Frame {
            id: frame,
            top: top.map(|url| host(url).unwrap_or_default()),
            going: false,
        });
    }

    /// Room for one more frame. A site left to the person is told nothing, so
    /// nothing says which of its documents are gone: with no room the oldest
    /// that waits gives its place, but for the page's own. A new top document
    /// takes any, as all the others are of the page it replaces.
    fn has_room(&mut self, top: bool) -> bool {
        if self.frames.len() < FRAMES_MAX {
            return true;
        }
        let own = self.frames.iter().rposition(|f| f.top.is_some());
        let mut waiting = self.frames.iter().enumerate().filter(|(_, f)| !f.going);
        let oldest = waiting.find(|(at, _)| top || Some(*at) != own);
        let evicted = oldest.map(|(at, _)| at).or(top.then_some(0));
        if let Some(at) = evicted {
            self.frames.remove(at);
        }
        evicted.is_some()
    }

    /// The document of `frame` is no more.
    pub fn gone(&mut self, frame: F) {
        self.frames.retain(|f| f.id != frame);
    }

    /// What to tell which frames, now that the person wants this page's
    /// notices rejected, or does not.
    pub fn direct(&mut self, wanted: bool) -> Vec<(F, &'static str)> {
        if !wanted {
            self.forget_result();
        }
        let host = self.url.as_ref().and_then(Url::host_str);
        let mut words = Vec::new();
        for frame in &mut self.frames {
            let here = frame.top.as_deref().is_none_or(|top| Some(top) == host);
            let go = wanted && here && host.is_some();
            if go != frame.going {
                frame.going = go;
                words.push((frame.id, if go { GO } else { STOP }));
            }
        }
        words
    }

    /// Takes a hint; one of a frame that was not told to go is nothing.
    pub fn hint(&mut self, frame: F, hint: Hint, now: Instant) {
        if !self.frames.iter().any(|f| f.id == frame && f.going) {
            return;
        }
        if hint == Hint::Rejecting && self.watch.shown().is_none() {
            self.overdue_at = Some(now + RUN_MAX);
        }
        if let Some(wait) = self.watch.hint(hint) {
            self.read_at = Some(now + wait);
        }
    }

    /// When [`Self::due`] has something to do next.
    pub fn next(&self) -> Option<Instant> {
        self.read_at.into_iter().chain(self.overdue_at).min()
    }

    /// Whether the storage is to be read now; the answer comes to
    /// [`Self::stored`] with `id`.
    pub fn due(&mut self, id: u32, now: Instant) -> bool {
        if self.overdue_at.take_if(|at| now >= *at).is_some() {
            if let Some(wait) = self.watch.overdue() {
                self.read_at = Some(now + wait);
            }
        }
        let due = self.read_at.take_if(|at| now >= *at).is_some();
        if due {
            self.asked = Some(id);
        }
        due
    }

    /// Takes the answer of read `id`; an earlier document's is nothing.
    pub fn stored(&mut self, id: u32, stored: Stored, now: Instant) {
        if self.asked.take_if(|asked| *asked == id).is_some() {
            self.read_at = self.watch.read(stored).map(|wait| now + wait);
        }
    }

    /// What the shield shows.
    pub fn shown(&self) -> Option<Notice> {
        self.watch.shown()
    }

    /// See [`Watch::take_capsule`].
    pub fn take_capsule(&mut self) -> bool {
        self.watch.take_capsule()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(now: Instant) -> Page<u8> {
        let mut page = Page::default();
        page.committed("https://www.shop.example.org/a");
        page.ready(1, None);
        assert_eq!(page.direct(true), [(1, GO)]);
        page.hint(1, Hint::Rejecting, now);
        page
    }

    /// Reads `stored` each time the page asks, by its own clock.
    fn settle(page: &mut Page<u8>, stored: Stored) -> u32 {
        let mut reads = 0;
        while let Some(at) = page.next() {
            if page.due(reads, at) {
                page.stored(reads, stored, at);
                reads += 1;
            }
        }
        reads
    }

    #[test]
    fn a_site_left_to_the_person_is_not_told_to_go() {
        let now = Instant::now();
        let mut page = Page::default();
        page.committed("https://shop.example.org/");
        page.ready(1, None);
        assert!(page.direct(false).is_empty());
        page.hint(1, Hint::Sent, now);
        assert_eq!((page.shown(), page.next()), (None, None));
        // Wanted after all: the frame was waiting.
        assert_eq!(page.direct(true), [(1, GO)]);
        assert!(page.direct(true).is_empty(), "told once");
    }

    #[test]
    fn a_page_that_speaks_before_its_commit_waits_for_it() {
        let mut page = Page::default();
        page.committed("https://old.example/");
        page.ready(1, Some("https://new.example/a"));
        // The old site's rule is not the new one's.
        assert!(page.direct(true).is_empty());
        page.committed("https://new.example/a");
        assert!(page.direct(false).is_empty());
        page.new_document();
        assert_eq!(page.direct(true), [(1, GO)]);
        // Left: whatever still runs of it stops.
        page.committed("https://third.example/");
        assert_eq!(page.direct(true), [(1, STOP)]);
    }

    #[test]
    fn documents_left_to_the_person_leave_room_for_the_next_site() {
        // The new document's word comes after its commit, or before it.
        for early in [false, true] {
            let mut page = Page::default();
            for document in 0..40 {
                page.committed("https://hand.example/");
                page.new_document();
                page.ready(document, Some("https://hand.example/"));
                page.ready(100 + document, None);
                assert!(page.direct(false).is_empty());
            }
            if early {
                page.ready(99, Some("https://shop.example.org/"));
                assert!(page.direct(false).is_empty());
            }
            page.committed("https://shop.example.org/");
            page.new_document();
            if !early {
                page.ready(99, Some("https://shop.example.org/"));
            }
            let told = page.direct(true);
            assert!(told.contains(&(99, GO)), "early {early}: {told:?}");
        }
    }

    #[test]
    fn a_page_full_of_frames_keeps_its_own_place_and_yields_to_the_next() {
        let mut page = Page::default();
        page.committed("https://hand.example/");
        page.ready(0, Some("https://hand.example/"));
        (1..=100).for_each(|frame| page.ready(frame, None));
        let told = page.direct(true);
        assert_eq!(told.len(), FRAMES_MAX);
        assert!(told.contains(&(0, GO)), "{told:?}");
        // All of them run: one more frame waits for nothing, a page does.
        page.ready(101, None);
        assert!(page.direct(true).is_empty());
        page.ready(102, Some("https://shop.example.org/"));
        page.committed("https://shop.example.org/");
        page.new_document();
        assert!(page.direct(true).contains(&(102, GO)));
    }

    #[test]
    fn turned_off_under_way_it_stops_and_shows_nothing() {
        let now = Instant::now();
        let mut page = page(now);
        assert_eq!(page.shown(), Some(Notice::Rejecting));
        page.hint(1, Hint::Sent, now);
        assert_eq!(page.direct(false), [(1, STOP)]);
        page.hint(1, Hint::Sent, now);
        assert_eq!((page.shown(), page.next()), (None, None));
    }

    #[test]
    fn an_earlier_documents_answer_is_nothing() {
        let now = Instant::now();
        let mut page = page(now);
        page.hint(1, Hint::Sent, now);
        let Some(at) = page.next() else {
            unreachable!("a read is due");
        };
        assert!(!page.due(7, now), "the site has had no time to write");
        assert!(page.due(7, at));
        page.new_document();
        assert_eq!(page.host(), Some("www.shop.example.org"));
        page.ready(2, None);
        assert_eq!(page.direct(true), [(1, GO), (2, GO)]);
        page.gone(1);
        page.hint(1, Hint::Sent, at);
        assert_eq!(page.next(), None, "the old document's hint");
        page.hint(2, Hint::Sent, at);
        page.stored(7, Stored::Accepted, at);
        assert_eq!(page.shown(), Some(Notice::Rejecting));
        assert_eq!(settle(&mut page, Stored::Rejected), 2);
        assert_eq!(page.shown(), Some(Notice::Rejected));
    }

    #[test]
    fn a_run_that_never_ends_is_read_after_its_time() {
        let now = Instant::now();
        let mut page = page(now);
        assert_eq!(page.next(), Some(now + RUN_MAX));
        settle(&mut page, Stored::Nothing);
        assert_eq!(page.shown(), Some(Notice::NotChecked));
        assert!(!page.take_capsule());
    }

    #[test]
    fn a_page_of_endless_frames_and_hints_asks_for_little() {
        let now = Instant::now();
        let mut page = Page::default();
        page.committed("https://shop.example.org/");
        (0..=u8::MAX).for_each(|frame| page.ready(frame, None));
        assert_eq!(page.direct(true).len(), FRAMES_MAX);
        let mut reads = 0;
        for _ in 0..100 {
            page.hint(u8::MAX, Hint::Sent, now);
            reads += settle(&mut page, Stored::Nothing);
        }
        assert!((1..=12).contains(&reads), "{reads}");
    }

    #[test]
    fn only_a_web_address_has_a_site() {
        let mut page = Page::<u8>::default();
        for (url, site) in [
            ("https://www.shop.example.org/", Some("example.org")),
            ("http://127.0.0.1:8080/", Some("127.0.0.1")),
            ("file:///etc/passwd", None),
            ("about:blank", None),
        ] {
            page.committed(url);
            assert_eq!(page.site().as_deref(), site, "{url}");
        }
    }
}
