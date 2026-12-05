//! The unresponsive flag of the author's niri fork (Melibea), which
//! niri-ipc 26.4.0 does not know: whether a window's client has left a
//! ping unanswered.
//!
//! The fork adds `is_unresponsive` to the window objects of
//! `WindowsChanged` and `WindowOpenedOrChanged`, as it did `is_suspended`:
//! `{"WindowOpenedOrChanged":{"window":{"id":7,…,"is_unresponsive":true,…}}}`.
//! niri-ipc's `Window` drops the field, so the stream worker
//! ([`crate::providers::niri`]) reads it from the raw line with
//! [`parse_unresponsive`], next to the typed parse of the same line, and
//! marks the reduced model with [`mark_unresponsive`]. A stock niri never
//! sends the field, so every window reads `false`.
//!
//! The text is hostile: a line of another variant, a malformed one, or one
//! whose window has no numeric `id` reads as `None`, never an error. A
//! missing or non-boolean `is_unresponsive` is `false`. Like the other fork
//! parsers, only a line whose outer key ([`variant_name`]) is one of the two
//! names is read further, as a `serde_json::Value` whose fields are picked by
//! hand: `serde_json` bounds the nesting depth, so a hostile line cannot
//! overflow the stack.

use std::collections::HashSet;

use serde_json::Value;

use super::niri::{variant_name, NiriModel, MAX_WINDOWS};

/// The variant that lists every window.
const ALL: &str = "WindowsChanged";
/// The variant that carries one window.
const ONE: &str = "WindowOpenedOrChanged";

/// What one line says about the flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlagUpdate {
    /// A `WindowsChanged`: the flagged ids, and every other window is not.
    /// At most [`MAX_WINDOWS`].
    All(Vec<u64>),
    /// A `WindowOpenedOrChanged`: the flag of one window.
    One { id: u64, unresponsive: bool },
}

/// The flag update a `WindowsChanged` or `WindowOpenedOrChanged` line holds;
/// `None` for any other line, or one that does not read.
#[must_use]
pub fn parse_unresponsive(line: &str) -> Option<FlagUpdate> {
    let name = variant_name(line)?;
    if name != ALL && name != ONE {
        return None;
    }
    let value: Value = serde_json::from_str(line).ok()?;
    let mut outer = value.as_object()?.iter();
    let (key, body) = outer.next()?;
    if outer.next().is_some() || *key != name {
        return None;
    }
    let body = body.as_object()?;
    if name == ONE {
        let (id, unresponsive) = read_window(body.get("window")?)?;
        return Some(FlagUpdate::One { id, unresponsive });
    }
    let mut flagged = Vec::new();
    for window in body.get("windows")?.as_array()? {
        let (id, unresponsive) = read_window(window)?;
        if unresponsive && flagged.len() < MAX_WINDOWS {
            flagged.push(id);
        }
    }
    Some(FlagUpdate::All(flagged))
}

/// A window object's id and flag.
fn read_window(window: &Value) -> Option<(u64, bool)> {
    let window = window.as_object()?;
    let id = window.get("id")?.as_u64()?;
    let unresponsive = window
        .get("is_unresponsive")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some((id, unresponsive))
}

