//! The tray chevron's peek (CEL-D-034): which arrived app it shows, for how
//! long, and what waits behind it. The Island ticks it with its frame and
//! wakes when it asks to; the chevron draws what it shows.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::tray::ItemId;

/// How long one app shows.
pub const PEEK: Duration = Duration::from_millis(2800);
/// The chevron's rest between two apps.
pub const PEEK_GAP: Duration = Duration::from_millis(350);
/// The most apps waiting behind the one shown.
pub const MAX_WAITING: usize = 4;

/// One output's peek.
#[derive(Debug, Default)]
pub struct TrayPeek {
    /// The app shown and until when.
    shown: Option<(ItemId, Instant)>,
    /// The last app shown, which fades out once its time is up.
    last: Option<ItemId>,
    /// Until when the chevron rests after a peek.
    rest_until: Option<Instant>,
    waiting: VecDeque<ItemId>,
}

impl TrayPeek {
    /// `item` arrived: it waits its turn, unless it already shows or waits
    /// or [`MAX_WAITING`] do. The next [`TrayPeek::tick`] may show it.
    pub fn push(&mut self, item: ItemId) {
        let known = self.shown() == Some(&item) || self.waiting.contains(&item);
        if !known && self.waiting.len() < MAX_WAITING {
            self.waiting.push_back(item);
        }
    }

    /// Drops every app `keep` refuses (it left the tray or the hidden list).
    /// Whether what shows changed.
    pub fn retain(&mut self, keep: impl Fn(&ItemId) -> bool, now: Instant) -> bool {
        self.waiting.retain(|item| keep(item));
        if self.shown.as_ref().is_some_and(|(item, _)| !keep(item)) {
            self.rest(now);
            return true;
        }
        false
    }

    /// Ends the peek and forgets what waits. Whether what shows changed.
    pub fn clear(&mut self) -> bool {
        self.waiting.clear();
        self.rest_until = None;
        self.shown.take().is_some()
    }

    /// Ends a peek whose time is up and shows the next app once the chevron
    /// has rested. Whether what shows changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        let mut changed = false;
        if self.shown.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.rest(now);
            changed = true;
        }
        if self.shown.is_none() && self.rest_until.is_none_or(|until| now >= until) {
            if let Some(item) = self.waiting.pop_front() {
                self.last = Some(item.clone());
                self.shown = Some((item, now + PEEK));
                self.rest_until = None;
                changed = true;
            }
        }
        changed
    }

    fn rest(&mut self, now: Instant) {
        self.shown = None;
        self.rest_until = Some(now + PEEK_GAP);
    }

    /// The app the chevron shows.
    #[must_use]
    pub fn shown(&self) -> Option<&ItemId> {
        self.shown.as_ref().map(|(item, _)| item)
    }

    /// What the chevron draws: the app shown, or the last one while it is no
    /// longer shown, and whether it shows now.
    #[must_use]
    pub fn face(&self) -> Option<(&ItemId, bool)> {
        match &self.shown {
            Some((item, _)) => Some((item, true)),
            None => self.last.as_ref().map(|item| (item, false)),
        }
    }

    /// How long until [`TrayPeek::tick`] has something to do; `None` while
    /// nothing shows or waits.
    #[must_use]
    pub fn wake(&self, now: Instant) -> Option<Duration> {
        let at = match &self.shown {
            Some((_, until)) => *until,
            None if self.waiting.is_empty() => return None,
            None => self.rest_until.unwrap_or(now),
        };
        Some(at.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u32) -> ItemId {
        ItemId {
            bus_name: format!(":1.{n}"),
            path: "/StatusNotifierItem".to_owned(),
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_peek_shows_2800_ms_then_the_next_after_350() {
        let t = Instant::now();
        let mut peek = TrayPeek::default();
        peek.push(id(1));
        peek.push(id(2));
        assert_eq!(peek.shown(), None, "the frame shows it");
        assert!(peek.tick(t));
        assert_eq!(peek.shown(), Some(&id(1)));
        assert_eq!(peek.wake(t), Some(ms(2800)));
        assert!(!peek.tick(t + ms(2799)));
        assert!(peek.tick(t + ms(2800)));
        assert_eq!(peek.shown(), None);
        assert_eq!(peek.wake(t + ms(2800)), Some(ms(350)));
        assert!(!peek.tick(t + ms(3149)));
        assert!(peek.tick(t + ms(3150)));
        assert_eq!(peek.shown(), Some(&id(2)));
    }

    #[test]
    fn an_idle_peek_wants_no_wake() {
        let t = Instant::now();
        let mut peek = TrayPeek::default();
        assert_eq!(peek.wake(t), None);
        peek.push(id(1));
        peek.tick(t);
        peek.tick(t + PEEK);
        assert_eq!(peek.wake(t + PEEK), None);
        assert!(!peek.tick(t + PEEK + ms(5000)));
    }

    #[test]
    fn an_app_that_comes_after_the_rest_shows_at_once() {
        let t = Instant::now();
        let mut peek = TrayPeek::default();
        peek.push(id(1));
        peek.tick(t);
        peek.tick(t + PEEK);
        peek.push(id(2));
        assert!(peek.tick(t + PEEK + ms(1000)));
        assert_eq!(peek.shown(), Some(&id(2)));
    }

    #[test]
    fn a_departed_app_is_dropped_waiting_or_shown() {
        let t = Instant::now();
        let mut peek = TrayPeek::default();
        for n in 1..=3 {
            peek.push(id(n));
        }
        peek.tick(t);
        assert!(!peek.retain(|i| *i != id(2), t), "what shows stays");
        assert!(peek.retain(|i| *i != id(1), t + ms(100)));
        assert_eq!(peek.shown(), None);
        peek.tick(t + ms(450));
        assert_eq!(peek.shown(), Some(&id(3)));
    }

    #[test]
    fn no_more_than_four_wait_and_none_twice() {
        let t = Instant::now();
        let mut peek = TrayPeek::default();
        peek.push(id(0));
        peek.tick(t);
        peek.push(id(0));
        for n in 1..=9 {
            peek.push(id(n));
            peek.push(id(n));
        }
        assert_eq!(peek.waiting.len(), MAX_WAITING);
        assert_eq!(peek.waiting.front(), Some(&id(1)));
    }

    #[test]
    fn the_face_keeps_the_last_app_once_it_stops_showing() {
        let t = Instant::now();
        let mut peek = TrayPeek::default();
        assert_eq!(peek.face(), None);
        peek.push(id(1));
        peek.tick(t);
        assert_eq!(peek.face(), Some((&id(1), true)));
        peek.tick(t + PEEK);
        assert_eq!(peek.face(), Some((&id(1), false)));
    }

    #[test]
    fn clearing_ends_what_shows_and_what_waits() {
        let t = Instant::now();
        let mut peek = TrayPeek::default();
        assert!(!peek.clear());
        peek.push(id(1));
        peek.push(id(2));
        peek.tick(t);
        assert!(peek.clear());
        assert_eq!((peek.shown(), peek.wake(t)), (None, None));
    }
}
