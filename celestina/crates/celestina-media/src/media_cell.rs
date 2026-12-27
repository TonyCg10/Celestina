//! The media cell: a cover-cropped thumbnail with its duration pill,
//! checkbox, missing, selected and hover-glance looks. The grid's cell and
//! Siderita's icon views.
#![forbid(unsafe_code)]

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    time::Duration,
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    Glide, Rect, UiEvent, ViewCx,
};
use celestina_app_kit::glyph::{self, Placing};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, icon, opacity, radius};
use celestina_ui::{
    view, ButtonMask, DrawPart, DrawShape, Ink, Key, Motion, PointerButton, PointerEvent,
    PointerPhase, PointerSpec, View,
};
use taffy::{AlignItems, JustifyContent};

/// The first slot of a control's own gliding values (`celestina-app` keeps 0
/// to 7 for hover and press); the hover wash glides in it.
const SLOT_WASH: u8 = 8;
/// The picture and the glance's frame fade in over their own slots.
const SLOT_PICTURE: u8 = 9;
const SLOT_GLANCE: u8 = 10;
/// How long a picture that became ready, or a glance's first frame, takes to
/// fade in over what the cell showed. Token candidate.
const ARRIVE: Duration = Duration::from_millis(150);
/// A full breath of the loading pulse, as the thumbnail's.
const PULSE_PERIOD: Duration = Duration::from_millis(2_400);
/// The duration pill: height, distance from the cell's lower left, the gap
/// and side padding of its content. Token candidates.
const PILL_HEIGHT: f32 = 20.0;
const PILL_INSET: f32 = 8.0;
const PILL_PADDING: f32 = 8.0;
const PILL_GAP: f32 = 4.0;
const PLAY_SIZE: f32 = 12.0;
/// The checkbox: disc side, distance from the cell's corner, ring width and
/// the check's side and stroke in grid units. Token candidates.
const CHECK_DISC: f32 = 22.0;
const CHECK_INSET: f32 = 6.0;
const CHECK_RING: f32 = 1.5;
const CHECK_SIZE: f32 = 12.0;
const CHECK_STROKE: f32 = 3.5;
/// The missing mark's size as a share of the cell's width.
const MISSING_SHARE: f32 = 0.28;
/// The glance's progress line and the muted mark's icon. Token candidates.
const PROGRESS_HEIGHT: f32 = 3.0;
const MUTED_SIZE: f32 = 14.0;

/// What kind of file a missing cell stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Film,
}

/// The silent bounded session painted in a cell on a hover over an
/// available film: the frame it shows, if it has one, and how far it has
/// played (0..=1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlanceLook {
    pub picture: Option<ImageHandle>,
    pub progress: f32,
}

/// What a cell shows.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaCell {
    pub thumb: ThumbState,
    /// A film's length, for the pill; none for a picture.
    pub duration: Option<Duration>,
    /// The file is gone: the cell is dimmed and shows its kind's glyph.
    pub missing: Option<MediaKind>,
    pub selected: bool,
    /// The checkbox shows on every cell: something is being selected.
    pub show_check: bool,
    /// The cell is the keyboard cursor and takes the focus ring itself. Leave
    /// it false in a grid, which rings its cursor's cell by its own cursor
    /// and is the one tab stop.
    pub cursor: bool,
    pub glance: Option<GlanceLook>,
}

/// What a cell tells the app, from [`cell_event`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellEvent {
    /// A click or Enter on the cell.
    Open,
    /// A click on its checkbox, or Ctrl and a click on the cell.
    ToggleSelect,
    /// The item menu was asked for: the secondary button released on the
    /// cell. The Menu key is the app's to raise.
    Menu,
}

