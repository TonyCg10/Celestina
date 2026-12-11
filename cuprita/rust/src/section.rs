//! The sections of the window and what each one implements.

use celestina_app::{AppCx, UiEvent, View, ViewCx};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key};

use crate::copy;

/// A page of the window, in the order of the side list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Network,
    Bluetooth,
    Audio,
    Appearance,
}

impl Section {
    /// Every section in the order of the side list and of Ctrl+1 to Ctrl+4
    /// (the approved preview's order).
    pub const ALL: [Section; 4] = [
        Section::Network,
        Section::Bluetooth,
        Section::Audio,
        Section::Appearance,
    ];

    /// Where the section stands in [`Section::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Section::Network => 0,
            Section::Bluetooth => 1,
            Section::Audio => 2,
            Section::Appearance => 3,
        }
    }

    /// The title the side list, the top bar and the page show.
    pub const fn title(self) -> &'static str {
        copy::section_title(self)
    }

    /// The semantic icon of the side list (`celestina-style/icons`).
    pub const fn icon(self) -> &'static str {
        match self {
            Section::Network => "wifi",
            Section::Bluetooth => "bluetooth",
            Section::Audio => "media-volume",
            Section::Appearance => "paintbrush",
        }
    }

    /// An English identifier: node keys and the `--log-sections` line.
    pub const fn slug(self) -> &'static str {
        match self {
            Section::Network => "network",
            Section::Bluetooth => "bluetooth",
            Section::Audio => "audio",
            Section::Appearance => "appearance",
        }
    }

    /// The id of the window shortcut Ctrl+`n` (1 to 4) of this section.
    pub fn shortcut_id(self) -> u16 {
        u16::try_from(self.index() + 1).unwrap_or(0)
    }

    /// The section the shortcut `id` of [`Section::shortcut_id`] selects.
    pub fn from_shortcut(id: u16) -> Option<Section> {
        let index = usize::from(id).checked_sub(1)?;
        Section::ALL.get(index).copied()
    }

    /// The key of the node that marks the section's page.
    pub fn marker_key(self) -> Key {
        Key::indexed("cuprita-section-marker", self.index() as u64)
    }
}

/// What the workers of the sections send to their section. Each of R2 to R5
/// adds its variant (`Audio(audio::Msg)` and so on) and routes it in
/// [`crate::app::Cuprita`]'s `message`; none exists yet.
#[derive(Debug)]
pub enum SectionMessage {}

/// A page of the window. The section of each later unit implements this;
/// until then [`Placeholder`] stands in.
pub trait SectionView {
    /// The page's content, built from the section's state.
    fn view(&self, cx: &ViewCx<'_>) -> View;

    /// A click, an activation, a field or slider change reached the page.
    /// True when it was the page's: nothing else looks at it.
    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) -> bool;

    /// A worker's message for this section.
    fn message(&mut self, msg: SectionMessage, cx: &mut AppCx<'_>);

    /// The status line the top bar shows after the title (what the section is
    /// doing, or an error); nothing by default.
    fn status(&self) -> Option<String> {
        None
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

    fn message(&mut self, msg: SectionMessage, _cx: &mut AppCx<'_>) {
        match msg {}
    }
}

/// The marker a placeholder page draws.
pub fn placeholder_page(section: Section, theme: &Theme) -> View {
    let style = TextStyle {
        size: theme.type_scale.title,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    view::col(Key::indexed("cuprita-placeholder", section.index() as u64)).child(view::text(
        section.marker_key(),
        section.title(),
        style,
    ))
}
