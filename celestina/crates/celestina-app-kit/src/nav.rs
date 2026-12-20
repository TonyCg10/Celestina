//! The side list of sections an application's window shows at its left, and
//! its icon rail under 720 px of width (the approved preview's navigation).
//!
//! The application names its sections by implementing [`Section`] and passes
//! them in the order of the list, with a key prefix of its own so two
//! applications' trees never share a key.

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{border, control, icon, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto, Position};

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
    let mode = mode(window_width);
    let at = sections.iter().position(|section| *section == current);
    let items = sections.iter().enumerate().map(|(index, section)| {
        item(
            theme,
            prefix,
            mode,
            index,
            *section,
            *section == current,
            badge(*section),
        )
    });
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
    if let Some(index) = at {
        list = list.child(marker(theme, prefix, mode, index));
    }
    list.children(items)
}

/// The key of the selection marker of the list keyed by `prefix`.
pub fn marker_key(prefix: &str) -> Key {
    Key::named(&format!("{prefix}-nav-marker"))
}

/// The selected plate under the item at `index`: one node for the whole
/// list, so a new choice slides it to its row instead of lighting the row
/// where it lands.
fn marker(theme: &Theme, prefix: &str, mode: NavMode, index: usize) -> View {
    let y = spacing::XS + index as f32 * (spacing::ROW_HEIGHT + ITEM_GAP);
    view::col(marker_key(prefix))
        .absolute(spacing::SM, y)
        .size(plate_width(mode) - 2.0 * spacing::SM, spacing::ROW_HEIGHT)
        .radius(theme.radius_md)
        .fill(Role::SurfaceSelected)
        .slides()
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

fn item<S: Section>(
    theme: &Theme,
    prefix: &str,
    mode: NavMode,
    index: usize,
    section: S,
    current: bool,
    badge: u32,
) -> View {
    let ink = if current { Role::TextHi } else { Role::TextLo };
    let glyph = view::icon(
        Key::indexed(&format!("{prefix}-nav-icon"), index as u64),
        section.icon(),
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
            item = item.child(view::text(
                Key::indexed(&format!("{prefix}-nav-title"), index as u64),
                section.title(),
                style,
            ));
            if badge > 0 {
                item = item.child(badge_view(theme, prefix, index, badge, mode));
            }
            item
        }
        NavMode::Rail => {
            item.style.justify_content = JustifyContent::CENTER;
            // The rail shows no title: the label popup names the section.
            if badge > 0 {
                item = item.child(badge_view(theme, prefix, index, badge, mode));
            }
            item.label(section.title())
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
}
