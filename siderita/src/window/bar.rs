//! The top bar: the path pill (breadcrumbs, or a field while editing) and
//! the search pill that expands to its rule (`siderita-qt-main-window.md`
//! §3).

use std::time::{Duration, Instant};

use celestina_app::controls::with_field_states;
use celestina_app::{FieldId, Key, Rect, View};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Plate};
use taffy::{JustifyContent, LengthPercentageAuto};

use super::{Frame, Location};
use crate::copy;

pub const PATH_FIELD: FieldId = FieldId(0x5344_0001);
pub const SEARCH_FIELD: FieldId = FieldId(0x5344_0002);

/// A crumb's hit box is the pill less this, and its horizontal padding.
const CRUMB_INSET: f32 = 8.0;
const CRUMB_PAD: f32 = 6.0;
const CHEVRON_GAP: f32 = 3.0;
const ICON: f32 = icon::SM;
/// The pill's own inner padding.
const PILL_PAD: f32 = 13.0;
/// A ghost button inside a pill; the pill's height sets its inset.
const GHOST: f32 = 32.0;
/// The width a crumb's name keeps at the least.
const CRUMB_LEAST: f32 = 40.0;

pub fn path_pill_key() -> Key {
    Key::named("siderita-path-pill")
}

pub fn search_pill_key() -> Key {
    Key::named("siderita-search-pill")
}

pub fn search_button_key() -> Key {
    Key::named("siderita-search-button")
}

pub fn search_clear_key() -> Key {
    Key::named("siderita-search-clear")
}

pub fn crumb_key(index: usize) -> Key {
    Key::indexed("siderita-crumb", index as u64)
}

/// The search pill: open or not, and the text it holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchPill {
    pub expanded: bool,
    pub text: String,
    edited: Option<Instant>,
}

/// How long the field rests before its text becomes a query (token
/// candidate).
pub const DEBOUNCE: Duration = Duration::from_millis(220);

impl SearchPill {
    /// The text changed at `now`: the query waits [`DEBOUNCE`] from here.
    /// Emptying the field cancels the wait and the search ends at once.
    pub fn edit(&mut self, text: String, now: Instant) {
        self.edited = (!text.is_empty()).then_some(now);
        self.text = text;
    }

    /// The query once the field has rested; taken once.
    pub fn take_due(&mut self, now: Instant) -> Option<String> {
        let due = self
            .edited
            .is_some_and(|at| now.duration_since(at) >= DEBOUNCE);
        if due {
            self.edited = None;
            return Some(self.text.clone());
        }
        None
    }

    /// A query is waiting out its debounce.
    pub fn pending(&self) -> bool {
        self.edited.is_some()
    }

    /// Escape: the first clears the text, the second collapses.
    pub fn escape(&mut self) {
        if self.text.is_empty() {
            self.expanded = false;
        } else {
            self.text.clear();
        }
    }

    /// The pill folds itself on losing the focus when empty and no search
    /// is shown.
    pub fn focus_lost(&mut self, search_active: bool) {
        if self.text.is_empty() && !search_active {
            self.expanded = false;
        }
    }
}

/// Keeps the search pill's box wide while its contents leave.
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchHold {
    seen: bool,
    closed_at: Option<Instant>,
    wide: bool,
}

impl SearchHold {
    /// Called each tick with whether the pill is `open`; true while the
    /// wait after a close runs, so a frame is due when it ends.
    /// `leave` is how long the contents take to go.
    pub fn step(&mut self, open: bool, now: Instant, leave: Duration) -> bool {
        if open != self.seen {
            self.seen = open;
            self.closed_at = (!open).then_some(now);
        }
        self.wide = self
            .closed_at
            .is_some_and(|at| now.saturating_duration_since(at) < leave);
        self.wide
    }

    /// The width to glide to is the open one.
    pub fn open_width(&self, open: bool) -> bool {
        open || self.wide
    }
}

/// The crumbs of a location, root first.
pub fn crumbs(location: &Location) -> Vec<String> {
    match location {
        Location::Home => vec![copy::HEADING_HOME.to_owned()],
        Location::Recent => vec![copy::HEADING_RECENT.to_owned()],
        Location::Trash => vec![copy::HEADING_TRASH.to_owned()],
        Location::Search { .. } => vec![copy::HEADING_SEARCH.to_owned()],
        Location::Folder(path) => {
            let mut out = vec!["/".to_owned()];
            out.extend(
                path.components()
                    .skip(1)
                    .map(|c| c.as_os_str().to_string_lossy().into_owned()),
            );
            out
        }
    }
}

/// The first crumb shown in `room` when the last is kept: as many as have
/// room for their padding, icon and a few letters; longer ones shrink.
pub fn first_visible(crumbs: &[String], room: f32) -> usize {
    let least = 2.0 * CRUMB_PAD + ICON + 2.0 * CHEVRON_GAP + CRUMB_LEAST;
    crumbs.len()
        - ((room / least) as usize)
            .clamp(1, crumbs.len().max(1))
            .min(crumbs.len())
}

/// The path pill's field, focused while editing; Enter in it goes there.
pub fn search_field_key() -> Key {
    Key::named("siderita-search-field")
}

pub fn path_field_key() -> Key {
    Key::named("siderita-path-field")
}

