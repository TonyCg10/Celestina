//! The window's side of the page turner (`>` and `<` gestures): its script in each view, the document it speaks to, and what is said when a page has no next or previous one (threat model 6.17).

use std::{collections::HashMap, sync::LazyLock, time::Instant};

use berilo_engine::{
    world::{Feature, FrameId, Frames, Script},
    EngineEvent, ViewId,
};

use super::{Browser, Host};
use crate::copy;

const PAGER: &str = include_str!("pager.js");

static SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    let feature = Feature::Pager;
    let (report, hear) = (feature.report(), feature.hear());
    let source = format!("const report = {report};\nconst hear = {hear};\n{PAGER}");
    Script::new(feature, Frames::Top, source)
});

#[derive(Default)]
struct Page {
    armed: bool,
    /// The document whose script spoke last, and which way it was last asked.
    frame: Option<FrameId>,
    next: bool,
}

/// The page turner's state of every window's views.
#[derive(Default)]
pub(super) struct Pager {
    pages: HashMap<ViewId, Page>,
}

impl<E: Host> Browser<E> {
    /// Gives the script to every view that has none yet, while gestures are on.
    pub(super) fn arm_pager(&mut self) {
        if !self.settings.mouse_gestures {
            return;
        }
        let tabs = std::iter::once(&self.tabs).chain(self.parked.iter().map(|p| &p.tabs));
        for view in tabs.flat_map(|tabs| tabs.live_views()) {
            let page = self.pager.pages.entry(view).or_default();
            if !std::mem::replace(&mut page.armed, true) {
                self.engine.world(view, &SCRIPT);
            }
        }
    }

    /// Goes to the next or previous page of the tab in front.
    pub(super) fn turn_page(&mut self, next: bool) {
        let Some(view) = self.active_view() else {
            return;
        };
        let word = if next { "next" } else { "prev" };
        let sent = self.pager.pages.get_mut(&view).is_some_and(|page| {
            page.next = next;
            page.frame
                .is_some_and(|frame| self.engine.world_send(view, frame, Feature::Pager, word))
        });
        if !sent {
            self.no_page(view, next);
        }
    }

    fn no_page(&mut self, view: ViewId, next: bool) {
        let words = if next {
            copy::NO_NEXT_PAGE
        } else {
            copy::NO_PREV_PAGE
        };
        self.ui.web.video.say(view, "info", words, Instant::now());
        self.redraw_due = true;
    }

    pub(super) fn pager_heard(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::World { view, said } if said.feature == Feature::Pager => {
                if !said.frame.top {
                    return;
                }
                let page = self.pager.pages.entry(*view).or_default();
                page.frame = Some(said.frame.id);
                let next = page.next;
                if said.text == "none" && self.active_view() == Some(*view) {
                    self.no_page(*view, next);
                }
            }
            EngineEvent::Closed { view } => {
                self.pager.pages.remove(view);
            }
            _ => {}
        }
    }
}
