//! Source guards of the keyring prompt (CEL-I-047; plan
//! `docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`,
//! Global Constraints). Each is a scan of the production part of the sources
//! (the text left once the `#[cfg(test)]` items and the whole-line comments are
//! removed) and names the threat it enforces. The password is the one secret
//! here: it must never be formatted, copied, logged or carried by a type the
//! rest of the shell shares, and the prompter must stay a client of the bus
//! that exports nothing and starts nothing.

use std::fs;
use std::path::{Path, PathBuf};

// The scanner helper shared by the lock's source guards.
#[path = "../crates/celestina-wayland/tests/support/test_gates.rs"]
mod test_gates;
use test_gates::without_test_blocks;

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The `.rs` files under `path` (or `path` itself when it is one), sorted,
/// without the test-only files: a `tests.rs` and anything under a `tests`
/// directory.
fn rust_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        out.push(path.to_path_buf());
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for entry in entries {
        let name = entry
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if entry.is_dir() {
            if name != "tests" {
                rust_files(&entry, out);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" {
            out.push(entry);
        }
    }
}

/// The production code of a file: every `#[cfg(test)]` item and every
/// whole-line comment removed, one line per source line.
fn production(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    without_test_blocks(&text)
        .lines()
        .map(|line| {
            if line.trim_start().starts_with("//") {
                ""
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The production code of the sources at `relative` (files or directories,
/// relative to the crate root), as `(path, code)`.
fn sources(relative: &[&str]) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for item in relative {
        rust_files(&manifest().join(item), &mut files);
    }
    assert!(!files.is_empty(), "no source under {relative:?}");
    files
        .into_iter()
        .map(|path| {
            let text = production(&path);
            (path.display().to_string(), text)
        })
        .collect()
}

/// The keyring prompt's production sources: the loop's side, the worker and
/// the shell crate's pure domain.
fn keyring_sources() -> Vec<(String, String)> {
    sources(&[
        "src/keyring",
        "src/providers/keyring",
        "../celestina-rs/crates/celestina-shell/src/keyring.rs",
        "../celestina-rs/crates/celestina-shell/src/keyring",
    ])
}

fn is_ident(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphanumeric()
}

/// Whether `line` holds `token` not glued to an identifier on its left (and,
/// when the token ends in an identifier character, on its right).
fn has(line: &str, token: &str) -> bool {
    let bytes = line.as_bytes();
    let ends_ident = token.as_bytes().last().is_some_and(|b| is_ident(*b));
    let mut from = 0;
    while let Some(at) = line[from..].find(token) {
        let start = from + at;
        let end = start + token.len();
        let left = start == 0 || !is_ident(bytes[start - 1]);
        let right = !ends_ident || end >= bytes.len() || !is_ident(bytes[end]);
        if left && right {
            return true;
        }
        from = start + 1;
    }
    false
}

/// The `file:line: text` of every line of `files` holding one of `tokens`.
fn hits(files: &[(String, String)], tokens: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for (name, code) in files {
        for (number, line) in code.lines().enumerate() {
            if tokens.iter().any(|token| has(line, token)) {
                found.push(format!("{name}:{}: {}", number + 1, line.trim()));
            }
        }
    }
    found
}

#[test]
fn no_unsafe_unwrap_expect_or_panic_in_production() {
    // Bus input is hostile and bounded; a panic on it would take the shell's
    // loop (and the card holding the keyboard) with it.
    let found = hits(
        &keyring_sources(),
        &[
            "unsafe",
            "unwrap(",
            "expect(",
            "panic!",
            "todo!",
            "unimplemented!",
            "unreachable!",
        ],
    );
    assert!(
        found.is_empty(),
        "production code must not panic: {found:#?}"
    );
}

#[test]
fn no_interface_attribute_and_no_object_server() {
    // The prompter answers the daemon's three calls from the bus thread's one
    // ordered stream, after checking the sender. Exporting an interface or an
    // object server would let any client call the prompter through zbus's
    // own dispatch, which checks nothing.
    let found = hits(
        &keyring_sources(),
        &[
            "#[interface",
            "zbus::interface",
            "dbus_interface",
            "ObjectServer",
            "object_server",
        ],
    );
    assert!(
        found.is_empty(),
        "the prompter must export nothing: {found:#?}"
    );
}

#[test]
fn no_secret_in_message_bus_or_command() {
    // The password never travels in the loop's `Message`, the command surface
    // or the bus module: those types are logged, cloned and shared.
    let files = sources(&["src/message.rs", "src/bus.rs", "src/command.rs"]);
    let found = hits(&files, &["Secret", "Reply", "Zeroizing", "SecretField"]);
    assert!(
        found.is_empty(),
        "no password type belongs in these files: {found:#?}"
    );
}

#[test]
fn no_format_of_the_secret() {
    // A line that names the password never formats, logs or copies it. The
    // card moves its `Secret` once into the reply; the bus thread borrows it
    // into one zeroed buffer.
    let files = sources(&["src/keyring/state.rs", "src/providers/keyring/bus.rs"]);
    let naming: Vec<(String, String)> = files
        .into_iter()
        .map(|(name, code)| {
            let lines: Vec<&str> = code
                .lines()
                .map(|line| {
                    if has(line, "secret") || has(line, "Secret") {
                        line
                    } else {
                        ""
                    }
                })
                .collect();
            (name, lines.join("\n"))
        })
        .collect();
    assert!(
        naming.iter().any(|(_, code)| code.contains("secret")),
        "the scan sees the lines that name the secret"
    );
    let found = hits(
        &naming,
        &[
            "format!",
            "format_args!",
            "{:?}",
            "tracing::",
            "debug!",
            "trace!",
            "info!",
            "warn!",
            "error!",
            "println!",
            "eprintln!",
            "clone",
            "to_vec",
            "to_string",
            "to_owned",
            "String::from",
            "push_str",
        ],
    );
    assert!(
        found.is_empty(),
        "a line naming the secret formats or copies it: {found:#?}"
    );
}

#[test]
fn the_namespace_is_written_once() {
    // The author's niri layer rule names the prompt's layer-shell namespace:
    // it is written once, in `keyring::NAMESPACE`, and a test cites it.
    let mut files = Vec::new();
    rust_files(&manifest().join("src"), &mut files);
    let mut found = Vec::new();
    for path in files {
        let code = production(&path);
        for (number, line) in code.lines().enumerate() {
            if line.contains("\"celestina-keyring-prompt\"") {
                found.push(format!("{}:{}", path.display(), number + 1));
            }
        }
    }
    assert_eq!(found.len(), 1, "written once in production: {found:?}");
    assert!(
        found
            .first()
            .is_some_and(|at| at.contains("src/keyring/mod.rs:")),
        "and it is keyring::NAMESPACE: {found:?}"
    );
    let cited = fs::read_to_string(manifest().join("src/keyring/state/tests.rs"))
        .unwrap_or_else(|err| panic!("the state tests are readable: {err}"));
    assert!(
        cited.contains("assert_eq!(NAMESPACE, \"celestina-keyring-prompt\""),
        "a test cites the namespace literal (the niri rule's name)"
    );
}

#[test]
fn outgoing_calls_never_auto_start() {
    // A call to the daemon's callback must never start a service: a stray
    // `gcr-prompter` or daemon started by the shell's own call would answer
    // for a session it never held. Every method call the prompter builds
    // carries `NoAutoStart`; the only other calls go to the bus driver.
    let files = sources(&[
        "src/providers/keyring/bus.rs",
        "src/providers/keyring/mod.rs",
    ]);
    let builds: Vec<String> = hits(&files, &["Message::method_call("]);
    assert!(!builds.is_empty(), "the scan sees the outgoing calls");
    let flagged: Vec<String> = hits(&files, &["Flags::NoAutoStart"]);
    assert_eq!(
        builds.len(),
        flagged.len(),
        "every built call is flagged: {builds:#?} / {flagged:#?}"
    );
    for (name, code) in &files {
        let mut from = 0;
        while let Some(at) = code[from..].find("call_method(") {
            let start = from + at;
            let after: String = code[start..].chars().take(120).collect();
            assert!(
                after.contains("Some(BUS_DRIVER)"),
                "{name}: a call_method that is not to the bus driver: {after}"
            );
            from = start + 1;
        }
    }
    let found = hits(
        &files,
        &["StartServiceByName", "ServiceUnknown", "Proxy::new("],
    );
    assert!(found.is_empty(), "nothing starts a service: {found:#?}");
}

#[test]
fn the_scanner_sees_what_it_is_meant_to() {
    // Each guard above is only as good as its matcher.
    assert!(has("let x = y.unwrap();", "unwrap("));
    assert!(!has("let x = y.unwrap_or(1);", "unwrap("));
    assert!(has("unsafe { }", "unsafe"));
    assert!(!has("is_unsafe", "unsafe"));
    assert!(has("fn f(secret: &Secret)", "Secret"));
    assert!(!has("SecretField", "Secret"));
    assert!(has("tracing::info!(a)", "info!"));
    assert!(!has("let mut info = 1;", "info!"));
}
