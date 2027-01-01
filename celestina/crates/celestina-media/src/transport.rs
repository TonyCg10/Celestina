//! The transport of films and tracks (T1): play and pause, the seek bar with
//! its buffered span, pending mark and time bubble, the volume and the
//! buttons for a frame and the streams.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_paint::{Rect, Role, TextStyle, Weight};
use celestina_tokens::generated::{border, icon, radius, type_scale};
use celestina_ui::{
    view, CursorShape, DrawPart, DrawShape, Ink, Key, PointerButton, PointerPhase, PointerSpec,
    UiEvent, View,
};
use taffy::{AlignItems, JustifyContent};

use crate::{
    media_cell::{duration_text, part},
    media_chrome::media_button,
};

/// The capsule's widest and its distance from the stage's sides, and its
/// height. Token candidates.
const MAX_WIDTH: f32 = 680.0;
const SIDE_MARGIN: f32 = 16.0;
pub const HEIGHT: f32 = 52.0;
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const PLAY: f32 = 40.0;
const TIME: f32 = 48.0;
const BUTTON: f32 = 32.0;
const VOLUME: f32 = 72.0;
/// The bars' hit height; the track sits at its middle.
const BAR_HEIGHT: f32 = 24.0;
const TRACK: f32 = 4.0;
const TRACK_HOT: f32 = 6.0;
const KNOB: f32 = 14.0;
/// The mark of a seek the engine has not confirmed yet.
const MARK: (f32, f32) = (2.0, 12.0);
/// The share of white the buffered span shows.
const BUFFERED_ALPHA: f32 = 0.18;
const BUBBLE: (f32, f32) = (52.0, 24.0);
const BUBBLE_RISE: f32 = 6.0;
/// Seek and volume steps, as the Qt player's.
pub const SEEK_STEP: Duration = Duration::from_secs(5);
pub const VOLUME_STEP: f32 = 0.05;

/// What the transport shows. The app owns it and rebuilds it each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransportModel {
    pub position: Duration,
    pub duration: Duration,
    /// How far the file is readable, when the engine says.
    pub buffered: Option<Duration>,
    /// A seek asked and not confirmed: the bar shows it, with a mark, until
    /// the app clears it.
    pub pending_seek: Option<Duration>,
    pub playing: bool,
    pub volume: f32,
    pub muted: bool,
    /// Films: the button that saves the current frame.
    pub frame_button: bool,
    /// The streams menu is open (the stage keeps the chrome shown).
    pub streams_open: bool,
    /// The pointer over the seek bar, in its own px, from
    /// [`seek_hover`]: the time bubble and the thick track.
    pub hover: Option<f32>,
}

/// What the transport asks of the app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransportEvent {
    PlayPause,
    Seek(Duration),
    Volume(f32),
    Mute,
    Frame,
    Streams,
}

/// The names the buttons carry for hover and focus; the app's words.
#[derive(Clone, Copy, Debug)]
pub struct TransportLabels<'a> {
    pub play: &'a str,
    pub pause: &'a str,
    pub mute: &'a str,
    pub unmute: &'a str,
    pub frame: &'a str,
    pub streams: &'a str,
}

/// The capsule's width on a stage `width` px wide.
pub fn transport_width(width: f32) -> f32 {
    (width - 2.0 * SIDE_MARGIN).clamp(0.0, MAX_WIDTH)
}

fn seek_width(width: f32, frame_button: bool) -> f32 {
    let buttons = if frame_button { 2.0 } else { 1.0 };
    let items = 5.0 + buttons + 1.0;
    let fixed = PLAY + 2.0 * TIME + BUTTON + VOLUME + buttons * BUTTON;
    (transport_width(width) - 2.0 * PAD - fixed - GAP * (items - 1.0)).max(0.0)
}

pub fn play_key(key: Key) -> Key {
    part(key, "play")
}
pub fn seek_key(key: Key) -> Key {
    part(key, "seek")
}
pub fn mute_key(key: Key) -> Key {
    part(key, "mute")
}
pub fn volume_key(key: Key) -> Key {
    part(key, "volume")
}
pub fn frame_key(key: Key) -> Key {
    part(key, "frame")
}
pub fn streams_key(key: Key) -> Key {
    part(key, "streams")
}

fn caption(role: Role) -> TextStyle {
    TextStyle {
        size: type_scale::CAPTION,
        weight: Weight::Regular,
        tabular: true,
        role,
    }
}