/// What the bar shows.
pub struct BarInput<'a> {
    pub crumbs: &'a [String],
    pub editing: bool,
    /// The field's placeholder while editing: the folder on screen.
    pub path_hint: &'a str,
    pub search: &'a SearchPill,
    pub search_active: bool,
}

/// A button that keeps its size when its pill is narrower than its contents.
fn no_shrink(mut node: View) -> View {
    node.style.flex_shrink = 0.0;
    node
}

fn pill(frame: &Frame<'_, '_>, key: Key, rect: Rect) -> View {
    frame
        .middle(view::row(key))
        .size(rect.w, rect.h)
        .haze(rect.h / 2.0)
        .fill(Role::InputFill)
        .absolute(rect.x, rect.y)
}

/// The two pills.
pub fn pills(frame: &Frame<'_, '_>, input: &BarInput<'_>, path: Rect, search: Rect) -> [View; 2] {
    let scale = &frame.cx.theme.type_scale;
    let small = scale.row_secondary;
    let mut path_pill = pill(frame, path_pill_key(), path).padding_xy(PILL_PAD, 0.0);
    let typed = frame.cx.lit(path_field_key());
    let hovered = typed.hovered || frame.cx.lit(path_pill_key()).hovered;
    path_pill = with_field_states(
        path_pill.plate(Plate::Field),
        path_pill_key(),
        (hovered, input.editing, false),
        path.h / 2.0,
        frame.cx,
    );
    if input.editing {
        path_pill = path_pill.child(
            view::field(
                path_field_key(),
                PATH_FIELD,
                input.path_hint,
                TextStyle {
                    size: small,
                    weight: Weight::Mono,
                    tabular: false,
                    role: Role::TextHi,
                },
            )
            .width(path.w - 2.0 * PILL_PAD)
            .stretched(),
        );
    } else {
        let first = first_visible(input.crumbs, path.w - 2.0 * PILL_PAD);
        // The whole pill is the click that edits; the crumbs are the exception.
        path_pill = path_pill.interactive();
        for (i, crumb) in input.crumbs.iter().enumerate().skip(first) {
            let last = i + 1 == input.crumbs.len();
            if i > first {
                path_pill = path_pill.child(
                    view::icon(
                        Key::indexed("siderita-crumb-chevron", i as u64),
                        "chevron-right",
                        ICON,
                    )
                    .tint(Role::TextLo),
                );
            }
            path_pill = path_pill.child(
                frame
                    .middle(view::row(crumb_key(i)))
                    .height(path.h - CRUMB_INSET)
                    .radius(frame.cx.theme.metrics.radius.sm)
                    .plate(Plate::Control)
                    .interactive()
                    .padding_xy(CRUMB_PAD, 0.0)
                    .min_width(0.0)
                    .child(
                        view::text(
                            Key::indexed("siderita-crumb-text", i as u64),
                            crumb,
                            TextStyle {
                                size: small,
                                weight: Weight::Regular,
                                tabular: false,
                                role: if last { Role::TextHi } else { Role::TextLo },
                            },
                        )
                        .elide(),
                    ),
            );
        }
        // After the crumbs, so they start at the left; the empty rest edits.
        path_pill = path_pill.child(view::col(Key::named("siderita-path-fill")).grow());
    }

    // Clipped, anchored at the lupa: the pill grows leftwards and is never pushed wider.
    let mut search_pill = pill(frame, search_pill_key(), search).clip();
    search_pill.style.justify_content = JustifyContent::FLEX_END;
    let has_text = !input.search.text.is_empty();
    let ghost = GHOST.min(search.h);
    let inset = (search.h - ghost) / 2.0;
    if input.search.expanded {
        let typed = frame.cx.lit(search_field_key());
        search_pill = with_field_states(
            search_pill,
            search_pill_key(),
            (typed.hovered, typed.focused, false),
            search.h / 2.0,
            frame.cx,
        );
        search_pill = search_pill
            .padding_xy(inset, 0.0)
            .child(no_shrink(
                frame
                    .ghost_button(
                        search_clear_key(),
                        "x",
                        (if has_text {
                            copy::SEARCH_CLEAR
                        } else {
                            copy::SEARCH_CLOSE
                        })
                        .to_owned(),
                        ghost,
                        false,
                    )
                    .fades_in(),
            ))
            .child({
                let mut field = view::field(
                    search_field_key(),
                    SEARCH_FIELD,
                    copy::SEARCH_PLACEHOLDER,
                    TextStyle {
                        size: scale.body,
                        weight: Weight::Regular,
                        tabular: false,
                        role: Role::TextHi,
                    },
                )
                .fades_in()
                .grow()
                .stretched();
                // Without a floor of its own the placeholder's width would
                // hold the pill open.
                field.style.min_size.width = LengthPercentageAuto::length(0.0);
                field
            })
            .child(no_shrink(
                frame.ghost_button(
                    search_button_key(),
                    "search",
                    (if has_text {
                        copy::SEARCH_FOCUS
                    } else {
                        copy::SEARCH_CLOSE
                    })
                    .to_owned(),
                    ghost,
                    false,
                ),
            ));
    } else {
        search_pill = search_pill.padding_xy(inset, 0.0).child(frame.ghost_button(
            search_button_key(),
            "search",
            copy::SEARCH_OPEN.to_owned(),
            ghost,
            false,
        ));
    }
    [path_pill, search_pill]
}