/// What a pointer event of the cell keyed `cell`, `size` px, means: the
/// release of the left button inside it opens ([`CellEvent::Open`]), or
/// toggles with Ctrl held; the release of the right button asks for the menu.
/// A release dragged off the cell, and every other phase, mean nothing.
pub fn cell_pointer(cell: Key, size: (f32, f32), ev: &UiEvent) -> Option<CellEvent> {
    let UiEvent::Pointer(
        key,
        PointerEvent {
            phase,
            pos,
            button,
            mods,
            ..
        },
    ) = ev
    else {
        return None;
    };
    let inside = (0.0..=size.0).contains(&pos.0) && (0.0..=size.1).contains(&pos.1);
    if *key != cell || *phase != PointerPhase::Release || !inside {
        return None;
    }
    match button {
        Some(PointerButton::Left) if mods.ctrl => Some(CellEvent::ToggleSelect),
        Some(PointerButton::Left) => Some(CellEvent::Open),
        Some(PointerButton::Right) => Some(CellEvent::Menu),
        _ => None,
    }
}

/// What `ev` means for the cell keyed `cell`; whether a click opens or
/// toggles a selection in progress is the app's.
pub fn cell_event(cell: Key, ev: &UiEvent) -> Option<CellEvent> {
    match *ev {
        UiEvent::Click(k) | UiEvent::Activate(k) if k == cell => Some(CellEvent::Open),
        UiEvent::Click(k) if k == check_key(cell) => Some(CellEvent::ToggleSelect),
        _ => None,
    }
}

/// The key of the checkbox of the cell keyed `cell`.
pub fn check_key(cell: Key) -> Key {
    part(cell, "check")
}

pub(crate) fn part(key: Key, name: &'static str) -> Key {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    Key::indexed(name, hasher.finish())
}

