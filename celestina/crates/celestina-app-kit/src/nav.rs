//! The side list of sections an application's window shows at its left, and
//! its icon rail under 720 px of width (the approved preview's navigation).
//!
//! The application names its sections by implementing [`Section`] and passes
//! them in the order of the list, with a key prefix of its own so two
//! applications' trees never share a key.

use celestina_paint::{Role, TextStyle, Theme, Weight, LINE_HEIGHT};
use celestina_tokens::generated::{border, control, icon, opacity, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto, Position};

/// The gap between two items: the preview's 2 px. Token candidate: none
/// names it.
const ITEM_GAP: f32 = 2.0;

/// The badge's height and least width: a pill the size of a small chip.
/// Token candidate: none names it.
const BADGE_SIZE: f32 = 18.0;
/// The unread dot the rail shows in place of the number. Token candidate.
const BADGE_DOT: f32 = 8.0;
/// Counts above this read `99+`.
const BADGE_MAX: u32 = 99;

/// A page of an application's window, as far as the side list shows it.
pub trait Section: Copy + Eq + 'static {
    /// The title the list shows beside the icon, and the rail names the item
    /// with.
    fn title(self) -> &'static str;

    /// The semantic icon of the item (`celestina-style/icons`).
    fn icon(self) -> &'static str;

    /// Every section in the order of the side list and of Ctrl+1 to Ctrl+9.
    const LIST: &'static [Self];

    /// The key name of the node that marks a section's page, such as
    /// `cuprita-section-marker`.
    const MARKER_KEY: &'static str;

    /// The id of the window shortcut Ctrl+`n` of this section: its place in
    /// [`Section::LIST`] plus one; 0 for a section the list lacks.
    fn shortcut_id(self) -> u16 {
        Self::LIST
            .iter()
            .position(|candidate| *candidate == self)
            .and_then(|index| u16::try_from(index + 1).ok())
            .unwrap_or(0)
    }

    /// The section the shortcut `id` of [`Section::shortcut_id`] selects.
    fn from_shortcut(id: u16) -> Option<Self> {
        let index = usize::from(id).checked_sub(1)?;
        Self::LIST.get(index).copied()
    }

    /// The key of the node that marks the section's page.
    fn marker_key(self) -> Key {
        let index = Self::LIST
            .iter()
            .position(|candidate| *candidate == self)
            .unwrap_or(0);
        Key::indexed(Self::MARKER_KEY, index as u64)
    }
}

/// How the list is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavMode {
    /// Icon and title, 232 px wide.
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

/// How wide the plate of the list is: [`width`] less the margin between the window's left
/// edge and the plate, the same 16 px Siderita keeps around its side panel.
pub const fn plate_width(mode: NavMode) -> f32 {
    width(mode) - size::WINDOW_MARGIN
}

/// The key of the whole list of the application keyed `prefix`.
pub fn root_key(prefix: &str) -> Key {
    Key::named(&format!("{prefix}-nav"))
}

/// The key of the item at `index` of the list.
pub fn item_key_at(prefix: &str, index: usize) -> Key {
    Key::indexed(&format!("{prefix}-nav-item"), index as u64)
}

/// The key of `section`'s item in the list of `sections`; [`Key::STALE`]
/// when the section is not in it.
pub fn item_key<S: Section>(prefix: &str, sections: &[S], section: S) -> Key {
    sections
        .iter()
        .position(|candidate| *candidate == section)
        .map_or(Key::STALE, |index| item_key_at(prefix, index))
}

/// The section of `sections` whose item is keyed `key`.
pub fn section_of<S: Section>(prefix: &str, sections: &[S], key: Key) -> Option<S> {
    sections
        .iter()
        .enumerate()
        .find(|(index, _)| item_key_at(prefix, *index) == key)
        .map(|(_, section)| *section)
}

/// The page of the section at `index`, under a node keyed by it: a change
/// of section swaps the whole page (the old one fades and blurs out, the new
/// one fades in sharpening), even where two sections build nodes of the same
/// keys, which would otherwise change in place at once.
pub fn section_page(prefix: &str, index: usize, page: View) -> View {
    view::col(Key::named(&format!("{prefix}-section-{index}"))).child(page)
}

/// The list of `sections` for a window `window_width` wide, with `current`
/// selected: the rail under 720 px, each icon named by a label.
pub fn side_list<S: Section>(
    theme: &Theme,
    prefix: &str,
    sections: &[S],
    current: S,
    window_width: f32,
) -> View {
    side_list_with_badges(theme, prefix, sections, current, window_width, |_| 0)
}

