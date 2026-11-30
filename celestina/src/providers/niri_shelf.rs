//! The shelf event of the author's niri fork, which niri-ipc 26.4.0 does not
//! know: whether a tile of an output's active workspace covers the strip of
//! the shelf of minimized windows.
//!
//! The fork sends `{"MinimizeShelfChanged":{"output":"DP-1","covered":true}}`
//! whenever that occupancy changes. The stream worker
//! ([`crate::providers::niri`]) tries [`parse_shelf_event`] on every line its
//! niri-ipc does not know, after the move events. The text is hostile: a
//! missing field, a wrong type, an empty output name or one past
//! [`MAX_OUTPUT_NAME`] makes the line unreadable, never an error; fields the
//! fork may add later are ignored.
//!
//! Only a line whose outer key ([`variant_name`]) is the one name is read
//! further, as a `serde_json::Value` whose fields are picked by hand, as the
//! move events are: `serde_json` bounds the nesting depth, so a hostile line
//! cannot overflow the stack.

use serde_json::Value;

use super::niri::variant_name;
use super::niri_move::MAX_OUTPUT_NAME;

/// The variant of the fork's shelf event.
const VARIANT: &str = "MinimizeShelfChanged";

/// Whether a tile of an output's active workspace covers the strip of the
/// shelf of minimized windows; an event of the author's niri fork.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShelfEvent {
    MinimizeShelfChanged {
        output: String,
        covered: bool,
    },
    /// The stream ended after an event was seen (made by the worker): every
    /// strip counts as covered again.
    Lost,
}

/// `Some` for a well-formed `MinimizeShelfChanged` line, else `None`.
#[must_use]
pub fn parse_shelf_event(line: &str) -> Option<ShelfEvent> {
    if variant_name(line).as_deref() != Some(VARIANT) {
        return None;
    }
    let value: Value = serde_json::from_str(line).ok()?;
    let mut outer = value.as_object()?.iter();
    let (name, body) = outer.next()?;
    if outer.next().is_some() || name != VARIANT {
        return None;
    }
    let body = body.as_object()?;
    let output = body.get("output")?.as_str()?;
    if output.is_empty() || output.chars().count() > MAX_OUTPUT_NAME {
        return None;
    }
    Some(ShelfEvent::MinimizeShelfChanged {
        output: output.to_owned(),
        covered: body.get("covered")?.as_bool()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_decodes() {
        assert_eq!(
            parse_shelf_event(r#"{"MinimizeShelfChanged":{"output":"DP-1","covered":true}}"#),
            Some(ShelfEvent::MinimizeShelfChanged {
                output: "DP-1".to_owned(),
                covered: true,
            })
        );
        assert_eq!(
            parse_shelf_event(r#"{"MinimizeShelfChanged":{"output":"DP-1","covered":false}}"#),
            Some(ShelfEvent::MinimizeShelfChanged {
                output: "DP-1".to_owned(),
                covered: false,
            })
        );
    }

    #[test]
    fn extra_fields_are_accepted() {
        assert_eq!(
            parse_shelf_event(
                r#"{"MinimizeShelfChanged":{"output":"DP-1","covered":true,"extra":{"a":[1]}}}"#
            ),
            Some(ShelfEvent::MinimizeShelfChanged {
                output: "DP-1".to_owned(),
                covered: true,
            })
        );
    }

    #[test]
    fn only_this_name_is_read() {
        let others = [
            r#"{"InteractiveMoveEnded":{"window":7,"minimized":true}}"#,
            r#"{"WindowsChanged":{"output":"DP-1","covered":true}}"#,
            r#"{"MinimizeShelf":{"output":"DP-1","covered":true}}"#,
            r#"{"MinimizeShelfChangedLater":{"output":"DP-1","covered":true}}"#,
            r#"{"Other":{"MinimizeShelfChanged":{"output":"DP-1","covered":true}}}"#,
        ];
        for line in others {
            assert_eq!(parse_shelf_event(line), None, "{line}");
        }
    }

    #[test]
    fn hostile_lines_are_refused() {
        let huge = format!(
            r#"{{"MinimizeShelfChanged":{{"output":"{}","covered":true}}}}"#,
            "D".repeat(5 * 1024 * 1024)
        );
        let just_past = format!(
            r#"{{"MinimizeShelfChanged":{{"output":"{}","covered":true}}}}"#,
            "\u{e9}".repeat(MAX_OUTPUT_NAME + 1)
        );
        let hostile = [
            r#"{"MinimizeShelfChanged":{"output":"DP-1"}}"#,
            r#"{"MinimizeShelfChanged":{"output":"DP-1","covered":"yes"}}"#,
            r#"{"MinimizeShelfChanged":{"output":7,"covered":true}}"#,
            r#"{"MinimizeShelfChanged":{"output":"","covered":true}}"#,
            r#"{"MinimizeShelfChanged":null}"#,
            r#"{"MinimizeShelfChanged":{"output":"DP-1","covered":true},"InteractiveMoveEnded":{"window":7,"minimized":true}}"#,
            r#"{"MinimizeShelfChanged":{"output":"DP-1","cov"#,
            "",
            huge.as_str(),
            just_past.as_str(),
        ];
        for line in hostile {
            assert_eq!(
                parse_shelf_event(line),
                None,
                "{}",
                line.chars().take(120).collect::<String>()
            );
        }
    }
}
