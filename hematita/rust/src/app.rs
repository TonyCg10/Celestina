//! The application: one window, the section list, the top bar and the page of
//! the selected section, fed by the one sampler subscription.

use std::sync::Arc;

use celestina_app::{App, AppCx, Key, Shortcut, UiEvent, View, ViewCx};
use celestina_paint::Theme;
use celestina_tokens::generated::{size, spacing};
use celestina_ui::view;
use hematita_engine::{publish, sampler::Snapshot};
use taffy::LengthPercentage;

use crate::{
    actions::Actions,
    fake::Mode,
    nav,
    section::{Placeholder, Section, SectionMessage, SectionView},
    topbar,
    worker::Workers,
};

/// What the sampler, the workers and the hand-off send to the loop.
#[derive(Debug)]
pub enum Message {
    /// A second launch asked this window to come forward.
    Activate,
    /// The sampler's (or the script's) newest reading of the machine.
    Snapshot(Arc<Snapshot>),
    /// A worker's result for a section.
    Section(SectionMessage),
}

/// The xkb keysym of the digit `n` (1 to 6): the keys are their ASCII codes.
const KEYSYM_DIGIT_ZERO: u32 = 0x30;

/// Ctrl+1 to Ctrl+6, one per section; Ctrl only.
pub fn shortcuts() -> Vec<Shortcut> {
    Section::ALL
        .into_iter()
        .map(|section| Shortcut {
            id: section.shortcut_id(),
            keysym: KEYSYM_DIGIT_ZERO + u32::from(section.shortcut_id()),
            ctrl: true,
            shift: false,
            alt: false,
        })
        .collect()
}

/// The one `App` value of the window.
pub struct Hematita {
    section: Section,
    /// One page per section, in the order of [`Section::ALL`].
    pages: [Box<dyn SectionView>; 6],
    /// The newest snapshot applied; an older one that arrives late is dropped.
    snapshot: Option<Arc<Snapshot>>,
    actions: Actions,
    workers: Workers,
    log_sections: bool,
}

impl Hematita {
    /// A window on the first section over `mode`'s actions, every page a
    /// placeholder.
    pub fn new(mode: Mode) -> Hematita {
        Hematita {
            section: Section::Performance,
            pages: Section::ALL
                .map(|section| Box::new(Placeholder { section }) as Box<dyn SectionView>),
            snapshot: None,
            actions: Actions::of(mode),
            workers: Workers::new(),
            log_sections: false,
        }
    }

    /// Says on stderr which section is shown whenever it changes.
    #[must_use]
    pub fn logging_sections(mut self, on: bool) -> Hematita {
        self.log_sections = on;
        self
    }

    /// The handle the sections start their workers with; `run`'s setup
    /// connects it to the loop.
    pub fn workers(&self) -> Workers {
        self.workers.clone()
    }

    /// The door to signals, unit and storage actions the sections use.
    pub fn actions(&self) -> &Actions {
        &self.actions
    }

    /// The selected section.
    pub fn section(&self) -> Section {
        self.section
    }

    /// The newest snapshot applied.
    pub fn snapshot(&self) -> Option<&Arc<Snapshot>> {
        self.snapshot.as_ref()
    }

    /// Selects `section`; true when it was another one.
    pub fn select(&mut self, section: Section) -> bool {
        if section == self.section {
            return false;
        }
        self.section = section;
        if self.log_sections {
            eprintln!("hematita-rust: section {}", section.slug());
        }
        true
    }

    /// Ctrl+`n`: true when it selected another section.
    pub fn shortcut_selects(&mut self, id: u16) -> bool {
        Section::from_shortcut(id).is_some_and(|section| self.select(section))
    }

    /// Applies `snapshot` when it is newer than the one held (the engine's
    /// `publish::accepts`) and hands it to every page; true when a page
    /// changed. A stale one is dropped.
    pub fn apply(&mut self, snapshot: Arc<Snapshot>) -> bool {
        let last = self.snapshot.as_ref().map_or(0, |held| held.generation);
        if !publish::accepts(snapshot.generation, last) {
            return false;
        }
        let mut changed = false;
        for page in &mut self.pages {
            changed |= page.snapshot(&snapshot);
        }
        self.snapshot = Some(snapshot);
        changed
    }

    /// What the window itself does with an event; true when it asks for a
    /// new frame.
    pub fn handle(&mut self, ev: &UiEvent) -> bool {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                nav::section_of(*key).is_some_and(|section| self.select(section))
            }
            _ => false,
        }
    }

    /// The whole window for `size`, with `page` as the content of the
    /// selected section and `status` after the title. A page fills the room
    /// beside the list and scrolls its own lists.
    pub fn frame(&self, theme: &Theme, size: (f32, f32), page: View, status: Option<&str>) -> View {
        let mode = nav::mode(size.0);
        let body_height = (size.1 - spacing::TOP_BAR_HEIGHT).max(0.0);
        let main_width = (size.0 - nav::width(mode)).max(0.0);
        let mut main = view::col(main_key())
            .size(main_width, body_height)
            .padding_sides(0.0, size::WINDOW_MARGIN, size::WINDOW_MARGIN)
            .child(page.grow());
        main.style.padding.left = LengthPercentage::length(spacing::SM);
        let body = view::row(Key::named("hematita-body"))
            .height(body_height)
            .child(nav::view(theme, size.0, self.section))
            .child(main);
        view::col(Key::named("hematita-root"))
            .size(size.0, size.1)
            .child(topbar::view(theme, mode, self.section.title(), status))
            .child(body)
    }

    fn page_mut(&mut self) -> &mut dyn SectionView {
        &mut *self.pages[self.section.index()]
    }
}

/// The key of the area a page fills.
pub fn main_key() -> Key {
    Key::named("hematita-main")
}

impl App for Hematita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let page = &self.pages[self.section.index()];
        let status = page.status();
        self.frame(cx.theme, cx.size, page.view(cx), status.as_deref())
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.handle(&ev) || self.page_mut().event(ev, cx) {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Activate => cx.activate(),
            Message::Snapshot(snapshot) => {
                if self.apply(snapshot) {
                    cx.redraw();
                }
            }
            // H2 to H5 add their variants and route each to its page.
            Message::Section(msg) => match msg {},
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if self.shortcut_selects(id) {
            cx.redraw();
        }
    }
}
