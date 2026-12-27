//! The four sections of the window and the page each one fills.

use celestina_app::{nav::Section as NavSection, AppCx, ImageCx, MenuItem, UiEvent, View, ViewCx};
use celestina_ui::{FieldId, Key};

use crate::{calls, copy, devices, messages, settings, source::Link};

/// A page of the window, in the order of the side list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Devices,
    Calls,
    Messages,
    Settings,
}

impl Section {
    /// Every section in the order of the side list and of Ctrl+1 to Ctrl+4.
    pub const ALL: [Section; 4] = [
        Section::Devices,
        Section::Calls,
        Section::Messages,
        Section::Settings,
    ];

    /// Where the section stands in [`Section::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Section::Devices => 0,
            Section::Calls => 1,
            Section::Messages => 2,
            Section::Settings => 3,
        }
    }

    /// The title the side list and the top bar show.
    pub const fn title(self) -> &'static str {
        copy::section_title(self)
    }

    /// An English identifier: node keys and the `--log-sections` line.
    pub const fn slug(self) -> &'static str {
        match self {
            Section::Devices => "devices",
            Section::Calls => "calls",
            Section::Messages => "messages",
            Section::Settings => "settings",
        }
    }
}

impl NavSection for Section {
    const LIST: &'static [Section] = &Section::ALL;
    const MARKER_KEY: &'static str = "magnetita-section-marker";

    fn title(self) -> &'static str {
        Section::title(self)
    }

    /// The semantic icon of the side list (`celestina-style/icons`).
    fn icon(self) -> &'static str {
        match self {
            Section::Devices => "phone",
            Section::Calls => "phone-call",
            Section::Messages => "mail",
            Section::Settings => "settings",
        }
    }
}

/// What a page may do with the window while it handles an event or a
/// message. [`AppCx`] is the real one; the tests have a recorder, so a page
/// is tested with no window.
pub trait Cx {
    /// The text of the field `id`, if the window shows it.
    fn field_text(&self, id: FieldId) -> Option<String>;
    fn set_field_text(&mut self, id: FieldId, text: &str);
    /// Opens a menu under `anchor`.
    fn open_menu(&mut self, anchor: Key, items: Vec<MenuItem>);
    /// Opens a row's menu where the right click was.
    fn open_menu_at_pointer(&mut self, anchor: Key, items: Vec<MenuItem>);
    fn focus(&mut self, key: Key);
    /// Offers `text` to the clipboard; whether the offer was taken.
    fn copy(&mut self, text: String) -> bool;
    fn redraw(&mut self);
}

impl Cx for AppCx<'_> {
    fn field_text(&self, id: FieldId) -> Option<String> {
        AppCx::field_text(self, id).map(str::to_owned)
    }

    fn set_field_text(&mut self, id: FieldId, text: &str) {
        AppCx::set_field_text(self, id, text);
    }

    fn open_menu(&mut self, anchor: Key, items: Vec<MenuItem>) {
        AppCx::open_menu(self, anchor, items);
    }

    fn open_menu_at_pointer(&mut self, anchor: Key, items: Vec<MenuItem>) {
        AppCx::open_menu_at_pointer(self, anchor, items);
    }

    fn focus(&mut self, key: Key) {
        AppCx::focus(self, key);
    }

    fn copy(&mut self, text: String) -> bool {
        AppCx::copy(self, text)
    }

    fn redraw(&mut self) {
        AppCx::redraw(self);
    }
}

/// What a worker of a page sends back to it.
#[derive(Debug)]
pub enum PageMessage {
    Devices(devices::Msg),
    Calls(calls::Msg),
    Messages(messages::Msg),
    Settings(settings::Msg),
}

impl PageMessage {
    /// The section whose page the message is for.
    pub fn section(&self) -> Section {
        match self {
            PageMessage::Devices(_) => Section::Devices,
            PageMessage::Calls(_) => Section::Calls,
            PageMessage::Messages(_) => Section::Messages,
            PageMessage::Settings(_) => Section::Settings,
        }
    }
}

