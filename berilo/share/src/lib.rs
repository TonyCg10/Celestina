//! Screen share by Berilo's own capture (threat model 6.4): the page's
//! `getDisplayMedia` asks, the checks below run in order, the person is
//! asked every time, then the ScreenCast portal. Pure: the window runs the
//! [`Out`]s (`capture` for the portal and the child, `transport` for the
//! frames).

pub mod capture;
pub mod transport;

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use berilo_core::site;
use berilo_engine::{bridge::FrameRef, ViewId};
use url::Url;

/// Real input to the view must be this recent.
pub const GESTURE_WINDOW: Duration = Duration::from_secs(5);
/// Refusals in one visit after which requests are rejected unasked.
pub const MAX_REFUSALS: u32 = 2;

/// What the page's request knows of the tab, from the window.
#[derive(Clone, Debug)]
pub struct Tab {
    pub top_url: String,
    pub visible: bool,
    pub input_at: Option<Instant>,
}

/// What the window does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    /// `display-answer` refused to the frame; no portal call.
    Reject { view: ViewId, frame: String },
    /// Sheet 5A for screen share (no "always").
    Ask {
        view: ViewId,
        frame: String,
        site: String,
    },
    /// Open the portal and the capture for the frame.
    Start { view: ViewId, frame: String },
    /// End the capture and the portal session; `display-end` to the frame.
    Stop { view: ViewId, frame: String },
}

#[derive(Debug, Default)]
struct ViewShare {
    /// The frame whose request waits on the sheet or the portal.
    pending: Option<String>,
    refusals: u32,
    /// The frame receiving frames.
    live: Option<String>,
}

#[derive(Debug, Default)]
pub struct Shares {
    /// The person's settings: reject every request, and reject after this
    /// many refusals if that is fewer than [`MAX_REFUSALS`].
    blocked: bool,
    silence_after: Option<u32>,
    views: HashMap<ViewId, ViewShare>,
}

fn frame_site(url: &str) -> Option<String> {
    Url::parse(url).ok().and_then(|u| site::site_of(&u))
}

impl Shares {
    /// A share already running goes on until it ends.
    pub fn set_rules(&mut self, blocked: bool, silence_after: Option<u32>) {
        self.blocked = blocked;
        self.silence_after = silence_after;
    }

    /// The page asked (`display-media`).
    pub fn request(&mut self, view: ViewId, frame: &FrameRef, tab: &Tab, now: Instant) -> Vec<Out> {
        let reject = vec![Out::Reject {
            view,
            frame: frame.id.clone(),
        }];
        if self.blocked {
            return reject;
        }
        let refusals = self
            .silence_after
            .map_or(MAX_REFUSALS, |n| n.min(MAX_REFUSALS));
        let state = self.views.entry(view).or_default();
        let gesture = tab
            .input_at
            .is_some_and(|at| now.saturating_duration_since(at) <= GESTURE_WINDOW);
        let top = Url::parse(&tab.top_url).ok();
        let https = top.as_ref().is_some_and(|u| u.scheme() == "https");
        let top_site = top.as_ref().and_then(site::site_of);
        let same_site = frame.main || (top_site.is_some() && frame_site(&frame.url) == top_site);
        if !gesture
            || !tab.visible
            || !https
            || !same_site
            || state.pending.is_some()
            || state.live.is_some()
        {
            return reject;
        }
        if state.refusals >= refusals {
            return reject;
        }
        let Some(site) = top_site else { return reject };
        state.pending = Some(frame.id.clone());
        vec![Out::Ask {
            view,
            frame: frame.id.clone(),
            site,
        }]
    }

    /// The person answered the sheet.
    pub fn answered(&mut self, view: ViewId, frame: &str, granted: bool) -> Vec<Out> {
        let Some(state) = self.views.get_mut(&view) else {
            return Vec::new();
        };
        if state.pending.as_deref() != Some(frame) {
            return Vec::new();
        }
        if !granted {
            state.pending = None;
            state.refusals = state.refusals.saturating_add(1);
            return vec![Out::Reject {
                view,
                frame: frame.to_owned(),
            }];
        }
        vec![Out::Start {
            view,
            frame: frame.to_owned(),
        }]
    }

