//! The Audio page as the approved preview draws it: a card per group (output,
//! input, applications, profile), a row with the select, a row with the
//! slider and its percentage, and one row per application.

use celestina_app::{
    controls::{row, select, slider, slider_mute_key, SliderGlyph, SliderSpec},
    Key, View, ViewCx,
};
use celestina_paint::Role;
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::view;
use cuprita_core::{
    error::AudioError,
    model::{AudioStream, EndpointKind},
    volume::percent,
};
use taffy::{Dimension, JustifyContent, Position};

use super::{endpoint_label, profile_key, retry_key, select_key, State};
use crate::{
    cards::{divider, failure_card, hash_of, line, plain_row, section, text_style, title_style},
    copy,
};

/// The slider's range in percent (the domain's `VOLUME_MAX`, 1.5, as the
/// person reads it) and the mark at 100 %.
const MAX_PERCENT: u8 = 150;
const MARK_PERCENT: u8 = 100;

/// The room the percentage takes, right-aligned (the preview's 42 px). Token
/// candidate: none names it.
const PERCENT_WIDTH: f32 = 42.0;
/// The share of an application row its name takes (the preview's 30 %).
const NAME_SHARE: f32 = 0.3;

/// A volume control of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// The default output.
    Sink,
    /// The default input.
    Source,
    /// One application.
    Stream(u32),
}

impl Slot {
    /// The key of the slider.
    pub fn key(self) -> Key {
        match self {
            Slot::Sink => Key::named("cuprita-audio-sink-volume"),
            Slot::Source => Key::named("cuprita-audio-source-volume"),
            Slot::Stream(id) => Key::indexed("cuprita-audio-stream-volume", u64::from(id)),
        }
    }

    /// The key of the glyph inside the slider, which mutes.
    pub fn mute_key(self) -> Key {
        slider_mute_key(&self.key())
    }
}

/// The percentage beside a slider, right-aligned in its own room.
fn percent_box(key: Key, volume: f32, cx: &ViewCx<'_>) -> View {
    let mut node = view::row(key).width(PERCENT_WIDTH);
    node.style.justify_content = JustifyContent::FLEX_END;
    node.style.flex_shrink = 0.0;
    node.child(view::text(
        Key::indexed("cuprita-audio-percent-text", hash_of(key)),
        &copy::percent_label(percent(volume)),
        text_style(cx.theme.type_scale.row_secondary, Role::TextLo, true),
    ))
}

fn volume_slider(
    slot: Slot,
    glyph: SliderGlyph,
    volume: f32,
    muted: bool,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    let spec = SliderSpec {
        level: percent(volume).min(MAX_PERCENT),
        max: MAX_PERCENT,
        mark: Some(MARK_PERCENT),
        glyph: Some(glyph),
        muted: Some(muted),
    };
    slider(slot.key(), &spec, enabled, cx)
}

/// The output or the input: the default device and its volume.
fn endpoint_section(state: &State, kind: EndpointKind, index: u64, cx: &ViewCx<'_>) -> View {
    let (title, slot, glyph) = match kind {
        EndpointKind::Sink => (copy::OUTPUT, Slot::Sink, SliderGlyph::Volume),
        EndpointKind::Source => (copy::INPUT, Slot::Source, SliderGlyph::Microphone),
    };
    let tag = index * 10;
    let all = state.endpoints(kind);
    let current = all.iter().find(|e| e.default);
    let name = current.map_or_else(|| copy::NONE.to_owned(), endpoint_label);
    let (volume, muted) = current.map_or((0.0, false), |e| (e.volume, e.muted));
    let device = plain_row(
        Key::indexed("cuprita-audio-device-row", tag),
        false,
        vec![
            view::text(
                Key::indexed("cuprita-audio-device-title", tag),
                copy::DEFAULT_DEVICE,
                title_style(cx),
            )
            .grow(),
            select(select_key(kind), &name, !all.is_empty(), cx),
        ],
        cx,
    );
    let level = plain_row(
        Key::indexed("cuprita-audio-level-row", tag),
        true,
        vec![
            volume_slider(slot, glyph, volume, muted, current.is_some(), cx),
            percent_box(Key::indexed("cuprita-audio-percent", tag), volume, cx),
        ],
        cx,
    );
    section(index, title, vec![device, level], cx)
}