/// `m:ss`, or `h:mm:ss` from an hour; whole seconds, rounded down.
pub fn duration_text(length: Duration) -> String {
    let total = length.as_secs();
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The loading pulse, 0 to 1 and back: the thumbnail's.
fn pulse(cx: &ViewCx<'_>) -> f32 {
    let there_and_back = 1.0 - (2.0 * cx.phase(PULSE_PERIOD) - 1.0).abs();
    there_and_back * there_and_back * (3.0 - 2.0 * there_and_back)
}

/// The cell keyed `key`, `size` (width, height) px, in the state `cell`
/// says. The cell is a pointer area for the left and right buttons: its
/// releases reach the app as `UiEvent::Pointer` of `key` ([`cell_pointer`]),
/// and Enter as `Activate` ([`cell_event`]); the checkbox is a node of its
/// own ([`check_key`]) and clicks as before. The wash under the pointer and the press recoil are the
/// cell's; the focus ring and the 2 px selection ring draw inside its box, so
/// a grid's gap needs no room for them.
///
/// An icon-only look (a missing or unreadable cell) has no words: the app
/// names it with `.label(..)` on the returned view.
pub fn media_cell(key: Key, cell: &MediaCell, size: (f32, f32), cx: &ViewCx<'_>) -> View {
    let (w, h) = size;
    let round = cx.theme.radius_md;
    let check = check_key(key);
    let hovered = cx.lit(key).hovered || cx.lit(check).hovered;
    let wash = cx.glide(
        key,
        SLOT_WASH,
        if hovered { 1.0 } else { 0.0 },
        Glide::linear(Motion::Fast.duration(&cx.theme.motion)),
    );

    let arrive = Glide::linear(ARRIVE);
    let ready = matches!(cell.thumb, ThumbState::Ready(_));
    // A cell built ready rests at once; one that becomes ready fades it in.
    let shown = cx.glide(key, SLOT_PICTURE, if ready { 1.0 } else { 0.0 }, arrive);
    let plate = match cell.thumb {
        ThumbState::Ready(_) if shown >= 1.0 => Ink::of(Role::ControlFill),
        ThumbState::Loading | ThumbState::Ready(_) => {
            Ink::mixed(Role::ControlPressed, Role::ControlFill, pulse(cx))
        }
        ThumbState::Failed => Ink::of(Role::ControlFill),
    };
    let mut node = view::pointer_area(
        key,
        PointerSpec {
            buttons: ButtonMask::LEFT | ButtonMask::RIGHT,
            focusable: cell.cursor,
            ..PointerSpec::default()
        },
    )
    .size(w, h)
    .ring_outside(border::FOCUS)
    .child(
        view::draw(
            part(key, "plate"),
            vec![DrawPart {
                shape: DrawShape::Plate { radius: round },
                ink: plate,
            }],
        )
        .size(w, h)
        .radius(round)
        .absolute(0.0, 0.0),
    );
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    if cell.missing.is_some() {
        node = node.opacity(opacity::DISABLED_CONTENT);
    }

    match (cell.missing, cell.thumb) {
        (Some(kind), _) => {
            let name = match kind {
                MediaKind::Image => "file-image",
                MediaKind::Film => "file-video-camera",
            };
            let side = (w * MISSING_SHARE).round();
            node = node.child(view::icon(part(key, "missing"), name, side).tint(Role::TextLo));
        }
        (None, ThumbState::Failed) => {
            node = node.child(
                view::icon(part(key, "unreadable"), "circle-alert", icon::MD).tint(Role::TextLo),
            );
        }
        (None, ThumbState::Ready(handle)) => {
            let picture = covering(part(key, "picture"), handle, size, round);
            node = node.child(picture.opacity_now(shown));
        }
        (None, ThumbState::Loading) => {}
    }

    let framed = cell.glance.is_some_and(|glance| glance.picture.is_some());
    let frame_in = cx.glide(key, SLOT_GLANCE, if framed { 1.0 } else { 0.0 }, arrive);
    if let Some(glance) = cell.glance {
        if let Some(frame) = glance.picture {
            let frame = covering(part(key, "glance"), frame, size, round);
            node = node.child(frame.opacity_now(frame_in));
        }
        node = node.child(progress_line(key, glance.progress, size, round));
        node = node.child(muted_mark(key, size));
    }

    let mut over = Vec::new();
    if wash > 0.0 {
        over.push(DrawPart {
            shape: DrawShape::Plate { radius: round },
            ink: Ink::of(Role::RowHover).alpha(wash),
        });
    }
    if cell.selected {
        over.push(DrawPart {
            shape: DrawShape::Plate { radius: round },
            ink: Ink::of(Role::SelectedWash),
        });
        over.push(DrawPart {
            shape: DrawShape::Rim {
                radius: round,
                width: border::FOCUS,
            },
            ink: Ink::of(Role::SelectedBar),
        });
    }
    if !over.is_empty() {
        node = node.child(
            view::draw(part(key, "over"), over)
                .size(w, h)
                .absolute(0.0, 0.0),
        );
    }

    if let (Some(length), None) = (cell.duration, cell.missing) {
        node = node.child(pill(key, length, h));
    }
    if checkbox_shown(hovered, cell.selected, cell.show_check) {
        node = node.child(checkbox(key, cell.selected, w));
    }
    node
}

/// Whether the checkbox shows: under the pointer, on a chosen cell, or on
/// every cell while anything is chosen.
fn checkbox_shown(hovered: bool, selected: bool, selecting: bool) -> bool {
    hovered || selected || selecting
}

fn covering(key: Key, handle: ImageHandle, (w, h): (f32, f32), round: f32) -> View {
    view::picture(key, handle.id, handle.size, round)
        .size(w, h)
        .at_once()
        .absolute(0.0, 0.0)
}

fn ink_text(size: f32) -> TextStyle {
    TextStyle {
        size,
        weight: Weight::Semibold,
        tabular: true,
        role: Role::MediaScrimInk,
    }
}

/// The film's length in a scrim capsule at the cell's lower left.
fn pill(key: Key, length: Duration, h: f32) -> View {
    let mut pill = view::row(part(key, "pill"))
        .fill(Role::MediaScrim)
        .radius(radius::PILL)
        .padding_xy(PILL_PADDING, 0.0)
        .gap(PILL_GAP)
        .height(PILL_HEIGHT)
        .absolute(PILL_INSET, h - PILL_INSET - PILL_HEIGHT)
        .child(
            view::icon(part(key, "play"), "media-play-fill", PLAY_SIZE).tint(Role::MediaScrimInk),
        )
        .child(view::text(
            part(key, "length"),
            &duration_text(length),
            ink_text(celestina_tokens::generated::type_scale::CAPTION),
        ));
    pill.style.align_items = AlignItems::CENTER;
    pill
}

/// The scrim disc at `at` of a cell.
fn disc(key: Key, at: (f32, f32), mut parts: Vec<DrawPart>) -> View {
    parts.insert(
        0,
        DrawPart {
            shape: DrawShape::Plate {
                radius: CHECK_DISC / 2.0,
            },
            ink: Ink::of(Role::MediaScrim),
        },
    );
    view::draw(key, parts)
        .size(CHECK_DISC, CHECK_DISC)
        .absolute(at.0, at.1)
}

/// The checkbox at the cell's upper right: a scrim disc with a white ring,
/// or an accent disc with a check when chosen.
fn checkbox(key: Key, selected: bool, w: f32) -> View {
    let at = (w - CHECK_INSET - CHECK_DISC, CHECK_INSET);
    let round = CHECK_DISC / 2.0;
    let mut node = if selected {
        let placing = Placing::fitted(
            CHECK_SIZE,
            (
                (CHECK_DISC - CHECK_SIZE) / 2.0,
                (CHECK_DISC - CHECK_SIZE) / 2.0,
            ),
        );
        let mut parts = vec![DrawPart {
            shape: DrawShape::Plate { radius: round },
            ink: Ink::of(Role::Accent),
        }];
        if let Some(path) = glyph::drawn(&glyph::CHECK, glyph::CHECK_DASH, 1.0, placing) {
            parts.push(DrawPart {
                shape: DrawShape::Line {
                    path,
                    width: CHECK_STROKE * placing.scale,
                },
                ink: Ink::of(Role::AccentInk),
            });
        }
        view::draw(check_key(key), parts)
            .size(CHECK_DISC, CHECK_DISC)
            .absolute(at.0, at.1)
    } else {
        disc(
            check_key(key),
            at,
            vec![DrawPart {
                shape: DrawShape::Rim {
                    radius: round,
                    width: CHECK_RING,
                },
                ink: Ink::of(Role::MediaScrimInk),
            }],
        )
    };
    node = node.radius(round).interactive();
    node
}

/// The 3 px played line along the cell's foot, inside its rounded corners.
fn progress_line(key: Key, progress: f32, (w, h): (f32, f32), inset: f32) -> View {
    let played = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let length = (w - 2.0 * inset).max(0.0);
    let line = |share: f32, role: Role| DrawPart {
        shape: DrawShape::Fill {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: length * share,
                h: PROGRESS_HEIGHT,
            },
            radius: PROGRESS_HEIGHT / 2.0,
        },
        ink: Ink::of(role),
    };
    view::draw(
        part(key, "progress"),
        vec![
            line(1.0, Role::MediaProgressTrack),
            line(played, Role::MediaProgress),
        ],
    )
    .size(length, PROGRESS_HEIGHT)
    .absolute(inset, h - PROGRESS_HEIGHT)
}

/// The scrim disc with a muted speaker at the lower right: the glance is
/// silent.
fn muted_mark(key: Key, (w, h): (f32, f32)) -> View {
    let at = (
        w - CHECK_INSET - CHECK_DISC,
        h - PROGRESS_HEIGHT - CHECK_INSET - CHECK_DISC,
    );
    let pad = (CHECK_DISC - MUTED_SIZE) / 2.0;
    let mut mark = disc(part(key, "muted"), at, Vec::new()).child(
        view::icon(part(key, "muted-icon"), "media-volume-muted", MUTED_SIZE)
            .tint(Role::MediaScrimInk)
            .absolute(pad, pad),
    );
    mark.style.align_items = AlignItems::CENTER;
    mark
}
