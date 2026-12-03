//! Structural guards over the greeter's and the greetd domain's sources
//! (greeter design §6 items 1, 3 and 10, the unit's "never" list). The
//! properties are "this code does not exist", which a behavioural test cannot
//! show, so each test reads the production part of every source file of
//! `celestina-greeter` and `celestina-greetd` (what remains once its
//! `#[cfg(test)]` items and its `tests.rs` modules are removed) and cites the
//! rule it enforces.
//!
//! Every rule is a function over a set of sources that returns its findings.
//! The test of the real tree asserts that the findings are empty, and one more
//! test per rule feeds the same function a small bad fixture and asserts it is
//! reported, so a guard that stopped matching would fail here and not pass in
//! silence. The fixtures live in this file, which no scan reads for these
//! rules (the scan covers `src/`).

use std::fs;
use std::path::{Path, PathBuf};

// The scanner helper shared by the lock's source guards.
#[path = "../../celestina-wayland/tests/support/test_gates.rs"]
mod test_gates;
use test_gates::without_test_blocks;

// ---------------------------------------------------------------------------
// The scanned sources
// ---------------------------------------------------------------------------

/// One production source file, in the two views the rules need. Both have the
/// same length in characters as the file's production text, so a position in
/// one is the position in the other.
struct Source {
    /// Path relative to the crate's `src`, prefixed with the crate's name.
    name: String,
    /// Comments blanked, string and character contents kept.
    code: Vec<char>,
    /// Comments blanked and string and character contents blanked too.
    bare: Vec<char>,
}

impl Source {
    fn new(name: &str, text: &str) -> Self {
        let production = without_test_blocks(text);
        Self {
            name: name.to_owned(),
            code: mask(&production, false),
            bare: mask(&production, true),
        }
    }

    /// The file's own name, without the crate prefix.
    fn file(&self) -> &str {
        self.name.rsplit_once(':').map_or(&self.name, |(_, f)| f)
    }

    fn in_greeter(&self) -> bool {
        self.name.starts_with("greeter:")
    }
}

