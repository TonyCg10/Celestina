//! The window's side of the page turner (`>`, `<` and `v` gestures): its script in each view, the question of which control when a page has several, what is remembered of the answer, and what is said when a page has none (threat model 6.17).

use std::{collections::HashMap, sync::LazyLock, time::Instant};

use berilo_data::pager_memory::{self, Memory, Slot};
use berilo_engine::{
    world::{Feature, FrameId, Frames, Script},
    EngineEvent, ViewId,
};
use celestina_app::{AreaInput, Modifiers, WindowId};
use celestina_paint::{Color, Role, Theme};
use serde_json::json;

use super::{focus_list, now_secs, Browser, Host};
use crate::copy;

const PAGER: &str = include_str!("pager.js");

static SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    let feature = Feature::Pager;
    let (report, hear) = (feature.report(), feature.hear());
    let source = format!("const report = {report};\nconst hear = {hear};\n{PAGER}");
    Script::new(feature, Frames::Top, source)
});

/// The most controls a question numbers, one for each digit key.
const MOST_ASKED: usize = 9;
const ESCAPE: u32 = 0xff1b;

#[derive(Default)]
struct Page {
    armed: bool,
    /// The document whose script spoke last, and what it was last asked.
    frame: Option<FrameId>,
    want: Want,
    /// A gesture waits for the document's answer.
    waiting: bool,
    /// The document says the remembered control is gone.
    lost: bool,
}

/// What a gesture asks of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Want {
    #[default]
    Next,
    Prev,
    More,
}

impl Want {
    fn word(self) -> &'static str {
        match self {
            Self::Next => "next",
            Self::Prev => "prev",
            Self::More => "more",
        }
    }

    /// What is said when the page has none.
    fn missing(self) -> &'static str {
        match self {
            Self::Next => copy::NO_NEXT_PAGE,
            Self::Prev => copy::NO_PREV_PAGE,
            Self::More => copy::NO_LOAD_MORE,
        }
    }

    fn slot(self) -> Slot {
        match self {
            Self::More => Slot::More,
            Self::Next | Self::Prev => Slot::Pager,
        }
    }
}

/// The question on screen: which of the numbered controls.
struct Ask {
    view: ViewId,
    window: Option<WindowId>,
    want: Want,
    count: usize,
    /// What the pick is remembered under; none for an address with no site.
    key: Option<String>,
}

/// The page turner's state of every window's views.
#[derive(Default)]
pub(super) struct Pager {
    pages: HashMap<ViewId, Page>,
    asking: Option<Ask>,
    /// The keys the question took and the person still holds.
    taken: focus_list::Taken,
}

