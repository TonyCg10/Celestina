//! The phone's media dialog (`Alt+M` in a phone's location): its name and
//! whether it is connected, what it plays with its progress, previous, play
//! and next, `Sonar` and `Cerrar`. The dialog holds only the phone's id: the
//! record is read from Magnetita's listing on every frame, so it follows the
//! device as it changes.

use celestina_app::{
    controls::{button, icon_button, ButtonKind, Label},
    modal::{self, DialogSize},
    Key, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::radius;
use celestina_ui::{view, View};
use taffy::{AlignItems, JustifyContent};

use crate::{copy, devices::Device};

/// Up to 500 × 280, 48 px from the window (the Qt build's card).
const SHEET_MAX: (f32, f32) = (500.0, 280.0);
const SHEET_INSET: (f32, f32) = (48.0, 48.0);
/// The artwork's side, the media plate's height and the progress bar's
/// (token candidates).
const ARTWORK: f32 = 112.0;
const PLATE_HEIGHT: f32 = 140.0;
const BAR: f32 = 4.0;
const DOT: f32 = 7.0;

pub fn close_key() -> Key {
    Key::named("sid-phone-close")
}
pub fn ring_key() -> Key {
    Key::named("sid-phone-ring")
}
pub fn done_key() -> Key {
    Key::named("sid-phone-done")
}
pub fn previous_key() -> Key {
    Key::named("sid-phone-previous")
}
pub fn play_key() -> Key {
    Key::named("sid-phone-play")
}
pub fn next_key() -> Key {
    Key::named("sid-phone-next")
}

/// What a press asks of the window.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    None,
    Close,
    Ring,
    /// A Magnetita media action: `PlayPause`, `Next` or `Previous`.
    Media(&'static str),
}

/// Whether the phone plays or has a player at all.
pub fn has_media(device: &Device) -> bool {
    !device.media_title.is_empty() || !device.media_player.is_empty()
}

/// The press `key` on `device`; a control that is off does nothing.
pub fn press(key: Key, device: Option<&Device>) -> Act {
    if key == close_key() || key == done_key() {
        return Act::Close;
    }
    let Some(device) = device.filter(|d| d.connected) else {
        return Act::None;
    };
    if key == ring_key() {
        Act::Ring
    } else if !has_media(device) {
        Act::None
    } else if key == previous_key() && device.media_can_previous {
        Act::Media("Previous")
    } else if key == play_key() && device.media_can_pause {
        Act::Media("PlayPause")
    } else if key == next_key() && device.media_can_next {
        Act::Media("Next")
    } else {
        Act::None
    }
}

/// The device of id `id` in Magnetita's listing.
pub fn find<'a>(phones: &'a [Device], id: &str) -> Option<&'a Device> {
    phones.iter().find(|d| d.id == id)
}

