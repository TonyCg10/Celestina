//! The weather's place picker, a view of the Clock page (CEL-I-023): the
//! person types a name, presses Enter, picks a place from what the service
//! lists and the shell writes it to `shell.json`.
//!
//! The page only describes. What the picker is doing ([`PlacePicker`]) is the
//! Island's state, as the month the calendar shows is; the typed text lives
//! in the page tree's field, and Enter, arrows, clicks and Escape are turned
//! into what to do next by the methods here, so they are tested without a
//! surface.

use celestina_app::controls::field_states;
use celestina_app::controls::{button, ButtonKind};
use celestina_paint::{Role, Weight};
use celestina_settings::shell_file::Location;
use celestina_shell::places::{clean_query, Place, MAX_PLACES};
use celestina_tokens::generated::control;
use celestina_ui::{view, FieldId, Key, Plate, View};

use super::PageCx;
use crate::{
    copy,
    island::view::{centred, text_style},
    providers::places::Answer,
};

/// The picker's text field.
pub const FIELD: FieldId = FieldId(30);
/// The field's height.
const FIELD_H: f32 = 36.0;
/// The search glyph in the field.
const SEARCH_ICON: f32 = 16.0;
/// The room for the places a search lists, every state: the sheet keeps its
/// size as the answer arrives.
const ROWS: usize = MAX_PLACES;

/// The id of the next search, one counter for the whole process: every Island
/// has a picker of its own, and an answer goes to all of them.
#[must_use]
pub fn next_search_id() -> u64 {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

/// `text` cut to `max` characters with an ellipsis, for a line that must
/// not outgrow its row: what the service names is not ours to size.
#[must_use]
pub fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let head: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", head.trim_end())
}

/// The longest place name a row shows, in characters.
const NAME_CHARS: usize = 36;
/// The longest region and country a row shows.
const DETAIL_CHARS: usize = 48;

/// The picker's field node.
#[must_use]
pub fn field_key() -> Key {
    Key::named("place-field")
}

/// The weather block's button that opens the picker.
#[must_use]
pub fn open_key() -> Key {
    Key::named("place-open")
}

/// The button back to the calendar.
#[must_use]
pub fn back_key() -> Key {
    Key::named("place-back")
}

/// The button that removes the place.
#[must_use]
pub fn remove_key() -> Key {
    Key::named("place-remove")
}

/// The row of the `index`th place found.
#[must_use]
pub fn row_key(index: usize) -> Key {
    Key::indexed("place-row", index as u64)
}

/// The place a row key names, if it is one.
#[must_use]
pub fn row_index(key: Key) -> Option<usize> {
    (0..ROWS).find(|&index| row_key(index) == key)
}

/// What the picker shows under the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Search {
    /// Nothing asked yet: the notice about the network.
    Idle,
    /// The request `id` for `typed` is out.
    Searching { id: u64, typed: String },
    /// The places found for `typed`.
    Found { typed: String, places: Vec<Place> },
    /// The search found nothing.
    Nothing,
    /// The request failed or the answer was not a list of places.
    Failed,
}

/// What Enter on the field asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Enter {
    /// Search for this name; the request has this id.
    Search { id: u64, typed: String },
    /// Keep this place.
    Choose(Location),
}

/// The picker's state: what it shows and which row the keyboard is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacePicker {
    pub search: Search,
    /// The row the arrows chose, among the places found.
    pub selected: usize,
}

impl Default for PlacePicker {
    fn default() -> Self {
        Self::new()
    }
}

impl PlacePicker {
    /// A picker that has asked nothing.
    #[must_use]
    pub fn new() -> Self {
        Self {
            search: Search::Idle,
            selected: 0,
        }
    }

    /// Enter on the field holding `typed`: with the places of that very name
    /// on show it keeps the chosen one; otherwise it asks for a search,
    /// numbered `next_id`. Nothing while a search is out (one at a time) or
    /// when no name is typed.
    pub fn enter(&mut self, typed: &str, next_id: u64) -> Option<Enter> {
        let name = clean_query(typed)?;
        match &self.search {
            Search::Searching { .. } => None,
            Search::Found {
                typed: searched,
                places,
            } if *searched == name => places
                .get(self.selected)
                .map(|place| Enter::Choose(place.location.clone())),
            _ => {
                self.search = Search::Searching {
                    id: next_id,
                    typed: name.clone(),
                };
                self.selected = 0;
                Some(Enter::Search {
                    id: next_id,
                    typed: name,
                })
            }
        }
    }

    /// A search answered. An answer that is not for the search out now (an
    /// older one, or none is out) changes nothing. Returns whether the
    /// picker looks different.
    pub fn answer(&mut self, answer: &Answer) -> bool {
        let Search::Searching { id, typed } = &self.search else {
            return false;
        };
        if *id != answer.id {
            return false;
        }
        self.search = match &answer.places {
            None => Search::Failed,
            Some(places) if places.is_empty() => Search::Nothing,
            Some(places) => Search::Found {
                typed: typed.clone(),
                places: places.clone(),
            },
        };
        self.selected = 0;
        true
    }