/// `text` with every comment blanked (newlines kept) and, when
/// `blank_strings`, the inside of every string, raw string and character
/// literal blanked too. Positions do not move.
fn mask(text: &str, blank_strings: bool) -> Vec<char> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = chars.clone();
    let blank = |out: &mut Vec<char>, from: usize, to: usize| {
        for slot in &mut out[from..to] {
            if *slot != '\n' {
                *slot = ' ';
            }
        }
    };
    let mut i = 0;
    while i < chars.len() {
        let next = chars.get(i + 1).copied();
        match chars[i] {
            '/' if next == Some('/') => {
                let mut j = i;
                while j < chars.len() && chars[j] != '\n' {
                    j += 1;
                }
                blank(&mut out, i, j);
                i = j;
            }
            '/' if next == Some('*') => {
                let mut depth = 0usize;
                let mut j = i;
                while j < chars.len() {
                    if chars[j] == '/' && chars.get(j + 1) == Some(&'*') {
                        depth += 1;
                        j += 2;
                    } else if chars[j] == '*' && chars.get(j + 1) == Some(&'/') {
                        depth = depth.saturating_sub(1);
                        j += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        j += 1;
                    }
                }
                blank(&mut out, i, j.min(chars.len()));
                i = j;
            }
            'r' | 'b' if raw_open(&chars, i).is_some() => {
                let (hashes, body) = raw_open(&chars, i).unwrap_or((0, i));
                let mut closing = vec!['"'];
                closing.extend(std::iter::repeat_n('#', hashes));
                let mut j = body;
                while j < chars.len() && !chars[j..].starts_with(&closing) {
                    j += 1;
                }
                if blank_strings {
                    blank(&mut out, body, j.min(chars.len()));
                }
                i = (j + closing.len()).min(chars.len());
            }
            '"' => {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '"' {
                    j += if chars[j] == '\\' { 2 } else { 1 };
                }
                let end = j.min(chars.len());
                if blank_strings {
                    blank(&mut out, i + 1, end);
                }
                i = (j + 1).min(chars.len());
            }
            '\'' => {
                // A character literal, else a lifetime.
                if next == Some('\\') {
                    let mut j = i + 2;
                    while j < chars.len() && chars[j] != '\'' {
                        j += 1;
                    }
                    let end = j.min(chars.len());
                    if blank_strings {
                        blank(&mut out, i + 1, end);
                    }
                    i = (j + 1).min(chars.len());
                } else if chars.get(i + 2) == Some(&'\'') {
                    if blank_strings {
                        blank(&mut out, i + 1, i + 2);
                    }
                    i += 3;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    out
}

/// For a raw string literal that starts at `at` (`r"`, `r#"`, `br#"`): its
/// number of `#` and the index of the first character of its body.
fn raw_open(chars: &[char], at: usize) -> Option<(usize, usize)> {
    let mut i = at;
    if chars[i] == 'b' {
        i += 1;
    }
    if chars.get(i) != Some(&'r') {
        return None;
    }
    // Not the end of an identifier such as `for` or `bar`.
    if at > 0 && (chars[at - 1].is_alphanumeric() || chars[at - 1] == '_') {
        return None;
    }
    i += 1;
    let mut hashes = 0;
    while chars.get(i) == Some(&'#') {
        hashes += 1;
        i += 1;
    }
    (chars.get(i) == Some(&'"')).then_some((hashes, i + 1))
}

fn crate_dirs() -> [(&'static str, PathBuf); 2] {
    let greeter = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let greetd = greeter.join("../../../celestina-rs/crates/celestina-greetd");
    [("greeter", greeter), ("greetd", greetd)]
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// A file that only exists for tests: `tests.rs`, or anything under `tests/`.
fn is_test_file(relative: &Path) -> bool {
    relative.file_name().is_some_and(|n| n == "tests.rs")
        || relative.components().any(|c| c.as_os_str() == "tests")
}

/// The production sources of both crates.
fn production() -> Vec<Source> {
    let mut sources = Vec::new();
    for (crate_name, dir) in crate_dirs() {
        let src = dir.join("src");
        let mut paths = Vec::new();
        rust_files(&src, &mut paths);
        paths.sort();
        for path in paths {
            let relative = path.strip_prefix(&src).expect("under src").to_owned();
            if is_test_file(&relative) {
                continue;
            }
            let text = fs::read_to_string(&path).expect("read");
            let name = format!("{crate_name}:{}", relative.to_string_lossy());
            sources.push(Source::new(&name, &text));
        }
    }
    sources
}

// ---------------------------------------------------------------------------
// Small text helpers
// ---------------------------------------------------------------------------

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn text(chars: &[char]) -> String {
    chars.iter().collect()
}

/// Every start index of `needle` in `hay`.
fn find_all(hay: &[char], needle: &str) -> Vec<usize> {
    let needle: Vec<char> = needle.chars().collect();
    if needle.is_empty() || hay.len() < needle.len() {
        return Vec::new();
    }
    (0..=hay.len() - needle.len())
        .filter(|&i| hay[i..].starts_with(&needle))
        .collect()
}

/// Every start index of `word` as a whole word (not inside a longer identifier).
fn find_word(hay: &[char], word: &str) -> Vec<usize> {
    let len = word.chars().count();
    find_all(hay, word)
        .into_iter()
        .filter(|&i| {
            (i == 0 || !is_ident(hay[i - 1])) && (i + len >= hay.len() || !is_ident(hay[i + len]))
        })
        .collect()
}

fn line_of(hay: &[char], at: usize) -> usize {
    hay[..at].iter().filter(|&&c| c == '\n').count() + 1
}

/// The index after the delimiter that closes the one at `open`, counting in
/// the string-blanked view so a delimiter inside a literal does not count.
fn close_of(bare: &[char], open: usize) -> usize {
    let mut depth = 0usize;
    let mut i = open;
    while i < bare.len() {
        match bare[i] {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    bare.len()
}

fn finding(source: &Source, at: usize, what: &str) -> String {
    format!("{}:{}: {what}", source.name, line_of(&source.bare, at))
}

// ---------------------------------------------------------------------------
// The rules. Each returns its findings; empty is a pass.
// ---------------------------------------------------------------------------

/// Root invariant: no `unsafe` anywhere (the `forbid` attribute names
/// `unsafe_code`, which is another word).
fn rule_no_unsafe(sources: &[Source]) -> Vec<String> {
    sources
        .iter()
        .flat_map(|s| {
            find_word(&s.bare, "unsafe")
                .into_iter()
                .map(|at| finding(s, at, "unsafe"))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Root invariants: no `unwrap`, `expect`, `panic!`, `todo!`,
/// `unimplemented!`, `unreachable!` and no `#[allow` in production code.
fn rule_no_panic_or_allow(sources: &[Source]) -> Vec<String> {
    let mut found = Vec::new();
    for s in sources {
        for needle in [
            ".unwrap(",
            ".expect(",
            "panic!",
            "todo!",
            "unimplemented!",
            "unreachable!",
            "#[allow",
            "#![allow",
        ] {
            for at in find_all(&s.bare, needle) {
                found.push(finding(s, at, needle));
            }
        }
    }
    found
}

/// Root invariants: no `TODO`, `FIXME` or `HACK` marker, comments included.
fn rule_no_markers(raw: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (name, text) in raw {
        let chars: Vec<char> = without_test_blocks(text).chars().collect();
        for marker in ["TODO", "FIXME", "HACK"] {
            for at in find_word(&chars, marker) {
                found.push(format!("{name}:{}: {marker}", line_of(&chars, at)));
            }
        }
    }
    found
}

/// §6 item 1: the one process the greeter starts is `/usr/bin/date`, in
/// `clock.rs`, by an absolute path; the greetd domain starts none.
fn rule_one_command(sources: &[Source]) -> Vec<String> {
    let mut found = Vec::new();
    let mut calls = 0;
    for s in sources {
        let sites = find_all(&s.bare, "Command::new");
        let allowed_file = s.in_greeter() && s.file() == "clock.rs";
        for at in &sites {
            calls += usize::from(s.in_greeter());
            if !allowed_file {
                found.push(finding(s, *at, "Command::new outside clock.rs"));
                continue;
            }
            // The statement, up to its `;`, names the absolute path.
            let end = (*at..s.bare.len())
                .find(|&i| s.bare[i] == ';')
                .unwrap_or(s.bare.len());
            if !text(&s.code[*at..end]).contains("\"/usr/bin/date\"") {
                found.push(finding(
                    s,
                    *at,
                    "Command::new that does not name /usr/bin/date",
                ));
            }
        }
        // A command built any other way (`std::process::Command` imported by
        // name, a `Command::from`, a `use ... Command`) is outside `clock.rs`
        // as well.
        for at in find_all(&s.bare, "process::Command") {
            if !allowed_file {
                found.push(finding(s, at, "process::Command outside clock.rs"));
            }
        }
    }
    if calls != 1 && !sources.is_empty() && sources.iter().any(Source::in_greeter) {
        found.push(format!(
            "the greeter has {calls} Command::new calls, not one"
        ));
    }
    found
}

/// §6 item 1: the only sockets are the one to `$GREETD_SOCK` (`greetd.rs`)
/// and the system bus (through `zbus`, which names no socket type here).
fn rule_sockets_only_in_greetd_rs(sources: &[Source]) -> Vec<String> {
    let mut found = Vec::new();
    for s in sources {
        let allowed = s.in_greeter() && s.file() == "greetd.rs";
        for word in [
            "UnixStream",
            "UnixListener",
            "UnixDatagram",
            "TcpStream",
            "TcpListener",
            "UdpSocket",
        ] {
            if allowed && (word == "UnixStream") {
                continue;
            }
            for at in find_word(&s.bare, word) {
                found.push(finding(s, at, word));
            }
        }
    }
    found
}

/// Never reads its own `argv`: no `env::args`, `env::args_os`.
fn rule_no_args(sources: &[Source]) -> Vec<String> {
    let mut found = Vec::new();
    for s in sources {
        for at in find_all(&s.bare, "env::args") {
            found.push(finding(s, at, "env::args"));
        }
    }
    found
}

/// The two call sites that read the environment, as (file, argument).
const ENV_SITES: [(&str, &str); 2] = [
    ("app.rs", "REDUCED_MOTION_VARIABLE"),
    ("greetd.rs", "SOCKET_VARIABLE"),
];

/// The two constants those sites name, as (file, line of the constant).
const ENV_CONSTANTS: [(&str, &str); 2] = [
    (
        "app.rs",
        "pub const REDUCED_MOTION_VARIABLE: &str = \"CELESTINA_REDUCED_MOTION\";",
    ),
    (
        "greetd.rs",
        "pub const SOCKET_VARIABLE: &str = \"GREETD_SOCK\";",
    ),
];

/// The environment is read in exactly two places, each by a named constant
/// whose value is pinned; nothing writes it, lists it or reads it by another
/// name.
fn rule_environment_is_pinned(sources: &[Source]) -> Vec<String> {
    let mut found = Vec::new();
    let mut sites: Vec<(String, String)> = Vec::new();
    for s in sources {
        for needle in ["env::vars", "env::set_var", "env::remove_var"] {
            for at in find_all(&s.bare, needle) {
                found.push(finding(s, at, needle));
            }
        }
        for needle in ["env::var_os", "env::var"] {
            for at in find_all(&s.bare, needle) {
                // `env::var` also starts `env::var_os` and `env::vars`.
                let after = s.bare.get(at + needle.chars().count()).copied();
                if needle == "env::var" && matches!(after, Some('_' | 's')) {
                    continue;
                }
                let Some(open) = (at..s.bare.len()).find(|&i| s.bare[i] == '(') else {
                    continue;
                };
                let end = close_of(&s.bare, open);
                let argument: String = text(&s.code[open + 1..end - 1])
                    .split_whitespace()
                    .collect();
                if !s.in_greeter() {
                    found.push(finding(s, at, "the greetd domain reads the environment"));
                    continue;
                }
                sites.push((s.file().to_owned(), argument));
            }
        }
    }
    let mut expected: Vec<(String, String)> = ENV_SITES
        .iter()
        .map(|(f, a)| ((*f).to_owned(), (*a).to_owned()))
        .collect();
    sites.sort();
    expected.sort();
    if sites != expected {
        found.push(format!(
            "environment reads are {sites:?}, expected {expected:?}"
        ));
    }
    for (file, constant) in ENV_CONSTANTS {
        let present = sources.iter().any(|s| {
            s.in_greeter()
                && s.file() == file
                && text(&s.code).lines().any(|l| l.trim() == constant)
        });
        if !present {
            found.push(format!("{file}: the constant `{constant}` is not there"));
        }
    }
    found
}

/// Identifiers of the secret path: the field, its line, the frame, greetd's
/// answer.
const SECRET_NAMES: [&str; 5] = ["secret", "password", "response", "frame", "line"];

/// Macros that format, print or log.
const FORMATTING_MACROS: [&str; 22] = [
    "format",
    "format_args",
    "print",
    "println",
    "eprint",
    "eprintln",
    "write",
    "writeln",
    "dbg",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "trace",
    "debug",
    "info",
    "warn",
    "error",
    "event",
    "span",
];

/// §6 item 1: no formatting or logging of an identifier of the secret path.
/// Looked at inside every formatting or logging macro: a whole word outside a
/// literal (an argument, a `%x` or `?x` field) and a `{name` placeholder
/// inside one.
fn rule_no_secret_formatting(sources: &[Source]) -> Vec<String> {
    let mut found = Vec::new();
    for s in sources {
        for at in find_all(&s.bare, "!") {
            // `name!` followed by an opening delimiter.
            let mut start = at;
            while start > 0 && is_ident(s.bare[start - 1]) {
                start -= 1;
            }
            let name = text(&s.bare[start..at]);
            let mut open = at + 1;
            while s.bare.get(open).is_some_and(|c| c.is_whitespace()) {
                open += 1;
            }
            if !FORMATTING_MACROS.contains(&name.as_str())
                || !matches!(s.bare.get(open), Some('(' | '[' | '{'))
            {
                continue;
            }
            let end = close_of(&s.bare, open);
            // Words outside literals.
            for word in SECRET_NAMES {
                for hit in find_word(&s.bare[open..end], word) {
                    found.push(finding(s, open + hit, &format!("`{word}` in {name}!")));
                }
            }
            // Placeholders inside literals.
            let body = &s.code[open..end];
            for brace in find_all(body, "{") {
                if body.get(brace + 1) == Some(&'{') || (brace > 0 && body[brace - 1] == '{') {
                    continue;
                }
                let ident: String = body[brace + 1..]
                    .iter()
                    .take_while(|c| is_ident(**c))
                    .collect();
                if SECRET_NAMES.contains(&ident.as_str()) {
                    found.push(finding(
                        s,
                        open + brace,
                        &format!("`{{{ident}}}` in {name}!"),
                    ));
                }
            }
        }
    }
    found
}

/// The greeter builds its painter with the constructor that runs no
/// `gsettings`: never `Painter::new(`, and `Painter::with_icon_themes(` only
/// with `IconThemes::SuiteOnly`.
fn rule_painter_reads_no_system_theme(sources: &[Source]) -> Vec<String> {
    let mut found = Vec::new();
    let mut with_themes = 0;
    for s in sources {
        for at in find_all(&s.bare, "Painter::new") {
            found.push(finding(s, at, "Painter::new"));
        }
        for at in find_all(&s.bare, "Painter::with_icon_themes") {
            with_themes += 1;
            let Some(open) = (at..s.bare.len()).find(|&i| s.bare[i] == '(') else {
                continue;
            };
            let end = close_of(&s.bare, open);
            if !text(&s.code[open..end]).contains("IconThemes::SuiteOnly") {
                found.push(finding(
                    s,
                    at,
                    "with_icon_themes without IconThemes::SuiteOnly",
                ));
            }
        }
    }
    if with_themes == 0 && sources.iter().any(|s| s.in_greeter()) {
        found
            .push("no Painter::with_icon_themes call: the guard has nothing to look at".to_owned());
    }
    found
}

/// The crate roots forbid `unsafe` themselves.
fn rule_roots_forbid_unsafe(sources: &[Source]) -> Vec<String> {
    let mut found = Vec::new();
    for root in ["greeter:lib.rs", "greeter:main.rs", "greetd:lib.rs"] {
        let ok = sources.iter().any(|s| {
            s.name == root
                && text(&s.bare)
                    .lines()
                    .any(|l| l.trim() == "#![forbid(unsafe_code)]")
        });
        if !ok {
            found.push(format!("{root} does not say #![forbid(unsafe_code)]"));
        }
    }
    found
}

/// Non-ASCII outside `copy.rs`: in code (a string or character literal, an
/// identifier) never; in comments only the section sign and the em dash the
/// docs already use to cite the design. Anything else (an accented letter, an inverted question mark)
/// is Spanish text that belongs in `copy.rs`.
const COMMENT_NON_ASCII: [char; 2] = ['\u{a7}', '\u{2014}'];

fn rule_non_ascii_only_in_copy(files: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (name, raw) in files {
        if name == "greeter:src/copy.rs" {
            continue;
        }
        // `mask(.., false)` keeps strings and blanks comments: whatever
        // non-ASCII survives is in code.
        for (n, c) in mask(raw, false).iter().enumerate() {
            if !c.is_ascii() {
                found.push(format!(
                    "{name}: U+{:04X} in code at char {n}",
                    u32::from(*c)
                ));
            }
        }
        for c in raw.chars() {
            if !c.is_ascii() && !COMMENT_NON_ASCII.contains(&c) {
                found.push(format!("{name}: U+{:04X} outside copy.rs", u32::from(c)));
            }
        }
    }
    found
}

// ---------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------

/// Every `.rs` file of both crates' `src` and `tests`, raw.
fn all_files() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for (crate_name, dir) in crate_dirs() {
        for sub in ["src", "tests"] {
            let mut paths = Vec::new();
            rust_files(&dir.join(sub), &mut paths);
            paths.sort();
            for path in paths {
                let relative = path.strip_prefix(&dir).expect("under crate").to_owned();
                files.push((
                    format!("{crate_name}:{}", relative.to_string_lossy()),
                    fs::read_to_string(&path).expect("read"),
                ));
            }
        }
    }
    files
}

fn production_raw() -> Vec<(String, String)> {
    all_files()
        .into_iter()
        .filter(|(name, _)| {
            let rel = name.split_once(':').map_or("", |(_, r)| r);
            rel.starts_with("src/") && !is_test_file(Path::new(rel.trim_start_matches("src/")))
        })
        .collect()
}

fn clean(findings: &[String]) {
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

#[test]
fn the_sources_were_found() {
    let names: Vec<String> = production().into_iter().map(|s| s.name).collect();
    for expected in [
        "greeter:app.rs",
        "greeter:app/login.rs",
        "greeter:app/wake.rs",
        "greeter:backdrop.rs",
        "greeter:clock.rs",
        "greeter:copy.rs",
        "greeter:greetd.rs",
        "greeter:harden.rs",
        "greeter:lib.rs",
        "greeter:main.rs",
        "greeter:power.rs",
        "greeter:system.rs",
        "greeter:view.rs",
        "greetd:ipc.rs",
        "greetd:lib.rs",
        "greetd:machine.rs",
        "greetd:sessions.rs",
        "greetd:users.rs",
    ] {
        assert!(
            names.iter().any(|n| n == expected),
            "{expected} in {names:?}"
        );
    }
    // The test-only modules are not production.
    assert!(!names.iter().any(|n| n.ends_with("tests.rs")), "{names:?}");
    assert!(all_files()
        .iter()
        .any(|(n, _)| n == "greeter:tests/guards.rs"));
}

#[test]
fn no_unsafe_in_production() {
    clean(&rule_no_unsafe(&production()));
}

#[test]
fn no_unwrap_expect_panic_or_allow_in_production() {
    clean(&rule_no_panic_or_allow(&production()));
}

#[test]
fn no_todo_fixme_or_hack_in_production() {
    clean(&rule_no_markers(&production_raw()));
}

#[test]
fn the_only_process_is_usr_bin_date_in_clock_rs() {
    clean(&rule_one_command(&production()));
}

#[test]
fn the_only_socket_is_greetds_and_it_lives_in_greetd_rs() {
    clean(&rule_sockets_only_in_greetd_rs(&production()));
}

#[test]
fn the_greeter_never_reads_its_argv() {
    clean(&rule_no_args(&production()));
}

#[test]
fn the_environment_is_read_only_for_the_two_pinned_variables() {
    clean(&rule_environment_is_pinned(&production()));
}

#[test]
fn nothing_on_the_secret_path_is_formatted_or_logged() {
    clean(&rule_no_secret_formatting(&production()));
}

#[test]
fn the_painter_is_built_without_the_system_icon_theme() {
    clean(&rule_painter_reads_no_system_theme(&production()));
}

#[test]
fn both_crate_roots_forbid_unsafe_code() {
    clean(&rule_roots_forbid_unsafe(&production()));
}

#[test]
fn copy_rs_is_the_only_file_with_spanish_or_other_non_ascii_text() {
    clean(&rule_non_ascii_only_in_copy(&all_files()));
    // `copy.rs` is the one that holds some, and says so on its first line.
    let copy = all_files()
        .into_iter()
        .find(|(n, _)| n == "greeter:src/copy.rs")
        .expect("copy.rs");
    assert!(copy.1.starts_with("// language-contract: product-copy"));
    assert!(!copy.1.is_ascii());
}

// ---------------------------------------------------------------------------
// Each rule bites: a bad fixture is reported, a good one is not.
// ---------------------------------------------------------------------------

fn greeter(file: &str, code: &str) -> Source {
    Source::new(&format!("greeter:{file}"), code)
}

fn greetd(file: &str, code: &str) -> Source {
    Source::new(&format!("greetd:{file}"), code)
}

#[test]
fn bites_the_comment_and_string_masks() {
    let s = greeter(
        "x.rs",
        "let a = \"unsafe\"; // unsafe\n/* unsafe */ let b = 1;\n",
    );
    assert!(rule_no_unsafe(&[s]).is_empty());
    let s = greeter("x.rs", "fn f() { unsafe { g() } }\n");
    assert_eq!(rule_no_unsafe(&[s]).len(), 1);
    let s = greeter("x.rs", "#![forbid(unsafe_code)]\n");
    assert!(rule_no_unsafe(&[s]).is_empty());
}

#[test]
fn bites_no_unsafe() {
    for bad in ["unsafe fn f() {}", "let x = unsafe { *p };"] {
        assert_eq!(rule_no_unsafe(&[greeter("a.rs", bad)]).len(), 1, "{bad}");
        assert_eq!(rule_no_unsafe(&[greetd("a.rs", bad)]).len(), 1, "{bad}");
    }
}

#[test]
fn bites_no_unwrap_expect_panic_or_allow() {
    for bad in [
        "let a = x.unwrap();",
        "let a = x.expect(\"no\");",
        "panic!(\"no\");",
        "todo!();",
        "unimplemented!();",
        "unreachable!();",
        "#[allow(dead_code)]\nfn f() {}",
        "#![allow(unused)]",
    ] {
        assert_eq!(
            rule_no_panic_or_allow(&[greeter("a.rs", bad)]).len(),
            1,
            "{bad}"
        );
        assert_eq!(
            rule_no_panic_or_allow(&[greetd("a.rs", bad)]).len(),
            1,
            "{bad}"
        );
    }
    // `unwrap_or` and a test module are fine.
    let good = "let a = x.unwrap_or(1);\n#[cfg(test)]\nmod tests { fn t() { x.unwrap(); } }\n";
    assert!(rule_no_panic_or_allow(&[greeter("a.rs", good)]).is_empty());
}

#[test]
fn bites_no_markers() {
    for bad in ["// TODO later", "/* FIXME */", "let a = 1; // HACK"] {
        let raw = vec![("greeter:src/a.rs".to_owned(), bad.to_owned())];
        assert_eq!(rule_no_markers(&raw).len(), 1, "{bad}");
    }
    let raw = vec![(
        "greeter:src/a.rs".to_owned(),
        "// a hacksaw and TODOS".to_owned(),
    )];
    assert!(rule_no_markers(&raw).is_empty());
}

#[test]
fn bites_the_one_command_rule() {
    let good = "let c = Command::new(\"/usr/bin/date\")\n    .arg(\"+%z\")\n    .spawn();";
    assert!(rule_one_command(&[greeter("clock.rs", good)]).is_empty());
    // Another file.
    assert!(!rule_one_command(&[greeter("clock.rs", good), greeter("power.rs", good)]).is_empty());
    // clock.rs, but not the absolute path.
    for bad in [
        "let c = Command::new(\"date\").spawn();",
        "let c = Command::new(path).spawn();",
        "let c = Command::new(\"/bin/sh\").arg(\"/usr/bin/date\").spawn();\nlet d = Command::new(\"date\");",
    ] {
        assert!(!rule_one_command(&[greeter("clock.rs", bad)]).is_empty(), "{bad}");
    }
    // The name in a comment does not satisfy it.
    let sneaky = "let c = Command::new(path) // \"/usr/bin/date\"\n    .spawn();";
    assert!(!rule_one_command(&[greeter("clock.rs", sneaky)]).is_empty());
    // None at all in the greeter is also a finding; one in the domain is.
    assert!(!rule_one_command(&[greeter("clock.rs", "fn f() {}")]).is_empty());
    assert!(!rule_one_command(&[greeter("clock.rs", good), greetd("users.rs", good)]).is_empty());
    // The type imported by its path.
    let imported = "use std::process::Command;\nfn f() { let _ = process::Command::from(x); }";
    assert!(
        !rule_one_command(&[greeter("clock.rs", good), greeter("app.rs", imported)]).is_empty()
    );
}

#[test]
fn bites_the_socket_rule() {
    let stream = "let s = UnixStream::connect(p)?;";
    assert!(rule_sockets_only_in_greetd_rs(&[greeter("greetd.rs", stream)]).is_empty());
    assert_eq!(
        rule_sockets_only_in_greetd_rs(&[greeter("app.rs", stream)]).len(),
        1
    );
    assert_eq!(
        rule_sockets_only_in_greetd_rs(&[greetd("greetd.rs", stream)]).len(),
        1
    );
    for bad in [
        "use std::os::unix::net::UnixListener;",
        "let s = TcpStream::connect(a);",
        "let s = UdpSocket::bind(a);",
    ] {
        assert!(
            !rule_sockets_only_in_greetd_rs(&[greeter("greetd.rs", bad)]).is_empty(),
            "{bad}"
        );
    }
}

#[test]
fn bites_the_args_rule() {
    for bad in ["let a = std::env::args();", "let a = env::args_os();"] {
        assert_eq!(rule_no_args(&[greeter("main.rs", bad)]).len(), 1, "{bad}");
    }
    assert!(rule_no_args(&[greeter("main.rs", "// env::args is never read")]).is_empty());
}

#[test]
fn bites_the_environment_rule() {
    let good_app = "pub const REDUCED_MOTION_VARIABLE: &str = \"CELESTINA_REDUCED_MOTION\";\n\
        fn f() -> bool { std::env::var_os(REDUCED_MOTION_VARIABLE).is_some() }";
    let good_greetd = "pub const SOCKET_VARIABLE: &str = \"GREETD_SOCK\";\n\
        fn f() { std::env::var_os(\n    SOCKET_VARIABLE)\n .map(g); }";
    let good = [
        greeter("app.rs", good_app),
        greeter("greetd.rs", good_greetd),
    ];
    assert!(rule_environment_is_pinned(&good).is_empty());
    let with = |extra_file: &str, extra: &str| {
        vec![
            greeter("app.rs", good_app),
            greeter("greetd.rs", good_greetd),
            greeter(extra_file, extra),
        ]
    };
    for bad in [
        "fn f() { std::env::var(\"HOME\"); }",
        "fn f() { std::env::var_os(\"HOME\"); }",
        "fn f() { for v in std::env::vars() {} }",
        "fn f() { std::env::set_var(\"A\", \"b\"); }",
        "fn f() { std::env::remove_var(\"A\"); }",
    ] {
        assert!(
            !rule_environment_is_pinned(&with("system.rs", bad)).is_empty(),
            "{bad}"
        );
    }
    // The domain reads no environment at all.
    let domain = vec![
        greeter("app.rs", good_app),
        greeter("greetd.rs", good_greetd),
        greetd("users.rs", "fn f() { std::env::var_os(SOCKET_VARIABLE); }"),
    ];
    assert!(!rule_environment_is_pinned(&domain).is_empty());
    // A changed value of a pinned constant, or a changed site, is a finding.
    let moved = [
        greeter(
            "app.rs",
            &good_app.replace("CELESTINA_REDUCED_MOTION", "HOME"),
        ),
        greeter("greetd.rs", good_greetd),
    ];
    assert!(!rule_environment_is_pinned(&moved).is_empty());
    let other_name = [
        greeter(
            "app.rs",
            &good_app.replace("(REDUCED_MOTION_VARIABLE)", "(OTHER)"),
        ),
        greeter("greetd.rs", good_greetd),
    ];
    assert!(!rule_environment_is_pinned(&other_name).is_empty());
    let gone = [greeter("app.rs", good_app)];
    assert!(!rule_environment_is_pinned(&gone).is_empty());
}

#[test]
fn bites_the_secret_formatting_rule() {
    for bad in [
        "tracing::warn!(\"typed {secret}\");",
        "tracing::warn!(\"typed {secret:?}\");",
        "tracing::info!(?secret, \"typed\");",
        "tracing::info!(%password, \"typed\");",
        "tracing::info!(response = 1, \"typed\");",
        "let t = format!(\"{}\", frame.len());",
        "println!(\"{:?}\", line);",
        "eprintln!(\"{}\", self.password);",
        "write!(f, \"{response}\")?;",
        "dbg!(secret);",
        "tracing::error!(\n    \"x {frame}\",\n);",
        "assert!(ok, \"{line}\");",
    ] {
        assert!(
            !rule_no_secret_formatting(&[greeter("greetd.rs", bad)]).is_empty(),
            "{bad}"
        );
        assert!(
            !rule_no_secret_formatting(&[greetd("machine.rs", bad)]).is_empty(),
            "{bad}"
        );
    }
    for good in [
        "tracing::warn!(\"the password field is empty\");",
        "tracing::warn!(%error, \"greetd did not answer\");",
        "let t = format!(\"{{secret}} {n}\", n = 1);",
        "let frame = frame_of(&r); self.exchange(name, &frame);",
        "match ask() { Ok(response) => (self.replies)(Ok(response)), _ => {} }",
        "// tracing::warn!(\"{secret}\")",
    ] {
        assert!(
            rule_no_secret_formatting(&[greeter("greetd.rs", good)]).is_empty(),
            "{good}"
        );
    }
}

#[test]
fn bites_the_painter_rule() {
    let good = "let p = Painter::with_icon_themes(a, b, c, IconThemes::SuiteOnly);";
    assert!(rule_painter_reads_no_system_theme(&[greeter("app.rs", good)]).is_empty());
    for bad in [
        "let p = Painter::new(a, b, c);",
        "let p = Painter::with_icon_themes(a, b, c, IconThemes::System);",
        "let p = Painter::with_icon_themes(a, b, c, themes); // IconThemes::SuiteOnly",
    ] {
        assert!(
            !rule_painter_reads_no_system_theme(&[greeter("app.rs", good), greeter("x.rs", bad)])
                .is_empty(),
            "{bad}"
        );
    }
    // No call at all leaves the guard blind, which is a finding.
    assert!(!rule_painter_reads_no_system_theme(&[greeter("app.rs", "fn f() {}")]).is_empty());
}

#[test]
fn bites_the_roots_rule() {
    let attr = "#![forbid(unsafe_code)]\nfn f() {}";
    let all = [
        greeter("lib.rs", attr),
        greeter("main.rs", attr),
        greetd("lib.rs", attr),
    ];
    assert!(rule_roots_forbid_unsafe(&all).is_empty());
    for missing in 0..3 {
        let roots: Vec<Source> = ["lib.rs", "main.rs", "lib.rs"]
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let code = if i == missing { "fn f() {}" } else { attr };
                if i == 2 {
                    greetd(f, code)
                } else {
                    greeter(f, code)
                }
            })
            .collect();
        assert_eq!(rule_roots_forbid_unsafe(&roots).len(), 1, "root {missing}");
    }
    // Commented out is not forbidding.
    let commented = [
        greeter("lib.rs", "// #![forbid(unsafe_code)]"),
        greeter("main.rs", attr),
        greetd("lib.rs", attr),
    ];
    assert_eq!(rule_roots_forbid_unsafe(&commented).len(), 1);
}

#[test]
fn bites_the_non_ascii_rule() {
    let file = |name: &str, body: &str| vec![(name.to_owned(), body.to_owned())];
    // Spanish letters, a bare string, an identifier: outside `copy.rs` never.
    for bad in [
        "let s = \"\u{f1}\";",
        "// ni\u{f1}o",
        "// \u{bf}qu\u{e9}?",
        "let c = '\u{e9}';",
        "let caf\u{e9} = 1;",
        "// a curly \u{2019}quote",
    ] {
        assert!(
            !rule_non_ascii_only_in_copy(&file("greeter:src/view.rs", bad)).is_empty(),
            "{bad:?}"
        );
        assert!(
            !rule_non_ascii_only_in_copy(&file("greeter:tests/flow.rs", bad)).is_empty(),
            "{bad:?}"
        );
        assert!(
            !rule_non_ascii_only_in_copy(&file("greetd:src/users.rs", bad)).is_empty(),
            "{bad:?}"
        );
    }
    // The design citations of the docs are allowed in comments, not in code.
    assert!(rule_non_ascii_only_in_copy(&file(
        "greeter:src/a.rs",
        "//! design \u{a7}5.2 \u{2014} x"
    ))
    .is_empty());
    assert!(
        !rule_non_ascii_only_in_copy(&file("greeter:src/a.rs", "let s = \"\u{a7}\";")).is_empty()
    );
    // `copy.rs` may hold anything.
    assert!(
        rule_non_ascii_only_in_copy(&file("greeter:src/copy.rs", "let s = \"\u{f1}\u{bf}\";"))
            .is_empty()
    );
}