/// `#rrggbb` of a theme colour, for the page's own drawing.
fn hex(color: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color.0, color.1, color.2)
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

    /// The memory key of the tab in front.
    pub(super) fn pager_key_here(&self) -> Option<String> {
        self.ui
            .active_url(&self.profile)
            .and_then(pager_memory::key)
    }

    /// Asks the tab in front for its next or previous page, or for more.
    pub(super) fn turn_page(&mut self, want: Want) {
        let Some(view) = self.active_view() else {
            return;
        };
        let key = self.pager_key_here();
        let (profile, kept) = (self.profile.id.clone(), self.settings.history);
        let mut used = false;
        let remembered = self.pager_memory.get_mut(&profile).zip(key);
        let remembered = remembered.and_then(|(memory, key)| {
            let signature = memory.get(&key, want.slot()).map(str::to_owned);
            used = signature.is_some() && memory.touch(kept, now_secs(), &key);
            signature
        });
        if used {
            self.save_pager_memory(&profile);
        }
        let theme = Theme::dark();
        let word = json!({
            "go": want.word(),
            "sig": remembered,
            "accent": hex(theme.color(Role::Accent)),
            "ink": hex(theme.color(Role::AccentInk)),
        })
        .to_string();
        let sent = self.pager.pages.get_mut(&view).is_some_and(|page| {
            (page.want, page.waiting, page.lost) = (want, true, false);
            page.frame
                .is_some_and(|frame| self.engine.world_send(view, frame, Feature::Pager, &word))
        });
        if !sent {
            self.say_page(view, want.missing());
        }
    }

    fn say_page(&mut self, view: ViewId, words: &str) {
        self.ui.web.video.say(view, "info", words, Instant::now());
        self.redraw_due = true;
    }

    fn pager_send(&mut self, view: ViewId, word: &str) {
        if let Some(frame) = self.pager.pages.get(&view).and_then(|p| p.frame) {
            self.engine.world_send(view, frame, Feature::Pager, word);
        }
    }

    /// Takes the question down, on the page too; `true` when this window had one.
    pub(super) fn pager_cancel(&mut self) -> bool {
        let Some(ask) = self.pager.asking.take() else {
            return false;
        };
        self.pager_send(ask.view, "cancel");
        // The capsule is in the window that asked, whichever is handled now.
        let here = ask.window == self.window;
        if here {
            self.pager_hush(ask.view);
        }
        for pane in self.parked.iter_mut().filter(|p| p.window == ask.window) {
            pane.ui.web.video.hush(ask.view);
        }
        here
    }

    fn pager_hush(&mut self, view: ViewId) {
        if self.ui.web.video.hush(view) {
            self.redraw_due = true;
        }
    }

    /// A question does not outlive its page being in front.
    pub(super) fn pager_sync(&mut self) {
        let gone = self
            .pager
            .asking
            .as_ref()
            .is_some_and(|ask| ask.window == self.window && !self.pager_may_ask(ask.view));
        if gone {
            self.pager_cancel();
        }
    }

    fn pager_may_ask(&self, view: ViewId) -> bool {
        self.active_view() == Some(view)
            && self.tabs.glance().is_none()
            && !self.ui.sheet().is_some_and(|s| s.blocks_page())
    }

    /// A key while the question is up: a digit picks, Escape closes, any
    /// other closes and goes on. `true` when the page does not get it.
    pub(super) fn pager_takes(&mut self, keysym: u32, held: Modifiers) -> bool {
        let Some(ask) = self
            .pager
            .asking
            .as_ref()
            .filter(|a| a.window == self.window)
        else {
            return false;
        };
        let (view, count) = (ask.view, ask.count);
        // A modifier alone says nothing yet.
        if matches!(keysym, 0xffe1..=0xffee | 0xfe03) {
            return false;
        }
        // No key is taken for a question nobody sees.
        if !self.pager_may_ask(view) || !self.ui.web.video.asks(view) {
            self.pager_cancel();
            return false;
        }
        if keysym == ESCAPE {
            self.pager_cancel();
            self.pager.taken.press(keysym);
            return true;
        }
        // The digit row or the keypad.
        let digit = match keysym {
            0x31..=0x39 => keysym - 0x30,
            0xffb1..=0xffb9 => keysym - 0xffb0,
            _ => 0,
        } as usize;
        if (1..=count).contains(&digit) && !(held.ctrl || held.alt || held.logo) {
            self.pager_send(view, &json!({ "pick": digit }).to_string());
            self.pager.taken.press(keysym);
            return true;
        }
        self.pager_cancel();
        false
    }

    /// The repeats and the release of a key the question took are not the
    /// page's either.
    pub(super) fn pager_holds(&mut self, ev: &AreaInput) -> bool {
        match *ev {
            AreaInput::Key {
                keysym,
                pressed: false,
                ..
            } => self.pager.taken.release(keysym),
            AreaInput::Key {
                keysym,
                repeat: true,
                ..
            } => self.pager.taken.holds(keysym),
            _ => false,
        }
    }

    pub(super) fn pager_heard(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::World { view, said } if said.feature == Feature::Pager => {
                if !said.frame.top {
                    return;
                }
                let page = self.pager.pages.entry(*view).or_default();
                let new = page.frame.replace(said.frame.id) != Some(said.frame.id);
                if new || said.text == "ready" {
                    // Another document: whatever was asked died with the last.
                    page.waiting = false;
                    self.pager_left(*view);
                }
                self.pager_answered(*view, &said.text);
            }
            EngineEvent::Url { view, .. } | EngineEvent::Crashed { view, .. } => {
                self.pager_left(*view);
            }
            EngineEvent::Closed { view } => {
                self.pager_left(*view);
                self.pager.pages.remove(view);
            }
            _ => {}
        }
    }

    /// `view`'s page goes somewhere else, or is gone.
    fn pager_left(&mut self, view: ViewId) {
        if self.pager.asking.as_ref().is_some_and(|a| a.view == view) {
            self.pager_cancel();
        }
    }

    /// The page's word, believed only as an answer to a gesture or to the
    /// question on screen.
    fn pager_answered(&mut self, view: ViewId, text: &str) {
        let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
        if word == "picked" {
            self.pager_picked(view, rest);
            return;
        }
        if word == "closed" {
            if self.pager.asking.as_ref().is_some_and(|a| a.view == view) {
                self.pager.asking = None;
                self.pager_hush(view);
            }
            return;
        }
        let front = self.active_view() == Some(view);
        let Some(page) = self.pager.pages.get_mut(&view).filter(|p| p.waiting) else {
            return;
        };
        if word == "lost" {
            page.lost = true;
            return;
        }
        page.waiting = false;
        let (want, lost) = (page.want, page.lost);
        if !front {
            // Its frames are up on a page nobody is looking at.
            if word == "ask" {
                self.pager_send(view, "cancel");
            }
            return;
        }
        match word {
            "none" => self.say_page(view, want.missing()),
            "more" if want == Want::More => self.say_page(view, copy::LOADING_MORE),
            "ask" => {
                // One alone is asked about only when the remembered one went.
                let least = if lost { 1 } else { 2 };
                let count = rest.parse().ok();
                let Some(count) = count.filter(|n| (least..=MOST_ASKED).contains(n)) else {
                    self.pager_send(view, "cancel");
                    return;
                };
                if !self.pager_may_ask(view) {
                    self.pager_send(view, "cancel");
                    return;
                }
                self.pager_cancel();
                self.pager.asking = Some(Ask {
                    view,
                    window: self.window,
                    want,
                    count,
                    key: self.pager_key_here(),
                });
                let words = copy::pager_ask(count);
                self.ui.web.video.ask(view, "info", &words, Instant::now());
                self.redraw_due = true;
            }
            _ => {}
        }
    }

    /// The person picked on the page, or by key: remembered.
    fn pager_picked(&mut self, view: ViewId, signature: &str) {
        let asked = self.pager.asking.as_ref().is_some_and(|a| a.view == view);
        if !asked || !pager_memory::usable(signature) {
            return;
        }
        let Some(ask) = self.pager.asking.take() else {
            return;
        };
        self.pager_hush(view);
        if let Some(key) = ask.key {
            let profile = self.profile.id.clone();
            let kept = self.settings.history;
            let memory = self.pager_memory.entry(profile.clone()).or_default();
            if memory.note(kept, now_secs(), &key, ask.want.slot(), signature) {
                self.save_pager_memory(&profile);
            }
            self.show_pagers();
        }
        if ask.want == Want::More {
            self.say_page(view, copy::LOADING_MORE);
        }
    }

    /// Whether something is remembered of the page in front.
    pub(super) fn pager_is_kept(&self) -> bool {
        let memory = self.pager_memory.get(&self.profile.id);
        memory
            .zip(self.pager_key_here())
            .is_some_and(|(m, key)| m.holds(&key))
    }

    /// The page menu's row: what is remembered of the page in front goes.
    pub(super) fn forget_pager(&mut self, view: ViewId) {
        let (profile, key) = (self.profile.id.clone(), self.pager_key_here());
        let memory = self.pager_memory.get_mut(&profile);
        if memory.zip(key).is_some_and(|(m, key)| m.forget(&key)) {
            self.save_pager_memory(&profile);
            self.show_pagers();
            self.say_page(view, copy::FORGOT_PAGER);
        }
    }

    /// The settings' row: every profile read so far forgets all of them.
    pub(super) fn forget_pagers(&mut self) {
        let profiles: Vec<_> = self.pager_memory.keys().cloned().collect();
        for profile in profiles {
            if let Some(memory) = self.pager_memory.get_mut(&profile) {
                memory.clear();
            }
            self.save_pager_memory(&profile);
        }
        self.show_pagers();
    }

    /// The count remembered, for the settings page of every window.
    pub(super) fn show_pagers(&mut self) {
        let count = self.pager_memory.values().map(Memory::len).sum();
        for pane in &mut self.parked {
            pane.ui.set_pagers_kept(count);
        }
        self.redraw_due |= self.ui.set_pagers_kept(count);
    }

    /// Writes the profile's memory of paginators on a worker.
    pub(super) fn save_pager_memory(&self, profile: &berilo_core::ProfileId) {
        if let Some(memory) = self.pager_memory.get(profile).cloned() {
            self.save_in_profile(profile, move |dir| memory.save(dir));
        }
    }
}
