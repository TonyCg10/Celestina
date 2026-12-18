//! Grammar picking, role mapping, cascade and checkpoint behaviour, bracket pairing.

use std::ops::Range;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use celestina_syntax::{
    pair_at_caret, partner, BracketPair, Colourer, GrammarId, Grammars, Lines, Role, GIANT_LINE,
};

fn grammars() -> Arc<Grammars> {
    static SET: OnceLock<Arc<Grammars>> = OnceLock::new();
    Arc::clone(SET.get_or_init(|| {
        let started = Instant::now();
        let set = Grammars::load().expect("the embedded grammars load");
        eprintln!("Grammars::load took {:?}", started.elapsed());
        Arc::new(set)
    }))
}

fn colourer_for(file: &str) -> Colourer {
    let set = grammars();
    let id = set.pick(file, "").expect("a grammar for the file");
    Colourer::new(set, id)
}

fn run_all(colourer: &mut Colourer, lines: &Vec<String>) {
    while colourer.advance(lines, Duration::from_secs(5)) {}
}

fn rust_lines(count: usize) -> Vec<String> {
    (0..count)
        .map(|i| format!("let value_{i} = {i};"))
        .collect()
}

fn roles_of(colourer: &mut Colourer, lines: &Vec<String>, n: usize) -> Vec<(String, Role)> {
    let text = lines.line(n).to_string();
    colourer
        .line(n, &text)
        .expect("the line is coloured")
        .iter()
        .map(|(range, role)| (text[range.clone()].to_string(), *role))
        .collect()
}

fn has(found: &[(String, Role)], token: &str, role: Role) -> bool {
    found
        .iter()
        .any(|(text, held)| *held == role && text.contains(token))
}

#[test]
fn kdl_desktop_toml_markdown_rust_pick_their_grammars() {
    let set = grammars();
    let mut ids: Vec<GrammarId> = Vec::new();
    for name in [
        "config.kdl",
        "app.desktop",
        "Cargo.toml",
        "README.md",
        "main.rs",
        "a.service",
    ] {
        ids.push(
            set.pick(name, "")
                .unwrap_or_else(|| panic!("no grammar for {name}")),
        );
    }
    for (i, a) in ids.iter().enumerate() {
        assert!(ids[i + 1..].iter().all(|b| a != b), "grammar {i} is shared");
    }
    let meson = set.pick("meson.build", "").expect("meson.build");
    assert_eq!(set.pick("meson.options", ""), Some(meson));
    assert_eq!(set.pick("meson_options.txt", ""), Some(meson));
    assert!(!ids.contains(&meson));
}

#[test]
fn shebang_picks_by_first_line() {
    let set = grammars();
    let bash = set.pick("script", "#!/bin/bash").expect("bash by shebang");
    let python = set
        .pick("tool", "#!/usr/bin/env python3")
        .expect("python by shebang");
    assert_ne!(bash, python);
    assert_eq!(set.pick("run.sh", ""), Some(bash));
}

#[test]
fn unknown_name_stays_plain() {
    assert_eq!(grammars().pick("data.zzzz", "just some words"), None);
    assert_eq!(grammars().pick("", ""), None);
}