/// What an application's freedesktop icon name stands for in the suite's
/// icon set: a few families, `app-window` for the rest.
fn stream_icon(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["browser", "firefox", "chrom", "zen", "brave", "epiphany"]) {
        "globe"
    } else if has(&["video", "vlc", "mpv", "totem", "movie"]) {
        "video"
    } else if has(&["audio", "music", "spotify", "player", "rhythm", "mpd"]) {
        "music"
    } else if has(&["terminal", "console"]) {
        "terminal"
    } else {
        "app-window"
    }
}

fn stream_row(stream: &AudioStream, separated: bool, cx: &ViewCx<'_>) -> View {
    let id = u64::from(stream.id);
    let key = Key::indexed("cuprita-audio-stream", id);
    let mut name = view::text(
        Key::indexed("cuprita-audio-stream-name", id),
        &stream.app_name,
        title_style(cx),
    );
    name.style.size.width = Dimension::percent(NAME_SHARE);
    name.style.flex_shrink = 0.0;
    let mut node = row(
        key,
        vec![
            view::icon(
                Key::indexed("cuprita-audio-stream-icon", id),
                stream_icon(&stream.app_icon),
                icon::MD,
            )
            .tint(Role::TextHi),
            name,
            volume_slider(
                Slot::Stream(stream.id),
                SliderGlyph::Volume,
                stream.volume,
                stream.muted,
                true,
                cx,
            ),
            percent_box(
                Key::indexed("cuprita-audio-stream-percent", id),
                stream.volume,
                cx,
            ),
        ],
        true,
        cx,
    );
    if separated {
        node.style.position = Position::Relative;
        node = node.child(divider(key));
    }
    node
}

fn streams_section(state: &State, cx: &ViewCx<'_>) -> View {
    let streams = state.streams();
    let rows = if streams.is_empty() {
        vec![line(
            Key::named("cuprita-audio-no-streams"),
            false,
            copy::NO_STREAMS,
            cx,
        )]
    } else {
        streams
            .iter()
            .enumerate()
            .map(|(i, s)| stream_row(s, i > 0, cx))
            .collect()
    };
    section(2, copy::APPLICATIONS, rows, cx)
}

fn profile_section(state: &State, cx: &ViewCx<'_>) -> Option<View> {
    let groups = state.profile_groups();
    if groups.is_empty() {
        return None;
    }
    let rows = groups
        .iter()
        .enumerate()
        .map(|(i, (card_id, profiles))| {
            let active = profiles
                .iter()
                .find(|p| p.active)
                .map_or_else(|| copy::NONE.to_owned(), |p| p.description.clone());
            plain_row(
                Key::indexed("cuprita-audio-profile-row", i as u64),
                i > 0,
                vec![
                    view::text(
                        Key::indexed("cuprita-audio-profile-title", i as u64),
                        copy::CARD_PROFILE,
                        title_style(cx),
                    )
                    .grow(),
                    select(profile_key(*card_id), &active, true, cx),
                ],
                cx,
            )
        })
        .collect();
    Some(section(3, copy::PROFILE, rows, cx))
}

/// The page while nothing has been read: each card says so.
fn loading_page(cx: &ViewCx<'_>) -> Vec<View> {
    [(0, copy::OUTPUT), (1, copy::INPUT), (2, copy::APPLICATIONS)]
        .into_iter()
        .map(|(index, title)| {
            section(
                index,
                title,
                vec![line(
                    Key::indexed("cuprita-audio-loading", index),
                    true,
                    copy::READING_AUDIO,
                    cx,
                )],
                cx,
            )
        })
        .collect()
}

/// The page when the service cannot be reached: what it is, and a button to
/// try again.
fn error_page(error: &AudioError, cx: &ViewCx<'_>) -> Vec<View> {
    let (title, detail) = copy::audio_failure(error);
    vec![failure_card(
        &title,
        &detail,
        copy::AUDIO,
        (retry_key(), copy::RETRY),
        cx,
    )]
}

/// The whole page for `state`.
pub fn page(state: &State, cx: &ViewCx<'_>) -> View {
    let sections = if let Some(error) = state.error() {
        error_page(error, cx)
    } else if state.loading() {
        loading_page(cx)
    } else {
        let mut sections = vec![
            endpoint_section(state, EndpointKind::Sink, 0, cx),
            endpoint_section(state, EndpointKind::Source, 1, cx),
            streams_section(state, cx),
        ];
        sections.extend(profile_section(state, cx));
        sections
    };
    view::col(Key::named("cuprita-audio"))
        .gap(spacing::CARD_GAP)
        .children(sections)
}
