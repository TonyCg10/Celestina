//! The stream menu: audio tracks, subtitles, what happens at the end and the
//! speed, as sections of rows a menu shows, and what a picked row asks for.

use celestina_app::{MenuItem, MenuItemKind};
use fluorita_core::{Continuation, PlaybackRequest, Speed, Stream, StreamKind};

use crate::copy;

/// What the menu is built from: the streams the engine confirmed and what is
/// chosen now.
pub struct Offer<'a> {
    pub streams: &'a [Stream],
    pub audio: Option<i64>,
    pub subtitle: Option<i64>,
    /// A film or a track: it has an end and a speed.
    pub timed: bool,
    pub continuation: Continuation,
    pub speed: f64,
}

/// What a row does once picked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Audio(i64),
    Subtitles(Option<i64>),
    Continuation(Continuation),
    Speed(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub current: bool,
    pub pick: Pick,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub title: &'static str,
    pub rows: Vec<Row>,
}

/// The sections of `offer`, in the menu's order: audio when there is more
/// than one track, subtitles when there is any, then the end and the speed
/// of a timed item.
pub fn sections(offer: &Offer<'_>) -> Vec<Section> {
    let mut out = Vec::new();
    let of = |kind: StreamKind| offer.streams.iter().filter(move |s| s.kind == kind);
    if of(StreamKind::Audio).count() > 1 {
        out.push(Section {
            title: copy::STREAMS_AUDIO,
            rows: of(StreamKind::Audio)
                .enumerate()
                .map(|(i, stream)| Row {
                    label: label(stream, i),
                    current: offer.audio == Some(stream.id),
                    pick: Pick::Audio(stream.id),
                })
                .collect(),
        });
    }
    if of(StreamKind::Subtitle).count() > 0 {
        let mut rows = vec![Row {
            label: copy::NO_SUBTITLES.to_owned(),
            current: offer.subtitle.is_none(),
            pick: Pick::Subtitles(None),
        }];
        rows.extend(of(StreamKind::Subtitle).enumerate().map(|(i, stream)| Row {
            label: label(stream, i),
            current: offer.subtitle == Some(stream.id),
            pick: Pick::Subtitles(Some(stream.id)),
        }));
        out.push(Section {
            title: copy::STREAMS_SUBTITLES,
            rows,
        });
    }
    if offer.timed {
        let words = [copy::AT_END_STOP, copy::AT_END_FOLDER, copy::AT_END_REPEAT];
        out.push(Section {
            title: copy::STREAMS_AT_END,
            rows: Continuation::ALL
                .iter()
                .zip(words)
                .map(|(mode, word)| Row {
                    label: word.to_owned(),
                    current: *mode == offer.continuation,
                    pick: Pick::Continuation(*mode),
                })
                .collect(),
        });
        out.push(Section {
            title: copy::STREAMS_SPEED,
            rows: Speed::OFFERED
                .iter()
                .map(|rate| Row {
                    label: speed_label(*rate),
                    current: (rate - offer.speed).abs() < 0.001,
                    pick: Pick::Speed(*rate),
                })
                .collect(),
        });
    }
    out
}

/// The speed's word: `"Normal"` at 1, else the rate with a decimal comma.
pub fn speed_label(rate: f64) -> String {
    if (rate - 1.0).abs() < 0.001 {
        copy::SPEED_NORMAL.to_owned()
    } else {
        copy::speed(rate)
    }
}

/// What a stream is called: title and language, either alone, or its place.
fn label(stream: &Stream, position: usize) -> String {
    if stream.is_anonymous() {
        copy::stream_position(position)
    } else if stream.title.is_empty() {
        stream.language.clone()
    } else if stream.language.is_empty() {
        stream.title.clone()
    } else {
        format!("{} · {}", stream.title, stream.language)
    }
}

/// The menu's items, a section's title as a dimmed row before its rows, and
/// what each item picks (`None` for a title).
pub fn menu(sections: &[Section]) -> (Vec<MenuItem>, Vec<Option<Pick>>) {
    let mut items = Vec::new();
    let mut picks = Vec::new();
    for section in sections {
        items.push(MenuItem {
            label: section.title.to_owned(),
            kind: MenuItemKind::Action,
            enabled: false,
            ..MenuItem::default()
        });
        picks.push(None);
        for row in &section.rows {
            items.push(MenuItem {
                label: row.label.clone(),
                kind: MenuItemKind::Choice {
                    current: row.current,
                },
                enabled: true,
                ..MenuItem::default()
            });
            picks.push(Some(row.pick));
        }
    }
    (items, picks)
}

/// The request a pick sends the session; the end's mode is the window's.
pub fn request(pick: Pick) -> Option<PlaybackRequest> {
    match pick {
        Pick::Audio(id) => Some(PlaybackRequest::SelectStream {
            kind: StreamKind::Audio,
            id: Some(id),
        }),
        Pick::Subtitles(id) => Some(PlaybackRequest::SelectStream {
            kind: StreamKind::Subtitle,
            id,
        }),
        Pick::Speed(rate) => Some(PlaybackRequest::SetSpeed(Speed::new(rate))),
        Pick::Continuation(_) => None,
    }
}
