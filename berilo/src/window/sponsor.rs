//! The window's side of SponsorBlock: which watch page each view shows, the one request for its video, and what the page is told to skip (threat model 6.10).

use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};

use berilo_engine::{
    bridge::FieldRect,
    world::{Feature, FrameId, Frames, Script},
    EngineEvent, FetchError, FetchId, ViewId,
};
use berilo_sponsor::{segments, text, Command, Report, VideoId, MAX_ANSWER, TIMEOUT};
use celestina_app::AppCx;

use super::{Browser, Host};
use crate::{copy, web::sponsor_capsule::SHOWN_FOR};

/// Videos whose answer is kept; past that the memory starts again.
const CACHE_MAX: usize = 128;

static SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    let feature = Feature::Sponsor;
    let source = berilo_sponsor::script(feature.report(), feature.hear());
    Script::new(feature, Frames::Top, source)
});

#[derive(Default)]
struct Page {
    armed: bool,
    /// The committed address, kept with the switch off too.
    url: String,
    /// The document whose script spoke last.
    frame: Option<FrameId>,
    /// How long the committed video is, once the script said.
    duration: Option<f64>,
}

/// Every window's watch pages, and what the service answered in this run.
/// Nothing of it goes to disk.
#[derive(Default)]
pub(super) struct Sponsor {
    pages: HashMap<ViewId, Page>,
    /// Answers by video id; a failed request keeps an empty one.
    answers: HashMap<String, Vec<u8>>,
    asked: HashMap<FetchId, VideoId>,
    /// That the service does not answer was said.
    silent_said: bool,
}

impl<E: Host> Browser<E> {
    /// Gives the script to every view that has none yet; none with the switch
    /// off.
    pub(super) fn arm_sponsor(&mut self) {
        if !self.settings.skip_sponsors {
            return;
        }
        let tabs = std::iter::once(&self.tabs).chain(self.parked.iter().map(|p| &p.tabs));
        let mut new = Vec::new();
        for view in tabs.flat_map(|tabs| tabs.live_views()) {
            let page = self.sponsor.pages.entry(view).or_default();
            if !std::mem::replace(&mut page.armed, true) {
                new.push(view);
            }
        }
        for view in new {
            self.engine.world(view, &SCRIPT);
            // A document that ran it before does not run it again.
            self.sponsor_send(view, Command::Check);
        }
    }

    fn sponsor_send(&mut self, view: ViewId, command: Command<'_>) {
        let Some(page) = self.sponsor.pages.get_mut(&view) else {
            return;
        };
        let Some(frame) = page.frame else {
            return;
        };
        let text = text(command);
        if !self.engine.world_send(view, frame, Feature::Sponsor, &text) {
            (page.frame, page.duration) = (None, None);
        }
    }

    /// The view's address or document changed: what was known of its video is
    /// gone, and the script says it again.
    fn sponsor_moved(&mut self, view: ViewId) {
        if let Some(page) = self.sponsor.pages.get_mut(&view) {
            page.duration = None;
        }
        self.ui.web.sponsor.forget(view);
        if self.settings.skip_sponsors {
            self.sponsor_send(view, Command::Stop);
            self.sponsor_send(view, Command::Check);
        }
    }

    pub(super) fn sponsor_heard(&mut self, event: &EngineEvent, now: Instant) {
        match event {
            EngineEvent::Url { view, url } => {
                let page = self.sponsor.pages.entry(*view).or_default();
                let video = VideoId::from_watch_url;
                let same = video(&page.url) == video(url);
                page.url.clone_from(url);
                if !same {
                    self.sponsor_moved(*view);
                }
            }
            EngineEvent::CertState { view, .. } => self.sponsor_moved(*view),
            EngineEvent::World { view, said } if said.feature == Feature::Sponsor => {
                if !self.settings.skip_sponsors || !said.frame.top {
                    return;
                }
                let page = self.sponsor.pages.entry(*view).or_default();
                page.frame = Some(said.frame.id);
                match Report::parse(&said.text) {
                    Some(Report::Video { id, duration }) => {
                        self.sponsor_video(*view, &id, duration);
                    }
                    Some(Report::Skipped { seconds, rect }) => {
                        let [x, y, w, h] = rect;
                        let front =
                            self.active_view() == Some(*view) && self.front_view() == Some(*view);
                        let watch = VideoId::from_watch_url(&page_url(&self.sponsor, *view));
                        if let (true, Some(_), Some(rect)) =
                            (front, watch, FieldRect::clamped(x, y, w, h))
                        {
                            self.ui.web.sponsor.show(*view, seconds, rect, now);
                            self.redraw_due = true;
                            // A little over, or the capsule is not yet done as
                            // it fires.
                            self.wake_after(SHOWN_FOR + Duration::from_millis(20));
                        }
                    }
                    None => {}
                }
            }
            EngineEvent::Closed { view } => {
                self.sponsor.pages.remove(view);
                self.ui.web.sponsor.forget(*view);
            }
            _ => {}
        }
    }