    /// The arrows move the choice among the places found. Returns whether
    /// there is a list to move in (the key is the picker's), not whether the
    /// choice moved.
    pub fn step(&mut self, down: bool) -> bool {
        let Search::Found { places, .. } = &self.search else {
            return false;
        };
        let last = places.len().saturating_sub(1);
        self.selected = if down {
            (self.selected + 1).min(last)
        } else {
            self.selected.saturating_sub(1)
        };
        true
    }

    /// The place of row `index`, when the list shows it.
    #[must_use]
    pub fn place(&self, index: usize) -> Option<Location> {
        match &self.search {
            Search::Found { places, .. } => places.get(index).map(|p| p.location.clone()),
            _ => None,
        }
    }
}

/// The height of the content: the title row, the field, the room for
/// [`ROWS`] places and the button row, with the page's gaps between them.
#[must_use]
pub fn content_height(cx: &PageCx<'_>) -> f32 {
    let theme = cx.theme;
    control::CAPSULE_BUTTON_HEIGHT
        + FIELD_H
        + ROWS as f32 * theme.row_height
        + control::CAPSULE_BUTTON_HEIGHT
        + 3.0 * theme.spacing.sm
}

/// The picker's page content.
#[must_use]
pub fn view(cx: &PageCx<'_>, picker: &PlacePicker) -> View {
    let theme = cx.theme;
    let has_place = cx.weather.is_some();
    let nav = centred(view::row(Key::named("place-nav")))
        .height(control::CAPSULE_BUTTON_HEIGHT)
        .gap(theme.spacing.sm)
        .child(
            view::text(
                Key::named("place-title"),
                copy::PLACE_TITLE,
                text_style(
                    theme.type_scale.row_title,
                    Weight::Semibold,
                    false,
                    Role::TextHi,
                ),
            )
            .grow(),
        )
        .child(button(
            back_key(),
            copy::PLACE_BACK,
            ButtonKind::Normal,
            true,
            cx.controls,
        ));
    let field = centred(view::row(Key::named("place-field-pill")))
        .height(FIELD_H)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.sm)
        .radius(theme.radius_md)
        .fill(Role::ControlFill)
        .children(field_states(
            Key::named("place-field-pill"),
            (
                cx.controls.lit(field_key()).hovered,
                cx.controls.lit(field_key()).focused,
                false,
            ),
            theme.radius_md,
            cx.controls,
        ))
        .child(
            view::icon(Key::named("place-search-icon"), "search", SEARCH_ICON).tint(Role::TextLo),
        )
        .child(
            view::field(
                field_key(),
                FIELD,
                copy::PLACE_PLACEHOLDER,
                text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
            )
            .grow()
            .stretched(),
        );
    let footer = centred(view::row(Key::named("place-footer")))
        .height(control::CAPSULE_BUTTON_HEIGHT)
        .gap(theme.spacing.sm)
        .child(view::row(Key::named("place-footer-space")).grow())
        .children(has_place.then(|| {
            button(
                remove_key(),
                copy::PLACE_REMOVE,
                ButtonKind::Destructive,
                true,
                cx.controls,
            )
        }));
    view::col(Key::named("place-picker"))
        .gap(theme.spacing.sm)
        .child(nav)
        .child(field)
        .child(area(cx, picker))
        .child(footer)
}

/// A line of the answer's area: a message in `role`.
fn message(cx: &PageCx<'_>, tag: &'static str, text: &str, role: Role) -> View {
    let theme = cx.theme;
    centred(view::row(Key::named(tag)))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .child(
            view::text(
                Key::named("place-message-text"),
                text,
                text_style(theme.type_scale.body, Weight::Regular, false, role),
            )
            .grow(),
        )
}

/// The room under the field, [`ROWS`] rows tall in every state.
fn area(cx: &PageCx<'_>, picker: &PlacePicker) -> View {
    let theme = cx.theme;
    let body = match &picker.search {
        Search::Idle => vec![message(
            cx,
            "place-notice",
            copy::PLACE_NOTICE,
            Role::TextLo,
        )],
        Search::Searching { .. } => {
            vec![message(
                cx,
                "place-searching",
                copy::PLACE_SEARCHING,
                Role::TextLo,
            )]
        }
        Search::Nothing => vec![message(
            cx,
            "place-nothing",
            copy::PLACE_NOTHING,
            Role::TextLo,
        )],
        Search::Failed => vec![message(
            cx,
            "place-failed",
            copy::PLACE_FAILED,
            Role::Danger,
        )],
        Search::Found { places, .. } => places
            .iter()
            .enumerate()
            .map(|(index, place)| row(cx, index, place, index == picker.selected))
            .collect(),
    };
    view::col(Key::named("place-area"))
        .height(ROWS as f32 * theme.row_height)
        .children(body)
}

