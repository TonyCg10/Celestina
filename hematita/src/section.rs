//! The sections of the window and what each one implements.

use std::sync::Arc;

use celestina_app::{nav::Section as NavSection, AppCx, FieldId, TickCx, UiEvent, View, ViewCx};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key};
use hematita_engine::sampler::Snapshot;

use crate::copy;

/// A page of the window, in the order of the side list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Performance,
    Processes,
    Applications,
    Sensors,
    Services,
    Storage,
}

impl Section {
    /// Every section in the order of the side list and of Ctrl+1 to Ctrl+6
    /// (the Qt build's tab order, kept by the approved preview).
    pub const ALL: [Section; 6] = [
        Section::Performance,
        Section::Processes,
        Section::Applications,
        Section::Sensors,
        Section::Services,
        Section::Storage,
    ];

    /// Where the section stands in [`Section::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Section::Performance => 0,
            Section::Processes => 1,
            Section::Applications => 2,
            Section::Sensors => 3,
            Section::Services => 4,
            Section::Storage => 5,
        }
    }

    /// The title the side list, the top bar and the page show.
    pub const fn title(self) -> &'static str {
        copy::section_title(self)
    }

    /// An English identifier: node keys and the `--log-sections` line.
    pub const fn slug(self) -> &'static str {
        match self {
            Section::Performance => "performance",
            Section::Processes => "processes",
            Section::Applications => "applications",
            Section::Sensors => "sensors",
            Section::Services => "services",
            Section::Storage => "storage",
        }
    }
}

impl NavSection for Section {
    const LIST: &'static [Section] = &Section::ALL;
    const MARKER_KEY: &'static str = "hematita-section-marker";

    fn title(self) -> &'static str {
        Section::title(self)
    }

    /// The semantic icon of the side list (`celestina-style/icons`).
    fn icon(self) -> &'static str {
        match self {
            Section::Performance => "gauge",
            Section::Processes => "view-list",
            Section::Applications => "app-window",
            Section::Sensors => "zap",
            Section::Services => "toolbox",
            Section::Storage => "hard-drive",
        }
    }
}

/// What the workers of the sections send to their section. Each of H2 to H5
/// adds its variant and routes it in [`crate::app::Hematita`]'s `message`.
#[derive(Debug)]
pub enum SectionMessage {
    /// A signal's answer for Procesos.
    Processes(crate::processes::Msg),
    /// A signal's answer for Aplicaciones.
    Applications(crate::processes::Msg),
    /// A unit action's answer for Servicios.
    Services(crate::services::Msg),
    /// A disk read's or a storage worker's answer for Almacenamiento.
    Storage(crate::storage::Msg),
}

impl SectionMessage {
    /// The section the message is for.
    pub fn section(&self) -> Section {
        match self {
            SectionMessage::Processes(_) => Section::Processes,
            SectionMessage::Applications(_) => Section::Applications,
            SectionMessage::Services(_) => Section::Services,
            SectionMessage::Storage(_) => Section::Storage,
        }
    }
}

/// A page of the window. The section of each later unit implements this;
/// until then [`Placeholder`] stands in.
pub trait SectionView {
    /// The page's content, built from the section's state.
    fn view(&self, cx: &ViewCx<'_>) -> View;

    /// A click, an activation, a key or a field change reached the page.
    /// True when it was the page's: nothing else looks at it.
    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) -> bool;

    /// A worker's message for this section.
    fn message(&mut self, msg: SectionMessage, cx: &mut AppCx<'_>);

    /// The sampler's newest snapshot, given to every page, shown or not, so
    /// a page's history keeps running behind another section. True when the
    /// page changed.
    fn snapshot(&mut self, _snapshot: &Arc<Snapshot>) -> bool {
        false
    }

    /// The side list or a shortcut brought this section to the front.
    fn shown(&mut self) {}

    /// Browse the folder `path` (Almacenamiento's folder argument and
    /// hand-off); true when the page took it.
    fn open_folder(&mut self, _path: std::path::PathBuf) -> bool {
        false
    }

    /// The search field the page puts in the title bar, if it has one.
    fn search(&self, _cx: &ViewCx<'_>) -> Option<View> {
        None
    }

    /// The key of that field's node.
    fn search_field_key(&self) -> Option<Key> {
        None
    }

    /// Forgets the searched word, as its field is hidden; the field to empty.
    fn clear_search(&mut self) -> Option<FieldId> {
        None
    }

    /// The item `index` of the context menu opened on `anchor` was chosen.
    /// True when the page changed.
    fn menu_picked(&mut self, _anchor: Key, _index: usize, _cx: &mut AppCx<'_>) -> bool {
        false
    }

    /// The node the keyboard belongs on in the page as it stands, if any.
    fn focus_key(&self) -> Option<Key> {
        None
    }

    /// The status line the top bar shows after the title (what the section is
    /// doing, or an error); nothing by default.
    fn status(&self) -> Option<String> {
        None
    }

    /// A frame is being built: advance what moves or waits with time (a
    /// debounce, a scroll's glide) and ask for another frame while it does.
    fn tick(&mut self, _cx: &mut TickCx<'_>) {}

    /// The dialog this page shows over the window, if any.
    fn modal(&self, _cx: &ViewCx<'_>) -> Option<View> {
        None
    }

    /// Escape with a dialog open: true when the page closed it.
    fn modal_dismissed(&mut self, _cx: &mut AppCx<'_>) -> bool {
        false
    }
}

/// The page of a section whose unit has not landed: its title as a marker.
#[derive(Clone, Copy, Debug)]
pub struct Placeholder {
    pub section: Section,
}

impl SectionView for Placeholder {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        placeholder_page(self.section, cx.theme)
    }

    fn event(&mut self, _ev: UiEvent, _cx: &mut AppCx<'_>) -> bool {
        false
    }

    fn message(&mut self, _msg: SectionMessage, _cx: &mut AppCx<'_>) {}
}

/// The marker a placeholder page draws.
pub fn placeholder_page(section: Section, theme: &Theme) -> View {
    let style = TextStyle {
        size: theme.type_scale.title,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    view::col(Key::indexed("hematita-placeholder", section.index() as u64)).child(view::text(
        section.marker_key(),
        section.title(),
        style,
    ))
}
