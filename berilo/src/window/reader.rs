//! The window's side of reading mode: which tabs have an article, which draw it, and what the book, the shortcut, Escape and the card send to the page (threat model 6.9).

use std::{collections::HashMap, sync::LazyLock};

use berilo_engine::{
    world::{Feature, FrameId, Frames, Script},
    EngineEvent, ViewId,
};
use berilo_reader::{text, Appearance, Command, Message};

use super::{Browser, Host};
use crate::{copy, ui::reader::ReaderClick};

/// Long enough to keep built: some 100 KB.
static SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    let feature = Feature::Reader;
    let source = berilo_reader::script(feature.report(), feature.hear());
    Script::new(feature, Frames::Top, source)
});

#[derive(Default)]
struct Page {
    armed: bool,
    /// The committed address without its fragment.
    url: String,
    /// The document whose script spoke last.
    frame: Option<FrameId>,
    readable: bool,
    reading: bool,
}

/// The reading state of every window's pages: a view is in one window only.
#[derive(Default)]
pub(super) struct Reader {
    pages: HashMap<ViewId, Page>,
}

/// The committed address `url` is, if a web page's; its fragment is the same
/// page.
fn web_page(url: &str) -> &str {
    let web = url.starts_with("https:") || url.starts_with("http:");
    let page = url.split('#').next().unwrap_or_default();
    if web {
        page
    } else {
        ""
    }
}

impl<E: Host> Browser<E> {
    /// Gives the script to every view that has none yet.
    pub(super) fn arm_reader(&mut self) {
        let tabs = std::iter::once(&self.tabs).chain(self.parked.iter().map(|p| &p.tabs));
        for view in tabs.flat_map(|tabs| tabs.live_views()) {
            let page = self.reader.pages.entry(view).or_default();
            if !std::mem::replace(&mut page.armed, true) {
                self.engine.world(view, &SCRIPT);
            }
        }
    }

    /// Sends `command` to the page's document; a document that is gone is
    /// forgotten.
    fn reader_send(&mut self, view: ViewId, command: Command) {
        let Some(page) = self.reader.pages.get_mut(&view) else {
            return;
        };
        let Some(frame) = page.frame else {
            return;
        };
        let text = text(command);
        if !self.engine.world_send(view, frame, Feature::Reader, &text) {
            *page = Page {
                armed: page.armed,
                url: std::mem::take(&mut page.url),
                ..Page::default()
            };
        }
    }

    /// The document changed under the view, by a load or in place: the
    /// article, if drawn, goes, and the script says again what is there.
    fn reader_moved(&mut self, view: ViewId) {
        if let Some(page) = self.reader.pages.get_mut(&view) {
            (page.readable, page.reading) = (false, false);
            self.reader_send(view, Command::Leave);
            self.reader_send(view, Command::Check);
        }
    }

    pub(super) fn reader_heard(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::Url { view, url } => {
                let page = self.reader.pages.entry(*view).or_default();
                let next = web_page(url);
                if page.url != next {
                    page.url = next.to_owned();
                    self.reader_moved(*view);
                }
            }
            EngineEvent::CertState { view, .. } => self.reader_moved(*view),
            EngineEvent::World { view, said } if said.feature == Feature::Reader => {
                let Some(message) = Message::parse(&said.text).filter(|_| said.frame.top) else {
                    return;
                };
                let page = self.reader.pages.entry(*view).or_default();
                if page.frame.replace(said.frame.id) != Some(said.frame.id) {
                    (page.readable, page.reading) = (false, false);
                }
                match message {
                    Message::Readable => page.readable = true,
                    Message::Unreadable => page.readable = false,
                    Message::Reading => page.reading = true,
                    Message::Left => page.reading = false,
                    Message::Failed => {
                        page.reading = false;
                        self.ui.post("info", copy::READER_NONE.to_owned(), None);
                    }
                }
            }
            EngineEvent::Closed { view } => {
                self.reader.pages.remove(view);
            }
            _ => {}
        }
    }

    /// What the address bar shows for the tab in front: nothing without an
    /// article, else whether it is drawn. The committed address decides; the
    /// script's word only moves the button.
    pub(super) fn reader_shown(&self) -> Option<bool> {
        let page = self.reader.pages.get(&self.active_view()?)?;
        let here = !page.url.is_empty() && (page.readable || page.reading);
        here.then_some(page.reading)
    }

    /// The book, the shortcut or the card.
    pub(super) fn reader_asks(&mut self, click: ReaderClick) -> Option<Appearance> {
        match click {
            ReaderClick::Look(look) => Some(look),
            ReaderClick::Toggle => {
                // A glance in front is not the tab the button is of.
                let view = self
                    .front_view()
                    .filter(|v| self.active_view() == Some(*v))?;
                match self.reader_shown() {
                    Some(true) => self.reader_send(view, Command::Leave),
                    Some(false) => {
                        let look = self.settings.reader_look;
                        self.reader_send(view, Command::Enter(look));
                    }
                    None => self.ui.post("info", copy::READER_NONE.to_owned(), None),
                }
                None
            }
        }
    }

    /// Escape with the keyboard outside the page: true when it left an
    /// article. A card or a dialog over it closes first.
    pub(super) fn reader_escape(&mut self) -> bool {
        let busy = self.ui.address().editing() || self.ui.panel().is_some() || self.covered();
        if busy || self.reader_shown() != Some(true) {
            return false;
        }
        let Some(view) = self.front_view() else {
            return false;
        };
        self.reader_send(view, Command::Leave);
        true
    }

    /// The look changed: drawn articles follow it.
    pub(super) fn follow_reader_settings(&mut self) {
        let look = self.settings.reader_look;
        let drawn = self.reader.pages.iter().filter(|(_, p)| p.reading);
        for view in Vec::from_iter(drawn.map(|(view, _)| *view)) {
            self.reader_send(view, Command::Look(look));
        }
    }
}
