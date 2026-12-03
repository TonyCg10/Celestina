//! The source guard of the connectivity secret path (ADR 0029, decision 5).
//!
//! `src/connectivity/secret_join.rs` holds the one type a Wi-Fi password
//! travels in. The guard reads that file as text and fails when it holds
//! anything that could print, copy, compare or serialise the value, or write
//! to the journal. The whole file is scanned, comments and tests included:
//! the module has no reason to name any of these, so a mention is refused
//! like a use.
//!
//! The same is asked of the one other type a `SecretJoin` is put in, the
//! network lane's queue item (`Request` in `src/connectivity/network.rs`).
//!
//! The Island holds the typed secret while a step is open and carries the
//! join to the app (`src/island/step_state.rs`, CEL-I-025). That file is
//! scanned with the same list, less the three needles a hand-written debug
//! output needs: its two outputs are pinned instead, by count and by what
//! they print.
//!
//! What a text scan cannot see is code elsewhere that takes the borrowed
//! password and keeps it; the lane's review covers that (ADR 0029,
//! Consequences).
//!
//! Each needle is written in two halves, so this file never holds one whole
//! and no scanner that reads the repository trips on the guard itself.

use std::fs;
use std::path::PathBuf;

/// What the secret's module must not hold, as `(first half, second half,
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

#[test]
fn the_secret_module_cannot_print_copy_or_log_its_value() {
    let text = source("src/connectivity/secret_join.rs");
    assert!(
        text.contains("pub struct SecretJoin"),
        "the guard reads the file that declares the type"
    );
    assert_eq!(findings(&text), Vec::<&str>::new());
}

#[test]
fn the_secret_module_reads_the_secret_in_one_place() {
    let text = source("src/connectivity/secret_join.rs");
    let reads = text.matches(".write_line_to(").count();
    assert_eq!(reads, 1, "the secret is written out once, in one function");
    assert!(text.contains(&["Zero", "izing::new("].concat()));
    assert!(text.contains("#![forbid(unsafe_code)]"));
}

#[test]
fn the_queue_item_that_holds_a_secret_join_derives_nothing() {
    let text = source("src/connectivity/network.rs");
    let attributes = attributes_of(&text, "pub enum Request {")
        .unwrap_or_else(|| panic!("the network lane declares its queue item"));
    assert!(
        attributes.iter().all(|line| !line.starts_with("#[")),
        "the queue item carries an attribute: {attributes:?}"
    );
    for (head, tail) in [("Debug", " for Request"), ("Clone", " for Request")] {
        assert!(!text.contains(&[head, tail].concat()));
    }
}

/// The traits `ty` is asserted not to implement in `text`: the list of its
/// `assert_not_impl!` line, whatever the formatter made of it.
fn asserted_absent(text: &str, ty: &str) -> Option<String> {
    let packed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let opening = ["assert_not_", "impl!(", ty, ":"].concat();
    let rest = packed.split_once(&opening)?.1;
    Some(rest.split_once(");")?.0.to_owned())
}

/// The needles the Island's step module may hold: a debug output written by
/// hand, which the Island's own derive asks of every field.
const HAND_WRITTEN_DEBUG: &[(&str, &str)] =
    &[("impl std::", "fmt"), ("Debug", " for"), ("fmt", "::")];

#[test]
fn the_islands_step_module_cannot_print_copy_or_log_what_is_typed() {
    let text = source("src/island/step_state.rs");
    assert!(text.contains("pub(super) struct StepState {"));
    assert!(text.contains("pub struct CarriedJoin(SecretJoin);"));
    let found: Vec<&str> = FORBIDDEN
        .iter()
        .filter(|(head, tail, _)| !HAND_WRITTEN_DEBUG.contains(&(*head, *tail)))
        .filter(|(head, tail, _)| text.contains(&[*head, *tail].concat()))
        .map(|(_, _, why)| *why)
        .collect();
    assert_eq!(found, Vec::<&str>::new());
    assert!(text.contains("#![forbid(unsafe_code)]"));
    // Neither type carries an attribute, so neither derives anything.
    for item in [
        "pub(super) struct StepState {",
        "pub struct CarriedJoin(SecretJoin);",
    ] {
        let attributes = attributes_of(&text, item).unwrap_or_default();
        assert!(
            attributes.iter().all(|line| !line.starts_with("#[")),
            "{item} carries an attribute: {attributes:?}"
        );
    }
    // Two debug outputs, written by hand: the step's names no typed field,
    // and the carried join's is two dots.
    assert_eq!(text.matches(&["Debug", " for "].concat()).count(), 2);
    for field in [
        "\"secret\"",
        "\"typed\"",
        "\"step\"",
        "&self.secret)",
        "&self.typed)",
        "&self.0",
    ] {
        assert!(
            !text.contains(&[".field(", field].concat()),
            "{field} is printed"
        );
        assert!(
            !text.contains(&[", ", field].concat()),
            "{field} is printed"
        );
    }
    assert!(text.contains("f.write_str(\"..\")"));
    // The secret leaves in one statement that puts a fresh buffer in its
    // place.
    let moves = text
        .matches("std::mem::replace(&mut self.secret, Secret::new())")
        .count();
    assert_eq!(moves, 1, "the secret is moved out once, in one function");
}

