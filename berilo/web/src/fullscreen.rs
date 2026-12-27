//! Full screen a page asked for (threat model 5.3): who holds it, when it may
//! start and what ends it. The window and the engine follow this state.

use std::time::{Duration, Instant};

use berilo_core::site::site_of;
use berilo_engine::seam::ViewId;

use crate::{hover::HOST_CHARS, web_inside};

/// How long the notice naming the site stays.
pub const NOTICE_FOR: Duration = Duration::from_secs(3);

struct Held {
    view: ViewId,
    /// The host of the committed URL the notice names.
    host: String,
    /// The registrable domain; a navigation to another one ends it.
    site: String,
    notice_until: Instant,
    /// The compositor has said the window fills the screen.
    expanded: bool,
}

/// One window's full screen, at most one view at a time.
#[derive(Default)]
pub struct Fullscreen {
    held: Option<Held>,
    /// The compositor's last word on the window.
    window_full: bool,
    /// The view the compositor took out, until its page says so too.
    dropped: Option<ViewId>,
}

/// (what a navigation is compared by, what the notice names); `None` for an
/// address the notice could not name.
fn site_and_host(address: &str) -> Option<(String, String)> {
    if address.starts_with("file:") {
        return Some(("file:".to_owned(), "file:".to_owned()));
    }
    let url = web_inside(address)?;
    let shown = berilo_core::url_display::display(&url, &Default::default());
    // Subdomains are cut so the domain and how to leave stay on screen.
    let (prefix, site, _) = shown.fitted(HOST_CHARS);
    let host = format!("{prefix}{site}");
    let site = site_of(&url).unwrap_or_else(|| host.clone());
    (!host.is_empty()).then_some((site, host))
}

impl Fullscreen {
    /// The view that fills the screen.
    pub fn view(&self) -> Option<ViewId> {
        self.held.as_ref().map(|h| h.view)
    }

    /// The page of `view`, committed at `url`, asks for the screen. `real`:
    /// real input reached that view within the last 5 s. False refuses.
    pub fn enter(&mut self, view: ViewId, url: &str, real: bool, now: Instant) -> bool {
        let Some((site, host)) = site_and_host(url).filter(|_| real) else {
            return false;
        };
        self.dropped = None;
        self.held = Some(Held {
            view,
            host,
            site,
            notice_until: now + NOTICE_FOR,
            expanded: self.window_full,
        });
        true
    }

    /// Ends it; the view it held, which the caller takes out of full screen.
    pub fn leave(&mut self) -> Option<ViewId> {
        self.held.take().map(|h| h.view)
    }

    /// The compositor's word on the window's full screen. True when it took the window out
    /// after having put it in.
    pub fn taken_out(&mut self, expanded: bool) -> bool {
        self.window_full = expanded;
        let Some(held) = &mut self.held else {
            return false;
        };
        let was = held.expanded;
        held.expanded = expanded;
        was && !expanded
    }

    /// Ends it when the compositor took the window out; the view it held.
    pub fn drop_out(&mut self, expanded: bool) -> Option<ViewId> {
        let view = self.taken_out(expanded).then(|| self.leave()).flatten();
        self.dropped = view.or(self.dropped);
        view
    }

    /// Whether `view` was dropped that way and now says it left: the window is
    /// then asked out again, in case a request of ours was still on its way.
    pub fn owes_unset(&mut self, view: ViewId) -> bool {
        self.dropped.take_if(|dropped| *dropped == view).is_some()
    }

    /// Whether the top frame of `view` committing `url` ends it.
    pub fn leaves_on_commit(&self, view: ViewId, url: &str) -> bool {
        self.held.as_ref().is_some_and(|h| {
            h.view == view && site_and_host(url).is_none_or(|(site, _)| site != h.site)
        })
    }

    /// Whether what the window shows now ends it: `front` is the view in the
    /// window, `covered` whether something of Berilo takes the page's place
    /// or sits over it.
    pub fn must_leave(&self, front: Option<ViewId>, covered: bool) -> bool {
        self.held
            .as_ref()
            .is_some_and(|h| covered || Some(h.view) != front)
    }