/// The played share of the track, 0 while its length is unknown.
pub fn progress(device: &Device) -> f32 {
    if device.media_length > 0 {
        (device.media_position as f32 / device.media_length as f32).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub fn view(device: Option<&Device>, cx: &ViewCx<'_>) -> View {
    let size = DialogSize::Sheet {
        max: SHEET_MAX,
        inset: SHEET_INSET,
    };
    let pad = 2.0 * cx.theme.spacing.lg;
    let width = (size.width(cx.size.0, cx.theme) - pad).max(0.0);
    let height = (size.height(cx.size.1).unwrap_or(cx.size.1) - pad).max(0.0);
    let scale = &cx.theme.type_scale;
    let text = |size: f32, weight: Weight, role: Role| TextStyle {
        size,
        weight,
        tabular: false,
        role,
    };
    let connected = device.is_some_and(|d| d.connected);
    let name = device
        .map(|d| d.name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(copy::PH_DEFAULT_NAME);
    let state = if connected {
        copy::PH_CONNECTED
    } else {
        copy::PH_DISCONNECTED
    };
    let mut status = view::row(Key::named("sid-phone-status")).gap(cx.theme.spacing.sm);
    status.style.align_items = AlignItems::CENTER;
    let status = status.children([
        view::col(Key::named("sid-phone-dot"))
            .size(DOT, DOT)
            .radius(radius::PILL)
            .fill(if connected {
                Role::Success
            } else {
                Role::Danger
            }),
        view::text(
            Key::named("sid-phone-state"),
            state,
            text(scale.caption, Weight::Regular, Role::TextLo),
        ),
    ]);
    let mut head = view::row(Key::named("sid-phone-head")).width(width);
    head.style.justify_content = JustifyContent::SPACE_BETWEEN;
    let head = head.children([
        view::col(Key::named("sid-phone-names"))
            .gap(cx.theme.spacing.xs)
            .children([
                view::text(
                    Key::named("sid-phone-name"),
                    name,
                    text(scale.row_title, Weight::Semibold, Role::TextHi),
                ),
                status,
            ]),
        icon_button(close_key(), "x", Label::new(copy::PH_CLOSE), true, cx),
    ]);
    let media = device.filter(|d| has_media(d));
    let title = media
        .map(|d| d.media_title.as_str())
        .filter(|t| !t.is_empty())
        .unwrap_or(copy::PH_NOTHING);
    let artist = media.map_or("", |d| d.media_artist.as_str());
    let share = media.map_or(0.0, progress);
    let track_width = (width - ARTWORK - 3.0 * cx.theme.spacing.lg).max(0.0);
    let on = connected && media.is_some();
    let playing = media.is_some_and(|d| d.media_playing);
    let mut transport = view::row(Key::named("sid-phone-transport")).gap(cx.theme.spacing.sm);
    transport.style.justify_content = JustifyContent::CENTER;
    let transport = transport.children([
        icon_button(
            previous_key(),
            "media-skip-back",
            Label::new(copy::PH_PREVIOUS),
            on && media.is_some_and(|d| d.media_can_previous),
            cx,
        ),
        icon_button(
            play_key(),
            if playing { "media-pause" } else { "media-play" },
            Label::new(if playing {
                copy::PH_PAUSE
            } else {
                copy::PH_PLAY
            }),
            on && media.is_some_and(|d| d.media_can_pause),
            cx,
        ),
        icon_button(
            next_key(),
            "media-skip-forward",
            Label::new(copy::PH_NEXT),
            on && media.is_some_and(|d| d.media_can_next),
            cx,
        ),
    ]);
    let artwork = view::col(Key::named("sid-phone-art"))
        .size(ARTWORK, ARTWORK)
        .radius(cx.theme.radius_md)
        .fill(Role::MediaArtworkMid)
        .child(view::icon(Key::named("sid-phone-art-icon"), "music", 34.0).tint(Role::TextHi));
    let info = view::col(Key::named("sid-phone-info"))
        .width(track_width)
        .gap(cx.theme.spacing.sm)
        .children([
            view::text(
                Key::named("sid-phone-title"),
                title,
                text(scale.row_title, Weight::Semibold, Role::TextHi),
            ),
            view::text(
                Key::named("sid-phone-artist"),
                artist,
                text(scale.caption, Weight::Regular, Role::TextLo),
            ),
            view::row(Key::named("sid-phone-track"))
                .size(track_width, BAR)
                .radius(radius::PILL)
                .fill(Role::MediaProgressTrack)
                .child(
                    view::row(Key::named("sid-phone-played"))
                        .size(track_width * share, BAR)
                        .radius(radius::PILL)
                        .fill(Role::MediaProgress),
                ),
            transport,
        ]);
    let mut plate = view::row(Key::named("sid-phone-plate"))
        .size(width, PLATE_HEIGHT)
        .fill(Role::Card)
        .radius(cx.theme.radius_md)
        .gap(cx.theme.spacing.lg)
        .padding(cx.theme.spacing.md);
    plate.style.align_items = AlignItems::CENTER;
    let plate = plate.children([artwork, info]);
    let mut foot = view::row(Key::named("sid-phone-foot")).width(width);
    foot.style.justify_content = JustifyContent::SPACE_BETWEEN;
    let foot = foot.children([
        button(ring_key(), copy::PH_RING, ButtonKind::Normal, connected, cx),
        button(done_key(), copy::PH_CLOSE, ButtonKind::Main, true, cx),
    ]);
    let body = view::col(Key::named("sid-phone"))
        .size(width, height)
        .gap(cx.theme.spacing.lg)
        .children([head, plate, foot]);
    modal::sized(size, body)
}
