//! The top bar: the path pill (breadcrumbs, or a field while editing) and
//! the search pill that expands to its rule (`siderita-qt-main-window.md`
//! §3).

use std::time::{Duration, Instant};

use celestina_app::{FieldId, Key, Rect, View};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Plate};
use taffy::{JustifyContent, LengthPercentageAuto};

use super::{Frame, Location};
use crate::copy;

pub const PATH_FIELD: FieldId = FieldId(0x5344_0001);
pub const SEARCH_FIELD: FieldId = FieldId(0x5344_0002);

/// Crumb hit box height (pill - 8) and its horizontal padding.
const CRUMB_HEIGHT: f32 = 34.0;
const CRUMB_PAD: f32 = 6.0;
const CHEVRON_GAP: f32 = 3.0;
const ICON: f32 = icon::SM;
/// The pill's own inner padding.
const PILL_PAD: f32 = 13.0;
/// A ghost button inside a pill and its inset.
const GHOST: f32 = 32.0;
const GHOST_INSET: f32 = 5.0;
/// A rough glyph width for fitting crumbs.
const GLYPH_WIDTH: f32 = 7.0;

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

/// How long the search pill's contents take to leave (the toolkit's swap
/// exit) before its box shrinks.
const LEAVE: Duration = Duration::from_millis(72);
/// The width glide of the search pill.
pub const GLIDE: Duration = Duration::from_millis(240);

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
    pub fn step(&mut self, open: bool, now: Instant) -> bool {
        if open != self.seen {
            self.seen = open;
            self.closed_at = (!open).then_some(now);
        }
        self.wide = self
            .closed_at
            .is_some_and(|at| now.saturating_duration_since(at) < LEAVE);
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

/// The first crumb that fits in `room` when the last is kept.
pub fn first_visible(crumbs: &[String], room: f32) -> usize {
    let width = |c: &String| {
        c.chars().count() as f32 * GLYPH_WIDTH + 2.0 * CRUMB_PAD + ICON + 2.0 * CHEVRON_GAP
    };
    let mut used = 0.0;
    let mut first = crumbs.len();
    for (i, crumb) in crumbs.iter().enumerate().rev() {
        used += width(crumb);
        if used > room && first < crumbs.len() {
            break;
        }
        first = i;
    }
    first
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
    /// The heading is retired: the last crumb is the title.
    pub retired: bool,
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
            .width(path.w - 2.0 * PILL_PAD),
        );
    } else {
        let first = first_visible(input.crumbs, path.w - 2.0 * PILL_PAD);
        // The whole pill is the click that edits; the crumbs are the exception.
        path_pill = path_pill
            .interactive()
            .child(view::col(Key::named("siderita-path-fill")).grow());
        for (i, crumb) in input.crumbs.iter().enumerate().skip(first) {
            let last = i + 1 == input.crumbs.len();
            let title = last && input.retired;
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
            // The title state is part of the key: the crumb that becomes the
            // title swaps by fading rather than changing case at once.
            let text_key = if title {
                Key::indexed("siderita-crumb-title", i as u64)
            } else {
                Key::indexed("siderita-crumb-text", i as u64)
            };
            let text = if title {
                crumb.to_uppercase()
            } else {
                crumb.clone()
            };
            path_pill = path_pill.child(
                frame
                    .middle(view::row(crumb_key(i)))
                    .height(CRUMB_HEIGHT)
                    .radius(8.0)
                    .plate(Plate::Control)
                    .interactive()
                    .padding_xy(CRUMB_PAD, 0.0)
                    .child(view::text(
                        text_key,
                        &text,
                        TextStyle {
                            size: small,
                            weight: if title {
                                Weight::Semibold
                            } else {
                                Weight::Regular
                            },
                            tabular: false,
                            role: if last { Role::TextHi } else { Role::TextLo },
                        },
                    )),
            );
        }
    }

    // Clipped, its contents anchored at the lupa on the right: the pill
    // grows leftwards over them and they never push it wider.
    let mut search_pill = pill(frame, search_pill_key(), search).clip();
    search_pill.style.justify_content = JustifyContent::FLEX_END;
    let has_text = !input.search.text.is_empty();
    if input.search.expanded {
        search_pill = search_pill
            .padding_xy(GHOST_INSET, 0.0)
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
                        GHOST,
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
                .grow();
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
                    GHOST,
                    false,
                ),
            ));
    } else {
        search_pill = search_pill
            .padding_xy(GHOST_INSET, 0.0)
            .child(frame.ghost_button(
                search_button_key(),
                "search",
                copy::SEARCH_OPEN.to_owned(),
                GHOST,
                false,
            ));
    }
    [path_pill, search_pill]
}