/// [`side_list`] where `badge(section)` is a count shown on the item: a
/// pill with the number beside the title, a dot on the rail's icon. Zero
/// shows nothing.
pub fn side_list_with_badges<S: Section>(
    theme: &Theme,
    prefix: &str,
    sections: &[S],
    current: S,
    window_width: f32,
    badge: impl Fn(S) -> u32,
) -> View {
    let (entries, at) = entries_of(sections, current, badge);
    side_list_entries(theme, prefix, &entries, at, window_width, None)
}

/// [`side_list_with_badges`] in a plate `room` px tall: when the items do not
/// fit at the row height, rows and marker tighten alike; when they do, the
/// list is the same.
pub fn side_list_fitted<S: Section>(
    theme: &Theme,
    prefix: &str,
    sections: &[S],
    current: S,
    window_width: f32,
    room: f32,
    badge: impl Fn(S) -> u32,
) -> View {
    let (entries, at) = entries_of(sections, current, badge);
    let row = fitted_row(sections.len(), room);
    entries_view(theme, prefix, &entries, at, window_width, None, row)
}

/// The sections as entries, and the place of `current` among them.
fn entries_of<S: Section>(
    sections: &[S],
    current: S,
    badge: impl Fn(S) -> u32,
) -> (Vec<NavEntry<'static>>, usize) {
    let entries = sections
        .iter()
        .map(|section| NavEntry::Item {
            icon: section.icon(),
            title: section.title(),
            badge: badge(*section),
        })
        .collect();
    let at = sections
        .iter()
        .position(|section| *section == current)
        .unwrap_or(usize::MAX);
    (entries, at)
}

/// The height of each of `count` items in a plate `room` px tall: the row
/// height, or less, down to the badge's, when they would not fit.
fn fitted_row(count: usize, room: f32) -> f32 {
    let count = count.max(1) as f32;
    let free = room - 2.0 * spacing::XS - (count - 1.0) * ITEM_GAP;
    (free / count)
        .floor()
        .clamp(BADGE_SIZE, spacing::ROW_HEIGHT)
}

/// One line of the list an application builds at run time: an item or the
/// label of the group that follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavEntry<'a> {
    /// A page of the window.
    Item {
        /// The semantic icon (`celestina-style/icons`).
        icon: &'static str,
        /// The title beside the icon; the rail names the item with it.
        title: &'a str,
        /// A count shown on the item; zero shows nothing.
        badge: u32,
    },
    /// An item with a status text at its end and an optional muted look: a
    /// device row with its battery, dimmed while it has no connection. The
    /// rail shows the icon only, muted the same way.
    Status {
        /// The semantic icon (`celestina-style/icons`).
        icon: &'static str,
        /// The title beside the icon; the rail names the item with it.
        title: &'a str,
        /// The text at the end of the row, if any.
        detail: Option<Detail<'a>>,
        /// Whether the item is shown as unavailable; it stays selectable.
        muted: bool,
    },
    /// A label over the items after it; the rail does not show it.
    Group(&'a str),
}

/// The status text at the end of a [`NavEntry::Status`] row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Detail<'a> {
    /// The words, short: the row reserves [`DETAIL_ROOM`] for them.
    pub text: &'a str,
    /// Whether it warns (the warning ink) instead of the quiet one.
    pub warning: bool,
}

/// What a row's status text takes ("100 %" at the small size). Token candidate.
pub const DETAIL_ROOM: f32 = 36.0;

