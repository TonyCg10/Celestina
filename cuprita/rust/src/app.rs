//! The application: one window, the section list, the top bar and the page of
//! the selected section.

use celestina_app::{
    scroll_area, App, AppCx, Key, Notice, ScrollState, Shortcut, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::Theme;
use celestina_tokens::generated::spacing;
use celestina_ui::view;

use crate::{
    audio, column,
    fake::Mode,
    nav,
    section::{Placeholder, Reaction, Section, SectionMessage, SectionView},
    topbar,
    worker::Workers,
};

/// What the workers and the hand-off send to the loop.
#[derive(Debug)]
pub enum Message {
    /// A second launch asked this window to come forward.
    Activate,
    /// A worker's result for a section.
    Section(SectionMessage),
}

/// The xkb keysym of the digit `n` (1 to 4): the keys are their ASCII codes.
const KEYSYM_DIGIT_ZERO: u32 = 0x30;

/// Ctrl+1 to Ctrl+4, one per section.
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

/// Whether a wheel turn over the node keyed `key` scrolls the page. The wheel
/// over the section list is the list's, not the page's; the toolkit keys the
/// event by the topmost interactive node under the pointer and does not
/// expose the scroll area's own key, so the list is what is excluded.
pub fn scrolls_page(key: Key) -> bool {
    nav::section_of(key).is_none()
}

fn scroll_key() -> Key {
    Key::named("cuprita-scroll")
}

/// The one `App` value of the window.
pub struct Cuprita {
    section: Section,
    /// One page per section, in the order of [`Section::ALL`].
    pages: [Box<dyn SectionView>; 4],
    scroll: ScrollState,
    workers: Workers,
    log_sections: bool,
    /// The section was selected and its page has not been told yet.
    entered: bool,
}

impl Default for Cuprita {
    fn default() -> Self {
        Cuprita::new()
    }
}

impl Cuprita {
    /// A window on the first section with the backends `CUPRITA_FAKE` asks
    /// for.
    pub fn new() -> Cuprita {
        Cuprita::with_mode(Mode::from_env())
    }

    /// A window on the first section over the backends of `mode`. The
    /// sections of units not landed yet are placeholders.
    pub fn with_mode(mode: Mode) -> Cuprita {
        Cuprita::with_workers(mode, Workers::new())
    }

    /// [`Cuprita::with_mode`] over the given way to start workers.
    pub fn with_workers(mode: Mode, workers: Workers) -> Cuprita {
        let pages = Section::ALL.map(|section| match section {
            Section::Audio => {
                Box::new(audio::Page::new(mode, workers.clone())) as Box<dyn SectionView>
            }
            other => Box::new(Placeholder { section: other }) as Box<dyn SectionView>,
        });
        Cuprita {
            section: Section::Network,
            pages,
            scroll: ScrollState::new(),
            workers,
            log_sections: false,
            entered: false,
        }
    }

    /// Says on stderr which section is shown whenever it changes.
    #[must_use]
    pub fn logging_sections(mut self, on: bool) -> Cuprita {
        self.log_sections = on;
        self
    }

    /// The handle the sections start their workers with; `run`'s setup
    /// connects it to the loop.
    pub fn workers(&self) -> Workers {
        self.workers.clone()
    }

    /// The selected section.
    pub fn section(&self) -> Section {
        self.section
    }

    /// Selects `section`; true when it was another one. Each page starts at
    /// its top.
    pub fn select(&mut self, section: Section) -> bool {
        if section == self.section {
            return false;
        }
        self.section = section;
        self.entered = true;
        self.scroll = ScrollState::new();
        if self.log_sections {
            eprintln!("cuprita-rust: section {}", section.slug());
        }
        true
    }

    /// Ctrl+`n`: true when it selected another section.
    pub fn shortcut_selects(&mut self, id: u16) -> bool {
        Section::from_shortcut(id).is_some_and(|section| self.select(section))
    }

    /// What the window itself does with an event; true when it asks for a
    /// new frame.
    pub fn handle(&mut self, ev: UiEvent) -> bool {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                nav::section_of(key).is_some_and(|section| self.select(section))
            }
            UiEvent::Scroll(key, _, dy) => scrolls_page(key) && self.scroll.wheel(dy),
            _ => false,
        }
    }

    /// The whole window for `size`, with `page` as the content of the
    /// selected section and `status` after the title.
    pub fn frame(&self, theme: &Theme, size: (f32, f32), page: View, status: Option<&str>) -> View {
        let mode = nav::mode(size.0);
        let body_height = (size.1 - spacing::TOP_BAR_HEIGHT).max(0.0);
        let main_width = (size.0 - nav::width(mode)).max(0.0);
        let main = view::col(Key::named("cuprita-main"))
            .size(main_width, body_height)
            .child(scroll_area(
                scroll_key(),
                &self.scroll,
                body_height,
                column::view(vec![page], main_width),
            ));
        let body = view::row(Key::named("cuprita-body"))
            .height(body_height)
            .child(nav::view(theme, size.0, self.section))
            .child(main);
        view::col(Key::named("cuprita-root"))
            .size(size.0, size.1)
            .child(topbar::view(theme, mode, self.section.title(), status))
            .child(body)
    }

    /// Tells the page of a section just selected that it is shown.
    fn enter(&mut self) {
        if std::mem::take(&mut self.entered) {
            self.pages[self.section.index()].shown();
        }
    }

    /// An event reached the window: its own (a section picked, the wheel),
    /// else the selected page's.
    pub fn on_event(&mut self, ev: UiEvent) -> Reaction {
        if self.handle(ev.clone()) {
            self.enter();
            return Reaction::Yes;
        }
        self.pages[self.section.index()].event(ev)
    }

    /// A worker's message reached the window; a notice to show, if any.
    pub fn on_section_message(&mut self, msg: SectionMessage) -> Option<Notice> {
        let index = msg.section().index();
        self.pages[index].message(msg)
    }

    /// The shortcut `id` fired; true when the window changed.
    pub fn on_shortcut(&mut self, id: u16) -> bool {
        let selected = self.shortcut_selects(id);
        if selected {
            self.enter();
        }
        selected
    }

    /// Item `index` of the menu on `anchor` was chosen.
    pub fn on_menu_picked(&mut self, anchor: Key, index: usize) {
        self.pages[self.section.index()].menu_picked(anchor, index);
    }

    /// A frame at `now`; true when another one is due.
    pub fn on_tick(&mut self, now: std::time::Instant) -> bool {
        self.pages[self.section.index()].tick(now)
    }

    /// What the selected page says in the top bar (the tests').
    #[cfg(test)]
    pub(crate) fn page_status(&self) -> Option<String> {
        self.page().status()
    }

    #[cfg(test)]
    pub(crate) fn scroll_state(&mut self) -> &mut ScrollState {
        &mut self.scroll
    }

    fn page(&self) -> &dyn SectionView {
        &*self.pages[self.section.index()]
    }
}

impl App for Cuprita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let page = self.page();
        let status = page.status();
        self.frame(cx.theme, cx.size, page.view(cx), status.as_deref())
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        match self.on_event(ev) {
            Reaction::No => {}
            Reaction::Yes => cx.redraw(),
            Reaction::Menu(anchor, items) => {
                cx.open_menu(anchor, items);
                cx.redraw();
            }
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Activate => cx.activate(),
            Message::Section(msg) => {
                if let Some(notice) = self.on_section_message(msg) {
                    cx.show_notice(notice);
                }
                cx.redraw();
            }
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if self.on_shortcut(id) {
            cx.redraw();
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        self.on_menu_picked(anchor, index);
        cx.redraw();
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(scroll_key(), cx);
        if self.on_tick(cx.now()) {
            cx.redraw();
        }
    }
}
