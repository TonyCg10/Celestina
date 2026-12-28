//! The interactive move events of the author's niri fork, which niri-ipc
//! 26.4.0 does not know: a window dragged by the pointer, the output under the
//! pointer, whether a release now would minimize it, and whether the pointer
//! is near the area that takes it.
//!
//! The fork sends them while an output has an area told by
//! `SetMinimizeDropArea` (or its `minimize-drop-zone` block is set), as
//! `{"InteractiveMoveStarted":{"window":7,"output":"DP-1","in_zone":false,"near":true}}`,
//! `{"InteractiveMoveChanged":{...the same fields...}}` and
//! `{"InteractiveMoveEnded":{"window":7,"minimized":true}}`. The stream worker
//! ([`crate::providers::niri`]) tries [`parse_move_event`] on every line its
//! niri-ipc does not know. The text is hostile: a missing field, a wrong
//! type or an output name past [`MAX_OUTPUT_NAME`] makes the line
//! unreadable, never an error; fields the fork may add later are ignored. A
//! niri before the told areas sends no `near`: it reads as `false`.
//!
//! Only a line whose outer key ([`variant_name`]) is one of the three names
//! is read further, so an unrelated line niri-ipc does not know is never
//! built into a value. That line is read as a `serde_json::Value` and its
//! fields picked by hand: the crate has no `serde` derive of its own, and
//! `serde_json` bounds the nesting depth, so a hostile line cannot overflow
//! the stack.

use serde_json::Value;

use super::niri::variant_name;

/// The variants of the fork's move events.
const VARIANTS: [&str; 3] = [
    "InteractiveMoveStarted",
    "InteractiveMoveChanged",
    "InteractiveMoveEnded",
];

/// The longest output connector name a move event may carry, in chars.
pub const MAX_OUTPUT_NAME: usize = 64;

/// One interactive move event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveEvent {
    Started {
        window: u64,
        output: String,
        in_zone: bool,
        near: bool,
    },
    Changed {
        window: u64,
        output: String,
        in_zone: bool,
        near: bool,
    },
    Ended {
        window: u64,
        minimized: bool,
    },
    /// The stream ended while a move was in flight (made by the worker).
    Lost,
}

