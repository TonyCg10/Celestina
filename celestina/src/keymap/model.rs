//! What a keymap card shows for one binding mode, read from the
//! configuration's binds: the header, one row per thing the mode does, and
//! what stands in their place when there is nothing to list.
//!
//! Pure: no Wayland, no painter, no clock. The configuration is text from
//! outside the program; it arrives bounded, and every label is cut here to
//! [`MAX_LABEL_GRAPHEMES`]. Nothing here is logged: a title and a command
//! are the person's own.
#![forbid(unsafe_code)]

use celestina_shell::keybinds::BindGroup;

use super::describe::{bind_label, chord_label, mode_name, unavailable_note, AppNames};
use crate::{copy, island::pages::activity::truncate_graphemes, providers::keybinds::Keybinds};

/// The longest title or description a card shows, in grapheme clusters, the
/// ellipsis included.
pub const MAX_LABEL_GRAPHEMES: usize = 64;

/// The key that leaves a mode unless the mode binds it.
pub const ESCAPE_KEY: &str = "Escape";

/// One line of a card: the keys that do one thing, and what they do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The chords as their chips write them, in the file's order.
    pub keys: Vec<String>,
    /// What they do.
    pub label: String,
}

/// What a card shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    /// The mode's name.
    pub title: String,
    /// The chord, or chain of chords, that enters the mode, as the
    /// configuration writes it.
    pub enter: Option<String>,
    /// The rows that fit, in the file's order.
    pub rows: Vec<Row>,
    /// How many rows did not fit.
    pub more: usize,
    /// The line shown instead of rows.
    pub note: Option<&'static str>,
    /// Whether Escape leaves the mode, which the footer says.
    pub esc: bool,
}

/// The card of the mode `mode` with at most `max_rows` rows. With no
/// `keybinds` (not read yet) it is the header and the footer alone. Binds
/// whose description is the same share the first one's row; when the rows are
/// more than `max_rows`, the last place is left for the count of the others.
#[must_use]
pub fn menu(mode: &str, keybinds: Option<&Keybinds>, apps: &AppNames, max_rows: usize) -> Menu {
    let mut menu = Menu {
        title: cut(&mode_name(mode)),
        enter: None,
        rows: Vec::new(),
        more: 0,
        note: None,
        esc: true,
    };
    match keybinds {
        None => {}
        Some(Keybinds::Unavailable(why)) => menu.note = Some(unavailable_note(*why)),
        Some(Keybinds::Groups(groups)) => fill(&mut menu, mode, groups, apps),
    }
    if menu.rows.len() > max_rows {
        let kept = max_rows.saturating_sub(1);
        menu.more = menu.rows.len() - kept;
        menu.rows.truncate(kept);
    }
    menu
}

/// The rows of the groups named `mode`, or the note that it binds nothing.
fn fill(menu: &mut Menu, mode: &str, groups: &[BindGroup], apps: &AppNames) {
    let of_mode = || groups.iter().filter(|g| g.name.as_deref() == Some(mode));
    menu.enter = of_mode().find_map(|group| group.enter.clone());
    // The whole descriptions, so two that only differ past the cut stay apart.
    let mut said: Vec<String> = Vec::new();
    for bind in of_mode().flat_map(|group| &group.binds) {
        if bind.chord.eq_ignore_ascii_case(ESCAPE_KEY) {
            menu.esc = false;
        }
        let label = bind_label(bind, apps);
        let key = chord_label(&bind.chord);
        let row = said.iter().position(|seen| *seen == label);
        match row.and_then(|at| menu.rows.get_mut(at)) {
            Some(row) => row.keys.push(key),
            None => {
                menu.rows.push(Row {
                    keys: vec![key],
                    label: cut(&label),
                });
                said.push(label);
            }
        }
    }
    if menu.rows.is_empty() {
        menu.note = Some(copy::KEYMAP_EMPTY);
    }
}

fn cut(text: &str) -> String {
    truncate_graphemes(text, MAX_LABEL_GRAPHEMES)
}

#[cfg(test)]
mod tests {
    use celestina_shell::keybinds::{parse, MAX_LABEL_UNITS};
    use unicode_segmentation::UnicodeSegmentation;

    use super::*;
    use crate::providers::keybinds::KeybindsUnavailable;

    /// The magnifier map as a configuration writes it.
    const ZOOM: &str = r#"
        binds { Mod+H { enter-binding-mode "tools"; } }
        binding-mode "tools" { Z { enter-binding-mode "zoom"; } }
        binding-mode "zoom" {
            WheelScrollUp { magnify-in; }
            Equal { magnify-in; }
            KP_Add { magnify-in; }
            WheelScrollDown { magnify-out; }
            Minus { magnify-out; }
            KP_Subtract { magnify-out; }
            "0" { magnify-reset; }
        }
    "#;

    fn read(text: &str) -> Keybinds {
        Keybinds::Groups(parse(text).expect("kdl"))
    }

    fn of(mode: &str, keybinds: &Keybinds) -> Menu {
        menu(mode, Some(keybinds), &AppNames::default(), usize::MAX)
    }

    fn word(key: &str) -> String {
        copy::key_word(key)
            .expect("a key the shell names")
            .to_owned()
    }