/// The action that carries the join is never copied: its enum derives no
/// copy.
#[test]
fn the_islands_action_cannot_be_copied() {
    let text = source("src/island/mod.rs");
    let attributes = attributes_of(&text, "pub enum IslandAction {")
        .unwrap_or_else(|| panic!("the Island declares its actions"));
    assert!(attributes.iter().any(|line| line.starts_with("#[")));
    for line in attributes {
        assert!(
            !line.starts_with("#[") || !line.contains("Clone"),
            "the Island's action can be copied: {line}"
        );
    }
}

/// A text scan sees one file. An implementation written in another module
/// (`impl Debug for SecretJoin` beside the lane, say) is caught by the
/// compiler instead: the network lane's tests assert, for each type a secret
/// or a hidden name travels in, that it implements none of these traits, and
/// this test pins that those assertions stay. `Serialize` cannot be named:
/// the crate does not depend on `serde`.
#[test]
fn the_types_are_asserted_at_compile_time_to_implement_none_of_these() {
    let text = source("src/connectivity/network.rs");
    for ty in ["SecretJoin", "HiddenName", "JoinTarget", "Request"] {
        let traits = asserted_absent(&text, ty)
            .unwrap_or_else(|| panic!("no compile-time assertion for {ty}"));
        for wanted in [
            ["std::fmt::", "Debug"].concat(),
            ["std::fmt::", "Display"].concat(),
            "Clone".to_owned(),
            "PartialEq".to_owned(),
        ] {
            assert!(
                traits.contains(&wanted),
                "{ty} is not asserted for {wanted}"
            );
        }
    }
}

#[test]
fn the_assertion_reader_reads_a_formatted_list() {
    let sample = [
        "assert_not_",
        "impl!(\n    Request:\n    Clone,\n    PartialEq\n);",
    ]
    .concat();
    assert_eq!(
        asserted_absent(&sample, "Request").as_deref(),
        Some("Clone,PartialEq")
    );
    assert_eq!(asserted_absent(&sample, "SecretJoin"), None);
}

#[test]
fn the_scanner_finds_what_it_forbids() {
    let hostile = [
        ["#[der", "ive(Debug)]\npub struct SecretJoin;"].concat(),
        ["#[der", "ive(PartialEq, Clone)]\nstruct S;"].concat(),
        ["tracing", "::info!(\"joined\");"].concat(),
        ["impl std::", "fmt::Display for HiddenName {}"].concat(),
        ["impl core::", "fmt::Debug", " for SecretJoin {}"].concat(),
        ["#[derive(serde::", "Serial", "ize)]"].concat(),
        ["let copy = password", ".to_", "owned();"].concat(),
        ["db", "g!(password);"].concat(),
        ["let text = form", "at!(\"{password}\");"].concat(),
    ];
    for sample in hostile {
        assert!(!findings(&sample).is_empty(), "not caught: {sample}");
    }
    assert!(findings("pub struct SecretJoin { secret: Option<Secret> }").is_empty());
}

#[test]
fn the_attribute_reader_sees_a_derive_above_its_item() {
    let derived = [
        "/// Doc.\n#[der",
        "ive(Debug)]\npub enum Request {\n    A,\n}\n",
    ]
    .concat();
    let found = attributes_of(&derived, "pub enum Request {");
    assert_eq!(found.map(|lines| lines.len()), Some(2));
    let plain = "fn f() {}\n\n/// Doc.\npub enum Request {\n    A,\n}\n";
    assert_eq!(
        attributes_of(plain, "pub enum Request {"),
        Some(vec!["/// Doc."])
    );
    assert_eq!(attributes_of(plain, "pub enum Other {"), None);
}
