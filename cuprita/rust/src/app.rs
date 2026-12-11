//! The application: one window, the section list, the top bar and the page of
//! the selected section.

use celestina_app::{
    scroll_area, App, AppCx, Key, ScrollState, Shortcut, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::Theme;
use celestina_tokens::generated::spacing;
use celestina_ui::view;

use crate::{
    column, nav,
    section::{Placeholder, Section, SectionMessage, SectionView},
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
}

impl Default for Cuprita {
    fn default() -> Self {
        Cuprita::new()
    }
}

impl Cuprita {
    /// A window on the first section, every page a placeholder.
    pub fn new() -> Cuprita {
        Cuprita {
            section: Section::Network,
            pages: Section::ALL
                .map(|section| Box::new(Placeholder { section }) as Box<dyn SectionView>),
            scroll: ScrollState::new(),
            workers: Workers::new(),
            log_sections: false,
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
            UiEvent::Scroll(_, _, dy) => self.scroll.wheel(dy),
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
        if self.handle(ev.clone()) {
            cx.redraw();
            return;
        }
        if self.pages[self.section.index()].event(ev, cx) {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Activate => cx.activate(),
            // R2 to R5 add their variants and route each to its page.
            Message::Section(msg) => match msg {},
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if self.shortcut_selects(id) {
            cx.redraw();
        }
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(scroll_key(), cx);
    }
}
