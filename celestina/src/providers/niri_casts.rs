//! The screencasts niri says are streaming (CEL-D-049), read by hand from the
//! three cast events of its stream: `CastsChanged`, `CastStartedOrChanged` and
//! `CastStopped`.
//!
//! The author's fork (Melibea) names cast kinds niri-ipc 26.4.0 lacks
//! (`ExtImageCopyCapture`, its cursor's), and one of them makes the typed parse
//! of the whole line fail, a list of casts included. So the stream worker
//! ([`crate::providers::niri`]) hands every line to [`Casts::read`] first, and a
//! cast event goes no further. A kind this file does not know is a cast like
//! any other that niri cannot stop.
//!
//! The text is hostile: a cast without its two ids is left out, a line that
//! does not read as a cast event is not one, and at most [`MAX_CASTS`] are kept.

use std::collections::HashMap;

use serde_json::Value;

use super::niri::{variant_name, ScreenCast, Stoppable};

/// The most streams kept.
pub const MAX_CASTS: usize = 64;

/// The kinds niri can stop. The first is its own PipeWire screencast; the
/// image copies came to Melibea's `StopCast` in the same binary as its drop
/// areas, so the shell offers to stop them only once niri has handled a drop
/// area request (`app/drop_area.rs`, which sends one on every connection, a
/// clear while drops are off). An older niri would ignore the stop.
const STOPPABLE: [&str; 3] = [
    "PipeWire",
    "ExtImageCopyCapture",
    "ExtImageCopyCaptureCursor",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cast {
    session: ScreenCast,
    active: bool,
}

/// The casts niri has announced on this connection, by stream.
#[derive(Debug, Default)]
pub struct Casts {
    streams: HashMap<u64, Cast>,
}

impl Casts {
    /// Takes a line of the event stream in; whether what is streaming may have
    /// changed. `None` for a line that is not a cast event, or does not read as
    /// one: the typed parse says what is wrong with it.
    pub fn read(&mut self, line: &str) -> Option<bool> {
        let name = variant_name(line)?;
        if !matches!(
            name.as_str(),
            "CastsChanged" | "CastStartedOrChanged" | "CastStopped"
        ) {
            return None;
        }
        let value: Value = serde_json::from_str(line).ok()?;
        let body = value.get(&name)?;
        let changed = match name.as_str() {
            "CastsChanged" => {
                let list = body.get("casts")?.as_array()?;
                self.streams = list.iter().filter_map(read_cast).take(MAX_CASTS).collect();
                true
            }
            "CastStartedOrChanged" => {
                let (stream, cast) = read_cast(body.get("cast")?)?;
                let room = self.streams.len() < MAX_CASTS || self.streams.contains_key(&stream);
                room && self.streams.insert(stream, cast) != Some(cast)
            }
            _ => {
                let stream = body.get("stream_id")?.as_u64()?;
                self.streams.remove(&stream).is_some()
            }
        };
        Some(changed)
    }

    /// The sessions streaming now, one of each: niri can stop a session when it
    /// can stop any of its streams.
    #[must_use]
    pub fn streaming(&self) -> Vec<ScreenCast> {
        let active = self.streams.values().filter(|cast| cast.active);
        let mut list: Vec<ScreenCast> = active.map(|cast| cast.session).collect();
        list.sort_unstable_by_key(|cast| (cast.session_id, cast.stop));
        list.dedup_by_key(|cast| cast.session_id);
        list
    }
}

/// A cast object's stream id and what is kept of it.
fn read_cast(cast: &Value) -> Option<(u64, Cast)> {
    let id = |name: &str| cast.get(name)?.as_u64();
    let session = ScreenCast {
        session_id: id("session_id")?,
        stop: match cast.get("kind").and_then(Value::as_str) {
            Some(kind) if kind == STOPPABLE[0] => Stoppable::Always,
            Some(kind) if STOPPABLE.contains(&kind) => Stoppable::NewNiri,
            _ => Stoppable::Never,
        },
    };
    let active = cast.get("is_active").and_then(Value::as_bool) == Some(true);
    Some((id("stream_id")?, Cast { session, active }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::live::sources::privacy;

    /// A cast as the fork writes it.
    fn cast(stream: u64, session: u64, kind: &str, active: bool) -> String {
        format!(
            r#"{{"stream_id":{stream},"session_id":{session},"kind":"{kind}","target":{{"Output":{{"name":"DP-1"}}}},"is_dynamic_target":false,"is_active":{active},"pid":null,"pw_node_id":null}}"#
        )
    }

    fn all(casts: &[String]) -> String {
        format!(r#"{{"CastsChanged":{{"casts":[{}]}}}}"#, casts.join(","))
    }

    fn started(cast: &str) -> String {
        format!(r#"{{"CastStartedOrChanged":{{"cast":{cast}}}}}"#)
    }

    fn shown(casts: &Casts) -> Vec<(u64, Stoppable)> {
        let list = casts.streaming();
        list.iter().map(|c| (c.session_id, c.stop)).collect()
    }

    #[test]
    fn a_list_with_an_unknown_kind_is_read_whole() {
        let mut casts = Casts::default();
        let line = all(&[
            cast(1, 7, "PipeWire", true),
            cast(2, 8, "PipeWire", false),
            cast(3, 9, "WlrScreencopy", true),
            cast(4, 10, "ExtImageCopyCapture", true),
            cast(5, 11, "ExtImageCopyCaptureCursor", true),
            cast(6, 12, "SomethingNewer", true),
        ]);
        assert_eq!(casts.read(&line), Some(true));
        assert_eq!(
            shown(&casts),
            [
                (7, Stoppable::Always),
                (9, Stoppable::Never),
                (10, Stoppable::NewNiri),
                (11, Stoppable::NewNiri),
                (12, Stoppable::Never)
            ],
            "all that stream, each with what can stop it"
        );
        assert_eq!(casts.read(&all(&[])), Some(true));
        assert_eq!(shown(&casts), []);
    }

    #[test]
    fn a_session_is_listed_once() {
        let mut casts = Casts::default();
        casts.read(&all(&[
            cast(1, 7, "ExtImageCopyCapture", true),
            cast(2, 7, "PipeWire", true),
            cast(3, 7, "PipeWire", true),
        ]));
        assert_eq!(shown(&casts), [(7, Stoppable::Always)]);
    }

    #[test]
    fn an_image_copy_cast_stops_only_on_a_new_niri() {
        let mut casts = Casts::default();
        casts.read(&all(&[
            cast(1, 7, "ExtImageCopyCapture", true),
            cast(2, 8, "ExtImageCopyCaptureCursor", true),
            cast(3, 9, "PipeWire", true),
            cast(4, 10, "WlrScreencopy", true),
        ]));
        let offered = |new_niri| {
            let dots = privacy(&[], &casts.streaming(), Vec::new(), new_niri);
            dots.screen.expect("the screen is shared").sessions
        };
        assert_eq!(offered(false), [9]);
        assert_eq!(offered(true), [7, 8, 9]);
    }

    #[test]
    fn a_cast_starts_pauses_and_stops() {
        let mut casts = Casts::default();
        let on = started(&cast(5, 1, "ExtImageCopyCapture", true));
        assert_eq!(casts.read(&on), Some(true));
        assert_eq!(casts.read(&on), Some(false), "nothing new");
        assert_eq!(shown(&casts), [(1, Stoppable::NewNiri)]);
        let paused = started(&cast(5, 1, "ExtImageCopyCapture", false));
        assert_eq!(casts.read(&paused), Some(true));
        assert_eq!(shown(&casts), []);
        let stop = r#"{"CastStopped":{"stream_id":5}}"#;
        assert_eq!(casts.read(stop), Some(true));
        assert_eq!(casts.read(stop), Some(false), "never announced");
    }

    #[test]
    fn other_lines_and_broken_ones_are_left_to_the_typed_parse() {
        let mut casts = Casts::default();
        for line in [
            "",
            "not json",
            r#"{"WindowClosed":{"id":4}}"#,
            r#"{"CastStopped":"#,
            r#"{"CastStopped":{}}"#,
            r#"{"CastsChanged":{"casts":{}}}"#,
            r#"{"CastStartedOrChanged":{"cast":{"stream_id":-1,"session_id":2}}}"#,
        ] {
            assert_eq!(casts.read(line), None, "{line}");
        }
    }

    #[test]
    fn the_casts_are_bounded() {
        let mut casts = Casts::default();
        for id in 0..MAX_CASTS as u64 + 5 {
            casts.read(&started(&cast(id, id, "PipeWire", true)));
        }
        assert_eq!(casts.streaming().len(), MAX_CASTS);
    }
}