/// `Some` for a well-formed line of one of the three variants, else `None`.
#[must_use]
pub fn parse_move_event(line: &str) -> Option<MoveEvent> {
    if !variant_name(line).is_some_and(|name| VARIANTS.contains(&name.as_str())) {
        return None;
    }
    let value: Value = serde_json::from_str(line).ok()?;
    let mut outer = value.as_object()?.iter();
    let (name, body) = outer.next()?;
    if outer.next().is_some() {
        return None;
    }
    let body = body.as_object()?;
    let window = body.get("window")?.as_u64()?;
    let moving = || -> Option<(String, bool, bool)> {
        let output = body.get("output")?.as_str()?;
        if output.chars().count() > MAX_OUTPUT_NAME {
            return None;
        }
        let near = body.get("near").map_or(Some(false), Value::as_bool)?;
        Some((output.to_owned(), body.get("in_zone")?.as_bool()?, near))
    };
    match name.as_str() {
        "InteractiveMoveStarted" => moving().map(|(output, in_zone, near)| MoveEvent::Started {
            window,
            output,
            in_zone,
            near,
        }),
        "InteractiveMoveChanged" => moving().map(|(output, in_zone, near)| MoveEvent::Changed {
            window,
            output,
            in_zone,
            near,
        }),
        "InteractiveMoveEnded" => Some(MoveEvent::Ended {
            window,
            minimized: body.get("minimized")?.as_bool()?,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_lines_decode() {
        assert_eq!(
            parse_move_event(
                r#"{"InteractiveMoveStarted":{"window":7,"output":"DP-1","in_zone":false}}"#
            ),
            Some(MoveEvent::Started {
                window: 7,
                output: "DP-1".to_owned(),
                in_zone: false,
                near: false,
            })
        );
        assert_eq!(
            parse_move_event(
                r#"{"InteractiveMoveChanged":{"window":7,"output":"DP-1","in_zone":true}}"#
            ),
            Some(MoveEvent::Changed {
                window: 7,
                output: "DP-1".to_owned(),
                in_zone: true,
                near: false,
            })
        );
        assert_eq!(
            parse_move_event(r#"{"InteractiveMoveEnded":{"window":7,"minimized":true}}"#),
            Some(MoveEvent::Ended {
                window: 7,
                minimized: true,
            })
        );
    }

    #[test]
    fn near_is_read_and_absent_is_false() {
        let line = |near: &str| {
            format!(
                r#"{{"InteractiveMoveChanged":{{"window":7,"output":"DP-1","in_zone":false{near}}}}}"#
            )
        };
        let read = |near| match parse_move_event(&line(near)) {
            Some(MoveEvent::Changed { near, .. }) => Some(near),
            _ => None,
        };
        assert_eq!(read(r#","near":true"#), Some(true));
        assert_eq!(read(""), Some(false));
        assert_eq!(read(r#","near":"yes""#), None);
    }

    #[test]
    fn extra_fields_are_accepted() {
        assert_eq!(
            parse_move_event(
                r#"{"InteractiveMoveStarted":{"window":7,"output":"DP-1","in_zone":true,"pull":0.5,"extra":{"a":[1]}}}"#
            ),
            Some(MoveEvent::Started {
                window: 7,
                output: "DP-1".to_owned(),
                in_zone: true,
                near: false,
            })
        );
        assert_eq!(
            parse_move_event(
                r#"{"InteractiveMoveEnded":{"window":7,"minimized":false,"output":"DP-1"}}"#
            ),
            Some(MoveEvent::Ended {
                window: 7,
                minimized: false,
            })
        );
    }

    #[test]
    fn only_the_three_names_are_read() {
        // Each name is one the outer key reports.
        for name in VARIANTS {
            let line = format!(r#"{{"{name}":{{}}}}"#);
            assert_eq!(variant_name(&line).as_deref(), Some(name));
        }
        // Leading blanks, as niri's own lines may carry, still read.
        assert!(
            parse_move_event(r#" { "InteractiveMoveEnded" :{"window":7,"minimized":true}}"#)
                .is_some()
        );
        // An unrelated unknown line is not a move, whatever its body; nor is
        // a move nested under another name or a name that only starts as one.
        let unrelated = [
            r#"{"MinimizedWindowsChanged":{"ids":[1,2]}}"#,
            r#"{"Other":{"InteractiveMoveStarted":{"window":7,"output":"DP-1","in_zone":false}}}"#,
            r#"{"InteractiveMoveStartedLater":{"window":7,"output":"DP-1","in_zone":false}}"#,
            r#"{"Interactive\u004doveEnded":{"window":7,"minimized":true}}"#,
        ];
        for line in unrelated {
            assert_eq!(parse_move_event(line), None, "{line}");
        }
    }

    #[test]
    fn hostile_lines_are_refused() {
        let huge = format!(
            r#"{{"InteractiveMoveStarted":{{"window":7,"output":"{}","in_zone":false}}}}"#,
            "D".repeat(5 * 1024 * 1024)
        );
        let just_past = format!(
            r#"{{"InteractiveMoveChanged":{{"window":7,"output":"{}","in_zone":false}}}}"#,
            "\u{e9}".repeat(MAX_OUTPUT_NAME + 1)
        );
        let hostile = [
            r#"{"InteractiveMoveStarted":{"window":7,"output":"DP-1"}}"#,
            r#"{"InteractiveMoveStarted":{"window":"7","output":"DP-1","in_zone":false}}"#,
            r#"{"InteractiveMoveChanged":{"window":7,"output":7,"in_zone":false}}"#,
            r#"{"InteractiveMoveChanged":{"window":-7,"output":"DP-1","in_zone":false}}"#,
            r#"{"InteractiveMoveEnded":{"window":7,"minimized":"yes"}}"#,
            r#"{"InteractiveMoveEnded":{"window":7.5,"minimized":true}}"#,
            r#"{"InteractiveMoveEnded":{"minimized":true}}"#,
            r#"{"InteractiveMoveStarted":null}"#,
            r#"{"InteractiveMoveStarted":[7,"DP-1",false]}"#,
            r#"{"InteractiveMoveStarted":{"window":7,"output":"DP-1","in_#,
            r#"{"MinimizedWindowsChanged":{"window":7,"output":"DP-1","in_zone":false}}"#,
            r#"{"InteractiveMoveEnded":{"window":7,"minimized":true},"InteractiveMoveStarted":{"window":8,"output":"DP-1","in_zone":false}}"#,
            r#""InteractiveMoveEnded""#,
            "",
            "not json",
            huge.as_str(),
            just_past.as_str(),
        ];
        for line in hostile {
            assert_eq!(
                parse_move_event(line),
                None,
                "{}",
                line.chars().take(120).collect::<String>()
            );
        }

        // The bound is in chars (U+00E9 is two bytes): a name of exactly the
        // bound is read.
        let at_bound = format!(
            r#"{{"InteractiveMoveChanged":{{"window":7,"output":"{}","in_zone":false}}}}"#,
            "\u{e9}".repeat(MAX_OUTPUT_NAME)
        );
        assert!(parse_move_event(&at_bound).is_some());
    }
}