    /// The host the notice names, while it shows.
    pub fn notice(&self, now: Instant) -> Option<&str> {
        self.held
            .as_ref()
            .filter(|h| now < h.notice_until)
            .map(|h| h.host.as_str())
    }

    /// When the notice goes.
    pub fn notice_left(&self, now: Instant) -> Option<Duration> {
        self.held
            .as_ref()
            .map(|h| h.notice_until.saturating_duration_since(now))
            .filter(|d| !d.is_zero())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://video.example.com/watch?v=1";

    fn on(now: Instant) -> Fullscreen {
        let mut f = Fullscreen::default();
        assert!(f.enter(ViewId(1), URL, true, now));
        f
    }

    #[test]
    fn refused_without_real_input() {
        let mut f = Fullscreen::default();
        assert!(!f.enter(ViewId(1), URL, false, Instant::now()));
        assert_eq!(f.view(), None);
    }

    #[test]
    fn the_notice_names_the_committed_host_for_three_seconds() {
        let now = Instant::now();
        let f = on(now);
        assert_eq!(f.notice(now), Some("video.example.com"));
        assert_eq!(f.notice(now + NOTICE_FOR), None);
        assert_eq!(f.notice_left(now + NOTICE_FOR), None);
    }

    #[test]
    fn every_page_in_full_screen_is_named() {
        let now = Instant::now();
        let mut f = Fullscreen::default();
        assert!(f.enter(ViewId(1), "blob:https://evil.example/1-2", true, now));
        assert_eq!(f.notice(now), Some("evil.example"));
        assert!(f.leaves_on_commit(ViewId(1), "blob:https://other.org/3"));
        assert!(f.leaves_on_commit(ViewId(1), "data:text/html,x"));
        for nameless in ["blob:null/1-2", "data:text/html,x", "about:blank"] {
            assert!(!Fullscreen::default().enter(ViewId(1), nameless, true, now));
        }
        let long = format!("https://{}bank.example/", "secure-login.".repeat(18));
        assert!(f.enter(ViewId(1), &long, true, now));
        let host = f.notice(now).unwrap_or_default();
        assert!(host.ends_with("bank.example") && host.chars().count() <= HOST_CHARS);
    }

    #[test]
    fn a_window_already_full_screen_can_still_be_taken_out() {
        let mut f = Fullscreen::default();
        f.taken_out(true);
        assert!(f.enter(ViewId(1), URL, true, Instant::now()));
        assert!(f.taken_out(false));
    }

    #[test]
    fn what_leaves_it() {
        let now = Instant::now();
        let f = on(now);
        assert!(!f.must_leave(Some(ViewId(1)), false));
        assert!(f.must_leave(Some(ViewId(2)), false), "another tab");
        assert!(f.must_leave(None, false), "the tab closed");
        assert!(f.must_leave(Some(ViewId(1)), true), "a sheet");
        assert!(!f.leaves_on_commit(ViewId(1), "https://www.example.com/next"));
        assert!(f.leaves_on_commit(ViewId(1), "https://other.org/"));
        assert!(!f.leaves_on_commit(ViewId(2), "https://other.org/"));
    }

    #[test]
    fn the_compositor_takes_it_out_only_after_putting_it_in() {
        let mut f = on(Instant::now());
        assert!(!f.taken_out(false), "a configure before ours");
        assert!(!f.taken_out(true));
        assert!(f.taken_out(false));
        assert_eq!(f.leave(), Some(ViewId(1)));
        assert_eq!(f.leave(), None);
    }

    #[test]
    fn a_page_the_compositor_dropped_asks_the_window_out_once() {
        let mut f = on(Instant::now());
        f.taken_out(true);
        assert_eq!(f.drop_out(false), Some(ViewId(1)));
        assert!(!f.owes_unset(ViewId(2)));
        assert!(f.owes_unset(ViewId(1)));
        assert!(!f.owes_unset(ViewId(1)));
    }
}
