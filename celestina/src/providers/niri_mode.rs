//! The binding mode event of the author's niri fork, which niri-ipc 26.4.0
//! does not know: which binding mode is active, if any.
//!
//! The fork sends `{"BindingModeChanged":{"mode":"tools"}}` whenever a mode
//! starts, `{"BindingModeChanged":{"mode":null}}` when there is none, and the
//! current value on connect. The stream worker ([`crate::providers::niri`])
//! tries [`parse_mode_event`] on every line its niri-ipc does not know, after
//! the move and shelf events. The text is hostile: a missing field, a wrong
//! type, an empty name or one past [`MAX_LABEL_UNITS`] makes the line
//! unreadable, never an error; fields the fork may add later are ignored.
//!
//! The name's bound is the one the configuration's reader cuts mode names to
//! (`celestina_shell::keybinds`), so a name that passes here can be one of its
//! groups.
//!
//! As the shelf event's parser does, only a line whose outer key
//! ([`variant_name`]) is the one name is read further, as a
//! `serde_json::Value` whose fields are picked by hand: `serde_json` bounds
//! the nesting depth, so a hostile line cannot overflow the stack.

use celestina_shell::keybinds::MAX_LABEL_UNITS;
use serde_json::Value;

use super::niri::variant_name;

/// The variant of the fork's binding mode event.
const VARIANT: &str = "BindingModeChanged";

/// For a well-formed `BindingModeChanged` line, the mode now active (`None`
/// when there is none); `None` for any other line.
#[must_use]
pub fn parse_mode_event(line: &str) -> Option<Option<String>> {
    if variant_name(line).as_deref() != Some(VARIANT) {
        return None;
    }
    let value: Value = serde_json::from_str(line).ok()?;
    let mut outer = value.as_object()?.iter();
    let (name, body) = outer.next()?;
    if outer.next().is_some() || name != VARIANT {
        return None;
    }
    match body.as_object()?.get("mode")? {
        Value::Null => Some(None),
        Value::String(mode)
            if !mode.is_empty() && mode.encode_utf16().count() <= MAX_LABEL_UNITS =>
        {
            Some(Some(mode.clone()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_decodes() {
        assert_eq!(
            parse_mode_event(r#"{"BindingModeChanged":{"mode":"tools"}}"#),
            Some(Some("tools".into()))
        );
        assert_eq!(
            parse_mode_event(r#"{"BindingModeChanged":{"mode":null}}"#),
            Some(None)
        );
        assert_eq!(
            parse_mode_event(r#"{"BindingModeChanged":{"mode":"zoom","extra":{"a":[1]}}}"#),
            Some(Some("zoom".into()))
        );
    }

    #[test]
    fn the_name_is_bounded_in_utf16_units() {
        let line = |name: &str| format!(r#"{{"BindingModeChanged":{{"mode":"{name}"}}}}"#);
        let longest = "\u{e9}".repeat(MAX_LABEL_UNITS);
        assert_eq!(
            parse_mode_event(&line(&longest)),
            Some(Some(longest.clone()))
        );
        assert_eq!(parse_mode_event(&line(&format!("{longest}a"))), None);
        // Two units each: half as many characters reach the bound.
        let astral = "\u{1f600}".repeat(MAX_LABEL_UNITS / 2);
        assert_eq!(parse_mode_event(&line(&astral)), Some(Some(astral.clone())));
        assert_eq!(parse_mode_event(&line(&format!("{astral}a"))), None);
    }

    #[test]
    fn hostile_and_foreign_lines_are_refused() {
        let huge = format!(
            r#"{{"BindingModeChanged":{{"mode":"{}"}}}}"#,
            "m".repeat(5 * 1024 * 1024)
        );
        for bad in [
            r#"{"BindingModeChanged":{}}"#,
            r#"{"BindingModeChanged":{"mode":7}}"#,
            r#"{"BindingModeChanged":{"mode":""}}"#,
            r#"{"MinimizeShelfChanged":{}}"#,
            "{",
            "",
            r#"{"BindingModeChanged":null}"#,
            r#"{"BindingModeChanged":"tools"}"#,
            r#"{"BindingModeChanged":{"mode":true}}"#,
            r#"{"BindingModeChanged":{"mode":["tools"]}}"#,
            r#"{"BindingModeChangedLater":{"mode":"tools"}}"#,
            r#"{"Other":{"BindingModeChanged":{"mode":"tools"}}}"#,
            r#"{"BindingModeChanged":{"mode":"tools"},"MinimizeShelfChanged":{}}"#,
            r#"{"BindingModeChanged":{"mode":"to"#,
            huge.as_str(),
        ] {
            assert_eq!(
                parse_mode_event(bad),
                None,
                "{}",
                bad.chars().take(120).collect::<String>()
            );
        }
    }
}