/// A page of the window. `devices.rs`, `calls.rs`, `messages.rs` and `settings.rs` implement
/// it; [`Placeholder`] stands in for a page not written.
pub trait Page {
    /// The page's content.
    fn view(&self, cx: &ViewCx<'_>) -> View;

    /// The start of a frame: upload the pictures the page decoded.
    fn images(&mut self, _cx: &mut ImageCx<'_>) {}

    /// A click, an activation, a field change or a key reached the page;
    /// true when it was the page's (the window is redrawn).
    fn event(&mut self, _ev: &UiEvent, _cx: &mut dyn Cx) -> bool {
        false
    }

    /// A worker's answer for this page; true when the page changed.
    fn message(&mut self, _msg: PageMessage, _cx: &mut dyn Cx) -> bool {
        false
    }

    /// The window's newest confirmed reading of the daemon, given to every
    /// page, shown or not. True when the page changed.
    fn link(&mut self, _link: &Link, _cx: &mut dyn Cx) -> bool {
        false
    }

    /// The daemon said something changed.
    fn daemon_changed(&mut self, _cx: &mut dyn Cx) {}

    /// `--pick-app`: open the phone's app picker as soon as it can.
    fn pick_app(&mut self) {}

    /// The side list or a shortcut brought this page to the front.
    fn shown(&mut self, _cx: &mut dyn Cx) {}

    /// Another page was brought to the front.
    fn hidden(&mut self) {}

    /// The control after the title in the top bar (a button), if any.
    fn trailing(&self, _cx: &ViewCx<'_>) -> Option<View> {
        None
    }

    /// What stays above the scrolled page (a search field, a thread's
    /// head) and its height, if any.
    fn header(&self, _cx: &ViewCx<'_>) -> Option<(View, f32)> {
        None
    }

    /// The search field the title band holds, if the page has one now.
    fn search(&self, _cx: &ViewCx<'_>) -> Option<View> {
        None
    }

    /// The person opened the search where the band only has room for its
    /// button.
    fn search_open(&self) -> bool {
        false
    }

    /// Ctrl+F: opens and focuses the page's search; true when it has one.
    fn find(&mut self, _cx: &mut dyn Cx) -> bool {
        false
    }

    /// The dialog this page shows over the window, if any.
    fn modal(&self, _cx: &ViewCx<'_>) -> Option<View> {
        None
    }

    /// Escape with a dialog open: true when the page closed it.
    fn modal_dismissed(&mut self, _cx: &mut dyn Cx) -> bool {
        false
    }

    /// Item `index` of the menu opened on `anchor` was chosen.
    fn menu_picked(&mut self, _anchor: Key, _index: usize, _cx: &mut dyn Cx) -> bool {
        false
    }

    /// A dialog of the page takes the wheel: the window's scroll leaves it.
    fn holds_wheel(&self) -> bool {
        false
    }

    /// The page's content grew at its end (a thread opened or got a new
    /// message): true once, and the window scrolls to the end.
    fn pin_end(&mut self) -> bool {
        false
    }

    /// The page went back to its first screen (a thread closed): true
    /// once, and the window scrolls to the top.
    fn pin_start(&mut self) -> bool {
        false
    }

    /// Whether a drag of files may land on the node keyed `key`.
    fn accepts_drop(&self, _key: Key) -> bool {
        false
    }

    /// A count the side list shows on the section's item; zero shows none.
    fn badge(&self) -> u32 {
        0
    }

    /// The device whose mirror window is open, or none (the mirror's chunk
    /// calls it through [`crate::app::Magnetita::set_mirror_open`]).
    fn mirror_open(&mut self, _device: Option<String>) {}
}

/// The page of a section whose chunk has not landed: its title as a marker.
#[derive(Clone, Copy, Debug)]
pub struct Placeholder {
    pub section: Section,
}

impl Page for Placeholder {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        use celestina_paint::{Role, TextStyle, Weight};
        use celestina_ui::view;

        let style = TextStyle {
            size: cx.theme.type_scale.title,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextHi,
        };
        view::col(Key::indexed(
            "magnetita-placeholder",
            self.section.index() as u64,
        ))
        .child(view::text(
            self.section.marker_key(),
            self.section.title(),
            style,
        ))
    }
}