    /// The portal answered: the share runs, or the person cancelled there.
    pub fn started(&mut self, view: ViewId, ok: bool) -> Vec<Out> {
        let Some(state) = self.views.get_mut(&view) else {
            return Vec::new();
        };
        let Some(frame) = state.pending.take() else {
            return Vec::new();
        };
        if ok {
            state.live = Some(frame);
            Vec::new()
        } else {
            vec![Out::Reject { view, frame }]
        }
    }

    /// The frame receiving the view's share.
    pub fn live(&self, view: ViewId) -> Option<&str> {
        self.views.get(&view).and_then(|s| s.live.as_deref())
    }

    /// Views sharing now, for the indicators.
    pub fn sharing(&self) -> impl Iterator<Item = ViewId> + '_ {
        self.views
            .iter()
            .filter(|(_, s)| s.live.is_some())
            .map(|(v, _)| *v)
    }

    /// The page stopped its track, the indicator was clicked or the
    /// capture ended on its own.
    pub fn stop(&mut self, view: ViewId) -> Vec<Out> {
        let Some(state) = self.views.get_mut(&view) else {
            return Vec::new();
        };
        let mut outs = Vec::new();
        if let Some(frame) = state.live.take() {
            outs.push(Out::Stop { view, frame });
        }
        if let Some(frame) = state.pending.take() {
            outs.push(Out::Stop { view, frame });
        }
        outs
    }

    /// The top frame committed a navigation: the share ends and the visit's
    /// refusals reset.
    pub fn committed(&mut self, view: ViewId) -> Vec<Out> {
        let outs = self.stop(view);
        self.views.remove(&view);
        outs
    }

    /// The tab closed, slept or its renderer crashed.
    pub fn gone(&mut self, view: ViewId) -> Vec<Out> {
        self.committed(view)
    }

    /// The session locked or Berilo exits: every share ends.
    pub fn stop_all(&mut self) -> Vec<Out> {
        let views: Vec<ViewId> = self.views.keys().copied().collect();
        views.into_iter().flat_map(|v| self.stop(v)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: ViewId = ViewId(1);

    fn main_frame() -> FrameRef {
        FrameRef {
            id: "m".into(),
            url: "https://meet.example/abc".into(),
            main: true,
        }
    }

    fn tab(now: Instant) -> Tab {
        Tab {
            top_url: "https://meet.example/abc".into(),
            visible: true,
            input_at: Some(now),
        }
    }

    fn asked(s: &mut Shares, now: Instant) -> bool {
        matches!(
            s.request(V, &main_frame(), &tab(now), now).as_slice(),
            [Out::Ask { .. }]
        )
    }

    #[test]
    fn display_media_requires_gesture() {
        let mut s = Shares::default();
        let now = Instant::now();
        let mut t = tab(now);
        t.input_at = None;
        assert!(matches!(
            s.request(V, &main_frame(), &t, now).as_slice(),
            [Out::Reject { .. }]
        ));
        t.input_at = Some(now);
        let later = now + GESTURE_WINDOW + Duration::from_millis(1);
        assert!(matches!(
            s.request(V, &main_frame(), &t, later).as_slice(),
            [Out::Reject { .. }]
        ));
    }

    #[test]
    fn display_media_requires_permission() {
        let mut s = Shares::default();
        let now = Instant::now();
        assert!(asked(&mut s, now));
        // No portal before the sheet's yes.
        assert!(matches!(
            s.answered(V, "m", false).as_slice(),
            [Out::Reject { .. }]
        ));
        assert!(asked(&mut s, now));
        assert!(matches!(
            s.answered(V, "m", true).as_slice(),
            [Out::Start { .. }]
        ));
    }

    #[test]
    fn display_media_always_prompts() {
        let mut s = Shares::default();
        let now = Instant::now();
        assert!(asked(&mut s, now));
        s.answered(V, "m", true);
        s.started(V, true);
        s.stop(V);
        assert!(
            asked(&mut s, now),
            "a granted share does not skip the next sheet"
        );
    }

    #[test]
    fn two_refusals_reject_unasked() {
        let mut s = Shares::default();
        let now = Instant::now();
        for _ in 0..MAX_REFUSALS {
            assert!(asked(&mut s, now));
            s.answered(V, "m", false);
        }
        assert!(!asked(&mut s, now));
        s.committed(V);
        assert!(asked(&mut s, now), "a new visit asks again");
    }

    #[test]
    fn blocked_rejects_before_any_sheet_or_portal() {
        let mut s = Shares::default();
        let now = Instant::now();
        s.set_rules(true, None);
        assert_eq!(
            s.request(V, &main_frame(), &tab(now), now),
            vec![Out::Reject {
                view: V,
                frame: "m".into()
            }]
        );
        assert_eq!(s.started(V, true), vec![], "nothing waits on a portal");
        s.set_rules(false, None);
        assert!(asked(&mut s, now));
    }

    #[test]
    fn the_setting_can_only_silence_sooner() {
        let now = Instant::now();
        for (setting, sheets) in [(Some(1), 1), (Some(3), 2), (None, 2)] {
            let mut s = Shares::default();
            s.set_rules(false, setting);
            for _ in 0..sheets {
                assert!(asked(&mut s, now));
                s.answered(V, "m", false);
            }
            assert!(!asked(&mut s, now), "{setting:?}");
        }
    }

    #[test]
    fn cross_site_frame_cannot_share() {
        let mut s = Shares::default();
        let now = Instant::now();
        let other = FrameRef {
            id: "x".into(),
            url: "https://evil.example/".into(),
            main: false,
        };
        assert!(matches!(
            s.request(V, &other, &tab(now), now).as_slice(),
            [Out::Reject { .. }]
        ));
        let same = FrameRef {
            id: "y".into(),
            url: "https://cdn.meet.example/".into(),
            main: false,
        };
        assert!(matches!(
            s.request(V, &same, &tab(now), now).as_slice(),
            [Out::Ask { .. }]
        ));
    }

    #[test]
    fn hidden_or_plain_http_tab_rejected() {
        let mut s = Shares::default();
        let now = Instant::now();
        let mut t = tab(now);
        t.visible = false;
        assert!(matches!(
            s.request(V, &main_frame(), &t, now).as_slice(),
            [Out::Reject { .. }]
        ));
        let mut t = tab(now);
        t.top_url = "http://meet.example/".into();
        assert!(matches!(
            s.request(V, &main_frame(), &t, now).as_slice(),
            [Out::Reject { .. }]
        ));
    }

    #[test]
    fn one_request_pending_per_tab() {
        let mut s = Shares::default();
        let now = Instant::now();
        assert!(asked(&mut s, now));
        assert!(!asked(&mut s, now));
    }

    fn live(s: &mut Shares) {
        let now = Instant::now();
        assert!(asked(s, now));
        s.answered(V, "m", true);
        s.started(V, true);
        assert_eq!(s.live(V), Some("m"));
    }

    #[test]
    fn track_stop_ends_portal_session() {
        let mut s = Shares::default();
        live(&mut s);
        assert_eq!(
            s.stop(V),
            vec![Out::Stop {
                view: V,
                frame: "m".into()
            }]
        );
        assert_eq!(s.live(V), None);
    }

    #[test]
    fn navigation_ends_capture() {
        let mut s = Shares::default();
        live(&mut s);
        assert_eq!(
            s.committed(V),
            vec![Out::Stop {
                view: V,
                frame: "m".into()
            }]
        );
    }

    #[test]
    fn session_lock_ends_capture() {
        let mut s = Shares::default();
        live(&mut s);
        assert_eq!(
            s.stop_all(),
            vec![Out::Stop {
                view: V,
                frame: "m".into()
            }]
        );
        assert_eq!(s.sharing().count(), 0);
    }

    #[test]
    fn portal_cancel_rejects_the_page() {
        let mut s = Shares::default();
        assert!(asked(&mut s, Instant::now()));
        s.answered(V, "m", true);
        assert_eq!(
            s.started(V, false),
            vec![Out::Reject {
                view: V,
                frame: "m".into()
            }]
        );
    }
}
