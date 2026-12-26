//! Source guards of the NetworkManager secret agent (CEL-I-072; spec
//! `docs/superpowers/specs/2026-12-25-celestina-nm-secrets-design.md`). Each
//! is a scan of the production part of the sources (the text left once the
//! `#[cfg(test)]` items and the whole-line comments are removed) and names the
//! threat it enforces: bus input is hostile, the agent stays a client of the
//! bus that exports nothing, a connection's text never reaches the journal,
//! and the only program it starts gets none of the shell's environment.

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

/// The agent's production sources: the loop's side, the worker and the shell
/// crate's pure model.
fn agent_sources() -> Vec<(String, String)> {
    let roots = [
        "src/nm_secrets",
        "src/providers/nm_agent",
        "../celestina-rs/crates/celestina-shell/src/nm_secrets.rs",
    ];
    for root in roots {
        assert!(!sources(&[root]).is_empty(), "nothing is read at {root}");
    }
    sources(&roots)
}

/// Every production `file:line` under `src` that holds `needle`.
fn in_the_shell(needle: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (name, code) in sources(&["src"]) {
        for (number, line) in code.lines().enumerate() {
            if line.contains(needle) {
                found.push(format!("{name}:{}", number + 1));
            }
        }
    }
    found
}

#[test]
fn no_unsafe_unwrap_expect_or_panic_in_production() {
    let found = hits(
        &agent_sources(),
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
    // The agent answers NetworkManager from the bus thread's one ordered
    // stream, after checking the sender. zbus's own dispatch checks nothing.
    let found = hits(
        &agent_sources(),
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
        "the agent must export nothing: {found:#?}"
    );
}

#[test]
fn the_namespace_is_written_once() {
    // The author's niri layer rule names the card's layer-shell namespace.
    let found = in_the_shell("\"celestina-nm-secret\"");
    assert_eq!(found.len(), 1, "written once in production: {found:?}");
    assert!(
        found
            .first()
            .is_some_and(|at| at.contains("src/nm_secrets/mod.rs:")),
        "and it is nm_secrets::NAMESPACE: {found:?}"
    );
    let cited = fs::read_to_string(manifest().join("src/nm_secrets/state/tests.rs"))
        .unwrap_or_else(|err| panic!("the state tests are readable: {err}"));
    assert!(
        cited.contains("\"celestina-nm-secret\""),
        "a test cites the namespace literal (the niri rule's name)"
    );
}

#[test]
fn the_plugin_directory_is_written_once() {
    // VPN dialogs are trusted only from the root-owned plugin directory.
    let found = in_the_shell("\"/usr/lib/NetworkManager/VPN\"");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found
            .first()
            .is_some_and(|at| at.contains("src/providers/nm_agent/vpn.rs:")),
        "{found:?}"
    );
}

#[test]
fn the_only_program_started_is_the_vpn_dialog_with_a_cleared_environment() {
    let files = sources(&["src/providers/nm_agent"]);
    let found = hits(&files, &["Command::new("]);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found.iter().all(|at| at.contains("/vpn.rs:")), "{found:#?}");
    assert_eq!(hits(&files, &["env_clear("]).len(), 1);
}

/// Where the call that starts `text` ends: its parentheses balanced, those in
/// string literals aside.
fn call_end(text: &str) -> usize {
    let (mut depth, mut quoted, mut escaped) = (0_usize, false, false);
    for (at, ch) in text.char_indices() {
        match ch {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted && depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    text.len()
}

/// Every `tracing::` call of the agent's sources, whatever its level.
fn log_calls() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (name, code) in agent_sources() {
        let mut from = 0;
        while let Some(at) = code[from..].find("tracing::") {
            let start = from + at;
            let rest = &code[start..];
            if rest.contains('(') {
                found.push((name.clone(), rest[..call_end(rest)].replace('\n', " ")));
            }
            from = start + 1;
        }
    }
    found
}

/// Whether `call` formats a value called `token`: as an argument or field, or
/// captured by name inside its message.
fn formats(call: &str, token: &str) -> bool {
    let outside = call.split('"').step_by(2).any(|part| has(part, token));
    outside || call.contains(&format!("{{{token}}}")) || call.contains(&format!("{{{token}:"))
}

#[test]
fn no_journal_line_carries_request_text() {
    // Every text of a request is the connection's: NetworkManager relays what
    // any program that may add a profile wrote (ADR 0029, decision 6).
    let calls = log_calls();
    assert!(!calls.is_empty(), "the scan sees the journal calls");
    let found: Vec<_> = calls
        .iter()
        .filter(|(_, call)| {
            // The field of that name is a monitor's number; its value is read.
            let call = &call.replace("output = ", "");
            // What a request says, then what may hold a secret.
            [
                "name",
                "path",
                "request",
                "hints",
                "quote",
                "setting",
                "body",
                "message",
                "connection",
                "input",
                "output",
                "wanted",
                "kept",
                "secrets",
                "secret",
                "reply",
                "typed",
                "value",
                "text",
                "texts",
                "bytes",
                "held",
                "command",
                "parsed",
                "event",
            ]
            .iter()
            .any(|token| formats(call, token))
        })
        .collect();
    assert!(
        found.is_empty(),
        "a journal line names request text: {found:#?}"
    );
}

#[test]
fn the_scanner_sees_what_it_is_meant_to() {
    assert!(has("let x = y.unwrap();", "unwrap("));
    assert!(!has("is_unsafe", "unsafe"));
    assert!(formats("tracing::warn!(%path, \"lost\")", "path"));
    assert!(formats("tracing::warn!(\"lost {name}\")", "name"));
    assert!(!formats("tracing::warn!(\"a request is lost\")", "request"));
}