    /// The script says a video is on. Only the one of the committed address
    /// is asked about.
    fn sponsor_video(&mut self, view: ViewId, said: &str, duration: f64) {
        let url = page_url(&self.sponsor, view);
        let Some(request) = berilo_sponsor::request(self.settings.skip_sponsors, &url) else {
            return;
        };
        if request.id.as_str() != said {
            return;
        }
        if let Some(page) = self.sponsor.pages.get_mut(&view) {
            page.duration = Some(duration);
        }
        if self.sponsor.answers.contains_key(said) {
            self.sponsor_tell(view);
        } else if !self.sponsor.asked.values().any(|id| *id == request.id) {
            let fetch = self.engine.fetch_pinned(&request.url, MAX_ANSWER, TIMEOUT);
            self.sponsor.asked.insert(fetch, request.id);
        }
    }

    /// Sends the view's video its stretches, if the answer is here.
    fn sponsor_tell(&mut self, view: ViewId) {
        let Some(page) = self.sponsor.pages.get(&view) else {
            return;
        };
        let (Some(id), Some(duration)) = (VideoId::from_watch_url(&page.url), page.duration) else {
            return;
        };
        let Some(answer) = self.sponsor.answers.get(id.as_str()) else {
            return;
        };
        let found = segments(answer, &id, duration);
        if !found.is_empty() {
            self.sponsor_send(view, Command::Skip(&id, &found));
        }
    }

    /// True when the fetch was SponsorBlock's.
    pub(super) fn sponsor_fetched(
        &mut self,
        fetch: FetchId,
        result: &Result<Vec<u8>, FetchError>,
    ) -> bool {
        let Some(id) = self.sponsor.asked.remove(&fetch) else {
            return false;
        };
        let answer = match result {
            Ok(bytes) => bytes.clone(),
            // No video of that prefix has any.
            Err(FetchError::Status(404)) => Vec::new(),
            Err(_) => {
                if !std::mem::replace(&mut self.sponsor.silent_said, true) {
                    let words = copy::SPONSOR_SILENT.to_owned();
                    self.ui.post("circle-alert", words, None);
                }
                Vec::new()
            }
        };
        if self.sponsor.answers.len() >= CACHE_MAX {
            self.sponsor.answers.clear();
        }
        self.sponsor.answers.insert(id.as_str().to_owned(), answer);
        for view in Vec::from_iter(self.sponsor.pages.keys().copied()) {
            self.sponsor_tell(view);
        }
        true
    }

    /// "Deshacer".
    pub(super) fn sponsor_undo(&mut self) {
        if let Some(view) = self.ui.web.sponsor.of() {
            self.sponsor_send(view, Command::Undo);
            self.ui.web.sponsor.close();
            self.redraw_due = true;
        }
    }

    /// Draws the capsule go once its time is over.
    pub(super) fn reconcile_sponsor(&mut self, now: Instant, cx: &mut AppCx<'_>) {
        if self.ui.web.sponsor.ripen(now) {
            self.redraw_here(cx);
        }
    }

    /// Turned off, every page forgets its stretches and the script goes.
    pub(super) fn follow_sponsor_settings(&mut self) {
        if self.settings.skip_sponsors {
            return;
        }
        self.sponsor.asked.clear();
        self.ui.web.sponsor.close();
        for view in Vec::from_iter(self.sponsor.pages.keys().copied()) {
            let armed = self.sponsor.pages.get(&view).is_some_and(|p| p.armed);
            if armed {
                self.sponsor_send(view, Command::Stop);
                self.engine.world_off(view, Feature::Sponsor);
            }
            if let Some(page) = self.sponsor.pages.get_mut(&view) {
                (page.armed, page.duration) = (false, None);
            }
        }
    }
}

/// The view's committed address.
fn page_url(sponsor: &Sponsor, view: ViewId) -> String {
    sponsor
        .pages
        .get(&view)
        .map_or_else(String::new, |page| page.url.clone())
}
