//! The application: one window, the section list, the top bar and the page of
//! the selected section.

use celestina_app::nav::Section as _;
use celestina_app::{
    nav, scroll_area, topbar, App, AppCx, ImageCx, Key, Notice, ScrollState, SecretInput, Shortcut,
    TickCx, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{self as pieces, Frame};
use celestina_ui::view;

use crate::{
    appearance, audio, bluetooth, boot, copy,
    fake::Mode,
    material, network,
    section::{Fields, Reaction, Section, SectionMessage, SectionView},
    worker::Workers,
};

/// The prefix of the keys the toolkit's side list and top bar give their nodes.
const PREFIX: &str = "cuprita";

/// What the workers and the hand-off send to the loop.
#[derive(Debug)]
pub enum Message {
    /// A second launch asked this window to come forward.
    Activate,
    /// A worker's result for a section.
    Section(SectionMessage),
}

/// The xkb keysym of the digit `n` (1 to 6): the keys are their ASCII codes.
const KEYSYM_DIGIT_ZERO: u32 = 0x30;

/// The id of the Menu key and of Shift+F10: the context menu of what has the
/// focus. Neither types text, so neither is taken from a field the way a
/// bare letter would be.
pub const CONTEXT_MENU_KEY: u16 = 10;
pub const CONTEXT_MENU_SHIFT_F10: u16 = 11;
/// The xkb keysyms of the Menu key and of F10.
const KEYSYM_MENU: u32 = 0xff67;
const KEYSYM_F10: u32 = 0xffc7;

/// Ctrl+1 to Ctrl+6, one per section, and the context menu keys.
pub fn shortcuts() -> Vec<Shortcut> {
    let mut all: Vec<Shortcut> = Section::ALL
        .into_iter()
        .map(|section| Shortcut {
            id: section.shortcut_id(),
            keysym: KEYSYM_DIGIT_ZERO + u32::from(section.shortcut_id()),
            ctrl: true,
            shift: false,
            alt: false,
        })
        .collect();
    all.push(Shortcut {
        id: CONTEXT_MENU_KEY,
        keysym: KEYSYM_MENU,
        ctrl: false,
        shift: false,
        alt: false,
    });
    all.push(Shortcut {
        id: CONTEXT_MENU_SHIFT_F10,
        keysym: KEYSYM_F10,
        ctrl: false,
        shift: true,
        alt: false,
    });
    all
}

/// Whether a wheel turn over the node keyed `key` scrolls the page. The wheel
/// over the section list is the list's, not the page's; the toolkit keys the
/// event by the topmost interactive node under the pointer and does not
/// expose the scroll area's own key, so the list is what is excluded.
pub fn scrolls_page(key: Key) -> bool {
    nav::section_of(PREFIX, &Section::ALL, key).is_none()
}

fn scroll_key() -> Key {
    Key::named("cuprita-scroll")
}

/// The one `App` value of the window.
pub struct Cuprita {
    section: Section,
    /// One page per section, in the order of [`Section::ALL`].
    pages: [Box<dyn SectionView>; 6],
    scroll: ScrollState,
    workers: Workers,
    log_sections: bool,
    /// The section was selected and its page has not been told yet. The first
    /// section is told on the first frame.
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
        Cuprita::with_mode(Mode::from_env(crate::fake::VARIABLE))
    }

    /// A window on the first section over the backends of `mode`.
    pub fn with_mode(mode: Mode) -> Cuprita {
        Cuprita::with_workers(mode, Workers::new())
    }

    /// [`Cuprita::with_mode`] over the given way to start workers.
    pub fn with_workers(mode: Mode, workers: Workers) -> Cuprita {
        let pages = Section::ALL.map(|section| match section {
            Section::Audio => {
                Box::new(audio::Page::new(mode, workers.clone())) as Box<dyn SectionView>
            }
            Section::Network => {
                Box::new(network::Page::new(mode, workers.clone())) as Box<dyn SectionView>
            }
            Section::Bluetooth => {
                Box::new(bluetooth::Page::new(mode, workers.clone())) as Box<dyn SectionView>
            }
            Section::Appearance => {
                Box::new(appearance::Page::new(mode, workers.clone())) as Box<dyn SectionView>
            }
            Section::Material => {
                Box::new(material::Page::new(mode, workers.clone())) as Box<dyn SectionView>
            }
            Section::Boot => {
                Box::new(boot::Page::new(mode, workers.clone())) as Box<dyn SectionView>
            }
        });
        Cuprita {
            section: Section::Network,
            pages,
            scroll: ScrollState::new(),
            workers,
            log_sections: false,
            entered: true,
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
        self.pages[self.section.index()].hidden();
        self.section = section;
        self.entered = true;
        self.scroll = ScrollState::new();
        if self.log_sections {
            eprintln!("cuprita: section {}", section.slug());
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
                nav::section_of(PREFIX, &Section::ALL, key)
                    .is_some_and(|section| self.select(section))
            }
            UiEvent::Scroll(key, _, dy) => scrolls_page(key) && self.scroll.wheel(dy),
            _ => false,
        }
    }

    /// The whole window of `cx.size` in the suite's page frame, with `page`
    /// as the content of the selected section and `status` after the title.
    pub fn frame(&self, page: View, status: Option<&str>, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = cx.size;
        let body_height = (height - theme.metrics.title_band).max(0.0);
        let page_width = crate::cards::content_width(theme, width);
        let content = scroll_area(
            scroll_key(),
            &self.scroll,
            (body_height - theme.metrics.window_margin).max(0.0),
            // The scroll area lays its content out against the root's width,
            // not its parent's: the width is stated.
            view::col(Key::named("cuprita-column"))
                .width(page_width)
                .child(nav::section_page(PREFIX, self.section.index(), page)),
        );
        let spec = Frame {
            brand: Some(copy::APP_NAME),
            leading: None,
            title: self.section.title(),
            search: None,
            search_open: false,
            trailing: status.map(|status| topbar::status_line(theme, PREFIX, status)),
            trailing_width: 0.0,
            nav: Some(nav::side_list(
                theme,
                PREFIX,
                &Section::ALL,
                self.section,
                width,
            )),
            content,
        };
        pieces::frame(PREFIX, spec, cx)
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
        // A field edited is the page's under the dialog, never the dialog's
        // (its own are secrets): the key may come before the dialog's frame.
        if matches!(ev, UiEvent::FieldChanged(_)) {
            return self.pages[self.section.index()].event(ev);
        }
        // While a dialog is open the window's tree is not the one the events
        // come from: they are the dialog's, and its page's, whichever section
        // is selected.
        if let Some(index) = self.pages.iter().position(|page| page.modal_open()) {
            return self.pages[index].event(ev);
        }
        if self.handle(ev.clone()) {
            self.enter();
            return Reaction::Yes;
        }
        self.pages[self.section.index()].event(ev)
    }

    /// The dialog of whichever page asks for one, if any.
    pub fn modal_view(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.pages.iter().find_map(|page| page.modal(cx))
    }

    /// Escape with a dialog open: the page that owns it answers.
    pub fn on_modal_dismissed(&mut self) -> bool {
        self.pages
            .iter_mut()
            .any(|page| page.dismiss_modal() != Reaction::No)
    }

    /// The password field the node keyed `key` shows, in the dialog of
    /// whichever page owns it.
    pub fn secret_of(&mut self, key: Key) -> Option<&mut SecretInput> {
        let index = (0..self.pages.len()).find(|&i| self.pages[i].secret(key).is_some())?;
        self.pages[index].secret(key)
    }

    /// Menu or Shift+F10: the menu of what has the focus on the selected
    /// page.
    pub fn on_context_menu(&mut self) -> Reaction {
        self.pages[self.section.index()].context_menu()
    }

    /// The keyboard focus, as the last frame saw it, under the selected
    /// page's focus scope.
    pub fn on_focus(&mut self, key: Option<Key>) {
        self.pages[self.section.index()].focused(key);
    }

    /// The window's handlers ran: every page reads what its fields hold and
    /// may fill one; true when a page changed.
    pub fn on_fields(&mut self, fields: &mut dyn Fields) -> bool {
        self.pages
            .iter_mut()
            .fold(false, |changed, page| page.fields(fields) | changed)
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
        // The window the person opens on starts its worker here, once the
        // loop that receives its answers runs.
        self.enter();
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
        self.frame(page.view(cx), status.as_deref(), cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        match self.on_event(ev) {
            Reaction::No => {}
            Reaction::Yes => cx.redraw(),
            Reaction::Menu(anchor, items) => {
                cx.open_menu(anchor, items);
                cx.redraw();
            }
            Reaction::Notice(notice) => {
                cx.show_notice(notice);
                cx.redraw();
            }
        }
        // A key may have edited a field.
        if self.on_fields(cx) {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Activate => cx.activate(),
            Message::Section(msg) => {
                if let Some(notice) = self.on_section_message(msg) {
                    cx.show_notice(notice);
                }
                self.on_fields(cx);
                cx.redraw();
            }
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if matches!(id, CONTEXT_MENU_KEY | CONTEXT_MENU_SHIFT_F10) {
            if let Reaction::Menu(anchor, items) = self.on_context_menu() {
                cx.open_menu(anchor, items);
                cx.redraw();
            }
            return;
        }
        if self.on_shortcut(id) {
            cx.redraw();
        }
        self.on_fields(cx);
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.modal_view(cx)
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        if self.on_modal_dismissed() {
            cx.redraw();
        }
    }

    fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        self.secret_of(key)
    }

    fn secret_changed(&mut self, _key: Key, cx: &mut AppCx<'_>) {
        cx.redraw();
    }

    fn menu_picked(&mut self, anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        self.on_menu_picked(anchor, index);
        self.on_fields(cx);
        cx.redraw();
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        for page in &mut self.pages {
            page.images(cx);
        }
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(scroll_key(), cx);
        let scope = self.page().focus_scope();
        let focus = scope.and_then(|scope| cx.focused_within(scope));
        self.on_focus(focus.map(|(key, _)| key));
        let waiting = self.on_tick(cx.now());
        // The last frame may have replaced a field (a resize that moves its
        // card to another column).
        if self.on_fields(cx) || waiting {
            cx.redraw();
        }
    }
}