/// Sets [`Window::is_unresponsive`](super::niri::Window::is_unresponsive) on
/// every window of `model` whose id is in `ids`, and clears it on the rest.
pub fn mark_unresponsive(model: &mut NiriModel, ids: &HashSet<u64>) {
    for window in &mut model.windows {
        window.is_unresponsive = ids.contains(&window.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::niri::Window;

    /// The line a stock niri 26.4.0 writes for a changed window: no
    /// `is_unresponsive` and no `is_suspended`.
    const STOCK: &str = r#"{"WindowOpenedOrChanged":{"window":{"id":12,"title":"Terminal","app_id":"foot","pid":4242,"workspace_id":1,"is_focused":true,"is_floating":false,"is_urgent":false,"layout":{"pos_in_scrolling_layout":[1,1],"tile_size":[800.0,600.0],"window_size":[800,600],"tile_pos_in_workspace_view":null,"window_offset_in_tile":[0.0,0.0]},"focus_timestamp":{"secs":5,"nanos":7}}}}"#;

    #[test]
    fn flagged_window_opened_or_changed_reads_true() {
        let line = r#"{"WindowOpenedOrChanged":{"window":{"id":12,"title":"x","is_unresponsive":true,"pid":4242}}}"#;
        assert_eq!(
            parse_unresponsive(line),
            Some(FlagUpdate::One {
                id: 12,
                unresponsive: true
            })
        );
    }

    #[test]
    fn stock_niri_line_reads_false() {
        assert_eq!(
            parse_unresponsive(STOCK),
            Some(FlagUpdate::One {
                id: 12,
                unresponsive: false
            })
        );
        // A flag of the wrong type is no flag.
        let odd = r#"{"WindowOpenedOrChanged":{"window":{"id":3,"is_unresponsive":"yes"}}}"#;
        assert_eq!(
            parse_unresponsive(odd),
            Some(FlagUpdate::One {
                id: 3,
                unresponsive: false
            })
        );
    }

    #[test]
    fn windows_changed_lists_flagged_ids() {
        let line = r#"{"WindowsChanged":{"windows":[{"id":1},{"id":2,"is_unresponsive":true},{"id":3,"is_unresponsive":false},{"id":9,"is_unresponsive":true}]}}"#;
        assert_eq!(parse_unresponsive(line), Some(FlagUpdate::All(vec![2, 9])));
        assert_eq!(
            parse_unresponsive(r#"{"WindowsChanged":{"windows":[]}}"#),
            Some(FlagUpdate::All(Vec::new()))
        );
    }

    #[test]
    fn windows_changed_is_bounded() {
        let windows: Vec<String> = (0..MAX_WINDOWS + 50)
            .map(|id| format!(r#"{{"id":{id},"is_unresponsive":true}}"#))
            .collect();
        let line = format!(
            r#"{{"WindowsChanged":{{"windows":[{}]}}}}"#,
            windows.join(",")
        );
        match parse_unresponsive(&line) {
            Some(FlagUpdate::All(ids)) => assert_eq!(ids.len(), MAX_WINDOWS),
            other => panic!("expected All, got {other:?}"),
        }
    }

    #[test]
    fn other_variants_are_none() {
        for line in [
            r#"{"WindowClosed":{"id":4}}"#,
            r#"{"WorkspacesChanged":{"workspaces":[]}}"#,
            r#"{"MinimizedWindowsChanged":{"windows":[{"id":1,"is_unresponsive":true}]}}"#,
            r#"{"WindowFocusChanged":{"id":null}}"#,
            r#"{"WindowOpenedOrChanged":{"window":{"id":1}},"Other":1}"#,
        ] {
            assert_eq!(parse_unresponsive(line), None, "{line}");
        }
    }

    #[test]
    fn malformed_line_is_none() {
        for line in [
            "",
            "not json",
            r#"{"WindowOpenedOrChanged":"#,
            r#"{"WindowOpenedOrChanged":{}}"#,
            r#"{"WindowOpenedOrChanged":{"window":{"title":"no id"}}}"#,
            r#"{"WindowOpenedOrChanged":{"window":{"id":"7"}}}"#,
            r#"{"WindowOpenedOrChanged":{"window":{"id":-1}}}"#,
            r#"{"WindowsChanged":{"windows":[{"id":1},{"title":"no id"}]}}"#,
            r#"{"WindowsChanged":{"windows":{}}}"#,
            r#"{"WindowsChanged":[]}"#,
        ] {
            assert_eq!(parse_unresponsive(line), None, "{line}");
        }
    }

    #[test]
    fn mark_sets_and_clears_by_id() {
        let mut model = NiriModel {
            windows: [1, 2, 3]
                .into_iter()
                .map(|id| Window {
                    id,
                    is_unresponsive: id == 1,
                    ..Window::default()
                })
                .collect(),
            ..NiriModel::default()
        };
        mark_unresponsive(&mut model, &HashSet::from([2, 77]));
        let flags: Vec<bool> = model.windows.iter().map(|w| w.is_unresponsive).collect();
        assert_eq!(flags, [false, true, false]);
    }
}
