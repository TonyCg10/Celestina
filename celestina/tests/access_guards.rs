//! Source guards of the portal access dialog (CEL-I-071; spec
//! `docs/superpowers/specs/2026-12-25-celestina-portal-access-design.md`).
//! Each is a scan of the production part of the sources (the text left once the
//! `#[cfg(test)]` items and the whole-line comments are removed) and names the
//! threat it enforces: bus input is hostile, the backend must stay a client of
//! the bus that exports nothing, and the caller's own words and pictures must
//! never reach the card or the journal.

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

/// The access dialog's production sources: the loop's side, the worker and
/// the shell crate's pure model.
fn access_sources() -> Vec<(String, String)> {
    sources(&[
        "src/access",
        "src/providers/access",
        "../celestina-rs/crates/celestina-shell/src/access.rs",
        "../celestina-rs/crates/celestina-shell/src/access",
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
        &access_sources(),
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
    // The backend answers xdp's calls from the bus thread's one ordered stream,
    // after checking the sender. Exporting an interface or an object server
    // would let any client call the backend through zbus's own dispatch, which
    // checks nothing.
    let found = hits(
        &access_sources(),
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
        "the backend must export nothing: {found:#?}"
    );
}

#[test]
fn the_namespace_is_written_once() {
    // The author's niri layer rule names the card's layer-shell namespace: it
    // is written once, in `access::NAMESPACE`, and a test cites it.
    let mut files = Vec::new();
    rust_files(&manifest().join("src"), &mut files);
    let mut found = Vec::new();
    for path in files {
        let code = production(&path);
        for (number, line) in code.lines().enumerate() {
            if line.contains("\"celestina-access-prompt\"") {
                found.push(format!("{}:{}", path.display(), number + 1));
            }
        }
    }
    assert_eq!(found.len(), 1, "written once in production: {found:?}");
    assert!(
        found
            .first()
            .is_some_and(|at| at.contains("src/access/mod.rs:")),
        "and it is access::NAMESPACE: {found:?}"
    );
    let cited = fs::read_to_string(manifest().join("src/access/state/tests.rs"))
        .unwrap_or_else(|err| panic!("the state tests are readable: {err}"));
    assert!(
        cited.contains("assert_eq!(NAMESPACE, \"celestina-access-prompt\""),
        "a test cites the namespace literal (the niri rule's name)"
    );
}

#[test]
fn incoming_labels_and_icons_are_never_shown() {
    // The caller's `deny_label`, `grant_label` and `icon` choose nothing the
    // person reads: the card's words are the shell's own (spec §4.4), and the
    // glyph comes from the request's kind.
    let files = sources(&["src/access/view.rs"]);
    let found = hits(
        &files,
        &["deny_label", "grant_label", ".icon", "icon:", "icon_name"],
    );
    assert!(
        found.is_empty(),
        "the card shows nothing the caller named: {found:#?}"
    );
}

#[test]
fn no_xdg_data_home_in_the_identity_rule() {
    // A name comes only from a root-owned `.desktop` in the system's
    // directories: never from a directory the person's own processes write.
    let files = sources(&["../celestina-rs/crates/celestina-shell/src/access.rs"]);
    let found = hits(
        &files,
        &[
            "XDG_DATA_HOME",
            "XDG_DATA_DIRS",
            "data_home",
            "data_dirs",
            "env::var",
            "env::var_os",
            "home_dir",
        ],
    );
    assert!(
        found.is_empty(),
        "the identity rule reads no user-writable place: {found:#?}"
    );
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

/// The text of each `tracing::` call at `info` or above, from its macro name
/// to its closing `);` (calls span lines).
fn loud_log_calls() -> Vec<String> {
    let mut found = Vec::new();
    for (name, code) in access_sources() {
        let mut from = 0;
        while let Some(at) = code[from..].find("tracing::") {
            let start = from + at;
            let rest = &code[start..];
            let end = call_end(rest);
            let call = &rest[..end];
            if ["info!", "warn!", "error!", "info_span!"]
                .iter()
                .any(|level| call.starts_with(&format!("tracing::{level}")))
            {
                found.push(format!("{name}: {}", call.replace('\n', " ")));
            }
            from = start + 1;
        }
    }
    found
}

#[test]
fn the_app_text_is_not_logged_at_info() {
    // What a request says is the caller's: its id, title, subtitle, body,
    // choices and the name read for it never reach the journal at `info` or
    // above. A request is logged by its worker id only.
    let calls = loud_log_calls();
    assert!(!calls.is_empty(), "the scan sees the loud log calls");
    let mut found = Vec::new();
    for call in &calls {
        if [
            "request", "app_id", "identity", "title", "subtitle", "body", "choices", "name",
            "quote",
        ]
        .iter()
        .any(|token| {
            // Only what the call formats: its message string is the
            // shell's own words.
            let args = call.split('"').enumerate().filter(|(i, _)| i % 2 == 0);
            args.into_iter().any(|(_, outside)| has(outside, token))
        }) {
            found.push(call.clone());
        }
    }
    assert!(
        found.is_empty(),
        "a loud log call names the app's text: {found:#?}"
    );
}

#[test]
fn the_scanner_sees_what_it_is_meant_to() {
    // Each guard above is only as good as its matcher.
    assert!(has("let x = y.unwrap();", "unwrap("));
    assert!(!has("let x = y.unwrap_or(1);", "unwrap("));
    assert!(has("unsafe { }", "unsafe"));
    assert!(!has("is_unsafe", "unsafe"));
    assert!(has("let icon: u8;", "icon:"));
    assert!(has("tracing::info!(a)", "info!"));
    assert!(!has("let mut info = 1;", "info!"));
}