    fn phrase(action: &str) -> String {
        copy::bind_phrase(action).expect("a phrase").to_owned()
    }

    fn many(count: usize) -> Keybinds {
        let binds: String = (0..count)
            .map(|n| format!("F{n} {{ action-{n}; }}\n"))
            .collect();
        read(&format!("binding-mode \"m\" {{ {binds} }}"))
    }

    #[test]
    fn binds_that_say_the_same_share_the_first_ones_row() {
        let menu = of("zoom", &read(ZOOM));
        assert_eq!(menu.title, copy::keymap_mode_name("zoom").expect("a name"));
        assert_eq!(menu.enter.as_deref(), Some("Mod+H, Z"));
        assert_eq!(menu.rows.len(), 3);
        assert_eq!(
            menu.rows[0].keys,
            [word("WheelScrollUp"), "=".to_owned(), word("KP_Add")]
        );
        assert_eq!(menu.rows[0].label, phrase("magnify-in"));
        assert_eq!(menu.rows[1].label, phrase("magnify-out"));
        assert_eq!(menu.rows[2].keys, ["0"]);
        assert_eq!((menu.more, menu.note, menu.esc), (0, None, true));
    }

    #[test]
    fn rows_follow_the_order_of_the_file() {
        let menu = of(
            "m",
            &read(r#"binding-mode "m" { C { c-act; }; A { a-act; }; B { b-act; }; }"#),
        );
        let labels: Vec<&str> = menu.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["c-act", "a-act", "b-act"]);
    }

    #[test]
    fn a_map_that_binds_escape_shows_it_and_has_no_footer() {
        let menu = of(
            "m",
            &read(r#"binding-mode "m" { Escape { magnify-reset; } }"#),
        );
        assert!(!menu.esc);
        assert_eq!(menu.rows.len(), 1);
        assert_eq!(menu.rows[0].keys, [word("Escape")]);
        // With a modifier the plain key still leaves the map.
        let modified = of(
            "m",
            &read(r#"binding-mode "m" { Mod+Escape { magnify-reset; } }"#),
        );
        assert!(modified.esc);
    }

    #[test]
    fn a_configuration_that_cannot_be_read_says_why() {
        for (why, note) in [
            (KeybindsUnavailable::Missing, copy::SHORTCUTS_MISSING),
            (KeybindsUnavailable::Unreadable, copy::SHORTCUTS_UNREADABLE),
            (KeybindsUnavailable::TooLarge, copy::SHORTCUTS_TOO_LARGE),
            (KeybindsUnavailable::Invalid, copy::SHORTCUTS_INVALID),
        ] {
            let menu = of("zoom", &Keybinds::Unavailable(why));
            assert_eq!((menu.rows.len(), menu.note), (0, Some(note)));
            assert!(menu.esc);
        }
    }

    #[test]
    fn a_map_with_no_binds_or_that_the_file_does_not_have_says_so() {
        let keybinds = read(r#"binding-mode "empty" { }"#);
        for mode in ["empty", "unknown"] {
            let menu = of(mode, &keybinds);
            assert_eq!(menu.title, mode);
            assert_eq!((menu.rows.len(), menu.note), (0, Some(copy::KEYMAP_EMPTY)));
        }
    }

    #[test]
    fn nothing_read_yet_is_a_header_and_a_footer() {
        let menu = menu("tools", None, &AppNames::default(), 10);
        assert!(menu.rows.is_empty());
        assert_eq!(
            (menu.enter, menu.note, menu.more, menu.esc),
            (None, None, 0, true)
        );
    }

    #[test]
    fn rows_that_do_not_fit_give_way_to_a_count() {
        let keybinds = many(40);
        let cut = menu("m", Some(&keybinds), &AppNames::default(), 10);
        assert_eq!((cut.rows.len(), cut.more), (9, 31));
        assert_eq!(cut.rows[8].label, "action-8");
        let whole = menu("m", Some(&keybinds), &AppNames::default(), 40);
        assert_eq!((whole.rows.len(), whole.more), (40, 0));
        let none = menu("m", Some(&keybinds), &AppNames::default(), 0);
        assert_eq!((none.rows.len(), none.more), (0, 40));
    }

    #[test]
    fn a_very_long_title_is_cut_to_64_graphemes() {
        let long = "x".repeat(300);
        assert!(long.len() > MAX_LABEL_UNITS);
        let menu = of(
            &long[..90],
            &read(&format!(
                "binding-mode \"{}\" {{ A hotkey-overlay-title=\"{long}\" {{ a-act; }} }}",
                &long[..90]
            )),
        );
        for text in [&menu.title, &menu.rows[0].label] {
            assert_eq!(text.graphemes(true).count(), MAX_LABEL_GRAPHEMES);
            assert!(text.ends_with('\u{2026}'), "{text}");
        }
    }

    #[test]
    fn long_labels_that_differ_at_the_end_keep_rows_of_their_own() {
        let head = "y".repeat(70);
        let menu = of(
            "m",
            &read(&format!(
                "binding-mode \"m\" {{ A hotkey-overlay-title=\"{head}1\" {{ a; }}\n\
                 B hotkey-overlay-title=\"{head}2\" {{ b; }} }}"
            )),
        );
        assert_eq!(menu.rows.len(), 2);
    }
}