/// How many items `entries` holds: the count Ctrl+1 to Ctrl+9 and the
/// keyboard order run over.
pub fn item_count(entries: &[NavEntry<'_>]) -> usize {
    entries
        .iter()
        .filter(|entry| !matches!(entry, NavEntry::Group(_)))
        .count()
}

/// The place among the items of the entry `key` names; groups are not items.
pub fn item_index_of(prefix: &str, entries: &[NavEntry<'_>], key: Key) -> Option<usize> {
    (0..item_count(entries)).find(|index| item_key_at(prefix, *index) == key)
}

/// The item Ctrl+`n` selects, where `id` is `n`: the `id`-th item, groups
/// skipped; `None` past the last one.
pub fn item_of_shortcut(entries: &[NavEntry<'_>], id: u16) -> Option<usize> {
    let index = usize::from(id).checked_sub(1)?;
    (index < item_count(entries)).then_some(index)
}

/// The list of `entries` for a window `window_width` wide. `current` counts
/// items only (groups skipped); one past the last, or `usize::MAX`, selects
/// none. `footer` sits at the foot of the card, inside it.
pub fn side_list_entries(
    theme: &Theme,
    prefix: &str,
    entries: &[NavEntry<'_>],
    current: usize,
    window_width: f32,
    footer: Option<View>,
) -> View {
    entries_view(
        theme,
        prefix,
        entries,
        current,
        window_width,
        footer,
        spacing::ROW_HEIGHT,
    )
}

/// [`side_list_entries`] with items `row` px tall.
fn entries_view(
    theme: &Theme,
    prefix: &str,
    entries: &[NavEntry<'_>],
    current: usize,
    window_width: f32,
    footer: Option<View>,
    row: f32,
) -> View {
    let mode = mode(window_width);
    // The marker's place follows the height of everything above the item.
    let mut y = spacing::XS;
    let mut marker_y = None;
    let mut ordinal = 0;
    let mut lines = Vec::with_capacity(entries.len());
    for (at, entry) in entries.iter().enumerate() {
        match *entry {
            NavEntry::Group(label) => {
                if mode == NavMode::List {
                    lines.push(group_label(
                        theme,
                        &format!("{prefix}-nav-group-{at}"),
                        label,
                    ));
                    y += group_height(theme) + ITEM_GAP;
                }
            }
            NavEntry::Item { .. } | NavEntry::Status { .. } => {
                let line = match *entry {
                    NavEntry::Item { icon, title, badge } => Line {
                        icon,
                        title,
                        badge,
                        detail: None,
                        muted: false,
                    },
                    NavEntry::Status {
                        icon,
                        title,
                        detail,
                        muted,
                    } => Line {
                        icon,
                        title,
                        badge: 0,
                        detail,
                        muted,
                    },
                    NavEntry::Group(_) => continue,
                };
                if ordinal == current {
                    marker_y = Some(y);
                }
                let shown = item(theme, prefix, mode, ordinal, line, ordinal == current);
                lines.push(shown.height(row));
                y += row + ITEM_GAP;
                ordinal += 1;
            }
        }
    }
    // A plate of the window: the host blurs behind it and paints its edge;
    // without the blur it is the card's fill and hairline.
    let mut list = view::col(root_key(prefix))
        .width(plate_width(mode))
        .fill(Role::Card)
        .stroke(Role::HairlineCard)
        .glass_plate()
        .radius(theme.radius_lg)
        .gap(ITEM_GAP)
        .padding_sides(spacing::XS, spacing::SM, spacing::XS);
    list.style.position = Position::Relative;
    // The plate sits off the window's left and bottom edges, as Siderita's side panel does.
    list.style.margin.left = LengthPercentageAuto::length(size::WINDOW_MARGIN);
    list.style.margin.bottom = LengthPercentageAuto::length(size::WINDOW_MARGIN);
    if let Some(y) = marker_y {
        list = list.child(marker(theme, prefix, mode, y, row));
    }
    list = list.children(lines);
    if let Some(mut footer) = footer {
        // A footer wider than the card (a long label at a larger text scale)
        // is cut at the card's inside edge, never drawn past it.
        footer.style.max_size.width = LengthPercentageAuto::length(footer_room());
        footer = footer.clip();
        let mut foot = view::col(Key::named(&format!("{prefix}-nav-footer")))
            .padding_sides(spacing::SM, 0.0, spacing::SM)
            .child(footer);
        foot.style.margin.top = LengthPercentageAuto::auto();
        if mode == NavMode::Rail {
            foot.style.align_items = AlignItems::CENTER;
        }
        list = list.child(foot);
    }
    list
}

/// The width a footer has inside the list's card: the plate less the card's
/// side padding. Apps cut a footer label to it with [`ellipsize`].
pub const fn footer_room() -> f32 {
    plate_width(NavMode::List) - 2.0 * spacing::SM
}

/// The height of a group's label with the space around it.
fn group_height(theme: &Theme) -> f32 {
    control::NAV_GROUP_LABEL_ABOVE
        + (theme.type_scale.mini * LINE_HEIGHT).ceil()
        + control::NAV_GROUP_LABEL_BELOW
}

/// The label of a group of items: the window ladder's smallest size in the
/// label weight, from the icons' x, `NAV_GROUP_LABEL_ABOVE` below the item
/// before it and `NAV_GROUP_LABEL_BELOW` above the next. Keyed `key` (its
/// text `key`-text), so two labels with the same words do not collide.
pub fn group_label(theme: &Theme, key: &str, text: &str) -> View {
    let style = TextStyle {
        size: theme.type_scale.mini,
        weight: Weight::Label,
        tabular: false,
        role: Role::TextFaint,
    };
    let mut label = view::row(Key::named(key))
        .height(group_height(theme))
        .child(view::text(Key::named(&format!("{key}-text")), text, style));
    label.style.padding.left = LengthPercentage::length(spacing::MD);
    label.style.padding.top = LengthPercentage::length(control::NAV_GROUP_LABEL_ABOVE);
    label.style.padding.bottom = LengthPercentage::length(control::NAV_GROUP_LABEL_BELOW);
    label
}

/// The key of the selection marker of the list keyed by `prefix`.
pub fn marker_key(prefix: &str) -> Key {
    Key::named(&format!("{prefix}-nav-marker"))
}

/// The selected plate at `y` under an item: one node for the whole
/// list, so a new choice slides it to its row instead of lighting the row
/// where it lands.
fn marker(theme: &Theme, prefix: &str, mode: NavMode, y: f32, row: f32) -> View {
    view::col(marker_key(prefix))
        .absolute(spacing::SM, y)
        .size(plate_width(mode) - 2.0 * spacing::SM, row)
        .radius(theme.radius_md)
        .fill(Role::SurfaceSelected)
        .slides()
}

/// The key of the status text of the item at `index`.
pub fn detail_key_at(prefix: &str, index: usize) -> Key {
    Key::indexed(&format!("{prefix}-nav-detail"), index as u64)
}

/// The key of the badge on the item at `index`.
pub fn badge_key_at(prefix: &str, index: usize) -> Key {
    Key::indexed(&format!("{prefix}-nav-badge"), index as u64)
}

/// The pill with `count`, or the rail's dot.
fn badge_view(theme: &Theme, prefix: &str, index: usize, count: u32, mode: NavMode) -> View {
    let key = badge_key_at(prefix, index);
    match mode {
        NavMode::List => {
            let shown = if count > BADGE_MAX {
                format!("{BADGE_MAX}+")
            } else {
                count.to_string()
            };
            let style = TextStyle {
                size: theme.type_scale.mini,
                weight: Weight::Semibold,
                tabular: true,
                role: Role::AccentInk,
            };
            let mut pill = view::row(key)
                .height(BADGE_SIZE)
                .radius(BADGE_SIZE / 2.0)
                .fill(Role::Accent)
                .padding_xy(spacing::SM, 0.0)
                .child(view::text(
                    Key::indexed(&format!("{prefix}-nav-badge-text"), index as u64),
                    &shown,
                    style,
                ));
            pill.style.min_size.width = LengthPercentageAuto::length(BADGE_SIZE);
            pill.style.align_items = AlignItems::CENTER;
            pill.style.justify_content = JustifyContent::CENTER;
            pill.style.margin.left = LengthPercentageAuto::auto();
            pill
        }
        NavMode::Rail => {
            let mut dot = view::row(key)
                .size(BADGE_DOT, BADGE_DOT)
                .radius(BADGE_DOT / 2.0)
                .fill(Role::Accent)
                .absolute(0.0, 0.0);
            dot.style.position = Position::Absolute;
            dot.style.inset.left = LengthPercentageAuto::auto();
            dot.style.inset.right = LengthPercentageAuto::length(spacing::SM);
            dot.style.inset.top = LengthPercentageAuto::length(spacing::SM);
            dot
        }
    }
}

/// What an item shows.
struct Line<'a> {
    icon: &'static str,
    title: &'a str,
    badge: u32,
    detail: Option<Detail<'a>>,
    muted: bool,
}

/// `text` cut with an ellipsis to one line of `room` px at type `size`. A
/// view has no text measure: each glyph counts as `0.6 * size` (at least 7
/// px), wider than the suite's font sets any of them. The one estimate the
/// apps share.
pub fn ellipsize(text: &str, room: f32, size: f32) -> String {
    let glyph = (size * 0.6).max(7.0);
    celestina_ui::fit_end(text, room.max(glyph), |cut| {
        cut.chars().count() as f32 * glyph
    })
}

/// The room a title has in the list: the plate less the item's insets, the
/// icon, its gap and the badge, which keeps its place. A view has no text
/// measure, so a glyph counts as `0.6 * size`, wider than the suite's font
/// sets any of them.
fn title_room(theme: &Theme, badge: u32, detail: bool) -> (f32, f32) {
    let glyph = (theme.type_scale.body * 0.6).max(7.0);
    let badge_room = if detail {
        spacing::MD + DETAIL_ROOM
    } else if badge == 0 {
        0.0
    } else {
        let digits = if badge > BADGE_MAX {
            3
        } else {
            badge.to_string().len()
        };
        spacing::MD
            + (digits as f32 * theme.type_scale.mini * 0.6 + 2.0 * spacing::SM).max(BADGE_SIZE)
    };
    let room = plate_width(NavMode::List)
        - 2.0 * spacing::SM
        - 2.0 * spacing::MD
        - icon::MD
        - spacing::MD
        - badge_room;
    (room.max(glyph), glyph)
}

fn item(
    theme: &Theme,
    prefix: &str,
    mode: NavMode,
    index: usize,
    line: Line<'_>,
    current: bool,
) -> View {
    let Line {
        icon,
        title,
        badge,
        detail,
        muted,
    } = line;
    let ink = if current { Role::TextHi } else { Role::TextLo };
    let glyph = view::icon(
        Key::indexed(&format!("{prefix}-nav-icon"), index as u64),
        icon,
        icon::MD,
    )
    .tint(if current { Role::AccentLink } else { ink });
    let mut item = view::row(item_key_at(prefix, index))
        .height(spacing::ROW_HEIGHT)
        .radius(theme.radius_md)
        .plate(Plate::Piece)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
        .child(glyph);
    item.style.align_items = AlignItems::CENTER;
    item.style.position = Position::Relative;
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
            let (room, glyph_width) = title_room(theme, badge, detail.is_some());
            let shown =
                celestina_ui::fit_end(title, room, |cut| cut.chars().count() as f32 * glyph_width);
            item = item.child(view::text(
                Key::indexed(&format!("{prefix}-nav-title"), index as u64),
                &shown,
                style,
            ));
            if badge > 0 {
                item = item.child(badge_view(theme, prefix, index, badge, mode));
            }
            if let Some(detail) = detail {
                let role = if detail.warning {
                    Role::Warning
                } else {
                    Role::TextLo
                };
                let style = TextStyle {
                    size: theme.type_scale.row_secondary,
                    weight: Weight::Regular,
                    tabular: false,
                    role,
                };
                let mut text = view::text(detail_key_at(prefix, index), detail.text, style);
                text.style.margin.left = LengthPercentageAuto::auto();
                item = item.child(text);
            }
            if muted {
                item = item.opacity(opacity::DISABLED);
            }
            item
        }
        NavMode::Rail => {
            item.style.justify_content = JustifyContent::CENTER;
            // The rail shows no title: the label popup names the section.
            if badge > 0 {
                item = item.child(badge_view(theme, prefix, index, badge, mode));
            }
            if muted {
                item = item.opacity(opacity::DISABLED);
            }
            // The popup is the only name the rail has: it carries what the
            // list shows beside the title.
            let mut name = title.to_owned();
            if badge > 0 {
                name.push_str(&format!(", {badge}"));
            }
            if let Some(detail) = detail {
                name.push_str(", ");
                name.push_str(detail.text);
            }
            item.label(name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_ui::ViewKind;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Page {
        One,
        Two,
        Three,
    }

    const PAGES: [Page; 3] = [Page::One, Page::Two, Page::Three];

    impl Section for Page {
        const LIST: &'static [Page] = &PAGES;
        const MARKER_KEY: &'static str = "page-section-marker";

        fn title(self) -> &'static str {
            match self {
                Page::One => "Uno",
                Page::Two => "Dos",
                Page::Three => "Tres",
            }
        }

        fn icon(self) -> &'static str {
            match self {
                Page::One => "wifi",
                Page::Two => "bluetooth",
                Page::Three => "paintbrush",
            }
        }
    }

    fn texts(view: &View, out: &mut Vec<String>) {
        if let ViewKind::Text { text, .. } = &view.kind {
            out.push(text.clone());
        }
        for child in &view.children {
            texts(child, out);
        }
    }

    fn label_in(view: &View, key: Key) -> Option<String> {
        if view.key == key {
            return view.label.as_ref().map(|l| l.as_str().to_owned());
        }
        view.children.iter().find_map(|child| label_in(child, key))
    }

    fn list(width: f32) -> View {
        side_list(&Theme::dark(), "demo", &PAGES, Page::One, width)
    }

    #[test]
    fn one_sliding_marker_sits_under_the_current_item() {
        for width in [1000.0, 600.0] {
            let view = side_list(&Theme::dark(), "demo", &PAGES, Page::Three, width);
            let marker = &view.children[0];
            assert_eq!(marker.key, marker_key("demo"));
            assert!(marker.slides && !marker.interactive);
            assert!(matches!(
                marker.kind,
                ViewKind::Box {
                    fill: Some(Role::SurfaceSelected),
                    ..
                }
            ));
            let y = marker.style.inset.top.into_raw().value();
            assert_eq!(y, spacing::XS + 2.0 * (spacing::ROW_HEIGHT + ITEM_GAP));
            // No item lights itself.
            for item in &view.children[1..] {
                assert!(matches!(item.kind, ViewKind::Box { fill: None, .. }));
            }
        }
    }

    #[test]
    fn the_plate_keeps_the_window_margin_on_its_left_and_bottom() {
        for width in [1000.0, 600.0] {
            let view = list(width);
            let mode = mode(width);
            assert_eq!(
                view.style.margin.left,
                LengthPercentageAuto::length(size::WINDOW_MARGIN)
            );
            assert_eq!(
                view.style.margin.bottom,
                LengthPercentageAuto::length(size::WINDOW_MARGIN)
            );
            // The margin and the plate fill the list's footprint.
            assert_eq!(plate_width(mode) + size::WINDOW_MARGIN, self::width(mode));
        }
    }

    #[test]
    fn the_list_is_a_glass_plate_of_the_plate_radius() {
        let theme = Theme::dark();
        for width in [1000.0, 600.0] {
            let view = side_list(&theme, "demo", &PAGES, Page::One, width);
            assert!(view.glass_plate);
            assert!(matches!(
                view.kind,
                ViewKind::Box { radius, .. } if radius == theme.radius_lg
            ));
        }
    }

    #[test]
    fn a_badge_shows_its_count_beside_the_title_and_zero_shows_none() {
        let badged = |width: f32, count: u32| {
            side_list_with_badges(&Theme::dark(), "demo", &PAGES, Page::One, width, |p| {
                if p == Page::Two {
                    count
                } else {
                    0
                }
            })
        };
        let mut found = Vec::new();
        texts(&badged(880.0, 3), &mut found);
        assert_eq!(found, ["Uno", "Dos", "3", "Tres"]);
        let mut capped = Vec::new();
        texts(&badged(880.0, 250), &mut capped);
        assert!(capped.contains(&"99+".to_owned()));
        let mut none = Vec::new();
        texts(&badged(880.0, 0), &mut none);
        assert_eq!(none, ["Uno", "Dos", "Tres"]);
        // The rail draws a dot, no number.
        let rail = badged(622.0, 3);
        let mut words = Vec::new();
        texts(&rail, &mut words);
        assert!(words.is_empty());
        assert!(has(&rail, badge_key_at("demo", 1)));
        assert!(!has(&badged(622.0, 0), badge_key_at("demo", 1)));
        assert!(!has(&list(880.0), badge_key_at("demo", 1)));
    }

    fn has(view: &View, key: Key) -> bool {
        view.key == key || view.children.iter().any(|child| has(child, key))
    }

    #[test]
    fn a_fitted_list_is_the_same_when_it_fits_and_tightens_when_not() {
        let fitted = |room: f32| {
            side_list_fitted(
                &Theme::dark(),
                "demo",
                &PAGES,
                Page::Three,
                1000.0,
                room,
                |_| 0,
            )
        };
        let plain = side_list(&Theme::dark(), "demo", &PAGES, Page::Three, 1000.0);
        let height = |view: &View, at: usize| view.children[at].style.size.height;
        for at in 0..=PAGES.len() {
            assert_eq!(height(&fitted(600.0), at), height(&plain, at));
        }
        // Three items in 96 px: 28 px each, marker too.
        let tight = fitted(96.0);
        for at in 1..=PAGES.len() {
            assert_eq!(height(&tight, at), height(&tight, 0));
        }
        assert_eq!(
            tight.children[0].style.inset.top.into_raw().value(),
            spacing::XS + 2.0 * (28.0 + ITEM_GAP)
        );
        assert_eq!(fitted_row(3, 96.0), 28.0);
    }

    #[test]
    fn width_under_720_is_the_rail() {
        assert_eq!(mode(719.0), NavMode::Rail);
        assert_eq!(mode(720.0), NavMode::List);
        assert_eq!(width(NavMode::List), control::SIDEBAR_WIDTH);
        assert_eq!(width(NavMode::Rail), control::SIDEBAR_RAIL_WIDTH);
    }

    #[test]
    fn the_list_shows_every_title_in_order_and_the_rail_none() {
        let mut titles = Vec::new();
        texts(&list(880.0), &mut titles);
        assert_eq!(titles, ["Uno", "Dos", "Tres"]);
        let mut rail = Vec::new();
        texts(&list(622.0), &mut rail);
        assert!(rail.is_empty(), "the rail draws icons only: {rail:?}");
    }

    #[test]
    fn the_rail_labels_each_item_with_its_title_and_the_list_needs_none() {
        let rail = list(622.0);
        let wide = list(880.0);
        for page in PAGES {
            let key = item_key("demo", &PAGES, page);
            assert_eq!(label_in(&rail, key).as_deref(), Some(page.title()));
            assert_eq!(label_in(&wide, key), None);
        }
    }

    #[test]
    fn an_item_key_finds_its_section_and_prefixes_keep_apart() {
        for page in PAGES {
            let key = item_key("demo", &PAGES, page);
            assert_eq!(section_of("demo", &PAGES, key), Some(page));
            assert_eq!(section_of("other", &PAGES, key), None);
        }
        assert_eq!(section_of("demo", &PAGES, root_key("demo")), None);
        assert_ne!(root_key("demo"), root_key("other"));
        let keys: Vec<Key> = PAGES.iter().map(|p| item_key("demo", &PAGES, *p)).collect();
        assert!(keys[0] != keys[1] && keys[1] != keys[2] && keys[0] != keys[2]);
    }

    fn entries() -> Vec<NavEntry<'static>> {
        vec![
            NavEntry::Group("ENTORNOS"),
            NavEntry::Item {
                icon: "wifi",
                title: "Uno",
                badge: 0,
            },
            NavEntry::Item {
                icon: "wifi",
                title: "Dos",
                badge: 0,
            },
            NavEntry::Group("HERRAMIENTAS"),
            NavEntry::Item {
                icon: "wifi",
                title: "Tres",
                badge: 0,
            },
        ]
    }

    fn focusable_keys(view: &View, out: &mut Vec<Key>) {
        if view.focusable {
            out.push(view.key);
        }
        for child in &view.children {
            focusable_keys(child, out);
        }
    }

    fn laid_out(view: View, size: (f32, f32)) -> celestina_ui::Tree {
        let mut tree = celestina_ui::Tree::new(false, &Theme::dark());
        tree.apply(view, std::time::Instant::now());
        tree.layout_measured(size, |s, _, _| (8.0 * s.chars().count() as f32, 17.0));
        tree
    }

    fn rect_of(tree: &celestina_ui::Tree, key: Key) -> celestina_wayland::Rect {
        let id = tree.node_by_key(key).expect("node in the tree");
        tree.rect(id)
    }

    #[test]
    fn rail_label_carries_badge_and_detail() -> Result<(), String> {
        let entries = [
            NavEntry::Item {
                icon: "wifi",
                title: "Juegos",
                badge: 3,
            },
            NavEntry::Status {
                icon: "bluetooth",
                title: "Red",
                detail: Some(Detail {
                    text: "Activa",
                    warning: false,
                }),
                muted: false,
            },
        ];
        let rail = side_list_entries(&Theme::dark(), "demo", &entries, 0, 622.0, None);
        let first = label_in(&rail, item_key_at("demo", 0)).ok_or("no label")?;
        let second = label_in(&rail, item_key_at("demo", 1)).ok_or("no label")?;
        assert_eq!(first, "Juegos, 3");
        assert_eq!(second, "Red, Activa");
        Ok(())
    }

    #[test]
    fn footer_button_stays_inside_the_card_at_larger_text() {
        let theme = Theme::dark().scaled(1.3);
        let wide = view::row(Key::named("wide-footer")).size(400.0, 36.0);
        let list = side_list_entries(&theme, "demo", &entries(), 0, 1000.0, Some(wide));
        let tree = laid_out(
            view::col(Key::named("root"))
                .size(1000.0, 800.0)
                .child(list),
            (1000.0, 800.0),
        );
        let card = rect_of(&tree, root_key("demo"));
        let footer = rect_of(&tree, Key::named("wide-footer"));
        assert!(footer.x + footer.w <= card.x + card.w - spacing::SM + 0.5);
        assert!(footer.w <= footer_room() + 0.5);
    }

    #[test]
    fn groups_are_skipped_by_keys_and_shortcuts() {
        let entries = entries();
        let view = side_list_entries(&Theme::dark(), "demo", &entries, 2, 1000.0, None);
        let mut keys = Vec::new();
        focusable_keys(&view, &mut keys);
        assert_eq!(
            keys,
            [
                item_key_at("demo", 0),
                item_key_at("demo", 1),
                item_key_at("demo", 2)
            ]
        );
        assert_eq!(
            item_index_of("demo", &entries, item_key_at("demo", 2)),
            Some(2)
        );
        assert_eq!(
            item_index_of("demo", &entries, item_key_at("demo", 3)),
            None
        );
        assert_eq!(
            item_index_of("demo", &entries, Key::indexed("demo-nav-group", 0)),
            None
        );
        assert_eq!(item_of_shortcut(&entries, 3), Some(2));
        assert_eq!(item_of_shortcut(&entries, 4), None);
        assert_eq!(item_of_shortcut(&entries, 0), None);
        // The marker sits under the third item, below both group labels.
        let marker = &view.children[0];
        let y = marker.style.inset.top.into_raw().value();
        let group = group_height(&Theme::dark());
        assert_eq!(
            y,
            spacing::XS + 2.0 * group + 4.0 * ITEM_GAP + 2.0 * spacing::ROW_HEIGHT
        );
    }

    #[test]
    fn rail_hides_groups_and_keeps_shortcuts() {
        let entries = entries();
        let rail = side_list_entries(&Theme::dark(), "demo", &entries, 0, 622.0, None);
        assert!(!has(&rail, Key::named("demo-nav-group-0")));
        assert!(!has(&rail, Key::named("demo-nav-group-3")));
        for index in 0..3 {
            assert!(has(&rail, item_key_at("demo", index)));
        }
        assert_eq!(item_of_shortcut(&entries, 3), Some(2));
        let wide = side_list_entries(&Theme::dark(), "demo", &entries, 0, 1000.0, None);
        assert!(has(&wide, Key::named("demo-nav-group-0")));
        let mut words = Vec::new();
        texts(&wide, &mut words);
        assert_eq!(words, ["ENTORNOS", "Uno", "Dos", "HERRAMIENTAS", "Tres"]);
    }

    #[test]
    fn long_item_title_elides_and_keeps_badge() {
        let entries = [NavEntry::Item {
            icon: "wifi",
            title: "Juegos Secundario de prueba",
            badge: 7,
        }];
        let view = side_list_entries(&Theme::dark(), "demo", &entries, 0, 1000.0, None);
        let mut words = Vec::new();
        texts(&view, &mut words);
        assert_eq!(words.len(), 2);
        assert!(words[0].ends_with('\u{2026}'), "{words:?}");
        assert!(words[0].len() < "Juegos Secundario de prueba".len());
        assert_eq!(words[1], "7");
        assert!(has(&view, badge_key_at("demo", 0)));
    }

    #[test]
    fn footer_sits_inside_the_card_at_its_foot() {
        let footer = view::col(Key::named("demo-footer-button")).size(100.0, 36.0);
        let entries = entries();
        let list = side_list_entries(&Theme::dark(), "demo", &entries, 0, 1000.0, Some(footer));
        let root = view::row(Key::named("root"))
            .size(1000.0, 600.0)
            .child(list);
        let tree = laid_out(root, (1000.0, 600.0));
        let plate = rect_of(&tree, root_key("demo"));
        let button = rect_of(&tree, Key::named("demo-footer-button"));
        assert!(button.x >= plate.x && button.x + button.w <= plate.x + plate.w);
        assert_eq!(
            button.y + button.h,
            plate.y + plate.h - spacing::XS - spacing::SM
        );
    }

    #[test]
    fn nav_card_is_full_height() {
        let entries = entries();
        let list = side_list_entries(&Theme::dark(), "demo", &entries, 0, 1000.0, None);
        let body = 600.0 - spacing::TOP_BAR_HEIGHT;
        let root = view::row(Key::named("root")).size(1000.0, body).child(list);
        let tree = laid_out(root, (1000.0, body));
        let plate = rect_of(&tree, root_key("demo"));
        assert_eq!(plate.h, body - size::WINDOW_MARGIN);
        assert_eq!(plate.w, plate_width(NavMode::List));
    }

    fn find(view: &View, key: Key) -> Option<&View> {
        if view.key == key {
            return Some(view);
        }
        view.children.iter().find_map(|child| find(child, key))
    }

    #[test]
    fn a_status_item_shows_its_detail_and_a_muted_one_dims() {
        let entries = [
            NavEntry::Status {
                icon: "wifi",
                title: "Uno",
                detail: Some(Detail {
                    text: "18 %",
                    warning: true,
                }),
                muted: false,
            },
            NavEntry::Status {
                icon: "wifi",
                title: "Dos",
                detail: None,
                muted: true,
            },
        ];
        assert_eq!(item_count(&entries), 2);
        for width in [1000.0, 600.0] {
            let view = side_list_entries(&Theme::dark(), "demo", &entries, 0, width, None);
            let detail = find(&view, detail_key_at("demo", 0));
            assert_eq!(detail.is_some(), mode(width) == NavMode::List);
            if let Some(ViewKind::Text { style, text, .. }) = detail.map(|d| &d.kind) {
                assert_eq!((style.role, text.as_str()), (Role::Warning, "18 %"));
            }
            assert!(find(&view, detail_key_at("demo", 1)).is_none());
            let first = find(&view, item_key_at("demo", 0)).map(|v| v.opacity);
            let second = find(&view, item_key_at("demo", 1)).map(|v| v.opacity);
            assert_ne!(first, second, "only the muted item dims");
        }
    }
}