fn share(part: Duration, whole: Duration) -> f32 {
    if whole.is_zero() {
        0.0
    } else {
        (part.as_secs_f32() / whole.as_secs_f32()).clamp(0.0, 1.0)
    }
}

/// The transport keyed `key` on a stage `width` px wide.
pub fn transport(
    key: Key,
    model: &TransportModel,
    width: f32,
    labels: &TransportLabels<'_>,
) -> View {
    let shown = model.pending_seek.unwrap_or(model.position);
    let seek_w = seek_width(width, model.frame_button);
    let (play_icon, play_label) = if model.playing {
        ("media-pause-fill", labels.pause)
    } else {
        ("media-play-fill", labels.play)
    };
    let mut play = view::row(play_key(key))
        .size(PLAY, PLAY)
        .fill(Role::TextHi)
        .radius(PLAY / 2.0)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
        .label(play_label.to_owned())
        .child(view::icon(part(key, "play-icon"), play_icon, icon::MD).tint(Role::Canvas));
    play.style.align_items = AlignItems::CENTER;
    play.style.justify_content = JustifyContent::CENTER;

    let (sound, sound_label) = if model.muted {
        ("media-volume-muted", labels.unmute)
    } else {
        ("media-volume", labels.mute)
    };
    let mut capsule = view::row(key)
        .liquid()
        .radius(radius::PILL)
        .size(transport_width(width), HEIGHT)
        .padding_xy(PAD, 0.0)
        .gap(GAP)
        .child(play)
        .child(time_text(part(key, "elapsed"), shown, Role::MediaScrimInk))
        .child(seek_bar(key, model, seek_w))
        .child(time_text(
            part(key, "total"),
            model.duration,
            Role::MediaScrimInk,
        ))
        .child(media_button(
            mute_key(key),
            sound,
            sound_label.to_owned(),
            false,
        ))
        .child(volume_bar(key, model));
    if model.frame_button {
        capsule = capsule.child(media_button(
            frame_key(key),
            "file-image",
            labels.frame.to_owned(),
            false,
        ));
    }
    capsule = capsule.child(media_button(
        streams_key(key),
        "settings",
        labels.streams.to_owned(),
        model.streams_open,
    ));
    capsule.style.align_items = AlignItems::CENTER;
    capsule
}

fn time_text(key: Key, time: Duration, role: Role) -> View {
    view::text(key, &duration_text(time), caption(role)).width(TIME)
}

fn span(x: f32, w: f32, h: f32, radius: f32, ink: Ink) -> DrawPart {
    DrawPart {
        shape: DrawShape::Fill {
            rect: Rect {
                x,
                y: (BAR_HEIGHT - h) / 2.0,
                w,
                h,
            },
            radius,
        },
        ink,
    }
}

fn seek_bar(key: Key, model: &TransportModel, width: f32) -> View {
    let hot = model.hover.is_some();
    let h = if hot { TRACK_HOT } else { TRACK };
    let at = |t: Duration| width * share(t, model.duration);
    let shown = model.pending_seek.unwrap_or(model.position);
    // The scrim under the track keeps played apart from unplayed on glass.
    let mut parts = vec![
        span(0.0, width, h, h / 2.0, Ink::of(Role::MediaScrim)),
        span(0.0, width, h, h / 2.0, Ink::of(Role::MediaProgressTrack)),
    ];
    if let Some(buffered) = model.buffered {
        parts.push(span(
            0.0,
            at(buffered),
            h,
            h / 2.0,
            Ink::of(Role::MediaScrimInk).alpha(BUFFERED_ALPHA),
        ));
    }
    parts.push(span(
        0.0,
        at(shown),
        h,
        h / 2.0,
        Ink::of(Role::MediaProgress),
    ));
    if model.pending_seek.is_some() {
        parts.push(span(
            at(shown) - MARK.0 / 2.0,
            MARK.0,
            MARK.1,
            MARK.0 / 2.0,
            Ink::of(Role::AccentLink),
        ));
    }
    if hot {
        parts.push(DrawPart {
            shape: DrawShape::Fill {
                rect: Rect {
                    x: at(shown) - KNOB / 2.0,
                    y: (BAR_HEIGHT - KNOB) / 2.0,
                    w: KNOB,
                    h: KNOB,
                },
                radius: KNOB / 2.0,
            },
            ink: Ink::of(Role::MediaScrimInk),
        });
    }
    let mut area = view::pointer_area(
        seek_key(key),
        PointerSpec {
            cursor: CursorShape::Pointer,
            ..PointerSpec::default()
        },
    )
    .size(width, BAR_HEIGHT)
    .child(
        view::draw(part(key, "seek-draw"), parts)
            .size(width, BAR_HEIGHT)
            .absolute(0.0, 0.0),
    );
    if let Some(x) = model.hover {
        area = area.child(bubble(key, model.duration, width, x));
    }
    area
}

