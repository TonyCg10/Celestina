//! The recording line's view: the record button, the clock or the note, the
//! sound switch; the last recording's line; and the top bar's state while a
//! recording runs or is paused.

use std::time::Duration;

use celestina_app::{
    controls::{tool_button, tool_switch, Label},
    Glide, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key};
use taffy::{AlignItems, LengthPercentageAuto};

use super::{clock, open_last_key, record_key, sound_key, Note, Recording};
use crate::{app, capture::view::divider, copy, round::neutral_round};

/// The record button's dot and square, and the top bar's dot. Token
/// candidates: the preview's 12 px mark and 8 px dot; no token names them.
const MARK: f32 = 12.0;
const SQUARE_RADIUS: f32 = 2.0;
/// The mark turns from dot to square over this long.
const MARK_GLIDE: Duration = Duration::from_millis(200);
const DOT: f32 = 8.0;
/// The top bar's dot on the odd seconds: it pulses once a second. Token
/// candidate, as the shell capsule's.
const DOT_DIM: f32 = 0.35;

const SOUND_ON_ICON: &str = "media-volume";
const SOUND_OFF_ICON: &str = "media-volume-muted";
const FILM_ICON: &str = "film";
const OPEN_ICON: &str = "image";

/// The recording part of the tool card, after the capture lines: the
/// recording line and, once a recording was published, the last one's line,
/// each after a divider.
pub fn lines(recording: &Recording, cx: &ViewCx<'_>) -> Vec<View> {
    let mut lines = vec![
        divider("selenita-divider-record"),
        record_line(recording, cx),
    ];
    if recording.last().is_some() {
        lines.push(divider("selenita-divider-last"));
        lines.push(last_line(recording, cx));
    }
    lines
}

fn record_line(recording: &Recording, cx: &ViewCx<'_>) -> View {
    let mut line = view::row(Key::named("selenita-record-line"))
        .gap(cx.theme.spacing.md)
        .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.sm)
        .child(record_button(recording, cx));
    if let Some(note) = recording.note() {
        line = line.child(note_view(&note, cx));
    }
    line = line.child(sound(recording, cx));
    line.style.align_items = AlignItems::CENTER;
    line
}

/// The round record button: a red dot at rest, a red square while a
/// recording runs or is paused.
fn record_button(recording: &Recording, cx: &ViewCx<'_>) -> View {
    let stops = recording.stops();
    let mark_key = Key::named("selenita-record-mark");
    let radius = cx.glide(
        mark_key,
        0,
        if stops { SQUARE_RADIUS } else { MARK / 2.0 },
        Glide::standard(MARK_GLIDE),
    );
    let mark = view::draw(
        mark_key,
        vec![DrawPart {
            shape: DrawShape::Plate { radius },
            ink: Ink::of(Role::Danger),
        }],
    )
    .size(MARK, MARK);
    let label = Label::new(if stops { copy::STOP } else { copy::RECORD })
        .key(copy::KEY_RECORD)
        .off_because(copy::CANNOT_RECORD);
    neutral_round(record_key(), mark, &label, recording.can_toggle(), cx)
}

fn note_view(note: &Note, cx: &ViewCx<'_>) -> View {
    let (text, role, tabular) = match note {
        Note::Clock(seconds) => (clock(*seconds), Role::TextHi, true),
        Note::Paused(seconds) => (copy::paused(&clock(*seconds)), Role::TextHi, true),
        Note::Portal => (copy::PORTAL_WAIT.to_owned(), Role::TextLo, false),
        Note::Finishing => (copy::FINISHING.to_owned(), Role::TextLo, false),
        Note::Missing(element) => (copy::missing(element), Role::TextLo, false),
    };
    let note = view::text(
        Key::named("selenita-record-note"),
        &text,
        TextStyle {
            size: cx.theme.type_scale.body,
            weight: Weight::Regular,
            tabular,
            role,
        },
    );
    // A clock is one short word; the other notes are sentences.
    if tabular {
        note
    } else {
        note.wrap().min_width(0.0)
    }
}

/// The sound switch, kept at the line's right end; fixed while a recording
/// is under way.
fn sound(recording: &Recording, cx: &ViewCx<'_>) -> View {
    let on = recording.audio();
    let label = Label::new(copy::SOUND).off_because(copy::SOUND_FIXED);
    let mut switch = tool_switch(
        sound_key(),
        if on { SOUND_ON_ICON } else { SOUND_OFF_ICON },
        label,
        on,
        !recording.sound_is_fixed(),
        cx,
    );
    switch.style.margin.left = LengthPercentageAuto::auto();
    switch
}

/// The last recording: the film glyph, its name and open in Fluorita.
fn last_line(recording: &Recording, cx: &ViewCx<'_>) -> View {
    let name = recording
        .last()
        .and_then(|entry| entry.path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut open = tool_button(
        open_last_key(),
        OPEN_ICON,
        Label::new(copy::OPEN_IN_FLUORITA),
        true,
        true,
        cx,
    );
    open.style.margin.left = LengthPercentageAuto::auto();
    let open = open.shrink(0.0);
    let mut line = view::row(Key::named("selenita-last-recording"))
        .gap(cx.theme.spacing.sm)
        .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.xs)
        .label(copy::last_recording(&name))
        .child(
            view::icon(
                Key::named("selenita-last-recording-icon"),
                FILM_ICON,
                icon::SM,
            )
            .tint(Role::TextLo),
        )
        .child(
            view::text(
                Key::named("selenita-last-recording-name"),
                &name,
                TextStyle {
                    size: cx.theme.type_scale.row_secondary,
                    weight: Weight::Regular,
                    tabular: false,
                    role: Role::TextHi,
                },
            )
            .elide_middle()
            .min_width(0.0),
        )
        .child(open);
    line.style.align_items = AlignItems::CENTER;
    line
}

/// The top bar's status while a recording runs (the pulsing dot and the
/// time) or is paused (the still dot, the time and «en pausa»); nothing
/// otherwise.
pub fn status(recording: &Recording, theme: &Theme) -> Option<View> {
    let (text, opacity) = match recording.note()? {
        Note::Clock(seconds) => (
            clock(seconds),
            if seconds.is_multiple_of(2) {
                1.0
            } else {
                DOT_DIM
            },
        ),
        Note::Paused(seconds) => (copy::paused(&clock(seconds)), 1.0),
        _ => return None,
    };
    let dot = view::draw(
        Key::named("selenita-status-recording-dot"),
        vec![DrawPart {
            shape: DrawShape::Plate { radius: DOT / 2.0 },
            ink: Ink::of(Role::Danger),
        }],
    )
    .size(DOT, DOT)
    .opacity(opacity);
    let mut status = view::row(Key::named("selenita-status-recording"))
        .gap(theme.spacing.xs)
        .child(dot)
        .child(app::status_text(theme, &text));
    status.style.align_items = AlignItems::CENTER;
    Some(status)
}
