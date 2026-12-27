//! The five sections of the window and what a page that is not written here implements.

use celestina_app::{nav::Section as NavSection, AppCx, TickCx, UiEvent, View, ViewCx};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key};
use malaquita_core::install::HelperState;
use malaquita_core::leftovers::trash::Report;

use crate::{
    copy, dialogs::Dialog, history, installed, jobs::Job, maintenance, source::Operate, updates,
};

/// A page of the window, in the order of the side list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Explore,
    Installed,
    Updates,
    Maintenance,
    History,
}

impl Section {
    /// Every section in the order of the side list and of Ctrl+1 to Ctrl+5.
    pub const ALL: [Section; 5] = [
        Section::Explore,
        Section::Installed,
        Section::Updates,
        Section::Maintenance,
        Section::History,
    ];

    /// Where the section stands in [`Section::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Section::Explore => 0,
            Section::Installed => 1,
            Section::Updates => 2,
            Section::Maintenance => 3,
            Section::History => 4,
        }
    }

    /// The title the side list, the top bar and the page show.
    pub const fn title(self) -> &'static str {
        match self {
            Section::Explore => copy::section::EXPLORE,
            Section::Installed => copy::section::INSTALLED,
            Section::Updates => copy::section::UPDATES,
            Section::Maintenance => copy::section::MAINTENANCE,
            Section::History => copy::section::HISTORY,
        }
    }

    /// An English identifier: node keys and the `--log-sections` line.
    pub const fn slug(self) -> &'static str {
        match self {
            Section::Explore => "explore",
            Section::Installed => "installed",
            Section::Updates => "updates",
            Section::Maintenance => "maintenance",
            Section::History => "history",
        }
    }

    /// The word `--page` takes (the names the shell and Barita use).
    pub const fn page_word(self) -> &'static str {
        match self {
            Section::Explore => "explorar",
            Section::Installed => "instalados",
            Section::Updates => "actualizaciones",
            Section::Maintenance => "mantenimiento",
            Section::History => "historial",
        }
    }

    /// The section a `--page` word names.
    pub fn from_page_word(word: &str) -> Option<Section> {
        Section::ALL
            .into_iter()
            .find(|section| section.page_word() == word)
    }
}

impl NavSection for Section {
    const LIST: &'static [Section] = &Section::ALL;
    const MARKER_KEY: &'static str = "malaquita-section-marker";

    fn title(self) -> &'static str {
        Section::title(self)
    }

    /// The semantic icon of the side list (`celestina-style/icons`).
    fn icon(self) -> &'static str {
        match self {
            Section::Explore => "view-grid",
            Section::Installed => "package",
            Section::Updates => "view-refresh",
            Section::Maintenance => "eraser",
            Section::History => "clock-arrow-up",
        }
    }
}

/// What the workers of the pages send to their page.
#[derive(Debug)]
pub enum SectionMessage {
    Installed(installed::Msg),
    Updates(updates::Msg),
    Maintenance(maintenance::Msg),
    History(history::Msg),
}

impl SectionMessage {
    /// The section the message is for.
    pub fn section(&self) -> Section {
        match self {
            SectionMessage::Installed(_) => Section::Installed,
            SectionMessage::Updates(_) => Section::Updates,
            SectionMessage::Maintenance(_) => Section::Maintenance,
            SectionMessage::History(_) => Section::History,
        }
    }
}

/// What a page asks the window for: the window owns the dialogs and the panel.
#[derive(Debug)]
pub enum PageRequest {
    /// Shows the removal plan of a package or a Flatpak app, and runs it on a yes.
    Remove(Operate),
    /// Queues a job in the panel.
    Run(Job),
    /// Opens a confirmation dialog.
    Confirm(Box<Dialog>),
    /// Opens the card of an application or package.
    OpenCard(String),
    /// The card of a package by its name, skipping the catalog of applications.
    OpenPackage(String),
    /// Opens an `https` address in the browser.
    OpenUrl(String),
    /// Asks the file chooser for an `AppImage`.
    ChooseAppimage,
    /// Opens the card of an installed `AppImage`.
    OpenAppimage(String),
    /// Opens Barita's permissions of an isolation profile.
    OpenProfile(String),
    /// Forgets the last failure of an `AppImage`.
    DismissAppimage(String),
    /// Asks before removing an installed `AppImage`.
    RemoveAppimage(String),
    /// Runs `kitty -e sudo pacman -Syu`.
    TerminalUpdate,
}

/// Where a page's data stands.
#[derive(Debug, Default)]
pub enum Load<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed,
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(value) => Some(value),
            _ => None,
        }
    }
}

/// A page of the window that is not Explorar.
pub trait SectionView {
    /// The page's content for an area `area` px, built from the section's state.
    fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View;

    /// A click, an activation, a key or a field change reached the page.
    /// True when it was the page's: nothing else looks at it.
    fn event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool;

    /// A worker's message for this section.
    fn message(&mut self, msg: SectionMessage, cx: &mut AppCx<'_>);

    /// The row of the menu opened on `anchor` that was chosen; true when it was the page's.
    fn menu_picked(&mut self, _anchor: Key, _index: usize) -> bool {
        false
    }

    /// The side list or a shortcut brought this section to the front: it reads its data
    /// when it has none.
    fn shown(&mut self) {}

    /// The window started: a page whose count shows on the side list reads early.
    fn warm(&mut self) {}

    /// Calisto's areas changed.
    fn calisto_changed(&mut self) {}

    /// An operation changed the machine: the data is stale and is read again next time.
    fn invalidate(&mut self) {}

    /// A job moved folders to the Trash.
    fn trashed(&mut self, _report: &Report) {}

    /// The helper's state, read at start.
    fn set_helper(&mut self, _state: &HelperState) {}

    /// What the page asks the window for since the last call.
    fn take_requests(&mut self) -> Vec<PageRequest> {
        Vec::new()
    }

    /// The status line the top bar shows after the title; nothing by default.
    fn status(&self) -> Option<String> {
        None
    }

    /// The count on the side list's item: the pending updates for Actualizaciones.
    fn badge(&self) -> u32 {
        0
    }

    /// A frame is being built: advance what moves or waits with time.
    fn tick(&mut self, _cx: &mut TickCx<'_>) {}
}

/// The marker a page draws before it has content.
pub fn placeholder_page(section: Section, theme: &Theme) -> View {
    let style = TextStyle {
        size: theme.type_scale.title,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    view::col(Key::indexed(
        "malaquita-placeholder",
        section.index() as u64,
    ))
    .child(view::text(section.marker_key(), section.title(), style))
}
