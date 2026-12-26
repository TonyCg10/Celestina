//! The source guard of the NetworkManager secret path (CEL-I-072; ADR 0029,
//! decision 5): the needles of `connectivity_secret_guard.rs` over the reply a
//! secret travels in (`providers/nm_agent/reply.rs`, whole file) and over the
//! card's state (`nm_secrets/state.rs`), whose few exceptions are pinned by
//! count. A text scan sees one file; that `SecretReply` implements no printing
//! or copying trait anywhere is asserted at compile time in the agent's tests.
//!
//! Each needle is written in two halves, so this file never holds one whole.

use std::fs;
use std::path::PathBuf;

/// What a module that holds a secret must not hold, as `(first half, second half,
/// why)`.
const FORBIDDEN: &[(&str, &str, &str)] = &[
    // The four of the plan.
    ("derive(", "Debug", "a derived debug output"),
    ("derive(", "Clone", "a derived copy"),
    ("tracing", "::", "a journal call"),
    ("impl std::", "fmt", "a formatting trait"),
    // Any derive at all: the module needs none, and a list can hide one.
    ("#[der", "ive", "a derive"),
    ("der", "ive(", "a derive"),
    // The same traits written by hand, with or without a path.
    ("Debug", " for", "a debug output"),
    ("Display", " for", "a display output"),
    ("Clone", " for", "a copy"),
    ("fmt", "::", "a formatting trait"),
    ("Serial", "ize", "a serialised form"),
    ("ser", "de", "a serialised form"),
    // Every way to print or build text from a value.
    ("print", "ln!", "printing"),
    ("eprint", "!", "printing"),
    ("print", "!(", "printing"),
    ("db", "g!", "printing"),
    ("form", "at!", "building text from a value"),
    ("format_", "args!", "building text from a value"),
    ("wri", "te!(", "building text from a value"),
    ("writ", "eln!(", "building text from a value"),
    ("pan", "ic!", "a message that could hold a value"),
    ("unreach", "able!", "a message that could hold a value"),
    ("lo", "g::", "a journal call"),
    ("{", ":?}", "a debug output"),
    // Owned copies of what is lent.
    (".to_", "owned()", "an owned copy"),
    (".to_", "string()", "an owned copy"),
    (".to_", "vec()", "an owned copy"),
    ("String::", "from", "an owned copy"),
    (".clo", "ne_from", "an owned copy"),
    // Other channels and other storage.
    ("mp", "sc", "a channel of its own"),
    ("std::", "env", "the environment"),
    ("std::", "fs", "a file"),
    ("std::", "process", "a process argument"),
    ("uns", "afe ", "unsafe code"),
];

fn source(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("cannot read {}: {error}", path.display()),
    }
}

/// The reasons `text` is refused, one per needle found.
fn findings(text: &str) -> Vec<&'static str> {
    FORBIDDEN
        .iter()
        .filter(|(head, tail, _)| text.contains(&[*head, *tail].concat()))
        .map(|(_, _, why)| *why)
        .collect()
}

/// The attribute and doc lines directly above the line that declares `item`.
fn attributes_of<'a>(text: &'a str, item: &str) -> Option<Vec<&'a str>> {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|line| line.trim_start() == item)?;
    Some(
        lines[..at]
            .iter()
            .rev()
            .map(|line| line.trim_start())
            .take_while(|line| line.starts_with("#[") || line.starts_with("///"))
            .collect(),
    )
}

const REPLY: &str = "src/providers/nm_agent/reply.rs";
const STATE: &str = "src/nm_secrets/state.rs";

/// The needles the card's state may hold, with how often: its journal lines,
/// which name endings and surfaces only; its debug output, written by hand;
/// and the copy of an output's name.
const STATE_EXCEPTIONS: &[(&str, &str, usize)] = &[
    ("tracing", "::", 9),
    ("impl std::", "fmt", 1),
    ("Debug", " for", 1),
    ("fmt", "::", 3),
    (".clo", "ne_from", 1),
];

#[test]
fn the_reply_cannot_print_copy_or_log_its_secrets() {
    let text = source(REPLY);
    assert!(
        text.contains("pub struct SecretReply {"),
        "the guard reads the file that declares the type"
    );
    assert_eq!(findings(&text), Vec::<&str>::new());
    assert!(text.contains(&["Zero", "izing::new("].concat()));
    assert_eq!(
        text.matches(".write_to(").count(),
        1,
        "a secret is written out once"
    );
}

#[test]
fn the_cards_state_cannot_print_copy_or_log_what_is_typed() {
    let text = source(STATE);
    assert!(text.contains("pub struct NmSecretState {"));
    let found: Vec<&str> = FORBIDDEN
        .iter()
        .filter(|(head, tail, _)| {
            !STATE_EXCEPTIONS
                .iter()
                .any(|(h, t, _)| (h, t) == (head, tail))
        })
        .filter(|(head, tail, _)| text.contains(&[*head, *tail].concat()))
        .map(|(_, _, why)| *why)
        .collect();
    assert_eq!(found, Vec::<&str>::new());
    for (head, tail, count) in STATE_EXCEPTIONS {
        let needle = [*head, *tail].concat();
        assert_eq!(text.matches(&needle).count(), *count, "{needle}");
    }
    // No journal line of the card names a field, a secret or a reply.
    for call in text.split(&["tracing", "::"].concat()).skip(1) {
        let call = call.split_once(");").map_or(call, |(inside, _)| inside);
        for token in ["typed", "secret.", "reply", "field"] {
            assert!(
                !call.contains(token),
                "a journal line names {token}: {call}"
            );
        }
    }
    // Nothing that holds a secret carries an attribute, so nothing derives.
    for item in [
        "struct Typed {",
        "struct Card {",
        "pub struct NmSecretState {",
    ] {
        let attributes =
            attributes_of(&text, item).unwrap_or_else(|| panic!("the state declares `{item}`"));
        assert!(
            attributes.iter().all(|line| !line.starts_with("#[")),
            "{item} carries an attribute: {attributes:?}"
        );
    }
    // The secrets leave in one statement that puts a fresh buffer in their
    // place, straight into one reply.
    assert_eq!(
        text.matches("std::mem::replace(&mut typed.secret, Secret::new())")
            .count(),
        1
    );
    assert_eq!(
        text.matches("SecretReply::new(self.take_typed())").count(),
        1
    );
}

#[test]
fn the_scanner_finds_what_it_forbids() {
    for sample in [
        ["#[der", "ive(Debug)]\nstruct S;"].concat(),
        ["tracing", "::info!(\"joined\");"].concat(),
        ["let copy = password", ".to_", "owned();"].concat(),
    ] {
        assert!(!findings(&sample).is_empty(), "not caught: {sample}");
    }
}
