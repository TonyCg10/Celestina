//! The recording capsule as a view, and the bar piece that draws it in the
//! bar's own recording zone (`crate::bar::view::RECORDING_ZONE`). The piece
//! is not in the pieces table: the layout of `shell.json` cannot place it,
//! and the bar draws it whenever Selenita records.
//!
//! Left to right: the dot and the time (a click raises Selenita), pause or
//! resume, stop and save, and discard, whose bin takes the danger fill while
//! a first press keeps it armed. While stopping, the capsule is the spinner
//! alone. Every button is an icon with a label (the icon labels design's
//! timing, drawn by the bar under the capsule).

use crate::bar::{PART_GAP, PIECE_GAP};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, View};

use super::{clock, Button, Phase};
use crate::{
    copy,
    island::view::{centred, text_style},
    pieces::{conn_glyph, BarCx, Face, PageEntry, Piece, PieceAction, PieceId, PieceInput},
};

/// The id the capsule's piece answers to; no layout can name it.
pub const PIECE_ID: &str = "recording";
/// The dot's diameter, logical px. Token candidate.
const DOT: f32 = 8.0;
/// The dot's opacity at the low of its pulse.
const DOT_LOW: f32 = 0.35;
/// The glyphs' size, logical px.
const GLYPH: f32 = 16.0;

/// What one bar's capsule shows: the phase, the time recorded, whether
/// discard is armed and the spinner's angle while stopping.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CapsuleFace {
    pub phase: Phase,
    pub elapsed: u32,
    pub armed: bool,
    pub spin: f32,
}

/// The key of the capsule's node for `button`.
#[must_use]
pub fn key(button: Button) -> Key {
    Key::named(match button {
        Button::Time => "recording-time",
        Button::PauseResume => "recording-pause",
        Button::Stop => "recording-stop",
        Button::Discard => "recording-discard",
    })
}

/// The button whose node `key` is.
#[must_use]
pub fn button_of(key: Key) -> Option<Button> {
    [
        Button::Time,
        Button::PauseResume,
        Button::Stop,
        Button::Discard,
    ]
    .into_iter()
    .find(|&b| self::key(b) == key)
}

fn spinner_key() -> Key {
    Key::named("recording-spinner")
}

/// The row of the capsule's buttons for `face`, or the spinner while stopping.
#[must_use]
pub fn capsule(face: &CapsuleFace, cx: &BarCx<'_>) -> View {
    let theme = cx.theme;
    let row = centred(view::row(Key::named("recording-row"))).gap(PART_GAP);
    if face.phase == Phase::Stopping {
        let spinner = view::icon(spinner_key(), "loader-circle", GLYPH)
            .tint(Role::TextHi)
            .rotate(face.spin)
            .at_once();
        return row.child(
            conn_glyph::tap(theme, Key::named("recording-stopping"), [spinner])
                .width(conn_glyph::LONE_W)
                .hover_only()
                .label(copy::RECORDING_STOPPING),
        );
    }
    let paused = face.phase == Phase::Paused;
    // The dot pulses with the clock: full on even seconds, low on odd ones,
    // and still and grey while paused.
    let (dot_role, dot_opacity) = if paused {
        (Role::TextLo, 1.0)
    } else if face.elapsed.is_multiple_of(2) {
        (Role::Danger, 1.0)
    } else {
        (Role::Danger, DOT_LOW)
    };
    let dot = view::row(Key::named("recording-dot"))
        .size(DOT, DOT)
        .radius(DOT / 2.0)
        .fill(dot_role)
        .opacity(dot_opacity);
    let time = view::text(
        Key::named("recording-time-text"),
        &clock(face.elapsed),
        text_style(
            theme.type_scale.body,
            Weight::Regular,
            true,
            if paused { Role::TextLo } else { Role::TextHi },
        ),
    );
    let time = conn_glyph::tap(theme, key(Button::Time), [dot, time])
        .padding_xy(PIECE_GAP, conn_glyph::HIT_PAD)
        .label(copy::RECORDING_RAISE);
    let glyph = |button: Button, icon: &'static str, role: Role, label: &'static str| {
        let mut node = conn_glyph::tap(
            theme,
            key(button),
            [view::icon(
                Key::named(match button {
                    Button::PauseResume => "recording-pause-icon",
                    Button::Stop => "recording-stop-icon",
                    _ => "recording-discard-icon",
                }),
                icon,
                GLYPH,
            )
            .tint(role)],
        )
        .width(conn_glyph::LONE_W)
        .label(label);
        node.style.justify_content = taffy::JustifyContent::CENTER;
        node
    };
    let pause = if paused {
        glyph(
            Button::PauseResume,
            "media-play",
            Role::TextHi,
            copy::RECORDING_RESUME,
        )
    } else {
        glyph(
            Button::PauseResume,
            "media-pause",
            Role::TextHi,
            copy::RECORDING_PAUSE,
        )
    };
    let stop = glyph(
        Button::Stop,
        "circle-stop",
        Role::TextHi,
        copy::RECORDING_STOP,
    );
    let discard = if face.armed {
        glyph(
            Button::Discard,
            "user-trash",
            Role::DangerInk,
            copy::RECORDING_DISCARD_ARMED,
        )
        .fill(Role::Danger)
    } else {
        glyph(
            Button::Discard,
            "user-trash",
            Role::Danger,
            copy::RECORDING_DISCARD,
        )
    };
    row.children([time, pause, stop, discard])
}

/// The capsule's piece: it reads [`BarCx::recording`] and answers with
/// [`PieceAction::Recording`].
#[derive(Clone, Copy, Debug)]
pub struct RecordingPiece;

impl Piece for RecordingPiece {
    fn id(&self) -> PieceId {
        PieceId::recording()
    }

    fn name(&self) -> &'static str {
        copy::PIECE_RECORDING
    }

    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        cx.recording.map(|face| capsule(&face, cx))
    }

    fn page(&self) -> Option<PageEntry> {
        None
    }

    fn face(&self, _cx: &BarCx<'_>) -> Option<Face> {
        None
    }

    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        if input.gesture != crate::pieces::Gesture::Primary {
            return PieceAction::None;
        }
        button_of(input.key).map_or(PieceAction::None, PieceAction::Recording)
    }
}
