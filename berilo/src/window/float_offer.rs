//! Berilo's own request to float a page's video (threat model 6.13): which pages have one that plays, by their script's word, and the person's press on the address bar's button or the page menu's row.

use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};

use berilo_engine::{
    world::{float_script, Feature, Float, FrameId, Pressed, Script, FLOAT_CHECK},
    EngineEvent, ViewId,
};
use celestina_app::AppCx;

use super::{Browser, Host};
use crate::copy;

static SCRIPT: LazyLock<Script> =
    LazyLock::new(|| float_script(copy::FLOAT_HELD, copy::FLOAT_BRING_HERE));

/// How long after the press its document has to say it floats its video, and
/// a frame's video to fill the view.
const FILLS_WITHIN: Duration = Duration::from_secs(2);
/// Documents of a page whose video is remembered: the last ones to say so.
const PLAYING_MAX: usize = 32;

#[derive(Clone, Copy)]
struct Playing {
    frame: FrameId,
    top: bool,
}

#[derive(Default)]
pub(super) struct Offers {
    /// The views that have the script, and their documents with a video that
    /// plays.
    playing: HashMap<ViewId, Vec<Playing>>,
    /// The document the person's press went to, and when: it did not say yet
    /// that it had a video to float.
    asked: Option<(ViewId, Playing, Instant)>,
    /// The document that then said so, and when it was pressed.
    confirmed: Option<(ViewId, Playing, Instant)>,
}

impl<E: Host> Browser<E> {
    /// Gives the script to every view that has none yet.
    pub(super) fn arm_float(&mut self) {
        let tabs = std::iter::once(&self.tabs).chain(self.parked.iter().map(|p| &p.tabs));
        for view in tabs.flat_map(|tabs| tabs.live_views()) {
            self.float_offers.playing.entry(view).or_insert_with(|| {
                self.engine.world(view, &SCRIPT);
                Vec::new()
            });
        }
    }

    /// The document the person's press went to says its video floats: only
    /// then is the window or the full screen that comes the person's. Before
    /// the guard hears the events that follow it.
    pub(super) fn float_confirmed(&mut self, event: &EngineEvent, now: Instant) {
        let EngineEvent::World { view, said } = event else {
            return;
        };
        if said.feature != Feature::Float {
            return;
        }
        let offers = &mut self.float_offers;
        let of =
            |(v, to, _): &mut (ViewId, Playing, Instant)| *v == *view && to.frame == said.frame.id;
        match Float::parse(&said.text) {
            Some(Float::Floats) => {
                let asked = offers.asked.take_if(of);
                let soon = |at| now.saturating_duration_since(at) <= FILLS_WITHIN;
                let Some((_, to, at)) = asked.filter(|(_, _, at)| soon(*at)) else {
                    return;
                };
                offers.confirmed = asked;
                if to.top {
                    self.guard.float_asked(*view, at);
                }
            }
            Some(Float::Stays) => {
                let undone = offers.confirmed.take_if(of);
                if undone.is_some_and(|(_, to, _)| to.top) {
                    self.guard.float_unasked(*view);
                }
            }
            _ => {}
        }
    }

    /// The script's word only shows or hides the button and the row.
    pub(super) fn float_offer_heard(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::World { view, said } if said.feature == Feature::Float => {
                let (Some(word), Some(playing)) = (
                    Float::parse(&said.text),
                    self.float_offers.playing.get_mut(view),
                ) else {
                    return;
                };
                if matches!(word, Float::Floats | Float::Stays) {
                    return;
                }
                let (frame, top) = (said.frame.id, said.frame.top);
                playing.retain(|p| p.frame != frame);
                if word == Float::Playing {
                    if playing.len() >= PLAYING_MAX {
                        playing.remove(0);
                    }
                    playing.push(Playing { frame, top });
                }
            }
            // The new document may have spoken before this: only the ones that
            // are gone leave.
            EngineEvent::CertState { view, .. } => {
                if let Some(playing) = self.float_offers.playing.get_mut(view) {
                    playing.retain(|p| {
                        self.engine
                            .world_send(*view, p.frame, Feature::Float, FLOAT_CHECK)
                    });
                }
            }
            EngineEvent::Crashed { view } => {
                if let Some(playing) = self.float_offers.playing.get_mut(view) {
                    playing.clear();
                }
            }
            EngineEvent::Closed { view } => {
                self.float_offers.playing.remove(view);
            }
            _ => {}
        }
    }

    /// Whether the tab in front has a video to float.
    pub(super) fn float_offered(&self) -> bool {
        self.active_view()
            .and_then(|view| self.float_offers.playing.get(&view))
            .is_some_and(|playing| !playing.is_empty())
    }

    /// The person pressed the button or picked the row: the only way to the
    /// call that lends a page a gesture. The page's own video goes before an
    /// inner frame's, and of those the last one that started.
    pub(super) fn float_press(&mut self, now: Instant) {
        // A glance in front is not the tab the button is of, and a shot of the
        // page needs its view as it is.
        let Some(view) = self
            .active_view()
            .filter(|v| self.front_view() == Some(*v) && self.ui.web.capture.running != Some(*v))
        else {
            return;
        };
        let Some(playing) = self.float_offers.playing.get_mut(&view) else {
            return;
        };
        while !playing.is_empty() {
            let at = playing
                .iter()
                .position(|p| p.top)
                .unwrap_or(playing.len() - 1);
            match self.engine.world_float(view, playing[at].frame) {
                Pressed::Sent => {
                    self.float_offers.asked = Some((view, playing[at], now));
                    return;
                }
                // It may stay: another document's video is not what the
                // person saw offered.
                Pressed::NotNow => return,
                Pressed::Gone => {
                    playing.remove(at);
                }
            }
        }
    }

    /// `view` fills the screen: whether that is the frame the person just
    /// asked to float, which goes to the floating window instead.
    pub(super) fn float_filled(&mut self, view: ViewId, now: Instant, cx: &mut AppCx<'_>) -> bool {
        let confirmed = &mut self.float_offers.confirmed;
        let asked = confirmed.take_if(|(v, to, _)| *v == view && !to.top);
        let tab = self.tabs.tab_of(view);
        let (Some((_, _, at)), Some(tab)) = (asked, tab) else {
            return false;
        };
        if now.saturating_duration_since(at) > FILLS_WITHIN {
            return false;
        }
        self.float_show(tab, view, view, cx);
        true
    }
}