/// One place found: its name over what tells it from another of that name.
fn row(cx: &PageCx<'_>, index: usize, place: &Place, selected: bool) -> View {
    let theme = cx.theme;
    let mut row = view::col(row_key(index))
        .clip()
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .radius(theme.radius_md)
        .interactive()
        .plate(Plate::Row)
        .focusable()
        .child(view::text(
            Key::indexed("place-row-name", index as u64),
            &cut(&place.location.label, NAME_CHARS),
            text_style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi),
        ))
        .child(view::text(
            Key::indexed("place-row-detail", index as u64),
            &cut(&place.detail, DETAIL_CHARS),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ));
    if selected {
        row = row.fill(Role::ControlFill);
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str, lat: f64) -> Place {
        Place {
            location: Location::new(lat, 1.0, name).expect("a place"),
            detail: "Region, Country".to_owned(),
        }
    }

    fn found(picker: &mut PlacePicker, typed: &str, names: &[&str]) {
        let Some(Enter::Search { id, .. }) = picker.enter(typed, 5) else {
            panic!("a search");
        };
        let places = names
            .iter()
            .enumerate()
            .map(|(i, n)| place(n, i as f64))
            .collect();
        assert!(picker.answer(&Answer {
            id,
            places: Some(places)
        }));
    }

    #[test]
    fn a_long_line_is_cut_with_an_ellipsis_and_a_short_one_is_kept() {
        assert_eq!(cut("Madrid", 36), "Madrid");
        let long = "x".repeat(60);
        let shown = cut(&long, 10);
        assert_eq!(shown.chars().count(), 10);
        assert!(shown.ends_with('…'));
        assert_eq!(cut("", 0), "");
    }

    #[test]
    fn search_ids_are_never_reused() {
        let ids: Vec<u64> = (0..3).map(|_| next_search_id()).collect();
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]), "{ids:?}");
    }

    #[test]
    fn enter_on_a_name_asks_one_search_and_then_waits_for_it() {
        let mut picker = PlacePicker::new();
        assert_eq!(picker.enter("   ", 1), None, "nothing typed, nothing asked");
        assert_eq!(
            picker.enter(" Madrid ", 2),
            Some(Enter::Search {
                id: 2,
                typed: "Madrid".to_owned()
            })
        );
        assert!(matches!(picker.search, Search::Searching { id: 2, .. }));
        assert_eq!(picker.enter("Madrid", 3), None, "one search at a time");
    }

    #[test]
    fn an_answer_for_the_search_out_shows_and_any_other_is_dropped() {
        let mut picker = PlacePicker::new();
        let stale = Answer {
            id: 1,
            places: None,
        };
        assert!(!picker.answer(&stale), "nothing is out");
        picker.enter("Madrid", 2);
        assert!(!picker.answer(&stale), "an older search's answer");
        assert!(matches!(picker.search, Search::Searching { .. }));
        assert!(picker.answer(&Answer {
            id: 2,
            places: None
        }));
        assert_eq!(picker.search, Search::Failed);

        let mut picker = PlacePicker::new();
        picker.enter("Zzzq", 7);
        picker.answer(&Answer {
            id: 7,
            places: Some(Vec::new()),
        });
        assert_eq!(picker.search, Search::Nothing);
    }

    #[test]
    fn enter_on_the_text_that_was_searched_keeps_the_chosen_place() {
        let mut picker = PlacePicker::new();
        found(&mut picker, "Madrid", &["Madrid", "Madrid", "Madridejos"]);
        assert!(picker.step(true));
        assert!(picker.step(true));
        assert!(picker.step(true), "the last row stays the last");
        assert_eq!(picker.selected, 2);
        assert!(picker.step(false));
        assert_eq!(picker.selected, 1);
        let chosen = picker.place(1).expect("the second place");
        assert_eq!(picker.enter("Madrid", 9), Some(Enter::Choose(chosen)));
        assert_eq!(picker.place(7), None);
    }

    #[test]
    fn changed_text_searches_again_instead_of_choosing() {
        let mut picker = PlacePicker::new();
        found(&mut picker, "Madrid", &["Madrid"]);
        assert_eq!(
            picker.enter("Lisboa", 8),
            Some(Enter::Search {
                id: 8,
                typed: "Lisboa".to_owned()
            })
        );
        assert_eq!(picker.selected, 0);
    }

    #[test]
    fn a_failure_or_an_empty_answer_can_be_searched_again() {
        let mut picker = PlacePicker::new();
        picker.enter("Madrid", 1);
        picker.answer(&Answer {
            id: 1,
            places: None,
        });
        assert!(
            !picker.step(true),
            "no list, the arrows are not the picker's"
        );
        assert!(matches!(
            picker.enter("Madrid", 2),
            Some(Enter::Search { id: 2, .. })
        ));
    }
}
