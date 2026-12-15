//! The side list of sections, and its icon rail under 720 px of width (the
//! approved preview's navigation).

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{border, control, icon, radius, size, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use crate::section::Section;

/// The gap between two items: the preview's 2 px. Token candidate: none
/// names it.
const ITEM_GAP: f32 = 2.0;

/// How the list is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavMode {
    /// Icon and title, 208 px wide.
    List,
    /// Icons only, 56 px wide.
    Rail,
}

/// The mode for a window `width` logical px wide.
pub fn mode(width: f32) -> NavMode {
    if width < control::SIDEBAR_COLLAPSE_BELOW {
        NavMode::Rail
    } else {
        NavMode::List
    }
}

/// How wide the list takes in `mode`.
pub const fn width(mode: NavMode) -> f32 {
    match mode {
        NavMode::List => control::SIDEBAR_WIDTH,
        NavMode::Rail => control::SIDEBAR_RAIL_WIDTH,
    }
}

/// The key of the whole list.
pub fn root_key() -> Key {
    Key::named("cuprita-nav")
}

/// The key of a section's item.
pub fn item_key(section: Section) -> Key {
    Key::indexed("cuprita-nav-item", section.index() as u64)
}

/// The section whose item is keyed `key`.
pub fn section_of(key: Key) -> Option<Section> {
    Section::ALL
        .into_iter()
        .find(|section| item_key(*section) == key)
}

/// The list for a window `window_width` wide, with `current` selected.
pub fn view(theme: &Theme, window_width: f32, current: Section) -> View {
    let mode = mode(window_width);
    let items = Section::ALL
        .into_iter()
        .map(|section| item(theme, mode, section, section == current));
    view::col(root_key())
        .width(width(mode))
        .gap(ITEM_GAP)
        .padding_sides(spacing::XS, spacing::SM, size::WINDOW_MARGIN)
        .children(items)
}

fn item(theme: &Theme, mode: NavMode, section: Section, current: bool) -> View {
    let ink = if current { Role::TextHi } else { Role::TextLo };
    let glyph = view::icon(
        Key::indexed("cuprita-nav-icon", section.index() as u64),
        section.icon(),
        icon::MD,
    )
    .tint(if current { Role::AccentLink } else { ink });
    let mut item = view::row(item_key(section))
        .height(spacing::ROW_HEIGHT)
        .radius(radius::MD)
        .plate(celestina_ui::Plate::Piece)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
        .child(glyph);
    if current {
        item = item.fill(Role::SurfaceSelected);
    }
    item.style.align_items = AlignItems::CENTER;
    match mode {
        NavMode::List => {
            item = item.padding_xy(spacing::MD, 0.0).gap(spacing::MD);
            let style = TextStyle {
                size: theme.type_scale.body,
                weight: if current {
                    Weight::Semibold
                } else {
                    Weight::Regular
                },
                tabular: false,
                role: ink,
            };
            item.child(view::text(
                Key::indexed("cuprita-nav-title", section.index() as u64),
                section.title(),
                style,
            ))
        }
        NavMode::Rail => {
            item.style.justify_content = JustifyContent::CENTER;
            // The rail shows no title: the label popup names the section.
            item.label(section.title())
        }
    }
}