#[test]
fn rust_sample_gets_each_role() {
    let lines: Vec<String> = [
        "/// doc comment",
        "#[cfg(test)]",
        "fn main() {",
        "    let x = 0x1f;",
        "    println!(\"a\\n\");",
        "}",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut colourer = colourer_for("main.rs");
    run_all(&mut colourer, &lines);
    let doc = roles_of(&mut colourer, &lines, 0);
    assert!(has(&doc, "/// doc", Role::Comment), "{doc:?}");
    let attribute = roles_of(&mut colourer, &lines, 1);
    assert!(
        attribute.iter().any(|(_, role)| *role == Role::Attribute),
        "{attribute:?}"
    );
    let function = roles_of(&mut colourer, &lines, 2);
    assert!(has(&function, "fn", Role::Keyword), "{function:?}");
    let binding = roles_of(&mut colourer, &lines, 3);
    assert!(has(&binding, "let", Role::Keyword), "{binding:?}");
    assert!(has(&binding, "0x1f", Role::Number), "{binding:?}");
    let print = roles_of(&mut colourer, &lines, 4);
    assert!(has(&print, "println", Role::Function), "{print:?}");
    assert!(has(&print, "\\n", Role::Escape), "{print:?}");
    assert!(
        print.iter().any(|(_, role)| *role == Role::String),
        "{print:?}"
    );
}

#[test]
fn own_grammars_colour() {
    let kdl: Vec<String> = [
        "// c",
        "node \"a\" key=1 #true { child 0x1f }",
        "/* b",
        "x */ other",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut colourer = colourer_for("c.kdl");
    run_all(&mut colourer, &kdl);
    assert!(has(
        &roles_of(&mut colourer, &kdl, 0),
        "// c",
        Role::Comment
    ));
    let node = roles_of(&mut colourer, &kdl, 1);
    assert!(has(&node, "node", Role::Attribute), "{node:?}");
    assert!(has(&node, "\"a\"", Role::String), "{node:?}");
    assert!(has(&node, "1", Role::Number), "{node:?}");
    assert!(has(&node, "child", Role::Attribute), "{node:?}");
    assert!(has(
        &roles_of(&mut colourer, &kdl, 3),
        "x */",
        Role::Comment
    ));

    let desktop: Vec<String> = ["# c", "[Desktop Entry]", "Name[de]=Foo %U", "Terminal=true"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut colourer = colourer_for("a.desktop");
    run_all(&mut colourer, &desktop);
    assert!(has(
        &roles_of(&mut colourer, &desktop, 1),
        "Desktop Entry",
        Role::Type
    ));
    let entry = roles_of(&mut colourer, &desktop, 2);
    assert!(has(&entry, "Name", Role::Attribute), "{entry:?}");
    assert!(has(&entry, "%U", Role::Escape), "{entry:?}");
    assert!(has(
        &roles_of(&mut colourer, &desktop, 3),
        "true",
        Role::BuiltIn
    ));

    let meson: Vec<String> = ["project('x', version : '1.0') # c", "if true"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut colourer = colourer_for("meson.build");
    run_all(&mut colourer, &meson);
    let project = roles_of(&mut colourer, &meson, 0);
    assert!(has(&project, "project", Role::Function), "{project:?}");
    assert!(has(&project, "'x'", Role::String), "{project:?}");
    assert!(has(
        &roles_of(&mut colourer, &meson, 1),
        "if",
        Role::Keyword
    ));

    let unit: Vec<String> = ["[Service]", "ExecStart=/bin/x %h"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut colourer = colourer_for("a.service");
    run_all(&mut colourer, &unit);
    assert!(has(&roles_of(&mut colourer, &unit, 1), "%h", Role::Escape));
}

#[test]
fn cascade_stops_at_a_matching_state() {
    let mut lines = rust_lines(1000);
    let mut colourer = colourer_for("a.rs");
    run_all(&mut colourer, &lines);
    assert_eq!(colourer.parsed_lines(), 1000);

    lines[10] = "let renamed = 2;".into();
    colourer.edit(10, 1, 1);
    run_all(&mut colourer, &lines);
    let cost = colourer.parsed_lines() - 1000;
    assert!((1..=260).contains(&cost), "re-parsed {cost} lines");
    assert!(has(
        &roles_of(&mut colourer, &lines, 10),
        "let",
        Role::Keyword
    ));

    // An opening block comment changes every state after it.
    let before = colourer.parsed_lines();
    lines[20] = "/* open".into();
    colourer.edit(20, 1, 1);
    run_all(&mut colourer, &lines);
    assert!(
        colourer.parsed_lines() - before > 900,
        "re-parsed {}",
        colourer.parsed_lines() - before
    );
    assert!(has(
        &roles_of(&mut colourer, &lines, 900),
        "value_900",
        Role::Comment
    ));

    let before = colourer.parsed_lines();
    lines[20] = "let closed = 0;".into();
    colourer.edit(20, 1, 1);
    run_all(&mut colourer, &lines);
    assert!(colourer.parsed_lines() - before > 900);
    assert!(has(
        &roles_of(&mut colourer, &lines, 900),
        "let",
        Role::Keyword
    ));
}

#[test]
fn inserted_lines_shift_checkpoints() {
    let mut lines = rust_lines(600);
    let mut colourer = colourer_for("a.rs");
    run_all(&mut colourer, &lines);
    assert_eq!(colourer.checkpoint_lines(), vec![256, 512]);

    for _ in 0..3 {
        lines.insert(10, "let inserted = 1;".into());
    }
    colourer.edit(10, 0, 3);
    assert_eq!(colourer.checkpoint_lines(), vec![259, 515]);

    run_all(&mut colourer, &lines);
    assert!(colourer.checkpoint_lines().contains(&515));
    assert!(colourer.parsed_lines() < 600 + 300);
    // The lines that moved keep their colours without being parsed again.
    assert!(has(
        &roles_of(&mut colourer, &lines, 602),
        "let",
        Role::Keyword
    ));
    assert!(has(
        &roles_of(&mut colourer, &lines, 10),
        "let",
        Role::Keyword
    ));
}

#[test]
fn a_stale_parse_is_dropped() {
    let mut lines = rust_lines(10);
    let mut colourer = colourer_for("a.rs");
    run_all(&mut colourer, &lines);
    let old = lines[3].clone();
    assert!(colourer.line(3, &old).is_some());

    lines[3] = "// now a comment".into();
    // Not told about the change: the old colours are not served for new text.
    assert!(colourer.line(3, &lines[3]).is_none());
    colourer.edit(3, 1, 1);
    assert!(colourer.line(3, &lines[3]).is_none());
    run_all(&mut colourer, &lines);
    assert!(has(
        &roles_of(&mut colourer, &lines, 3),
        "// now",
        Role::Comment
    ));
    assert!(colourer.line(3, &old).is_none());
    // Lines past the end of what was parsed are unknown, not guessed.
    assert!(colourer.line(10, "let z = 1;").is_none());
}

#[test]
fn giant_lines_are_plain() {
    let mut lines = rust_lines(3);
    lines[1] = format!("let s = \"{}\";", "a".repeat(GIANT_LINE + 1));
    let mut colourer = colourer_for("a.rs");
    run_all(&mut colourer, &lines);
    let giant = lines[1].clone();
    assert_eq!(colourer.line(1, &giant), Some(&[][..]));
    assert!(has(
        &roles_of(&mut colourer, &lines, 2),
        "let",
        Role::Keyword
    ));
}

#[test]
fn advance_respects_its_budget_and_reports_more() {
    let lines = rust_lines(5000);
    let mut colourer = colourer_for("a.rs");
    assert!(colourer.advance(&lines, Duration::ZERO));
    assert_eq!(colourer.parsed_lines(), 1);
    while colourer.advance(&lines, Duration::from_millis(2)) {}
    assert_eq!(colourer.parsed_lines(), 5000);
}

fn string_spans(
    strings: &[(usize, Range<usize>)],
) -> impl FnMut(usize) -> Vec<(Range<usize>, Role)> + '_ {
    move |line| {
        strings
            .iter()
            .filter(|(l, _)| *l == line)
            .map(|(_, range)| (range.clone(), Role::String))
            .collect()
    }
}

#[test]
fn brackets_pair_by_depth_and_skip_strings() {
    let lines: Vec<String> = ["call(a, (b), \"(\",", "  items[0] {", "}", ")"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    // `"("` at bytes 13..16 of line 0 is a string.
    let strings = vec![(0, 13..16)];
    assert_eq!(
        partner(&lines, (0, 4), string_spans(&strings)),
        Some((3, 0))
    );
    assert_eq!(
        partner(&lines, (3, 0), string_spans(&strings)),
        Some((0, 4))
    );
    assert_eq!(
        partner(&lines, (0, 8), string_spans(&strings)),
        Some((0, 10))
    );
    assert_eq!(
        partner(&lines, (1, 7), string_spans(&strings)),
        Some((1, 9))
    );
    assert_eq!(
        partner(&lines, (1, 11), string_spans(&strings)),
        Some((2, 0))
    );
    // A bracket inside a string counts everything.
    assert_eq!(
        partner(&lines, (0, 14), string_spans(&strings)),
        Some((3, 0))
    );
    // Not a bracket.
    assert_eq!(partner(&lines, (0, 1), string_spans(&strings)), None);
    // Unbalanced.
    let open: Vec<String> = vec!["(".into(), "x".into()];
    assert_eq!(partner(&open, (0, 0), string_spans(&[])), None);

    let caret = pair_at_caret(&lines, (0, 5), string_spans(&strings));
    assert_eq!(
        caret,
        Some(BracketPair {
            bracket: (0, 4),
            partner: (3, 0)
        })
    );
}
