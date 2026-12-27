//! The content card and the context headers over it for search, recent
//! and trash (`siderita-qt-main-window.md` §1, §5).

use celestina_app::{Key, Rect, View};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::view;

use super::{Frame, Location, Tone};
use crate::copy;

/// Height of the pill inside the 40 px header, and its padding (token
/// candidates).
const PILL: f32 = 30.0;
const PILL_PAD: f32 = 14.0;
const BUTTON: f32 = 30.0;
const CONTROLS_INSET: f32 = 8.0;
const ICON: f32 = icon::SM;

pub fn card_key() -> Key {
    Key::named("siderita-card")
}

pub fn context_key() -> Key {
    Key::named("siderita-context")
}

pub fn stop_key() -> Key {
    Key::named("siderita-context-stop")
}

pub fn close_key() -> Key {
    Key::named("siderita-context-close")
}

pub fn back_key() -> Key {
    Key::named("siderita-context-back")
}

pub fn empty_trash_key() -> Key {
    Key::named("siderita-context-empty-trash")
}

pub fn restore_all_key() -> Key {
    Key::named("siderita-context-restore-all")
}

/// How a search is going.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchStatus {
    pub running: bool,
    pub hits: usize,
    pub folders: usize,
    pub end: SearchEnd,
}

/// How a search that is no longer running ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchEnd {
    #[default]
    Done,
    /// The person stopped the walk: more may be out there.
    Stopped,
    /// The match cap was reached: more may be out there.
    Capped,
}

/// One round button of a header.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub key: Key,
    pub icon: &'static str,
    pub label: &'static str,
    pub tone: Tone,
    pub enabled: bool,
}

/// What a context header shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Context {
    pub icon: &'static str,
    pub text: String,
    pub controls: Vec<Control>,
}

/// The header of `location`, or none for a plain folder. `count` is the
/// number of entries listed; `confirming` is the trash's second step.
pub fn context(
    location: &Location,
    count: usize,
    search: SearchStatus,
    confirming: bool,
) -> Option<Context> {
    let button = |key, icon, label, tone| Control {
        key,
        icon,
        label,
        tone,
        enabled: true,
    };
    match location {
        Location::Search { query } => {
            let text = if search.running {
                copy::search_running(query)
            } else {
                match search.end {
                    SearchEnd::Done => copy::search_done(query, search.hits, search.folders),
                    SearchEnd::Stopped => copy::search_stopped(query, search.hits, search.folders),
                    SearchEnd::Capped => copy::search_capped(query, search.hits, search.folders),
                }
            };
            let mut controls = Vec::new();
            if search.running {
                controls.push(button(
                    stop_key(),
                    "circle-stop",
                    copy::SEARCH_STOP,
                    Tone::Tonal,
                ));
            }
            controls.push(button(close_key(), "x", copy::SEARCH_END, Tone::Tonal));
            Some(Context {
                icon: "search",
                text,
                controls,
            })
        }
        Location::Recent => Some(Context {
            icon: "clock-arrow-up",
            text: copy::recent_pill(count),
            controls: vec![button(back_key(), "go-previous", copy::BACK, Tone::Primary)],
        }),
        Location::Trash => {
            let mut controls = Vec::new();
            if count > 0 {
                controls.push(if confirming {
                    button(
                        empty_trash_key(),
                        "check",
                        copy::TRASH_EMPTY_NOW,
                        Tone::Destructive,
                    )
                } else {
                    button(
                        empty_trash_key(),
                        "user-trash",
                        copy::TRASH_EMPTY,
                        Tone::Destructive,
                    )
                });
                controls.push(Control {
                    enabled: !confirming,
                    ..button(
                        restore_all_key(),
                        "rotate-ccw",
                        copy::TRASH_RESTORE_ALL,
                        Tone::Tonal,
                    )
                });
            }
            controls.push(button(back_key(), "go-previous", copy::BACK, Tone::Primary));
            Some(Context {
                icon: "user-trash",
                text: if confirming {
                    copy::TRASH_EMPTY_ASK.to_owned()
                } else {
                    copy::trash_pill(count)
                },
                controls,
            })
        }
        Location::Home | Location::Folder(_) => None,
    }
}

/// The header in `rect`.
pub fn header(frame: &Frame<'_, '_>, context: &Context, rect: Rect) -> View {
    let small = frame.cx.theme.type_scale.row_secondary;
    let pill = frame
        .middle(view::row(Key::named("siderita-context-pill")))
        .height(PILL)
        .haze(PILL / 2.0)
        .fill(Role::ControlFill)
        .padding_xy(PILL_PAD, 0.0)
        .gap(10.0) // style: allow off the spacing ladder
        .child(
            view::icon(Key::named("siderita-context-icon"), context.icon, ICON).tint(Role::TextHi),
        )
        .child(view::text(
            Key::named("siderita-context-text"),
            &context.text,
            TextStyle {
                size: small,
                weight: Weight::Regular,
                tabular: true,
                role: Role::TextHi,
            },
        ));
    let mut row = frame
        .middle(view::row(context_key()))
        .size(rect.w, rect.h)
        .padding_xy(CONTROLS_INSET, 0.0)
        .gap(8.0) // style: allow fixed capsule geometry
        .fades_in()
        .absolute(rect.x, rect.y)
        .child(pill)
        .child(view::col(Key::named("siderita-context-gap")).grow());
    for control in &context.controls {
        row = row.child(frame.button(
            control.key,
            control.icon,
            control.label.to_owned(),
            BUTTON,
            control.tone,
            control.enabled,
        ));
    }
    row
}

/// What a drag from outside, or one of ours, is over: the 2 px accent rim
/// the person sees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropOver {
    /// A folder row: the drop goes into it.
    Folder(std::path::PathBuf),
    /// The list: the drop goes into the folder on screen.
    Card,
    /// The side panel: a dropped folder becomes a bookmark.
    Side,
}

/// `view` with the drop rim ("token candidate": 2 px).
pub fn rim(view: View) -> View {
    view.stroke(Role::Accent).stroke_width(2.0)
}

/// What the drop capsule says, when a drag hovers: lower middle of `card`.
pub fn drop_capsule(frame: &Frame<'_, '_>, text: &str, card: Rect) -> View {
    const SIZE: (f32, f32) = (360.0, 34.0);
    let style = TextStyle {
        size: frame.cx.theme.type_scale.body,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    frame
        .middle(view::row(Key::named("siderita-drop-capsule")))
        .size(SIZE.0, SIZE.1)
        .haze(SIZE.1 / 2.0)
        .fill(Role::ControlFill)
        .padding_xy(16.0, 0.0) // style: allow fixed capsule geometry
        .fades_in()
        .absolute(
            card.x + (card.w - SIZE.0) / 2.0,
            card.y + card.h - SIZE.1 - 24.0,
        )
        .child(view::text(Key::named("siderita-drop-text"), text, style))
}

/// The opaque box behind the list.
pub fn card(frame: &Frame<'_, '_>, rect: Rect) -> View {
    frame
        .relative(view::col(card_key()))
        .size(rect.w, rect.h)
        .fill(Role::Card)
        .glass_plate()
        .stroke(Role::HairlineCard)
        .radius(frame.cx.theme.radius_lg)
        .absolute(rect.x, rect.y)
}