fn bubble(key: Key, duration: Duration, width: f32, x: f32) -> View {
    let time = duration.mul_f32(if width > 0.0 {
        (x / width).clamp(0.0, 1.0)
    } else {
        0.0
    });
    let left = (x - BUBBLE.0 / 2.0).clamp(0.0, (width - BUBBLE.0).max(0.0));
    let mut bubble = view::row(part(key, "bubble"))
        .size(BUBBLE.0, BUBBLE.1)
        .fill(Role::MediaScrim)
        .radius(radius::PILL)
        .absolute(left, -(BUBBLE.1 + BUBBLE_RISE))
        .child(view::text(
            part(key, "bubble-text"),
            &duration_text(time),
            caption(Role::MediaScrimInk),
        ));
    bubble.style.align_items = AlignItems::CENTER;
    bubble.style.justify_content = JustifyContent::CENTER;
    bubble
}

fn volume_bar(key: Key, model: &TransportModel) -> View {
    let level = if model.muted || !model.volume.is_finite() {
        0.0
    } else {
        model.volume.clamp(0.0, 1.0)
    };
    view::pointer_area(
        volume_key(key),
        PointerSpec {
            cursor: CursorShape::Pointer,
            ..PointerSpec::default()
        },
    )
    .size(VOLUME, BAR_HEIGHT)
    .child(
        view::draw(
            part(key, "volume-draw"),
            vec![
                span(0.0, VOLUME, TRACK, TRACK / 2.0, Ink::of(Role::MediaScrim)),
                span(
                    0.0,
                    VOLUME,
                    TRACK,
                    TRACK / 2.0,
                    Ink::of(Role::MediaProgressTrack),
                ),
                span(
                    0.0,
                    VOLUME * level,
                    TRACK,
                    TRACK / 2.0,
                    Ink::of(Role::MediaScrimInk),
                ),
            ],
        )
        .size(VOLUME, BAR_HEIGHT)
        .absolute(0.0, 0.0),
    )
}

/// What `ev` means for the transport keyed `key`, on a stage `width` px wide.
/// A seek reports on the release of a click, a volume on the press and while
/// it drags.
pub fn transport_event(
    key: Key,
    ev: &UiEvent,
    model: &TransportModel,
    width: f32,
) -> Option<TransportEvent> {
    match ev {
        UiEvent::Click(k) | UiEvent::Activate(k) => {
            if *k == play_key(key) {
                Some(TransportEvent::PlayPause)
            } else if *k == mute_key(key) {
                Some(TransportEvent::Mute)
            } else if *k == frame_key(key) && model.frame_button {
                Some(TransportEvent::Frame)
            } else if *k == streams_key(key) {
                Some(TransportEvent::Streams)
            } else {
                None
            }
        }
        UiEvent::Pointer(k, p) if *k == seek_key(key) => {
            let released =
                p.phase == PointerPhase::Release && p.button == Some(PointerButton::Left);
            let seek_w = seek_width(width, model.frame_button);
            (released && seek_w > 0.0 && !model.duration.is_zero()).then(|| {
                let at = (p.pos.0 / seek_w).clamp(0.0, 1.0);
                TransportEvent::Seek(model.duration.mul_f32(at))
            })
        }
        UiEvent::Pointer(k, p) if *k == volume_key(key) => {
            let held = matches!(p.phase, PointerPhase::Press | PointerPhase::Drag)
                && p.button == Some(PointerButton::Left);
            held.then(|| TransportEvent::Volume((p.pos.0 / VOLUME).clamp(0.0, 1.0)))
        }
        _ => None,
    }
}

/// Where the pointer is over the seek bar after `ev`: `Some(Some(x))` while
/// it is on it, `Some(None)` once it leaves; `None` for other events. The app
/// keeps it in [`TransportModel::hover`].
pub fn seek_hover(key: Key, ev: &UiEvent) -> Option<Option<f32>> {
    let UiEvent::Pointer(k, p) = ev else {
        return None;
    };
    if *k != seek_key(key) {
        return None;
    }
    match p.phase {
        PointerPhase::Enter | PointerPhase::Move | PointerPhase::Drag => Some(Some(p.pos.0)),
        PointerPhase::Leave => Some(None),
        _ => None,
    }
}
